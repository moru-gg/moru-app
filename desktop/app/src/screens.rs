//! Which screen stands at which place, and what is behind it: the engine, once the folder with the packs is open. In a program
//! that is made for it, the design's own data can be there instead.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyView, App, AppContext, Context, Entity, EntityId, SharedString, Subscription, WeakEntity,
    Window,
};
use moru_accounts::{Accounts, Ais, Within};
use moru_browse::Browse;
use moru_create::Create;
use moru_downloads::Downloads;
use moru_engine::{Asks, Changed, Engine, HandsOver, Kept, Launcher, StartOf};
use moru_export::Export;
use moru_first::First;
use moru_frame::{
    Again, Bar, Desk, Newest, Place, Router, Said, Section, Shell, Side, Tab, before_start,
};
use moru_home::Home;
use moru_import::Import;
use moru_open::Open;
use moru_pack::{PackScreen, VersionsScreen};
use moru_rate::Rates;
use moru_settings::Settings;
use moru_workbench::{Jobs, Reading, Reviews, Workbench, terms::Glossary};

use crate::folder::Folder;

/// What the look over a game's screens shows.
#[cfg(feature = "sample")]
type Checks = Entity<Desk<dyn moru_check::data::Source>>;
/// The engine can't look over them yet.
#[cfg(not(feature = "sample"))]
type Checks = std::convert::Infallible;

pub struct Screens(RefCell<Behind>);

enum Behind {
    /// Nothing is known yet, so this is at every place.
    Folder(Entity<Folder>),
    Desks(Rc<Desks>),
}

impl Screens {
    /// Before the packs of this computer are there.
    pub fn opening(folder: &Path, cx: &mut App) -> Self {
        let folder = cx.new(|cx| Folder::new(folder, cx));
        Self(RefCell::new(Behind::Folder(folder)))
    }

    #[cfg(feature = "sample")]
    pub fn sample(cx: &mut App) -> Self {
        Self(RefCell::new(Behind::Desks(Rc::new(Desks::sample(cx)))))
    }

    /// The folder is open. A window that is there already has to go to its place once more.
    pub fn come(&self, launcher: Launcher, settings: Kept, cx: &mut App) -> Entity<Engine> {
        let engine = cx.new(|cx| Engine::new(launcher, settings, cx));
        let desks = Desks::real(engine.clone(), cx);
        self.0.replace(Behind::Desks(Rc::new(desks)));
        engine
    }

    /// The folder can't be opened.
    pub fn stay_away(&self, why: String, cx: &mut App) {
        if let Behind::Folder(folder) = &*self.0.borrow() {
            folder.update(cx, |folder, cx| folder.stays_closed(why, cx));
        }
    }

    pub fn engine(&self) -> Option<Entity<Engine>> {
        self.desks()?.engine.clone()
    }

    /// How many packs there are to see by now, and whether those are all.
    pub fn packs_seen(&self, cx: &App) -> (usize, bool) {
        self.engine().map_or((0, false), |engine| {
            let engine = engine.read(cx);
            let count = engine.packs().len() + engine.theirs().count();
            (count, engine.knows_packs() && engine.knows_theirs())
        })
    }

    pub fn is_playing(&self, cx: &App) -> bool {
        let engine = self.engine();
        engine.is_some_and(|engine| engine.read(cx).is_playing())
    }

    fn desks(&self) -> Option<Rc<Desks>> {
        match &*self.0.borrow() {
            Behind::Folder(_) => None,
            Behind::Desks(desks) => Some(desks.clone()),
        }
    }

    /// What is there instead of the screens.
    fn folder(&self) -> AnyView {
        match &*self.0.borrow() {
            Behind::Folder(folder) => folder.clone().into(),
            Behind::Desks(_) => unreachable!("there are screens"),
        }
    }
}

impl Router for Screens {
    fn has(&self, place: &Place) -> bool {
        match self.desks() {
            Some(desks) => has(place, desks.check.is_some()),
            None => has(place, false),
        }
    }

    fn knows(&self) -> bool {
        self.desks().is_some()
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        match self.desks() {
            Some(desks) => desks.open(place, shell, window, cx),
            None => self.folder(),
        }
    }

    fn again(&self, place: &Place, screen: &AnyView, how: Again, _: &mut Window, cx: &mut App) {
        if let Some(desks) = self.desks() {
            desks.again(place, screen, how, cx);
        }
    }

    fn turn(&self, place: &Place, screen: &AnyView, to: Side, _: &mut Window, cx: &mut App) {
        if let (Place::Pack(..), Ok(pack)) = (place, screen.clone().downcast::<PackScreen>()) {
            pack.update(cx, |pack, cx| pack.turn(to, cx));
        }
    }

    fn takes(&self, files: &[PathBuf], cx: &mut App) -> bool {
        let engine = self.engine();
        engine.is_some_and(|engine| engine.update(cx, |engine, _| engine.take_by_hand(files)))
    }

    fn downloads(&self, shell: WeakEntity<Shell>, window: &mut Window, cx: &mut App) -> AnyView {
        match self.desks() {
            Some(desks) => cx
                .new(|cx| Downloads::new(desks.downloads.clone(), shell, window, cx))
                .into(),
            None => self.folder(),
        }
    }
}

struct Desks {
    /// None behind the design's data.
    engine: Option<Entity<Engine>>,
    accounts: Entity<Desk<dyn moru_accounts::data::Source>>,
    browse: Entity<Desk<dyn moru_browse::data::Source>>,
    /// None without anything that is true to show there; then nothing leads to it either.
    check: Option<Checks>,
    create: Entity<Desk<dyn moru_create::data::Source>>,
    downloads: Entity<Desk<dyn moru_downloads::data::Source>>,
    /// Tells the bar of the window that is open what is on its way and who plays, and says what the engine has to say.
    follow: RefCell<Option<(EntityId, Vec<Subscription>)>>,
    export: Entity<Desk<dyn moru_export::data::Source>>,
    first: Entity<Desk<dyn moru_first::data::Source>>,
    home: Entity<Desk<dyn moru_home::data::Source>>,
    import: Entity<Desk<dyn moru_import::data::Source>>,
    links: Entity<Desk<dyn moru_open::data::Source>>,
    pack: Entity<Desk<dyn moru_pack::data::Source>>,
    rate: Entity<Desk<dyn moru_rate::data::Source>>,
    settings: Entity<Desk<dyn moru_settings::data::Source>>,
    terms: Entity<Desk<dyn moru_workbench::terms::data::Source>>,
    workbench: Entity<Desk<dyn moru_workbench::data::Source>>,
}

impl Desks {
    /// With what is on this computer.
    fn real(engine: Entity<Engine>, cx: &mut App) -> Self {
        Self {
            accounts: moru_engine::accounts(&engine, cx),
            browse: moru_engine::browse(&engine, cx),
            create: moru_engine::create(&engine, cx),
            downloads: moru_engine::downloads(&engine, cx),
            export: moru_engine::export(&engine, cx),
            first: moru_engine::first(&engine, cx),
            home: moru_engine::home(&engine, cx),
            import: moru_engine::import(&engine, cx),
            links: moru_engine::open(&engine, cx),
            pack: moru_engine::pack(&engine, cx),
            rate: moru_engine::rate(&engine, cx),
            settings: moru_engine::settings(&engine, cx),
            terms: moru_engine::glossary(&engine, cx),
            workbench: moru_engine::workbench(&engine, cx),
            check: None,
            follow: RefCell::default(),
            engine: Some(engine),
        }
    }

    #[cfg(feature = "sample")]
    fn sample(cx: &mut App) -> Self {
        Self {
            engine: None,
            accounts: desk(Box::<moru_accounts::sample::Sample>::default(), cx),
            browse: desk(Box::<moru_browse::sample::Sample>::default(), cx),
            check: Some(desk(Box::<moru_check::sample::Sample>::default(), cx)),
            create: desk(Box::<moru_create::sample::Sample>::default(), cx),
            downloads: desk(Box::<moru_downloads::sample::Sample>::default(), cx),
            follow: RefCell::default(),
            export: desk(Box::<moru_export::sample::Sample>::default(), cx),
            first: desk(Box::<moru_first::sample::Sample>::default(), cx),
            home: desk(Box::<moru_home::sample::Sample>::default(), cx),
            import: desk(Box::<moru_import::sample::Sample>::default(), cx),
            links: desk(Box::<moru_open::sample::Sample>::default(), cx),
            pack: desk(Box::<moru_pack::sample::Sample>::default(), cx),
            rate: desk(Box::<moru_rate::sample::Sample>::default(), cx),
            settings: desk(Box::<moru_settings::sample::Sample>::default(), cx),
            terms: desk(Box::<moru_workbench::terms::sample::Sample>::default(), cx),
            workbench: desk(Box::<moru_workbench::sample::Sample>::default(), cx),
        }
    }

    fn follow(&self, shell: &WeakEntity<Shell>, window: &mut Window, cx: &mut App) {
        let followed = self.follow.borrow().as_ref().map(|(shell, _)| *shell);
        if followed == Some(shell.entity_id()) {
            return;
        }
        let mut follow = vec![
            moru_downloads::follow(&self.downloads, shell.clone(), cx),
            moru_accounts::follow(&self.accounts, shell.clone(), cx),
        ];
        if let Some(engine) = &self.engine {
            follow.extend(hear(engine, shell, cx));
            follow.push(lead(engine, shell, window, cx));
            follow.push(ask(engine, shell, window, cx));
        }
        self.follow.replace(Some((shell.entity_id(), follow)));
    }
}

#[cfg(feature = "sample")]
fn desk<Source: ?Sized + 'static>(source: Box<Source>, cx: &mut App) -> Entity<Desk<Source>> {
    cx.new(|_| Desk::new(source))
}

/// What the engine has to say, and what the bar shows of it, wherever one is in the program.
fn hear(engine: &Entity<Engine>, shell: &WeakEntity<Shell>, cx: &mut App) -> [Subscription; 2] {
    let says = shell.clone();
    let shell = shell.clone();
    let tell = move |engine: &Entity<Engine>, cx: &mut App| {
        let engine = engine.read(cx);
        let (is_offline, translates) = (engine.is_offline(), engine.translations());
        let newest = engine.newest().map(|newest| Newest {
            version: newest.version.clone(),
            is_on: newest.is_on,
        });
        let tell = |bar: &mut Bar| {
            (bar.offline, bar.translates, bar.newest) = (is_offline, translates, newest);
        };
        shell
            .update(cx, |shell, cx| shell.change_bar(tell, cx))
            .ok();
    };
    // The window may be in the middle of being made.
    let (first, of) = (tell.clone(), engine.clone());
    cx.defer(move |cx| {
        first(&of, cx);
        of.update(cx, |engine, cx| engine.say_it_has_moved(cx));
    });
    [
        cx.subscribe(engine, move |_, said: &Said, cx| {
            let said = said.clone();
            says.update(cx, |shell, cx| shell.tell(said, cx)).ok();
        }),
        cx.subscribe(engine, move |engine, changed: &Changed, cx| {
            use Changed::{Network, Newest, Translating};
            if matches!(changed, Network | Newest | Translating) {
                tell(&engine, cx)
            }
        }),
    ]
}

/// What there is to do in the official launcher is said on the pack's page, wherever somebody has asked to play it.
fn lead(
    engine: &Entity<Engine>,
    shell: &WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    let shell = shell.clone();
    window.subscribe(engine, cx, move |_, HandsOver(pack), window, cx| {
        go_to(pack, &shell, window, cx)
    })
}

fn go_to(pack: &SharedString, shell: &WeakEntity<Shell>, window: &mut Window, cx: &mut App) {
    let go = |shell: &mut Shell, cx: &mut Context<Shell>| {
        if !matches!(shell.place(), Place::Pack(id, _) if id == pack) {
            shell.go(Place::Pack(pack.clone(), Tab::Worlds), window, cx);
        }
    };
    shell.update(cx, go).ok();
}

/// Asks whether a pack gets Mangchi before it starts for the first time, wherever somebody has asked to play it: on the pack's
/// page, so that it is clear which one is meant. Escape and the cross drop the start.
fn ask(
    engine: &Entity<Engine>,
    shell: &WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    let shell = shell.clone();
    let show = move |engine: &Entity<Engine>, window: &mut Window, cx: &mut App| {
        let start = engine.update(cx, |engine, _| engine.unanswered());
        let Some(start) = start else { return };
        let packs = match &start.of {
            StartOf::Game { pack, .. } => {
                go_to(pack, &shell, window, cx);
                None
            }
            StartOf::Official { packs } => Some(packs.len()),
        };
        let (offer, engine) = (start.offer.clone(), engine.clone());
        let go_on = move |answer, cx: &mut App| {
            engine.update(cx, |engine, cx| engine.go_on_starting(start, answer, cx))
        };
        let question = before_start(offer, packs, shell.clone(), go_on, cx);
        // It may lie behind others, when a shortcut or a pack that has just come starts the game.
        window.activate_window();
        shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    };
    // A start may have waited for this window, which may be in the middle of being made.
    let (first, of) = (show.clone(), engine.clone());
    window.defer(cx, move |window, cx| first(&of, window, cx));
    window.subscribe(engine, cx, move |engine, _: &Asks, window, cx| {
        show(&engine, window, cx)
    })
}

/// Whether there is a screen for a place.
fn has(place: &Place, checks: bool) -> bool {
    match place {
        Place::Check => checks,
        Place::Ais => false,
        _ => true,
    }
}

impl Desks {
    /// Something may have changed in the folders since a screen was left, which nobody looks at then.
    fn again(&self, place: &Place, screen: &AnyView, how: Again, cx: &mut App) {
        match place {
            Place::Home => {
                if let Ok(home) = screen.clone().downcast::<Home>() {
                    home.update(cx, |home, cx| home.come_again(how, cx));
                }
            }
            Place::Pack(..) => {
                if let Ok(pack) = screen.clone().downcast::<PackScreen>() {
                    pack.update(cx, |pack, cx| pack.come_again(cx));
                }
            }
            Place::Translate(_) => {
                if let Ok(workbench) = screen.clone().downcast::<Workbench>() {
                    workbench.update(cx, |workbench, cx| workbench.come_again(cx));
                }
            }
            Place::Jobs => {
                if let Ok(jobs) = screen.clone().downcast::<Jobs>() {
                    jobs.update(cx, |jobs, cx| jobs.come_again(cx));
                }
            }
            Place::Review(None) => {
                if let Ok(reviews) = screen.clone().downcast::<Reviews>() {
                    reviews.update(cx, |reviews, cx| reviews.come_again(cx));
                }
            }
            Place::Review(Some(_)) => {
                if let Ok(reading) = screen.clone().downcast::<Reading>() {
                    reading.update(cx, |reading, cx| reading.come_again(cx));
                }
            }
            Place::Terms => self.terms.update(cx, |desk, cx| {
                desk.act(cx, |source| {
                    source.act(moru_workbench::terms::data::Act::Come)
                })
            }),
            Place::Settings(section) => self.settings.update(cx, |desk, cx| {
                desk.act(cx, |source| {
                    source.act(moru_settings::data::Act::Look(*section))
                })
            }),
            _ => {}
        }
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        self.follow(&shell, window, cx);
        match place {
            Place::First(link) => {
                let desks = moru_first::Desks {
                    first: self.first.clone(),
                    packs: self.home.clone(),
                    accounts: self.accounts.clone(),
                };
                cx.new(|cx| First::new(desks, shell, link.clone(), window, cx))
                    .into()
            }
            Place::Home => cx
                .new(|cx| Home::new(self.home.clone(), shell, window, cx))
                .into(),
            Place::Pack(id, tab) => cx
                .new(|cx| {
                    let (desk, rate) = (self.pack.clone(), self.rate.clone());
                    let rates =
                        cx.new(|cx| Rates::new(rate, shell.clone(), id.clone(), window, cx));
                    PackScreen::new(desk, rates, shell, id.clone(), *tab, window, cx)
                })
                .into(),
            Place::Versions(id, to) => cx
                .new(|cx| {
                    VersionsScreen::new(
                        self.pack.clone(),
                        shell,
                        id.clone(),
                        to.clone(),
                        window,
                        cx,
                    )
                })
                .into(),
            Place::Translate(id) => {
                let (desk, accounts) = (self.workbench.clone(), self.accounts.clone());
                let id = id.clone();
                cx.new(|cx| Workbench::new(desk, accounts, shell, id, window, cx))
                    .into()
            }
            Place::Open(link) => cx
                .new(|cx| Open::new(link.clone(), self.links.clone(), shell, window, cx))
                .into(),
            Place::Browse => cx
                .new(|cx| Browse::new(self.browse.clone(), shell, window, cx))
                .into(),
            Place::Import => cx
                .new(|cx| Import::new(self.import.clone(), shell, cx))
                .into(),
            Place::Export(id) => cx
                .new(|cx| Export::new(self.export.clone(), shell, id.clone(), cx))
                .into(),
            Place::Create => cx
                .new(|cx| Create::new(self.create.clone(), shell, window, cx))
                .into(),
            Place::Check => match &self.check {
                #[cfg(feature = "sample")]
                Some(check) => cx
                    .new(|cx| moru_check::CheckScreen::new(check.clone(), shell, cx))
                    .into(),
                #[cfg(not(feature = "sample"))]
                Some(never) => match *never {},
                None => self.open(&Place::Home, shell, window, cx),
            },
            Place::Accounts => cx
                .new(|cx| Accounts::new(self.accounts.clone(), shell, cx))
                .into(),
            Place::Settings(Section::Ais) => cx
                .new(|cx| Ais::new(self.accounts.clone(), shell, Within::Settings, window, cx))
                .into(),
            Place::Settings(section) => cx
                .new(|cx| Settings::new(self.settings.clone(), shell, *section, window, cx))
                .into(),
            Place::Jobs => cx
                .new(|cx| Jobs::new(self.workbench.clone(), shell, window, cx))
                .into(),
            Place::Review(None) => cx
                .new(|cx| Reviews::new(self.workbench.clone(), shell, window, cx))
                .into(),
            Place::Review(Some(job)) => cx
                .new(|cx| Reading::new(self.workbench.clone(), shell, job.clone(), window, cx))
                .into(),
            Place::Terms => cx
                .new(|cx| Glossary::new(self.terms.clone(), shell, window, cx))
                .into(),
            Place::Ais => self.open(&Place::Home, shell, window, cx),
        }
    }
}
