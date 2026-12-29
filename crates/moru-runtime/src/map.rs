//! A map's delivery: the whole save with its translation, a resource pack of
//! what that alone can show, and the translation alone for whoever has the
//! map themselves.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use moru_core::handlers::is_picture;
use moru_core::output::{FileOutput, RefusedRow};
use moru_core::scanner::ScanResult;
use moru_core::world::patch::{self, Applied, Patch};
use moru_core::world::pictures::MapTile;
use moru_core::world::{
    self, Changes, InPlace, Left, MadeKind, MapInfo, MapSource, MapWay, Originals, PackFiles, Place,
};
use moru_translate::budget::Work;
use moru_translate::job::now_ms;
use moru_translate::pictures::Readings;
use moru_translate::review::{Review, ReviewFilter, ReviewRow, RowId, Withheld};
use moru_translate::{JobDir, JobOptions, LaneFile, lane_files, scope};
use moru_web_client::{
    CancellationToken, MapMetadata, MapReceipt, MapUpload, PublicModel, WebClient,
};
use serde::Serialize;

use crate::deliver::{Names, PackName, PublishError, listed_cost, still_approved};
use crate::pictures::{self, FontShelf, Gallery, Now};

const EMPTY: &str = "pack-empty: A resource pack alone shows none of this translation.";

/// What came out of a job's map.
#[derive(Debug, Serialize)]
pub struct SavedMap {
    /// The map with everything in it.
    pub map: Option<MapExport>,
    /// The resource pack that was chosen for it, corrected; none when there is
    /// nothing in it to translate.
    pub pack: Option<PathBuf>,
    /// A resource pack with what that alone can show.
    pub added: Option<MapPackExport>,
    /// Texts that differ from the map's, each counted once.
    pub translated: usize,
    /// Pictures with their words translated.
    pub pictures: usize,
    /// Rows it goes without, to fix in review.
    pub withheld: Withheld,
    /// Texts the map keeps whatever is translated.
    pub left: Vec<Left>,
    /// The map and its pack were changed where they are, and can be taken
    /// back ([`Originals::undo`]).
    pub in_place: bool,
}

/// A job's map with its translation in it.
#[derive(Debug, Serialize)]
pub struct MapExport {
    pub path: PathBuf,
    /// Files that differ from the map's.
    pub changed: usize,
    /// Files of the map's zip whose names lead out of it; this one has none.
    pub dropped: Vec<String>,
}

/// What a resource pack alone translates of a job's map, as one.
#[derive(Debug, Serialize)]
pub struct MapPackExport {
    pub path: PathBuf,
    /// How many of those lines are translated with it.
    pub translated: usize,
    /// [`MapInfo::pack_rows`]: how many there are.
    pub of: usize,
    /// Pictures with their words translated.
    pub pictures: usize,
}

/// A job's translation of a map, to share without the map.
#[derive(Debug, Serialize)]
pub struct MapPatch {
    pub path: PathBuf,
    /// [`MapInfo::fingerprint`] of the map it is for.
    pub fingerprint: String,
    /// Translated rows in it.
    pub rows: usize,
    /// Pictures with their words translated.
    pub pictures: usize,
    pub bytes: u64,
    /// Rows it goes without, to fix in review.
    pub withheld: Withheld,
}

/// A copy of a map with someone's translation.
#[derive(Debug, Serialize)]
pub struct MapPatched {
    pub path: PathBuf,
    /// The resource pack that was chosen for it, corrected, beside the copy.
    pub pack: Option<PathBuf>,
    /// Files that differ from the map's.
    pub changed: usize,
    /// Texts that differ, each counted once.
    pub translated: usize,
    /// Rows of the patch the map has no place for.
    pub unmatched: usize,
    /// Rows of the map the patch says nothing about.
    pub missing: usize,
    /// Map items that got a new picture.
    pub pictures: usize,
    /// Pictures of the patch the map has no place for.
    pub pictures_unmatched: usize,
    /// Rows whose translation the map can't take.
    pub refused: Vec<RefusedRow>,
    /// Texts the map keeps whatever is translated.
    pub left: Vec<Left>,
    /// Files of the map's zip whose names lead out of it; the copy has none.
    pub dropped: Vec<String>,
}

/// Where the copy of a map translated to `target` goes in `folder`: named
/// like a pack's export, `<map> 한글패치` into Korean, and numbered while that
/// is taken.
fn map_copy_path(target: &str, map: &PackName, folder: &Path, zip: bool) -> PathBuf {
    let names = Names::new(target, map);
    let extension = if zip { ".zip" } else { "" };
    free(folder, |n| names.folder(n) + extension)
}

/// [`map_copy_path`] for the resource pack of a map's lines.
fn map_pack_path(target: &str, map: &PackName, folder: &Path) -> PathBuf {
    let names = Names::new(target, map);
    free(folder, |n| names.line_pack(n))
}

/// The first of these names that `folder` has nothing by.
fn free(folder: &Path, name: impl Fn(usize) -> String) -> PathBuf {
    (1..)
        .map(|n| folder.join(name(n)))
        .find(|path| path.symlink_metadata().is_err())
        .expect("a free name")
}

/// Where what comes out of a job's map goes.
#[derive(Clone, Debug)]
pub struct MapPlaces {
    /// The map with everything in it: a zip when this ends in `.zip`, and a
    /// world folder otherwise.
    pub map: Option<PathBuf>,
    /// The resource pack that was chosen for it, corrected.
    pub pack: Option<PathBuf>,
    /// A resource pack with what that alone can show.
    pub added: Option<PathBuf>,
    /// These are where all of it is played: the map is changed itself, and so
    /// is a pack that is there ([`world::overwrite`]). Otherwise nothing may
    /// be there yet, except a folder that is no world for the map.
    pub in_place: bool,
}

impl MapPlaces {
    /// New files for the job's map, called `name`, that goes this `way`: under
    /// free names in the folder `out`, or the first of them at `out` itself
    /// and the others where its [`packs_beside`] are.
    pub fn new(job: &JobDir, way: MapWay, name: &PackName, out: &Path, zip: bool) -> Self {
        let record = &job.record;
        let target = &record.target;
        let map = way.changes_map().then(|| placed(out, target, name, zip));
        let beside = &packs_beside(map.as_deref(), out);
        let chosen = record.options.map_pack.as_deref().filter(|_| map.is_some());
        let pack = chosen.map(|pack| corrected(target, Path::new(pack), beside));
        let added = way.adds_pack().then(|| match beside.is_dir() {
            true => map_pack_path(target, name, beside),
            false => beside.to_owned(),
        });
        Self {
            map,
            pack,
            added,
            in_place: false,
        }
    }

    /// Where the job's map, called `name`, is played: its world folder, and
    /// for the packs the game's folder of them. Outside of a game they are
    /// beside the map and beside the pack. None for a map that is a zip.
    pub fn in_place(job: &JobDir, way: MapWay, name: &PackName) -> Result<Option<Self>, String> {
        let record = &job.record;
        let Some(world) = world::folder(Path::new(&record.modpack)) else {
            return Ok(None);
        };
        let target = &record.target;
        let packs = game_of(&world).map(|game| game.join(PACKS));
        let earlier = Originals::of(&job.dir).receipt()?;
        let earlier = |what| earlier.as_ref().and_then(|receipt| receipt.path(what));
        let chosen = record.options.map_pack.as_deref().map(Path::new);
        let pack = chosen.filter(|_| way.changes_map()).map(|pack| {
            if is_played(pack) {
                return pack.to_owned();
            }
            earlier(MadeKind::Pack)
                .filter(|earlier| earlier.exists())
                .unwrap_or_else(|| {
                    let beside = packs.as_deref().unwrap_or(folder_of(pack));
                    corrected(target, pack, beside)
                })
        });
        let added = way.adds_pack().then(|| {
            earlier(MadeKind::Added)
                .filter(|earlier| earlier.exists())
                .unwrap_or_else(|| {
                    let beside = packs.as_deref().unwrap_or(folder_of(&world));
                    map_pack_path(target, name, beside)
                })
        });
        Ok(Some(Self {
            map: way.changes_map().then_some(world),
            pack,
            added,
            in_place: true,
        }))
    }

    fn way(&self) -> MapWay {
        match (&self.map, &self.added) {
            (Some(_), Some(_)) => MapWay::Both,
            (None, Some(_)) => MapWay::Pack,
            _ => MapWay::Overwrite,
        }
    }
}

/// Where a game has its resource packs.
pub const PACKS: &str = "resourcepacks";

/// Whether the resource pack at `pack` is where a game looks for them.
pub fn is_played(pack: &Path) -> bool {
    let folder = pack.parent().and_then(Path::file_name);
    folder == Some(OsStr::new(PACKS)) && pack.exists()
}

/// The folder of the game the world folder `world` is played in: a world
/// lies in its `saves`.
pub fn game_of(world: &Path) -> Option<PathBuf> {
    let saves = world.parent()?;
    let game = saves.parent()?;
    let is_game = saves.file_name()? == "saves" && game.join(PACKS).is_dir();
    is_game.then(|| game.to_owned())
}

/// Where the resource packs go that come out with `map`, or alone into `out`:
/// beside a world, but a game looks for them elsewhere than for its worlds.
fn packs_beside(map: Option<&Path>, out: &Path) -> PathBuf {
    let game = map.and_then(game_of).map(|game| game.join(PACKS));
    game.unwrap_or_else(|| map.map_or(out, folder_of).to_owned())
}

/// Where the corrected `pack` goes in the folder `beside`, by a free name.
fn corrected(target: &str, pack: &Path, beside: &Path) -> PathBuf {
    let name = pack.file_stem().unwrap_or_default();
    let name = PackName {
        name: name.to_string_lossy().into_owned(),
        version: None,
    };
    map_copy_path(target, &name, beside, true)
}

/// `destination`, or a place for the copy in it when it is a folder that is
/// no world.
fn placed(destination: &Path, target: &str, map: &PackName, zip: bool) -> PathBuf {
    if destination.is_dir() && !destination.join("level.dat").exists() {
        map_copy_path(target, map, destination, zip)
    } else {
        destination.to_owned()
    }
}

/// How many lines of the job's map that `way` needs nobody translated yet.
pub fn map_lines_left(job: &JobDir, way: MapWay) -> Result<usize, String> {
    let (scan, _, files, _) = found(job, way)?;
    let left = Work::left(job, &files, &scan.scenes, None, false);
    left.map(|left| left.rows)
        .map_err(|error| error.to_string())
}

/// Write what comes out of the job's map, with its reviewed translation, to
/// `places`. `fonts` are for the words in its pictures.
pub fn save_map(
    job: &JobDir,
    fonts: FontShelf<'_>,
    places: &MapPlaces,
    wrote: &(dyn Fn(&str) + Sync),
) -> Result<SavedMap, String> {
    let record = &job.record;
    let in_it = job.in_its_map();
    if places.in_place
        && let Some(other) = in_it.as_ref().filter(|other| **other != job.dir)
    {
        let other = other.file_name().unwrap_or_default().to_string_lossy();
        return Err(format!(
            "world-translated: The translation of job {other} is in this map. Take that out first."
        ));
    }
    let source = job.map_source(in_it.as_deref());
    if places.in_place {
        // Moru may have been stopped here and somebody played since. Until it is
        // known whose the files are, the translation in them reads as the map's
        // own text, which is no line of the job.
        Originals::of(&job.dir).settle()?;
    }
    let Translated {
        info,
        files,
        withheld,
        readings,
    } = Translated::read(job, places.way())?;
    let Drawings {
        tiles,
        packs,
        count,
        mut undrawn,
    } = Drawings::of(job, readings, &files, fonts)?;
    let changes = Changes {
        files: &files,
        tiles: &tiles,
        packs: &packs,
        kept_fonts: &record.options.kept_fonts,
        locales: (&record.source, &record.target),
    };
    // Before anything is written.
    let added = match &places.added {
        Some(path) => world::pack(source, changes)?.map(|pack| (path.as_path(), pack)),
        None => None,
    };
    if places.map.is_none() && added.is_none() {
        return Err(EMPTY.to_owned());
    }
    let played = InPlace {
        job: &job.dir,
        pack: places.pack.as_deref(),
        added: added.as_ref().map(|(path, pack)| (*path, &*pack.bytes)),
        now_ms: now_ms(),
    };
    let copied = match &places.map {
        Some(_) if places.in_place => Some(world::overwrite(source, changes, played, wrote)?),
        Some(map) => {
            let to = Place {
                map,
                pack: places.pack.as_deref(),
                job: Some(&job.dir),
            };
            Some(world::translate(source, changes, to, wrote)?)
        }
        None => None,
    };
    let mut saved = SavedMap {
        map: None,
        pack: None,
        added: None,
        translated: 0,
        pictures: 0,
        withheld,
        left: Vec::new(),
        in_place: places.in_place,
    };
    if let Some(copied) = copied {
        undrawn.extend(copied.refused);
        (saved.translated, saved.pictures) = (copied.translated, count);
        saved.left = copied.left;
        saved.pack = copied.pack;
        saved.map = Some(MapExport {
            path: copied.path,
            changed: copied.changed,
            dropped: copied.dropped,
        });
    }
    if let Some((path, pack)) = &added {
        match (places.in_place, &saved.map) {
            (false, _) => write_new(path, &pack.bytes)?,
            (true, None) => world::add_pack(&record.source, played)?,
            (true, Some(_)) => {}
        }
        if saved.map.is_none() {
            (saved.translated, saved.pictures) = (pack.translated, pack.pictures);
        }
        saved.added = Some(MapPackExport {
            path: path.to_path_buf(),
            translated: pack.translated,
            of: info.pack_rows,
            pictures: pack.pictures,
        });
    }
    saved.withheld.extend(&files, undrawn, Vec::new());
    Ok(saved)
}

/// The folder `path` is in, also when it is a name alone.
fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Put `bytes` where nothing is yet, whole or not at all.
fn write_new(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |error| format!("world-destination: {}: {error}", destination.display());
    let mut file = tempfile::Builder::new()
        .prefix(".moru-map-")
        .tempfile_in(folder_of(destination))
        .map_err(failed)?;
    file.write_all(bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(failed)?;
    file.persist_noclobber(destination)
        .map_err(|error| failed(error.error))?;
    Ok(())
}

/// What moru.gg made of a map's translation.
#[derive(Debug)]
pub struct MapPublication {
    pub receipt: MapReceipt,
    /// What the patch goes without.
    pub withheld: Withheld,
    /// The review revision it has.
    pub review_revision: u64,
}

/// Share the job's translation of its map as `map`: the patch goes up and
/// never the map or a text of it.
pub async fn publish_map(
    job: &JobDir,
    fonts: FontShelf<'_>,
    map: PackName,
    web: &WebClient,
    cancel: &CancellationToken,
) -> Result<MapPublication, PublishError> {
    let root = job
        .dir
        .parent()
        .ok_or_else(|| "invalid job directory".to_owned())?
        .to_owned();
    let approved = job.record.clone();
    let (data, offline) = (fonts.data.to_owned(), fonts.offline);
    let staging = tokio::task::spawn_blocking(move || {
        let fonts = FontShelf {
            data: &data,
            offline,
        };
        let job = still_approved(&root, &approved)?;
        // Read first: a change made meanwhile makes the receipt look older,
        // never newer than what went up.
        let revision = Review::new(&job).revision().map_err(|e| e.to_string())?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let path = folder.path().join("map.moru-map");
        let patch = write_patch(&job, fonts, Some(&map.name), &path)?;
        let record = &job.record;
        let metadata = MapMetadata {
            map_name: map.name,
            version: map.version,
            minecraft_version: record.options.minecraft_version.clone(),
            source_lang: record.source.clone(),
            target_lang: record.target.clone(),
            fingerprint: patch.fingerprint,
            rows: patch.rows,
            pictures: NonZeroUsize::new(patch.pictures),
            model: PublicModel::new(&record.model).ok(),
            cost_usd: listed_cost(&job)?,
        };
        let upload = MapUpload {
            metadata,
            patch: path,
        };
        Ok::<_, String>((upload, patch.withheld, revision, folder))
    });
    // The folder stays until the patch is up.
    let (upload, withheld, review_revision, _folder) =
        staging.await.map_err(|error| error.to_string())??;
    let receipt = web
        .upload_map(&upload, cancel)
        .await
        .map_err(PublishError::Upload)?;
    Ok(MapPublication {
        receipt,
        withheld,
        review_revision,
    })
}

/// Write the reviewed translation of the job's map to the new file
/// `destination`, usually a `.moru-map`: see [`moru_core::world::patch`].
pub fn map_patch(
    job: &JobDir,
    fonts: FontShelf<'_>,
    destination: &Path,
) -> Result<MapPatch, String> {
    write_patch(job, fonts, None, destination)
}

/// [`map_patch`] for a map called `name`, or else by its folder.
fn write_patch(
    job: &JobDir,
    fonts: FontShelf<'_>,
    name: Option<&str>,
    destination: &Path,
) -> Result<MapPatch, String> {
    let record = &job.record;
    let Translated {
        info,
        mut files,
        mut withheld,
        readings,
    } = Translated::read(job, record.options.map_way())?;
    let refused = take_refused(&mut files);
    let Drawings {
        tiles,
        mut count,
        undrawn,
        ..
    } = Drawings::of(job, readings, &files, fonts)?;
    withheld.extend(&files, [refused, undrawn].concat(), Vec::new());
    // Whoever takes the patch reads it: a server or a file of this computer
    // that translated stays unnamed.
    let model = PublicModel::new(&record.model).ok();
    let in_it = job.in_its_map();
    let mut patch = Patch::new(
        name.unwrap_or(&info.name),
        info.release.as_deref(),
        &info.fingerprint,
        (&record.source, &record.target),
        model.as_ref().map(PublicModel::as_str),
        &files,
    )?
    .with_looks(&info.looks)
    .with_pictures(job.map_source(in_it.as_deref()), &tiles)?;
    let bytes = match patch.write() {
        // The text matters more than what hangs on the walls.
        Err(error) if !patch.pictures.is_empty() && error.starts_with("patch-large") => {
            patch.pictures.clear();
            count = 0;
            patch.write()?
        }
        bytes => bytes?,
    };
    write_new(destination, &bytes)?;
    Ok(MapPatch {
        path: destination.to_owned(),
        rows: patch.translated(),
        pictures: count,
        fingerprint: info.fingerprint,
        bytes: bytes.len() as u64,
        withheld,
    })
}

/// Take out the rows a copy of the map would keep the source of.
fn take_refused(files: &mut [FileOutput]) -> Vec<RefusedRow> {
    let mut refused = Vec::new();
    for file in files
        .iter_mut()
        .filter(|file| world::is_rows(&file.source_path))
    {
        let FileOutput {
            source_path: path,
            fresh,
            full,
            source,
            ..
        } = file;
        let mut reasons: HashMap<String, String> = fresh
            .iter()
            .filter_map(|(key, text)| {
                let why = world::refusal(path, key, source.get(key)?, text)?;
                Some((key.clone(), why.to_string()))
            })
            .collect();
        let rows = source
            .iter()
            .map(|(key, text)| (key.as_str(), text.as_str()));
        let text = |key: &str| fresh.get(key).map(String::as_str);
        for (key, why) in world::conflicts(path, rows, text) {
            reasons.entry(key.to_owned()).or_insert(why.to_string());
        }
        for rows in [fresh, full] {
            rows.retain(|key, _| !reasons.contains_key(key));
        }
        refused.extend(reasons.into_iter().map(|(key, why)| RefusedRow {
            source_path: path.clone(),
            key,
            reasons: vec![why],
        }));
    }
    refused.sort_by(|a, b| (&a.source_path, &a.key).cmp(&(&b.source_path, &b.key)));
    refused
}

/// Write a copy of `map` with the translation in the file `patch` to
/// `destination`, as [`save_map`] does with a job's.
pub fn apply_map_patch<'m>(
    map: impl Into<MapSource<'m>>,
    patch: &Path,
    destination: &Path,
) -> Result<MapPatched, String> {
    let map = map.into();
    let failed = |error| format!("patch-invalid: {}: {error}", patch.display());
    let mut bytes = Vec::new();
    File::open(patch)
        .map_err(failed)?
        .take(patch::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    let patch = Patch::read(&bytes)?;
    let destination = placed(
        destination,
        &patch.target,
        &PackName::map(map.save),
        map.save.is_file(),
    );
    let pack = map
        .pack
        .map(|pack| corrected(&patch.target, pack, folder_of(&destination)));
    let to = Place {
        map: &destination,
        pack: pack.as_deref(),
        job: None,
    };
    let Applied {
        copied,
        unmatched,
        missing,
        pictures,
        pictures_unmatched,
        ..
    } = patch::apply(map, &patch, to)?;
    Ok(MapPatched {
        path: copied.path,
        pack: copied.pack,
        changed: copied.changed,
        translated: copied.translated,
        unmatched,
        missing,
        pictures,
        pictures_unmatched,
        refused: copied.refused,
        left: copied.left,
        dropped: copied.dropped,
    })
}

/// A job's map as it is now, with the job's translations for it.
struct Translated {
    info: MapInfo,
    files: Vec<FileOutput>,
    withheld: Withheld,
    readings: Readings,
}

/// The job's map as it is now, what was read in its pictures, the files whose
/// lines `way` needs, and the options that leave the others out.
type Found = (ScanResult, Readings, Vec<LaneFile>, JobOptions);

fn found(job: &JobDir, way: MapWay) -> Result<Found, String> {
    let record = &job.record;
    let scan = job
        .scanner()
        .scan(Path::new(&record.modpack))
        .map_err(|error| error.to_string())?;
    let version = record.options.minecraft_version.as_deref();
    let (mut files, unsupported) = lane_files(&scan, version, None);
    let readings = Readings::load(job).map_err(|error| error.to_string())?;
    files.extend(readings.files(&record.source, &record.target));
    let mut options = record.options.clone();
    options.scope.get_or_insert_default().way = way;
    let parted = scope::part(&scan.mods, &record.target, &mut options, files, unsupported);
    Ok((scan, readings, parted.files, options))
}

impl Translated {
    /// What `way` needs of it.
    fn read(job: &JobDir, way: MapWay) -> Result<Self, String> {
        let (scan, readings, mut files, options) = found(job, way)?;
        let info = scan.map.ok_or("This job does not translate a map.")?;
        let review = Review::new(job);
        let failed = |error: moru_translate::review::ReviewError| error.to_string();
        let rows = review.list(ReviewFilter::default()).map_err(failed)?;
        let renamed = Renamed::find(&rows, &mut files);
        let (mut files, mut withheld) = review.file_outputs(&files).map_err(failed)?;
        let is_needed = |row: &RowId| !options.leaves_out(&row.file);
        withheld.rows.retain(|row| is_needed(&row.id));
        renamed.settle(&mut files);
        Ok(Translated {
            info,
            files,
            withheld,
            readings,
        })
    }
}

/// A job's pictures with their translation in them.
#[derive(Default)]
struct Drawings {
    tiles: Vec<MapTile>,
    /// Those in the map's resource packs.
    packs: PackFiles,
    /// How many pictures these are.
    count: usize,
    /// Rows whose words are not in their picture.
    undrawn: Vec<RefusedRow>,
}

impl Drawings {
    fn of(
        job: &JobDir,
        readings: Readings,
        files: &[FileOutput],
        fonts: FontShelf<'_>,
    ) -> Result<Self, String> {
        let mut drawings = Self::default();
        if let Some(patch) = pictures::shared_patch(job)? {
            let in_it = job.in_its_map();
            (drawings.tiles, _) = patch.tiles(job.map_source(in_it.as_deref()))?;
            drawings.count = pictures::painted(job)?.len();
        }
        let words = files.iter().filter(|file| is_picture(&file.source_path));
        let words: HashMap<&str, &str> = words
            .flat_map(|file| &file.fresh)
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .collect();
        if words.is_empty() {
            return Ok(drawings);
        }
        let text = |key: &str| words.get(key).copied();
        for drawn in Gallery::open(job, readings, fonts)?.draw_all(text) {
            match drawn.now {
                Now::OnMaps(_, tiles) => {
                    drawings.count += usize::from(!tiles.is_empty());
                    drawings.tiles.extend(tiles);
                }
                Now::InFiles(png, files) => {
                    drawings.count += usize::from(!files.is_empty());
                    let files = files.into_iter().map(|file| (file, png.clone()));
                    drawings.packs.extend(files);
                }
            }
            drawings.undrawn.extend(drawn.left);
        }
        Ok(drawings)
    }
}

/// A row by its file and key.
type Row = (String, String);

/// Rows the job doesn't know, but whose words it does. An earlier moru had one
/// row for words that are two now, or called their place something else; what
/// it was translated to is theirs.
#[derive(Default)]
struct Renamed {
    /// Each such row, and the job's one with its words.
    rows: Vec<(Row, Row)>,
    /// The job's rows the map has no place for under their old name.
    gone: HashSet<Row>,
}

impl Renamed {
    /// Compare the job's rows with the map's, which get the old names too:
    /// only a row that is in the map is delivered.
    fn find(job: &[ReviewRow], map: &mut [LaneFile]) -> Self {
        fn list(path: &str) -> Option<&str> {
            path.strip_prefix(world::ROWS_ROOT)?.split('/').next()
        }
        let known: HashSet<(&str, &str)> = job
            .iter()
            .map(|row| (row.id.file.as_str(), row.id.key.as_str()))
            .collect();
        let mut words: HashMap<(&str, &str), &ReviewRow> = HashMap::new();
        for row in job.iter().rev() {
            if let Some(list) = list(&row.id.file) {
                words.insert((list, &row.source_text), row);
            }
        }
        let mut found: Vec<(Row, &ReviewRow)> = Vec::new();
        for file in map.iter() {
            let Some(list) = list(&file.path) else {
                continue;
            };
            for (key, text) in &file.source {
                if !known.contains(&(file.path.as_str(), key.as_str()))
                    && let Some(own) = words.get(&(list, text.as_str()))
                {
                    found.push(((file.path.clone(), key.clone()), own));
                }
            }
        }
        let mut renamed = Self::default();
        for (row, own) in found {
            let id = (own.id.file.clone(), own.id.key.clone());
            let file = map.iter_mut().find(|file| file.path == id.0);
            if let Some(file) = file.filter(|file| !file.source.contains_key(&id.1)) {
                file.source.insert(id.1.clone(), own.source_text.clone());
                renamed.gone.insert(id.clone());
            }
            renamed.rows.push((row, id));
        }
        renamed
    }

    /// Give each row its translation and drop the old names.
    fn settle(self, files: &mut Vec<FileOutput>) {
        for ((path, key), (own_path, own_key)) in self.rows {
            let Some(own) = files.iter().find(|file| file.source_path == own_path) else {
                continue;
            };
            let (Some(text), Some(source)) = (own.fresh.get(&own_key), own.source.get(&own_key))
            else {
                continue;
            };
            let (text, source) = (text.clone(), source.clone());
            let origin = own.origins.get(&own_key).cloned();
            let at = files.iter().position(|file| file.source_path == path);
            let at = at.unwrap_or_else(|| {
                files.push(FileOutput {
                    source_path: path,
                    ..FileOutput::default()
                });
                files.len() - 1
            });
            let file = &mut files[at];
            file.fresh.insert(key.clone(), text.clone());
            file.full.insert(key.clone(), text);
            file.source.insert(key.clone(), source);
            if let Some(origin) = origin {
                file.origins.insert(key, origin);
            }
        }
        for (path, key) in self.gone {
            if let Some(file) = files.iter_mut().find(|file| file.source_path == path) {
                file.fresh.shift_remove(&key);
                file.full.shift_remove(&key);
                file.source.shift_remove(&key);
                file.origins.shift_remove(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use moru_translate::EntryStatus;
    use moru_translate::review::RowId;

    use super::*;

    const SIGNS: &str = "level.dat!/signs/overworld";
    const NAMES: &str = "level.dat!/names";

    fn row(file: &str, key: &str, source: &str, text: &str) -> ReviewRow {
        ReviewRow {
            id: RowId {
                file: file.into(),
                key: key.into(),
                source_digest: String::new(),
            },
            source_text: source.into(),
            translated_text: Some(text.into()),
            status: EntryStatus::Passed,
            errors: Vec::new(),
            revision: 0,
            reviewed: false,
            changed: false,
            corrected: None,
        }
    }

    fn lane(path: &str, rows: &[(&str, &str)]) -> LaneFile {
        LaneFile {
            path: path.into(),
            handler: "world".into(),
            namespace: String::new(),
            source: rows
                .iter()
                .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
                .collect(),
            existing: Default::default(),
        }
    }

    #[test]
    fn the_packs_of_a_copy_are_where_its_game_looks_for_them() {
        let temp = tempfile::tempdir().unwrap();
        let saves = temp.path().join("game/saves");
        std::fs::create_dir_all(&saves).unwrap();
        let copy = saves.join("Castle 한글패치");
        assert_eq!(packs_beside(Some(&copy), &saves), saves);
        let packs = temp.path().join("game/resourcepacks");
        std::fs::create_dir(&packs).unwrap();
        assert_eq!(packs_beside(Some(&copy), &saves), packs);
        assert_eq!(packs_beside(None, temp.path()), temp.path());
    }

    /// A job from before some rows were told apart, or named for the lines
    /// their sign has, still translates every place it did.
    #[test]
    fn rows_an_earlier_moru_named_otherwise_keep_their_translation() {
        let job = [
            row(SIGNS, "1_1_1.front", "Light", "조명"),
            row(SIGNS, "2_2_2.front", "Mind the\ngap", "발밑을\n조심하세요"),
            row(NAMES, "item.rose", "Rose", "장미"),
            row(SIGNS, "3_3_3.front", "Taken down", "떼어 낸 글"),
        ];
        let mut map = [
            lane(
                SIGNS,
                &[
                    ("1_1_1.front", "Light"),
                    ("9_9_9.front", "Light"),
                    ("2_2_2.2_lines_front", "Mind the\ngap"),
                    ("8_8_8.front", "Brand new"),
                ],
            ),
            lane(NAMES, &[("item.rose", "Rose"), ("entity.rose", "Rose")]),
        ];
        let renamed = Renamed::find(&job, &mut map);
        // As a review hands them out: rows of the job the map still has.
        let mut files: Vec<FileOutput> = map
            .iter()
            .map(|lane| {
                let mut file = FileOutput {
                    source_path: lane.path.clone(),
                    ..FileOutput::default()
                };
                for own in job.iter().filter(|own| own.id.file == lane.path) {
                    if lane.source.get(&own.id.key) == Some(&own.source_text) {
                        let text = own.translated_text.clone().unwrap();
                        file.fresh.insert(own.id.key.clone(), text.clone());
                        file.full.insert(own.id.key.clone(), text);
                        file.source
                            .insert(own.id.key.clone(), own.source_text.clone());
                    }
                }
                file
            })
            .collect();
        renamed.settle(&mut files);
        let rows: Vec<(&str, &str)> = files
            .iter()
            .flat_map(|file| &file.full)
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("1_1_1.front", "조명"),
                ("9_9_9.front", "조명"),
                ("2_2_2.2_lines_front", "발밑을\n조심하세요"),
                ("item.rose", "장미"),
                ("entity.rose", "장미"),
            ]
        );
    }
}
