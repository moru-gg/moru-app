//! Where one has played in a pack: worlds, servers, and the pictures taken there.

use std::{
    cmp::Ordering,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::{App, Context, SharedString, Window};
use moru_frame::{Said, Undo, Word, pack_menu::Holds, words::QUIT_TO_BACK_UP};
use moru_launcher::{
    self as launcher, Answer, CancellationToken, Door, Error, Instance, Launcher, Removed, Step,
};
use moru_pack::data::{
    Backup, Backups, Kin, Kind, Mode, Opens, Played, Players, Recent, Screenshot, Server, State,
    Was, World, WorldWork,
};

use super::{MB, Part, words};
use crate::{Changed, Engine, Job, JobId, Last, jobs::Worker, play::now};

/// How many of them one goes straight into.
const RECENT: usize = 3;

/// Every pack has them from the start: whoever comes to its page finds them there.
pub(crate) struct Places {
    pub state: State,
    pub screenshots_state: State,
    /// How often somebody has begun to read them.
    turn: u32,
    /// The time that what is here is from, and the pictures: what comes of an earlier one is old.
    taken: u32,
    screenshots_taken: u32,
    worlds: Vec<launcher::World>,
    servers: Vec<Asked>,
    screenshots: Vec<Screenshot>,
    /// What is being done to them.
    at_work: Option<(JobId, Handling)>,
    /// The world whose backups somebody looks at, by its folder, and what they are once they have been read.
    backups: Option<(String, Option<Vec<launcher::Backup>>)>,
    /// Why what somebody has given isn't a world.
    refused: Option<SharedString>,
    removed: Option<(World, Removed)>,
}

/// Something that worlds are backed up for first.
pub(crate) struct Handling {
    /// What they are called.
    pub worlds: Vec<SharedString>,
    /// How much of them is in no backup yet.
    pub bytes: u64,
    /// When the backup was made that they go back to, if they aren't only backed up.
    pub back_to: Option<SharedString>,
    /// What is said when somebody stops it, and when there is no room.
    pub stopped: Word,
    pub no_room: Word,
}

/// A server, and what it said.
struct Asked {
    server: launcher::Server,
    answer: Option<Answer>,
    is_asked: bool,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            state: State::Looking,
            screenshots_state: State::Looking,
            turn: 0,
            taken: 0,
            screenshots_taken: 0,
            worlds: Vec::new(),
            servers: Vec::new(),
            screenshots: Vec::new(),
            at_work: None,
            backups: None,
            refused: None,
            removed: None,
        }
    }
}

/// How long ago it was, by the minute.
pub(super) fn ago(at: u64) -> Played {
    let minutes = now().saturating_sub(at) / 60_000;
    Played::Ago(u32::try_from(minutes).unwrap_or(u32::MAX))
}

fn mode(mode: launcher::Mode) -> Mode {
    match mode {
        launcher::Mode::Creative => Mode::Creative,
        launcher::Mode::Adventure | launcher::Mode::Spectator => Mode::Adventure,
        launcher::Mode::Hardcore => Mode::Hardcore,
        launcher::Mode::Survival => Mode::Survival,
    }
}

fn megabytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(MB)).unwrap_or(u32::MAX)
}

fn minutes(time: Duration) -> u32 {
    u32::try_from(time.as_secs() / 60).unwrap_or(u32::MAX)
}

/// `game`: the version it would be opened in.
fn backup(backup: &launcher::Backup, game: &str) -> Backup {
    Backup {
        id: backup.path.to_string_lossy().into_owned().into(),
        made: words::moment(backup.made),
        size_mb: megabytes(backup.bytes),
        was: backup.was.as_ref().map(|was| Was {
            played: minutes(was.played),
            game: was.game.clone().map(SharedString::from),
            opens: match was.compared_to(game) {
                Ordering::Less => Opens::Upgraded,
                Ordering::Equal => Opens::AsItIs,
                Ordering::Greater => Opens::MayBreak,
            },
        }),
        is_now: backup.is_now,
    }
}

fn world(world: &launcher::World) -> World {
    World {
        id: world.folder.clone().into(),
        name: world.name.clone().into(),
        mode: mode(world.mode),
        size_mb: megabytes(world.bytes),
        played: minutes(world.played),
        last_played: (world.last_played > 0).then(|| ago(world.last_played)),
        backups: u32::try_from(world.backups.len()).unwrap_or(u32::MAX),
        is_kept: world.is_kept,
        map_lines: None,
        map_translated: false,
    }
}

impl Asked {
    fn players(&self) -> Option<Players> {
        let answer = self.answer.as_ref()?;
        Some(Players(answer.players, answer.room))
    }

    fn name(&self) -> SharedString {
        match self.server.name.is_empty() {
            true => self.server.address.clone().into(),
            false => self.server.name.clone().into(),
        }
    }
}

/// The worlds and the servers that there are in a pack.
type Found = (
    Result<Vec<launcher::World>, Error>,
    Result<Vec<launcher::Server>, Error>,
);
/// The pictures taken in it.
type Taken = Result<Vec<launcher::Screenshot>, Error>;

impl Places {
    /// Before they are read. What is told of them then is taken with the number this gives.
    pub fn begin(&mut self) -> u32 {
        self.turn += 1;
        self.turn
    }

    /// Takes all that was read just now, and says whether any of it is new.
    pub fn take(&mut self, id: &str, turn: u32, found: Found, taken: Taken) -> bool {
        let are_others = self.take_places(id, turn, found);
        self.take_screenshots(id, turn, taken) || are_others
    }

    /// What the servers have said stays.
    fn take_places(&mut self, id: &str, turn: u32, (worlds, servers): Found) -> bool {
        if turn < self.taken {
            return false;
        }
        self.taken = turn;
        let (state, worlds) = match worlds {
            Ok(worlds) => (State::Here, worlds),
            Err(error) => {
                log::warn!("the worlds of {id} can't be read: {error}");
                (State::Failed, std::mem::take(&mut self.worlds))
            }
        };
        let servers = servers.unwrap_or_default();
        let had = self.servers.iter().map(|asked| &asked.server);
        let are_the_same = state == self.state && worlds == self.worlds && servers.iter().eq(had);
        if are_the_same {
            return false;
        }
        // One that is there again can't be had back.
        let is_back = |(gone, _): &(World, Removed)| {
            let mut worlds = worlds.iter();
            worlds.any(|world| world.folder == *gone.id)
        };
        if self.removed.as_ref().is_some_and(is_back) {
            self.removed = None;
        }
        (self.state, self.worlds) = (state, worlds);
        let before = std::mem::take(&mut self.servers);
        let servers = servers.into_iter().map(|server| {
            let before = before
                .iter()
                .find(|before| before.server.address == server.address);
            Asked {
                answer: before.and_then(|before| before.answer.clone()),
                is_asked: before.is_none_or(|before| before.is_asked),
                server,
            }
        });
        self.servers = servers.collect();
        true
    }

    fn take_screenshots(&mut self, id: &str, turn: u32, taken: Taken) -> bool {
        if turn < self.screenshots_taken {
            return false;
        }
        self.screenshots_taken = turn;
        let (state, taken) = match taken {
            Ok(taken) => {
                let shown = taken.into_iter().map(|taken| Screenshot {
                    picture: taken.path.to_string_lossy().into_owned().into(),
                    name: None,
                    date: words::day(taken.taken),
                });
                (State::Here, shown.collect())
            }
            Err(error) => {
                log::warn!("the screenshots of {id} can't be read: {error}");
                (State::Failed, std::mem::take(&mut self.screenshots))
            }
        };
        let are_others = (self.screenshots_state, &self.screenshots) != (state, &taken);
        (self.screenshots_state, self.screenshots) = (state, taken);
        are_others
    }

    /// How many there are, for whoever wants to throw the pack away.
    pub fn holds(&self) -> Holds {
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        Holds {
            worlds: count(self.worlds.len()),
            screenshots: count(self.screenshots.len()),
        }
    }

    pub fn last_picture(&self) -> Option<&SharedString> {
        Some(&self.screenshots.first()?.picture)
    }

    /// The world or the server somebody was in last.
    pub fn last(&self) -> Option<Last> {
        let world = self.worlds.first().map(|world| {
            let last = Last {
                name: world.name.clone().into(),
                door: Door::World(world.folder.clone()),
            };
            (world.last_played, last)
        });
        let servers = self.servers.iter().filter_map(|asked| {
            let last = Last {
                name: asked.server.name.clone().into(),
                door: Door::Server(asked.server.address.clone()),
            };
            Some((asked.server.last_played?, last))
        });
        let all = world.into_iter().chain(servers);
        Some(all.max_by_key(|(at, _)| *at)?.1)
    }

    pub fn worlds(&self) -> Vec<World> {
        self.worlds.iter().map(world).collect()
    }

    pub fn servers(&self) -> Vec<Server> {
        let servers = self.servers.iter().map(|asked| Server {
            id: asked.server.address.clone().into(),
            name: asked.name(),
            address: asked.server.address.clone().into(),
            players: asked.players(),
            last_played: asked.server.last_played.map(ago),
            is_asked: asked.is_asked,
        });
        servers.collect()
    }

    /// Where one was last.
    pub fn recent(&self) -> Vec<Recent> {
        let worlds = self.worlds.iter().map(|world| {
            let recent = Recent {
                id: world.folder.clone().into(),
                name: world.name.clone().into(),
                kind: Kin::World(mode(world.mode)),
                last_played: ago(world.last_played),
            };
            (world.last_played, recent)
        });
        let servers = self.servers.iter().filter_map(|asked| {
            let last = asked.server.last_played?;
            let recent = Recent {
                id: asked.server.address.clone().into(),
                name: asked.name(),
                kind: Kin::Server {
                    players: asked.players(),
                },
                last_played: ago(last),
            };
            Some((last, recent))
        });
        let mut all: Vec<_> = worlds.chain(servers).filter(|(at, _)| *at > 0).collect();
        all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        all.into_iter()
            .take(RECENT)
            .map(|(_, recent)| recent)
            .collect()
    }

    pub fn screenshots(&self) -> Vec<Screenshot> {
        self.screenshots.clone()
    }

    pub fn forget_removed(&mut self) {
        self.removed = None;
    }

    pub fn removed(&self) -> Option<World> {
        self.removed.as_ref().map(|(world, _)| world.clone())
    }

    /// What the person calls the world in a folder.
    pub fn name_of(&self, folder: &str) -> Option<&str> {
        let world = self.worlds.iter().find(|world| world.folder == folder)?;
        Some(&world.name)
    }

    /// The same of what is behind a door.
    pub fn name_behind(&self, door: &Door) -> Option<SharedString> {
        match door {
            Door::World(folder) => Some(self.name_of(folder)?.to_owned().into()),
            Door::Server(address) => {
                let mut servers = self.servers.iter();
                servers
                    .find(|asked| asked.server.address == *address)
                    .map(Asked::name)
            }
            Door::Title => None,
        }
    }

    /// When somebody was in one of them last, in milliseconds since 1970.
    pub fn last_at(&self) -> Option<u64> {
        let worlds = self.worlds.iter().map(|world| world.last_played);
        let servers = self.servers.iter();
        let servers = servers.filter_map(|asked| asked.server.last_played);
        worlds.chain(servers).max().filter(|at| *at > 0)
    }

    /// `then` is in milliseconds since 1970.
    pub fn opened_since(&self, then: u64) -> Vec<World> {
        let since = self.worlds.iter().filter(|had| had.last_played > then);
        since.map(world).collect()
    }

    fn names(&self) -> Vec<SharedString> {
        let names = self.worlds.iter().map(|world| world.name.clone().into());
        names.collect()
    }

    /// What it takes to back up all that are in no backup as they are.
    pub fn to_keep(&self, (stopped, no_room): (Word, Word)) -> Handling {
        let unkept = self.worlds.iter().filter(|world| !world.is_kept);
        Handling {
            worlds: self.names(),
            bytes: unkept.map(|world| world.bytes).sum(),
            back_to: None,
            stopped,
            no_room,
        }
    }

    /// Whether somebody has looked which worlds there are.
    pub fn are_known(&self) -> bool {
        self.state != State::Looking
    }

    /// As long as nobody has looked, there may be some.
    pub fn may_have_worlds(&self) -> bool {
        !self.are_known() || !self.worlds.is_empty()
    }

    pub fn last_world(&self) -> Option<String> {
        self.worlds.first().map(|world| world.folder.clone())
    }

    /// The door to one of them.
    pub fn door(&self, id: &str) -> Option<Door> {
        let world = self.worlds.iter().find(|world| world.folder == id);
        let server = self.servers.iter().find(|asked| asked.server.address == id);
        world
            .map(|world| Door::World(world.folder.clone()))
            .or_else(|| server.map(|asked| Door::Server(asked.server.address.clone())))
    }

    pub fn backups(&self, game: &str) -> Option<Backups> {
        let (world, all) = self.backups.as_ref()?;
        let all = all.as_ref();
        Some(Backups {
            world: world.clone().into(),
            all: all.map(|all| all.iter().map(|one| backup(one, game)).collect()),
        })
    }

    pub fn work(&self, engine: &Engine) -> WorldWork {
        let work = self.at_work.as_ref();
        if let Some((job, work)) = work.and_then(|(job, work)| Some((engine.job(*job)?, work))) {
            // It may have begun before anybody knew them.
            let worlds = match work.worlds.is_empty() {
                true => self.names(),
                false => work.worlds.clone(),
            };
            let step = job.far.course.step(Step::BackUp);
            let far = step.map(|step| (step.have.bytes, step.of.bytes));
            let (done, of) = far.unwrap_or((0, work.bytes));
            return match &work.back_to {
                Some(made) if done >= of => WorldWork::Restoring {
                    worlds,
                    made: made.clone(),
                },
                // What is left then takes no time.
                None if of == 0 => WorldWork::None,
                _ => WorldWork::BackingUp {
                    worlds,
                    done_mb: (done / MB) as u32,
                    total_mb: megabytes(of),
                },
            };
        }
        match &self.refused {
            Some(details) => WorldWork::NotAWorld {
                details: details.clone(),
            },
            None => WorldWork::None,
        }
    }
}

impl Engine {
    pub(super) fn places(&self, id: &str) -> Option<&Places> {
        self.pack(id).map(|pack| &pack.places)
    }

    fn places_mut(&mut self, id: &str) -> Option<&mut Places> {
        self.pack_mut(id).map(|pack| &mut pack.places)
    }

    /// Whether the worlds of a pack are being copied or put back.
    pub(super) fn is_with_worlds(&self, id: &str) -> bool {
        self.places(id)
            .is_some_and(|places| places.at_work.is_some())
            || self.page(id).is_some_and(|page| page.bench.is_leaving())
    }

    pub(super) fn read_places(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(turn) = self.places_mut(id).map(Places::begin) else {
            return;
        };
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                (
                    launcher.worlds(&record).await,
                    launcher.servers(&record).await,
                    launcher.played(&record).await,
                )
            },
            cx,
            move |engine, id, (worlds, servers, played), cx| {
                let Some(pack) = engine.pack_mut(id) else {
                    return;
                };
                pack.played_for = played.unwrap_or(pack.played_for);
                if pack.places.take_places(id, turn, (worlds, servers)) {
                    // They are named after the worlds they are in.
                    engine.show_contents(id, Kind::DataPacks);
                    cx.emit(Changed::Packs);
                }
                engine.ask_servers(id, cx);
            },
        );
    }

    /// Asks each of a pack's servers whether it is there.
    fn ask_servers(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(places) = self.places(id) else {
            return;
        };
        let addresses = places
            .servers
            .iter()
            .map(|asked| asked.server.address.clone());
        for address in addresses.collect::<Vec<_>>() {
            let asked = address.clone();
            self.ask_about(
                id,
                async move |launcher: Launcher, _: Instance| {
                    let cancel = CancellationToken::new();
                    launcher.ask_server(&asked, &cancel).await
                },
                cx,
                move |engine, id, answer, _| {
                    let places = engine.places_mut(id).into_iter();
                    let servers = places.flat_map(|places| &mut places.servers);
                    for asked in servers.filter(|asked| asked.server.address == address) {
                        asked.answer.clone_from(&answer);
                        asked.is_asked = false;
                    }
                },
            );
        }
    }

    pub(super) fn read_screenshots(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(turn) = self.places_mut(id).map(Places::begin) else {
            return;
        };
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| launcher.screenshots(&record).await,
            cx,
            move |engine, id, taken, cx| {
                let places = engine.places_mut(id);
                if places.is_some_and(|places| places.take_screenshots(id, turn, taken)) {
                    cx.emit(Changed::Packs);
                }
            },
        );
    }

    pub(super) fn refuse(&mut self, id: &str, why: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(places) = self.places_mut(id)
            && places.refused != why
        {
            places.refused = why;
            cx.emit(Changed::Page);
        }
    }

    pub(super) fn import_world(&mut self, id: &str, from: PathBuf, cx: &mut Context<Self>) {
        self.refuse(id, None, cx);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                launcher.bring_world(&record, &from).await
            },
            cx,
            |engine, id, brought, cx| match brought {
                Ok(_) => engine.read_places(id, cx),
                Err(error @ Error::Unreadable { .. }) => {
                    engine.refuse(id, Some(error.to_string().into()), cx);
                }
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }

    pub(super) fn duplicate_world(
        &mut self,
        id: &str,
        world: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.refuse(id, None, cx);
        self.change(
            id,
            Part::Places,
            async move |launcher: Launcher, record: Instance| {
                let copied = launcher.duplicate_world(&record, &world).await;
                copied.map(|_| ())
            },
            cx,
        );
    }

    /// Throws a world away. It can be had back until another one goes.
    pub(super) fn remove_world(&mut self, id: &str, folder: &str, cx: &mut Context<Self>) {
        self.refuse(id, None, cx);
        let Some(places) = self.places_mut(id) else {
            return;
        };
        let at = places
            .worlds
            .iter()
            .position(|world| world.folder == folder);
        let Some(at) = at else { return };
        let gone = world(&places.worlds.remove(at));
        // What is being read just now has it still.
        places.taken = places.begin();
        let folder = folder.to_owned();
        cx.emit(Changed::Page);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                launcher.remove_world(&record, &folder).await
            },
            cx,
            move |engine, id, removed, cx| {
                match (removed, engine.places_mut(id)) {
                    (Ok(removed), Some(places)) => places.removed = Some((gone, removed)),
                    (Err(error), _) => engine.say(crate::words::error(&error, cx), cx),
                    (Ok(_), None) => {}
                }
                engine.read_places(id, cx);
            },
        );
    }

    pub(super) fn bring_world_back(&mut self, id: &str, cx: &mut Context<Self>) {
        let removed = self.places_mut(id).and_then(|places| places.removed.take());
        let Some((_, removed)) = removed else { return };
        cx.emit(Changed::Page);
        self.change(
            id,
            Part::Places,
            async move |launcher: Launcher, _: Instance| launcher.bring_back(&removed).await,
            cx,
        );
    }

    pub(super) fn back_up(&mut self, id: &str, folder: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let (record, world) = (pack.record.clone(), folder.to_owned());
        let work = async move |worker: Worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            let copy = worker.launcher.back_up(&record, &world, tell, cancel);
            copy.await.map(|_| ())
        };
        let then = |engine: &mut Self, world: &str, cx: &mut Context<Self>| {
            engine.say(words::backed_up(world).say(cx), cx)
        };
        self.work_on_world(id, folder, None, work, then, cx);
    }

    pub(super) fn look_at_backups(&mut self, id: &str, folder: &str, cx: &mut Context<Self>) {
        let Some(places) = self.places_mut(id) else {
            return;
        };
        places.backups = Some((folder.to_owned(), None));
        cx.emit(Changed::Page);
        self.read_backups(id, cx);
    }

    /// Those that are looked at. What was read of them before stays until it is read again.
    fn read_backups(&mut self, id: &str, cx: &mut Context<Self>) {
        let places = self.places(id);
        let Some((world, _)) = places.and_then(|places| places.backups.as_ref()) else {
            return;
        };
        let world = world.clone();
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let all = launcher.backups(&record, &world).await;
                (world, all)
            },
            cx,
            |engine, id, (world, all), _| {
                let places = engine.places_mut(id);
                // Somebody may look at another world's by now.
                if let Some((of, known)) = places.and_then(|places| places.backups.as_mut())
                    && *of == world
                {
                    *known = Some(all);
                }
            },
        );
    }

    /// Has the world whose backups are looked at as it was in one of them.
    pub(super) fn restore(&mut self, id: &str, backup: &str, cx: &mut Context<Self>) {
        let backups = self.places(id).and_then(|places| places.backups.as_ref());
        if let Some(world) = backups.map(|(world, _)| world.clone()) {
            self.restore_world(id, &world, backup.into(), cx);
        }
    }

    fn restore_world(&mut self, id: &str, folder: &str, backup: PathBuf, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let record = pack.record.clone();
        let made = launcher::Backup::made_at(&backup).map(words::moment);
        let made = made.unwrap_or_default();
        let before = Arc::new(Mutex::new(None));
        let found = before.clone();
        let work = async move |worker: Worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            let back = worker.launcher.restore(&record, &backup, tell, cancel);
            let before = back.await?;
            *found.lock().expect("nobody panics with it") = before;
            Ok(())
        };
        let (pack, world, date) = (id.to_owned(), folder.to_owned(), made.clone());
        let then = move |_: &mut Self, _: &str, cx: &mut Context<Self>| {
            let before = before.lock().expect("nobody panics with it").take();
            let undo = before.map(|before: PathBuf| {
                let (engine, pack, world) = (cx.weak_entity(), pack.clone(), world.clone());
                let undo = move |_: &mut Window, cx: &mut App| {
                    let again = |engine: &mut Self, cx: &mut Context<Self>| {
                        engine.restore_world(&pack, &world, before.clone(), cx)
                    };
                    engine.update(cx, again).ok();
                };
                Rc::new(undo) as Undo
            });
            let words = words::restored(&date).say(cx);
            cx.emit(Said { words, undo });
        };
        self.work_on_world(id, folder, Some(made), work, then, cx);
    }

    /// Does what takes a while with one world.
    fn work_on_world(
        &mut self,
        id: &str,
        folder: &str,
        back_to: Option<SharedString>,
        work: impl AsyncFn(Worker) -> Result<(), Error> + Send + Sync + 'static,
        then: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(places) = self.places(id) else {
            return;
        };
        let world = places.worlds.iter().find(|world| world.folder == folder);
        let Some(world) = world else { return };
        let known = places.backups.as_ref().filter(|(of, _)| of == folder);
        let known = known.and_then(|(_, all)| all.as_ref());
        let is_kept = known.is_some_and(|all| all.iter().any(|backup| backup.is_now));
        let name = SharedString::from(world.name.clone());
        let handling = Handling {
            worlds: vec![name.clone()],
            bytes: if is_kept && back_to.is_some() {
                0
            } else {
                world.bytes
            },
            back_to,
            stopped: words::BACKUP_STOPPED,
            no_room: words::NO_ROOM_TO_BACK_UP,
        };
        let after = move |engine: &mut Self, id: &str, is_done: bool, cx: &mut Context<Self>| {
            if is_done {
                then(engine, &name, cx);
            }
            engine.read_places(id, cx);
            engine.read_backups(id, cx);
        };
        self.handle_worlds(id, handling, work, after, cx);
    }

    /// Does something that worlds are backed up for first, one thing at a time. `after` is told whether it was done; if not, the
    /// person has read why.
    pub(super) fn handle_worlds(
        &mut self,
        id: &str,
        handling: Handling,
        work: impl AsyncFn(Worker) -> Result<(), Error> + Send + Sync + 'static,
        after: impl Fn(&mut Self, &str, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.refuse(id, None, cx);
        if self.pack(id).is_some_and(|pack| pack.phase.is_on()) {
            return self.say(QUIT_TO_BACK_UP.say(cx), cx);
        }
        if self.is_with_worlds(id) {
            return self.say(words::AFTER_THE_BACKUP.say(cx), cx);
        }
        let label = handling.worlds.first().cloned().unwrap_or_default();
        let (stopped, no_room) = (handling.stopped, handling.no_room);
        let after = Rc::new(after);
        let job = Job::new(id.to_owned(), label, work)
            .then({
                let after = after.clone();
                move |engine, id, cx| {
                    engine.leaves_worlds(id, cx);
                    after(engine, id, true, cx);
                }
            })
            .failed({
                let id = id.to_owned();
                move |engine, error, cx| {
                    engine.leaves_worlds(&id, cx);
                    let words = match error {
                        Error::Cancelled => stopped.say(cx),
                        Error::DiskFull { .. } => no_room.say(cx),
                        Error::Running { .. } => QUIT_TO_BACK_UP.say(cx),
                        error => crate::words::error(error, cx),
                    };
                    engine.say(words, cx);
                    after(engine, &id, false, cx);
                }
            });
        let job = self.begin(job, cx);
        if let Some(places) = self.places_mut(id) {
            places.at_work = Some((job, handling));
            cx.emit(Changed::Page);
        }
    }

    fn leaves_worlds(&mut self, id: &str, cx: &mut Context<Self>) {
        let places = self.places_mut(id);
        if let Some((job, _)) = places.and_then(|places| places.at_work.take()) {
            self.forget(job, cx);
            cx.emit(Changed::Page);
        }
    }

    /// What was through by then is said as if nobody had stopped it.
    pub(super) fn stop_backup(&self, id: &str) {
        let work = self.places(id).and_then(|places| places.at_work.as_ref());
        if let Some(job) = work.and_then(|(job, _)| self.job(*job)) {
            job.stop();
        }
    }
}
