//! The ways a map can be translated in, for the start page and for a job that
//! finished in one of them: what each costs, what it writes and where, and
//! the room that takes.

use moru_core::world::{MadeKind, MapInfo};
use moru_runtime::is_played;
use moru_translate::scope::{DISK_SHORT, NO_ROOM, WayWork};

use super::scope::{Scanned, lines_left};
use super::*;
use crate::maps::{Place, goes_into_world};

/// One way to translate the open map.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WayView {
    #[serde(flatten)]
    pub work: WayWork,
    /// What it costs with each preset.
    pub offers: Vec<Offer>,
    /// What it writes and where, as things are now.
    pub makes: Vec<Makes>,
    /// The room that takes; none for a resource pack alone, which is small.
    pub room: Option<Room>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Makes {
    pub what: MadeKind,
    pub place: Place,
}

/// In bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Room {
    pub needs: u64,
    pub free: u64,
}

/// What a job still lacks before its map can be saved in a way.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WayLeft {
    pub way: MapWay,
    /// Lines nobody translated yet, and pictures nobody looked at. None of
    /// both: it can be saved at once.
    pub lines: usize,
    pub pictures: usize,
    /// What going on with the job for them costs.
    pub quote: Option<Quote>,
    /// Why nobody can choose it, as in [`WayWork::blocked`].
    pub blocked: Option<&'static str>,
}

/// Where a map and the resource pack chosen for it are.
#[derive(Clone, Copy)]
struct Played<'a> {
    map: &'a Path,
    pack: Option<&'a Path>,
    /// Whether they are changed there.
    in_place: bool,
}

impl Played<'_> {
    fn makes(&self, way: MapWay) -> Vec<Makes> {
        let made = |what, in_place| Makes {
            what,
            place: if in_place { Place::InPlace } else { Place::New },
        };
        let mut makes = Vec::new();
        if way.changes_map() {
            makes.push(made(MadeKind::Map, self.in_place));
            let pack = self.pack.map(|pack| self.in_place && is_played(pack));
            makes.extend(pack.map(|in_place| made(MadeKind::Pack, in_place)));
        }
        if way.adds_pack() {
            makes.push(made(MadeKind::Added, false));
        }
        makes
    }

    /// The room its files take on the disk that has the least to spare. None
    /// when a disk doesn't say.
    fn room(&self, info: &MapInfo, jobs: &Path) -> Option<Room> {
        let on = |folder: &Path, needs| {
            let free = fs4::available_space(folder).ok()?;
            Some(Room { needs, free })
        };
        let folder = self.map.parent()?;
        let pack = self.pack.and(info.pack.as_ref());
        let pack = pack.map_or(0, |pack| pack.bytes);
        if !self.in_place {
            let whole = match self.map.is_file() {
                true => self.map.metadata().ok()?.len(),
                false => info.bytes,
            };
            return on(folder, whole + pack);
        }
        let here = on(folder, info.text_bytes + pack)?;
        if on_one_disk(folder, jobs) {
            return Some(here);
        }
        // The originals move to the job, which is a copy on another disk.
        let there = on(jobs, info.text_bytes + pack)?;
        let to_spare = |room: &Room| i128::from(room.free) - i128::from(room.needs);
        [here, there].into_iter().min_by_key(to_spare)
    }
}

/// Whether a file can be in both folders at once.
#[cfg(unix)]
fn on_one_disk(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let disk = |path: &Path| path.metadata().map(|meta| meta.dev()).ok();
    disk(one).is_some_and(|one| disk(other) == Some(one))
}

#[cfg(windows)]
fn on_one_disk(one: &Path, other: &Path) -> bool {
    let disk = |path: &Path| {
        path.canonicalize()
            .ok()?
            .components()
            .next()
            .map(|disk| disk.as_os_str().to_owned())
    };
    disk(one).is_some_and(|one| disk(other) == Some(one))
}

impl Workbench {
    /// The ways to translate the scanned map, none for a modpack. `offers` are
    /// for the way its scope says.
    pub(super) fn way_views(
        &self,
        scanned: &mut Scanned,
        offers: &[Offer],
        in_place: bool,
    ) -> Vec<WayView> {
        let works = scanned.scan.ways(Some(&scanned.scope));
        if works.is_empty() {
            return Vec::new();
        }
        // Both ways that change the map translate the same.
        let changes_map = scanned.scope.way.changes_map();
        let other = Scope {
            way: match changes_map {
                true => MapWay::Pack,
                false => MapWay::Overwrite,
            },
            ..scanned.scope.clone()
        };
        scanned.scan.rescope(Some(&other));
        let others = self.offers(scanned);
        scanned.scan.rescope(Some(&scanned.scope));
        let played = Played {
            map: &scanned.folder,
            pack: scanned.pack.as_deref(),
            in_place,
        };
        let info = scanned.scan.map.as_ref();
        let room = info.and_then(|info| played.room(info, &self.jobs_dir()));
        let view = |mut work: WayWork| {
            let room = room.filter(|_| work.way.changes_map());
            if room.is_some_and(|room| room.needs > room.free) {
                work.blocked = work.blocked.or(Some(NO_ROOM));
            }
            let offers = match work.way.changes_map() == changes_map {
                true => offers.to_vec(),
                false => others.clone(),
            };
            WayView {
                makes: played.makes(work.way),
                work,
                offers,
                room,
            }
        };
        works.into_iter().map(view).collect()
    }

    /// Whether the disk takes what the job writes for its map: nothing is
    /// spent on what has no room.
    pub(super) fn require_room(&self, job: &JobDir, map: &MapInfo) -> Result<(), String> {
        let JobRecord {
            modpack, options, ..
        } = &job.record;
        if !(options.apply && options.map_way().changes_map()) {
            return Ok(());
        }
        let played = Played {
            map: Path::new(modpack),
            pack: options.map_pack.as_deref().map(Path::new),
            in_place: goes_into_world(options),
        };
        match played.room(map, &self.jobs_dir()) {
            Some(room) if room.needs > room.free => Err(DISK_SHORT.into()),
            _ => Ok(()),
        }
    }

    /// What the job's map still needs before it can be saved in each way.
    pub async fn map_ways_left(&self, id: String) -> Result<Vec<WayLeft>, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_look(&id)?;
            let job = this.open_job(&id)?;
            let own = job.record.options.scope.clone().unwrap_or_default();
            let mut scan = this.scan_job(&job, Some(&own))?;
            let works = scan.ways(Some(&own));
            let left = works.into_iter().map(|work| {
                let scope = Scope {
                    way: work.way,
                    ..own.clone()
                };
                scan.rescope(Some(&scope));
                let lines = lines_left(&job, &scan)?;
                let pictures = this.unread(Some(&job), job.record.pictures_reader(), &scan);
                let quote = match lines + pictures {
                    0 => None,
                    _ => Some(this.quote_rest(&job, &scan, false)?),
                };
                Ok(WayLeft {
                    way: work.way,
                    lines,
                    pictures,
                    quote,
                    blocked: work.blocked,
                })
            });
            left.collect()
        })
        .await
    }
}
