//! What a version of a pack has in it, before anybody installs it. Some packs
//! come in files of half a gigabyte, of which only the end, where a ZIP lists
//! what it has, and the pack's own list are downloaded for this.

use std::collections::BTreeMap;

use super::File;
use crate::base::Base;
use crate::download::worker;
use crate::error::Error;
use crate::instance::{Instance, Source};
use crate::pack::{Item, Pack, Piece, Told, curseforge, is_mod, mrpack, stem};
use crate::piecemeal::{Entry, Piecemeal};
use crate::progress::{Amount, Lots};
use crate::setup::{Version, absent, left};
use crate::sites::Site;
use crate::{CancellationToken, Launcher};

/// A smaller file is downloaded: it is what an installation needs anyway.
const SMALL: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    /// What it runs on; none in a pack that has not said.
    pub version: Option<Version>,
    pub mods: usize,
    pub files: usize,
    /// What it takes on the disk.
    pub bytes: u64,
    /// What of it has to come: the pack's own file, and its mods.
    pub lots: Lots,
    /// Every mod, by what stays the same when it gets a newer version, and
    /// which version it is.
    all: BTreeMap<String, String>,
}

/// How many mods one version of a pack has more than another, less, and in
/// another version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Difference {
    pub added: usize,
    pub removed: usize,
    pub updated: usize,
}

impl Inside {
    /// Of its own file so many bytes are not here.
    fn of(pack: &Pack, archive: u64, launcher: &Launcher) -> Result<Self, Error> {
        let missing = left(&absent(pack.fetches(launcher)?, false));
        let lots = Lots {
            pack: Amount {
                count: u32::from(archive > 0),
                bytes: archive,
            },
            mods: Amount {
                count: pack.mods() as u32,
                ..missing
            },
            ..Lots::default()
        };
        Ok(Self {
            version: Some(pack.version.clone()),
            lots,
            ..Self::of_pieces(&pack.pieces)
        })
    }

    fn of_pieces(pieces: &BTreeMap<String, Piece>) -> Self {
        let mods = pieces.iter().filter(|(name, _)| is_mod(name));
        let all: BTreeMap<_, _> = mods.map(|(name, piece)| who(name, piece)).collect();
        Self {
            version: None,
            mods: all.len(),
            files: pieces.len(),
            bytes: pieces.values().map(|piece| piece.size).sum(),
            lots: Lots::default(),
            all,
        }
    }

    /// What is different in it from `other`.
    pub fn than(&self, other: &Self) -> Difference {
        let mut difference = Difference::default();
        for (who, which) in &self.all {
            match other.all.get(who) {
                None => difference.added += 1,
                Some(was) if was != which => difference.updated += 1,
                Some(_) => {}
            }
        }
        let gone = other.all.keys().filter(|who| !self.all.contains_key(*who));
        difference.removed = gone.count();
        difference
    }
}

fn who(name: &str, piece: &Piece) -> (String, String) {
    let file = name.rsplit('/').next().unwrap_or(name);
    match &piece.item {
        // Some projects have several mods that go together.
        Some(Item {
            project,
            version: Some(version),
            ..
        }) => (format!("{project}/{}", stem(file)), version.clone()),
        _ => (stem(file), file.to_owned()),
    }
}

impl Launcher {
    /// What a version of a pack has in it, and what of that is to be
    /// downloaded.
    pub async fn look_into(&self, of: &Item, cancel: &CancellationToken) -> Result<Inside, Error> {
        let _hold = self.0.store.hold()?;
        if let Some(inside) = self.look_from_afar(of, cancel).await? {
            return Ok(inside);
        }
        if of.site == Site::CurseForge {
            let release = self.curseforge_release(of, cancel).await?;
            if release.bytes > SMALL {
                return Err(Error::NoVersion {
                    what: "list from afar".to_owned(),
                });
            }
        }
        let pack = self.open_release(of, &|_| {}, cancel).await?;
        let launcher = self.clone();
        worker(move || Inside::of(&pack, 0, &launcher)).await
    }

    /// All that comes for a version of a pack whose own file is not here yet.
    /// None where one better waits for that file.
    pub(crate) async fn takes(
        &self,
        of: &Item,
        languages: &[String],
        cancel: &CancellationToken,
    ) -> Result<Option<Lots>, Error> {
        let inside = self.look_from_afar(of, cancel).await?;
        let Some(Inside {
            lots,
            version: Some(version),
            ..
        }) = inside
        else {
            return Ok(None);
        };
        let besides = self.besides(&version, languages, cancel).await?;
        Ok(Some(lots + besides.lots))
    }

    async fn look_from_afar(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Option<Inside>, Error> {
        let file = match of.site {
            Site::Ftb | Site::File => None,
            Site::CurseForge => self.curseforge_release(of, cancel).await?.file,
            Site::Modrinth => self.modrinth_release(of, cancel).await?.file,
        };
        let is_far = |file: &File| file.size > SMALL && !self.store().file(&file.sha1).is_file();
        let Some(file) = file.filter(is_far) else {
            return Ok(None);
        };
        let Some(pack) = self.seen_from_afar(&file, cancel).await? else {
            return Ok(None);
        };
        let launcher = self.clone();
        let inside = worker(move || Inside::of(&pack, file.size, &launcher)).await?;
        Ok(Some(inside))
    }

    /// The same of a pack that is here, as its maker put it together.
    pub async fn inside(&self, instance: &Instance) -> Result<Inside, Error> {
        let (home, version) = (self.home(&instance.id)?, instance.version());
        worker(move || {
            let base = Base::read(&home)?;
            Ok(Inside {
                version: Some(version),
                ..Inside::of_pieces(&base.pieces)
            })
        })
        .await
    }

    /// The pack in a file that is not here. What it brings along has no
    /// checksums: this is to be looked at, and not to be installed.
    async fn seen_from_afar(
        &self,
        file: &File,
        cancel: &CancellationToken,
    ) -> Result<Option<Pack>, Error> {
        let Some(url) = &file.url else {
            return Ok(None);
        };
        let downloads = &self.0.downloads;
        let Some(zip) = Piecemeal::open(downloads, url, file.size, cancel).await? else {
            return Ok(None);
        };
        for name in [mrpack::INDEX, curseforge::MANIFEST] {
            let own = zip.entries.iter().filter(|entry| entry.name == name);
            let Some((_, bytes)) = zip.read(own, cancel).await?.pop() else {
                continue;
            };
            let told = if name == mrpack::INDEX {
                Some(mrpack::read(&bytes, &self.0.sites.pack_hosts)?)
            } else {
                curseforge::read(&bytes)?
            };
            let Some(told) = told else {
                continue;
            };
            let mut pack = as_told(told, &zip.entries);
            if !pack.numbers.is_empty() {
                self.ask_for_numbers(&mut pack, cancel).await?;
            }
            return Ok(Some(pack));
        }
        Ok(None)
    }
}

fn as_told(told: Told, entries: &[Entry]) -> Pack {
    let mut pieces = told.pieces;
    for folder in &told.folders {
        for entry in entries {
            let name = entry.name.strip_prefix(folder.as_str());
            let Some(name) = name.filter(|name| !name.is_empty() && !name.ends_with('/')) else {
                continue;
            };
            let piece = Piece {
                size: entry.size,
                member: Some(entry.name.clone()),
                ..Piece::default()
            };
            pieces.insert(name.to_owned(), piece);
        }
    }
    Pack {
        source: Source {
            site: told.site,
            project: None,
            version: None,
            name: told.name,
            version_name: told.version_name,
        },
        version: told.version,
        advised_memory_mb: told.advised_memory_mb,
        java_args: told.java_args,
        pieces,
        archive: None,
        numbers: told.numbers,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fake::game::{Shelf, open, put, put_json, sha1};
    use crate::fake::zipped;

    /// A pack of three megabytes, which compress to no less.
    fn pack(files: &[(&str, &str)]) -> Vec<u8> {
        let listed = files.iter().map(|(project, version)| {
            let sha1 = sha1(format!("{project}{version}").as_bytes());
            json!({"path": format!("mods/{project}-{version}.jar"), "fileSize": 100,
                "hashes": {"sha1": sha1},
                "downloads": [format!("ORIGIN/data/{project}/versions/{version}/a.jar")]})
        });
        let index = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "Pack",
            "files": listed.collect::<Vec<_>>(), "dependencies": {"minecraft": "1.21.1", "neoforge": "21.1.1"}});
        let mut noise = vec![0; 3 * 1024 * 1024];
        getrandom::fill(&mut noise).unwrap();
        let index = index.to_string();
        zipped(&[
            ("overrides/music.ogg", &noise),
            ("modrinth.index.json", index.as_bytes()),
            ("overrides/mods/own-1.jar", b"brought along"),
        ])
    }

    #[tokio::test]
    async fn a_large_pack_is_looked_into_without_getting_it() {
        let mut shelf = Shelf::new();
        let mut add = |id: &str, files: &[(&str, &str)]| {
            let file = put(&mut shelf, &format!("/{id}.mrpack"), pack(files));
            let release = json!({"id": id, "project_id": "P", "version_number": id, "version_type": "release",
                "game_versions": [], "loaders": [], "date_published": "2026-01-01T00:00:00Z",
                "files": [{"url": file["url"], "filename": "a.mrpack", "size": file["size"],
                    "hashes": {"sha1": file["sha1"]}}]});
            put_json(&mut shelf, &format!("/modrinth/version/{id}"), &release);
        };
        add("old", &[("a", "1"), ("b", "1"), ("c", "1")]);
        add("new", &[("a", "1"), ("b", "2"), ("d", "1"), ("e", "1")]);
        let world = open(shelf).await;
        // The addresses in the list are in an archive, where nobody puts the
        // site's own.
        let mut sites = crate::sites::Sites::at(&world.site.origin);
        sites.pack_hosts.push("ORIGIN/".to_owned());
        let config = crate::Config::new(world.folder.path().join("other"), "test");
        let platform = crate::platform::Platform::here();
        let launcher = Launcher::with(config, platform, sites).unwrap();
        let cancel = CancellationToken::new();
        let look = |id: &str| {
            let item = Item {
                site: Site::Modrinth,
                project: "P".to_owned(),
                version: Some(id.to_owned()),
            };
            let (launcher, cancel) = (&launcher, &cancel);
            async move { launcher.look_into(&item, cancel).await.unwrap() }
        };
        let old = look("old").await;
        assert_eq!((old.mods, old.files), (4, 5));
        assert_eq!(old.version.as_ref().unwrap().id(), "neoforge-21.1.1");
        let brought = 3 * 1024 * 1024 + 13;
        assert_eq!(old.bytes, 300 + brought);
        let mods = Amount {
            count: 4,
            bytes: 300,
        };
        assert_eq!((old.lots.mods, old.lots.pack.count), (mods, 1));
        assert!(old.lots.pack.bytes > brought);
        let new = look("new").await;
        let difference = Difference {
            added: 2,
            removed: 1,
            updated: 1,
        };
        assert_eq!(new.than(&old), difference);
        assert!(crate::files::all_in(&launcher.store().root().join("files")).is_empty());
    }
}
