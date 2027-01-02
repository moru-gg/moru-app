//! Feed The Beast's own packs. Its terms let other launchers have them:
//! <https://www.feed-the-beast.com/blog/p/ftb-api>
//!
//! There are about a hundred, so searching is looking through all of them.

use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt};
use serde::Deserialize;

use super::{Channel, Found, Kind, Project, Query, Release, Sort};
use crate::error::Error;
use crate::files::{self, single};
use crate::instance::Source;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::pack::{Item, Pack, Piece, Pieces};
use crate::setup::Version;
use crate::sites::Site;
use crate::version::compare;
use crate::{CancellationToken, Launcher};

const FRESH: Duration = Duration::from_secs(60 * 60);
const AT_ONCE: usize = 32;

#[derive(Deserialize)]
struct Ids {
    #[serde(default)]
    packs: Vec<u32>,
}

#[derive(Deserialize)]
struct Whole {
    id: u32,
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    synopsis: String,
    #[serde(default)]
    installs: u64,
    #[serde(default)]
    updated: u64,
    #[serde(default)]
    art: Vec<Art>,
    #[serde(default)]
    authors: Vec<Author>,
    #[serde(default)]
    versions: Vec<Listed>,
}

#[derive(Deserialize)]
struct Art {
    url: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Author {
    name: String,
}

#[derive(Deserialize)]
struct Listed {
    id: u32,
    name: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    updated: u64,
    #[serde(default)]
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    version: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    name: String,
    targets: Vec<Target>,
    specs: Option<Specs>,
    files: Vec<ListedFile>,
}

#[derive(Deserialize)]
struct Specs {
    #[serde(default)]
    recommended: u32,
}

#[derive(Deserialize)]
struct ListedFile {
    path: String,
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    mirrors: Vec<String>,
    sha1: String,
    size: u64,
    #[serde(default)]
    serveronly: bool,
    #[serde(default)]
    optional: bool,
    curseforge: Option<Number>,
}

#[derive(Deserialize)]
struct Number {
    project: Id,
    file: Id,
}

/// Some of its lists have them as numbers, and some as text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Id {
    Number(u64),
    Text(String),
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        match id {
            Id::Number(number) => number.to_string(),
            Id::Text(text) => text,
        }
    }
}

#[derive(Deserialize)]
struct Changes {
    #[serde(default)]
    content: String,
}

fn game(targets: &[Target]) -> Option<&str> {
    let game = targets.iter().find(|target| target.kind == "game");
    game.map(|target| target.version.as_str())
}

fn loader(targets: &[Target]) -> Option<LoaderVersion> {
    let loader = targets.iter().find(|target| target.kind == "modloader")?;
    Some(LoaderVersion {
        kind: LoaderKind::parse(&loader.name)?,
        version: loader.version.clone(),
    })
}

impl Whole {
    fn project(&self) -> Project {
        let picture = |kind: &str| {
            let art = self.art.iter().find(|art| art.kind == kind);
            art.map(|art| art.url.clone())
        };
        let mut games: Vec<String> = Vec::new();
        let mut loaders = Vec::new();
        for version in &self.versions {
            if let Some(game) = game(&version.targets)
                && !games.iter().any(|known| known == game)
            {
                games.push(game.to_owned());
            }
            if let Some(loader) = loader(&version.targets)
                && !loaders.contains(&loader.kind)
            {
                loaders.push(loader.kind);
            }
        }
        games.sort_by(|left, right| compare(right, left));
        Project {
            site: Site::Ftb,
            newest: None,
            id: self.id.to_string(),
            kind: Kind::Modpack,
            name: self.name.clone(),
            author: self
                .authors
                .first()
                .map(|author| author.name.clone())
                .unwrap_or_default(),
            about: self.synopsis.clone(),
            downloads: self.installs,
            games,
            loaders,
            icon: picture("square"),
            cover: picture("splash"),
            updated: Some(self.updated * 1000),
            page: format!(
                "https://www.feed-the-beast.com/modpacks/{}-{}",
                self.id, self.slug
            ),
        }
    }
}

impl Launcher {
    fn ftb(&self, path: &str) -> String {
        format!("{}/public/modpack/{path}", self.0.sites.ftb)
    }

    async fn ftb_whole(&self, id: &str, cancel: &CancellationToken) -> Result<Whole, Error> {
        let name = format!("ftb-{}.json", single(id)?);
        self.list(&self.ftb(id), &name, FRESH, cancel).await
    }

    pub(super) async fn ftb_search(
        &self,
        query: &Query,
        cancel: &CancellationToken,
    ) -> Result<Found, Error> {
        if query.kind != Kind::Modpack {
            return Ok(Found::default());
        }
        // The most installed first.
        let ids = self.ftb("popular/installs/500");
        let ids: Ids = self.list(&ids, "ftb.json", FRESH, cancel).await?;
        let all: Vec<Project> = futures_util::stream::iter(ids.packs)
            .map(|id| async move {
                let whole = self.ftb_whole(&id.to_string(), cancel).await?;
                Ok::<_, Error>(whole.project())
            })
            .buffered(AT_ONCE)
            .try_collect()
            .await?;
        let words = query.words.to_lowercase();
        let mut all: Vec<Project> = all
            .into_iter()
            .filter(|project| {
                let text = format!("{} {}", project.name, project.about).to_lowercase();
                words.split_whitespace().all(|word| text.contains(word))
                    && query
                        .game
                        .as_ref()
                        .is_none_or(|game| project.games.contains(game))
                    && query
                        .loader
                        .is_none_or(|loader| project.loaders.contains(&loader))
            })
            .collect();
        match query.sort {
            // One that has the words in its name before one that only
            // mentions them.
            Sort::Fit => all.sort_by_key(|project| !project.name.to_lowercase().contains(&words)),
            Sort::Downloads => all.sort_by_key(|project| std::cmp::Reverse(project.downloads)),
            Sort::Updated => all.sort_by_key(|project| std::cmp::Reverse(project.updated)),
        }
        Ok(Found {
            total: all.len(),
            projects: all
                .into_iter()
                .skip(query.offset)
                .take(query.limit)
                .collect(),
        })
    }

    pub(super) async fn ftb_project(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Project, Error> {
        Ok(self.ftb_whole(id, cancel).await?.project())
    }

    pub(super) async fn ftb_releases(
        &self,
        project: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        let whole = self.ftb_whole(project, cancel).await?;
        let releases = whole.versions.into_iter().map(|listed| {
            let loader = loader(&listed.targets);
            Release {
                item: Item {
                    site: Site::Ftb,
                    project: project.to_owned(),
                    version: Some(listed.id.to_string()),
                },
                games: game(&listed.targets)
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
                loaders: loader.iter().map(|loader| loader.kind).collect(),
                loader_version: loader.map(|loader| loader.version),
                channel: match listed.kind.to_lowercase().as_str() {
                    "alpha" => Channel::Alpha,
                    "beta" => Channel::Beta,
                    _ => Channel::Release,
                },
                name: listed.name,
                published: listed.updated * 1000,
                downloads: 0,
                bytes: 0,
                file: None,
                needs: Vec::new(),
            }
        });
        Ok(releases.collect())
    }

    fn ftb_path(of: &Item) -> Result<String, Error> {
        let version = of.version.as_deref().ok_or_else(|| Error::NoVersion {
            what: format!("version of FTB's pack {}", of.project),
        })?;
        Ok(format!("{}/{}", single(&of.project)?, single(version)?))
    }

    pub(super) async fn ftb_changes(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<String, Error> {
        let url = self.ftb(&format!("{}/changelog", Self::ftb_path(of)?));
        let answer = self.0.downloads.text(&url, cancel).await?;
        Ok(files::json::<Changes>(&answer, &url)?.content)
    }

    pub(super) async fn ftb_pack(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let url = self.ftb(&Self::ftb_path(of)?);
        let whole = self.ftb_whole(&of.project, cancel);
        let manifest = self.0.downloads.text(&url, cancel);
        let (whole, manifest) = futures_util::future::try_join(whole, manifest).await?;
        let manifest: Manifest = files::json(&manifest, &url)?;
        let game = game(&manifest.targets)
            .ok_or_else(|| Error::unreadable(&url, "no version of the game"))?;
        let mut pieces = Pieces::new();
        for file in manifest.files {
            if file.serveronly {
                continue;
            }
            let folder = file.path.replace('\\', "/");
            let folder = folder.trim_start_matches("./").trim_matches('/');
            let path = match folder {
                "" | "." => file.name,
                folder => format!("{folder}/{}", file.name),
            };
            files::inside(std::path::Path::new(""), &path)?;
            let urls = std::iter::once(file.url).chain(file.mirrors);
            let piece = Piece {
                sha1: file.sha1.to_ascii_lowercase(),
                size: file.size,
                urls: urls.filter(|url| !url.is_empty()).collect(),
                item: file.curseforge.map(|number| Item {
                    site: Site::CurseForge,
                    project: number.project.into(),
                    version: Some(number.file.into()),
                }),
                is_off: file.optional,
                ..Piece::default()
            };
            pieces.insert(path, piece);
        }
        let advised = manifest.specs.map(|specs| specs.recommended);
        Ok(Pack {
            source: Source {
                site: Site::Ftb,
                project: Some(of.project.clone()),
                version: of.version.clone(),
                name: whole.name,
                version_name: manifest.name,
            },
            version: Version {
                game: game.to_owned(),
                loader: loader(&manifest.targets),
            }
            .checked()?,
            advised_memory_mb: advised.filter(|mb| *mb > 0),
            java_args: Vec::new(),
            pieces,
            archive: None,
            numbers: Vec::new(),
        })
    }
}
