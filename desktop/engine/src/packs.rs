//! The packs here: what their records say, what was done in them last, and how they are.

use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};
use moru_frame::{Closing, Now, pack_menu::Holds};
use moru_launcher::{
    self as launcher, AccountError, CancellationToken, Coming, Control, Door, Error, Instance,
    Launcher, Loading, Remedy, Speaks, Trouble,
};

use crate::{
    Changed, Engine,
    jobs::Far,
    look::{self, Look},
    shared::{self, Note},
};

#[derive(Default)]
pub(crate) struct Packs {
    /// The one played last comes first.
    all: Vec<Pack>,
    /// Whether they have been looked for at all.
    are_known: bool,
    /// The one that is to be started as soon as they are known.
    pub(crate) wanted: Option<String>,
}

pub struct Pack {
    pub record: Instance,
    /// When it was played last, in milliseconds since 1970.
    pub played: Option<u64>,
    /// How long in all, in other launchers too.
    pub played_for: Duration,
    pub last: Option<Last>,
    pub look: Look,
    /// The last picture taken in it.
    pub screenshot: Option<SharedString>,
    /// What it shows behind its own menu.
    pub menu: Option<SharedString>,
    pub holds: Holds,
    pub phase: Phase,
    /// While it is being started, until everything in the game is loaded.
    pub start: Option<Start>,
    /// As long as the game is there though somebody wants it closed.
    pub closing: Option<Closing>,
    /// How long the last start took until then.
    pub loaded_in: Option<Duration>,
    /// What moru could do about its trouble.
    pub remedy: Option<Remedy>,
    /// Whether that is still being found out.
    pub seeks_remedy: bool,
    /// Where it stands what its game said the last time. None if it didn't even begin.
    pub log: Option<PathBuf>,
    /// Why the last start had to do without Mangchi.
    pub without_mangchi: Option<SharedString>,
    /// The language of its game with Mangchi.
    pub(crate) speaks: Speaks,
    /// The world or the server its game went straight into.
    pub place: Option<SharedString>,
    /// The version of it that is on its way, also after moru was closed in the middle.
    pub coming: Option<Coming>,
    /// How much of it speaks the player's language, in percent. None as long as nobody knows.
    pub translated: Option<u8>,
    /// The translation from moru.gg that somebody meant for it, and whether it is in there.
    pub(crate) note: Option<Note>,
}

/// How far a start is.
#[derive(Debug)]
pub struct Start {
    pub began: Instant,
    /// The official launcher gets it and is opened, instead of the game.
    pub hands_over: bool,
    /// What has to be here before there is a game.
    pub far: Far,
    /// What the game is at, once it says so.
    pub loading: Option<Loading>,
    /// Since when there is a game.
    pub launched: Option<Instant>,
    /// What it said last.
    pub says: VecDeque<SharedString>,
    /// For closing that game, before it has a window as well.
    pub(crate) control: Option<Control>,
}

impl Start {
    pub(crate) fn new(hands_over: bool) -> Self {
        Self {
            began: Instant::now(),
            hands_over,
            far: Far::default(),
            loading: None,
            launched: None,
            says: VecDeque::new(),
            control: None,
        }
    }

    /// The same as every screen says it. `before` is how long the last one took to load.
    pub fn shown(&self, before: Option<Duration>) -> moru_frame::Far {
        let Some(launched) = self.launched else {
            return self.far.shown();
        };
        let loading = self.loading.unwrap_or_default();
        let took = launched.elapsed();
        // By the time it takes, as nothing else says how much there is still to come. It may take longer this time.
        let share = before.map_or(0., |before| took.div_duration_f32(before.max(took)));
        moru_frame::Far {
            percent: (share * 100.).min(99.) as u8,
            now: Some(match loading.phase {
                launcher::Phase::Start => Now::Launching,
                launcher::Phase::Mods => Now::Loading(loading.ready, loading.mods),
                launcher::Phase::Resources => Now::Reading,
                launcher::Phase::Pictures => Now::Painting,
            }),
            since: Some((
                took.as_secs() as u32,
                before.map(|before| before.as_secs() as u32),
            )),
            ..moru_frame::Far::default()
        }
    }
}

/// The world or the server last played on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Last {
    pub name: SharedString,
    pub door: Door,
}

#[derive(Clone, Debug, Default)]
pub enum Phase {
    #[default]
    Off,
    Starting(CancellationToken),
    Running {
        /// In milliseconds since 1970.
        since: u64,
        control: Control,
    },
    /// The official launcher has it and is open. What is done there it tells nobody.
    HandedOver,
    /// There is no official launcher on this computer that could have it.
    NoLauncher,
    /// The same, and nobody has signed in here either.
    Nobody {
        /// Where it goes once somebody has.
        door: Door,
        /// Why nobody has after the last try.
        missed: Option<AccountError>,
        /// When somebody was told that.
        told: Instant,
    },
    /// It ended badly the last time.
    Trouble(Trouble),
    /// There was no start the last time, and why.
    NoStart(SharedString),
    /// The same because of who was to play.
    NoPlayer(AccountError),
}

impl Phase {
    pub fn is_on(&self) -> bool {
        matches!(self, Self::Starting(_) | Self::Running { .. })
    }

    /// Whether the last start came to nothing, and nobody has tried again.
    pub fn went_wrong(&self) -> bool {
        matches!(
            self,
            Self::Trouble(_) | Self::NoStart(_) | Self::NoPlayer(_)
        )
    }
}

impl Pack {
    fn new(read: Read) -> Self {
        Self {
            record: read.record,
            played: read.played,
            played_for: read.played_for,
            last: None,
            look: read.look,
            screenshot: None,
            menu: None,
            holds: Holds::default(),
            phase: Phase::default(),
            start: None,
            closing: None,
            loaded_in: read.loaded_in,
            remedy: None,
            seeks_remedy: false,
            log: None,
            without_mangchi: None,
            speaks: Speaks::default(),
            place: None,
            coming: read.coming,
            translated: None,
            note: read.note,
        }
    }

    pub fn id(&self) -> &str {
        &self.record.id
    }

    /// How far its start is, once there is anything to say of it.
    pub fn starting(&self) -> Option<moru_frame::Far> {
        let far = self.start.as_ref()?.shown(self.loaded_in);
        (far.megabytes.is_some() || far.now.is_some()).then_some(far)
    }

    /// Since when its game runs, in milliseconds since 1970. None before everything in it is loaded: its window is there
    /// long before anybody can play.
    pub fn plays_since(&self) -> Option<u64> {
        match self.phase {
            Phase::Running { since, .. } if self.start.is_none() => Some(since),
            _ => None,
        }
    }

    /// Its game, from when there is one.
    pub(crate) fn control(&self) -> Option<&Control> {
        match &self.phase {
            Phase::Running { control, .. } => Some(control),
            Phase::Starting(_) => self.start.as_ref()?.control.as_ref(),
            _ => None,
        }
    }

    /// Whether there is nothing of it yet that could be played.
    pub fn is_new(&self) -> bool {
        self.coming.as_ref().is_some_and(|coming| coming.is_new)
    }

    /// What there is said to be of it while it is on its way. One that is made beside another is noted as that one until all of
    /// it is here.
    fn will_be(&self) -> Option<&Coming> {
        self.coming.as_ref().filter(|coming| coming.is_new)
    }

    /// Minecraft and the loader it is for.
    pub fn runs_on(&self) -> launcher::Version {
        match self.will_be() {
            Some(coming) => coming.version.clone(),
            None => self.record.version(),
        }
    }

    /// The version as its maker calls it. None where nobody has made it, and before its list is here.
    pub fn version_name(&self) -> Option<&str> {
        let is = self.record.source.as_ref()?;
        Some(&self.will_be().map_or(is, |coming| &coming.to).version_name)
    }

    /// One that was only just made comes before all that were played earlier.
    fn at(&self) -> u64 {
        self.played.unwrap_or(self.record.created)
    }
}

/// What is quickly read of a pack.
struct Read {
    record: Instance,
    played: Option<u64>,
    loaded_in: Option<Duration>,
    played_for: Duration,
    look: Look,
    coming: Option<Coming>,
    note: Option<Note>,
}

impl Read {
    async fn of(launcher: &Launcher, record: Instance) -> Self {
        let runs = launcher.runs(&record.id).await.unwrap_or_default();
        Self {
            played: runs
                .iter()
                .rfind(|run| run.was_played())
                .map(|run| run.ended),
            loaded_in: runs
                .iter()
                .rev()
                .find_map(|run| run.ready)
                .map(Duration::from_millis),
            played_for: launcher.played(&record).await.unwrap_or_default(),
            look: Look::read(launcher, &record.id),
            coming: launcher.coming(&record.id).await.unwrap_or_default(),
            note: shared::read(launcher, &record.id),
            record,
        }
    }
}

impl Engine {
    /// The one played last first.
    pub fn packs(&self) -> &[Pack] {
        &self.packs.all
    }

    /// Whether the packs have been read; before that there only seem to be none.
    pub fn knows_packs(&self) -> bool {
        self.packs.are_known
    }

    pub fn pack(&self, id: &str) -> Option<&Pack> {
        self.packs.all.iter().find(|pack| pack.id() == id)
    }

    pub(crate) fn pack_mut(&mut self, id: &str) -> Option<&mut Pack> {
        self.packs.all.iter_mut().find(|pack| pack.id() == id)
    }

    /// Reads all records, as at the beginning.
    pub(crate) fn look_at_packs(&mut self, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let read = async move || {
            let found = launcher.instances().await?;
            for error in found.broken {
                log::warn!("a pack can't be read: {error}");
            }
            let mut packs = Vec::with_capacity(found.all.len());
            for record in found.all {
                packs.push(Read::of(&launcher, record).await);
            }
            Ok::<_, Error>(packs)
        };
        self.work(read, cx, |engine, read, cx| {
            let read = read.unwrap_or_else(|error| {
                log::error!("the packs can't be read: {error}");
                Vec::new()
            });
            if !std::mem::replace(&mut engine.packs.are_known, true) {
                Self::look_for_other_games(cx);
                engine.renew_mangchi(cx);
            }
            engine.packs.all = read.into_iter().map(Pack::new).collect();
            engine.order();
            cx.emit(Changed::Packs);
            let ids: Vec<_> = engine
                .packs
                .all
                .iter()
                .map(|pack| pack.record.id.clone())
                .collect();
            for id in ids {
                engine.look_closer(&id, cx);
                let coming = engine.pack(&id).and_then(|pack| pack.coming.clone());
                if let Some(coming) = coming {
                    engine.go_on(&id, &coming, cx);
                }
            }
            if let Some(id) = engine.packs.wanted.take() {
                engine.play_once_known(id, cx);
            }
            engine.look_elsewhere(cx);
            let last_first = engine.packs.all.iter().rev();
            let ids = last_first.map(|pack| pack.record.id.clone()).collect();
            engine.find_out_about(ids, cx);
        });
    }

    /// Reads the records of some that are new here, all at once.
    pub(crate) fn add_packs(
        &mut self,
        ids: Vec<String>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let launcher = self.launcher.clone();
        let read = async move || {
            let mut packs = Vec::with_capacity(ids.len());
            for id in ids {
                match launcher.instance(&id).await {
                    Ok(record) => packs.push(Read::of(&launcher, record).await),
                    Err(error) => log::warn!("a pack can't be read: {error}"),
                }
            }
            packs
        };
        self.work(read, cx, |engine, read, cx| {
            let ids: Vec<_> = read.iter().map(|read| read.record.id.clone()).collect();
            engine
                .packs
                .all
                .retain(|pack| !ids.contains(&pack.record.id));
            engine.packs.all.extend(read.into_iter().map(Pack::new));
            engine.order();
            for id in &ids {
                engine.look_closer(id, cx);
            }
            // The one named first is counted first.
            let last_first = ids.into_iter().rev().collect();
            engine.find_out_about(last_first, cx);
            then(engine, cx);
            cx.emit(Changed::Packs);
        });
    }

    /// What takes longer than reading a record and that the first screen says of every pack, behind everything else.
    pub(crate) fn find_out_about(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.look_into_memory(ids.clone(), cx);
        self.count(ids, cx);
        self.find_all_shared(cx);
        self.find_pictures(cx);
    }

    /// Reads one of them anew: after it was made, changed or played.
    pub fn look_at(&mut self, id: &str, cx: &mut Context<Self>) {
        self.look_at_then(id, cx, |_, _, _| {});
    }

    pub(crate) fn look_at_then(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &str, &mut Context<Self>) + 'static,
    ) {
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let read = async move || {
            let record = launcher.instance(&id).await?;
            Ok::<_, Error>(Read::of(&launcher, record).await)
        };
        self.work(read, cx, move |engine, read, cx| {
            let read = match read {
                Ok(read) => read,
                Err(error) => return log::warn!("a pack can't be read: {error}"),
            };
            let id = read.record.id.clone();
            match engine.pack_mut(&id) {
                Some(pack) => {
                    pack.record = read.record;
                    pack.played = read.played;
                    pack.loaded_in = read.loaded_in;
                    pack.played_for = read.played_for;
                    pack.look = read.look;
                    pack.coming = read.coming;
                    pack.note = read.note;
                }
                None => engine.packs.all.push(Pack::new(read)),
            }
            engine.order();
            cx.emit(Changed::Packs);
            engine.look_closer(&id, cx);
            engine.read_page(&id, cx);
            engine.count_first(&id, cx);
            then(engine, &id, cx);
            // It may only just have become one that can be played.
            engine.complete_games(cx);
        });
    }

    /// Finds out what takes longer: where it was played last, and the pictures of it.
    fn look_closer(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else {
            return;
        };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let look = async move || {
            let worlds = launcher.worlds(&record).await.unwrap_or_default();
            let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
            let mut holds = Holds {
                worlds: count(worlds.len()),
                ..Holds::default()
            };
            let world = worlds.into_iter().next().map(|world| {
                let last = Last {
                    name: world.name.into(),
                    door: Door::World(world.folder),
                };
                (world.last_played, last)
            });
            let servers = launcher.servers(&record).await.unwrap_or_default();
            let server = servers.into_iter().filter_map(|server| {
                let last = Last {
                    name: server.name.into(),
                    door: Door::Server(server.address),
                };
                Some((server.last_played?, last))
            });
            let last = world.into_iter().chain(server).max_by_key(|(at, _)| *at);
            let shots = launcher.screenshots(&record).await.unwrap_or_default();
            holds.screenshots = count(shots.len());
            let shot = shots.into_iter().next();
            let shot = shot.map(|shot| shot.path.to_string_lossy().into_owned().into());
            let menu = launcher.menu_picture(&record).await;
            let menu = menu.and_then(|menu| look::lay_menu(&launcher, &record.id, &menu));
            (record.id, last.map(|(_, last)| last), shot, menu, holds)
        };
        self.work(
            look,
            cx,
            |engine, (id, last, screenshot, menu, holds), cx| {
                if let Some(pack) = engine.pack_mut(&id)
                    && (pack.last != last
                        || pack.screenshot != screenshot
                        || pack.menu != menu
                        || pack.holds != holds)
                {
                    (pack.last, pack.screenshot, pack.menu) = (last, screenshot, menu);
                    pack.holds = holds;
                    cx.emit(Changed::Packs);
                }
            },
        );
    }

    /// Takes one that was removed off the list.
    pub(crate) fn drop_pack(&mut self, id: &str, cx: &mut Context<Self>) {
        self.packs.all.retain(|pack| pack.id() != id);
        self.rates.forget(id);
        self.leave_unplayed(cx);
        cx.emit(Changed::Packs);
    }

    fn order(&mut self) {
        self.packs
            .all
            .sort_by_key(|pack| std::cmp::Reverse(pack.at()));
    }
}

#[cfg(test)]
mod tests {
    use moru_launcher::{Site, Source, Version};

    use super::*;

    #[test]
    fn one_made_beside_another_is_shown_as_what_it_will_be() {
        let source = |version: &str| Source {
            site: Site::File,
            project: None,
            version: None,
            name: "Pack".to_owned(),
            version_name: version.to_owned(),
        };
        let mut record = Instance::new("Pack 14.2.0", &Version::vanilla("26.3")).unwrap();
        record.source = Some(source("15.0.0"));
        let shown = |is_new: Option<bool>| {
            let pack = Pack::new(Read {
                record: record.clone(),
                played: None,
                loaded_in: None,
                played_for: Duration::ZERO,
                look: Look::default(),
                coming: is_new.map(|is_new| Coming {
                    to: source("14.2.0"),
                    version: Version::vanilla("26.2"),
                    is_new,
                }),
                note: None,
            });
            (pack.runs_on().game, pack.version_name().unwrap().to_owned())
        };
        let says = |game: &str, version: &str| (game.to_owned(), version.to_owned());
        assert_eq!(shown(Some(true)), says("26.2", "14.2.0"));
        // One that only goes to another version can be played as it is until then.
        assert_eq!(shown(Some(false)), says("26.3", "15.0.0"));
        assert_eq!(shown(None), says("26.3", "15.0.0"));
    }
}
