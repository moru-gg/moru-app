//! Who plays, and who shares and makes translations.

mod ais;

use std::{collections::HashMap, fs, path::Path, sync::Arc, time::Instant};

use gpui::{App, Context, Entity, SharedString};
use image::{ImageFormat, ImageReader};
use moru_accounts::data::{Accounts, Act, Member, Player, Refusal, SignIn, Source};
use moru_frame::{Desk, is_korean};
use moru_launcher::{
    self as launcher, Account, AccountError, CancellationToken, Door, KeyringBackend,
    Refusal as Why, SignIn as Shown, Way,
};
use tokio::sync::mpsc::unbounded_channel;
use uuid::Uuid;

pub(crate) use self::ais::{ais, called};
use crate::{
    Ask, Changed, Engine, Ground, Pack, Phase, Shows, connect,
    ground::{spawn, threads},
    words,
};

const FAMILY: &str = "https://account.microsoft.com/family";
/// What starts the program only to sign everybody out who plays with it. Whoever takes it off a computer does that first.
pub const SIGN_OUT: &str = "--sign-out";

/// Somebody who is signing in with Microsoft, and what is known of those who have.
#[derive(Default)]
pub(crate) struct Signing {
    stands: SignIn,
    cancel: CancellationToken,
    /// The pack he wants to play once he is through, however often he has to try.
    then: Option<String>,
    /// How often somebody got through.
    done: usize,
    /// How often he didn't while a pack waited that nobody could play.
    turned_back: usize,
    /// The pictures of their faces, by their ids.
    faces: HashMap<String, SharedString>,
}

impl Signing {
    /// Whether somebody is signing in so that he can play this pack.
    pub(crate) fn is_for(&self, id: &str) -> bool {
        let is_over = matches!(self.stands, SignIn::None | SignIn::Refused { .. });
        !is_over && self.then.as_deref() == Some(id)
    }
}

pub fn accounts(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Accounts, Changed::Network, Changed::Settings];
    connect::<dyn Source, _>(engine, cx, of, known, |shows, ask| {
        Box::new(Known { shows, ask })
    })
}

/// Does what [`SIGN_OUT`] stands for. False when somebody is still signed in.
pub fn sign_out_all() -> bool {
    let done = launcher::sign_out_all(&Ground::root(), &KeyringBackend);
    if let Err(error) = &done {
        log::error!("somebody is still signed in: {error:?}");
    }
    done.is_ok()
}

struct Known {
    shows: Shows<Accounts>,
    ask: Ask,
}

impl Source for Known {
    fn accounts(&self) -> Arc<Accounts> {
        self.shows.now()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        let for_role = matches!(&act, Act::GiveRoleKey(..));
        self.ask.of(move |engine, cx| match act {
            Act::SignIn(_) => engine.sign_in_to_play(Way::Browser, cx),
            Act::SignInWithCode => engine.sign_in_to_play(Way::Code, cx),
            Act::CancelSignIn => engine.stop_signing_in(cx),
            Act::Use(id) => engine.play_as(id.to_string(), cx),
            Act::SignOut(id) => engine.sign_out(id.to_string(), cx),
            Act::OpenLink => {
                if let SignIn::Code { address, .. } = &engine.signing.stands {
                    cx.open_url(address);
                }
            }
            Act::OpenFamily => cx.open_url(FAMILY),
            Act::PlayOfficially => {
                engine.play_officially(true, cx);
                engine.have_players_changed(cx);
            }
            Act::ConnectMoru => engine.join_moru(cx),
            Act::CancelMoru => engine.stop_joining(cx),
            Act::LeaveMoru => engine.leave_moru(cx),
            Act::Connect(ai) | Act::Translate(ai) => engine.connect_ai(&ai, cx),
            Act::ConnectWithCode => engine.sign_in_anew(true, cx),
            Act::ConnectInBrowser => engine.sign_in_anew(false, cx),
            Act::OpenCodeSetting => cx.open_url(ais::CODE_SETTING),
            Act::OpenPage => engine.open_sign_in(cx),
            Act::MakeKey(ai) => {
                if let Some(page) = ais::key_page(&ai) {
                    cx.open_url(page);
                }
            }
            Act::GiveKey(ai, given) | Act::GiveRoleKey(ai, given) => {
                let server = given
                    .server
                    .map(|(address, model)| (address.into(), model.into()));
                engine.give_key(&ai, given.key.into(), server, !for_role, cx)
            }
            Act::OpenedRole(model) => {
                if engine.advanced.reconnect.as_deref() == Some(&*model) {
                    engine.advanced.reconnect = None;
                    cx.emit(Changed::Accounts);
                }
            }
            Act::CancelConnecting => {
                engine.advanced.reconnect = None;
                engine.cancel_connecting(cx);
                cx.emit(Changed::Accounts);
            }
            Act::Disconnect(ai) => engine.leave_ai(ai.into(), cx),
            Act::LookAgain => {
                engine.look_for_network(cx);
                engine.find_ais(cx);
            }
        });
        None
    }
}

fn known(engine: &Engine, _: &App) -> Accounts {
    let moru = engine.site_account().map(|account| Member {
        handle: account.name.clone().into(),
    });
    Accounts {
        players: players(engine),
        officially: engine.plays_officially(),
        sign_in: engine.signing.stands.clone(),
        signed_in: engine.signing.done,
        turned_back: engine.signing.turned_back,
        moru,
        joins_moru: engine.joins.is_some(),
        ais: ais::ais(engine),
        looking: !engine.knows_ais(),
        connecting: ais::connecting(engine),
        offline: engine.is_offline(),
        for_experts: engine.settings.now().shows_all,
        reconnect: engine.advanced.reconnect.as_ref().map(|model| {
            let provider = model.split('/').next().unwrap_or_default();
            moru_accounts::data::Reconnect {
                model: model.clone().into(),
                name: crate::workbench::model_name(model),
                address: engine
                    .translator_settings()
                    .filter(|_| provider == "custom")
                    .map(|settings| settings.custom_server.clone().into()),
            }
        }),
    }
}

fn players(engine: &Engine) -> Vec<Player> {
    let all = engine.accounts.accounts();
    let officially = engine.plays_officially();
    let players = all.iter().enumerate();
    let mut players: Vec<_> = players
        .map(|(at, account)| Player {
            id: account.uuid.clone().into(),
            name: account.name.clone().into(),
            head: engine.signing.faces.get(&account.uuid).cloned(),
            in_use: at == 0 && !officially,
            signed_out: account
                .sign_in_again
                .then(|| "Microsoft: invalid_grant".into()),
        })
        .collect();
    // Nobody changes his place when another one is picked.
    players.sort_by_cached_key(|player| player.name.to_lowercase());
    players
}

/// What stands between an account and the game, and the raw reason if there is one.
pub(crate) fn refused(error: &AccountError) -> (Refusal, SharedString) {
    let mut details = SharedString::default();
    let why = match error {
        AccountError::NotOwned => Refusal::NoGame,
        AccountError::NoName => Refusal::NoName,
        AccountError::TooOften => Refusal::TooOften,
        AccountError::TooLate => Refusal::TooLate,
        AccountError::Offline => Refusal::Offline,
        AccountError::Unkept { reason } => {
            details = reason.clone().into();
            Refusal::Unkept
        }
        AccountError::Refused { why, code } => {
            details = code.clone().into();
            match why {
                Why::Child => Refusal::Minor,
                Why::Age => Refusal::Age,
                Why::Guardian => Refusal::Guardian,
                Why::NoXbox => Refusal::NoXbox,
                Why::Terms => Refusal::Terms,
                Why::Country => Refusal::Country,
                Why::Banned => Refusal::Banned,
                Why::Suspended => Refusal::Suspended,
                Why::Other => Refusal::Broken,
            }
        }
        AccountError::NoAccount | AccountError::SignInAgain | AccountError::Cancelled => {
            Refusal::Broken
        }
    };
    (why, details)
}

/// The face on a skin with the hat over it, as a picture of its own.
fn face(skin: &Path, to: &Path) -> Option<()> {
    // Mojang's addresses have no ending, and neither has the file.
    let skin = ImageReader::open(skin).ok()?.with_guessed_format().ok()?;
    let skin = skin.decode().ok()?.to_rgba8();
    if skin.width() < 64 || skin.height() < 16 {
        return None;
    }
    let part = |x: u32| image::imageops::crop_imm(&skin, x, 8, 8, 8).to_image();
    let mut face = part(8);
    image::imageops::overlay(&mut face, &part(40), 0, 0);
    fs::create_dir_all(to.parent()?).ok()?;
    face.save_with_format(to, ImageFormat::Png).ok()
}

impl Engine {
    /// Whether packs go to the official launcher that name nobody: somebody wants that, or nobody has signed in here.
    fn plays_officially(&self) -> bool {
        self.settings.now().plays_officially || self.accounts.accounts().is_empty()
    }

    /// Who plays a pack here; `own` is whom it names. None where it goes to the official launcher.
    pub(crate) fn who_plays(&self, own: Option<&str>) -> Option<Arc<dyn moru_launcher::Accounts>> {
        #[cfg(feature = "test-player")]
        if let Ok(name) = std::env::var("MORU_PLAY_AS") {
            return Some(Arc::new(stranger::Stranger(name)));
        }
        let mut all = self.accounts.accounts().into_iter();
        let has_own = all.any(|account| Some(&*account.uuid) == own);
        (has_own || !self.plays_officially()).then(|| self.accounts.clone() as _)
    }

    /// All who have signed in to play.
    pub(crate) fn players(&self) -> Vec<Account> {
        self.accounts.accounts()
    }

    /// Signs somebody in and starts this pack then, unless something has come of it meanwhile.
    pub(crate) fn sign_in_for(&mut self, id: &str, cx: &mut Context<Self>) {
        self.sign_in_to_play(Way::Browser, cx);
        self.signing.then = Some(id.to_owned());
        match self.pack_mut(id).map(|pack| &mut pack.phase) {
            // He would rather do this than get the official launcher, and is asked for that when he comes back.
            Some(phase @ Phase::NoLauncher) => {
                *phase = Phase::Nobody {
                    door: Door::Title,
                    missed: None,
                    told: Instant::now(),
                }
            }
            Some(Phase::Nobody { missed, .. }) => *missed = None,
            _ => return,
        }
        cx.emit(Changed::Packs);
    }

    /// Where a pack was to go whose last start went no further than to the official launcher or to an account. None for others.
    fn waits_for_player(&self, id: &str) -> Option<Door> {
        match &self.pack(id)?.phase {
            Phase::Nobody { door, .. } => Some(door.clone()),
            Phase::NoPlayer(_) | Phase::NoLauncher | Phase::HandedOver => Some(Door::Title),
            _ => None,
        }
    }

    /// Nobody was signed in for the pack that waits for it. Where nobody else could play it, its page says why, and has the other
    /// way beside it.
    fn turn_back(&mut self, why: Option<AccountError>, cx: &mut Context<Self>) {
        let Some(id) = self.signing.then.clone() else {
            return;
        };
        let phase = self.pack_mut(&id).map(|pack| &mut pack.phase);
        if let Some(Phase::Nobody { missed, told, .. }) = phase {
            (*missed, *told) = (why, Instant::now());
            self.signing.turned_back += 1;
            cx.emit(Changed::Packs);
        }
    }

    /// Signs somebody in with Microsoft, instead of whoever was about to be.
    fn sign_in_to_play(&mut self, way: Way, cx: &mut Context<Self>) {
        self.signing.cancel.cancel();
        let cancel = CancellationToken::new();
        self.signing.cancel = cancel.clone();
        self.signing.stands = SignIn::Browser;
        cx.emit(Changed::Accounts);
        let accounts = self.accounts.clone();
        let (tell, mut told) = unbounded_channel();
        let given_up = cancel.clone();
        let work = spawn(async move || {
            let show = |step| tell.send(step).is_ok();
            accounts.sign_in(way, &show, &cancel).await
        });
        cx.spawn(async move |engine, cx| {
            while let Some(step) = told.recv().await {
                let show = |engine: &mut Self, cx: &mut Context<Self>| {
                    if !given_up.is_cancelled() {
                        engine.show_sign_in(step, cx);
                    }
                };
                engine.update(cx, show).ok();
            }
            let Ok(done) = work.await else { return };
            engine
                .update(cx, |engine, cx| {
                    if !given_up.is_cancelled() {
                        engine.has_signed_in(done, cx);
                    }
                })
                .ok();
        })
        .detach();
    }

    fn show_sign_in(&mut self, step: Shown, cx: &mut Context<Self>) {
        self.signing.stands = match step {
            Shown::Open(page) => {
                cx.open_url(&page);
                SignIn::Browser
            }
            Shown::Code { code, address, .. } => SignIn::Code {
                code: code.into(),
                address: address.into(),
            },
            Shown::Checking => SignIn::Checking,
        };
        cx.emit(Changed::Accounts);
    }

    fn has_signed_in(&mut self, done: Result<Account, AccountError>, cx: &mut Context<Self>) {
        self.signing.stands = match done {
            Ok(account) => {
                self.signing.done += 1;
                self.play_officially(false, cx);
                self.say(words::signed_in(&account.name, cx), cx);
                self.look_at_faces(cx);
                if let Some(id) = self.signing.then.take()
                    && let Some(door) = self.waits_for_player(&id)
                {
                    self.play(&id, door, cx);
                }
                SignIn::None
            }
            Err(AccountError::Cancelled) => {
                self.turn_back(None, cx);
                self.signing.then = None;
                SignIn::None
            }
            Err(error) => {
                log::warn!("nobody was signed in: {error:?}");
                let (why, details) = refused(&error);
                self.turn_back(Some(error), cx);
                SignIn::Refused { why, details }
            }
        };
        self.have_players_changed(cx);
        // Who shows a refusal may be waiting in the browser.
        cx.activate(true);
    }

    fn stop_signing_in(&mut self, cx: &mut Context<Self>) {
        self.signing.cancel.cancel();
        self.signing.stands = SignIn::None;
        self.turn_back(None, cx);
        self.signing.then = None;
        cx.emit(Changed::Accounts);
    }

    fn play_as(&mut self, uuid: String, cx: &mut Context<Self>) {
        self.play_officially(false, cx);
        let accounts = self.accounts.clone();
        let prefer = async move || accounts.prefer(&uuid).await;
        self.work(prefer, cx, |engine, done, cx| {
            if let Err(error) = done {
                log::warn!("nobody else plays: {error:?}");
                engine.say(words::NOT_LEFT.say(cx), cx);
            }
            engine.have_players_changed(cx);
        });
    }

    fn sign_out(&mut self, uuid: String, cx: &mut Context<Self>) {
        let mut all = self.accounts.accounts().into_iter();
        let Some(account) = all.find(|account| account.uuid == uuid) else {
            return;
        };
        self.stop_starting(&uuid);
        let accounts = self.accounts.clone();
        let leave = async move || accounts.sign_out(&uuid).await;
        self.work(leave, cx, move |engine, done, cx| {
            let words = match done {
                Ok(()) => words::signed_out(&account.name, cx),
                Err(error) => {
                    log::warn!("somebody is still signed in: {error:?}");
                    words::NOT_LEFT.say(cx)
                }
            };
            engine.say(words, cx);
            engine.have_players_changed(cx);
        });
    }

    /// No game opens any more that he was to play.
    fn stop_starting(&self, uuid: &str) {
        let all = self.accounts.accounts();
        let is_his = |pack: &Pack| {
            let own = pack.record.account.as_deref();
            let own = all.iter().find(|account| Some(&*account.uuid) == own);
            let plays = own.or(all.first());
            plays.is_some_and(|account| account.uuid == uuid)
        };
        for pack in self.packs().iter().filter(|pack| is_his(pack)) {
            let starts_here = pack.start.as_ref().is_some_and(|start| !start.hands_over);
            if let Phase::Starting(cancel) = &pack.phase
                && starts_here
            {
                cancel.cancel();
            }
        }
    }

    /// Has the official launcher play what names nobody, or whoever has signed in here.
    fn play_officially(&self, officially: bool, cx: &mut Context<Self>) {
        self.settings
            .change(|settings| settings.plays_officially = officially);
        cx.emit(Changed::Settings);
    }

    /// Somebody else plays from now on, or nobody.
    fn have_players_changed(&mut self, cx: &mut Context<Self>) {
        self.leave_unplayed(cx);
        self.complete_games(cx);
        cx.emit(Changed::Accounts);
    }

    /// Cuts the faces out of the skins of those who play here.
    pub(crate) fn look_at_faces(&mut self, cx: &mut Context<Self>) {
        for account in self.accounts.accounts() {
            let Some(skin) = account.skin else { continue };
            // Mojang names them without the s, and has them with it.
            let get = self.pictures.get(skin.replacen("http://", "https://", 1));
            let faces = self.launcher.root().join("pictures").join("faces");
            let to = faces.join(format!("{}.png", account.uuid));
            let cut = async move || {
                let skin = get.await.ok()?;
                let file = to.clone();
                let cut = threads().spawn_blocking(move || face(&skin, &file));
                cut.await.ok()??;
                Some(to)
            };
            self.work(cut, cx, move |engine, file, cx| {
                if let Some(file) = file {
                    let file = file.to_string_lossy().into_owned();
                    engine.signing.faces.insert(account.uuid, file.into());
                    cx.emit(Changed::Accounts);
                }
            });
        }
    }

    /// Connects moru.gg in the browser.
    pub(crate) fn join_moru(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let attempt = Uuid::new_v4().to_string();
        self.joins = Some(attempt.clone());
        cx.emit(Changed::Accounts);
        let join = {
            let attempt = attempt.clone();
            async move || bench.login_web(attempt).await
        };
        self.work(join, cx, move |engine, joined, cx| {
            // Given up in the meantime.
            if engine.joins.as_ref() != Some(&attempt) {
                return;
            }
            engine.joins = None;
            match joined {
                Ok(Some(account)) => {
                    engine.set_site_account(Some(account), cx);
                    engine.say(words::JOINED.say(cx), cx);
                }
                Ok(None) => cx.emit(Changed::Accounts),
                Err(error) => {
                    log::warn!("moru.gg wasn't connected: {error}");
                    engine.say(words::NOT_JOINED.say(cx), cx);
                    cx.emit(Changed::Accounts);
                }
            }
        });
    }

    pub(crate) fn stop_joining(&mut self, cx: &mut Context<Self>) {
        let (Some(attempt), Some(bench)) = (self.joins.take(), self.bench()) else {
            return;
        };
        cx.emit(Changed::Accounts);
        let stop = async move || bench.cancel_web_login(attempt).await;
        self.work(stop, cx, |_, _, _| {});
    }

    pub(crate) fn leave_moru(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let leave = async move || bench.logout_web().await;
        self.work(leave, cx, |engine, left, cx| match left {
            Ok(()) => {
                engine.set_site_account(None, cx);
                engine.say(words::LEFT.say(cx), cx);
            }
            Err(error) => {
                log::warn!("moru.gg can't be left: {error}");
                engine.say(words::NOT_LEFT.say(cx), cx);
            }
        });
    }

    /// Where the official launcher is, for a computer that doesn't have it.
    pub(crate) fn open_official_page(cx: &App) {
        cx.open_url(match is_korean(cx) {
            true => "https://www.minecraft.net/ko-kr/download",
            false => "https://www.minecraft.net/en-us/download",
        });
    }
}

#[cfg(feature = "test-player")]
mod stranger {
    use moru_launcher::{AccountError, Accounts, CancellationToken, Later, Player};

    /// Somebody who has not signed in, and gets into no server.
    pub struct Stranger(pub String);

    impl Accounts for Stranger {
        fn player<'a>(
            &'a self,
            _: Option<&'a str>,
            _: &'a CancellationToken,
        ) -> Later<'a, Result<Player, AccountError>> {
            Box::pin(std::future::ready(Ok(Player::for_tests(&self.0))))
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    #[test]
    fn a_face_is_cut_out_of_a_skin_as_mojang_gives_it() {
        let folder = tempfile::tempdir().unwrap();
        let skin = folder.path().join("textures.minecraft.net_texture_0a1b");
        let to = folder.path().join("faces").join("one.png");
        let (skin_colour, hat) = (Rgba([1, 2, 3, 255]), Rgba([9, 9, 9, 255]));
        let whole = RgbaImage::from_fn(64, 64, |x, y| match (x, y) {
            (8..16, 8..16) => skin_colour,
            (40, 8) => hat,
            _ => Rgba([0; 4]),
        });
        whole.save_with_format(&skin, ImageFormat::Png).unwrap();
        face(&skin, &to).unwrap();
        let face = image::open(to).unwrap().to_rgba8();
        assert_eq!(face.dimensions(), (8, 8));
        assert_eq!(
            [*face.get_pixel(0, 0), *face.get_pixel(1, 0)],
            [hat, skin_colour]
        );
    }
}
