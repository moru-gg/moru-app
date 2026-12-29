//! A translation that is in a map where the map is: in its world folder, or in
//! a resource pack among the game's. What it replaces is kept first, and a
//! receipt in the job's folder says what was written, so all of it can be
//! taken out again and every byte is what it was.
//!
//! A file is put together beside its place and moved there whole. The receipt
//! is on the disk before the first one moves, so whatever stops moru in
//! between, it knows afterwards which files are whose.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::{TempDir, TempPath};

use super::back::{Said, bring_back};
use super::plan::Faces;
use super::save::disk::{self, Access};
use crate::cause::{at, is_denied};
use crate::parallel::*;
use crate::translated::FileOutput;

type Result<T, E = String> = std::result::Result<T, E>;

/// Where a job keeps all of it.
const STORE: &str = "applied";
const RECEIPT: &str = "receipt.json";
/// What it says, for a world that is played in with it.
const SAID: &str = "said.json";
const BACKUPS: &str = "files";
/// The folders that files wait in, as long as they do.
const STAGES: &str = "stages.json";
const STAGE: &str = ".moru-world-";
/// How a copy is called until all of it is there.
const PART: &str = ".moru-";

/// What something a map's translation came out as is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MadeKind {
    /// The map with everything in it.
    Map,
    /// The resource pack that came with it, corrected.
    Pack,
    /// A resource pack of its own, to put above the others.
    Added,
}

/// What becomes of files that somebody changed after the translation went into
/// them, mostly by playing, when it is taken out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IfChanged {
    /// Say which, and write nothing.
    Ask,
    /// They keep what was changed and lose the translation, as far as moru
    /// finds it in them; everything else is what it was.
    Keep,
    /// They go back too, and what was played there since is lost.
    Lose,
}

/// What taking a translation out came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum MapUndo {
    /// `kept`: files with what was changed in them, by [`IfChanged::Keep`].
    Undone { kept: usize },
    /// Minecraft has the world open. Nothing was written.
    Open,
    /// Nothing was written.
    Changed { files: Vec<ChangedSince> },
}

/// A file somebody changed after the translation went into it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChangedSince {
    pub what: MadeKind,
    /// Below the world or the pack's folder: `region/r.0.0.mca`.
    pub path: String,
    pub at_ms: u64,
}

/// What a translation changed, and where.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    pub applied_ms: u64,
    /// The language it is from.
    pub source: String,
    /// It was still being written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    writing: bool,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub what: MadeKind,
    /// The world's folder, or the one a pack is in.
    pub root: PathBuf,
    files: Vec<Changed>,
    /// Folders that were made for them, the outer ones first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Changed {
    /// Below the root, with slashes.
    path: String,
    /// What it was; none for a file that is new.
    before: Option<Original>,
    /// SHA-256 of what was written. While it is, the one before may still be
    /// there.
    after: Vec<String>,
    stamp: Option<Stamp>,
    /// Somebody changed it since the original, which lacks that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    played: bool,
    /// The same with what was changed, but without the translation: what the
    /// one that is in it now is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<Original>,
    /// The game had the world open when that was found out, and may have been
    /// writing the file: it is found out again before the world changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    passing: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Original {
    /// Its name among the backups.
    file: String,
    digest: String,
    bytes: u64,
}

/// Enough to know a file nobody touched without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
}

/// What the files a translation changed were: by where they are, each in the
/// backup, or none for one that is new.
pub(super) type Before = HashMap<PathBuf, Option<PathBuf>>;

/// Files that are ready to go to their places below `root`.
pub(super) struct Ready<'a> {
    pub what: MadeKind,
    pub root: &'a Path,
    /// A [`Originals::stage`], where they are below [`NEW`] as they will be below
    /// the root.
    pub stage: &'a Path,
    pub files: BTreeSet<String>,
}

/// The folder of a stage that new files wait in.
pub(super) const NEW: &str = "new";
/// And the one for what they replace, until all of them are in place.
const HELD: &str = "held";

/// Whose a file is now.
enum Now {
    Ours,
    /// Somebody changed it, and it is known what it is without the
    /// translation.
    Played,
    /// As it was before the translation.
    Original,
    /// Somebody changed it, or removed it.
    Theirs(Option<SystemTime>),
}

/// One file to be replaced or removed.
struct Move {
    live: PathBuf,
    /// What takes its place; none when it goes.
    new: Option<PathBuf>,
    /// What was there, to be put back should the next one fail.
    held: Option<PathBuf>,
}

/// A world somebody was in after its translation went into it.
pub(super) struct Played {
    pub root: PathBuf,
    /// The files with a translation that are not as it left them. A region
    /// goes with the files of its chunks.
    pub changed: HashSet<String>,
    /// All of those the translation went into.
    translated: HashSet<String>,
    since: SystemTime,
}

impl Played {
    /// Whether the translation can only have come there with somebody: what a
    /// player carries is in other files than before.
    pub fn is_new(&self, path: &str) -> bool {
        let written = fs::metadata(self.root.join(path)).and_then(|meta| meta.modified());
        !self.translated.contains(path) && written.is_ok_and(|written| written >= self.since)
    }
}

/// What a job's translation replaced, where the job keeps it.
#[derive(Clone, Debug)]
pub struct Originals(PathBuf);

fn unreadable(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |error| format!("world-invalid: {}", at(path.display(), error))
}

/// Why nothing could be written to `path`.
pub(super) fn unwritable(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |error| {
        let code = match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "disk-short",
            _ if is_denied(&error) => "world-denied",
            _ => "world-destination",
        };
        format!("{code}: {}", at(path.display(), error))
    }
}

/// `None` for a file that is not there.
fn found<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut piece)? {
            0 => break,
            read => hash.update(&piece[..read]),
        }
    }
    let bytes = hash.finalize();
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Stamp {
    fn of(path: &Path) -> io::Result<Option<Self>> {
        let Some(meta) = found(fs::symlink_metadata(path))? else {
            return Ok(None);
        };
        Ok(Some(Stamp {
            bytes: meta.len(),
            modified: meta.modified()?,
        }))
    }
}

/// Have what is at `from` at `to` as well, on whichever disk that is.
fn aside(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to).or_else(|_| copy_whole(from, to))
}

/// Copy a file with its times, and only call it that once all of it is there.
fn copy_whole(from: &Path, to: &Path) -> io::Result<()> {
    let folder = to.parent().unwrap_or(Path::new("."));
    let part = tempfile::Builder::new()
        .prefix(PART)
        .tempfile_in(folder)?
        .into_temp_path();
    fs::copy(from, &part)?;
    let copy = File::options().write(true).open(&part)?;
    copy.set_modified(fs::metadata(from)?.modified()?)?;
    copy.sync_all()?;
    drop(copy);
    persist(part, to)
}

/// Remove what is left of copies that were cut short beside `files`.
fn sweep<'f>(root: &Path, files: impl Iterator<Item = &'f String>) {
    let folders: HashSet<&Path> = files.filter_map(|file| Path::new(file).parent()).collect();
    let there = folders
        .into_iter()
        .filter_map(|folder| fs::read_dir(root.join(folder)).ok());
    for file in there.flatten().flatten() {
        let is_part = file
            .file_name()
            .as_encoded_bytes()
            .starts_with(PART.as_bytes());
        if is_part && file.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Move `from` over whatever is at `to`.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    match rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_whole(from, to)?;
            // It is there. What is left goes with the folder it is in.
            let _ = fs::remove_file(from);
            Ok(())
        }
        moved => moved,
    }
}

/// Give a file that is whole its name, over whatever has that.
fn persist(file: TempPath, to: &Path) -> io::Result<()> {
    let mut left = Some(file);
    patiently(|| {
        let kept = left.take().map_or(Ok(()), |file| file.persist(to));
        kept.map_err(|error| {
            left = Some(error.path);
            error.error
        })
    })
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patiently(|| fs::rename(from, to))
}

/// Whether nobody keeps the file at `path` from being replaced.
#[cfg(not(windows))]
fn is_free(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn is_free(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    let mut open = File::options();
    open.access_mode(DELETE);
    found(patiently(|| open.open(path))).map(drop)
}

/// Windows moves and removes no file while anything reads it, and virus
/// scanners read every new one.
#[cfg(not(windows))]
fn patiently<T>(mut what: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    what()
}

#[cfg(windows)]
fn patiently<T>(mut what: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    const PATIENCE: [u64; 7] = [20, 50, 100, 300, 500, 1000, 2000];
    for wait in PATIENCE {
        match what() {
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(ACCESS_DENIED | SHARING_VIOLATION)
                ) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    what()
}

/// A new folder beside `root` for files that are to go into that, or that it
/// is to be made of. `whose` is in its name.
pub(super) fn stage(root: &Path, whose: &str) -> Result<TempDir> {
    let parent = beside(root);
    let name = format!("{STAGE}{whose}");
    let stage = tempfile::Builder::new().prefix(&name).tempdir_in(parent);
    stage.map_err(unwritable(parent))
}

fn beside(root: &Path) -> &Path {
    root.parent().unwrap_or(root)
}

/// A region that has a chunk in a file of its own needs that until it is
/// another region.
fn in_order(moves: &mut [Move]) {
    moves.sort_by_key(|next| next.new.is_none());
}

/// Fails before the first one moves where another could not.
fn are_free(moves: &[Move]) -> Result<()> {
    let mut live = moves.iter().map(|next| &next.live);
    live.try_for_each(|live| is_free(live).map_err(unwritable(live)))
}

/// Have the names in `folder` on the disk, not only in the system's memory.
fn sync_folder(folder: &Path) {
    // Windows has no such thing.
    #[cfg(unix)]
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    #[cfg(not(unix))]
    let _ = folder;
}

/// The region file that the chunk in the file `path` is of. Neither means
/// anything without the other.
pub(super) fn region_of(path: &str) -> Option<String> {
    let (folder, name) = path.rsplit_once('/')?;
    let (x, z) = name
        .strip_prefix("c.")?
        .strip_suffix(".mcc")?
        .split_once('.')?;
    let region = |chunk: &str| Some(chunk.parse::<i64>().ok()? >> 5);
    Some(format!("{folder}/r.{}.{}.mca", region(x)?, region(z)?))
}

impl Changed {
    fn new(path: &str, before: Option<Original>) -> Self {
        Changed {
            path: path.to_owned(),
            before,
            after: Vec::new(),
            stamp: None,
            played: false,
            base: None,
            passing: false,
        }
    }

    /// Whether the translation only came into it with somebody: what a player
    /// takes along is in other files than before. Nothing older is known of
    /// such a file than what it is without that.
    fn is_carried(&self) -> bool {
        self.before.is_some() && self.before == self.base
    }

    fn is_as_written(&self, live: &Path) -> io::Result<bool> {
        let Some(now) = Stamp::of(live)? else {
            return Ok(false);
        };
        match self.stamp {
            Some(stamp) if stamp == now => Ok(true),
            Some(stamp) if stamp.bytes != now.bytes => Ok(false),
            // Copied with its folder, maybe.
            _ => Ok(self.after.contains(&digest(live)?)),
        }
    }

    /// What it is without the translation that is in it.
    fn source(&self) -> Option<&Original> {
        match self.played {
            true => self.base.as_ref(),
            false => self.before.as_ref(),
        }
    }

    /// Whether that is all known: there may have been nothing.
    fn has_source(&self) -> bool {
        !self.played || self.base.is_some()
    }

    fn now(&self, live: &Path) -> io::Result<Now> {
        if self.has_source() && self.is_as_written(live)? {
            return Ok(if self.played { Now::Played } else { Now::Ours });
        }
        let Some(stamp) = Stamp::of(live)? else {
            return Ok(match self.before {
                Some(_) => Now::Theirs(None),
                None => Now::Original,
            });
        };
        Ok(match self.is_back(live)? {
            true => Now::Original,
            false => Now::Theirs(Some(stamp.modified)),
        })
    }

    /// Whether it is the file that was there before the translation.
    fn is_back(&self, live: &Path) -> io::Result<bool> {
        let (Some(original), Some(now)) = (&self.before, Stamp::of(live)?) else {
            return Ok(false);
        };
        Ok(now.bytes == original.bytes && digest(live)? == original.digest)
    }
}

impl Part {
    fn file(&self, path: &str) -> Option<&Changed> {
        self.files.iter().find(|file| file.path == path)
    }
}

impl Receipt {
    /// The file or the folder that something of it is: a world's folder, or
    /// a pack. Of a pack that is a folder there may be many files.
    pub fn path(&self, what: MadeKind) -> Option<PathBuf> {
        let part = self.parts.iter().find(|part| part.what == what)?;
        match (what, part.files.as_slice()) {
            (MadeKind::Pack | MadeKind::Added, [file]) if !file.path.contains('/') => {
                Some(part.root.join(&file.path))
            }
            _ => Some(part.root.clone()),
        }
    }

    /// How many files of `what` it changed, and how many bytes of theirs are
    /// kept; none when it did nothing there.
    pub fn backup(&self, what: MadeKind) -> Option<(usize, u64)> {
        let part = self.parts.iter().find(|part| part.what == what)?;
        let originals = part.files.iter().filter_map(|file| file.before.as_ref());
        let bytes = originals.map(|original| original.bytes).sum();
        Some((part.files.len(), bytes))
    }
}

impl Move {
    fn make(&self) -> io::Result<()> {
        match &self.new {
            Some(new) => {
                if let Some(folder) = self.live.parent() {
                    fs::create_dir_all(folder)?;
                }
                replace(new, &self.live)
            }
            None => found(fs::remove_file(&self.live)).map(drop),
        }
    }

    fn take_back(&self) -> io::Result<()> {
        match &self.held {
            Some(held) => replace(held, &self.live),
            None => found(fs::remove_file(&self.live)).map(drop),
        }
    }
}

impl Originals {
    /// Those of the job in `folder`.
    pub fn of(folder: &Path) -> Self {
        Originals(folder.join(STORE))
    }

    /// The folder of the job among `jobs` whose translation from `source` is in
    /// the world folder `map` now.
    pub fn find(jobs: &Path, map: &Path, source: &str) -> Option<PathBuf> {
        let map = disk::folder(map)?;
        let folders = fs::read_dir(jobs).ok()?.flatten().map(|job| job.path());
        let mut found = folders.filter(|job| {
            let receipt = Originals::of(job).receipt().ok().flatten();
            receipt.is_some_and(|receipt| {
                let is_in = |part: &Part| part.what == MadeKind::Map && part.root == map;
                receipt.source.eq_ignore_ascii_case(source) && receipt.parts.iter().any(is_in)
            })
        });
        found.next()
    }

    fn backups(&self) -> PathBuf {
        self.0.join(BACKUPS)
    }

    fn backup(&self, original: &Original) -> PathBuf {
        self.backups().join(&original.file)
    }

    /// What the job's translation changed that is still in place, as far as
    /// moru knows; none when nothing is.
    pub fn receipt(&self) -> Result<Option<Receipt>> {
        let path = self.0.join(RECEIPT);
        let Some(bytes) = found(fs::read(&path)).map_err(unreadable(&path))? else {
            return Ok(None);
        };
        let receipt = serde_json::from_slice(&bytes).map_err(io::Error::other);
        receipt.map(Some).map_err(unreadable(&path))
    }

    /// Have it on the disk, whole, before anything it is about happens.
    fn write(&self, name: &str, what: &impl Serialize) -> Result<()> {
        let path = self.0.join(name);
        let written = || -> io::Result<()> {
            fs::create_dir_all(&self.0)?;
            let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
            io::Write::write_all(&mut file, &serde_json::to_vec(what)?)?;
            file.as_file().sync_all()?;
            persist(file.into_temp_path(), &path)?;
            sync_folder(&self.0);
            Ok(())
        };
        written().map_err(unwritable(&path))
    }

    /// Each file of `receipt` that nobody else changed, and what it was.
    pub(super) fn before(&self) -> Result<Before> {
        let mut before = Before::new();
        for part in self.receipt()?.iter().flat_map(|receipt| &receipt.parts) {
            for file in &part.files {
                let live = part.root.join(&file.path);
                if file.has_source() && file.is_as_written(&live).map_err(unreadable(&live))? {
                    let original = file.source();
                    before.insert(live, original.map(|original| self.backup(original)));
                }
            }
        }
        Ok(before)
    }

    /// The world, if somebody changed files in it that the translation went
    /// into.
    pub(super) fn played(&self) -> Result<Option<Played>> {
        let Some(receipt) = self.receipt()?.filter(|receipt| !receipt.writing) else {
            return Ok(None);
        };
        let since = UNIX_EPOCH + Duration::from_millis(receipt.applied_ms);
        let mut parts = receipt.parts.into_iter();
        let Some(map) = parts.find(|part| part.what == MadeKind::Map) else {
            return Ok(None);
        };
        let of = |file: &Changed| region_of(&file.path).unwrap_or_else(|| file.path.clone());
        let changed = map.files.par_iter().filter_map(|file| {
            let live = map.root.join(&file.path);
            // An undo that was cut short may have put it back already.
            let is_known = file
                .is_as_written(&live)
                .and_then(|is| Ok(is && !file.passing || file.is_back(&live)?));
            match is_known.map_err(unreadable(&live)) {
                Ok(true) => None,
                Ok(false) => live.exists().then(|| Ok(of(file))),
                Err(error) => Some(Err(error)),
            }
        });
        let groups: HashSet<String> = changed.collect::<Result<_>>()?;
        let changed = map.files.iter().filter(|file| groups.contains(&of(file)));
        let changed: HashSet<String> = changed.map(|file| file.path.clone()).collect();
        Ok((!changed.is_empty()).then(|| Played {
            root: map.root,
            changed,
            translated: map.files.into_iter().map(|file| file.path).collect(),
            since,
        }))
    }

    pub(super) fn said(&self) -> Result<Said> {
        let path = self.0.join(SAID);
        let Some(bytes) = found(fs::read(&path)).map_err(unreadable(&path))? else {
            return Ok(Said::default());
        };
        serde_json::from_slice(&bytes).map_err(|error| unreadable(&path)(error.into()))
    }

    /// Keep what the translation that goes into the map says, with what
    /// earlier ones did.
    pub(super) fn say(&self, files: &[FileOutput], faces: &Faces) -> Result<()> {
        let mut said = self.said()?;
        said.add(files, faces);
        self.write(SAID, &said)
    }

    /// `files` are what those of the map are without the translation.
    /// `is_open`: the game may have been writing them while that was found out.
    pub(super) fn rebase(&self, files: &BTreeMap<String, Vec<u8>>, is_open: bool) -> Result<()> {
        let Some(mut receipt) = self.receipt()? else {
            return Ok(());
        };
        fs::create_dir_all(self.backups()).map_err(unwritable(&self.0))?;
        let mut free = self.free();
        let parts = receipt.parts.iter_mut();
        for part in parts.filter(|part| part.what == MadeKind::Map) {
            let carried = files.keys().filter(|path| part.file(path).is_none());
            let carried: Vec<Changed> = carried.map(|path| Changed::new(path, None)).collect();
            part.files.extend(carried);
            for file in &mut part.files {
                let Some(bytes) = files.get(&file.path) else {
                    continue;
                };
                let live = part.root.join(&file.path);
                let kept = self.backups().join(free.to_string());
                let written = File::create_new(&kept).and_then(|mut kept| {
                    io::Write::write_all(&mut kept, bytes)?;
                    kept.sync_all()
                });
                written.map_err(unwritable(&kept))?;
                let digest = |path: &Path| digest(path).map_err(unreadable(path));
                let base = Original {
                    file: free.to_string(),
                    digest: digest(&kept)?,
                    bytes: bytes.len() as u64,
                };
                if file.after.is_empty() || file.is_carried() {
                    file.before = Some(base.clone());
                }
                file.stamp = Stamp::of(&live).map_err(unreadable(&live))?;
                file.after = vec![digest(&live)?];
                file.played = true;
                file.base = Some(base);
                file.passing = is_open;
                free += 1;
            }
        }
        self.write(RECEIPT, &receipt)?;
        self.tidy(Some(&receipt))
    }

    /// A [`stage`] that goes with the next [`Self::settle`], should moru be
    /// stopped before that.
    pub(super) fn stage(&self, root: &Path) -> Result<TempDir> {
        let job = self.0.parent().and_then(|job| job.file_name()?.to_str());
        let job = job.unwrap_or_default();
        let whose = format!("{}-", job.get(..8).unwrap_or(job));
        // It is known by how its name begins before it is there.
        let mut stages = self.stages();
        stages.push(beside(root).join(format!("{STAGE}{whose}")));
        self.write(STAGES, &stages)?;
        stage(root, &whose)
    }

    fn stages(&self) -> Vec<PathBuf> {
        let stages = fs::read(self.0.join(STAGES)).ok();
        let stages = stages.and_then(|stages| serde_json::from_slice(&stages).ok());
        stages.unwrap_or_default()
    }

    /// What is in place after all, should moru have been stopped while it was
    /// written, and nothing left lying about that belongs to nothing.
    pub fn settle(&self) -> Result<Option<Receipt>> {
        for stage in self.stages() {
            let name = stage.file_name().unwrap_or_default().as_encoded_bytes();
            if name.len() <= STAGE.len() || !name.starts_with(STAGE.as_bytes()) {
                continue;
            }
            for there in fs::read_dir(beside(&stage)).into_iter().flatten().flatten() {
                if there.file_name().as_encoded_bytes().starts_with(name) {
                    let _ = fs::remove_dir_all(there.path());
                }
            }
        }
        let _ = fs::remove_file(self.0.join(STAGES));
        let mut receipt = self.receipt()?;
        if let Some(receipt) = receipt.as_mut().filter(|receipt| receipt.writing) {
            receipt.writing = false;
            for part in &mut receipt.parts {
                // A folder that is away says nothing about its files.
                fs::metadata(&part.root).map_err(unreadable(&part.root))?;
                let mut files = Vec::with_capacity(part.files.len());
                for file in std::mem::take(&mut part.files) {
                    files.extend(self.settled(&part.root, file)?);
                }
                part.files = files;
            }
            receipt.parts.retain(|part| !part.files.is_empty());
            if !receipt.parts.is_empty() {
                self.write(RECEIPT, receipt)?;
            }
        }
        let receipt = receipt.filter(|receipt| !receipt.parts.is_empty());
        self.tidy(receipt.as_ref())?;
        Ok(receipt)
    }

    /// `file` as it is now, if the translation got into it.
    fn settled(&self, root: &Path, file: Changed) -> Result<Option<Changed>> {
        let live = root.join(&file.path);
        let look = || -> io::Result<Option<Changed>> {
            let Some(stamp) = Stamp::of(&live)? else {
                let gone = file.before.is_some();
                return Ok(gone.then(|| file.clone()));
            };
            let now = digest(&live)?;
            if file.after.contains(&now) {
                return Ok(Some(Changed {
                    after: vec![now],
                    stamp: Some(stamp),
                    ..file.clone()
                }));
            }
            let Some(original) = &file.before else {
                return Ok(Some(file.clone()));
            };
            if now == original.digest {
                return Ok(None);
            }
            // The backup of a file that never moved is that file itself, and
            // that of one that went back is gone.
            let backup = found(digest(&self.backup(original)))?;
            let is_in = backup.is_some_and(|backup| backup == original.digest);
            Ok(is_in.then(|| file.clone()))
        };
        look().map_err(unreadable(&live))
    }

    /// Remove the backups that `receipt` has no use for, and all of it without
    /// one.
    fn tidy(&self, receipt: Option<&Receipt>) -> Result<()> {
        let Some(receipt) = receipt else {
            // The receipt first: without it nothing is anybody's.
            let path = self.0.join(RECEIPT);
            found(patiently(|| fs::remove_file(&path))).map_err(unwritable(&path))?;
            return found(patiently(|| fs::remove_dir_all(&self.0)))
                .map(drop)
                .map_err(unwritable(&self.0));
        };
        let files = receipt.parts.iter().flat_map(|part| &part.files);
        let used: HashSet<&str> = files
            .flat_map(|file| [&file.before, &file.base])
            .filter_map(|original| Some(original.as_ref()?.file.as_str()))
            .collect();
        for backup in fs::read_dir(self.backups()).into_iter().flatten().flatten() {
            if !backup
                .file_name()
                .to_str()
                .is_some_and(|name| used.contains(name))
            {
                let _ = fs::remove_file(backup.path());
            }
        }
        Ok(())
    }

    /// The first number no backup is called by.
    fn free(&self) -> usize {
        let backups = fs::read_dir(self.backups()).into_iter().flatten().flatten();
        let numbers = backups.filter_map(|backup| backup.file_name().to_str()?.parse().ok());
        numbers.max().map_or(0, |last: usize| last + 1)
    }

    /// Put the files that are `ready` in their places, or none of them. What
    /// the job's earlier translation has there is replaced, and what this one
    /// leaves alone is what it was again, unless somebody changed it since.
    /// The world among them is held by the caller, who settled this before.
    pub(super) fn put(&self, ready: Vec<Ready<'_>>, source: &str, now_ms: u64) -> Result<Receipt> {
        let earlier = self.receipt()?;
        fs::create_dir_all(self.backups()).map_err(unwritable(&self.0))?;
        let parts = || earlier.iter().flat_map(|receipt| &receipt.parts);
        let of =
            |ready: &Ready<'_>, part: &Part| ready.what == part.what && ready.root == part.root;
        let others = parts().filter(|part| !ready.iter().any(|ready| of(ready, part)));
        let others = others.filter(|part| part.root.is_dir());
        let others = others.map(|part| Ok((part, self.stage(&part.root)?)));
        let others: Vec<(&Part, TempDir)> = others.collect::<Result<_>>()?;
        let mut ready: Vec<Ready<'_>> = ready;
        ready.extend(others.iter().map(|(part, stage)| Ready {
            what: part.what,
            root: &part.root,
            stage: stage.path(),
            files: BTreeSet::new(),
        }));
        let mut during = Receipt {
            applied_ms: now_ms,
            source: source.to_owned(),
            writing: true,
            parts: Vec::new(),
        };
        let mut done = Receipt {
            writing: false,
            ..during.clone()
        };
        let mut moves = Vec::new();
        for ready in &ready {
            let known = parts().find(|part| of(ready, part));
            let prepared = self.prepare(ready, known);
            // What was kept for nothing yet.
            let prepared = prepared.or_else(|error| {
                self.tidy(earlier.as_ref())?;
                Err(error)
            })?;
            during.parts.push(prepared.during);
            done.parts.push(prepared.done);
            moves.extend(prepared.moves);
        }
        in_order(&mut moves);
        let mut made = 0;
        let written = are_free(&moves)
            .and_then(|()| self.write(RECEIPT, &during))
            .and_then(|()| {
                moves.iter().try_for_each(|next: &Move| {
                    next.make().map_err(unwritable(&next.live))?;
                    made += 1;
                    Ok(())
                })
            })
            .and_then(|()| {
                sync_folders(&moves);
                done.look()?;
                self.write(RECEIPT, &done)
            });
        if let Err(error) = written {
            // Whoever has the one that didn't move has it still. The others go
            // back, whatever becomes of one.
            let back = moves[..made].iter().rev();
            let stuck = back.filter_map(|back| back.take_back().err().map(unwritable(&back.live)));
            if let Some(stuck) = stuck.collect::<Vec<_>>().first() {
                // The receipt that says so stays for the next time.
                return Err(format!("{error} ({stuck})"));
            }
            for part in &during.parts {
                let known: Vec<&String> = parts().flat_map(|part| &part.folders).collect();
                let new = part.folders.iter().filter(|folder| !known.contains(folder));
                remove_folders(&part.root, new);
            }
            if let Some(earlier) = &earlier {
                self.write(RECEIPT, earlier)?;
            }
            self.tidy(earlier.as_ref())?;
            return Err(error);
        }
        for part in done.parts.iter().filter(|part| part.files.is_empty()) {
            remove_folders(&part.root, part.folders.iter());
        }
        done.parts.retain(|part| !part.files.is_empty());
        self.tidy(Some(&done).filter(|done| !done.parts.is_empty()))?;
        Ok(done)
    }

    /// Keep what the files that are `ready` replace. `known` is what an
    /// earlier translation did there.
    fn prepare(&self, ready: &Ready<'_>, known: Option<&Part>) -> Result<Prepared> {
        let held = ready.stage.join(HELD);
        fs::create_dir_all(&held).map_err(unwritable(&held))?;
        if ready.what == MadeKind::Map {
            let known = known.iter().flat_map(|part| &part.files);
            let known = known.map(|file| &file.path);
            sweep(ready.root, ready.files.iter().chain(known));
        }
        let first = self.free();
        let files: Vec<&String> = ready.files.iter().collect();
        let files: Vec<(Changed, String, Move)> = files
            .par_iter()
            .enumerate()
            .map(|(at, path)| {
                let live = ready.root.join(path);
                let new = ready.stage.join(NEW).join(path);
                let digest = finish(&new, &live).map_err(unwritable(&new))?;
                let name = (first + at).to_string();
                let known = known.and_then(|known| known.file(path));
                // An undo that was cut short has put it back, and its backup
                // went with that.
                let is_back = known.map_or(Ok(false), |known| known.is_back(&live));
                let is_back = is_back.map_err(unreadable(&live))?;
                let (file, held) = match known.filter(|_| !is_back) {
                    Some(known) => {
                        let is_ours = known.is_as_written(&live).map_err(unreadable(&live))?;
                        let file = Changed {
                            played: known.played || !is_ours,
                            base: known.base.clone().filter(|_| is_ours),
                            stamp: None,
                            ..known.clone()
                        };
                        let held = held.join(&name);
                        let there = found(aside(&live, &held)).map_err(unwritable(&held))?;
                        (file, there.map(|()| held))
                    }
                    None => {
                        let before = self.keep(&live, name)?;
                        let held = before.as_ref().map(|original| self.backup(original));
                        (Changed::new(path, before), held)
                    }
                };
                let new = Some(new);
                Ok((file, digest, Move { live, new, held }))
            })
            .collect::<Result<_>>()?;

        let mut folders: BTreeSet<String> = missing(ready.root, &ready.files);
        folders.extend(known.iter().flat_map(|part| part.folders.iter().cloned()));
        let empty = Part {
            what: ready.what,
            root: ready.root.to_owned(),
            files: Vec::with_capacity(files.len()),
            folders: folders.into_iter().collect(),
        };
        let mut prepared = Prepared {
            during: empty.clone(),
            done: empty,
            moves: Vec::with_capacity(files.len()),
        };
        for (mut file, digest, next) in files {
            let after = vec![digest.clone()];
            let done = Changed {
                after,
                ..file.clone()
            };
            file.after.push(digest);
            prepared.during.files.push(file);
            prepared.done.files.push(done);
            prepared.moves.push(next);
        }
        let left_alone = known.iter().flat_map(|part| &part.files);
        let left_alone = left_alone.filter(|file| !ready.files.contains(&file.path));
        for (at, file) in left_alone.enumerate() {
            let live = ready.root.join(&file.path);
            if file.is_back(&live).map_err(unreadable(&live))? {
                continue;
            }
            let is_ours = file.is_as_written(&live).map_err(unreadable(&live))?;
            if !is_ours || !file.has_source() {
                let file = Changed {
                    played: true,
                    ..file.clone()
                };
                prepared.during.files.push(file.clone());
                prepared.done.files.push(file);
                continue;
            }
            let was = held.join(format!("left-{at}"));
            aside(&live, &was).map_err(unwritable(&was))?;
            let new = match file.source() {
                Some(original) => {
                    let new = held.join(format!("back-{at}"));
                    aside(&self.backup(original), &new).map_err(unwritable(&new))?;
                    Some(new)
                }
                None => None,
            };
            let mut file = file.clone();
            if let Some(base) = &file.base {
                // It still has what was played, which the original lacks.
                let after = vec![base.digest.clone()];
                prepared.done.files.push(Changed {
                    after: after.clone(),
                    stamp: None,
                    ..file.clone()
                });
                file.after.extend(after);
                file.stamp = None;
            }
            prepared.during.files.push(file);
            prepared.moves.push(Move {
                live,
                new,
                held: Some(was),
            });
        }
        Ok(prepared)
    }

    /// Keep the file at `live` under the name `file`; none when there is none.
    fn keep(&self, live: &Path, file: String) -> Result<Option<Original>> {
        let Some(meta) = found(fs::symlink_metadata(live)).map_err(unreadable(live))? else {
            return Ok(None);
        };
        let kept = self.backups().join(&file);
        aside(live, &kept).map_err(unwritable(&kept))?;
        Ok(Some(Original {
            digest: digest(&kept).map_err(unreadable(&kept))?,
            file,
            bytes: meta.len(),
        }))
    }

    /// The map that was at `was` is at `now`, with the game that has it.
    pub fn moved(&self, was: &Path, now: &Path) -> Result<()> {
        let (Some(mut receipt), Some(now)) = (self.receipt()?, disk::folder(now)) else {
            return Ok(());
        };
        let map = receipt.parts.iter().find(|part| part.what == MadeKind::Map);
        let was = map.map_or(was.to_owned(), |map| map.root.clone());
        let game = |world: &Path| Some(world.parent()?.parent()?.to_owned());
        let games = game(&was).zip(game(&now));
        for part in &mut receipt.parts {
            if part.what == MadeKind::Map {
                part.root.clone_from(&now);
            } else if let Some((was, now)) = &games
                && let Ok(folder) = part.root.strip_prefix(was)
                && now.join(folder).is_dir()
            {
                part.root = now.join(folder);
            }
        }
        self.write(RECEIPT, &receipt)
    }

    /// Take the job's translation out again. One that was cut short goes on
    /// where it was.
    pub fn undo(&self, changed: IfChanged) -> Result<MapUndo> {
        let mut is_known = true;
        if self.settle()?.is_some() && changed != IfChanged::Ask {
            let back = bring_back(self);
            is_known = back.is_ok();
            // What can't be read any more is lost only when that was chosen.
            if changed == IfChanged::Keep {
                back?;
            }
        }
        let Some(receipt) = self.receipt()? else {
            return Ok(MapUndo::Undone { kept: 0 });
        };
        let map = receipt.parts.iter().find(|part| part.what == MadeKind::Map);
        let _held = match map
            .map(|part| disk::hold(&part.root, Access::Change))
            .transpose()
        {
            Err(error) if error == disk::OPEN => return Ok(MapUndo::Open),
            held => held?,
        };
        let mut moves = Vec::new();
        let mut since = Vec::new();
        let mut kept = 0;
        for part in &receipt.parts {
            let now = part.files.par_iter().map(|file| {
                let live = part.root.join(&file.path);
                file.now(&live).map_err(unreadable(&live))
            });
            let now: Vec<Now> = now.collect::<Result<_>>()?;
            let of = |file: &Changed| region_of(&file.path).unwrap_or_else(|| file.path.clone());
            let mut theirs = HashSet::new();
            let mut back = HashSet::new();
            for (file, now) in part.files.iter().zip(&now) {
                let at = match now {
                    Now::Theirs(at) => *at,
                    Now::Played => file.stamp.map(|stamp| stamp.modified),
                    Now::Ours | Now::Original => continue,
                };
                // One that was cut short has put it back already, and it was
                // played in since: nothing older is left of it.
                let original = file.before.as_ref();
                if original.is_some_and(|original| !self.backup(original).exists()) {
                    back.insert(of(file));
                }
                since.push(ChangedSince {
                    what: part.what,
                    path: file.path.clone(),
                    at_ms: at.map_or(receipt.applied_ms, millis),
                });
                if matches!(now, Now::Theirs(_)) || file.passing && !is_known {
                    theirs.insert(of(file));
                }
            }
            for (file, now) in part.files.iter().zip(&now) {
                if matches!(now, Now::Original) {
                    continue;
                }
                let keeps = changed == IfChanged::Keep || back.contains(&of(file));
                if (keeps || file.is_carried()) && theirs.contains(&of(file)) {
                    kept += 1;
                    continue;
                }
                kept += usize::from(keeps && file.played);
                let original = match keeps {
                    true => file.source(),
                    false => file.before.as_ref(),
                };
                moves.push(Move {
                    live: part.root.join(&file.path),
                    new: original.map(|original| self.backup(original)),
                    held: None,
                });
            }
        }
        if changed == IfChanged::Ask && !since.is_empty() {
            return Ok(MapUndo::Changed { files: since });
        }
        if let Some(map) = map {
            sweep(&map.root, map.files.iter().map(|file| &file.path));
        }
        in_order(&mut moves);
        are_free(&moves)?;
        for next in &moves {
            next.make().map_err(unwritable(&next.live))?;
        }
        sync_folders(&moves);
        for part in &receipt.parts {
            remove_folders(&part.root, part.folders.iter());
        }
        self.tidy(None)?;
        Ok(MapUndo::Undone { kept })
    }
}

/// What [`Originals::prepare`] comes to: the part as it may be while its files
/// move, and as it is afterwards.
struct Prepared {
    during: Part,
    done: Part,
    moves: Vec<Move>,
}

impl Receipt {
    /// Note what the files look like now that they are in place.
    fn look(&mut self) -> Result<()> {
        for part in &mut self.parts {
            for file in part.files.iter_mut().filter(|file| file.stamp.is_none()) {
                let live = part.root.join(&file.path);
                file.stamp = Stamp::of(&live).map_err(unreadable(&live))?;
            }
        }
        Ok(())
    }
}

/// Have the new file at `path` on the disk, as open to others as the one at
/// `live`, and tell its digest.
fn finish(path: &Path, live: &Path) -> io::Result<String> {
    // Windows flushes a file only through a handle that may write to it.
    File::options().write(true).open(path)?.sync_all()?;
    let digest = digest(path)?;
    #[cfg(unix)]
    if let Some(meta) = found(fs::metadata(live))? {
        fs::set_permissions(path, meta.permissions())?;
    }
    #[cfg(not(unix))]
    let _ = live;
    Ok(digest)
}

/// The folders below `root` that `files` need and nobody made yet, the outer
/// ones first.
fn missing(root: &Path, files: &BTreeSet<String>) -> BTreeSet<String> {
    let mut missing = BTreeSet::new();
    for file in files {
        let mut path = file.as_str();
        while let Some((folder, _)) = path.rsplit_once('/') {
            if root.join(folder).is_dir() || !missing.insert(folder.to_owned()) {
                break;
            }
            path = folder;
        }
    }
    missing
}

/// Remove those that nobody put anything into.
fn remove_folders<'f>(root: &Path, folders: impl DoubleEndedIterator<Item = &'f String>) {
    for folder in folders.rev() {
        let _ = fs::remove_dir(root.join(folder));
    }
}

fn sync_folders(moves: &[Move]) {
    let folders: BTreeSet<&Path> = moves.iter().filter_map(|next| next.live.parent()).collect();
    folders.into_iter().for_each(sync_folder);
}

fn millis(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_millis() as u64
}
