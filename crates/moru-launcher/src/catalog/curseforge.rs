//! CurseForge, which answers whom it gave a key.
//! <https://docs.curseforge.com/rest-api/>
//!
//! What it doesn't give us comes from Modrinth when that has the very same
//! file, or from another launcher's folder on this computer; the rest the
//! person gets himself.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use moru_core::jar::curseforge_fingerprint;
use rayon::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;

use super::label::{Named, versions};
use super::{Channel, File, Found, Kind, Known, Project, Query, Release, Sort, escaped, runs_with};
use crate::base::whereabouts;
use crate::download::{Checksum, worker};
use crate::error::Error;
use crate::files::{self, single};
use crate::loader::LoaderKind;
use crate::pack::{Item, Number, Pack, Piece};
use crate::progress::Together;
use crate::sites::Site;
use crate::slow::watched;
use crate::version::compare;
use crate::{CancellationToken, Launcher, time};

const MINECRAFT: u32 = 432;
/// Where its files are, by their numbers.
pub(crate) const FILES: &str = "https://edge.forgecdn.net/files";
/// As many as it gives at a time.
const PAGE: usize = 50;
/// It lists no more than these, however many it has found.
const MOST: usize = 10_000;
/// How many numbers go into one question.
const AT_ONCE: usize = 500;
/// For how long lists and projects are the same, and how many lists are kept.
const FRESH: Duration = Duration::from_secs(60 * 60);
const LISTS: usize = 100;
/// A dependency that has to be there.
const REQUIRED: u32 = 3;
/// Where it is kept what files it knows, by their SHA-1.
const KNOWN: &str = "curseforge-files.json";
/// After so many milliseconds it may know one that it did not.
const AGAIN: u64 = 7 * 24 * 60 * 60 * 1000;

/// What it calls each kind of project.
const KINDS: [(u32, Kind); 5] = [
    (6, Kind::Mod),
    (4471, Kind::Modpack),
    (12, Kind::ResourcePack),
    (6552, Kind::Shader),
    (6945, Kind::DataPack),
];
const LOADERS: [(u32, LoaderKind); 4] = [
    (1, LoaderKind::Forge),
    (4, LoaderKind::Fabric),
    (5, LoaderKind::Quilt),
    (6, LoaderKind::NeoForge),
];

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

/// A page of a list. What is in it is kept on its own as well.
#[derive(Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
struct Page<T> {
    #[serde(deserialize_with = "shared")]
    data: Vec<Arc<T>>,
    pagination: Option<Pages>,
}

fn shared<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    from: D,
) -> Result<Vec<Arc<T>>, D::Error> {
    let all = Vec::deserialize(from)?.into_iter();
    Ok(all.map(Arc::new).collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pages {
    total_count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Whole {
    id: u32,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    download_count: f64,
    class_id: Option<u32>,
    #[serde(default)]
    authors: Vec<Author>,
    logo: Option<Picture>,
    #[serde(default)]
    screenshots: Vec<Picture>,
    #[serde(default)]
    latest_files_indexes: Vec<Latest>,
    date_released: Option<String>,
    links: Option<Links>,
}

#[derive(Deserialize)]
struct Author {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Picture {
    #[serde(default)]
    url: String,
    #[serde(default)]
    thumbnail_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Latest {
    game_version: String,
    #[serde(default)]
    file_id: u32,
    #[serde(default)]
    release_type: u32,
    mod_loader: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Links {
    website_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: u32,
    mod_id: u32,
    #[serde(default)]
    display_name: String,
    file_name: String,
    #[serde(default)]
    release_type: u32,
    #[serde(default)]
    hashes: Vec<Hash>,
    file_date: String,
    file_length: u64,
    /// Its own sum of the file.
    file_fingerprint: Option<u32>,
    #[serde(default)]
    download_count: f64,
    /// None where its maker lets nobody else hand it out.
    download_url: Option<String>,
    is_available: Option<bool>,
    is_server_pack: Option<bool>,
    /// The file it is only a part of.
    parent_project_file_id: Option<u32>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Hash {
    value: String,
    algo: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Dependency {
    mod_id: u32,
    relation_type: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Matches {
    exact_matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    file: Listed,
}

/// What it said of a file.
#[derive(Deserialize, Serialize)]
struct Answered {
    /// In milliseconds since 1970.
    at: u64,
    known: Option<Known>,
}

/// What it has said since moru was opened, so that nobody asks it twice.
#[derive(Default)]
pub(crate) struct Answers {
    files: HashMap<u32, Arc<Listed>>,
    /// These two with the time they came.
    projects: HashMap<u32, (Instant, Arc<Whole>)>,
    /// An [`Answer`] or a [`Page`] each, by their addresses.
    lists: HashMap<String, (Instant, Arc<dyn Any + Send + Sync>)>,
}

/// A file that CurseForge has and doesn't give us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocked {
    /// As its site calls it, which is what a browser saves it as.
    pub name: String,
    pub bytes: u64,
    /// Where a person gets it.
    pub page: String,
    pub(crate) sha1: String,
    /// [`Piece::other`].
    pub(crate) other: Option<String>,
    pub(crate) is_mod: bool,
}

/// The address of a file by its number.
pub(crate) fn numbered(files: &str, id: u32, name: &str) -> String {
    format!("{files}/{}/{}/{}", id / 1000, id % 1000, escaped(name))
}

/// What stands behind one of its addresses, `3831/43/mixintrace.jar`: several
/// of its sites have the same files. None for the address of somebody else.
pub(crate) fn file_at<'u>(url: &'u str, files: &str) -> Option<&'u str> {
    let (site, file) = url.split_once("/files/")?;
    let is_its = site.starts_with("https://") && site.ends_with(".forgecdn.net");
    (is_its || files.strip_suffix("/files") == Some(site)).then_some(file)
}

/// The page of a project, by its number.
pub(crate) fn page_of(project: &str) -> String {
    format!("https://www.curseforge.com/projects/{project}")
}

impl Listed {
    /// What it has to add up to, [`Piece::sha1`] and [`Piece::other`].
    fn sums(&self) -> (String, Option<String>) {
        let of = |algo| {
            let hash = self.hashes.iter().find(|hash| hash.algo == algo)?;
            let hash = hash.value.to_ascii_lowercase();
            Checksum::parse(&hash).is_some().then_some(hash)
        };
        if let Some(sha1) = of(1) {
            return (sha1, None);
        }
        let own = self.file_fingerprint.filter(|sum| *sum > 0);
        let other = of(2).or_else(|| own.map(|sum| format!("{sum:08x}")));
        let number = Checksum::sha1_of(format!("curseforge/{}", self.id).as_bytes());
        (number.to_string(), Some(other.unwrap_or_default()))
    }

    fn address(&self, files: &str) -> String {
        let own = self.download_url.as_deref().filter(|url| !url.is_empty());
        let Some(url) = own else {
            return numbered(files, self.id, &self.file_name);
        };
        match file_at(url, files) {
            Some(file) => format!("{files}/{file}"),
            None => url.to_owned(),
        }
    }

    fn item(&self) -> Item {
        Item {
            site: Site::CurseForge,
            project: self.mod_id.to_string(),
            version: Some(self.id.to_string()),
        }
    }

    /// What servers need is a file of the project too.
    fn is_version(&self) -> bool {
        let is_part = self.parent_project_file_id.is_some_and(|id| id > 0);
        self.is_available != Some(false) && self.is_server_pack != Some(true) && !is_part
    }

    fn named(&self) -> Named<'_> {
        Named {
            file: &self.file_name,
            shown: &self.display_name,
            games: &self.game_versions,
        }
    }

    /// `files` is where files without an address are.
    fn release(&self, files: &str) -> Release {
        let (sha1, other) = self.sums();
        // Versions of the game, loaders and sides are all in one list.
        let is_game = |name: &&String| name.starts_with(|letter: char| letter.is_ascii_digit());
        let mut games: Vec<String> = self.game_versions.iter().filter(is_game).cloned().collect();
        games.sort_by(|left, right| compare(right, left));
        let loaders = self.game_versions.iter();
        let needs = self.dependencies.iter();
        let needs = needs.filter(|needed| needed.relation_type == REQUIRED);
        Release {
            item: self.item(),
            name: self.named().version().to_owned(),
            games,
            loaders: loaders.filter_map(|name| LoaderKind::parse(name)).collect(),
            loader_version: None,
            channel: channel(self.release_type),
            published: time::read(&self.file_date).unwrap_or(0),
            downloads: self.download_count as u64,
            bytes: self.file_length,
            needs: needs
                .map(|needed| Item {
                    site: Site::CurseForge,
                    project: needed.mod_id.to_string(),
                    version: None,
                })
                .collect(),
            file: Some(File {
                name: self.file_name.clone(),
                // Nobody could say whether it is the right one.
                url: (other.as_deref() != Some("")).then(|| self.address(files)),
                sha1,
                sha512: None,
                other,
                size: self.file_length,
            }),
        }
    }

    fn known(&self) -> Known {
        let release = self.release("");
        Known {
            item: release.item,
            version: release.name,
            games: release.games,
            loaders: release.loaders,
            url: None,
            sha512: None,
            published: release.published,
            needs: release.needs,
        }
    }
}

impl Whole {
    fn kind(&self) -> Option<Kind> {
        let class = self.class_id?;
        let mut kinds = KINDS.iter();
        kinds.find(|(id, _)| *id == class).map(|(_, kind)| *kind)
    }

    fn page(&self) -> String {
        let url = self
            .links
            .as_ref()
            .and_then(|links| links.website_url.as_ref());
        url.cloned()
            .unwrap_or_else(|| page_of(&self.id.to_string()))
    }

    /// Its newest file, a finished one if there is any.
    fn newest(&self) -> Option<u32> {
        let all = self.latest_files_indexes.iter();
        let newest = all.max_by_key(|latest| (latest.release_type == 1, latest.file_id))?;
        Some(newest.file_id).filter(|id| *id > 0)
    }

    /// The same for this version of the game, with the first of these loaders
    /// that has one.
    fn newest_for(&self, game: &str, loaders: &[LoaderKind]) -> Option<u32> {
        let latest = self.latest_files_indexes.iter();
        let all: Vec<&Latest> = latest.filter(|one| one.game_version == game).collect();
        // What is no mod has no loader, nor have mods from before they said so.
        let is_said = all
            .iter()
            .any(|one| one.mod_loader.is_some_and(|loader| loader > 0));
        let place = |one: &Latest| {
            let is_it = |loader: &LoaderKind| one.mod_loader == Some(number(*loader));
            loaders.iter().position(is_it)
        };
        let fits = all
            .into_iter()
            .filter(|one| loaders.is_empty() || !is_said || place(one).is_some());
        let best = fits.max_by_key(|one| {
            let place = std::cmp::Reverse(place(one).unwrap_or(loaders.len()));
            (place, channel(one.release_type), one.file_id)
        });
        best.map(|one| one.file_id)
    }

    fn project(&self) -> Project {
        let mut games: Vec<String> = Vec::new();
        let mut loaders = Vec::new();
        for latest in &self.latest_files_indexes {
            if !games.contains(&latest.game_version) {
                games.push(latest.game_version.clone());
            }
            let loader = LOADERS
                .iter()
                .find(|(id, _)| Some(*id) == latest.mod_loader);
            if let Some((_, loader)) = loader
                && !loaders.contains(loader)
            {
                loaders.push(*loader);
            }
        }
        games.sort_by(|left, right| compare(right, left));
        Project {
            site: Site::CurseForge,
            newest: self.newest().map(|id| id.to_string()),
            id: self.id.to_string(),
            kind: self.kind().unwrap_or_default(),
            page: self.page(),
            author: self
                .authors
                .first()
                .map(|author| author.name.clone())
                .unwrap_or_default(),
            name: self.name.clone(),
            about: self.summary.clone(),
            downloads: self.download_count as u64,
            games,
            loaders,
            icon: self.logo.as_ref().map(|logo| logo.thumbnail_url.clone()),
            cover: self.screenshots.first().map(|shot| shot.url.clone()),
            updated: self.date_released.as_deref().and_then(time::read),
        }
    }
}

impl Launcher {
    fn curseforge(&self, path: &str) -> String {
        format!("{}/{path}", self.0.sites.curseforge)
    }

    async fn curseforge_get<T: DeserializeOwned + Send + Sync + 'static>(
        &self,
        path: &str,
        cancel: &CancellationToken,
    ) -> Result<Arc<T>, Error> {
        let url = self.curseforge(path);
        let kept = self.said().lists.get(path).cloned();
        if let Some(answer) = kept.and_then(|(_, answer)| answer.downcast().ok()) {
            return Ok(answer);
        }
        let bytes = self.0.downloads.text(&url, cancel).await?;
        let answer: Arc<T> = Arc::new(files::json(&bytes, &url)?);
        let mut said = self.said();
        if said.lists.len() >= LISTS {
            said.lists.clear();
        }
        let kept = (Instant::now(), answer.clone() as _);
        said.lists.insert(path.to_owned(), kept);
        Ok(answer)
    }

    fn said(&self) -> MutexGuard<'_, Answers> {
        let said = self.0.curseforge.lock();
        let mut said = said.unwrap_or_else(PoisonError::into_inner);
        said.lists.retain(|_, (came, _)| came.elapsed() < FRESH);
        said.projects.retain(|_, (came, _)| came.elapsed() < FRESH);
        said
    }

    /// The files with these numbers. Those it doesn't have are not among them.
    async fn curseforge_files(
        &self,
        ids: &[u32],
        cancel: &CancellationToken,
    ) -> Result<HashMap<u32, Arc<Listed>>, Error> {
        let unknown = unknown(ids, &self.said().files);
        for some in unknown.chunks(AT_ONCE) {
            let question = json!({"fileIds": some});
            let found: Vec<Listed> = self.curseforge_ask("mods/files", &question, cancel).await?;
            let found = found.into_iter().map(|file| (file.id, Arc::new(file)));
            self.said().files.extend(found);
        }
        Ok(those(ids, &self.said().files))
    }

    /// The projects with these numbers, in the same way.
    async fn curseforge_projects(
        &self,
        ids: &[u32],
        cancel: &CancellationToken,
    ) -> Result<HashMap<u32, Arc<Whole>>, Error> {
        let unknown = unknown(ids, &self.said().projects);
        for some in unknown.chunks(AT_ONCE) {
            let question = json!({"modIds": some});
            let found: Vec<Whole> = self.curseforge_ask("mods", &question, cancel).await?;
            let found = found.into_iter();
            let found = found.map(|project| (project.id, (Instant::now(), Arc::new(project))));
            self.said().projects.extend(found);
        }
        let known = those(ids, &self.said().projects).into_iter();
        Ok(known.map(|(id, (_, project))| (id, project)).collect())
    }

    /// What files are that only CurseForge may know, by their SHA-1. It goes by
    /// a sum of its own, for which they are read: `names` are those in `folder`
    /// with the SHA-1 of each. Each is asked about once, all in one question.
    pub(crate) async fn curseforge_known(
        &self,
        folder: &Path,
        names: Vec<(String, String)>,
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Known>, Error> {
        if names.is_empty() || !self.is_open(Site::CurseForge) {
            return Ok(HashMap::new());
        }
        let (kept, folder) = (self.0.store.lists().join(KNOWN), folder.to_owned());
        let path = kept.clone();
        let (mut known, new) = worker(move || {
            let old: HashMap<String, Answered> = files::read_json(&path).unwrap_or_default();
            let (mut known, mut new) = (HashMap::new(), Vec::new());
            for (name, sha1) in names {
                match old.get(&sha1) {
                    Some(Answered {
                        known: Some(found), ..
                    }) => drop(known.insert(sha1, found.clone())),
                    Some(said) if said.at + AGAIN > time::now() => {}
                    _ => new.push((name, sha1)),
                }
            }
            let new = new.into_par_iter().filter_map(|(name, sha1)| {
                let (file, _) = whereabouts(&folder, &name)?;
                let bytes = file.metadata().ok()?.len();
                Some((curseforge_fingerprint(&file).ok()?, bytes, sha1))
            });
            (known, new.collect::<Vec<_>>())
        })
        .await;
        if new.is_empty() {
            return Ok(known);
        }
        let sums: Vec<u32> = new.iter().map(|(sum, ..)| *sum).collect();
        let path = format!("fingerprints/{MINECRAFT}");
        let mut found: Vec<Listed> = Vec::new();
        for some in sums.chunks(AT_ONCE) {
            let question = json!({"fingerprints": some});
            let answer = self.curseforge_ask::<Matches>(&path, &question, cancel);
            found.extend(answer.await?.exact_matches.into_iter().map(|one| one.file));
        }
        // Some put a file up twice.
        found.sort_by_key(|file| file.id);
        let mut said = HashMap::with_capacity(new.len());
        for (sum, bytes, sha1) in new {
            // Others may have so short a sum too.
            let is_it = |file: &&Listed| {
                let (own, other) = file.sums();
                file.file_fingerprint == Some(sum)
                    && match other {
                        None => own == sha1,
                        Some(_) => file.file_length == bytes,
                    }
            };
            let found = found.iter().find(is_it).map(Listed::known);
            known.extend(found.clone().map(|found| (sha1.clone(), found)));
            let at = time::now();
            said.insert(sha1, Answered { at, known: found });
        }
        let found = found.into_iter().map(|file| (file.id, Arc::new(file)));
        self.said().files.extend(found);
        worker(move || {
            let mut all: HashMap<String, Answered> = files::read_json(&kept).unwrap_or_default();
            all.extend(said);
            // Without it they are only asked about again.
            let _ = files::write_json(&kept, &all);
        })
        .await;
        Ok(known)
    }

    /// For each of these, by its project, the newest release that runs in `game`
    /// with `loader`, where that is a newer one. However many they are, that is
    /// two questions.
    pub(crate) async fn curseforge_updates(
        &self,
        items: &[Item],
        game: &str,
        loader: Option<LoaderKind>,
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Release>, Error> {
        let mut have: HashMap<u32, u32> = HashMap::with_capacity(items.len());
        for item in items {
            let file = item.version.as_ref().and_then(|file| file.parse().ok());
            if let (Ok(project), Some(file)) = (item.project.parse(), file) {
                let has = have.entry(project).or_insert(file);
                *has = file.min(*has);
            }
        }
        let ids: Vec<u32> = have.keys().copied().collect();
        let projects = self.curseforge_projects(&ids, cancel).await?;
        let loaders = loader.map_or_else(Vec::new, |loader| runs_with(loader, game));
        // It counts its files upwards.
        let newer = projects.iter().filter_map(|(id, project)| {
            let newest = project.newest_for(game, &loaders);
            newest.filter(|file| file > &have[id])
        });
        self.curseforge_newest(&newer.collect::<Vec<_>>(), cancel)
            .await
    }

    async fn curseforge_ask<T: DeserializeOwned>(
        &self,
        path: &str,
        question: &serde_json::Value,
        cancel: &CancellationToken,
    ) -> Result<T, Error> {
        let url = self.curseforge(path);
        let bytes = self.0.downloads.answer(&url, question, cancel).await?;
        files::json::<Answer<T>>(&bytes, &url).map(|answer| answer.data)
    }

    pub(super) async fn curseforge_search(
        &self,
        query: &Query,
        cancel: &CancellationToken,
    ) -> Result<Found, Error> {
        let class = KINDS.iter().find(|(_, kind)| *kind == query.kind);
        let class = class.map_or(0, |(id, _)| *id);
        let sort = match query.sort {
            Sort::Fit => 2,
            Sort::Downloads => 6,
            Sort::Updated => 3,
        };
        let words = escaped(&query.words);
        let mut path = format!(
            "mods/search?gameId={MINECRAFT}&classId={class}&searchFilter={words}\
             &sortField={sort}&sortOrder=desc&index={}&pageSize={}",
            query.offset,
            query.limit.clamp(1, PAGE),
        );
        if let Some(game) = &query.game {
            path.push_str(&format!("&gameVersion={}", escaped(game)));
        }
        if let Some(loader) = query.loader {
            let loaders = runs_with(loader, query.game.as_deref().unwrap_or_default());
            path.push_str(&match &loaders[..] {
                [_] => format!("&modLoaderType={}", number(loader)),
                all => {
                    let names: Vec<_> = all.iter().map(|loader| loader.name()).collect();
                    let names = format!("[{}]", names.join(","));
                    format!("&modLoaderTypes={}", escaped(&names))
                }
            });
        }
        let page = self.curseforge_get::<Page<Whole>>(&path, cancel).await?;
        let projects = page.data.iter();
        let known = projects.map(|project| (project.id, (Instant::now(), project.clone())));
        self.said().projects.extend(known);
        let total = page.pagination.as_ref().map(|pages| pages.total_count);
        Ok(Found {
            total: total.unwrap_or(page.data.len()).min(MOST),
            projects: page.data.iter().map(|project| project.project()).collect(),
        })
    }

    pub(super) async fn curseforge_project(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Project, Error> {
        let path = format!("mods/{}", single(id)?);
        let known = id.parse().ok();
        let known = known.and_then(|id: u32| self.said().projects.get(&id).cloned());
        if let Some((_, known)) = known {
            return Ok(known.project());
        }
        let answer = self.curseforge_get::<Answer<Whole>>(&path, cancel);
        Ok(answer.await?.data.project())
    }

    /// The releases with these numbers, by their projects.
    pub(super) async fn curseforge_newest(
        &self,
        ids: &[u32],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Release>, Error> {
        let files = self.curseforge_files(ids, cancel).await?;
        let site = &self.0.sites.curseforge_files;
        let releases = files.values().map(|file| file.release(site));
        let releases = releases.map(|release| (release.item.project.clone(), release));
        Ok(releases.collect())
    }

    pub(super) async fn curseforge_releases(
        &self,
        project: &str,
        only: Option<(&str, Option<LoaderKind>)>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        let (mut pages, mut seen) = (Vec::new(), 0);
        // It can only be asked for one of them.
        let loaders = only.and_then(|(game, loader)| Some(runs_with(loader?, game)));
        let loaders = loaders.unwrap_or_default();
        loop {
            let project = single(project)?;
            let mut path = format!("mods/{project}/files?index={seen}&pageSize={PAGE}");
            if let Some((game, _)) = only {
                path.push_str(&format!("&gameVersion={}", escaped(game)));
            }
            if let [loader] = loaders[..] {
                path.push_str(&format!("&modLoaderType={}", number(loader)));
            }
            let page = self.curseforge_get::<Page<Listed>>(&path, cancel).await?;
            let known = page.data.iter().map(|file| (file.id, file.clone()));
            self.said().files.extend(known);
            seen += page.data.len();
            let total = page.pagination.as_ref();
            let total = total.map_or(0, |pages| pages.total_count);
            // For one version of the game the newest page is enough.
            let is_all = page.data.is_empty() || seen >= total.min(MOST - PAGE) || only.is_some();
            pages.push(page);
            if is_all {
                break;
            }
        }
        let all = pages.iter().flat_map(|page| &page.data);
        let all: Vec<&Arc<Listed>> = all.filter(|file| file.is_version()).collect();
        let named: Vec<Named> = all.iter().map(|file| file.named()).collect();
        let files = &self.0.sites.curseforge_files;
        let releases = all.into_iter().zip(versions(&named)).map(|(file, name)| {
            let release = file.release(files);
            Release { name, ..release }
        });
        let runs = |release: &Release| {
            let mut own = release.loaders.iter();
            loaders.len() < 2 || own.any(|loader| loaders.contains(loader))
        };
        Ok(releases.filter(runs).collect())
    }

    pub(super) async fn curseforge_release(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Release, Error> {
        self.unless_closed(Site::CurseForge)?;
        let (project, file) = (single(&of.project)?, file_id(of)?);
        let files = &self.0.sites.curseforge_files;
        let known = file.parse().ok();
        let known = known.and_then(|id: u32| self.said().files.get(&id).cloned());
        if let Some(known) = known {
            return Ok(known.release(files));
        }
        let path = format!("mods/{project}/files/{file}");
        let answer = self.curseforge_get::<Answer<Listed>>(&path, cancel);
        Ok(answer.await?.data.release(files))
    }

    pub(super) async fn curseforge_changes(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<String, Error> {
        let (project, file) = (single(&of.project)?, file_id(of)?);
        let path = format!("mods/{project}/files/{file}/changelog");
        let answer = self.curseforge_get::<Answer<String>>(&path, cancel);
        Ok(answer.await?.data.clone())
    }

    pub(super) async fn curseforge_pack(
        &self,
        of: &Item,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let _hold = self.0.store.hold()?;
        let release = self.curseforge_release(of, cancel);
        let project = self.curseforge_project(&of.project, cancel);
        let (project, release) = futures_util::future::try_join(project, release).await?;
        let source = release.source(&project);
        let file = release.file.as_ref().ok_or_else(|| Error::NoVersion {
            what: format!("file of {} {}", project.name, release.name),
        })?;
        let mut pack = self.get_pack(file, together, cancel).await?;
        self.ask_for_numbers(&mut pack, cancel).await?;
        pack.source = source;
        Ok(pack)
    }

    /// Finds out what the files are that a pack only has the numbers of.
    pub(crate) async fn ask_for_numbers(
        &self,
        pack: &mut Pack,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        self.unless_closed(Site::CurseForge)?;
        let numbers = std::mem::take(&mut pack.numbers);
        let ids: Vec<u32> = numbers.iter().map(|number| number.file).collect();
        let projects: Vec<u32> = numbers.iter().map(|number| number.project).collect();
        let files = self.curseforge_files(&ids, cancel);
        let projects = self.curseforge_projects(&projects, cancel);
        let answers = futures_util::future::try_join(files, projects);
        let at = || format!("CurseForge is asked what {} files are", ids.len());
        let (files, projects) = watched(at, answers).await?;
        let gone = numbers
            .iter()
            .filter(|number| !files.contains_key(&number.file));
        let gone: Vec<_> = gone.map(|number| projects.get(&number.project)).collect();
        if !gone.is_empty() {
            let named = gone.iter().flatten();
            return Err(Error::Gone {
                files: gone.len(),
                names: named.map(|project| project.name.clone()).collect(),
            });
        }
        let site = &self.0.sites.curseforge_files;
        for Number {
            project,
            file,
            is_off,
        } in numbers
        {
            let listed = &files[&file];
            let of = projects.get(&project);
            let kind = of.and_then(|project| project.kind());
            let folder = kind.unwrap_or(Kind::Mod).folder();
            let path = format!("{folder}{}", single(&listed.file_name)?);
            let (sha1, other) = listed.sums();
            let piece = Piece {
                sha1,
                other,
                size: listed.file_length,
                urls: vec![listed.address(site)],
                item: Some(listed.item()),
                is_off,
                page: of.map(|project| format!("{}/download/{file}", project.page())),
                ..Piece::default()
            };
            // What the maker lays over his own list wins.
            pack.pieces.entry(path).or_insert(piece);
        }
        Ok(())
    }
}

impl Pack {
    /// Files nobody gives us, as far as they are not on this computer already:
    /// the person has to get them from their pages.
    pub fn blocked(&self, launcher: &Launcher) -> Vec<Blocked> {
        let store = launcher.store();
        let pieces = self.pieces.iter();
        let mut known = HashSet::new();
        let missing = pieces.filter(|(path, piece)| {
            let is_blocked = piece.member.is_none() && launcher.addresses(path, piece).is_empty();
            // One in two folders is one to get.
            is_blocked && known.insert(&piece.sha1) && !store.file(&piece.sha1).is_file()
        });
        missing.map(|(path, piece)| piece.blocked(path)).collect()
    }

    /// Its files that CurseForge is asked for, by their places in the store.
    pub(crate) fn curseforge_files(&self, launcher: &Launcher) -> HashMap<PathBuf, Blocked> {
        let pieces = self.pieces.iter();
        let its = pieces.filter(|(path, piece)| launcher.is_from_curseforge(path, piece));
        let store = launcher.store();
        its.map(|(path, piece)| (store.file(&piece.sha1), piece.blocked(path)))
            .collect()
    }
}

/// Those of `ids` that nobody has asked for yet.
fn unknown<T>(ids: &[u32], known: &HashMap<u32, T>) -> Vec<u32> {
    let ids = ids.iter().copied();
    let mut unknown: Vec<u32> = ids.filter(|id| !known.contains_key(id)).collect();
    unknown.sort_unstable();
    unknown.dedup();
    unknown
}

fn those<T: Clone>(ids: &[u32], known: &HashMap<u32, T>) -> HashMap<u32, T> {
    let those = ids
        .iter()
        .filter_map(|id| Some((*id, known.get(id)?.clone())));
    those.collect()
}

fn file_id(of: &Item) -> Result<&str, Error> {
    let file = of.version.as_deref().ok_or_else(|| Error::NoVersion {
        what: format!("file of CurseForge's project {}", of.project),
    })?;
    single(file)
}

fn channel(kind: u32) -> Channel {
    match kind {
        3 => Channel::Alpha,
        2 => Channel::Beta,
        _ => Channel::Release,
    }
}

fn number(loader: LoaderKind) -> u32 {
    let mut loaders = LOADERS.iter();
    loaders
        .find(|(_, kind)| *kind == loader)
        .map_or(0, |(id, _)| *id)
}

#[cfg(test)]
mod tests;
