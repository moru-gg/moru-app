//! A pack's game, as its page tells of it.

use std::{path::Path, time::Duration};

use gpui::{Context, SharedString};
use moru_frame::Folder;
use moru_launcher::{self as launcher, AccountError, Control, Door, Remedy, last_lines};
use moru_pack::data::{Game, Kind, Trouble};

use super::{MB, Page};
use crate::{Changed, Engine, Phase, ground::spawn, play::clock, words};

const GB: u64 = 1024 * MB;
/// How often it is looked how much memory a game takes: often enough to be true, seldom enough to cost it nothing.
const MEASURED: Duration = Duration::from_secs(10);
/// What the game writes while it runs, from its folder on.
const LOG: &str = "logs/latest.log";
/// How many of the last lines are shown: what went wrong is said last.
const LINES: usize = 40;

/// What only somebody who looks at the page wants to know of the game.
#[derive(Default)]
pub(super) struct Watch {
    is_watched: bool,
    /// Which game it is that is watched: who looked at the one before may still be about to look again.
    turn: u32,
    /// None before somebody has looked.
    memory_mb: Option<u64>,
    /// The last it wrote before it ended badly.
    log: SharedString,
}

fn gigabytes(mb: u32) -> u32 {
    (f64::from(mb) / 1024.).round() as u32
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Whose graphics a driver is for, and where that maker has newer ones.
fn maker(driver: &str) -> Option<(SharedString, SharedString)> {
    let driver = driver.to_ascii_lowercase();
    let begins = |all: &[&str]| all.iter().any(|start| driver.starts_with(start));
    let (maker, page) = if begins(&["nv", "libnvidia"]) {
        ("NVIDIA", "https://www.nvidia.com/drivers")
    } else if begins(&["ati", "amd", "radeon"]) {
        ("AMD", "https://www.amd.com/support")
    } else if begins(&["ig", "iris"]) {
        (
            "Intel",
            "https://www.intel.com/content/www/us/en/support/detect.html",
        )
    } else {
        return None;
    };
    Some((maker.into(), page.into()))
}

/// What the game of a pack is doing. Whoever has been on its page knows more of it.
pub(super) fn game(engine: &Engine, pack: &crate::Pack, page: Option<&Page>) -> Game {
    let watch = page.map(|page| &page.game);
    if let Some(since) = pack.plays_since() {
        return Game::Running {
            since: clock(since),
            memory: watch.and_then(|watch| {
                let taken = watch.memory_mb?;
                let given = engine.in_force(pack).memory;
                let given = given.own.unwrap_or(given.usual).mb?;
                Some(((taken * MB) as f32 / GB as f32, gigabytes(given)))
            }),
        };
    }
    match &pack.phase {
        Phase::Off => Game::Off,
        Phase::HandedOver => Game::HandedOver,
        Phase::NoLauncher => Game::NoLauncher,
        Phase::Nobody { missed, .. } if engine.players().is_empty() => {
            let (why, then) = missed.as_ref().map(words::no_player).unzip();
            Game::Nobody {
                why: why.map(Into::into),
                then: then.flatten().map(Into::into),
            }
        }
        // Somebody has signed in since, for something else.
        Phase::Nobody { .. } => Game::Off,
        Phase::Starting(_) | Phase::Running { .. } => {
            let far = pack.starting();
            let comes = far.as_ref().is_some_and(|far| far.megabytes.is_some());
            match pack.start.as_ref().is_some_and(|start| start.hands_over) {
                true if !comes => Game::Opening,
                _ => Game::Starting(far),
            }
        }
        Phase::Trouble(trouble) => Game::Crashed {
            trouble: Mods::of(page).told(trouble, pack),
            log: watch.map(|watch| watch.log.clone()).unwrap_or_default(),
            seeks: pack.seeks_remedy,
        },
        Phase::NoStart(why) => Game::Crashed {
            trouble: Trouble::NoStart { why: why.clone() },
            log: SharedString::default(),
            seeks: false,
        },
        Phase::NoPlayer(why) => {
            let (what, then) = words::no_player(why);
            Game::Crashed {
                trouble: Trouble::NoPlayer {
                    why: what.into(),
                    then: then.map(Into::into),
                    // Of the others it isn't the account that is in the way.
                    signs_in: !matches!(
                        why,
                        AccountError::Offline
                            | AccountError::TooOften
                            | AccountError::Unkept { .. }
                    ),
                },
                log: SharedString::default(),
                seeks: false,
            }
        }
    }
}

/// The mods of a pack, by what a person calls them. There are none where nobody has read them yet.
struct Mods<'a>(&'a [launcher::Content]);

impl<'a> Mods<'a> {
    fn of(page: Option<&'a Page>) -> Self {
        Self(page.map_or(&[], |page| &page.contents[Kind::Mods as usize].all[..]))
    }

    /// By one of the names it has among mods. One that isn't there has only that.
    fn called(&self, id: &str) -> SharedString {
        let mut mods = self.0.iter();
        let known = mods.find(|one| one.ids.iter().any(|own| own == id));
        known.map_or(id, |known| &known.name).to_owned().into()
    }

    /// By its file.
    fn in_file(&self, path: &Path) -> SharedString {
        let file = name(path);
        let mut mods = self.0.iter();
        let known = mods.find(|one| name(one.path.as_ref()) == file);
        known.map_or(file, |known| known.name.clone()).into()
    }

    /// Why it ended, in what a person knows the parts of a pack by.
    fn told(&self, trouble: &launcher::Trouble, pack: &crate::Pack) -> Trouble {
        let (record, remedy) = (&pack.record, pack.remedy.as_ref());
        let can = remedy.is_some();
        let enough = match remedy {
            Some(Remedy::Memory { mb }) => Some(gigabytes(*mb)),
            _ => None,
        };
        match trouble {
            launcher::Trouble::Memory { had_mb } => Trouble::Memory {
                given: gigabytes(*had_mb),
                enough,
            },
            launcher::Trouble::TooMuchMemory { had_mb } => Trouble::TooMuchMemory {
                given: gigabytes(*had_mb),
                enough,
            },
            launcher::Trouble::MissingMods(missing) => {
                // One that only has it inside isn't it.
                let called = |missing: &launcher::MissingMod| {
                    let itself = self
                        .0
                        .iter()
                        .find(|one| one.ids.first() == Some(&missing.id));
                    let name = itself.map_or(missing.called(), |one| &one.name);
                    name.to_owned().into()
                };
                Trouble::Missing {
                    mods: missing.iter().map(called).collect(),
                    can,
                }
            }
            launcher::Trouble::TwiceTheSame { id, .. } => Trouble::Twice {
                name: self.called(id),
                can,
            },
            launcher::Trouble::BrokenFile { path } => Trouble::Broken {
                name: self.in_file(path),
                can,
            },
            launcher::Trouble::WrongLoader { path, loader } => Trouble::WrongLoader {
                name: self.in_file(path),
                theirs: loader.map(|loader| loader.name().into()),
                ours: record
                    .loader
                    .as_ref()
                    .map_or("Minecraft", |loader| loader.kind.name())
                    .into(),
                can,
            },
            launcher::Trouble::WrongJava { needs } => Trouble::Java {
                needs: *needs,
                can,
                is_here: matches!(remedy, Some(Remedy::OwnJava { is_here: true })),
            },
            launcher::Trouble::Refused { said } => Trouble::Arguments {
                said: said.clone().into(),
                // The pack's maker may have given it some, which are put right where one's own would be.
                is_own: record.own_java_args.is_some() || !record.java_args.is_empty(),
            },
            launcher::Trouble::Command { said } => Trouble::Command {
                said: said.clone().into(),
                is_own: record.before.is_some(),
            },
            launcher::Trouble::Graphics { driver } => Trouble::Graphics {
                page: driver.as_deref().and_then(maker),
            },
            launcher::Trouble::Mod { id } => Trouble::Mod {
                name: self.called(id),
                can,
            },
            launcher::Trouble::Unknown => Trouble::Unknown,
        }
    }
}

impl Engine {
    /// Starts a pack, or goes straight into one of its worlds or onto one of its servers.
    pub(super) fn enter(&mut self, id: &str, place: Option<&str>, cx: &mut Context<Self>) {
        let door = place.and_then(|place| self.places(id)?.door(place));
        self.play(id, door.unwrap_or(Door::Title), cx);
    }

    /// What the world or the server is called that a game goes straight into.
    pub(crate) fn name_behind(&self, id: &str, door: &Door) -> Option<SharedString> {
        let seen = self.places(id).and_then(|places| places.name_behind(door));
        seen.or_else(|| {
            let last = self.pack(id)?.last()?;
            (last.door == *door).then_some(last.name)
        })
    }

    /// Follows the games of all packs whose pages are kept, for as long as they run.
    pub(super) fn watch_games(&mut self, cx: &mut Context<Self>) {
        let pages = self.pages.all.iter().filter_map(|page| {
            let phase = self.pack(&page.id).map(|pack| &pack.phase);
            let is_on = matches!(phase, Some(Phase::Running { .. }));
            (is_on != page.game.is_watched).then(|| (page.id.clone(), is_on))
        });
        let pages: Vec<_> = pages.collect();
        for (id, is_on) in pages {
            if let Some(page) = self.page_mut(&id) {
                page.game = Watch {
                    is_watched: is_on,
                    turn: page.game.turn + 1,
                    ..Watch::default()
                };
                cx.emit(Changed::Page);
            }
            if is_on {
                self.watch_game(id, cx);
            }
        }
    }

    /// Looks how much memory the game takes, for as long as there is one.
    fn watch_game(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(turn) = self.page(&id).map(|page| page.game.turn) else {
            return;
        };
        cx.spawn(async move |engine, cx| {
            loop {
                let game = engine.update(cx, |engine, _| engine.looked_at(&id, turn));
                let Ok(Some(control)) = game else {
                    break;
                };
                let taken = spawn(async move || control.memory_mb().await).await;
                let taken = taken.ok().flatten();
                engine
                    .update(cx, |engine, cx| engine.takes_memory(&id, taken, cx))
                    .ok();
                cx.background_executor().timer(MEASURED).await;
            }
        })
        .detach();
    }

    /// None once this game is over, or its page has gone.
    fn looked_at(&self, id: &str, turn: u32) -> Option<Control> {
        let Phase::Running { control, .. } = &self.pack(id)?.phase else {
            return None;
        };
        (self.page(id)?.game.turn == turn).then(|| control.clone())
    }

    fn takes_memory(&mut self, id: &str, taken: Option<u64>, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            page.game.memory_mb = taken;
            cx.emit(Changed::Page);
        }
    }

    /// Reads what the game said last, if that says why it ended.
    pub(crate) fn read_log(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(page) = self.page_mut(id) else {
            return;
        };
        page.game.log = SharedString::default();
        let pack = self.pack(id);
        let pack = pack.filter(|pack| matches!(pack.phase, Phase::Trouble(_)));
        let Some(log) = pack.and_then(|pack| pack.log.clone()) else {
            return;
        };
        self.ask_about(
            id,
            async move |_, _| last_lines(&log, LINES).unwrap_or_default(),
            cx,
            |engine, id, log, _| {
                if let Some(page) = engine.page_mut(id) {
                    page.game.log = log.into();
                }
            },
        );
    }

    pub(crate) fn open_log(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let latest = || self.launcher.game_folder(&pack.record).join(LOG);
        let log = pack.log.clone().unwrap_or_else(latest);
        match log.is_file() {
            true => cx.open_with_system(&log),
            // Nothing has been written yet.
            false => self.open_folder(id, Folder::Game, cx),
        }
    }
}
