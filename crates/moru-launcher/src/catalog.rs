//! Where packs and mods are found: Modrinth, FTB and CurseForge, all in the
//! same words. CurseForge only answers who has a key; without one it is as
//! if it were not there.

mod called;
mod curseforge;
mod ftb;
mod inside;
mod label;
mod modrinth;

use std::collections::HashMap;

use futures_util::{StreamExt, stream};

use crate::download::Fetch;
use crate::error::Error;
use crate::instance::Source;
use crate::loader::LoaderKind;
use crate::pack::{Item, Pack, Piece, sums};
use crate::progress::{Lot, Stage, Tell, Together};
use crate::setup::{absent, left};
use crate::sites::Site;
use crate::store::Store;
use crate::{CancellationToken, Launcher};

pub use called::{Written, version_called, version_order};
pub use curseforge::Blocked;
pub(crate) use curseforge::{Answers, FILES, file_at, numbered, page_of};
pub use inside::{Difference, Inside};
pub(crate) use modrinth::Known;

/// How many projects are asked about at once.
const AT_ONCE: usize = 8;

/// What a project is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Modpack,
    Mod,
    ResourcePack,
    Shader,
    DataPack,
}

impl Kind {
    /// The folder of the game its files go into. A data pack belongs to a
    /// world and not to the game, except for mods that load them for all.
    pub(crate) fn folder(self) -> &'static str {
        match self {
            Self::Modpack => "",
            Self::Mod => "mods/",
            Self::ResourcePack => "resourcepacks/",
            Self::Shader => "shaderpacks/",
            Self::DataPack => "datapacks/",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// What fits the words best.
    #[default]
    Fit,
    Downloads,
    Updated,
}

/// What somebody looks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub words: String,
    pub kind: Kind,
    /// Only what runs in this version of the game, and with this loader.
    pub game: Option<String>,
    pub loader: Option<LoaderKind>,
    pub sort: Sort,
    /// How many to leave out from the start, and how many to have.
    pub offset: usize,
    pub limit: usize,
}

/// A part of what was found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub projects: Vec<Project>,
    /// How many there are in all.
    pub total: usize,
}

/// A pack, a mod or the like, whatever its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub site: Site,
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub author: String,
    /// A sentence.
    pub about: String,
    pub downloads: u64,
    /// The versions of the game it has something for, the newest first.
    pub games: Vec<String>,
    pub loaders: Vec<LoaderKind>,
    /// Addresses of pictures: a small one and a wide one.
    pub icon: Option<String>,
    pub cover: Option<String>,
    /// In milliseconds since 1970.
    pub updated: Option<u64>,
    /// Its page for people.
    pub page: String,
    /// The site's id for its newest version, where it says so by itself.
    pub(crate) newest: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    Alpha,
    Beta,
    #[default]
    Release,
}

/// A version of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub item: Item,
    /// As its maker counts: `4.3.0`.
    pub name: String,
    pub games: Vec<String>,
    pub loaders: Vec<LoaderKind>,
    /// Where the site says which.
    pub loader_version: Option<String>,
    pub channel: Channel,
    /// In milliseconds since 1970.
    pub published: u64,
    pub downloads: u64,
    /// Of its file. That of a pack is only its list, or nearly.
    pub bytes: u64,
    pub(crate) file: Option<File>,
    /// What it does not run without.
    pub(crate) needs: Vec<Item>,
}

/// The file of a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub name: String,
    pub url: Option<String>,
    pub sha1: String,
    pub sha512: Option<String>,
    /// [`Piece::other`].
    pub other: Option<String>,
    pub size: u64,
}

impl File {
    /// The same as a file of a pack.
    pub(crate) fn piece(&self, item: Item) -> Piece {
        Piece {
            sha1: self.sha1.clone(),
            size: self.size,
            sha512: self.sha512.clone(),
            other: self.other.clone(),
            urls: self.url.iter().cloned().collect(),
            item: Some(item),
            ..Piece::default()
        }
    }

    pub(crate) fn fetch(&self, store: &Store) -> Result<Fetch, Error> {
        let sums = sums(&self.name, &self.sha1, &self.sha512, &self.other)?;
        Ok(Fetch {
            urls: self.url.iter().cloned().collect(),
            path: store.file(&self.sha1),
            size: Some(self.size),
            checksums: sums,
            packed: None,
            executable: false,
            called: Some(self.name.as_str().into()),
            is_counted: true,
            is_listed: false,
        })
    }
}

impl Launcher {
    /// Whether `site` answers us.
    pub fn is_open(&self, site: Site) -> bool {
        let inner = &self.0;
        match site {
            Site::Modrinth | Site::Ftb => true,
            Site::CurseForge => inner.downloads.has_key(),
            Site::File => false,
        }
    }

    fn unless_closed(&self, site: Site) -> Result<(), Error> {
        if self.is_open(site) {
            return Ok(());
        }
        Err(match site == Site::CurseForge && self.refuses_key() {
            true => Error::KeyRefused { site },
            false => Error::NoAccess { site },
        })
    }

    /// Whether CurseForge has refused the key moru came with. It is closed
    /// then as long as moru runs, as if there were none.
    pub fn refuses_key(&self) -> bool {
        self.0.downloads.is_key_refused()
    }

    pub async fn search(
        &self,
        site: Site,
        query: &Query,
        cancel: &CancellationToken,
    ) -> Result<Found, Error> {
        self.unless_closed(site)?;
        match site {
            Site::Ftb => self.ftb_search(query, cancel).await,
            Site::CurseForge => self.curseforge_search(query, cancel).await,
            _ => self.modrinth_search(query, cancel).await,
        }
    }

    pub async fn project(
        &self,
        site: Site,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Project, Error> {
        self.unless_closed(site)?;
        match site {
            Site::Ftb => self.ftb_project(id, cancel).await,
            Site::CurseForge => self.curseforge_project(id, cancel).await,
            _ => self.modrinth_project(id, cancel).await,
        }
    }

    /// All versions of a project, the newest first.
    pub async fn releases(
        &self,
        site: Site,
        project: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        self.unless_closed(site)?;
        let mut all = match site {
            Site::Ftb => self.ftb_releases(project, cancel).await?,
            Site::CurseForge => self.curseforge_releases(project, None, cancel).await?,
            _ => self.modrinth_releases(project, None, cancel).await?,
        };
        all.sort_by_key(|release| std::cmp::Reverse(release.published));
        Ok(all)
    }

    /// The newest release of each of these, by the project's id. Modrinth is
    /// asked once for all of them.
    pub async fn newest(
        &self,
        projects: &[Project],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Release>, Error> {
        let of = |site| {
            let its = projects.iter().filter(move |project| project.site == site);
            its.filter_map(|project| project.newest.clone())
        };
        let known: Vec<String> = of(Site::Modrinth).collect();
        let mut all = self.modrinth_versions(&known, cancel).await?;
        let known: Vec<u32> = of(Site::CurseForge)
            .filter_map(|id| id.parse().ok())
            .collect();
        if !known.is_empty() {
            match self.curseforge_newest(&known, cancel).await {
                Ok(newest) => all.extend(newest),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => {}
            }
        }
        let rest = projects.iter().filter(|project| {
            let is_asked = project.site == Site::CurseForge && project.newest.is_some();
            !is_asked && !all.contains_key(&project.id)
        });
        let asked = rest.map(|project| async move {
            let releases = self.releases(project.site, &project.id, cancel).await;
            (project.id.clone(), releases)
        });
        let answers: Vec<_> = stream::iter(asked)
            .buffer_unordered(AT_ONCE)
            .collect()
            .await;
        for (id, releases) in answers {
            match releases {
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                // One that does not answer is no reason to show none.
                Err(_) => {}
                Ok(releases) => {
                    let is_finished = |release: &&Release| release.channel == Channel::Release;
                    let newest = releases.iter().find(is_finished).or(releases.first());
                    all.extend(newest.map(|release| (id, release.clone())));
                }
            }
        }
        Ok(all)
    }

    /// What its maker says that is new in a release: text with Markdown, or
    /// HTML at CurseForge.
    pub async fn changes(&self, of: &Item, cancel: &CancellationToken) -> Result<String, Error> {
        self.unless_closed(of.site)?;
        match of.site {
            Site::Ftb => self.ftb_changes(of, cancel).await,
            Site::CurseForge => self.curseforge_changes(of, cancel).await,
            _ => self.modrinth_changes(of, cancel).await,
        }
    }

    /// Gets what a version of a pack consists of. Of its files only the one
    /// with the list comes, which may have settings and pictures in it.
    pub async fn open_release(
        &self,
        of: &Item,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        self.open_among(of, &Together::new(tell), cancel).await
    }

    /// The same where more comes than that.
    pub(crate) async fn open_among(
        &self,
        of: &Item,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        self.unless_closed(of.site)?;
        match of.site {
            Site::Ftb => self.ftb_pack(of, cancel).await,
            Site::CurseForge => self.curseforge_pack(of, together, cancel).await,
            _ => self.modrinth_pack(of, together, cancel).await,
        }
    }

    /// Gets a pack's own file, and reads what is in it.
    async fn get_pack(
        &self,
        file: &File,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let missing = absent(vec![file.fetch(self.store())?], false);
        let heard = together.batch(Lot::Pack, left(&missing));
        self.0.downloads.get(missing, &heard, cancel).await?;
        together.tell(Stage::Opening);
        self.open_kept(&file.sha1, cancel).await
    }

    /// The pack in a file with what its site calls it, if a site has the very
    /// same file.
    pub async fn recognize(&self, pack: &mut Pack, cancel: &CancellationToken) {
        let Some(sha1) = pack.archive.clone() else {
            return;
        };
        let known = self.known(std::slice::from_ref(&sha1), cancel).await;
        if let Some(known) = known.ok().and_then(|mut known| known.remove(&sha1)) {
            pack.source.site = Site::Modrinth;
            pack.source.project = Some(known.item.project);
            pack.source.version = known.item.version;
        }
    }

    /// What files are, by their SHA-1. Those nobody knows are not in it.
    pub(crate) async fn known(
        &self,
        sha1s: &[String],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Known>, Error> {
        self.modrinth_known(sha1s, cancel).await
    }

    /// The newest release of a project that runs in `game` with `loader`: a
    /// finished one if there is any.
    pub(crate) async fn best(
        &self,
        project: &Item,
        kind: Kind,
        game: &str,
        loader: Option<LoaderKind>,
        cancel: &CancellationToken,
    ) -> Result<Option<Release>, Error> {
        self.unless_closed(project.site)?;
        let only = Some((game, loader.filter(|_| kind == Kind::Mod)));
        let mut all = match project.site {
            Site::CurseForge => {
                self.curseforge_releases(&project.project, only, cancel)
                    .await?
            }
            Site::Ftb | Site::File => Vec::new(),
            Site::Modrinth => {
                self.modrinth_releases(&project.project, only, cancel)
                    .await?
            }
        };
        all.sort_by_key(|release| {
            let own = loader.is_none_or(|loader| release.loaders.contains(&loader));
            std::cmp::Reverse((own, release.channel, release.published))
        });
        Ok(all.into_iter().next())
    }
}

impl Release {
    /// What a pack of this release is a version of.
    pub fn source(&self, project: &Project) -> Source {
        Source {
            site: self.item.site,
            project: Some(self.item.project.clone()),
            version: self.item.version.clone(),
            name: project.name.clone(),
            version_name: self.name.clone(),
        }
    }
}

/// A word for an address.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Loaders whose mods run with this one too, itself first. Quilt runs what is
/// made for Fabric, and NeoForge for 1.20.1 is Forge by another name.
pub fn runs_with(loader: LoaderKind, game: &str) -> Vec<LoaderKind> {
    match loader {
        LoaderKind::Quilt => vec![LoaderKind::Quilt, LoaderKind::Fabric],
        LoaderKind::NeoForge if game == "1.20.1" => vec![LoaderKind::NeoForge, LoaderKind::Forge],
        loader => vec![loader],
    }
}

#[cfg(test)]
mod tests;
