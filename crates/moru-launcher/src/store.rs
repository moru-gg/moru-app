//! The one folder all instances share: assets, libraries, versions, Java and
//! the packs' files, each kept once.
//!
//! Assets, libraries and versions lie as the official launcher lays them out,
//! which loaders and their installers count on. A pack's files go by their
//! SHA-1, the one checksum both Modrinth and CurseForge give, so a mod in two
//! packs from two sites is one file. SHA-1 names it and nothing more: whoever
//! takes a file checks it against everything known of it.

use std::collections::HashSet;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::Error;
use crate::files;

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// How a file got from the store into an instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    /// Both share the bytes until one changes.
    Cloned,
    /// One file with two names.
    Linked,
    /// Twice on the disk, or on two disks.
    Copied,
}

/// What a clean-up leaves alone.
#[derive(Debug, Default)]
pub struct Keep {
    files: HashSet<PathBuf>,
    folders: HashSet<PathBuf>,
    /// By their size, and when they were written.
    shared: HashSet<(u64, SystemTime)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swept {
    pub files: u32,
    pub bytes: u64,
}

impl std::ops::Add for Swept {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            files: self.files + other.files,
            bytes: self.bytes + other.bytes,
        }
    }
}

/// Keeps a clean-up away while files are being added or used, until it is
/// dropped.
#[derive(Debug)]
pub struct Hold(Option<File>);

/// Closing the file is not enough: a program that is being started at that
/// moment has it too, and the lock with it.
impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = file.unlock();
        }
    }
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What the game calls `assets_root`.
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn asset_index(&self, id: &str) -> PathBuf {
        self.assets().join("indexes").join(format!("{id}.json"))
    }

    /// `hash` is hex, as the index has it.
    pub fn asset(&self, hash: &str) -> PathBuf {
        let mut path = self.assets().join("objects");
        path.push(hash.get(..2).unwrap_or(hash));
        path.push(hash);
        path
    }

    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn version(&self, id: &str) -> PathBuf {
        self.root.join("versions").join(id)
    }

    pub fn version_file(&self, id: &str) -> PathBuf {
        self.version(id).join(format!("{id}.json"))
    }

    /// The game's program, under the name of the version that starts it.
    pub fn version_jar(&self, id: &str) -> PathBuf {
        self.version(id).join(format!("{id}.jar"))
    }

    /// Libraries in the system's own code, unpacked for a version.
    pub fn natives(&self, id: &str) -> PathBuf {
        self.root.join("natives").join(id)
    }

    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    /// Lists as the sites last gave them.
    pub fn lists(&self) -> PathBuf {
        self.root.join("lists")
    }

    /// A pack's file, by its SHA-1 in hex.
    pub fn file(&self, sha1: &str) -> PathBuf {
        let mut path = self.root.join("files");
        path.push(sha1.get(..2).unwrap_or(sha1));
        path.push(sha1);
        path
    }

    /// Take this before adding files or starting a game from them.
    pub fn hold(&self) -> Result<Hold, Error> {
        let file = self.lock_file()?;
        match file.lock_shared() {
            Ok(()) => Ok(Hold(Some(file))),
            // Some network drives know no locks.
            Err(_) => Ok(Hold(None)),
        }
    }

    /// The store for one alone; `None` while anything holds it.
    pub(crate) fn alone(&self) -> Result<Option<Hold>, Error> {
        let file = self.lock_file()?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Hold(Some(file)))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(Error::file(&self.root, error)),
        }
    }

    /// Deletes what is not in `keep` and older than `age`; `None` while
    /// anything holds the store.
    pub fn sweep(&self, keep: &Keep, age: Duration) -> Result<Option<Swept>, Error> {
        let Some(_alone) = self.alone()? else {
            return Ok(None);
        };
        self.go_through(keep, age, false).map(Some)
    }

    /// What a [`Store::sweep`] would delete.
    pub fn unneeded(&self, keep: &Keep) -> Result<Swept, Error> {
        self.go_through(keep, Duration::ZERO, true)
    }

    fn go_through(&self, keep: &Keep, age: Duration, is_dry: bool) -> Result<Swept, Error> {
        let mut sweep = Sweep {
            keep,
            before: SystemTime::now().checked_sub(age),
            is_dry,
            swept: Swept::default(),
        };
        for part in [
            "assets",
            "libraries",
            "versions",
            "natives",
            "runtimes",
            "files",
        ] {
            let folder = self.root.join(part);
            if folder.is_dir() {
                sweep
                    .folder(&folder)
                    .map_err(|error| Error::file(folder, error))?;
            }
        }
        Ok(sweep.swept)
    }

    fn lock_file(&self) -> Result<File, Error> {
        fs::create_dir_all(&self.root).map_err(|error| Error::file(&self.root, error))?;
        let path = self.root.join("lock");
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| Error::file(path, error))
    }
}

impl Keep {
    /// `path` is inside the store.
    pub fn file(&mut self, path: impl Into<PathBuf>) {
        self.files.insert(path.into());
    }

    /// Everything in it.
    pub fn folder(&mut self, path: impl Into<PathBuf>) {
        self.folders.insert(path.into());
    }

    /// A file elsewhere that may be one of the store's under another name.
    /// Deleting that one would free nothing while this is there.
    pub fn shared(&mut self, file: &Metadata) {
        if let Ok(written) = file.modified() {
            self.shared.insert((file.len(), written));
        }
    }

    /// Of one that is on its way there is only a part.
    fn has(&self, path: &Path, file: &Metadata) -> bool {
        let is_part = path.extension().is_some_and(|kind| kind == "part");
        let is_shared = |written| self.shared.contains(&(file.len(), written));
        self.files.contains(path)
            || is_part && self.files.contains(&path.with_extension(""))
            || file.modified().is_ok_and(is_shared)
    }
}

struct Sweep<'s> {
    keep: &'s Keep,
    /// `None` when the clock says nothing can be that old.
    before: Option<SystemTime>,
    /// Only counts.
    is_dry: bool,
    swept: Swept,
}

impl Sweep<'_> {
    /// Whether nothing is left in `folder`.
    fn folder(&mut self, folder: &Path) -> io::Result<bool> {
        let mut empty = true;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            // Not followed: what a link leads to is not ours to delete.
            let found = entry.metadata()?;
            if found.is_dir() {
                let kept = self.keep.folders.contains(&path);
                if kept || !self.folder(&path)? {
                    empty = false;
                } else if !self.is_dry {
                    fs::remove_dir(&path)?;
                }
                continue;
            }
            let old = self
                .before
                .is_some_and(|before| found.modified().is_ok_and(|at| at < before));
            if !old || self.keep.has(&path, &found) {
                empty = false;
                continue;
            }
            let gone = if self.is_dry {
                Ok(())
            } else {
                fs::remove_file(&path)
            };
            match gone {
                Ok(()) => {
                    self.swept.files += 1;
                    self.swept.bytes += found.len();
                }
                // Windows does not delete what is open; the next time will do.
                Err(_) => empty = false,
            }
        }
        Ok(empty)
    }
}

/// Puts the file at `from` at `to` as well, in place of what is there,
/// without a second copy of its bytes where the disk can do that.
///
/// A clone is better than a link: a program that writes into its mod does not
/// write into the others'.
pub fn place(from: &Path, to: &Path) -> Result<Placed, Error> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    let part = files::part(to);
    let placed = if files::clone(from, &part).is_ok() {
        Placed::Cloned
    } else if fs::hard_link(from, &part).is_ok() {
        Placed::Linked
    } else {
        fs::copy(from, &part).map_err(|error| {
            let _ = fs::remove_file(&part);
            Error::file(to, error)
        })?;
        Placed::Copied
    };
    let named = files::rename(&part, to).map_err(|error| Error::file(to, error));
    // Renaming one name of a file to its other name does nothing at all.
    let _ = fs::remove_file(&part);
    named.map(|()| placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn a_clean_up_leaves_what_is_needed_and_what_is_new() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path());
        let needed = store.asset("aa11");
        let other = store.asset("aa22");
        let alone = store.file("bb33");
        let java = store.runtimes().join("jre-21/bin/java");
        let gone = store.runtimes().join("jre-17/bin/java");
        let all = [&needed, &other, &alone, &java, &gone];
        for path in all {
            write(path, "12345");
        }
        let part = store.file("cc55");
        write(&PathBuf::from(format!("{}.part", part.display())), "123");
        let mut keep = Keep::default();
        keep.file(&part);
        keep.file(&needed);
        keep.folder(store.runtimes().join("jre-21"));
        let hour = Duration::from_secs(3600);
        assert_eq!(store.sweep(&keep, hour).unwrap(), Some(Swept::default()));

        let hold = store.hold().unwrap();
        assert_eq!(store.sweep(&keep, Duration::ZERO).unwrap(), None);
        // To count it nobody has to wait.
        let unneeded = store.unneeded(&keep).unwrap();
        assert_eq!((unneeded.files, unneeded.bytes), (3, 15));
        assert!(alone.is_file());
        drop(hold);
        let swept = store.sweep(&keep, Duration::ZERO).unwrap().unwrap();
        assert_eq!((swept.files, swept.bytes), (3, 15));
        assert!(needed.is_file() && java.is_file());
        assert!(part.with_extension("part").is_file());
        // Folders go with the last file in them.
        assert!(!alone.parent().unwrap().exists());
        assert!(!store.runtimes().join("jre-17").exists());
    }

    #[test]
    fn a_placed_file_can_be_replaced_without_touching_the_store() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("store"));
        let kept = store.file("cc44");
        write(&kept, "a mod");
        let mods = folder.path().join("game/mods/a.jar");
        write(&mods, "an older mod");
        place(&kept, &mods).unwrap();
        assert_eq!(fs::read_to_string(&mods).unwrap(), "a mod");
        // Once more, onto itself.
        place(&kept, &mods).unwrap();
        files::write(&mods, b"translated").unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), "a mod");
        let names: Vec<_> = fs::read_dir(mods.parent().unwrap()).unwrap().collect();
        assert_eq!(names.len(), 1);
    }
}
