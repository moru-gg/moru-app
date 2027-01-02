//! The one owner of everything the screens show, and what does what they ask for.
//!
//! [`Engine`] lives on the window's thread and holds what is known. Whatever takes longer than a frame is done on threads of
//! its own ([`Engine::work`], [`Engine::begin`]) and comes back whole. A screen sees none of this: its `Source` has a value
//! that was made for it and hands closures back ([`connect`]).

mod accounts;
mod browse;
mod by_hand;
mod closes;
mod connect;
mod create;
mod curseforge_key;
mod downloads;
mod dressing;
mod elsewhere;
mod export;
mod finding;
mod first;
mod games;
mod ground;
mod home;
mod import;
mod install;
mod jobs;
mod later;
mod look;
mod mangchi;
mod network;
mod offered;
mod open;
mod pack;
mod packs;
mod pictures;
mod play;
mod projects;
mod rate;
mod renewal;
pub mod settings;
mod shared;
mod shares;
mod showing;
mod tend;
mod words;
mod workbench;

use std::{path::Path, rc::Rc, sync::Arc};

use gpui::{App, Context, EventEmitter, SharedString, Window};
use moru_frame::{Folder, Said};
use moru_launcher::Microsoft;
pub use moru_launcher::{Launcher, Process, TRY, shortcut_folders};
use moru_web_client::WebClient;
use tokio::task::JoinHandle;

pub use accounts::{SIGN_OUT, accounts, sign_out_all};
pub use browse::browse;
pub use connect::{Ask, Shows, connect};
pub use create::create;
pub use curseforge_key::has_curseforge_key;
pub use downloads::downloads;
pub use export::export;
pub use first::first;
pub use games::About;
pub use ground::{Ground, Opened, log_files};
pub use home::home;
pub use import::import;
pub use jobs::{Far, Job, JobId, Progress, Worker};
pub use look::{Behind, Look};
pub use mangchi::{Asks, Unanswered, mangchi_inside};
pub use open::open;
pub use pack::pack;
pub use packs::{Last, Pack, Phase};
pub use pictures::Gallery;
pub use play::{Game, HandsOver};
pub use rate::{Tally, rate};
pub use renewal::{Newest, Waits, this_moru};
pub use settings::{Kept, Settings, Spot, settings};
pub use translator::APP_ID;
pub use workbench::{
    Chosen, can_read_what_is_here, chosen_before, glossary, left_by_its_window, workbench,
};

use accounts::Signing;
use browse::Catalogs;
use create::Making;
use dressing::Dressing;
use elsewhere::Elsewhere;
use export::Exports;
use first::Begins;
use games::Games;
use import::Importing;
use jobs::Jobs;
use later::Later;
use mangchi::Wish;
use network::Network;
use offered::Offered;
use open::Links;
use pack::Pages;
use packs::Packs;
use pictures::Pictures;
use projects::Projects;
use rate::Rates;
use settings::{Javas, PackFolder, Trash, Ways};
use shares::Shares;
use workbench::Translating;

pub struct Engine {
    launcher: Launcher,
    ask: Ask,
    packs: Packs,
    pages: Pages,
    catalogs: Catalogs,
    elsewhere: Elsewhere,
    importing: Importing,
    exports: Exports,
    games: Games,
    /// The pack the person is making.
    making: Option<Making>,
    wish: Wish,
    /// Who has signed in with Microsoft.
    accounts: Arc<Microsoft>,
    signing: Signing,
    begins: Begins,
    /// The attempt to connect moru.gg that waits for the browser.
    joins: Option<String>,
    jobs: Jobs,
    later: Later,
    links: Links,
    network: Network,
    /// A newer moru that is here.
    newest: Option<Newest>,
    is_newest: bool,
    pictures: Pictures,
    dressing: Dressing,
    projects: Projects,
    rates: Rates,
    settings: Kept,
    advanced: settings::Advanced,
    ways: Ways,
    javas: Javas,
    folder: PackFolder,
    trash: Trash,
    shares: Shares,
    /// moru.gg, for what anybody may ask it.
    site: Arc<WebClient>,
    translating: Translating,
    offered: Offered,
}

/// What is different now. A screen names those it is made of, and is only drawn again when what it shows is another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// The packs, or how one of them is.
    Packs,
    /// What other launchers have.
    Elsewhere,
    /// A game that runs does so for a second longer.
    Clock,
    /// Something on its way.
    Work,
    /// A picture from the network is there.
    Pictures,
    /// Something is known now about what is on a site.
    Projects,
    /// The versions of the game and of its loaders.
    Games,
    /// What was given to be brought in.
    Import,
    /// What there is in a pack to give away.
    Export,
    /// What was found on Modrinth or CurseForge.
    Catalog,
    /// What there is in a pack that somebody looks at.
    Page,
    /// Who plays, and who translates.
    Accounts,
    /// Whether there is a network.
    Network,
    /// A newer moru is here, or takes this one's place.
    Newest,
    /// How far a translation is, or what is known of it.
    Translating,
    /// Where a link has led.
    Links,
    /// How packs start, which Javas there are, or where everything is.
    Settings,
}

impl Changed {
    /// For what goes for every screen.
    const ALL: [Self; 17] = [
        Self::Packs,
        Self::Elsewhere,
        Self::Clock,
        Self::Work,
        Self::Pictures,
        Self::Projects,
        Self::Games,
        Self::Import,
        Self::Export,
        Self::Catalog,
        Self::Page,
        Self::Accounts,
        Self::Network,
        Self::Newest,
        Self::Translating,
        Self::Links,
        Self::Settings,
    ];
}

/// Shows a folder in the system's own window for that. Written with its end it can't be anything else: Windows has names
/// without one stand for a file first.
fn show_folder(folder: &Path, cx: &App) {
    cx.open_with_system(&folder.join(""));
}

impl EventEmitter<Changed> for Engine {}

/// For the window, which makes room for a game.
impl EventEmitter<Game> for Engine {}

/// Something to be said whatever screen is on.
impl EventEmitter<Said> for Engine {}

impl Engine {
    pub fn new(launcher: Launcher, settings: Kept, cx: &mut Context<Self>) -> Self {
        let (ask, mut asked) = Ask::new();
        cx.spawn(async move |engine, cx| {
            while let Some(deed) = asked.recv().await {
                if engine.update(cx, |engine, cx| deed(engine, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut engine = Self {
            accounts: Arc::new(launcher.microsoft()),
            signing: Signing::default(),
            begins: Begins::default(),
            pictures: Pictures::new(&launcher, ask.clone()),
            dressing: Dressing::default(),
            launcher,
            ask,
            packs: Packs::default(),
            pages: Pages::default(),
            catalogs: Catalogs::default(),
            elsewhere: Elsewhere::default(),
            importing: Importing::default(),
            exports: Exports::default(),
            games: Games::default(),
            making: None,
            wish: Wish::default(),
            joins: None,
            jobs: Jobs::default(),
            later: Later::default(),
            links: Links::default(),
            network: Network::default(),
            newest: None,
            is_newest: false,
            projects: Projects::default(),
            rates: Rates::default(),
            settings,
            advanced: settings::Advanced::default(),
            ways: Ways::default(),
            javas: Javas::default(),
            folder: PackFolder::default(),
            trash: Trash::default(),
            shares: Shares::default(),
            site: Arc::new(ground::site()),
            translating: Translating::default(),
            offered: Offered::default(),
        };
        // Who has chosen no language for translations gets them in that of the program.
        let this = cx.weak_entity();
        let follow = move |cx: &mut App| {
            this.update(cx, |engine, cx| engine.count_next(cx)).ok();
        };
        moru_frame::follow(cx, follow).detach();
        engine.learn_wish(cx);
        engine.look_at_faces(cx);
        engine.look_at_packs(cx);
        engine.wake_translator(cx);
        engine.tend_in_a_while(cx);
        Self::complete_in_a_while(cx);
        engine.await_newer_moru(cx);
        engine
    }

    pub fn launcher(&self) -> &Launcher {
        &self.launcher
    }

    /// Does `work` on the engine's threads, and `then` what comes of it, back here.
    pub fn work<Done: Send + 'static>(
        &self,
        work: impl AsyncFnOnce() -> Done + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Done, &mut Context<Self>) + 'static,
    ) {
        Self::after(ground::spawn(work), cx, then);
    }

    /// Does `then` with what comes of `work`, which is under way already.
    fn after<Done: Send + 'static>(
        work: JoinHandle<Done>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Done, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |engine, cx| {
            // What has panicked is in the log.
            if let Ok(done) = work.await {
                engine.update(cx, |engine, cx| then(engine, done, cx)).ok();
            }
        })
        .detach();
    }

    /// Shows one of a pack's folders in the system's own window for that. The game makes some of them only when it needs them.
    pub fn open_folder(&self, id: &str, folder: Folder, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let game = self.launcher.game_folder(&pack.record);
        let name = pack.record.name.clone();
        let make = async move || {
            let inside = game.join(folder.name());
            match std::fs::create_dir_all(&inside) {
                Ok(()) => (inside, folder),
                Err(_) => (game, Folder::Game),
            }
        };
        self.work(make, cx, move |engine, (path, folder), cx| {
            show_folder(&path, cx);
            // The system's window may come up behind this one, or take a while.
            engine.say(words::folder_is_open(&name, folder, cx), cx);
        });
    }

    pub fn say(&self, words: impl Into<SharedString>, cx: &mut Context<Self>) {
        cx.emit(Said::from(words.into()));
    }

    /// The same of something that `undo` takes back.
    pub(crate) fn say_with_undo(
        &self,
        words: SharedString,
        undo: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let engine = cx.weak_entity();
        let undo = move |_: &mut Window, cx: &mut App| {
            engine.update(cx, |engine, cx| undo(engine, cx)).ok();
        };
        cx.emit(Said {
            words,
            undo: Some(Rc::new(undo)),
        });
    }
}
