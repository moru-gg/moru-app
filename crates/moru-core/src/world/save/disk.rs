//! A save on the disk: a zip file, or a world folder, which is held with
//! Minecraft's own session lock.

use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::SystemTime,
};

use flate2::read::MultiGzDecoder;

use super::{
    LEVEL, MAX_BYTES, MAX_ENTRIES, NOT_A_SAVE, Origin, Result, Save, SaveFile, Storage, Stream,
    TOO_LARGE, Zipped, is_zip, locate_zipped, packs, saved_by, several, titled,
};
use crate::cause::at;
use crate::golden::is_link;
use crate::world::{
    applied::{Originals, unwritable},
    back::bring_back,
    nbt::Tag,
    region,
};

pub(in crate::world) const LOCK: &str = "session.lock";
/// What Minecraft has written into the lock since 1.16.
const LOCKED: &[u8] = "☃".as_bytes();
/// It was the time before, in eight bytes.
const MAX_LOCK: u64 = 1024;
const MAX_DEPTH: usize = 48;
/// How far below a chosen folder the save is looked for, and in how many
/// folders.
const MAX_BELOW: usize = 3;
const MAX_FOLDERS: usize = 256;
const MAX_LEVEL: u64 = 64 * 1024 * 1024;
const MAX_ICON: u64 = 1024 * 1024;

pub(in crate::world) const OPEN: &str =
    "world-open: Minecraft has this world open. Close it and try again.";

// POSIX fcntl locks are process-scoped. Don't acquire and release overlapping
// descriptors for the same lock file from different app threads.
static OPERATION: Mutex<()> = Mutex::new(());
/// The world folder that [`OPERATION`] is for, and whether it is open in the
/// game: nothing else here may touch its lock.
static HELD: Mutex<Option<(PathBuf, bool)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// What a save is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::world) enum Access {
    /// To be read, also while the game has it open.
    Look,
    /// To be copied whole. One that [`Folder::is_played`] changes meanwhile.
    Copy,
    /// To be changed where it is: the game must not open it meanwhile.
    Change,
    /// To be used up: it only lies there for that, and nobody else knows it.
    Spend,
}

/// What tells a file apart from what replaces it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::world) struct Stamp {
    pub len: u64,
    modified: SystemTime,
    pub directory: bool,
    #[cfg(unix)]
    inode: (u64, u64),
}

impl Stamp {
    fn new(meta: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        if !ordinary(meta) {
            return Err(io::Error::other(
                "a world can't hold links or special files",
            ));
        }
        Ok(Self {
            len: meta.len(),
            modified: meta.modified()?,
            directory: meta.is_dir(),
            #[cfg(unix)]
            inode: (meta.dev(), meta.ino()),
        })
    }
}

/// A zip file.
pub(super) struct ZipFile {
    path: PathBuf,
    /// What it was when it was chosen.
    stamp: Option<Stamp>,
    /// Gone from the disk with this.
    _temporary: Option<tempfile::TempPath>,
}

impl ZipFile {
    pub fn at(path: PathBuf, stamp: Option<Stamp>) -> Arc<dyn Storage> {
        Arc::new(ZipFile {
            path,
            stamp,
            _temporary: None,
        })
    }
}

impl Storage for ZipFile {
    fn open(&self) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(BufReader::new(File::open(&self.path)?)))
    }

    fn keep(&self, inner: &mut dyn Read, _: u64) -> io::Result<Arc<dyn Storage>> {
        let mut file = tempfile::NamedTempFile::new()?;
        io::copy(inner, &mut file)?;
        let path = file.into_temp_path();
        Ok(Arc::new(ZipFile {
            path: path.to_path_buf(),
            stamp: None,
            _temporary: Some(path),
        }))
    }

    fn unchanged(&self) -> bool {
        self.stamp
            .as_ref()
            .is_none_or(|stamp| metadata(&self.path).is_ok_and(|now| now == *stamp))
    }
}

/// Where in a chosen folder or zip the save is.
enum Place {
    Folder(PathBuf),
    Zip(Zipped),
}

/// Whether `path` is a save or holds exactly one. An error names the worlds
/// when there are several.
pub fn holds_save(path: &Path) -> Result<bool> {
    Ok(locate(path)?.is_some())
}

/// What decides between reading a map and reading a modpack: whether `path`
/// [`holds_save`], or is the resource pack of one.
pub fn is_map(path: &Path) -> Result<bool> {
    Ok(holds_save(path)? || packs::check_pack(path).is_ok())
}

/// What a map is called and looks like, known before its text is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    pub name: String,
    /// What its maker called it, as the game's world list shows it but
    /// without the colours. None for a world nobody named.
    pub title: Option<String>,
    /// The game version that last saved it.
    pub release: Option<String>,
    /// Its picture in the game's world list, a PNG file.
    pub icon: Option<Vec<u8>>,
}

/// The cover of the map at `source`, or of a resource pack without one; `None`
/// when there is no single save.
pub fn cover<'m>(source: impl Into<MapSource<'m>>) -> Option<Cover> {
    let MapSource {
        save: path, job, ..
    } = source.into();
    let Some(place) = locate(path).ok()? else {
        packs::check_pack(path).ok()?;
        return Some(Cover {
            name: packs::name_of(path),
            icon: packs::pack_icon(path),
            ..Cover::default()
        });
    };
    let nbt = place.level(job).unwrap_or_default();
    let level = Tag::root(&nbt).ok();
    let data = level.as_ref().and_then(|level| level.get(b"Data"));
    Some(Cover {
        name: place.name(path),
        title: data.and_then(titled),
        release: data.and_then(saved_by),
        icon: place.file("icon.png", MAX_ICON),
    })
}

/// The world folder that is at `path` or below it, where it really is. None
/// for a zip.
pub fn folder(path: &Path) -> Option<PathBuf> {
    match locate(path).ok()?? {
        Place::Folder(root) => root.canonicalize().ok(),
        Place::Zip(_) => None,
    }
}

/// The game version that last saved the world at `path`.
pub fn release(path: &Path) -> Option<String> {
    let nbt = locate(path).ok()??.level(None)?;
    saved_by(Tag::root(&nbt).ok()?.get(b"Data")?)
}

impl Place {
    /// The save's folder name, or the zip's when it has no folder.
    fn name(&self, path: &Path) -> String {
        match self {
            Place::Folder(root) => folder_name(root),
            Place::Zip(zipped) => zipped.name(path),
        }
    }

    /// A small file of the save.
    fn file(&self, name: &str, limit: u64) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        let read = match self {
            Place::Folder(root) => File::open(root.join(name))
                .ok()?
                .take(limit + 1)
                .read_to_end(&mut bytes),
            Place::Zip(Zipped { zip, prefix, .. }) => zip
                .archive()
                .ok()?
                .by_name(&format!("{prefix}{name}"))
                .ok()?
                .take(limit + 1)
                .read_to_end(&mut bytes),
        };
        (read.ok()? as u64 <= limit).then_some(bytes)
    }

    /// Its `level.dat`, unpacked, without the translation of the job in the
    /// folder `job`: that is in the world's name, too.
    fn level(&self, job: Option<&Path>) -> Option<Vec<u8>> {
        let original = || {
            let Place::Folder(root) = self else {
                return None;
            };
            let level = root.canonicalize().ok()?.join(LEVEL);
            Originals::of(job?).before().ok()?.remove(&level)?
        };
        let level = match original() {
            Some(original) => fs::read(original).ok()?,
            None => self.file(LEVEL, MAX_LEVEL)?,
        };
        let mut nbt = Vec::new();
        region::bounded(MultiGzDecoder::new(level.as_slice()), &mut nbt).ok()?;
        Some(nbt)
    }
}

/// What comes last in `path`. What is in a modpack's file has slashes there,
/// which part nothing after Windows' `\\?\`.
pub(super) fn folder_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.rsplit('/').next().unwrap_or_default().to_owned()
}

/// The folders in one that may hold a world of its own, sorted. A modpack
/// can carry a world; it is still a modpack.
fn below(folder: &Path) -> Vec<PathBuf> {
    const OF_A_MODPACK: [&str; 6] = [
        "mods",
        "config",
        "kubejs",
        "resourcepacks",
        "saves",
        "versions",
    ];
    if OF_A_MODPACK.iter().any(|name| folder.join(name).is_dir()) {
        return Vec::new();
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut folders: Vec<PathBuf> = entries
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort_unstable();
    folders
}

/// `None` when nothing here is a save.
fn locate(path: &Path) -> Result<Option<Place>> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(None);
    };
    if meta.is_dir() {
        if path.join(LEVEL).is_file() {
            return Ok(Some(Place::Folder(path.to_owned())));
        }
        let mut folders = vec![path.to_owned()];
        for _ in 0..MAX_BELOW {
            folders = folders.iter().flat_map(|path| below(path)).collect();
            folders.truncate(MAX_FOLDERS);
            let mut found = folders.iter().filter(|path| path.join(LEVEL).is_file());
            match (found.next(), found.next()) {
                (None, _) => {}
                (Some(one), None) => return Ok(Some(Place::Folder(one.clone()))),
                _ => {
                    folders.retain(|path| path.join(LEVEL).is_file());
                    return Err(several(folders.iter().map(|path| folder_name(path))));
                }
            }
        }
        return Ok(None);
    }
    if !meta.is_file() || !is_zip(path) {
        return Ok(None);
    }
    Ok(locate_zipped(ZipFile::at(path.to_owned(), None))?.map(Place::Zip))
}

/// A map on the disk.
#[derive(Clone, Copy, Debug)]
pub struct MapSource<'a> {
    /// A world folder, or the zip a map is shared as.
    pub save: &'a Path,
    /// The resource pack a person chose for it, instead of what it has
    /// itself: a zip, a folder, or one in a modpack's file, as
    /// [`packs::find_pack`] says.
    pub pack: Option<&'a Path>,
    /// The folder of the job whose translation may be in both: they are read
    /// as they were without it.
    pub job: Option<&'a Path>,
}

impl<'a, P: AsRef<Path> + ?Sized> From<&'a P> for MapSource<'a> {
    fn from(save: &'a P) -> Self {
        MapSource {
            save: save.as_ref(),
            pack: None,
            job: None,
        }
    }
}

impl Save {
    /// The map at `source`, with the pack that was chosen for it.
    pub fn of(source: MapSource<'_>) -> Result<Self> {
        Self::open_for(source, Access::Look)
    }

    pub fn open(path: &Path) -> Result<Self> {
        Self::of(path.into())
    }

    /// [`Self::of`], for more than reading it.
    pub fn open_for(source: MapSource<'_>, access: Access) -> Result<Self> {
        let store = source.job.map(Originals::of);
        if let Some(store) = &store {
            bring_back(store)?;
        }
        let mut save = Self::open_at(source.save, store.as_ref(), access)?;
        if let Some(pack) = source.pack {
            let before = store.map(|store| store.before()).transpose()?;
            let zip = packs::read_pack(pack, &before.unwrap_or_default())?;
            save.choose(folder_name(pack), zip);
        }
        Ok(save)
    }

    fn open_at(path: &Path, store: Option<&Originals>, access: Access) -> Result<Self> {
        match locate(path)? {
            Some(Place::Folder(root)) => Self::open_folder(&root, store, access),
            Some(Place::Zip(mut zipped)) => {
                let unreadable =
                    |error: io::Error| format!("world-invalid: {}", at(path.display(), error));
                let path = path.canonicalize().map_err(|_| NOT_A_SAVE)?;
                let stamp = metadata(&path).map_err(unreadable)?;
                let chosen = match &mut zipped.outer {
                    Some(outer) => &mut outer.zip,
                    None => &mut zipped.zip,
                };
                *chosen = ZipFile::at(path.clone(), Some(stamp));
                Self::open_zip(zipped, &path)
            }
            None if packs::check_pack(path).is_ok() => {
                let before = store.map(Originals::before).transpose()?;
                Self::of_pack(path, &before.unwrap_or_default())
            }
            None => Err(NOT_A_SAVE.into()),
        }
    }

    fn open_folder(root: &Path, store: Option<&Originals>, access: Access) -> Result<Self> {
        let root = root.canonicalize().map_err(|_| NOT_A_SAVE)?;
        let hold = hold(&root, access)?;
        let stamp = metadata(&root).map_err(|_| NOT_A_SAVE)?;
        let mut entries = inventory(&root)?;
        if hold.made.is_some() {
            entries.retain(|entry| entry.path != Path::new(LOCK));
        }
        let before = store.map(|store| store.before()).transpose()?;
        let mut before = before.unwrap_or_default();
        let mut files = Vec::with_capacity(entries.len());
        let mut originals = HashMap::new();
        for (from, entry) in entries.iter().enumerate() {
            if entry.stamp.directory {
                continue;
            }
            let mut size = entry.stamp.len;
            match before.remove(&root.join(&entry.path)) {
                // The translation brought it.
                Some(None) => continue,
                Some(Some(original)) => {
                    let failed = |error| at(original.display(), error).to_string();
                    let stamp = metadata(&original).map_err(failed)?;
                    size = stamp.len;
                    originals.insert(from, (original, stamp));
                }
                None => {}
            }
            files.push(SaveFile {
                path: slashed(&entry.path),
                size,
                packed: size,
                from,
            });
        }
        // Paths sort by their folders' names, but files are found by their
        // whole path: `region-old/` comes before `region/` there.
        files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        let name = folder_name(&root);
        let folder = Folder {
            hold,
            access,
            stamp,
            entries,
            originals,
            store: store.cloned(),
            root,
        };
        Self::with_level(Origin::Folder(Box::new(folder)), files, name, Vec::new())
    }

    /// The world folder this is, unless it is in a zip.
    pub fn folder(&self) -> Option<&Folder> {
        match &self.origin {
            Origin::Folder(folder) => Some(folder),
            Origin::Zip(..) => None,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(in crate::world) struct Entry {
    pub path: PathBuf,
    pub stamp: Stamp,
}

struct Session {
    file: File,
    stamp: Stamp,
    content: Vec<u8>,
}

/// A world folder that is used here and by nobody else. What it has is let go
/// of in this order.
pub(in crate::world) struct Hold {
    session: Option<Session>,
    /// The lock file, when there was none.
    made: Option<Made>,
    /// The game has it open, and it is only looked at.
    is_open: bool,
    _noted: Noted,
    _guard: MutexGuard<'static, ()>,
}

struct Made(PathBuf);

impl Drop for Made {
    fn drop(&mut self) {
        // A game that opened it just now has it.
        let _ = fs::remove_file(&self.0);
    }
}

/// That [`HELD`] says who has it.
struct Noted;

impl Drop for Noted {
    fn drop(&mut self) {
        *lock(&HELD) = None;
    }
}

/// A lock file where there is none, unless a game was faster.
fn make(path: &Path) -> Result<Option<Made>> {
    let mut file = match File::create_new(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
        Err(error) => return Err(unwritable(path)(error)),
    };
    // A full disk takes the file, but not what is written into it.
    let made = Made(path.to_owned());
    let written = file.write_all(LOCKED);
    drop(file);
    written.map_err(unwritable(path))?;
    Ok(Some(made))
}

/// Hold the world folder `root` for `access`.
pub(in crate::world) fn hold(root: &Path, access: Access) -> Result<Hold> {
    let guard = lock(&OPERATION);
    let mut held = lock(&HELD);
    let path = root.join(LOCK);
    let made = match access == Access::Change && !path.exists() {
        true => make(&path)?,
        false => None,
    };
    // A game from before 1.16 doesn't lock it.
    let is_played = || access == Access::Copy && path.exists() && in_use(root);
    let (session, is_open) = match session(&path, access)? {
        Kept::Games if access == Access::Change => return Err(OPEN.into()),
        Kept::Games => (None, true),
        Kept::Ours(session) => (Some(session), false),
        Kept::Nobodys => (None, is_played()),
    };
    let is_old = |session: &Session| session.content != LOCKED;
    if access == Access::Change && session.as_ref().is_some_and(is_old) && in_use(root) {
        return Err(OPEN.into());
    }
    *held = Some((root.to_owned(), is_open));
    Ok(Hold {
        session,
        made,
        is_open,
        _noted: Noted,
        _guard: guard,
    })
}

/// Whether Minecraft has the world folder at `path` open, which only takes a
/// look at the lock. None where nothing says: before 1.16 the game had none
/// that macOS knows of.
pub fn is_open(path: &Path) -> Option<bool> {
    let Some(root) = folder(path) else {
        return Some(false);
    };
    // As long as this is looked at, nobody here takes hold of it.
    let held = lock(&HELD);
    if let Some((of, is_open)) = &*held
        && *of == root
    {
        return Some(*is_open);
    }
    match session(&root.join(LOCK), Access::Look).ok()? {
        Kept::Games => Some(true),
        Kept::Ours(_) => Some(false),
        Kept::Nobodys if !root.join(LOCK).exists() => Some(false),
        Kept::Nobodys if cfg!(any(target_os = "linux", windows)) => Some(in_use(&root)),
        Kept::Nobodys => None,
    }
}

/// A world folder and everything in it when it was opened.
pub(in crate::world) struct Folder {
    hold: Hold,
    access: Access,
    stamp: Stamp,
    entries: Vec<Entry>,
    /// What some of them were before a translation went into them, in its
    /// job's store: by their place in `entries`.
    originals: HashMap<usize, (PathBuf, Stamp)>,
    store: Option<Originals>,
    root: PathBuf,
}

impl Folder {
    /// Whether every file is still the one that was listed. While the game
    /// has the world open none has to be, nor in one that is used up.
    pub(super) fn unchanged(&self) -> bool {
        if self.is_played() || self.is_spent() {
            return true;
        }
        let current = inventory(&self.root).map(|mut entries| {
            if self.hold.made.is_some() {
                entries.retain(|entry| entry.path != Path::new(LOCK));
            }
            entries
        });
        current.is_ok_and(|current| current == self.entries)
            && metadata(&self.root).is_ok_and(|root| root == self.stamp)
            && self.hold.session.as_ref().is_none_or(|session| {
                session
                    .file
                    .metadata()
                    .and_then(|meta| Stamp::new(&meta))
                    .is_ok_and(|stamp| stamp == session.stamp)
            })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether the game has it open, and goes on writing to it.
    pub fn is_played(&self) -> bool {
        self.hold.is_open
    }

    /// Whether its files may be moved out of it.
    pub fn is_spent(&self) -> bool {
        self.access == Access::Spend
    }

    /// Its folders, for an exact copy.
    pub fn directories(&self) -> impl Iterator<Item = &Path> {
        self.entries
            .iter()
            .filter(|entry| entry.stamp.directory)
            .map(|entry| entry.path.as_path())
    }

    /// Where a file lies, its path below the world, and when it was changed.
    pub fn on_disk(&self, file: &SaveFile) -> (PathBuf, &Path, SystemTime) {
        let entry = &self.entries[file.from];
        let (path, stamp) = self.lies(file);
        (path, &entry.path, stamp.modified)
    }

    fn lies(&self, file: &SaveFile) -> (PathBuf, &Stamp) {
        let entry = &self.entries[file.from];
        match self.originals.get(&file.from) {
            Some((original, stamp)) => (original.clone(), stamp),
            None => (self.root.join(&entry.path), &entry.stamp),
        }
    }

    /// A copy never goes into the save it is made from.
    pub fn holds(&self, folder: &Path) -> bool {
        folder.starts_with(&self.root)
    }

    /// A file's bytes to `out`, and how many there were.
    pub(super) fn copy(&self, file: &SaveFile, out: &mut impl Write) -> io::Result<u64> {
        // Another descriptor for the lock would release it on closing.
        if let Some(session) = self.hold.session.as_ref().filter(|_| file.path == LOCK) {
            return out.write_all(&session.content).map(|()| file.size);
        }
        let (path, stamp) = self.lies(file);
        let mut open = open_read(&path)?;
        let same = |open: &File| -> io::Result<()> {
            if Stamp::new(&open.metadata()?)? == *stamp {
                Ok(())
            } else {
                Err(io::Error::other("the file changed while it was read"))
            }
        };
        same(&open)?;
        let written = io::copy(&mut (&mut open).take(file.size + 1), out)?;
        same(&open)?;
        Ok(written)
    }
}

/// A world folder that is not held, and what was in it.
pub(super) struct Left {
    root: PathBuf,
    entries: Vec<Entry>,
    store: Option<Originals>,
}

impl Folder {
    pub(super) fn leave(self) -> Left {
        Left {
            root: self.root,
            entries: self.entries,
            store: self.store,
        }
    }
}

impl Left {
    /// The same save, held again.
    pub fn open(&self) -> Result<Save> {
        let save = Save::open_folder(&self.root, self.store.as_ref(), Access::Look)?;
        match save.folder() {
            Some(folder) if folder.hold.is_open || folder.entries == self.entries => Ok(save),
            _ => Err(super::CHANGED.into()),
        }
    }
}

pub(in crate::world) fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Whose the lock of a world is.
enum Kept {
    Ours(Session),
    Games,
    /// Before 1.16 the file only had a time in it, and a save without one was
    /// never opened here.
    Nobodys,
}

/// Take the lock Minecraft has while a world is open.
fn session(path: &Path, access: Access) -> Result<Kept> {
    let failed = |error: io::Error| format!("world-open: {}", at(path.display(), error));
    let stamp = match metadata(path) {
        Ok(stamp) => stamp,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Kept::Nobodys),
        Err(error) => return Err(failed(error)),
    };
    let change = access == Access::Change;
    if stamp.directory || (stamp.len != LOCKED.len() as u64 && !change) {
        return Ok(Kept::Nobodys);
    }
    let mut file = open_file(path, change).map_err(failed)?;
    if lock_session(&file, change).is_err() {
        return Ok(Kept::Games);
    }
    let mut content = Vec::new();
    (&mut file)
        .take(MAX_LOCK)
        .read_to_end(&mut content)
        .map_err(failed)?;
    Ok(Kept::Ours(Session {
        file,
        stamp,
        content,
    }))
}

/// Whether another program of this person has a file of the world `root`
/// open.
#[cfg(target_os = "linux")]
fn in_use(root: &Path) -> bool {
    let own = std::process::id().to_string();
    let programs = fs::read_dir("/proc").into_iter().flatten().flatten();
    let programs = programs.filter(|entry| {
        let name = entry.file_name();
        name.as_encoded_bytes().iter().all(u8::is_ascii_digit) && name != *own
    });
    let mut open = programs
        .filter_map(|entry| fs::read_dir(entry.path().join("fd")).ok())
        .flat_map(|files| files.flatten())
        .filter_map(|file| fs::read_link(file.path()).ok());
    open.any(|file| file.starts_with(root))
}

/// Whether the game has a region file of the world `root` open: Windows opens
/// none that it has for nobody else.
#[cfg(windows)]
fn in_use(root: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARING_VIOLATION: i32 = 32;
    let mut entries = inventory(root).unwrap_or_default();
    entries.retain(|entry| entry.path.extension().is_some_and(|ext| ext == "mca"));
    // The game can't open one for as long as it is tried here. It keeps the
    // last one it wrote, so with that first none of the others is touched.
    entries.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.stamp.modified));
    entries.iter().any(|entry| {
        let alone = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join(&entry.path));
        alone.is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION))
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn in_use(_: &Path) -> bool {
    false
}

pub(in crate::world) fn inventory(root: &Path) -> Result<Vec<Entry>> {
    fn walk(
        root: &Path,
        relative: &Path,
        depth: usize,
        entries: &mut Vec<Entry>,
        bytes: &mut u64,
    ) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err("world-limit: A world's folders can nest 48 deep.".into());
        }
        let folder = root.join(relative);
        let failed =
            |path: &Path, error: io::Error| format!("world-invalid: {}", at(path.display(), error));
        for entry in fs::read_dir(&folder).map_err(|error| failed(&folder, error))? {
            let entry = entry.map_err(|error| failed(&folder, error))?;
            let path = relative.join(entry.file_name());
            let stamp = metadata(&entry.path()).map_err(|error| failed(&path, error))?;
            if entries.len() >= MAX_ENTRIES {
                return Err(TOO_LARGE.into());
            }
            if stamp.directory {
                walk(root, &path, depth + 1, entries, bytes)?;
            } else {
                *bytes = bytes.saturating_add(stamp.len);
                if *bytes > MAX_BYTES {
                    return Err(TOO_LARGE.into());
                }
            }
            entries.push(Entry { path, stamp });
        }
        Ok(())
    }
    let mut entries = Vec::new();
    walk(root, Path::new(""), 0, &mut entries, &mut 0)?;
    entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

fn metadata(path: &Path) -> io::Result<Stamp> {
    Stamp::new(&fs::symlink_metadata(path)?)
}

fn ordinary(meta: &Metadata) -> bool {
    !is_link(meta) && (meta.is_file() || meta.is_dir())
}

pub(in crate::world) fn open_read(path: &Path) -> io::Result<File> {
    open_file(path, false)
}

/// Only one that may be written to can be locked for nobody else.
#[cfg(unix)]
fn open_file(path: &Path, write: bool) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};
    let access = if write { OFlags::RDWR } else { OFlags::RDONLY };
    Ok(File::from(open(
        path,
        access | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

#[cfg(windows)]
fn open_file(path: &Path, write: bool) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const SHARE_READ_WRITE: u32 = 3;
    // The game replaces files that are only looked at here.
    const SHARE_DELETE: u32 = 4;
    let share = match write {
        true => SHARE_READ_WRITE,
        false => SHARE_READ_WRITE | SHARE_DELETE,
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(OPEN_REPARSE_POINT)
        .share_mode(share)
        .open(path)?;
    if !ordinary(&file.metadata()?) {
        return Err(io::Error::other("not an ordinary file"));
    }
    Ok(file)
}

#[cfg(not(any(unix, windows)))]
fn open_file(path: &Path, write: bool) -> io::Result<File> {
    fs::OpenOptions::new().read(true).write(write).open(path)
}

#[cfg(unix)]
fn lock_session(file: &File, alone: bool) -> io::Result<()> {
    use rustix::fs::{FlockOperation, fcntl_lock};
    // Java NIO uses fcntl, not flock (std::fs::File::try_lock on Unix).
    let operation = match alone {
        true => FlockOperation::NonBlockingLockExclusive,
        false => FlockOperation::NonBlockingLockShared,
    };
    Ok(fcntl_lock(file, operation)?)
}

#[cfg(windows)]
fn lock_session(file: &File, alone: bool) -> io::Result<()> {
    let locked = match alone {
        true => file.try_lock(),
        false => file.try_lock_shared(),
    };
    locked.map_err(Into::into)
}

#[cfg(not(any(unix, windows)))]
fn lock_session(_: &File, _: bool) -> io::Result<()> {
    Ok(())
}
