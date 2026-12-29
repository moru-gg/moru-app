//! A translated save on the disk: a copy of it, as a folder or a zip, or the
//! world folder itself. A copy is put together beside its place and moved
//! there whole, so nothing is ever replaced and one that fails leaves nothing
//! behind.

use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Seek};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    Changes, Content, Copied, Done, NewPack, Result, Stage, archive_copy, translated, wrap,
};
use crate::output::publish_new_directory;
use crate::parallel::*;
use crate::progress::Inventory;
use crate::world::applied::{self, MadeKind, Originals, Ready, unwritable as failed};
use crate::world::save::disk::{Access, LOCK, MapSource, hold, open_read};
use crate::world::save::packs;
use crate::world::save::{Save, unread};
use crate::world::scan::Scanned;
use crate::world::text::Accepts;

/// How long a file is read again that the game goes on writing to.
const PATIENCE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(100);
/// What of two files is compared at once.
const PIECE: usize = 64 * 1024;

/// Is told each file that has its translation.
pub(in crate::world) type Wrote<'a> = &'a (dyn Fn(&str) + Sync);

/// A folder that becomes the copy.
struct Beside<'a> {
    root: PathBuf,
    wrote: Wrote<'a>,
}

impl Stage for Beside<'_> {
    fn store(&self, path: &str, bytes: Vec<u8>) -> Result<()> {
        let target = create_parent(&self.root, path)?;
        fs::write(&target, bytes).map_err(failed(&target))?;
        (self.wrote)(path);
        Ok(())
    }

    fn content(&self, path: &str) -> Content<'static> {
        Content::File(self.root.join(path))
    }

    fn clear(&self) -> Result<()> {
        fs::remove_dir_all(&self.root)
            .and_then(|()| fs::create_dir(&self.root))
            .map_err(failed(&self.root))
    }
}

/// Where `path` goes below `root`, its folder made.
fn create_parent(root: &Path, path: &str) -> Result<PathBuf> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(failed(&target))?;
    }
    Ok(target)
}

/// Where a translated copy of a map goes, and with it a zip of the resource
/// pack that was chosen for it.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub map: &'a Path,
    pub pack: Option<&'a Path>,
    /// The folder of the job it is of. What there is of a copy when moru is
    /// stopped goes with the job's next one.
    pub job: Option<&'a Path>,
}

impl<'a, P: AsRef<Path> + ?Sized> From<&'a P> for Place<'a> {
    fn from(map: &'a P) -> Self {
        Place {
            map: map.as_ref(),
            pack: None,
            job: None,
        }
    }
}

/// What of a [`Place`] nothing is in the way of.
pub(in crate::world) struct Placed {
    map: PathBuf,
    pack: Option<PathBuf>,
    store: Option<Originals>,
}

impl Placed {
    /// A folder beside the copy that it is put together in, gone with it.
    fn stage(&self) -> Result<tempfile::TempDir> {
        match &self.store {
            Some(store) => store.stage(&self.map),
            None => applied::stage(&self.map, ""),
        }
    }
}

fn place(save: &Save, to: Place<'_>) -> Result<Placed> {
    Ok(Placed {
        map: free(save, to.map)?,
        pack: to.pack.map(|pack| free(save, pack)).transpose()?,
        store: to.job.map(Originals::of),
    })
}

/// The map at `source`, for a copy of it in a place that is free. One that is
/// played goes on changing: what is copied then is how it lies there now, for
/// which it is taken into the folder that comes with it.
pub(in crate::world) fn open(
    source: MapSource<'_>,
    to: Place<'_>,
) -> Result<(Option<tempfile::TempDir>, Save, Placed)> {
    let save = Save::open_for(source, Access::Copy)?;
    let to = place(&save, to)?;
    let Some(played) = save.folder().filter(|folder| folder.is_played()) else {
        return Ok((None, save, to));
    };
    let around = to.stage()?;
    // Its folder is what it is called by.
    let taken = around
        .path()
        .join(played.root().file_name().unwrap_or_default());
    fs::create_dir(&taken).map_err(failed(&taken))?;
    folder_copy(&save, &taken, &HashSet::new())?;
    // Only one world is held at a time.
    drop(save);
    let source = MapSource {
        save: &taken,
        ..source
    };
    let save = Save::open_for(source, Access::Spend)?;
    Ok((Some(around), save, to))
}

/// `destination` where it really is, when nothing is there.
fn free(save: &Save, destination: &Path) -> Result<PathBuf> {
    let parent = destination
        .parent()
        .map(|parent| match parent.as_os_str().is_empty() {
            // A name alone is in the current folder.
            true => Path::new("."),
            false => parent,
        })
        .and_then(|parent| parent.canonicalize().ok())
        .ok_or("world-destination: The folder for the copy doesn't exist.")?;
    if save.folder().is_some_and(|folder| folder.holds(&parent)) {
        return Err("world-destination: The copy can't go into the world it is made from.".into());
    }
    let destination = parent.join(destination.file_name().unwrap_or_default());
    if destination.symlink_metadata().is_ok() {
        return Err(format!(
            "world-destination: There is already something at {}.",
            destination.display()
        ));
    }
    Ok(destination)
}

/// Write what `changes` makes of the save to a [`place`]: a zip when that ends
/// in `.zip`, anything else is a world folder.
pub(in crate::world) fn write(
    save: &Save,
    scanned: &Scanned,
    changes: Changes<'_>,
    to: Placed,
    wrote: Wrote<'_>,
) -> Result<Copied> {
    let folder = to.stage()?;
    let Placed { map, pack, .. } = to;
    let parent = map.parent().unwrap_or(&map);
    let zipped = map
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    // A folder deeper than the worlds beside it, where the game doesn't list
    // what may be half of one.
    let root = folder.path().join("copy");
    fs::create_dir(&root).map_err(failed(parent))?;
    let stage = Beside {
        root: root.clone(),
        wrote,
    };
    let mut done = translated(save, scanned, changes, Accepts::Fitting, &stage, &Inventory)?;
    let new_pack = done.pack.take().zip(pack);
    let new_pack = new_pack.map(|(new, to)| {
        let mut file = tempfile::Builder::new();
        let file = file
            .prefix(".moru-map-")
            .tempfile_in(to.parent().unwrap_or(parent));
        let mut file = file.map_err(failed(&to))?;
        let bytes = zip_of(new, &mut done, &to)?;
        io::Write::write_all(&mut file, &bytes)
            .and_then(|()| file.as_file().sync_all())
            .map_err(failed(&to))?;
        Ok::<_, String>((file, to))
    });
    let new_pack = new_pack.transpose()?;

    let whole = if zipped {
        // Unpacked beside the original, the folder must not be the original.
        let name = map.file_stem().unwrap_or_default();
        let name = name.to_string_lossy();
        let mut path = folder.path().join("copy.zip");
        let create = |path: &Path| File::create_new(path).map(io::BufWriter::new);
        let out = create(&path).map_err(failed(&map))?;
        archive_copy(save, &stage, &done.changed, &name, out, &Inventory).map_err(failed(&map))?;
        if save.outer().is_some() {
            let around = folder.path().join("outer.zip");
            let out = create(&around).map_err(failed(&map))?;
            let dropped = wrap(save, Content::File(path), out).map_err(failed(&map))?;
            done.dropped.extend(dropped);
            path = around;
        }
        // Windows flushes a file only through a handle that may write to it.
        let zip = File::options().write(true).open(&path);
        zip.and_then(|zip| zip.sync_all()).map_err(failed(&map))?;
        path
    } else {
        folder_copy(save, &root, &done.changed)?;
        root
    };
    save.verify()?;
    // The pack first: it is the smaller one to take back.
    let pack = new_pack.map(|(file, to)| {
        let kept = file.persist_noclobber(&to);
        kept.map_err(|error| failed(&to)(error.error))?;
        Ok::<_, String>(to)
    });
    let pack = pack.transpose()?;
    let moved = match zipped {
        true => tempfile::TempPath::try_from_path(whole)
            .and_then(|zip| zip.persist_noclobber(&map).map_err(|error| error.error)),
        false => publish_new_directory(&whole, &map),
    };
    if let Err(error) = moved {
        if let Some(pack) = &pack {
            let _ = fs::remove_file(pack);
        }
        return Err(failed(&map)(error));
    }
    Ok(done.copied(map, pack, save, scanned))
}

/// `pack` as a zip that goes to `to`.
fn zip_of(pack: NewPack<'_>, done: &mut Done<'_>, to: &Path) -> Result<Vec<u8>> {
    let (bytes, dropped) = pack.into_zip().map_err(failed(to))?;
    done.dropped.extend(dropped);
    Ok(bytes)
}

/// What of a job's translation goes where it is played.
#[derive(Clone, Copy, Debug)]
pub struct InPlace<'a> {
    /// The job's folder, where the originals are kept.
    pub job: &'a Path,
    /// The resource pack that was chosen for the map, where it is, or a new
    /// file for it.
    pub pack: Option<&'a Path>,
    /// Another resource pack, and the file it is to be.
    pub added: Option<(&'a Path, &'a [u8])>,
    pub now_ms: u64,
}

/// Write what `changes` makes of the save over the world folder it is, which
/// is held for it, or nothing at all.
pub(in crate::world) fn overwrite(
    save: &Save,
    scanned: &Scanned,
    changes: Changes<'_>,
    to: InPlace<'_>,
    wrote: Wrote<'_>,
) -> Result<Copied> {
    let folder = save.folder().ok_or(NO_FOLDER)?;
    let store = Originals::of(to.job);
    let waiting = store.stage(folder.root())?;
    let root = waiting.path().join(applied::NEW);
    fs::create_dir(&root).map_err(failed(&root))?;
    let stage = Beside { root, wrote };
    let mut done = translated(save, scanned, changes, Accepts::Fitting, &stage, &Inventory)?;
    let mut ready = vec![Ready {
        what: MadeKind::Map,
        root: folder.root(),
        stage: waiting.path(),
        files: done.changed.iter().cloned().collect(),
    }];

    let mut beside = Vec::new();
    let mut pack = None;
    if let (Some(new), Some(path)) = (done.pack.take(), to.pack) {
        let waits = match path.is_dir() {
            true => Waits::folder(&store, &packs::folder_of(path)?, new)?,
            false => Waits::file(&store, path, &zip_of(new, &mut done, path)?)?,
        };
        beside.push((MadeKind::Pack, waits));
        pack = Some(path.to_owned());
    }
    beside.extend(waits_for(&store, to.added)?);
    ready.extend(beside.iter().map(|(what, waits)| waits.ready(*what)));
    save.verify()?;
    store.say(changes.files, &scanned.plan.faces())?;
    store.put(ready, changes.locales.0, to.now_ms)?;
    Ok(done.copied(folder.root().to_owned(), pack, save, scanned))
}

/// Put only the resource pack of its own where `to` says, which leaves the
/// map as it is.
pub(in crate::world) fn add(source: &str, to: InPlace<'_>) -> Result<()> {
    let store = Originals::of(to.job);
    let earlier = store.settle()?;
    // An earlier translation that is in the map goes out of it.
    let map = earlier.and_then(|receipt| receipt.path(MadeKind::Map));
    let _held = map.map(|map| hold(&map, Access::Change)).transpose()?;
    let added = waits_for(&store, to.added)?;
    let ready = added.iter().map(|(what, waits)| waits.ready(*what));
    store.put(ready.collect(), source, to.now_ms).map(drop)
}

fn waits_for(
    store: &Originals,
    added: Option<(&Path, &[u8])>,
) -> Result<Option<(MadeKind, Waits)>> {
    let waits = added.map(|(path, bytes)| Waits::file(store, path, bytes));
    Ok(waits.transpose()?.map(|waits| (MadeKind::Added, waits)))
}

const NO_FOLDER: &str =
    "world-destination: Only a world's folder can be changed where it is, not a ZIP.";

/// Files of a resource pack that wait to go into the folder `root`.
struct Waits {
    root: PathBuf,
    stage: tempfile::TempDir,
    files: BTreeSet<String>,
}

impl Waits {
    /// The file `path`, with `bytes` in it.
    fn file(store: &Originals, path: &Path, bytes: &[u8]) -> Result<Self> {
        let (Some(root), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(failed(path)(io::ErrorKind::InvalidInput.into()));
        };
        let name = name.to_string_lossy().into_owned();
        Self::new(store, root, [(name, bytes)].into_iter())
    }

    /// What is new in the pack that is the folder `root`.
    fn folder(store: &Originals, root: &Path, new: NewPack<'_>) -> Result<Self> {
        let files = new.files.iter();
        Self::new(
            store,
            root,
            files.map(|(name, bytes)| (name.clone(), &**bytes)),
        )
    }

    fn new<'b>(
        store: &Originals,
        root: &Path,
        files: impl Iterator<Item = (String, &'b [u8])>,
    ) -> Result<Self> {
        let root = root.canonicalize().map_err(failed(root))?;
        let stage = store.stage(&root)?;
        let new = stage.path().join(applied::NEW);
        let mut names = BTreeSet::new();
        for (name, bytes) in files {
            let target = create_parent(&new, &name)?;
            fs::write(&target, bytes).map_err(failed(&target))?;
            names.insert(name);
        }
        Ok(Waits {
            root,
            stage,
            files: names,
        })
    }

    fn ready(&self, what: MadeKind) -> Ready<'_> {
        Ready {
            what,
            root: &self.root,
            stage: self.stage.path(),
            files: self.files.clone(),
        }
    }
}

/// Fill `stage` with everything the translation left alone.
fn folder_copy(save: &Save, stage: &Path, changed: &HashSet<String>) -> Result<()> {
    let Some(folder) = save.folder() else {
        return unzip(save, stage, changed);
    };
    for directory in folder.directories() {
        let target = stage.join(directory);
        fs::create_dir_all(&target).map_err(failed(&target))?;
    }
    let files: Vec<_> = save.own_files().collect();
    files
        .into_par_iter()
        .map_init(
            || save.reader(),
            |reader, (index, file)| {
                let (source, relative, modified) = folder.on_disk(file);
                let target = stage.join(relative);
                if !changed.contains(&file.path) {
                    if folder.is_played() {
                        // The lock is the game's, and what it has thrown away
                        // meanwhile isn't missed.
                        if file.path == LOCK || !taken(&source, &target).map_err(failed(&target))? {
                            return Ok(());
                        }
                    } else if folder.is_spent() {
                        fs::rename(&source, &target)
                            .or_else(|_| fs::copy(&source, &target).map(drop))
                            .map_err(failed(&target))?;
                    } else if file.path == LOCK {
                        // The lock is ours to read; anyone else would let go of it.
                        let bytes = reader.read(index).map_err(failed(&target))?;
                        fs::write(&target, bytes).map_err(failed(&target))?;
                    } else {
                        // Wine copies the file and then says it copied nothing.
                        let copied = fs::copy(&source, &target)
                            .and_then(|_| fs::metadata(&target))
                            .map_err(failed(&target))?;
                        if copied.len() != file.size {
                            return Err(format!("world-changed: {}", file.path));
                        }
                    }
                }
                // Players sort by it, and it says when a map was made.
                let _ = File::options()
                    .write(true)
                    .open(&target)
                    .and_then(|file| file.set_modified(modified));
                Ok(())
            },
        )
        .collect()
}

/// The file `from` as `to`, the way it was at one moment: the game may write to
/// it meanwhile, so it is read until nothing in it has changed since the last
/// time. False when it is gone.
fn taken(from: &Path, to: &Path) -> io::Result<bool> {
    let since = Instant::now();
    let mut was_gone = false;
    loop {
        let problem = match take(from, to) {
            Ok(true) => return Ok(true),
            Ok(false) => io::Error::other("the game keeps writing to it"),
            // Something new may just be coming in its place.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if std::mem::replace(&mut was_gone, true) {
                    let _ = fs::remove_file(to);
                    return Ok(false);
                }
                error
            }
            Err(error) if is_held(&error) => error,
            Err(error) => return Err(error),
        };
        if since.elapsed() > PATIENCE {
            return Err(problem);
        }
        thread::sleep(PAUSE);
    }
}

/// Copies the file, and says whether it is still the same then.
fn take(from: &Path, to: &Path) -> io::Result<bool> {
    let mut file = open_read(from)?;
    let mut copy = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(to)?;
    io::copy(&mut file, &mut copy)?;
    file.rewind()?;
    copy.rewind()?;
    is_same(&file, &copy)
}

/// Whether another program has the file, or a part of it, for nobody else.
fn is_held(error: &io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let held = |code| matches!(code, SHARING_VIOLATION | LOCK_VIOLATION);
    cfg!(windows) && error.raw_os_error().is_some_and(held)
}

fn is_same(one: &File, other: &File) -> io::Result<bool> {
    let mut one = BufReader::with_capacity(PIECE, one);
    let mut other = BufReader::with_capacity(PIECE, other);
    loop {
        let (a, b) = (one.fill_buf()?, other.fill_buf()?);
        let both = a.len().min(b.len());
        if both == 0 {
            return Ok(a.len() == b.len());
        }
        if a[..both] != b[..both] {
            return Ok(false);
        }
        one.consume(both);
        other.consume(both);
    }
}

fn unzip(save: &Save, stage: &Path, changed: &HashSet<String>) -> Result<()> {
    let files: Vec<_> = save.own_files().collect();
    files
        .into_par_iter()
        .map_init(
            || save.reader(),
            |reader, (index, file)| {
                if changed.contains(&file.path) {
                    return Ok(());
                }
                let target = create_parent(stage, &file.path)?;
                let mut out = File::create(&target).map_err(failed(&target))?;
                reader.copy(index, &mut out).map_err(unread(&file.path))
            },
        )
        .collect()
}
