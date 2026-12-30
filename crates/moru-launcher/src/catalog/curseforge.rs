//! CurseForge, which answers whom it gave a key.
//! <https://docs.curseforge.com/rest-api/>
//!
//! Some makers let nobody but CurseForge itself hand out their files. Those
//! come from Modrinth when it has the very same file, or from another
//! launcher's folder on this computer; the rest the person gets himself.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use moru_core::jar::fingerprint::curseforge_fingerprint;
use rayon::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Channel, File, Found, Kind, Known, Project, Query, Release, Sort, escaped, runs_with};
use crate::base::whereabouts;
use crate::download::worker;
use crate::error::Error;
use crate::files::{self, single};
use crate::loader::LoaderKind;
use crate::pack::{Item, Number, OFF, Pack, Piece, is_mod};
use crate::progress::Together;
use crate::sites::Site;
use crate::version::compare;
use crate::{CancellationToken, Launcher, time};

const MINECRAFT: u32 = 432;
/// As many as it gives at a time.
const PAGE: usize = 50;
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
    pagination: Option<Pages>,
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
    mod_loader: Option<u32>,
    #[serde(default)]
    file_id: u32,
    #[serde(default)]
    release_type: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Links {
    website_url: Option<String>,
}

#[derive(Clone, Deserialize)]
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
    #[serde(default)]
    download_count: f64,
    download_url: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
    /// A sum of its own, which leaves out blanks.
    file_fingerprint: Option<u32>,
}

#[derive(Clone, Deserialize)]
struct Hash {
    value: String,
    algo: u32,
}

#[derive(Clone, Deserialize)]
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

/// A file that its maker lets nobody hand out but CurseForge itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocked {
    /// As its site calls it, which is what a browser saves it as.
    pub name: String,
    pub bytes: u64,
    /// Where a person gets it.
    pub page: String,
    pub(crate) sha1: String,
    pub(crate) is_mod: bool,
}

impl Listed {
    fn sha1(&self) -> Option<String> {
        let hash = self.hashes.iter().find(|hash| hash.algo == 1)?;
        Some(hash.value.to_ascii_lowercase())
    }

    fn item(&self) -> Item {
        Item {
            site: Site::CurseForge,
            project: self.mod_id.to_string(),
            version: Some(self.id.to_string()),
        }
    }

    fn release(self) -> Release {
        // Versions of the game, loaders and sides are all in one list.
        let is_game = |name: &&String| name.starts_with(|letter: char| letter.is_ascii_digit());
        let mut games: Vec<String> = self.game_versions.iter().filter(is_game).cloned().collect();
        games.sort_by(|left, right| compare(right, left));
        let loaders = self.game_versions.iter();
        let needs = self.dependencies.iter();
        let needs = needs.filter(|needed| needed.relation_type == REQUIRED);
        Release {
            item: self.item(),
            name: if self.display_name.is_empty() {
                self.file_name.clone()
            } else {
                self.display_name.clone()
            },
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
            file: self.sha1().map(|sha1| File {
                name: self.file_name.clone(),
                url: self.download_url.clone(),
                sha1,
                sha512: None,
                size: self.file_length,
            }),
        }
    }

    fn known(self) -> Known {
        let release = self.release();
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
    /// The newest file for this version of the game, with the first of these
    /// loaders if it can be: a finished one if there is any.
    fn newest(&self, game: &str, loaders: &[LoaderKind]) -> Option<u32> {
        let latest = self.latest_files_indexes.iter();
        let all: Vec<&Latest> = latest.filter(|one| one.game_version == game).collect();
        // What is no mod has no loader, nor have mods from before they said so.
        let says = |one: &Latest| one.mod_loader.is_some_and(|loader| loader > 0);
        let is_said = all.iter().any(|one| says(one));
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
            .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{}", self.id))
    }

    fn project(self) -> Project {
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
            newest: None,
            id: self.id.to_string(),
            kind: self.kind().unwrap_or_default(),
            page: self.page(),
            author: self
                .authors
                .into_iter()
                .next()
                .map(|author| author.name)
                .unwrap_or_default(),
            name: self.name,
            about: self.summary,
            downloads: self.download_count as u64,
            games,
            loaders,
            icon: self.logo.map(|logo| logo.thumbnail_url),
            cover: self.screenshots.into_iter().next().map(|shot| shot.url),
            updated: self.date_released.as_deref().and_then(time::read),
        }
    }
}

impl Launcher {
    fn curseforge(&self, path: &str) -> String {
        format!("{}/{path}", self.0.sites.curseforge)
    }

    async fn curseforge_get<T: DeserializeOwned>(
        &self,
        path: &str,
        cancel: &CancellationToken,
    ) -> Result<Answer<T>, Error> {
        let url = self.curseforge(path);
        let bytes = self.0.downloads.text(&url, cancel).await?;
        files::json(&bytes, &url)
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
            path.push_str(&format!("&modLoaderType={}", number(loader)));
        }
        let answer = self.curseforge_get::<Vec<Whole>>(&path, cancel).await?;
        Ok(Found {
            total: answer
                .pagination
                .map_or(answer.data.len(), |pages| pages.total_count),
            projects: answer.data.into_iter().map(Whole::project).collect(),
        })
    }

    pub(super) async fn curseforge_project(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Project, Error> {
        let path = format!("mods/{}", single(id)?);
        let answer = self.curseforge_get::<Whole>(&path, cancel).await?;
        Ok(answer.data.project())
    }

    pub(super) async fn curseforge_releases(
        &self,
        project: &str,
        only: Option<(&str, Option<LoaderKind>)>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        let mut all: Vec<Release> = Vec::new();
        loop {
            let mut path = format!(
                "mods/{}/files?index={}&pageSize={PAGE}",
                single(project)?,
                all.len()
            );
            if let Some((game, loader)) = only {
                path.push_str(&format!("&gameVersion={}", escaped(game)));
                if let Some(loader) = loader {
                    path.push_str(&format!("&modLoaderType={}", number(loader)));
                }
            }
            let answer = self.curseforge_get::<Vec<Listed>>(&path, cancel).await?;
            let is_empty = answer.data.is_empty();
            all.extend(answer.data.into_iter().map(Listed::release));
            let total = answer.pagination.map_or(0, |pages| pages.total_count);
            // For one version of the game the newest page is enough.
            if is_empty || all.len() >= total || only.is_some() {
                return Ok(all);
            }
        }
    }

    pub(super) async fn curseforge_release(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<Release, Error> {
        self.unless_closed(Site::CurseForge)?;
        let (project, file) = (single(&of.project)?, file_id(of)?);
        let path = format!("mods/{project}/files/{file}");
        let listed = self.curseforge_get::<Listed>(&path, cancel).await?;
        Ok(listed.data.release())
    }

    pub(super) async fn curseforge_changes(
        &self,
        of: &Item,
        cancel: &CancellationToken,
    ) -> Result<String, Error> {
        let (project, file) = (single(&of.project)?, file_id(of)?);
        let path = format!("mods/{project}/files/{file}/changelog");
        Ok(self.curseforge_get::<String>(&path, cancel).await?.data)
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
        let (files, projects) = (json!({"fileIds": ids}), json!({"modIds": projects}));
        let files = self.curseforge_ask::<Vec<Listed>>("mods/files", &files, cancel);
        let projects = self.curseforge_ask::<Vec<Whole>>("mods", &projects, cancel);
        let (files, projects) = futures_util::future::try_join(files, projects).await?;
        let kinds: HashMap<u32, Kind> = projects
            .iter()
            .filter_map(|project| Some((project.id, project.kind()?)))
            .collect();
        let pages: HashMap<u32, String> = projects
            .iter()
            .map(|project| (project.id, project.page()))
            .collect();
        let files: HashMap<u32, Listed> = files.into_iter().map(|file| (file.id, file)).collect();
        let mut closed = Vec::new();
        for Number {
            project,
            file,
            is_off,
        } in numbers
        {
            let listed = files.get(&file).ok_or_else(|| Error::NoVersion {
                what: format!("file {file} at CurseForge"),
            })?;
            let kind = kinds.get(&project).copied().unwrap_or(Kind::Mod);
            let path = format!("{}{}", kind.folder(), single(&listed.file_name)?);
            let sha1 = listed
                .sha1()
                .ok_or_else(|| Error::unreadable(&listed.file_name, "it has no checksum"))?;
            if listed.download_url.is_none() {
                closed.push((path.clone(), sha1.clone()));
            }
            let piece = Piece {
                sha1,
                size: listed.file_length,
                urls: listed.download_url.iter().cloned().collect(),
                item: Some(listed.item()),
                is_off,
                page: pages
                    .get(&project)
                    .map(|page| format!("{page}/download/{file}")),
                ..Piece::default()
            };
            // What the maker lays over his own list wins.
            pack.pieces.entry(path).or_insert(piece);
        }
        self.look_elsewhere(pack, &closed, cancel).await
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
                let is_due = |said: &&Answered| said.at + AGAIN < time::now();
                match old.get(&sha1) {
                    Some(Answered {
                        known: Some(found), ..
                    }) => drop(known.insert(sha1, found.clone())),
                    said if said.is_none_or(|said| is_due(&said)) => new.push((name, sha1)),
                    _ => {}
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
        let (question, path) = (
            json!({"fingerprints": sums}),
            format!("fingerprints/{MINECRAFT}"),
        );
        let answer = self.curseforge_ask::<Matches>(&path, &question, cancel);
        let mut found = answer.await?.exact_matches;
        // Some put a file up twice.
        found.sort_by_key(|found| found.file.id);
        let mut said = HashMap::with_capacity(new.len());
        for (sum, bytes, sha1) in new {
            // Others may have so short a sum too.
            let is_it = |file: &Listed| {
                file.file_fingerprint == Some(sum)
                    && file
                        .sha1()
                        .map_or(file.file_length == bytes, |own| own == sha1)
            };
            let found = found.iter().find(|found| is_it(&found.file));
            let found = found.map(|found| found.file.clone().known());
            known.extend(found.clone().map(|found| (sha1.clone(), found)));
            let at = time::now();
            said.insert(sha1, Answered { at, known: found });
        }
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
        if have.is_empty() {
            return Ok(HashMap::new());
        }
        let projects = json!({"modIds": have.keys().collect::<Vec<_>>()});
        let projects = self.curseforge_ask::<Vec<Whole>>("mods", &projects, cancel);
        let loaders = loader.map_or_else(Vec::new, |loader| runs_with(loader, game));
        // It counts its files upwards.
        let newer: Vec<u32> = (projects.await?.iter())
            .filter_map(|project| {
                let has = have.get(&project.id)?;
                project.newest(game, &loaders).filter(|file| file > has)
            })
            .collect();
        if newer.is_empty() {
            return Ok(HashMap::new());
        }
        let files = json!({"fileIds": newer});
        let files = self.curseforge_ask::<Vec<Listed>>("mods/files", &files, cancel);
        let files = files.await?.into_iter();
        Ok(files
            .map(|file| (file.mod_id.to_string(), file.release()))
            .collect())
    }

    /// Modrinth may have the very same file, and says itself that it may be
    /// downloaded from there.
    async fn look_elsewhere(
        &self,
        pack: &mut Pack,
        closed: &[(String, String)],
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let sha1s: Vec<String> = closed.iter().map(|(_, sha1)| sha1.clone()).collect();
        let found = match self.known(&sha1s, cancel).await {
            Ok(found) => found,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            // Then the person has a little more to do.
            Err(_) => return Ok(()),
        };
        for (path, sha1) in closed {
            if let (Some(known), Some(piece)) = (found.get(sha1), pack.pieces.get_mut(path)) {
                piece.urls = known.url.iter().cloned().collect();
            }
        }
        Ok(())
    }
}

impl Pack {
    /// Files nobody may hand out, as far as they are not on this computer
    /// already: the person has to get them from their pages.
    pub fn blocked(&self, launcher: &Launcher) -> Vec<Blocked> {
        let store = launcher.store();
        let pieces = self.pieces.iter();
        let mut known = HashSet::new();
        let missing = pieces.filter(|(_, piece)| {
            let is_blocked = piece.member.is_none() && piece.urls.is_empty();
            // One in two folders is one to get.
            is_blocked && known.insert(&piece.sha1) && !store.file(&piece.sha1).is_file()
        });
        missing
            .map(|(path, piece)| {
                let file = path.rsplit('/').next().unwrap_or(path);
                Blocked {
                    name: file.trim_end_matches(OFF).to_owned(),
                    bytes: piece.size,
                    page: piece.page.clone().unwrap_or_default(),
                    sha1: piece.sha1.clone(),
                    is_mod: is_mod(path),
                }
            })
            .collect()
    }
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
