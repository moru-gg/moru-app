//! What a person removed: out of the way at once, and to be had back for a
//! while. Worlds lie here that are nowhere else, so only time takes them, or
//! somebody who was asked.

use std::cmp::Reverse;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::Launcher;
use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::{GAME, Instance, RECORD};
use crate::store::Swept;
use crate::time::now;
use crate::worlds::{self, SAVES};

const NOTE: &str = "note.json";
const THING: &str = "thing";

/// A pack, a world or a file that is in the trash.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Removed {
    /// The name of its folder in the trash: when it was removed, and of which
    /// pack.
    id: String,
    /// What the person called it.
    pub name: String,
    /// Where it was. The folder with the packs may have been moved since.
    pub from: PathBuf,
    /// In milliseconds since 1970.
    pub at: u64,
}

impl Removed {
    fn pack(&self) -> &str {
        self.id.split_once('-').map_or("", |(_, pack)| pack)
    }
}

/// Something in the trash that somebody may want to have back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thrown {
    pub removed: Removed,
    /// The id of the pack it is, or was in.
    pub pack: String,
    pub what: Thing,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Pack {
        worlds: usize,
    },
    World,
    /// A mod, or a pack of pictures, shaders or data.
    Content,
}

impl Launcher {
    fn trash(&self) -> PathBuf {
        self.0.root.join("trash")
    }

    /// Moves something of a pack into the trash.
    pub(crate) async fn throw_away(
        &self,
        of: &Instance,
        thing: &Path,
        name: &str,
    ) -> Result<Removed, Error> {
        let (launcher, of) = (self.clone(), of.clone());
        let (thing, name) = (thing.to_owned(), name.to_owned());
        worker(move || launcher.throw_now(&of, &thing, &name)).await
    }

    /// The same for who is on a thread of his own.
    pub(crate) fn throw_now(
        &self,
        of: &Instance,
        thing: &Path,
        name: &str,
    ) -> Result<Removed, Error> {
        let removed = Removed {
            id: String::new(),
            name: name.to_owned(),
            from: files::absolute(thing)?,
            at: now(),
        };
        throw(&self.trash(), &of.id, removed)
    }

    /// Puts something from the trash back where it was.
    pub async fn bring_back(&self, removed: &Removed) -> Result<(), Error> {
        let (launcher, removed) = (self.clone(), removed.clone());
        worker(move || launcher.bring_back_now(&removed)).await
    }

    pub(crate) fn bring_back_now(&self, removed: &Removed) -> Result<(), Error> {
        let folder = self.trash().join(files::single(&removed.id)?);
        let mut to = self.way_back(removed);
        if to.symlink_metadata().is_ok() {
            // Two worlds may have one name, and two mods may not.
            let saves = to.parent().filter(|folder| folder.ends_with(SAVES));
            let name = to.file_name().and_then(|name| name.to_str());
            let Some((saves, name)) = saves.zip(name) else {
                return Err(Error::file(to, ErrorKind::AlreadyExists.into()));
            };
            to = saves.join(worlds::free_name(saves, name));
        }
        let home = self.packs().join(removed.pack());
        // Without its pack nobody would find it.
        if to != home && to.starts_with(&home) && !home.is_dir() {
            return Err(Error::file(home, ErrorKind::NotFound.into()));
        }
        files::move_to(&folder.join(THING), &to)?;
        let _ = files::remove(&folder);
        Ok(())
    }

    /// Where it goes back to: what was in the folder with the packs goes to
    /// where that is now.
    fn way_back(&self, removed: &Removed) -> PathBuf {
        let home = Path::new("i").join(removed.pack());
        let mut folders = removed.from.ancestors();
        let Some(old) = folders.find(|folder| folder.ends_with(&home)) else {
            return removed.from.clone();
        };
        let inside = removed.from.components().skip(old.components().count());
        let home = self.packs().join(removed.pack());
        home.components().chain(inside).collect()
    }

    /// What can be had back, and what was removed last comes first. A pack of
    /// another launcher is not among it: there it still is.
    pub async fn thrown(&self) -> Result<Vec<Thrown>, Error> {
        let launcher = self.clone();
        worker(move || {
            let folders = folders(&launcher.trash())?.into_par_iter();
            let all = folders.filter_map(|folder| launcher.thrown_in(&folder));
            let mut all: Vec<Thrown> = all.collect();
            all.sort_by_key(|one| Reverse(one.removed.at));
            Ok(all)
        })
        .await
    }

    fn thrown_in(&self, folder: &Path) -> Option<Thrown> {
        let removed: Removed = files::read_json(&folder.join(NOTE)).ok()?;
        let thing = folder.join(THING);
        let to = self.way_back(&removed);
        let what = if to.parent()? == self.packs() {
            let record = files::read_json::<Instance>(&thing.join(RECORD));
            if record.is_ok_and(|record| record.place.is_some()) {
                return None;
            }
            Thing::Pack {
                worlds: worlds::names(&thing.join(GAME)).len(),
            }
        } else if to.parent()?.ends_with(SAVES) {
            Thing::World
        } else {
            Thing::Content
        };
        Some(Thrown {
            pack: removed.pack().to_owned(),
            what,
            bytes: weigh(&thing).bytes,
            removed,
        })
    }

    /// Deletes everything in the trash for good. Nobody calls this without
    /// having asked: worlds go that nothing brings back.
    pub async fn empty_trash(&self) -> Result<Swept, Error> {
        let swept = self.forget(Duration::ZERO).await?;
        // What the store kept only because it was in here, too.
        self.free_up().await?;
        Ok(swept)
    }

    /// Deletes what has been in the trash for longer than `age`.
    pub(crate) async fn forget(&self, age: Duration) -> Result<Swept, Error> {
        let trash = self.trash();
        worker(move || {
            let mut swept = Swept::default();
            let until = now().saturating_sub(age.as_millis() as u64);
            for folder in folders(&trash)? {
                // By its name: a note that cannot be read says nothing about
                // what lies beside it.
                if thrown_at(&folder).is_some_and(|at| at <= until) {
                    let weight = weigh(&folder);
                    files::remove(&folder).map_err(|error| Error::file(folder, error))?;
                    swept = swept + weight;
                }
            }
            Ok(swept)
        })
        .await
    }

    /// Deletes one for good. What does not go now goes with time.
    pub(crate) async fn let_go(&self, removed: Removed) {
        let folder = self.trash().join(removed.id);
        let _ = worker(move || files::remove(&folder)).await;
    }

    /// Every file in the trash.
    pub(crate) async fn in_trash(&self) -> Vec<Metadata> {
        let trash = self.trash();
        worker(move || all_in(&trash)).await
    }
}

fn folders(trash: &Path) -> Result<Vec<PathBuf>, Error> {
    match fs::read_dir(trash) {
        Ok(entries) => Ok(entries.flatten().map(|entry| entry.path()).collect()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::file(trash, error)),
    }
}

fn thrown_at(folder: &Path) -> Option<u64> {
    let (at, _) = folder.file_name()?.to_str()?.split_once('-')?;
    at.parse().ok()
}

fn all_in(folder: &Path) -> Vec<Metadata> {
    let all = files::all_in(folder).into_par_iter();
    all.filter_map(|name| folder.join(name).metadata().ok())
        .collect()
}

fn weigh(folder: &Path) -> Swept {
    let all = all_in(folder);
    Swept {
        files: all.len() as u32,
        bytes: all.iter().map(Metadata::len).sum(),
    }
}

fn throw(trash: &Path, of: &str, mut removed: Removed) -> Result<Removed, Error> {
    fs::create_dir_all(trash).map_err(|error| Error::file(trash, error))?;
    // Two things of a pack may go in the same moment.
    let mut ids = (removed.at..).map(|at| format!("{at}-{of}"));
    let folder = loop {
        let id = ids.next().expect("time goes on");
        let folder = trash.join(&id);
        match fs::create_dir(&folder) {
            Ok(()) => {
                removed.id = id;
                break folder;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(Error::file(folder, error)),
        }
    };
    let thing = folder.join(THING);
    let done = files::write_json(&folder.join(NOTE), &removed)
        .and_then(|()| files::move_to(&removed.from, &thing));
    if let Err(error) = done {
        // Once it is here it is whole, and what is left of it where it was
        // may not be.
        if thing.symlink_metadata().is_err() {
            let _ = files::remove(&folder);
        }
        return Err(error);
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::Version;
    use crate::{CancellationToken, Config, Launcher};

    fn open(root: &Path) -> Launcher {
        Launcher::new(Config::new(root, "test")).unwrap()
    }

    async fn pack(launcher: &Launcher, worlds: &[&str]) -> Instance {
        let pack = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        launcher.save(&pack).await.unwrap();
        for world in worlds {
            let level = format!("saves/{world}/level.dat");
            files::write(&launcher.game_folder(&pack).join(level), b"mine").unwrap();
        }
        pack
    }

    #[tokio::test]
    async fn what_was_thrown_away_comes_back_unless_its_place_is_taken() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = open(&folder.path().join("moru"));
        let pack = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        let jar = folder.path().join("mods/a.jar");
        files::write(&jar, b"one").unwrap();
        let first = launcher.throw_away(&pack, &jar, "A").await.unwrap();
        files::write(&jar, b"two").unwrap();
        let error = launcher.bring_back(&first).await.unwrap_err();
        assert_eq!(error.code(), "file");
        let second = launcher.throw_away(&pack, &jar, "A").await.unwrap();
        launcher.bring_back(&first).await.unwrap();
        assert_eq!(files::read(&jar).unwrap(), b"one");

        fs::remove_file(&jar).unwrap();
        // A power cut may leave the note empty.
        let note = launcher.trash().join(&second.id).join(NOTE);
        files::write(&note, b"").unwrap();
        launcher.forget(Duration::from_secs(60)).await.unwrap();
        launcher.bring_back(&second).await.unwrap();
        let third = launcher.throw_away(&pack, &jar, "A").await.unwrap();
        launcher.empty_trash().await.unwrap();
        assert!(launcher.bring_back(&third).await.is_err());
    }

    #[tokio::test]
    async fn worlds_in_the_trash_outlive_whatever_moru_does_by_itself() {
        let folder = tempfile::tempdir().unwrap();
        let (root, cancel) = (folder.path().join("moru"), CancellationToken::new());
        let launcher = open(&root);
        let pack = pack(&launcher, &["Home", "Cave"]).await;
        launcher.remove_world(&pack, "Home").await.unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
        launcher.remove(&pack.id).await.unwrap();
        files::write(&launcher.store().file("ab12"), &[0; 1000]).unwrap();

        // For want of room only that goes which nobody needs.
        let spare = Swept {
            files: 1,
            bytes: 1000,
        };
        assert_eq!(launcher.to_free().await.unwrap(), spare);
        let usage = launcher.usage().await.unwrap();
        assert_eq!(usage.spare, 1000);
        assert!(usage.trash >= 8);
        assert_eq!(launcher.free_up().await.unwrap(), spare);

        // It starts again, tidies up, and moves with all it has.
        let launcher = open(&root);
        launcher.tend(&|_| {}, &cancel).await.unwrap();
        let there = folder.path().join("there");
        let moved = launcher.move_to(&there, &|_| {}, &cancel).await.unwrap();
        moved.tend(&|_| {}, &cancel).await.unwrap();

        let thrown = moved.thrown().await.unwrap();
        let told: Vec<_> = thrown
            .iter()
            .map(|one| (one.removed.name.as_str(), one.what))
            .collect();
        let is = [("Pack", Thing::Pack { worlds: 1 }), ("Home", Thing::World)];
        assert_eq!(told, is);
        assert!(thrown.iter().all(|one| one.pack == pack.id));

        // A world has no place without its pack.
        let error = moved.bring_back(&thrown[1].removed).await.unwrap_err();
        assert_eq!(error.code(), "file");
        moved.bring_back(&thrown[0].removed).await.unwrap();
        let game = moved.game_folder(&moved.instance(&pack.id).await.unwrap());
        assert!(game.starts_with(&there));
        // Meanwhile another one was called the same.
        files::write(&game.join("saves/Home/level.dat"), b"new").unwrap();
        moved.bring_back(&thrown[1].removed).await.unwrap();
        assert_eq!(worlds::names(&game), ["Cave", "Home", "Home (2)"]);
        let level = files::read(&game.join("saves/Home (2)/level.dat")).unwrap();
        assert_eq!(level, b"mine");
        assert!(moved.thrown().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_mod_of_a_pack_in_the_trash_takes_its_room_until_that_is_emptied() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = open(&folder.path().join("moru"));
        let pack = pack(&launcher, &[]).await;
        let kept = launcher.store().file("ab12");
        files::write(&kept, &[0; 1000]).unwrap();
        // One file with two names, as packs have theirs.
        let mods = launcher.game_folder(&pack).join("mods");
        fs::create_dir_all(&mods).unwrap();
        fs::hard_link(&kept, mods.join("a.jar")).unwrap();
        launcher.remove(&pack.id).await.unwrap();
        assert_eq!(launcher.to_free().await.unwrap(), Swept::default());
        launcher.free_up().await.unwrap();
        assert!(kept.is_file());
        assert!(launcher.empty_trash().await.unwrap().bytes >= 1000);
        assert!(!kept.exists());
    }
}
