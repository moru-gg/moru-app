//! Who plays, and who shares and makes translations.

mod ais;

use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
};

use gpui::{App, Context, Entity, SharedString};
use image::ImageFormat;
use moru_accounts::data::{Accounts, Act, Member, Player, Refusal, SignIn, Source};
use moru_frame::{Answer, Desk, is_korean};
use moru_launcher::{
    Account, AccountError, CancellationToken, Error, Official, Refusal as Why, SignIn as Shown, Way,
};
use tokio::sync::mpsc::unbounded_channel;
use uuid::Uuid;

pub(crate) use self::ais::{ais, called};
use crate::{
    Ask, Changed, Engine, Job, Shows, connect,
    ground::{spawn, threads},
    mangchi::remember,
    words,
};

const FAMILY: &str = "https://account.microsoft.com/family";

/// Mojang has to let moru sign anybody in, and hasn't yet: until then every attempt would end with that. Whoever wants to
/// try it all the same says so.
static LETS_US_SIGN_IN: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("MORU_SIGN_IN").is_some());

/// Somebody who is signing in with Microsoft, and what is known of those who have.
#[derive(Default)]
pub(crate) struct Signing {
    stands: SignIn,
    cancel: CancellationToken,
    /// The pictures of their faces, by their ids.
    faces: HashMap<String, SharedString>,
}

pub fn accounts(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Accounts, Changed::Network, Changed::Settings];
    connect::<dyn Source, _>(engine, cx, of, known, |shows, ask| {
        Box::new(Known { shows, ask })
    })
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
            Act::PlayOfficially => engine.play_officially(cx),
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
            Act::GiveKey(ai, given) => {
                let server = given
                    .server
                    .map(|(address, model)| (address.into(), model.into()));
                engine.give_key(&ai, given.key.into(), server, cx)
            }
            Act::CancelConnecting => engine.cancel_connecting(cx),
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
        sign_in: engine.signing.stands.clone(),
        can_sign_in: *LETS_US_SIGN_IN,
        moru,
        joins_moru: engine.joins.is_some(),
        ais: ais::ais(engine),
        looking: !engine.knows_ais(),
        connecting: ais::connecting(engine),
        offline: engine.is_offline(),
        for_experts: engine.settings.now().shows_all,
    }
}

fn players(engine: &Engine) -> Vec<Player> {
    let all = engine.accounts.accounts();
    all.iter()
        .enumerate()
        .map(|(at, account)| Player {
            id: account.uuid.clone().into(),
            name: account.name.clone().into(),
            head: engine.signing.faces.get(&account.uuid).cloned(),
            in_use: at == 0,
            signed_out: account
                .sign_in_again
                .then(|| "Microsoft: invalid_grant".into()),
        })
        .collect()
}

/// What stands between an account and the game, and the raw reason if there is one.
fn refused(error: &AccountError) -> (Refusal, SharedString) {
    let mut details = SharedString::default();
    let why = match error {
        AccountError::NotOwned => Refusal::NoGame,
        AccountError::NoName => Refusal::NoName,
        AccountError::NotYet => Refusal::NotYet,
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
    let skin = image::open(skin).ok()?.to_rgba8();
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
    /// Who can play here. Without anybody packs are played through the official launcher.
    pub(crate) fn who_plays(&self) -> Option<Arc<dyn moru_launcher::Accounts>> {
        #[cfg(feature = "test-player")]
        if let Ok(name) = std::env::var("MORU_PLAY_AS") {
            return Some(Arc::new(stranger::Stranger(name)));
        }
        match self.accounts.accounts().is_empty() {
            true => None,
            false => Some(self.accounts.clone()),
        }
    }

    /// All who have signed in to play.
    pub(crate) fn players(&self) -> Vec<Account> {
        self.accounts.accounts()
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
                self.say(words::signed_in(&account.name, cx), cx);
                self.look_at_faces(cx);
                SignIn::None
            }
            Err(AccountError::Cancelled) => SignIn::None,
            Err(error) => {
                log::warn!("nobody was signed in: {error:?}");
                let (why, details) = refused(&error);
                SignIn::Refused { why, details }
            }
        };
        cx.emit(Changed::Accounts);
        // Who shows a refusal may be waiting in the browser.
        cx.activate(true);
    }

    fn stop_signing_in(&mut self, cx: &mut Context<Self>) {
        self.signing.cancel.cancel();
        self.signing.stands = SignIn::None;
        cx.emit(Changed::Accounts);
    }

    fn play_as(&mut self, uuid: String, cx: &mut Context<Self>) {
        let accounts = self.accounts.clone();
        let prefer = async move || accounts.prefer(&uuid).await;
        self.work(prefer, cx, Self::have_accounts_changed);
    }

    fn sign_out(&mut self, uuid: String, cx: &mut Context<Self>) {
        let accounts = self.accounts.clone();
        let leave = async move || accounts.sign_out(&uuid).await;
        self.work(leave, cx, Self::have_accounts_changed);
    }

    fn have_accounts_changed(&mut self, done: Result<(), AccountError>, cx: &mut Context<Self>) {
        if let Err(error) = done {
            log::warn!("the accounts are as they were: {error:?}");
            self.say(words::NOT_LEFT.say(cx), cx);
        }
        self.leave_unplayed(cx);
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

    /// The official launcher isn't here; its page says how to get it.
    pub(crate) fn get_official(&mut self, cx: &mut Context<Self>) {
        self.say(words::NO_OFFICIAL.say(cx), cx);
        Self::open_official_page(cx);
    }

    pub(crate) fn open_official_page(cx: &App) {
        cx.open_url(match is_korean(cx) {
            true => "https://www.minecraft.net/ko-kr/download",
            false => "https://www.minecraft.net/en-us/download",
        });
    }

    /// Has the official launcher play all packs. As with a start of one, it is asked about Mangchi first.
    fn play_officially(&mut self, cx: &mut Context<Self>) {
        if self.moving().is_some() || Official::find().is_none() {
            return self.hand_over_all(Vec::new(), None, cx);
        }
        let whole = self.packs().iter().filter(|pack| !pack.is_new());
        let asked = whole.filter(|pack| self.asks_mangchi(&pack.record.version(), cx));
        let asked = asked.map(|pack| pack.record.id.clone()).collect();
        self.ask_about_all(asked, cx);
    }

    /// Puts all packs among those of the official launcher, and opens it. `answer` is what was only just said about Mangchi, of
    /// the packs in `asked`.
    pub(crate) fn hand_over_all(
        &mut self,
        asked: Vec<String>,
        answer: Option<Answer>,
        cx: &mut Context<Self>,
    ) {
        // It would be written into the place all of it is leaving.
        if self.moving().is_some() {
            return self.say(words::MOVING.say(cx), cx);
        }
        let Some(official) = Official::find() else {
            return self.get_official(cx);
        };
        let whole = self.packs().iter().filter(|pack| !pack.is_new());
        let packs: Vec<_> = whole.map(|pack| pack.record.id.clone()).collect();
        let (to, settling) = (official.clone(), self.settling(cx));
        let without = Arc::new(Mutex::new(Vec::new()));
        let missed = without.clone();
        let answered: Arc<[String]> = asked.into();
        let look_at = {
            let answered = answered.clone();
            move |engine: &mut Self, cx: &mut Context<Self>| {
                for id in &*answered {
                    engine.look_at(id, cx);
                    engine.find_translations(id, cx);
                }
            }
        };
        let look_anyway = look_at.clone();
        let job = Job::new("", words::OFFICIAL.to_owned(), async move |worker| {
            if let Some(answer) = answer {
                remember(&worker.launcher, &answered, answer).await?;
            }
            for (at, id) in packs.iter().enumerate() {
                let part = 100. / packs.len() as f32;
                worker.share(at, at as f32 * part, (at + 1) as f32 * part);
                let (tell, cancel) = (worker.tell(), &worker.cancel);
                // What was translated is in the game one way, whoever starts it.
                settling.settle(id, cancel).await;
                let handed = worker.launcher.hand_over(id, &to, tell, cancel).await?;
                let why = handed.map(|why| (id.clone(), why.to_string()));
                missed.lock().expect("nobody panics with it").extend(why);
            }
            Ok::<_, Error>(())
        });
        self.begin(
            job.then(move |engine, _, cx| {
                look_at(engine, cx);
                let without = std::mem::take(&mut *without.lock().expect("nobody panics with it"));
                for (id, why) in without {
                    engine.lacks_mangchi(&id, why.into(), cx);
                }
                let words = match official.open() {
                    true => words::OFFICIAL_IS_OPEN,
                    false => words::NO_OFFICIAL,
                };
                engine.say(words.say(cx), cx);
            })
            .failed(move |engine, error, cx| {
                look_anyway(engine, cx);
                engine.say(words::error(error, cx), cx)
            }),
            cx,
        );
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
