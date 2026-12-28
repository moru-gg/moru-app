//! The Javas moru has got itself, for a person who looks at them: which there
//! are, one more, or one less.

use std::fs;
use std::path::Path;

use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::java::{Java, Record, Wanted};
use crate::javas::look;
use crate::progress::{Amount, Lot, Tell, Together};
use crate::store::{Keep, Store};
use crate::version::{JavaVersion, compare};
use crate::{CancellationToken, Launcher};

/// What Mojang calls the Java of each number.
const NAMES: [(u32, &str); 5] = [
    (8, "jre-legacy"),
    (16, "java-runtime-alpha"),
    (17, "java-runtime-gamma"),
    (21, "java-runtime-delta"),
    (25, "java-runtime-epsilon"),
];

/// A Java in the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub java: Java,
    pub bytes: u64,
}

fn records(store: &Store) -> Vec<Record> {
    let all = fs::read_dir(store.runtimes()).into_iter().flatten();
    let all = all.flatten().map(|entry| entry.path());
    all.filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .filter_map(|path| files::read_json::<Record>(&path).ok())
        .filter(|record| Java::at(store, record).program.is_file())
        .collect()
}

/// A newer one with the same number takes over what was asked for.
pub(crate) fn renew(store: &Store, java: &Java) -> Result<(), Error> {
    let (new, old): (Vec<_>, Vec<_>) = records(store)
        .into_iter()
        .filter(|record| record.major == java.major)
        .partition(|record| Java::at(store, record).program == java.program);
    let was_asked_for = old.iter().any(|record| record.is_asked_for);
    let old = old.into_iter().filter(|record| record.is_asked_for);
    let changes = new.into_iter().filter(|_| was_asked_for).chain(old);
    changes.into_iter().try_for_each(|mut record| {
        record.is_asked_for = Java::at(store, &record).program == java.program;
        files::write_json(&record.path(store), &record)
    })
}

/// Notes those that somebody got here himself, or that a pack or all packs
/// are to use, whatever else needs them.
pub(crate) fn keep(store: &Store, chosen: &[impl AsRef<Path>], keep: &mut Keep) {
    for record in records(store) {
        let folder = record.folder(store);
        let is_chosen = chosen.iter().any(|java| java.as_ref().starts_with(&folder));
        if record.is_asked_for || is_chosen {
            keep.file(record.path(store));
            keep.folder(folder);
        }
    }
}

impl Launcher {
    /// The newest first.
    pub async fn runtimes(&self) -> Vec<Runtime> {
        let store = self.0.store.clone();
        let found = worker(move || {
            let mut all = records(&store);
            all.sort_by(|left, right| compare(&right.version, &left.version));
            let weigh = |record: &Record| {
                let folder = record.folder(&store);
                let files = files::all_in(&folder).into_iter();
                let sizes = files.filter_map(|name| Some(folder.join(name).metadata().ok()?.len()));
                (Java::at(&store, record), sizes.sum())
            };
            all.iter().map(weigh).collect::<Vec<_>>()
        });
        let mut all = Vec::new();
        for (java, bytes) in found.await {
            // It says of itself who made it, and its version as people know it.
            let java = look(&java.program).await.unwrap_or(java);
            all.push(Runtime { java, bytes });
        }
        all
    }

    /// Has the newest Java with this number in the store. It stays there when
    /// no pack needs it.
    pub async fn get_java(
        &self,
        major: u32,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Java, Error> {
        let _hold = self.0.store.hold()?;
        let name = NAMES.iter().find(|(known, _)| *known == major);
        let need = JavaVersion {
            component: name.map_or("", |(_, name)| name).to_owned(),
            major_version: major,
        };
        let platform = &self.0.platform;
        let java = match self.newest_java(&need, platform, cancel).await? {
            Wanted::Here(java) => java,
            Wanted::Coming(coming) => {
                let together = Together::new(tell);
                let batch = together.batch(Lot::Java, Amount::default());
                let files = coming.files.clone();
                self.0.downloads.get(files, &batch, cancel).await?;
                coming.finish(&self.0.store).await?
            }
        };
        let (store, program) = (self.0.store.clone(), java.program.clone());
        worker(move || {
            let mut all = records(&store).into_iter();
            let Some(mut record) = all.find(|record| Java::at(&store, record).program == program)
            else {
                return Ok(());
            };
            record.is_asked_for = true;
            files::write_json(&record.path(&store), &record)
        })
        .await?;
        Ok(java)
    }

    /// Deletes one of moru's own. The next start that needs it gets it again.
    pub async fn remove_java(&self, program: &Path) -> Result<(), Error> {
        for pack in self.instances().await?.all {
            if self.running(&pack).await?.is_some() {
                let folder = self.game_folder(&pack);
                return Err(Error::Running { folder });
            }
        }
        let (store, program) = (self.0.store.clone(), program.to_owned());
        worker(move || {
            // Something is on its way, which may be this one.
            let Some(_alone) = store.alone()? else {
                return Err(Error::Coming);
            };
            let mut all = records(&store).into_iter();
            let is_it = |record: &Record| program.starts_with(record.folder(&store));
            let Some(record) = all.find(is_it) else {
                return Ok(());
            };
            // First what says that it is whole.
            for path in [record.path(&store), record.folder(&store)] {
                files::remove(&path).map_err(|error| Error::file(path, error))?;
            }
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::game::{open, world_with};

    #[tokio::test]
    async fn a_java_comes_when_it_is_asked_for_and_stays_until_it_is_removed() {
        let world = open(world_with(crate::fake::game::JAVA, |_, _| {})).await;
        let (launcher, cancel) = (&world.launcher, CancellationToken::new());
        assert!(launcher.runtimes().await.is_empty());
        let java = launcher.get_java(21, &|_| {}, &cancel).await.unwrap();
        assert_eq!(java.major, 21);
        let all = launcher.runtimes().await;
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].java.program, java.program);
        assert!(all[0].bytes > 0);

        // No pack needs it, and it is not swept away for that.
        launcher.free_up().await.unwrap();
        assert!(java.program.is_file());
        launcher.remove_java(&java.program).await.unwrap();
        assert!(launcher.runtimes().await.is_empty());
        assert!(crate::files::all_in(&launcher.store().runtimes()).is_empty());
    }
}
