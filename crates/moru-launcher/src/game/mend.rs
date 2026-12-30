//! What helps against a trouble, as far as moru can do it, and what a pack
//! gets of the computer.

use std::path::{Path, PathBuf};

use crate::catalog::Kind;
use crate::content::switch_file;
use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar::ModInfo;
use crate::java;
use crate::pack::OFF;
use crate::process::computer_mb;
use crate::progress::Tell;
use crate::setup::Version;
use crate::version::compare;
use crate::{CancellationToken, Launcher, MissingMod, Trouble};

use super::{memory, mods};

/// How much memory a pack gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    pub mb: u32,
    /// As its mods need it, not as the person said, for it or for all.
    pub is_auto: bool,
    /// As much as that would be.
    pub enough_mb: u32,
}

/// The memory of this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Computer {
    pub memory_mb: u32,
    /// What a game may take of it and leave enough for the rest.
    pub spare_mb: u32,
}

impl Computer {
    pub async fn here() -> Self {
        let has = worker(computer_mb).await;
        Self {
            memory_mb: u32::try_from(has).unwrap_or(u32::MAX),
            spare_mb: memory::most(has),
        }
    }
}

impl Launcher {
    pub async fn memory(&self, instance: &Instance) -> Memory {
        let (game, said) = (self.game_folder(instance), self.ways(instance).memory_mb);
        let advised = instance.advised_memory_mb;
        let enough = worker(move || memory::enough(mods(&game), advised, computer_mb()));
        let enough_mb = enough.await;
        Memory {
            mb: said.unwrap_or(enough_mb),
            is_auto: said.is_none(),
            enough_mb,
        }
    }

    /// What moru could do about a trouble, before it does it. None when that
    /// is nothing.
    pub async fn remedy(&self, instance: &Instance, trouble: &Trouble) -> Option<Remedy> {
        match trouble {
            Trouble::Memory { had_mb } => {
                let computer = worker(computer_mb).await;
                memory::more(*had_mb, computer).map(|mb| Remedy::Memory { mb })
            }
            Trouble::TooMuchMemory { had_mb } => {
                let computer = worker(computer_mb).await;
                memory::less(*had_mb, computer).map(|mb| Remedy::Memory { mb })
            }
            Trouble::WrongJava { needs } => {
                instance.java.as_ref()?;
                let (launcher, needs) = (self.clone(), *needs);
                let is_here = worker(move || {
                    let inner = &launcher.0;
                    needs.is_some_and(|major| java::is_here(&inner.store, major, &inner.platform))
                });
                Some(Remedy::OwnJava {
                    is_here: is_here.await,
                })
            }
            Trouble::TwiceTheSame { files, .. } => {
                let mods = self.game_folder(instance).join("mods");
                let (files, version) = (files.clone(), instance.version());
                let found = worker(move || newest_first(&mods, &files, &version)).await;
                (found.len() > 1).then(|| Remedy::KeepNewest {
                    file: file_name(&found[0]),
                })
            }
            Trouble::MissingMods(missing) => {
                (!missing.is_empty()).then(|| Remedy::Get(missing.clone()))
            }
            Trouble::BrokenFile { path } => self
                .laid(instance, path)
                .await
                .map(|_| Remedy::GetAgain { path: path.clone() }),
            Trouble::WrongLoader { path, .. } => {
                let path = format!("mods/{}", file_name(path));
                let is_there = self.game_folder(instance).join(&path).is_file();
                is_there.then_some(Remedy::Without { path })
            }
            Trouble::Mod { id } => {
                let mods = self.contents(instance, Kind::Mod).await.ok()?;
                let mut suspects = mods
                    .into_iter()
                    .filter(|one| one.is_on && one.ids.contains(id));
                let suspect = suspects.next()?;
                // Without it others would only miss it.
                let is_free = suspect.needed_by.is_empty();
                is_free.then_some(Remedy::Without { path: suspect.path })
            }
            _ => None,
        }
    }

    /// Does what [`Launcher::remedy`] says, for the next start. Says no when
    /// there is nothing moru could do, or nobody has what is missing.
    pub async fn mend(
        &self,
        id: &str,
        trouble: &Trouble,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let mut instance = self.instance(id).await?;
        let Some(remedy) = self.remedy(&instance, trouble).await else {
            return Ok(false);
        };
        match (remedy, trouble) {
            (Remedy::Memory { mb }, _) => instance.memory_mb = Some(mb),
            (Remedy::OwnJava { .. }, _) => instance.java = None,
            (Remedy::KeepNewest { .. }, Trouble::TwiceTheSame { files, .. }) => {
                let mods = self.game_folder(&instance).join("mods");
                let (files, version) = (files.clone(), instance.version());
                return worker(move || leave_newest(&mods, &files, &version))
                    .await
                    .map(|()| true);
            }
            (Remedy::Get(missing), _) => {
                return self.get_missing(&instance, &missing, tell, cancel).await;
            }
            (Remedy::GetAgain { path }, _) => {
                return self.lay_again(&instance, &path, tell, cancel).await;
            }
            (Remedy::Without { path }, _) => {
                let mods = [path];
                self.keep_worlds(&instance, &mods, tell, cancel).await?;
                let (game, [path]) = (self.game_folder(&instance), mods);
                return worker(move || switch_file(&game, &path, false))
                    .await
                    .map(|()| true);
            }
            _ => return Ok(false),
        }
        self.save(&instance).await?;
        Ok(true)
    }

    /// Mods that are not there at all, and those that are too old for others.
    /// The pack's own come first: with those it was made.
    async fn get_missing(
        &self,
        instance: &Instance,
        missing: &[MissingMod],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let back = self.put_own_back(instance, missing, tell, cancel);
        let (is_back, left) = back.await?;
        let added = self.add_missing(instance, tell, cancel).await?;
        // The person is asked for them when nobody else has anything for it.
        let is_got = self.have_own_got(instance, left, tell, cancel).await?;
        let is_added = is_back || is_got || !added.is_empty();
        let mut old = self.contents(instance, Kind::Mod).await?;
        old.retain(|one| {
            let is_it = |need: &MissingMod| need.has.is_some() && one.ids.contains(&need.id);
            one.is_on && missing.iter().any(is_it)
        });
        if old.is_empty() {
            return Ok(is_added);
        }
        self.look_up(instance, &mut old, cancel).await?;
        let updated = self.update(instance, &old, tell, cancel).await?;
        Ok(is_added || !updated.is_empty())
    }
}

/// What moru can do about a [`Trouble`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// The pack gets so much from now on.
    Memory { mb: u32 },
    /// The Java that goes with the game, instead of the person's own. It may
    /// have to be got first.
    OwnJava { is_here: bool },
    /// Of all files with the same mod only this one stays on.
    KeepNewest { file: String },
    /// These are put back if they are the pack's own, and else looked for
    /// where the mods that need them are from.
    Get(Vec<MissingMod>),
    /// The file is got once more.
    GetAgain { path: PathBuf },
    /// This mod is switched off, by its path from the game folder on.
    Without { path: String },
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Which of `files` are there, the newest version of the mod first.
fn newest_first(mods: &Path, files: &[String], version: &Version) -> Vec<PathBuf> {
    let mut found: Vec<_> = files
        .iter()
        .filter_map(|name| {
            let name = name.rsplit(['/', '\\']).next()?;
            let path = mods.join(name);
            Some((ModInfo::read(&path, version)?.version, path))
        })
        .collect();
    found.sort_by(|left, right| compare(&right.0, &left.0));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Switches off all of `files` but the newest.
fn leave_newest(mods: &Path, files: &[String], version: &Version) -> Result<(), Error> {
    for path in newest_first(mods, files, version).into_iter().skip(1) {
        let mut off = path.clone().into_os_string();
        off.push(OFF);
        files::rename(&path, off.as_ref()).map_err(|error| Error::file(path, error))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    use crate::fake::zipped;

    #[tokio::test]
    async fn what_moru_can_do_is_done_for_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(Config::new(folder.path(), "test")).unwrap();
        let instance = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        launcher.save(&instance).await.unwrap();
        assert!(launcher.memory(&instance).await.is_auto);
        let cancel = CancellationToken::new();

        let mods = launcher.game_folder(&instance).join("mods");
        for version in ["1.9.0", "1.10.0"] {
            let about = format!(r#"{{"id": "a", "version": "{version}"}}"#);
            let jar = zipped(&[("fabric.mod.json", about.as_bytes())]);
            crate::files::write(&mods.join(format!("a-{version}.jar")), &jar).unwrap();
        }
        let twice = Trouble::TwiceTheSame {
            id: "a".to_owned(),
            files: vec!["mods/a-1.9.0.jar".to_owned(), "a-1.10.0.jar".to_owned()],
        };
        let remedy = launcher.remedy(&instance, &twice).await;
        let newest = Remedy::KeepNewest {
            file: "a-1.10.0.jar".to_owned(),
        };
        assert_eq!(remedy, Some(newest));
        assert!(
            launcher
                .mend(&instance.id, &twice, &|_| {}, &cancel)
                .await
                .unwrap()
        );
        let left = crate::files::all_in(&mods);
        assert_eq!(left, ["a-1.10.0.jar", "a-1.9.0.jar.disabled"]);
        assert!(
            !launcher
                .mend(&instance.id, &twice, &|_| {}, &cancel)
                .await
                .unwrap()
        );

        let other = Trouble::WrongLoader {
            path: "mods/a-1.10.0.jar".into(),
            loader: None,
        };
        let suspect = Trouble::Mod { id: "a".to_owned() };
        let without = Remedy::Without {
            path: "mods/a-1.10.0.jar".to_owned(),
        };
        for trouble in [&other, &suspect] {
            let remedy = launcher.remedy(&instance, trouble).await;
            assert_eq!(remedy.as_ref(), Some(&without));
        }
        assert!(
            launcher
                .mend(&instance.id, &suspect, &|_| {}, &cancel)
                .await
                .unwrap()
        );
        let left = crate::files::all_in(&mods);
        assert_eq!(left, ["a-1.10.0.jar.disabled", "a-1.9.0.jar.disabled"]);
        for trouble in [&other, &suspect] {
            assert_eq!(launcher.remedy(&instance, trouble).await, None);
        }

        let wrong = Trouble::WrongJava { needs: Some(21) };
        assert_eq!(launcher.remedy(&instance, &wrong).await, None);
        let mut own = instance.clone();
        own.java = Some("/their/own/java".into());
        let remedy = launcher.remedy(&own, &wrong).await;
        assert_eq!(remedy, Some(Remedy::OwnJava { is_here: false }));

        let much = Trouble::TooMuchMemory { had_mb: 8192 };
        assert!(
            launcher
                .mend(&instance.id, &much, &|_| {}, &cancel)
                .await
                .unwrap()
        );
        let mended = launcher.instance(&instance.id).await.unwrap();
        assert!(mended.memory_mb.is_some_and(|mb| mb < 8192));
        assert!(!launcher.memory(&mended).await.is_auto);
        assert!(
            !launcher
                .mend(&instance.id, &Trouble::Unknown, &|_| {}, &cancel)
                .await
                .unwrap()
        );
    }
}
