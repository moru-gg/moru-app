//! What goes over the game so that mods run: which loaders there are for a
//! version, and how each becomes a file and jars like the game's own.

mod fabric;
mod forge;

use std::cmp::Ordering;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::download::{Checksum, Fetch, worker};
use crate::error::Error;
use crate::files::{self, inside};
use crate::java::Java;
use crate::progress::Together;
use crate::setup::Version;
use crate::slow::watched;
use crate::store::Store;
use crate::version::{Maven, VersionFile, compare};
use crate::{CancellationToken, Launcher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

/// Its version the way its own people say it: `21.1.268`, `47.4.32`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct LoaderVersion {
    pub kind: LoaderKind,
    pub version: String,
}

/// A loader and its versions for one version of the game, the newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loader {
    pub kind: LoaderKind,
    pub versions: Vec<String>,
    /// What its people advise, else the newest that is no beta.
    pub recommended: Option<String>,
}

impl LoaderKind {
    pub const ALL: [Self; 4] = [Self::Fabric, Self::Quilt, Self::Forge, Self::NeoForge];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
        }
    }

    /// Whether it comes as a program that puts it together.
    pub(crate) fn has_installer(self) -> bool {
        matches!(self, Self::Forge | Self::NeoForge)
    }

    /// As sites and other launchers write it, whatever the case.
    pub fn parse(name: &str) -> Option<Self> {
        let name = name.trim();
        let mut all = Self::ALL.into_iter();
        all.find(|kind| kind.name().eq_ignore_ascii_case(name))
    }
}

impl LoaderVersion {
    /// What its version file is called. Anybody can make a pack and say in it
    /// what it runs on, and this becomes a part of paths and of addresses.
    pub(crate) fn id(&self, game: &str) -> Result<String, Error> {
        let version = &self.version;
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "._+-".contains(letter);
        if matches!(&**version, "" | "." | "..") || !version.chars().all(is_plain) {
            let what = format!("{} {version}", self.kind.name());
            return Err(Error::unreadable(what, "no version of a loader"));
        }
        Ok(match self.kind {
            LoaderKind::Fabric => format!("fabric-loader-{version}-{game}"),
            LoaderKind::Quilt => format!("quilt-loader-{version}-{game}"),
            LoaderKind::Forge => format!("{game}-forge-{version}"),
            LoaderKind::NeoForge => format!("neoforge-{version}"),
        })
    }
}

impl Loader {
    /// Sorts them; `advised` is one that its people name.
    fn new(kind: LoaderKind, mut versions: Vec<String>, advised: Option<String>) -> Self {
        versions.sort_by(|left, right| compare(right, left));
        versions.dedup();
        let advised = advised.filter(|advised| versions.contains(advised));
        let is_final = |version: &&String| !version.contains('-');
        let recommended = advised
            .or_else(|| versions.iter().find(is_final).cloned())
            .or_else(|| versions.first().cloned());
        Self {
            kind,
            versions,
            recommended,
        }
    }
}

/// A loader's version file as it is kept, and what its installer left.
pub(crate) struct Kept {
    pub file: VersionFile,
    pub made: Vec<Made>,
}

/// A library that the version file has no address for, or does not name at
/// all: the installer made it, or brought it along.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Made {
    /// Among the libraries.
    pub path: String,
    pub sha1: String,
    pub size: u64,
}

/// Where a kept version file has them; the official launcher skips it.
pub(crate) const MADE: &str = "moru.own";

impl Made {
    fn at(libraries: &Path, path: String) -> Result<Self, Error> {
        let bytes = files::read(&libraries.join(&path))?;
        Ok(Self {
            path,
            sha1: Checksum::sha1_of(&bytes).to_string(),
            size: bytes.len() as u64,
        })
    }
}

impl Kept {
    /// A file without that list cannot say that it is whole.
    pub(crate) fn read(path: &Path) -> Result<Self, Error> {
        let file: Value = files::read_json(path)?;
        let made = file.get(MADE).cloned().unwrap_or_default();
        let unreadable = |error| Error::unreadable(path.display().to_string(), error);
        Ok(Self {
            made: serde_json::from_value(made).map_err(unreadable)?,
            file: serde_json::from_value(file).map_err(unreadable)?,
        })
    }
}

/// How a loader that is not here gets here.
pub(crate) struct Plan {
    id: String,
    /// Its version file, where every library has its address and checksum.
    file: Value,
    /// What it takes beside those.
    pub files: Vec<Fetch>,
    steps: Option<forge::Steps>,
    /// Places among the libraries where the loader looks for a jar that its
    /// version file does not say how to get.
    own: Vec<String>,
}

impl Plan {
    /// In how many steps it is put together, if it has to be.
    pub(crate) fn steps(&self) -> Option<u32> {
        self.steps.as_ref().map(|steps| steps.count())
    }

    pub(crate) fn version_file(&self) -> Result<VersionFile, Error> {
        VersionFile::deserialize(&self.file).map_err(|error| Error::unreadable(&self.id, error))
    }

    /// All files have come: puts it together and keeps its version file,
    /// which is what says that it is whole.
    pub(crate) async fn finish(
        self,
        launcher: &Launcher,
        java: &Java,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let mut made = match self.steps {
            Some(steps) => steps.run(launcher, java, together, cancel).await?,
            None => Vec::new(),
        };
        let (store, id, mut file) = (launcher.0.store.clone(), self.id, self.file);
        let own = self.own;
        worker(move || {
            sizes(&mut file, &store)?;
            for path in own {
                if made.iter().all(|made| made.path != path) {
                    made.push(Made::at(&store.libraries(), path)?);
                }
            }
            file[MADE] = json!(made);
            files::write_json(&store.version_file(&id), &file)
        })
        .await
    }
}

/// Fills in the sizes a list left out, now that the files are here.
fn sizes(file: &mut Value, store: &Store) -> Result<(), Error> {
    for library in file["libraries"].as_array_mut().into_iter().flatten() {
        let Some(artifact) = library.pointer_mut("/downloads/artifact") else {
            continue;
        };
        let (Value::Null, Some(path)) = (&artifact["size"], artifact["path"].as_str()) else {
            continue;
        };
        // Those for other systems have not come.
        if let Ok(found) = inside(&store.libraries(), path)?.metadata() {
            artifact["size"] = json!(found.len());
        }
    }
    Ok(())
}

impl Launcher {
    /// The versions of a loader for `game`; none if it has none.
    pub async fn loader(
        &self,
        kind: LoaderKind,
        game: &str,
        cancel: &CancellationToken,
    ) -> Result<Loader, Error> {
        match kind {
            LoaderKind::Fabric | LoaderKind::Quilt => {
                self.fabric_versions(kind, game, cancel).await
            }
            LoaderKind::Forge => self.forge_versions(game, cancel).await,
            LoaderKind::NeoForge => self.neoforge_versions(game, cancel).await,
        }
    }

    pub(crate) async fn plan(
        &self,
        version: &Version,
        loader: &LoaderVersion,
        game: &VersionFile,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Plan, Error> {
        let mut plan = match loader.kind {
            LoaderKind::Fabric | LoaderKind::Quilt => {
                let plan = self.fabric_plan(&version.game, loader, cancel);
                watched(|| format!("{} is asked for", loader.kind.name()), plan).await?
            }
            LoaderKind::Forge | LoaderKind::NeoForge => {
                self.forge_plan(&version.game, loader, game, together, cancel)
                    .await?
            }
        };
        // Older installers name it in ways of their own.
        plan.file["id"] = json!(plan.id);
        Ok(plan)
    }

    /// Where a library is, its checksum and its size, for a list that gives
    /// none of them: the checksum lies beside it.
    async fn found(
        &self,
        name: &Maven<'_>,
        base: &str,
        cancel: &CancellationToken,
    ) -> Result<(String, String, Option<u64>), Error> {
        let path = name.path();
        let sites = &self.0.sites;
        let first = format!("{}/{path}", base.trim_end_matches('/'));
        let others = std::iter::once(&sites.libraries).chain(&sites.mirrors);
        let others = others.map(|site| format!("{site}/{path}"));
        let mut failed = None;
        for url in std::iter::once(first).chain(others) {
            let checksum = self.checksum_beside(&url, cancel);
            let size = self.0.downloads.size(&url, cancel);
            let (checksum, size) = futures_util::future::join(checksum, size).await;
            match checksum {
                Ok(sha1) => return Ok((url, sha1, size)),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) => {
                    failed.get_or_insert(error);
                }
            }
        }
        Err(failed.expect("at least one address was tried"))
    }

    async fn checksum_beside(
        &self,
        url: &str,
        cancel: &CancellationToken,
    ) -> Result<String, Error> {
        let text = self
            .0
            .downloads
            .text(&format!("{url}.sha1"), cancel)
            .await?;
        let text = String::from_utf8_lossy(&text);
        let sha1 = text.split_whitespace().next().unwrap_or_default();
        match Checksum::parse(sha1) {
            Some(checksum @ Checksum::Sha1(_)) => Ok(checksum.to_string()),
            _ => Err(Error::unreadable(format!("{url}.sha1"), "not a checksum")),
        }
    }
}

/// The versions in `all` that are `advised`, or failing that the newest.
fn newest<'v>(all: impl Iterator<Item = &'v str>) -> Option<&'v str> {
    all.max_by(|left, right| match compare(left, right) {
        Ordering::Equal => left.cmp(right),
        order => order,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::game::{JAVA, open, put_json, world_with};

    /// All that each of them had in its list on 30 December 2026. Forge's have
    /// the version of the game before them.
    #[test]
    fn every_version_of_a_loader_has_a_name_for_its_file() {
        let mut count = 0;
        for line in include_str!("loader/fixtures/versions.txt").lines() {
            let mut words = line.split(' ');
            let kind = words.next().and_then(LoaderKind::parse).unwrap();
            let game = words.next().unwrap();
            for version in words {
                let version = version.to_owned();
                let id = LoaderVersion { kind, version }.id(game);
                id.unwrap_or_else(|error| panic!("{error}"));
                count += 1;
            }
        }
        assert!(count > 7000, "{count}");
    }

    #[test]
    fn what_leads_elsewhere_is_no_version_of_a_loader() {
        for version in [
            "",
            ".",
            "..",
            "0.16.10/../a",
            "..\\a",
            "0.16.10/profile/json#",
            "C:a",
            "0.16.10 ",
            "0.16.10\0",
            "0.16.10%2f",
            "영.16",
        ] {
            for kind in LoaderKind::ALL {
                let version = version.to_owned();
                let id = LoaderVersion { kind, version }.id("1.20.1");
                assert_eq!(id.unwrap_err().code(), "unreadable");
            }
        }
    }

    /// The version of the game may come out of a pack, or from a translation
    /// that somebody has made for one.
    #[tokio::test]
    async fn the_list_for_a_version_of_the_game_is_kept_among_the_lists() {
        let shelf = world_with(JAVA, |shelf, _| {
            let all = json!([{"loader": {"version": "0.16.10", "stable": true}}]);
            for asked in ["3D%20Shareware%20v1.34", ""] {
                put_json(shelf, &format!("/fabric/loader/{asked}"), &all);
            }
        });
        let world = open(shelf).await;
        let settings = world.launcher.root().join("settings.json");
        files::write(&settings, b"mine").unwrap();
        let cancel = CancellationToken::new();
        let loader = |game| world.launcher.loader(LoaderKind::Fabric, game, &cancel);
        let known = loader("3D Shareware v1.34").await.unwrap();
        assert_eq!(known.recommended.as_deref(), Some("0.16.10"));
        let asked = loader("#/../../../settings").await;
        assert_eq!(files::read(&settings).unwrap(), b"mine");
        assert_eq!(asked.unwrap_err().code(), "unreadable");
    }

    #[test]
    fn a_beta_is_only_recommended_when_there_is_nothing_else() {
        let versions = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let loader = Loader::new(
            LoaderKind::Quilt,
            versions(&["0.24.0", "0.30.2", "0.31.0-beta.1", "0.9.0"]),
            None,
        );
        assert_eq!(
            loader.versions,
            ["0.31.0-beta.1", "0.30.2", "0.24.0", "0.9.0"]
        );
        assert_eq!(loader.recommended.as_deref(), Some("0.30.2"));
        let advised = Some("0.24.0".to_owned());
        let loader = Loader::new(LoaderKind::Forge, loader.versions, advised);
        assert_eq!(loader.recommended.as_deref(), Some("0.24.0"));
        let betas = versions(&["26.4.1.4-beta", "26.4.1.5-beta"]);
        let loader = Loader::new(LoaderKind::NeoForge, betas, None);
        assert_eq!(loader.recommended.as_deref(), Some("26.4.1.5-beta"));
    }
}
