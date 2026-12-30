//! The folder with all packs goes elsewhere, to another disk as well.
//!
//! The old place keeps a note of the new one. So nobody has to be told, and it
//! does not matter when it is cut off: as long as there is no note nothing has
//! changed, and once there is one the next start goes on with it.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::base::{Base, whereabouts};
use crate::error::Error;
use crate::files;
use crate::launcher::Inner;
use crate::microsoft::ACCOUNTS;
use crate::progress::{Stage, Tell, aloud};
use crate::shortcut::PICTURES;
use crate::store::{Store, place};
use crate::{CancellationToken, Launcher};

/// In the folder that moru is told of.
const NOTE: &str = "moved.json";
/// In a folder with other things in it moru gets one of its own.
const OWN: &str = "moru";
/// What the first folder keeps whatever happens.
const STAYS: [&str; 7] = [
    NOTE,
    PICTURES,
    ACCOUNTS,
    // The program reads its own settings before it asks for the packs, and a
    // second one finds the first by the others.
    "settings.json",
    "running.lock",
    "running.port",
    "asking.lock",
];
/// As often as anybody can see it.
const STEPS: u64 = 500;

#[derive(Debug, Deserialize, Serialize)]
struct Moved {
    to: PathBuf,
    from: PathBuf,
    /// What may still lie in `from`.
    left: Vec<String>,
}

/// Where the packs are whose folder was `first` at first.
pub(crate) fn follow(first: PathBuf) -> Result<PathBuf, Error> {
    let Some(moved) = Moved::read(&first)? else {
        return Ok(first);
    };
    if !moved.to.is_dir() {
        // Its disk is not there.
        return Err(Error::file(moved.to, io::ErrorKind::NotFound.into()));
    }
    moved.go_on()?;
    Ok(moved.to)
}

/// Deletes what is still in the old place.
pub(crate) fn clear(first: &Path) -> Result<(), Error> {
    match Moved::read(first)? {
        Some(moved) if !moved.left.is_empty() => moved.clear(first),
        _ => Ok(()),
    }
}

impl Moved {
    fn read(first: &Path) -> Result<Option<Self>, Error> {
        let note = first.join(NOTE);
        if note.is_file() {
            files::read_json(&note).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Brings what is not in the new place yet. That is quick: whatever comes
    /// from another disk was there before the note was.
    fn go_on(&self) -> Result<(), Error> {
        carry_over(&self.left, &self.from, &self.to)
    }

    fn clear(mut self, first: &Path) -> Result<(), Error> {
        for name in std::mem::take(&mut self.left) {
            if self.to.join(&name).exists() {
                let old = self.from.join(name);
                files::remove(&old).map_err(|error| Error::file(old, error))?;
            }
        }
        if self.from != first {
            // Unless there is something in it that is not moru's.
            let _ = fs::remove_dir(&self.from);
        }
        let note = first.join(NOTE);
        if self.to == first {
            files::remove(&note).map_err(|error| Error::file(note, error))
        } else {
            files::write_json(&note, &self)
        }
    }
}

fn carry_over(names: &[String], from: &Path, to: &Path) -> Result<(), Error> {
    names.iter().try_for_each(|name| {
        let (from, to) = (from.join(name), to.join(name));
        if to.exists() || !from.exists() {
            return Ok(());
        }
        files::rename(&from, &to).map_err(|error| Error::file(from, error))
    })
}

impl Launcher {
    /// Where the packs are now whose folder was `first` at first. That there is
    /// nothing any more is for [`Launcher::new`] to say.
    pub fn moved_from(first: &Path) -> PathBuf {
        let moved = Moved::read(first).ok().flatten();
        moved.map_or_else(|| first.to_owned(), |moved| moved.to)
    }

    /// Moves everything into `to`, or into a folder of its own in there when
    /// `to` is not empty. The launcher that comes back has the new place, and
    /// so has every one that is told of the old; this one and what it gave out
    /// are of no use any more. Whom packs were handed over to has to hear of
    /// it: [`Launcher::hand_over_again`].
    pub async fn move_to(
        &self,
        to: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Self, Error> {
        self.move_as(to, None, tell, cancel).await
    }

    /// `is_near` when it is known whether both are on one disk.
    async fn move_as(
        &self,
        to: &Path,
        is_near: Option<bool>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Self, Error> {
        let (first, from) = (self.0.first.clone(), self.0.root.clone());
        let to = files::absolute(to)?;
        if to == from {
            return Ok(self.clone());
        }
        for pack in self.instances().await?.all {
            if self.running(&pack).await?.is_some() {
                let folder = self.game_folder(&pack);
                return Err(Error::Running { folder });
            }
        }
        let stop = cancel.clone();
        let root = aloud(tell, move |told| {
            let to = room_in(&to, &from, &first)?;
            let done = move_all(&first, from, to.clone(), is_near, told, &stop);
            if done.is_err() {
                let _ = fs::remove_dir(&to);
            }
            done
        })
        .await?;
        Ok(self.at(root))
    }

    /// The same launcher with everything in another folder.
    fn at(&self, root: PathBuf) -> Self {
        let inner = &self.0;
        let there = |path: &PathBuf| match path.strip_prefix(&inner.root) {
            Ok(rest) => root.join(rest),
            Err(_) => path.clone(),
        };
        let mut mangchi = inner.mangchi.clone();
        if let Some(mangchi) = &mut mangchi {
            mangchi.files = mangchi.files.as_ref().map(there);
            mangchi.fonts = mangchi.fonts.as_ref().map(there);
        }
        Self(Arc::new(Inner {
            first: inner.first.clone(),
            mangchi,
            store: Store::new(root.join("store")),
            downloads: inner.downloads.clone(),
            platform: inner.platform.clone(),
            sites: inner.sites.clone(),
            curseforge: Default::default(),
            scans: inner.scans.as_ref().map(there),
            defaults: RwLock::new(self.defaults()),
            secrets: inner.secrets.clone(),
            asks_windows: inner.asks_windows,
            building: tokio::sync::Mutex::new(()),
            counting: tokio::sync::Mutex::new(()),
            root,
        }))
    }
}

/// `to`, or a folder in it, whichever is empty.
fn room_in(to: &Path, from: &Path, first: &Path) -> Result<PathBuf, Error> {
    let is_empty = |folder: &Path| -> Result<bool, Error> {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
        let mut all = fs::read_dir(folder).map_err(|error| Error::file(folder, error))?;
        // On the way back there is what has stayed.
        let stays =
            |name: &std::ffi::OsStr| folder == first && STAYS.iter().any(|one| name == *one);
        Ok(all.all(|entry| entry.is_ok_and(|entry| stays(&entry.file_name()))))
    };
    let own = to.join(OWN);
    let to = if is_empty(to)? {
        to.to_owned()
    } else if is_empty(&own)? {
        own
    } else {
        return Err(Error::file(own, io::ErrorKind::DirectoryNotEmpty.into()));
    };
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|error| Error::file(path, error))
    };
    if real(&to)?.starts_with(real(from)?) {
        let _ = fs::remove_dir(&to);
        return Err(Error::file(to, io::ErrorKind::InvalidInput.into()));
    }
    Ok(to)
}

fn move_all(
    first: &Path,
    from: PathBuf,
    to: PathBuf,
    is_near: Option<bool>,
    told: &(dyn Fn(Stage) + Sync),
    stop: &CancellationToken,
) -> Result<PathBuf, Error> {
    let alone = match Store::new(from.join("store")).alone() {
        // Something is still on its way into the old place.
        Ok(None) => return Err(Error::Coming),
        Ok(alone) => alone,
        // Some network drives know no locks.
        Err(_) => None,
    };
    let entries = fs::read_dir(&from).map_err(|error| Error::file(&from, error))?;
    let names = entries.flatten().map(|entry| entry.file_name());
    let left: Vec<String> = names
        .filter(|name| from != first || STAYS.iter().all(|stays| name != stays))
        .filter_map(|name| name.into_string().ok())
        .collect();
    let is_near = match is_near {
        Some(is_near) => is_near,
        None => are_on_one_disk(&from, &to)?,
    };
    let moved = Moved { to, from, left };
    if !is_near && let Err(error) = copy_all(&moved, told, stop) {
        for name in &moved.left {
            let _ = files::remove(&moved.to.join(name));
        }
        return Err(error);
    }
    // Windows moves no folder in which a file is open.
    drop(alone);
    let note = first.join(NOTE);
    let before = fs::read(&note).ok();
    files::write_json(&note, &moved)?;
    if let Err(error) = moved.go_on() {
        // Another program has something of it open.
        carry_over(&moved.left, &moved.to, &moved.from)?;
        match before {
            Some(before) => files::write(&note, &before)?,
            None => files::remove(&note).map_err(|error| Error::file(note, error))?,
        }
        return Err(error);
    }
    let to = moved.to.clone();
    // What cannot be deleted now is the next time.
    let _ = moved.clear(first);
    Ok(to)
}

fn are_on_one_disk(from: &Path, to: &Path) -> Result<bool, Error> {
    let name = format!(".moru-{}", std::process::id());
    let (here, there) = (from.join(&name), to.join(&name));
    fs::write(&here, b"").map_err(|error| Error::file(&here, error))?;
    let moved = fs::rename(&here, &there);
    let _ = fs::remove_file(if moved.is_ok() { &there } else { &here });
    match moved {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => Ok(false),
        Err(error) => Err(Error::file(there, error)),
    }
}

/// By their way from the folder on.
#[derive(Default)]
pub(crate) struct Found {
    folders: Vec<PathBuf>,
    pub files: Vec<(PathBuf, u64)>,
    links: Vec<PathBuf>,
}

impl Found {
    pub fn look(&mut self, root: &Path, name: PathBuf) -> Result<(), Error> {
        let path = root.join(&name);
        let failed = |error| Error::file(&path, error);
        let about = path.symlink_metadata().map_err(failed)?;
        if about.is_symlink() {
            self.links.push(name);
        } else if about.is_dir() {
            for entry in fs::read_dir(&path).map_err(failed)? {
                self.look(root, name.join(entry.map_err(failed)?.file_name()))?;
            }
            self.folders.push(name);
        } else {
            self.files.push((name, about.len()));
        }
        Ok(())
    }
}

/// Returns when all of it is safe on the other disk.
fn copy_all(
    moved: &Moved,
    told: &(dyn Fn(Stage) + Sync),
    stop: &CancellationToken,
) -> Result<(), Error> {
    let (from, to) = (&moved.from, &moved.to);
    let mut found = Found::default();
    for name in &moved.left {
        found.look(from, name.into())?;
    }
    let (old, new) = (Store::new(from.join("store")), Store::new(to.join("store")));
    // Held just now, and Windows lets nobody read that.
    found
        .files
        .retain(|(file, _)| !file.ends_with("store/lock"));
    // Files of packs that take no room besides the store's stay like that.
    let shared = if can_share(to) {
        shared(from, &old)
    } else {
        HashMap::new()
    };
    let (again, own): (Vec<_>, Vec<_>) = found
        .files
        .into_iter()
        .partition(|(file, _)| shared.contains_key(file));
    let of = own.iter().map(|(_, size)| size).sum();
    let free = fs4::available_space(to).map_err(|error| Error::file(to, error))?;
    if of > free {
        return Err(Error::DiskFull {
            folder: to.clone(),
            need: Some(of),
            free,
        });
    }
    let make = |folder: &PathBuf| {
        let folder = to.join(folder);
        fs::create_dir_all(&folder).map_err(|error| Error::file(folder, error))
    };
    found.folders.iter().try_for_each(make)?;
    let (done, step) = (AtomicU64::new(0), of / STEPS + 1);
    own.par_iter().try_for_each(|(file, size)| {
        if stop.is_cancelled() {
            return Err(Error::Cancelled);
        }
        files::copy_with_time(&from.join(file), &to.join(file))?;
        let before = done.fetch_add(*size, Relaxed);
        let bytes = before + size;
        if bytes / step != before / step {
            told(Stage::Moving { bytes, of });
        }
        Ok(())
    })?;
    again.par_iter().try_for_each(|(file, _)| {
        let here = to.join(file);
        place(&new.file(&shared[file]), &here)?;
        files::same_time(&from.join(file), &here)
    })?;
    found.links.iter().try_for_each(|link| {
        let (old, new) = (from.join(link), to.join(link));
        let target = fs::read_link(&old).map_err(|error| Error::file(&old, error))?;
        let target = match target.strip_prefix(from) {
            Ok(rest) => to.join(rest),
            Err(_) => target,
        };
        relink(&old, &target, &new)
    })?;
    // The store can be got once more, worlds cannot.
    let is_dear = |file: &&(PathBuf, u64)| !file.0.starts_with("store");
    own.par_iter()
        .filter(is_dear)
        .try_for_each(|(file, _)| to_disk(&to.join(file)))
}

/// Which files of packs are in the store as well, by their SHA-1 there.
pub(crate) fn shared(root: &Path, store: &Store) -> HashMap<PathBuf, String> {
    let homes = fs::read_dir(root.join("i")).into_iter().flatten().flatten();
    let folders: Vec<_> = homes
        .map(|home| home.path())
        .flat_map(|home| [(home.join("before"), "gone"), (home, "game")])
        .collect();
    let of_one = |(home, folder): (PathBuf, &str)| {
        let base = Base::read(&home).unwrap_or_default();
        let folder = home.join(folder);
        let names = base.pieces.keys().chain(base.added.keys());
        let all = names.filter_map(|name| {
            let sha1 = base.as_noted(&folder, name)?;
            let (path, _) = whereabouts(&folder, name)?;
            let is_there = store.file(&sha1).is_file();
            is_there.then_some((path.strip_prefix(root).ok()?.to_owned(), sha1))
        });
        all.collect::<Vec<_>>()
    };
    folders.into_par_iter().flat_map_iter(of_one).collect()
}

/// Whether two files can be one on that disk.
pub(crate) fn can_share(folder: &Path) -> bool {
    let one = folder.join(format!(".moru-{}", std::process::id()));
    let other = one.with_extension("too");
    let can = fs::write(&one, b"moru").is_ok()
        && (files::clone(&one, &other).is_ok() || fs::hard_link(&one, &other).is_ok());
    let _ = (fs::remove_file(&one), fs::remove_file(&other));
    can
}

#[cfg(unix)]
fn relink(_: &Path, target: &Path, new: &Path) -> Result<(), Error> {
    std::os::unix::fs::symlink(target, new).map_err(|error| Error::file(new, error))
}

/// Not everybody may make links there. Who may not has what it leads to.
#[cfg(windows)]
fn relink(old: &Path, target: &Path, new: &Path) -> Result<(), Error> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let is_folder = old.is_dir();
    let linked = if is_folder {
        symlink_dir(target, new)
    } else {
        symlink_file(target, new)
    };
    match linked {
        Ok(()) => Ok(()),
        Err(_) if is_folder => files::copy_folder(old, new, &|_| true),
        Err(_) => files::copy_with_time(old, new),
    }
}

fn to_disk(path: &Path) -> Result<(), Error> {
    // Windows wants the right to write for this. What may only be read is
    // left to the system.
    let Ok(file) = fs::OpenOptions::new().read(true).write(true).open(path) else {
        return Ok(());
    };
    file.sync_all().map_err(|error| Error::file(path, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Not in any folder of moru's.
    const OWN_FILE: &str = if cfg!(windows) {
        "C:/elsewhere/own.json"
    } else {
        "/elsewhere/own.json"
    };
    use crate::Config;
    use crate::instance::Instance;
    use crate::setup::Version;

    async fn pack(root: &Path) -> (Launcher, Instance) {
        let launcher = Launcher::new(Config::new(root, "test")).unwrap();
        let mut pack = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        pack.translations = vec![root.join("words/ab.json.gz"), OWN_FILE.into()];
        launcher.save(&pack).await.unwrap();
        let game = launcher.game_folder(&pack);
        files::write(&game.join("saves/World/level.dat"), b"a world").unwrap();
        fs::create_dir_all(game.join("empty")).unwrap();
        files::write(&launcher.store().file("ab12"), b"a mod").unwrap();
        (launcher, pack)
    }

    async fn is_whole(launcher: &Launcher, id: &str) {
        let pack = launcher.instance(id).await.unwrap();
        let game = launcher.game_folder(&pack);
        assert!(game.starts_with(launcher.root()));
        let world = files::read(&game.join("saves/World/level.dat")).unwrap();
        assert_eq!(world, b"a world");
        assert!(game.join("empty").is_dir());
        assert_eq!(
            pack.translations,
            [launcher.root().join("words/ab.json.gz"), OWN_FILE.into()]
        );
        let stored = files::read(&launcher.store().file("ab12")).unwrap();
        assert_eq!(stored, b"a mod");
    }

    #[tokio::test]
    async fn the_packs_go_elsewhere_and_are_found_from_the_old_place() {
        for is_near in [true, false] {
            let folder = tempfile::tempdir().unwrap();
            let (first, second) = (folder.path().join("first"), folder.path().join("second"));
            let (launcher, pack) = pack(&first).await;
            let cancel = CancellationToken::new();
            let move_to = |launcher: Launcher, to: PathBuf| {
                let cancel = cancel.clone();
                async move { launcher.move_as(&to, Some(is_near), &|_| {}, &cancel).await }
            };
            let there = move_to(launcher.clone(), second.clone()).await.unwrap();
            assert_eq!(there.root(), second);
            is_whole(&there, &pack.id).await;
            assert_eq!(files::all_in(&first), [NOTE]);
            // Whoever is told of the first folder comes to the second.
            let again = Launcher::new(Config::new(&first, "test")).unwrap();
            assert_eq!(again.root(), second);
            is_whole(&again, &pack.id).await;

            // On into one that has something else in it.
            let third = folder.path().join("third");
            files::write(&third.join("photo.png"), b"mine").unwrap();
            let there = move_to(again, third.clone()).await.unwrap();
            assert_eq!(there.root(), third.join(OWN));
            is_whole(&there, &pack.id).await;
            assert!(!second.exists());
            let again = Launcher::new(Config::new(&first, "test")).unwrap();
            assert_eq!(again.root(), third.join(OWN));

            // And back where they came from, as if nothing had been.
            let back = move_to(again, first.clone()).await.unwrap();
            assert_eq!(back.root(), first);
            is_whole(&back, &pack.id).await;
            assert!(!first.join(NOTE).exists());
            assert_eq!(files::all_in(&third), ["photo.png"]);
        }
    }

    #[tokio::test]
    async fn what_was_cut_off_goes_on_the_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let (first, second) = (folder.path().join("first"), folder.path().join("second"));
        let (launcher, pack) = pack(&first).await;
        let cancel = CancellationToken::new();
        // Only the note and the first of the folders got through.
        let left = vec!["i".to_owned(), "store".to_owned()];
        fs::create_dir_all(&second).unwrap();
        fs::rename(first.join("i"), second.join("i")).unwrap();
        let moved = Moved {
            to: second.clone(),
            from: first.clone(),
            left,
        };
        files::write_json(&first.join(NOTE), &moved).unwrap();
        drop(launcher);
        let launcher = Launcher::new(Config::new(&first, "test")).unwrap();
        is_whole(&launcher, &pack.id).await;
        launcher.tend(&|_| {}, &cancel).await.unwrap();
        assert!(Moved::read(&first).unwrap().unwrap().left.is_empty());

        // The disk with the packs is not there: better none than new ones.
        fs::rename(&second, folder.path().join("unplugged")).unwrap();
        let error = Launcher::new(Config::new(&first, "test")).err().unwrap();
        assert_eq!(error.code(), "file");
    }

    #[tokio::test]
    async fn nothing_moves_into_itself_or_while_something_comes() {
        let folder = tempfile::tempdir().unwrap();
        let first = folder.path().join("first");
        let (launcher, pack) = pack(&first).await;
        let cancel = CancellationToken::new();
        let inside = first.join("deeper");
        let moved = launcher.move_to(&inside, &|_| {}, &cancel).await;
        assert_eq!(moved.err().unwrap().code(), "file");
        assert!(!inside.exists());

        let hold = launcher.store().hold().unwrap();
        let second = folder.path().join("second");
        let moved = launcher.move_to(&second, &|_| {}, &cancel).await;
        assert_eq!(moved.err().unwrap().code(), "coming");
        drop(hold);
        cancel.cancel();
        let moved = launcher
            .move_as(&second, Some(false), &|_| {}, &cancel)
            .await;
        assert_eq!(moved.err().unwrap().code(), "cancelled");
        assert!(!second.exists());
        is_whole(&launcher, &pack.id).await;
    }
}
