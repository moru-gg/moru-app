//! Modrinth. <https://docs.modrinth.com/api/>

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use serde_json::json;

use super::{Channel, File, Found, Kind, Project, Query, Release, Sort, escaped, runs_with};
use crate::download::{Checksum, Fetch};
use crate::error::Error;
use crate::files::{self, single};
use crate::instance::Source;
use crate::loader::LoaderKind;
use crate::pack::{Item, Pack};
use crate::progress::Together;
use crate::sites::Site;
use crate::version::compare;
use crate::{CancellationToken, Launcher, time};

/// It says how many files it wants to be asked for at once: a request may be
/// so long.
const AT_ONCE: usize = 500;
/// How long a list of versions is good for.
const FRESH: Duration = Duration::from_secs(5 * 60);

/// What a file is that somebody has.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Known {
    pub item: Item,
    /// The version its maker gave it, and what it runs in.
    pub version: String,
    pub games: Vec<String>,
    pub loaders: Vec<LoaderKind>,
    /// Where the very same file can be had.
    pub url: Option<String>,
    pub sha512: Option<String>,
    /// In milliseconds since 1970.
    pub published: u64,
    pub needs: Vec<Item>,
}

#[derive(Deserialize)]
struct Hits {
    hits: Vec<Hit>,
    total_hits: usize,
}

#[derive(Deserialize)]
struct Hit {
    project_id: String,
    slug: Option<String>,
    project_type: String,
    title: String,
    author: String,
    description: String,
    downloads: u64,
    versions: Vec<String>,
    categories: Vec<String>,
    icon_url: Option<String>,
    #[serde(default)]
    featured_gallery: Option<String>,
    #[serde(default)]
    gallery: Vec<String>,
    date_modified: String,
    #[serde(default)]
    latest_version: Option<String>,
}

#[derive(Deserialize)]
struct Whole {
    id: String,
    slug: String,
    project_type: String,
    title: String,
    description: String,
    downloads: u64,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    icon_url: Option<String>,
    #[serde(default)]
    gallery: Vec<Picture>,
    updated: String,
    /// The oldest first.
    #[serde(default)]
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct Picture {
    /// For lists, 350 pixels wide.
    url: String,
    /// As its maker put it there.
    raw_url: Option<String>,
    #[serde(default)]
    featured: bool,
}

#[derive(Deserialize)]
struct Member {
    user: User,
    #[serde(default)]
    is_owner: bool,
    #[serde(default)]
    role: String,
}

#[derive(Deserialize)]
struct User {
    username: String,
}

#[derive(Clone, Deserialize)]
struct Listed {
    id: String,
    project_id: String,
    version_number: String,
    version_type: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    date_published: String,
    #[serde(default)]
    downloads: u64,
    files: Vec<ListedFile>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
    #[serde(default)]
    changelog: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ListedFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    size: u64,
    hashes: Hashes,
}

#[derive(Clone, Deserialize)]
struct Hashes {
    sha1: String,
    sha512: Option<String>,
}

#[derive(Clone, Deserialize)]
struct Dependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

fn kind(name: &str) -> Kind {
    match name {
        "mod" | "plugin" => Kind::Mod,
        "resourcepack" => Kind::ResourcePack,
        "shader" => Kind::Shader,
        "datapack" => Kind::DataPack,
        _ => Kind::Modpack,
    }
}

fn loaders(names: &[String]) -> Vec<LoaderKind> {
    names
        .iter()
        .filter_map(|name| LoaderKind::parse(name))
        .collect()
}

fn newest_first(mut games: Vec<String>) -> Vec<String> {
    games.sort_by(|left, right| compare(right, left));
    games
}

/// What something does not run without.
fn needs(dependencies: Vec<Dependency>) -> Vec<Item> {
    let needs = dependencies.into_iter().filter_map(|needed| {
        let is_needed = needed.dependency_type == "required";
        Some(Item {
            site: Site::Modrinth,
            project: needed.project_id.filter(|_| is_needed)?,
            version: needed.version_id,
        })
    });
    needs.collect()
}

impl Listed {
    fn release(self) -> Release {
        let is_main = |file: &&ListedFile| file.primary;
        let file = self
            .files
            .iter()
            .find(is_main)
            .or(self.files.first())
            .cloned();
        let needs = needs(self.dependencies);
        Release {
            item: Item {
                site: Site::Modrinth,
                project: self.project_id,
                version: Some(self.id),
            },
            name: self.version_number,
            loaders: loaders(&self.loaders),
            loader_version: None,
            games: newest_first(self.game_versions),
            channel: match self.version_type.as_str() {
                "alpha" => Channel::Alpha,
                "beta" => Channel::Beta,
                _ => Channel::Release,
            },
            published: time::read(&self.date_published).unwrap_or(0),
            downloads: self.downloads,
            bytes: file.as_ref().map_or(0, |file| file.size),
            needs,
            file: file.map(|file| File {
                name: file.filename,
                url: Some(file.url),
                sha1: file.hashes.sha1,
                sha512: file.hashes.sha512,
                size: file.size,
            }),
        }
    }
}

impl Launcher {
    async fn modrinth<T: DeserializeOwned>(
        &self,
        path: &str,
        cancel: &CancellationToken,
    ) -> Result<T, Error> {
        let url = format!("{}/{path}", self.0.sites.modrinth);
        let bytes = self.0.downloads.text(&url, cancel).await?;
        files::json(&bytes, &url)
    }

    pub(super) async fn modrinth_search(
        &self,
        query: &Query,
        cancel: &CancellationToken,
    ) -> Result<Found, Error> {
        let word = match query.kind {
            Kind::Modpack => "modpack",
            Kind::Mod => "mod",
            Kind::ResourcePack => "resourcepack",
            Kind::Shader => "shader",
            Kind::DataPack => "datapack",
        };
        let mut facets = vec![vec![format!("project_type:{word}")]];
        if let Some(game) = &query.game {
            facets.push(vec![format!("versions:{game}")]);
        }
        if let Some(loader) = query.loader {
            let game = query.game.as_deref().unwrap_or_default();
            let any = runs_with(loader, game).into_iter();
            let any = any.map(|kind| format!("categories:{}", kind.name().to_lowercase()));
            facets.push(any.collect());
        }
        let sort = match query.sort {
            Sort::Fit => "relevance",
            Sort::Downloads => "downloads",
            Sort::Updated => "updated",
        };
        let path = format!(
            "search?query={}&facets={}&index={sort}&offset={}&limit={}",
            escaped(&query.words),
            escaped(&json!(facets).to_string()),
            query.offset,
            query.limit.clamp(1, 100),
        );
        let hits: Hits = self.modrinth(&path, cancel).await?;
        let projects = hits.hits.into_iter().map(|hit| {
            let slug = hit.slug.unwrap_or_else(|| hit.project_id.clone());
            Project {
                site: Site::Modrinth,
                kind: kind(&hit.project_type),
                page: format!("https://modrinth.com/{}/{slug}", hit.project_type),
                id: hit.project_id,
                name: hit.title,
                author: hit.author,
                about: hit.description,
                downloads: hit.downloads,
                games: newest_first(hit.versions),
                loaders: loaders(&hit.categories),
                icon: hit.icon_url.filter(|url| !url.is_empty()),
                cover: hit.featured_gallery.or(hit.gallery.into_iter().next()),
                updated: time::read(&hit.date_modified),
                newest: hit.latest_version.filter(|id| !id.is_empty()),
            }
        });
        Ok(Found {
            projects: projects.collect(),
            total: hits.total_hits,
        })
    }

    pub(super) async fn modrinth_project(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Project, Error> {
        let id = single(id)?;
        let (project, members) = (format!("project/{id}"), format!("project/{id}/members"));
        let project = self.modrinth::<Whole>(&project, cancel);
        let members = self.modrinth::<Vec<Member>>(&members, cancel);
        let (project, members) = futures_util::future::join(project, members).await;
        let mut project = project?;
        let members = members.unwrap_or_default();
        let owner = members
            .iter()
            .find(|member| member.is_owner || member.role == "Owner")
            .or(members.first());
        project
            .gallery
            .sort_by_key(|picture| std::cmp::Reverse(picture.featured));
        Ok(Project {
            site: Site::Modrinth,
            kind: kind(&project.project_type),
            page: format!(
                "https://modrinth.com/{}/{}",
                project.project_type, project.slug
            ),
            id: project.id,
            name: project.title,
            author: owner.map_or_else(String::new, |member| member.user.username.clone()),
            about: project.description,
            downloads: project.downloads,
            games: newest_first(project.game_versions),
            loaders: loaders(&project.loaders),
            icon: project.icon_url.filter(|url| !url.is_empty()),
            cover: project
                .gallery
                .into_iter()
                .next()
                .map(|picture| picture.raw_url.unwrap_or(picture.url)),
            updated: time::read(&project.updated),
            newest: project.versions.into_iter().next_back(),
        })
    }

    /// `only` for a version of the game and a loader.
    pub(super) async fn modrinth_releases(
        &self,
        project: &str,
        only: Option<(&str, Option<LoaderKind>)>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        let project = single(project)?;
        let mut path = format!("project/{project}/version?include_changelog=false");
        if let Some((game, loader)) = only {
            path.push_str(&format!(
                "&game_versions={}",
                escaped(&json!([game]).to_string())
            ));
            if let Some(loader) = loader {
                let names = runs_with(loader, game).into_iter();
                let names: Vec<_> = names.map(|kind| kind.name().to_lowercase()).collect();
                path.push_str(&format!("&loaders={}", escaped(&json!(names).to_string())));
            }
            let listed: Vec<Listed> = self.modrinth(&path, cancel).await?;
            return Ok(listed.into_iter().map(Listed::release).collect());
        }
        let url = format!("{}/{path}", self.0.sites.modrinth);
        let name = format!("modrinth-{project}.json");
        let listed: Vec<Listed> = self.list(&url, &name, FRESH, cancel).await?;
        Ok(listed.into_iter().map(Listed::release).collect())
    }

    pub(super) async fn modrinth_changes(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<String, Error> {
        let listed = self.modrinth_version(of, cancel).await?;
        Ok(listed.changelog.unwrap_or_default())
    }

    async fn modrinth_version(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Listed, Error> {
        let id = of.version.as_deref().ok_or_else(|| Error::NoVersion {
            what: format!("version of {}", of.project),
        })?;
        self.modrinth(&format!("version/{}", single(id)?), cancel)
            .await
    }

    pub(crate) async fn modrinth_release(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Release, Error> {
        self.modrinth_version(of, cancel).await.map(Listed::release)
    }

    /// These versions, by the ids of their projects.
    pub(super) async fn modrinth_versions(
        &self,
        ids: &[String],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Release>, Error> {
        let mut all = HashMap::with_capacity(ids.len());
        // They go into an address, which cannot be of any length.
        for some in ids.chunks(200) {
            let ids = escaped(&json!(some).to_string());
            let path = format!("versions?ids={ids}&include_changelog=false");
            let listed: Vec<Listed> = self.modrinth(&path, cancel).await?;
            let releases = listed.into_iter().map(Listed::release);
            all.extend(releases.map(|release| (release.item.project.clone(), release)));
        }
        Ok(all)
    }

    pub(super) async fn modrinth_pack(
        &self,
        of: &Item,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let _hold = self.0.store.hold()?;
        let project = format!("project/{}", single(&of.project)?);
        let project = self.modrinth::<Whole>(&project, cancel);
        let release = self.modrinth_release(of, cancel);
        let (project, release) = futures_util::future::try_join(project, release).await?;
        let file = release.file.as_ref().ok_or_else(|| Error::NoVersion {
            what: format!("file of {} {}", project.title, release.name),
        })?;
        let mut pack = self.get_pack(file, together, cancel).await?;
        pack.source = Source {
            site: Site::Modrinth,
            project: Some(project.id),
            version: release.item.version.clone(),
            name: project.title,
            version_name: release.name,
        };
        Ok(pack)
    }

    pub(super) async fn modrinth_known(
        &self,
        sha1s: &[String],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Known>, Error> {
        let url = format!("{}/version_files", self.0.sites.modrinth);
        let mut all = HashMap::with_capacity(sha1s.len());
        for some in sha1s.chunks(AT_ONCE) {
            let question = json!({"hashes": some, "algorithm": "sha1"});
            let answer = self.0.downloads.answer(&url, &question, cancel).await?;
            let found: HashMap<String, Listed> = files::json(&answer, &url)?;
            all.extend(found.into_iter().map(|(sha1, listed)| {
                let file = listed
                    .files
                    .into_iter()
                    .find(|file| file.hashes.sha1 == sha1);
                let known = Known {
                    item: Item {
                        site: Site::Modrinth,
                        project: listed.project_id,
                        version: Some(listed.id),
                    },
                    version: listed.version_number,
                    games: listed.game_versions,
                    loaders: loaders(&listed.loaders),
                    sha512: file.as_ref().and_then(|file| file.hashes.sha512.clone()),
                    url: file.map(|file| file.url),
                    published: time::read(&listed.date_published).unwrap_or(0),
                    needs: needs(listed.dependencies),
                };
                (sha1, known)
            }));
        }
        Ok(all)
    }

    /// The newest release for each of the files with these checksums that runs
    /// in `game` with `loader`; betas too unless it has to be `finished`.
    pub(crate) async fn modrinth_updates(
        &self,
        sha1s: &[String],
        game: &str,
        loader: Option<LoaderKind>,
        finished: bool,
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Release>, Error> {
        let url = format!("{}/version_files/update", self.0.sites.modrinth);
        // What is no mod has no loader, or one of these.
        let mut names = vec![
            "minecraft",
            "iris",
            "optifine",
            "canvas",
            "vanilla",
            "datapack",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let own = loader.map_or_else(Vec::new, |loader| runs_with(loader, game));
        names.extend(own.iter().map(|kind| kind.name().to_lowercase()));
        let mut all = HashMap::with_capacity(sha1s.len());
        for some in sha1s.chunks(AT_ONCE) {
            let mut question = json!({
                "hashes": some, "algorithm": "sha1", "loaders": names, "game_versions": [game],
            });
            if finished {
                question["version_types"] = json!(["release"]);
            }
            let answer = self.0.downloads.answer(&url, &question, cancel).await?;
            let found: HashMap<String, Listed> = files::json(&answer, &url)?;
            all.extend(
                found
                    .into_iter()
                    .map(|(sha1, listed)| (sha1, listed.release())),
            );
        }
        Ok(all)
    }

    /// Names and pictures of projects, by their ids.
    pub(crate) async fn modrinth_titles(
        &self,
        ids: &[String],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, (String, Option<String>)>, Error> {
        #[derive(Deserialize)]
        struct Titled {
            id: String,
            title: String,
            icon_url: Option<String>,
        }
        let mut all = HashMap::with_capacity(ids.len());
        // They go into an address, which cannot be of any length.
        for some in ids.chunks(200) {
            let ids = escaped(&json!(some).to_string());
            let titled: Vec<Titled> = self
                .modrinth(&format!("projects?ids={ids}"), cancel)
                .await?;
            all.extend(
                titled
                    .into_iter()
                    .map(|one| (one.id, (one.title, one.icon_url))),
            );
        }
        Ok(all)
    }
}

impl File {
    pub(crate) fn fetch(&self, store: &crate::store::Store) -> Result<Fetch, Error> {
        let bad = || Error::unreadable(&self.name, "a bad checksum");
        let sha1 = Checksum::parse(&self.sha1).ok_or_else(bad)?;
        let mut checksums = vec![sha1];
        if let Some(sha512) = &self.sha512 {
            checksums.push(Checksum::parse(sha512).ok_or_else(bad)?);
        }
        Ok(Fetch {
            urls: self.url.iter().cloned().collect(),
            path: store.file(&self.sha1),
            size: Some(self.size),
            checksums,
            packed: None,
            executable: false,
            called: Some(self.name.as_str().into()),
            is_counted: true,
        })
    }
}
