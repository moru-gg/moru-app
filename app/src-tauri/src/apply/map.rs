//! A map's translation where the map is played: in its world folder, and
//! among the resource packs of the game that has it. What it replaces is kept
//! with the job ([`Originals`]), and 「되돌리기」 puts all of it back. A pack that
//! is new there is switched on in `options.txt`, as a modpack's is.

use std::path::{Path, PathBuf};

use moru_core::world::{self, IfChanged, MadeKind, MapUndo, MapWay, Originals};
use moru_runtime::{MapPlaces, game_of};
use moru_translate::JobDir;

use super::options::{self, Edit};
use super::root::{Dir, Entry};
use super::{GameState, OPTIONS, digest, game, read_options};
use crate::jobs::{FinishStep, Hold, Taken, map_stamp};
use crate::locations::Notes;
use crate::{Workbench, blocking, detail};

/// The job's note of the packs it switched on.
const NOTE: &str = "map-packs";
const OPEN: &str = "world-open: ";

impl Workbench {
    /// What keeps the job's translation out of its map, or in it, right now.
    pub(crate) fn map_held(&self, job: &JobDir, way: MapWay, game_closed: bool) -> Option<Taken> {
        let wait = |hold| Some(Taken::Wait(hold, None, None));
        let map = Path::new(&job.record.modpack);
        let is_open = world::is_open(map);
        if is_open == Some(true) {
            return wait(Hold::World);
        }
        // The game reads its packs as it starts, and writes its options as it
        // ends. For a world from before 1.16 nothing but it says who has it.
        let game = world::folder(map).and_then(|world| game_of(&world))?;
        let has_pack = job.record.options.map_pack.is_some()
            || way.adds_pack()
            || switched_on(self, job).is_some_and(|edits| !edits.is_empty());
        if is_open == Some(false) && !has_pack {
            return None;
        }
        match game::state(&game) {
            GameState::Running => wait(Hold::Game),
            GameState::Unknown if !game_closed => wait(Hold::GameUnsure),
            _ => None,
        }
    }

    /// Put what comes out of the job's map in this `way` where the map is
    /// played. Another job's translation goes out of it first.
    pub(crate) fn put_into_map(
        &self,
        job: &JobDir,
        way: MapWay,
        game_closed: bool,
    ) -> Result<Taken, String> {
        let Ok(_gate) = self.apply_gate() else {
            return Ok(Taken::Wait(Hold::Game, None, None));
        };
        let _applying = self.busy(crate::updater::Activity::Applying);
        if let Some(wait) = self.map_held(job, way, game_closed) {
            return Ok(wait);
        }
        if let Some(other) = job.in_its_map().filter(|other| *other != job.dir) {
            let id = other.file_name().and_then(|id| id.to_str());
            let other = self.open_job(id.ok_or("Invalid job folder.")?)?;
            let _lease = self.lease(&other.record.id, None)?;
            // What was played stays in the map.
            if self.take_out(&other, IfChanged::Keep)? == MapUndo::Open {
                return Ok(Taken::Wait(Hold::World, None, None));
            }
            self.taken_out(&other)?;
            self.tell_job(&other.record.id);
        }
        let places = MapPlaces::in_place(job, way, &self.export_name(job))?
            .ok_or("A map that is a ZIP is never changed itself.")?;
        let saved = match self.save_places(job, &places) {
            Err(error) if error.starts_with(OPEN) => {
                return Ok(Taken::Wait(Hold::World, None, None));
            }
            saved => saved?,
        };
        self.switch_on(job, &places)?;
        *crate::lock(&self.0.looks) = None;
        Ok(Taken::Saved(saved, map_stamp(job)?))
    }

    /// Have the game the map is in use the packs that are new there, the one
    /// that goes above the others last.
    fn switch_on(&self, job: &JobDir, places: &MapPlaces) -> Result<(), String> {
        let chosen = job.record.options.map_pack.as_deref().map(Path::new);
        let corrected = places.pack.as_deref().filter(|pack| Some(*pack) != chosen);
        let packs = [corrected, places.added.as_deref()].into_iter().flatten();
        let packs = packs.filter(|pack| pack.exists());
        let mut edits = switched_on(self, job).unwrap_or_default();
        for pack in packs {
            let (Some(folder), Some(name)) = (pack.parent(), pack.file_name()) else {
                continue;
            };
            let Some(game) = folder.parent().filter(|_| folder.ends_with(super::PACKS)) else {
                continue;
            };
            let version = job.record.options.minecraft_version.as_deref();
            let format = moru_core::output::pack_format_for_minecraft_version(version, u32::MAX);
            let id = options::pack_id(&name.to_string_lossy(), format <= 3);
            // The game is often a later one than the map, and so than its packs.
            // Where nobody knows it, one that a person chose may be for any.
            let any_version = match self.0.shell.fits(game, pack) {
                Some(fits) => !fits,
                None => corrected == Some(pack),
            };
            let edit = change_options(game, |text| {
                options::edit(text, Some(&id), None, format <= 3, any_version)
            })?;
            let known =
                |edit: &SwitchedOn| edit.game == game && edit.edit.pack.as_ref() == Some(&id);
            if let Some(edit) = edit.flatten().filter(|_| !edits.iter().any(known)) {
                edits.push(SwitchedOn {
                    game: game.to_owned(),
                    edit,
                });
            }
        }
        Notes::new(self, job)?.put(NOTE, edits)
    }

    /// Take the job's translation out of its map again, and its packs out of
    /// the game. `changed` says what becomes of files that somebody changed
    /// since, mostly by playing.
    pub async fn undo_map(&self, id: String, changed: IfChanged) -> Result<MapUndo, String> {
        let lease = self.lease_for_change(&id, None).await?;
        let this = self.clone();
        blocking(move || {
            let _lease = lease;
            let _gate = this.apply_gate()?;
            let _applying = this.busy(crate::updater::Activity::Applying);
            let job = this.open_job(&id)?;
            let undone = this.take_out(&job, changed)?;
            if matches!(undone, MapUndo::Undone { .. }) {
                // What the person took out stays out.
                this.taken_out(&job)?;
                this.tell_job(&id);
            }
            Ok(undone)
        })
        .await
    }

    fn take_out(&self, job: &JobDir, changed: IfChanged) -> Result<MapUndo, String> {
        let originals = Originals::of(&job.dir);
        // Without one it is out already: moru was stopped before it had noted
        // that.
        let receipt = originals.receipt()?;
        let packs = [MadeKind::Pack, MadeKind::Added];
        let packs = packs.into_iter();
        let mut packs = packs.filter_map(|what| receipt.as_ref()?.path(what));
        let edits = switched_on(self, job).unwrap_or_default();
        let mut games: Vec<PathBuf> = edits.iter().map(|on| on.game.clone()).collect();
        games.extend(packs.find_map(|pack| game_with(&pack)));
        if games
            .iter()
            .any(|game| game::state(game) == GameState::Running)
        {
            return Ok(MapUndo::Open);
        }
        let undone = originals.undo(changed)?;
        if matches!(undone, MapUndo::Undone { .. }) {
            for SwitchedOn { game, edit } in &edits {
                change_options(game, |text| Some((options::revert(text, edit), ())))?;
            }
            Notes::new(self, job)?.put(NOTE, Vec::<SwitchedOn>::new())?;
        }
        Ok(undone)
    }

    /// The person took the translation out of its map: it stays out.
    fn taken_out(&self, job: &JobDir) -> Result<(), String> {
        *crate::lock(&self.0.looks) = None;
        self.forget_made(job)?;
        self.drop_step(job, FinishStep::Place)
    }

    /// The job's map was at `was` and is somewhere else now: what was put into
    /// it is there, too.
    pub(crate) fn map_moved(&self, job: &JobDir, was: &Path) -> Result<(), String> {
        let map = Path::new(&job.record.modpack);
        Originals::of(&job.dir).moved(was, map)?;
        let (Some(was), Some(now)) = (saves_of(was), saves_of(map)) else {
            return Ok(());
        };
        let mut edits = switched_on(self, job).unwrap_or_default();
        for on in edits.iter_mut().filter(|on| on.game == was) {
            on.game = now.to_owned();
        }
        Notes::new(self, job)?.put(NOTE, edits)
    }

    /// Whether Minecraft has the world at `path` open. Cheap: it only looks at
    /// the lock.
    pub async fn is_map_open(&self, path: PathBuf) -> Result<bool, String> {
        blocking(move || Ok(world::is_open(&path) == Some(true))).await
    }
}

/// A pack that a game was told to use.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct SwitchedOn {
    game: PathBuf,
    edit: Edit,
}

fn switched_on(wb: &Workbench, job: &JobDir) -> Option<Vec<SwitchedOn>> {
    let notes = Notes::new(wb, job).ok()?;
    notes.get::<Vec<SwitchedOn>>(NOTE).ok()?
}

/// The folder that has the `saves` the world `map` is in.
fn saves_of(map: &Path) -> Option<&Path> {
    map.parent()?.parent()
}

/// The folder of the game whose resource pack is at `pack`.
fn game_with(pack: &Path) -> Option<PathBuf> {
    let folder = pack.parent()?;
    let game = folder.ends_with(super::PACKS).then(|| folder.parent())??;
    Some(game.to_owned())
}

/// Write what `change` makes of the options of `game`, where the app can read
/// them.
pub(super) fn change_options<T>(
    game: &Path,
    change: impl FnOnce(&str) -> Option<(String, T)>,
) -> Result<Option<T>, String> {
    let root = Dir::open(game).map_err(detail)?;
    let Some(text) = read_options(&root, "") else {
        return Ok(None);
    };
    let Some((new, changed)) = change(&text) else {
        return Ok(None);
    };
    if new != text {
        let keep = match root.entry(OPTIONS).map_err(detail)? {
            Entry::File(keep) => Some(keep),
            Entry::Missing | Entry::Other => None,
        };
        let bytes = new.as_bytes();
        root.write(OPTIONS, &mut &*bytes, keep, &digest(bytes))
            .map_err(detail)?;
    }
    Ok(Some(changed))
}
