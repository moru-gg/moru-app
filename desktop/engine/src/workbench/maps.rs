//! Maps before and after their translation: how they lie on the disk, what is given for them, and taking the translation
//! out of a world again.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui::{Context, SharedString};
use moru_core::world::{self, Left, MapInfo, MapUndo, MapWay, Reason};
use moru_launcher::{CancellationToken, Door, Launcher};
use moru_translate::Scope;
use moru_workbench::data::{
    self, Form, IfChanged, MapDone, MapFacts, MapPack, MapWork, Offered, SaveTo, Thing, Undoing,
    Undone, Usually, WayLeft, Written, WrittenAs,
};
use translator::{
    Given, INTO_WORLD, IntoWorld, Job, Made, MadeKind, Order, PackFrom, Place, ScanSummary, What,
};

use super::{Bench, Notes, looks, say, shell, working};
use crate::Engine;

/// Where a pack's game has its worlds.
const SAVES: &str = "saves";
/// And its resource packs.
const PACKS: &str = "resourcepacks";

/// How a map lies on the disk, and the picture it has.
#[derive(Clone, Debug)]
pub(super) struct Lies {
    pub thing: Thing,
    pub icon: Option<SharedString>,
}

impl Lies {
    /// `pictures`: where those are laid down that are inside a file.
    fn of(given: &Given, pictures: &Path) -> Option<Self> {
        let form = match given.what {
            What::Map if given.folder => Form::Folder,
            What::Map => Form::Zip,
            What::Pack => Form::Pack,
            What::Modpack | What::Other => return None,
        };
        let own = Path::new(&given.path).join("icon.png");
        let icon = match form {
            Form::Folder if own.is_file() => Some(own.to_string_lossy().into_owned().into()),
            _ => given
                .picture()
                .and_then(|png| looks::lay(pictures, &png).ok()),
        };
        Some(Self {
            thing: Thing {
                form,
                bytes: given.bytes,
            },
            // Only a map has a picture that is its own.
            icon: icon.filter(|_| form != Form::Pack),
        })
    }
}

/// The resource pack a map is read with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum With {
    /// The one it has itself, or that the game it is in has for it.
    #[default]
    Found,
    Given(PathBuf),
    /// Somebody has taken it away, or there is none.
    None,
}

impl With {
    pub(super) fn of(scan: &ScanSummary) -> Self {
        match &scan.pack {
            Some(pack) if pack.from == PackFrom::Given => Self::Given(PathBuf::from(&pack.path)),
            Some(_) => Self::Found,
            None => Self::None,
        }
    }
}

/// Opens what is there for what it is, and a map with its resource pack.
pub(super) async fn open(
    bench: &Bench,
    path: PathBuf,
    with: With,
    pictures: &Path,
) -> Result<(String, Option<Lies>), String> {
    let given = bench.given(vec![path.clone()]).await?.pop();
    let Some(given) = given.filter(|given| given.error.is_none()) else {
        return Ok((bench.open(path).await?, None));
    };
    let opened = match (given.what, with) {
        (What::Map, With::Given(pack)) => bench.open_given(Some(path), Some(pack)).await?,
        (What::Map, with) => {
            let opened = bench.open_given(Some(path), None).await?;
            if with == With::None {
                bench.clear_map_pack().await?;
            }
            opened
        }
        (What::Pack, _) => bench.open_given(None, Some(path)).await?,
        (What::Modpack | What::Other, _) => bench.open(path).await?,
    };
    Ok((opened, Lies::of(&given, pictures)))
}

/// Names that something in a map goes by. What was only drawn, or lies where nobody could read, is none.
fn names(left: &[Left]) -> usize {
    let is_name = |left: &&Left| !matches!(left.reason, Reason::Drawn | Reason::UnreadChunks);
    left.iter().filter(is_name).count()
}

/// Lines of the map itself, and of its resource pack.
fn apart<'f>(files: impl Iterator<Item = (&'f str, usize)>) -> (usize, usize) {
    files.fold(
        (0, 0),
        |(inside, pack), (path, lines)| match world::is_rows(path) {
            true => (inside + lines, pack),
            false => (inside, pack + lines),
        },
    )
}

/// What there is to know of a map besides its lines.
pub(super) fn facts(
    map: &MapInfo,
    scan: &ScanSummary,
    in_place: Option<bool>,
    looking: bool,
) -> MapFacts {
    // A file in there is called by its place below the root.
    let lines = scan.units.iter().map(|unit| {
        let lines = unit.files.iter().map(|file| file.work.lines);
        (&*unit.root, lines.sum())
    });
    let drawn = map.left.iter().filter(|left| left.reason == Reason::Drawn);
    let pack = scan.pack.as_ref().filter(|_| !map.alone);
    MapFacts {
        alone: map.alone,
        lines: apart(lines),
        names: names(&map.left),
        drawn: drawn.count(),
        unreadable_chunks: map.unreadable.chunks(),
        pack: pack.map(|pack| MapPack {
            name: pack.name.clone().into(),
            bytes: Some(pack.bytes),
            from: match pack.from {
                PackFrom::Map => data::PackFrom::Map,
                PackFrom::Given => data::PackFrom::Given,
                PackFrom::Instance => data::PackFrom::Installed,
            },
        }),
        offered: scan.offered.as_ref().map(|offered| Offered {
            name: offered.name.clone().into(),
            bytes: offered.bytes,
        }),
        looking,
        in_place,
        usually: match INTO_WORLD {
            IntoWorld::Usual => Usually::InWorld,
            IntoWorld::Wanted => Usually::InCopy,
            IntoWorld::Never => Usually::OnlyInCopy,
        },
    }
}

/// What was given, by what each of it is.
#[derive(Debug, Default, PartialEq, Eq)]
struct Sorted {
    map: Option<PathBuf>,
    pack: Option<PathBuf>,
}

/// None where there is neither a map nor a resource pack, or two of a kind.
fn sort(given: Vec<Given>) -> Option<Sorted> {
    let mut sorted = Sorted::default();
    for given in given.into_iter().filter(|given| given.error.is_none()) {
        let place = match given.what {
            What::Map => &mut sorted.map,
            // A modpack that comes with a map has its resource pack inside.
            What::Pack | What::Modpack => &mut sorted.pack,
            What::Other => continue,
        };
        if place.replace(PathBuf::from(given.path)).is_some() {
            return None;
        }
    }
    (sorted != Sorted::default()).then_some(sorted)
}

/// Something that was written of a job's map. In its place that is the world itself, and the game was told of a resource pack
/// among its own.
fn written(made: &Made, job: &Job) -> Written {
    let name = made.path.rsplit(['/', '\\']).next();
    let is_among = Path::new(&made.directory).ends_with(PACKS);
    Written {
        what: match made.what {
            MadeKind::Map => WrittenAs::Map,
            MadeKind::Pack => WrittenAs::Pack,
            MadeKind::Added => WrittenAs::Added,
        },
        name: name.unwrap_or(&made.path).to_owned().into(),
        in_place: made.place == Place::InPlace,
        zip: made.zip,
        is_on: job.in_place && made.what == MadeKind::Added && is_among,
        is_beside: is_beside(made, &job.modpack),
    }
}

/// The folder that has what is at `path`. Windows has two ways to write the same one.
fn around(path: &str) -> Option<&str> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    Some(path.rsplit_once(['/', '\\'])?.0)
}

/// Whether it is the copy of a world in the folder that has the world.
fn is_beside(made: &Made, world: &str) -> bool {
    let is_copy = made.what == MadeKind::Map && made.place == Place::New && !made.zip;
    is_copy && around(&made.path) == around(world)
}

/// The world with the translation of a job's `world`, written as that is: itself, or its copy beside it.
pub(super) fn played(world: &str, made: &[Made]) -> String {
    let copy = made.iter().find(|made| is_beside(made, world));
    let name = copy.and_then(|made| made.path.rsplit(['/', '\\']).next());
    match (name, world.rfind(['/', '\\'])) {
        (Some(name), Some(at)) => format!("{}{name}", &world[..=at]),
        _ => world.to_owned(),
    }
}

/// How it stands with taking a translation out of its map.
#[derive(Default)]
pub(super) struct Back {
    undoing: Option<Undoing>,
    undone: Option<Undone>,
    /// Where the world is as it was before what somebody had played went.
    backup: Option<PathBuf>,
    /// Stops that from being made.
    stop: Option<CancellationToken>,
    /// Goes up with everything somebody says about it, so that an answer to something earlier is known.
    turn: u64,
}

impl Back {
    fn is_busy(&self) -> bool {
        self.stop.is_some() || self.undoing == Some(Undoing::Doing)
    }

    /// Nothing is taken out, and nothing was.
    pub(super) fn forget(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.cancel();
        }
        (self.undoing, self.undone, self.backup) = (None, None, None);
        self.turn += 1;
    }
}

/// How taking a translation out of its map went.
#[derive(Debug, PartialEq, Eq)]
enum TakenOut {
    /// `kept`: files that still have what was changed in them since. `backup`: the world from before that went.
    Out {
        kept: usize,
        backup: Option<PathBuf>,
    },
    /// Minecraft has the world open, or else its resource pack for as long as it runs.
    Held { in_world: bool },
    /// The files that were changed since.
    Changed(Vec<SharedString>),
}

/// Takes a translation out of its map with `undo`. Where what was played there since is to go, `keep` has the world in a
/// backup before that, and without one nothing is taken out.
async fn take_out(
    how: IfChanged,
    stop: &CancellationToken,
    is_open: impl AsyncFn() -> Result<bool, String>,
    keep: impl AsyncFnOnce() -> Result<PathBuf, String>,
    undo: impl AsyncFnOnce() -> Result<MapUndo, String>,
) -> Result<TakenOut, String> {
    let mut backup = None;
    if how == IfChanged::Lose {
        // Nobody can keep a world that is being written.
        if is_open().await? {
            return Ok(TakenOut::Held { in_world: true });
        }
        let kept = keep().await;
        backup = Some(kept.map_err(|error| format!("backup-failed: {error}"))?);
        // Somebody may have thought better of it while the last of it was written.
        if stop.is_cancelled() {
            return Err("cancelled".to_owned());
        }
    }
    Ok(match undo().await? {
        MapUndo::Undone { kept } => TakenOut::Out { kept, backup },
        MapUndo::Open => TakenOut::Held {
            in_world: is_open().await?,
        },
        MapUndo::Changed { files } => {
            TakenOut::Changed(files.into_iter().map(|file| file.path.into()).collect())
        }
    })
}

/// The same for a job and the world it is in.
async fn take_job_out(
    bench: &Bench,
    launcher: &Launcher,
    (id, world): (String, PathBuf),
    how: IfChanged,
    stop: &CancellationToken,
) -> Result<TakenOut, String> {
    let changed = match how {
        IfChanged::Ask => translator::IfChanged::Ask,
        IfChanged::Keep => translator::IfChanged::Keep,
        IfChanged::Lose => translator::IfChanged::Lose,
    };
    let is_open = async || bench.is_map_open(world.clone()).await;
    let keep = async || {
        let kept = launcher.back_up_folder(&world, &|_| {}, stop).await;
        kept.map_err(|error| error.to_string())
    };
    let undo = async || bench.undo_map(id, changed).await;
    take_out(how, stop, is_open, keep, undo).await
}

impl Engine {
    // --- Whose world it is ---

    /// The pack a world is played in, by the world's folder, and the name of that folder.
    pub(super) fn home_of(&self, folder: &str) -> Option<(&crate::Pack, String)> {
        let folders = &self.translating.folders;
        folders.iter().find_map(|(game, id)| {
            let world = world_in(game, folder)?;
            Some((self.pack(id)?, world.to_owned()))
        })
    }

    /// Starts the game a map is played in, right into it.
    pub(super) fn play_world(&mut self, folder: &str, cx: &mut Context<Self>) {
        let home = self.home_of(folder);
        if let Some((id, world)) = home.map(|(pack, world)| (pack.id().to_owned(), world)) {
            self.play(&id, Door::World(world), cx);
        }
    }

    /// Learns how the maps of these jobs lie there, where nobody has looked at them since the program began.
    pub(super) fn know_maps(&mut self, is_wanted: impl Fn(&Job) -> bool, cx: &mut Context<Self>) {
        let translating = &self.translating;
        let jobs = translating.jobs.iter();
        let paths = jobs.filter(|job| job.is_map && is_wanted(job));
        let paths = paths.map(|job| job.modpack.clone());
        let paths: BTreeSet<_> = paths
            .filter(|path| !translating.lies.contains_key(path))
            .collect();
        let Some(bench) = self.bench().filter(|_| !paths.is_empty()) else {
            return;
        };
        let pictures = self.launcher.root().join(looks::SHOWN);
        let look = async move || {
            let asked = paths.iter().map(PathBuf::from).collect();
            let given = bench.given(asked).await.unwrap_or_default();
            let lies = given.iter().map(|given| Lies::of(given, &pictures));
            let known = paths.into_iter().zip(lies);
            known
                .filter_map(|(path, lies)| Some((path, lies?)))
                .collect::<Vec<_>>()
        };
        self.work(look, cx, |engine, known, cx| {
            if !known.is_empty() {
                engine.translating.lies.extend(known);
                engine.show_translating(cx);
            }
        });
    }

    // --- What is given for one ---

    /// Has somebody pick the map a resource pack is for, a file or a world's folder.
    pub(super) fn choose_map(&mut self, page: &str, zip: bool, cx: &mut Context<Self>) {
        let page = page.to_owned();
        shell::pick_one(zip, cx, move |engine, picked, cx| {
            engine.give(&page, vec![picked], cx)
        });
    }

    /// A map, its resource pack, or both were given where one of them is looked at.
    pub(super) fn give(&mut self, page: &str, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let look = self.translating.look.as_mut();
        let Some(look) = look.filter(|look| look.page == page) else {
            return;
        };
        let turn = look.reads_given();
        self.work(
            async move || bench.given(files).await,
            cx,
            move |engine, given, cx| {
                let Some(look) = engine.look_at_turn(turn) else {
                    return;
                };
                look.has_read_given();
                match given.ok().and_then(sort) {
                    Some(sorted) => engine.take_given(turn, sorted, cx),
                    None => engine.say(say::NO_MAP.say(cx), cx),
                }
                engine.show_translating(cx);
            },
        );
    }

    fn take_given(&mut self, turn: u64, given: Sorted, cx: &mut Context<Self>) {
        let Some(look) = self.look_at_turn(turn) else {
            return;
        };
        let page = look.page.clone();
        let is_alone = look.is_alone();
        // A resource pack that was looked at alone goes with the map that comes.
        let own = look.found().map(|found| PathBuf::from(found.folder()));
        let own = own.filter(|_| is_alone);
        let (instead, pack) = match given {
            Sorted {
                map: Some(map),
                pack,
            } => (map, pack.or(own)),
            Sorted {
                map: None,
                pack: Some(pack),
            } if !is_alone => return self.give_pack(pack, cx),
            Sorted { pack, .. } => match pack {
                Some(pack) => (pack, None),
                None => return,
            },
        };
        let mut pages = self.translating.pages.iter_mut();
        if let Some(place) = pages.find(|place| place.id == page) {
            let with = pack.map_or(With::Found, With::Given);
            (place.instead, place.with, place.only) = (Some(instead), with, None);
        }
        self.look_through(&page, cx);
    }

    /// Reads the map with this resource pack.
    pub(super) fn give_pack(&mut self, pack: PathBuf, cx: &mut Context<Self>) {
        let give = async move |bench: Bench| {
            let given = bench.give_map_pack(pack).await?;
            given.map(Some).ok_or_else(|| say::NO_PACK.to_owned())
        };
        self.choose_map_pack(give, cx);
    }

    // --- At work ---

    /// What of a map is translated, and what keeps it from where it is played.
    pub(super) fn map_work(&self, job: &Job, notes: &Notes) -> Option<MapWork> {
        let hold = job.after.as_ref().and_then(|after| after.place.hold);
        let lines = job.quality.as_ref().map(|quality| {
            let all = quality.rows.saturating_sub(quality.kept_source);
            (all.saturating_sub(quality.in_pack), quality.in_pack)
        });
        job.is_map.then(|| MapWork {
            lines: lines.unwrap_or_default(),
            pictures: job.after.as_ref().map_or(0, |after| after.pictures),
            in_place: job.in_place,
            is_open: hold == Some(translator::Hold::World),
            saving: notes.files.is_saving,
        })
    }

    // --- What came of it ---

    pub(super) fn map_done(&self, job: &Job, notes: &Notes, others: Vec<WayLeft>) -> MapDone {
        let after = job.after.as_ref();
        let made = after.iter().flat_map(|after| &after.made);
        let made: Vec<_> = made.map(|made| written(made, job)).collect();
        MapDone {
            way: say::way(chosen_way(job)),
            goes_in: job.in_place,
            names: after.map_or(0, |after| names(&after.left)),
            others,
            home: self
                .home_of(&job.modpack)
                .map(|(pack, _)| pack.id().to_owned().into()),
            saving: notes.files.is_saving,
            undoing: notes.back.undoing.clone(),
            // It may be there again since.
            undone: notes.back.undone.filter(|_| made.is_empty()),
            made,
        }
    }

    /// What comes of a map in this way, somewhere else than where its translation goes by itself. One that waits for the
    /// game to let go of its world comes out beside that, and nothing waits any more.
    pub(super) fn save_map(
        &mut self,
        id: &str,
        way: data::MapWay,
        to: SaveTo,
        cx: &mut Context<Self>,
    ) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        if working::waits_for_game(job) && !is_in_map(job) {
            let beside = async |bench: Bench, id: String| bench.put_beside(id).await.map(Some);
            return self.save(id, beside, cx, |engine, _, job, cx| engine.follow(job, cx));
        }
        let to = match to {
            SaveTo::Folder => translator::SaveTo::Folder,
            SaveTo::Zip => translator::SaveTo::Zip,
        };
        let way = say::chosen_way(way);
        let save = async move |bench: Bench, id: String| bench.save_map(id, way, to).await;
        self.save(id, save, cx, move |engine, id, _, cx| {
            let word = match way.changes_map() {
                true => say::COPY_SAVED,
                false => say::PACK_SAVED,
            };
            engine.say(word.say(cx), cx);
            engine.read_finished(id, cx);
        });
    }

    /// Shows what came of a map where it lies, or the backup of a world that was put back.
    pub(super) fn show_map(&mut self, id: &str, cx: &mut Context<Self>) {
        let after = self.translating.job(id).and_then(|job| job.after.as_ref());
        let made = after.iter().flat_map(|after| &after.made);
        // Where the map is that was changed itself is known.
        let made = made.min_by_key(|made| made.place == Place::InPlace);
        let made = made.map(|made| PathBuf::from(&made.path));
        let notes = self.translating.notes(id);
        notes.forget_problem();
        let Some(file) = notes.back.backup.clone().or(made) else {
            return;
        };
        match file.exists() {
            true => cx.reveal_path(&file),
            false => notes.problem = Some(say::problem(&format!("made-gone: {}", file.display()))),
        }
    }

    // --- Taking it out ---

    fn job_and_world(&self, id: &str) -> Option<(String, PathBuf)> {
        let job = self.translating.job(id)?;
        Some((job.id.clone(), PathBuf::from(&job.modpack)))
    }

    /// Takes the translation out of its map. What was played since only goes once somebody has said so, and not before the
    /// world as it is now is in a backup.
    pub(super) fn undo_map(&mut self, id: &str, how: IfChanged, cx: &mut Context<Self>) {
        let (Some(job), Some(bench)) = (self.job_and_world(id), self.bench()) else {
            return;
        };
        let notes = self.translating.notes(id);
        let back = &mut notes.back;
        if back.is_busy() {
            return;
        }
        let stop = CancellationToken::new();
        match &mut back.undoing {
            Some(Undoing::Changed { backs_up, .. }) if how == IfChanged::Lose => {
                (*backs_up, back.stop) = (true, Some(stop.clone()));
            }
            undoing => *undoing = Some(Undoing::Doing),
        }
        back.turn += 1;
        let turn = back.turn;
        notes.forget_problem();
        let (id, launcher) = (id.to_owned(), self.launcher.clone());
        self.work(
            async move || take_job_out(&bench, &launcher, job, how, &stop).await,
            cx,
            move |engine, taken, cx| {
                engine.was_undone(&id, turn, taken, cx);
                engine.show_translating(cx);
            },
        );
    }

    fn was_undone(
        &mut self,
        id: &str,
        turn: u64,
        taken: Result<TakenOut, String>,
        cx: &mut Context<Self>,
    ) {
        let notes = self.translating.notes(id);
        let back = &mut notes.back;
        // Whoever has said something else since doesn't wait for this, but a map that is put back is.
        if back.turn != turn && !matches!(taken, Ok(TakenOut::Out { .. })) {
            return;
        }
        back.stop = None;
        back.undoing = match taken {
            Ok(TakenOut::Out { kept, backup }) => {
                back.undone = Some(match (kept, &backup) {
                    (0, Some(_)) => Undone::BackedUp,
                    (0, None) => Undone::Whole,
                    _ => Undone::Kept,
                });
                back.backup = backup;
                None
            }
            Ok(TakenOut::Held { in_world: true }) => Some(Undoing::Open),
            Ok(TakenOut::Held { in_world: false }) => Some(Undoing::Playing),
            Ok(TakenOut::Changed(files)) => Some(Undoing::Changed {
                files,
                backs_up: false,
            }),
            Err(error) => {
                log::warn!("job {id} stays in its map: {error}");
                notes.problem = Some(say::problem(&error));
                None
            }
        };
        self.read_finished(id, cx);
    }

    /// Takes it out for somebody who isn't on its page and can't be asked: what was played stays.
    pub(super) fn take_out_of_map(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.job_and_world(id) else {
            return;
        };
        let launcher = self.launcher.clone();
        let undo = async move |bench: Bench, _: String| {
            let (how, never) = (IfChanged::Keep, CancellationToken::new());
            match take_job_out(&bench, &launcher, job, how, &never).await? {
                TakenOut::Held { in_world: false } => {
                    Err("game-running: The game is running.".to_owned())
                }
                TakenOut::Held { .. } => Err("world-open: The world is open.".to_owned()),
                TakenOut::Out { .. } | TakenOut::Changed(_) => Ok(()),
            }
        };
        self.tell(id, undo, cx, |engine, id, (), cx| {
            engine.say(say::OUT_OF_WORLD.say(cx), cx);
            engine.read_finished(id, cx);
        });
    }

    /// Looks at what is still missing before the map comes out in this way, too. Without anything there is no price to see,
    /// and it goes on at once.
    pub(super) fn translate_way(
        &mut self,
        page: &str,
        id: &str,
        way: data::MapWay,
        cx: &mut Context<Self>,
    ) {
        let way = say::chosen_way(way);
        let left = self.translating.notes(id).finished.ways_left();
        let left = left.iter().find(|left| left.way == way);
        if let Some(nothing) = left.filter(|left| left.lines == 0 && left.pictures == 0) {
            let price = nothing.quote.as_ref().map(say::price).unwrap_or_default();
            let scope = self.translating.job(id).and_then(|job| job.scope.clone());
            let order = Order {
                scope: Some(Scope {
                    way,
                    ..scope.unwrap_or_default()
                }),
                apply: Some(true),
                price,
                ..Order::default()
            };
            let go_on = async move |bench: Bench, id: String| bench.resume_job(id, order).await;
            return self.tell_and_keep(id, go_on, cx);
        }
        let mut pages = self.translating.pages.iter_mut();
        let Some(place) = pages.find(|place| place.id == page) else {
            return;
        };
        place.more = Some((id.to_owned(), way));
        self.look_through(page, cx);
    }
}

/// Whether the translation is where the map is played, and not only beside it.
pub(super) fn is_in_map(job: &Job) -> bool {
    let mut made = job.after.iter().flat_map(|after| &after.made);
    made.any(|made| made.place == Place::InPlace)
}

pub(super) fn chosen_way(job: &Job) -> MapWay {
    job.scope
        .as_ref()
        .map(|scope| scope.way)
        .unwrap_or_default()
}

/// The name of the world whose folder this is, if it is one of this game.
fn world_in<'f>(game: &str, folder: &'f str) -> Option<&'f str> {
    let inside = folder.strip_prefix(game)?.trim_start_matches(['/', '\\']);
    let world = inside.strip_prefix(SAVES)?.strip_prefix(['/', '\\'])?;
    (!world.is_empty() && !world.contains(['/', '\\'])).then_some(world)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::ground::threads;

    fn given(path: &str, what: What) -> Given {
        Given {
            path: path.to_owned(),
            what,
            name: path.to_owned(),
            folder: false,
            bytes: None,
            minecraft: None,
            icon: None,
            packs: Vec::new(),
            error: None,
        }
    }

    #[test]
    fn a_copy_is_played_where_it_lies_beside_its_world() {
        let made = |path: &str, place, zip| Made {
            what: MadeKind::Map,
            path: path.to_owned(),
            directory: path.to_owned(),
            zip,
            place,
            behind: false,
            backup: None,
        };
        let world = r"\\?\C:\game\saves\Castle";
        let copy = made(r"C:\game\saves\Castle 한글패치", Place::New, false);
        assert_eq!(played(world, &[copy]), r"\\?\C:\game\saves\Castle 한글패치");
        for other in [
            made(r"C:\game\saves\Castle", Place::InPlace, false),
            made(r"C:\game\saves\Castle.zip", Place::New, true),
            made(r"D:\maps\Castle 한글패치", Place::New, false),
        ] {
            assert_eq!(played(world, &[other]), world);
        }
    }

    #[test]
    fn a_map_and_its_pack_are_told_apart_in_any_order() {
        for files in [
            [given("map.zip", What::Map), given("pack.zip", What::Pack)],
            [given("pack.zip", What::Pack), given("map.zip", What::Map)],
        ] {
            let sorted = sort(files.into()).unwrap();
            assert_eq!(sorted.map.unwrap(), Path::new("map.zip"));
            assert_eq!(sorted.pack.unwrap(), Path::new("pack.zip"));
        }
        // Beside a map something else only lay there.
        let beside = [given("map.zip", What::Map), given("a.txt", What::Other)];
        assert_eq!(sort(beside.into()).unwrap().pack, None);
        assert_eq!(sort(vec![given("a.txt", What::Other)]), None);
        let two = [given("a.zip", What::Map), given("b.zip", What::Map)];
        assert_eq!(sort(two.into()), None);
    }

    #[test]
    fn a_world_belongs_to_the_game_that_has_it() {
        let game = "/games/drehmal/game";
        let world = |folder| world_in(game, folder);
        assert_eq!(world("/games/drehmal/game/saves/World"), Some("World"));
        assert_eq!(world("/games/drehmal/game/saves/World/region"), None);
        assert_eq!(world("/games/drehmal/game/saves"), None);
        assert_eq!(world("/home/Downloads/World"), None);
        // Another folder that only begins like it.
        assert_eq!(world("/games/drehmal/game2/saves/World"), None);
    }

    #[test]
    fn lines_of_a_map_are_counted_apart_from_its_packs() {
        let files = [
            ("level.dat!/signs/overworld", 32),
            ("resources.zip!/assets/moru/lang/en_us.json", 871),
            ("level.dat!/functions", 5),
        ];
        assert_eq!(apart(files.into_iter()), (37, 871));
    }

    /// What happens to a world, in this order, when its translation is taken out in this way.
    fn happens(
        how: IfChanged,
        is_open: bool,
        keep: impl Fn(&CancellationToken) -> Result<(), String>,
    ) -> (Vec<&'static str>, Result<TakenOut, String>) {
        let (stop, done) = (CancellationToken::new(), RefCell::new(Vec::new()));
        let undone = threads().block_on(take_out(
            how,
            &stop,
            async || Ok(is_open),
            async || {
                keep(&stop)?;
                done.borrow_mut().push("kept");
                Ok(PathBuf::from("backups/World.zip"))
            },
            async || {
                done.borrow_mut().push("undone");
                Ok(MapUndo::Undone { kept: 0 })
            },
        ));
        (done.into_inner(), undone)
    }

    #[test]
    fn what_was_played_only_goes_once_it_is_in_a_backup() {
        let (done, taken) = happens(IfChanged::Lose, false, |_| Ok(()));
        assert_eq!(done, ["kept", "undone"]);
        assert!(matches!(
            taken,
            Ok(TakenOut::Out {
                backup: Some(_),
                ..
            })
        ));
        // The others take nothing away that somebody has done.
        for how in [IfChanged::Ask, IfChanged::Keep] {
            let (done, _) = happens(how, false, |_| panic!("there is nothing to keep"));
            assert_eq!(done, ["undone"]);
        }
    }

    #[test]
    fn without_a_backup_the_world_stays_as_it_is() {
        let (done, taken) = happens(IfChanged::Lose, false, |_| Err("the disk is full".into()));
        assert_eq!((done.len(), taken.is_err()), (0, true));
        // Nor does anything go once somebody has stopped it, however late.
        let (done, taken) = happens(IfChanged::Lose, false, |stop| {
            stop.cancel();
            Ok(())
        });
        assert_eq!((done, taken.is_err()), (vec!["kept"], true));
        // A world that is open can neither be kept nor put back.
        let (done, taken) = happens(IfChanged::Lose, true, |_| Ok(()));
        assert_eq!(
            (done.len(), taken),
            (0, Ok(TakenOut::Held { in_world: true }))
        );
    }
}
