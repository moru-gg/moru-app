//! Does with the real CurseForge what the app does with it, without a window:
//!
//! ```text
//! MORU_CURSEFORGE_KEY_FILE=<a file with a key in it> curseforge [<folder>]
//! ```
//!
//! Each step says what it tried, how much of it came and how long it took. It
//! says nothing else: no key, no header, no address with a query. A step that
//! goes wrong does not keep the others from being tried.
//!
//! It ends with 0 when all of it was right, with 1 when something was not and
//! with 2 when there is no key. The folder is where the packs go. Without one
//! they go to a new one that is removed in the end.
//!
//! `MORU_CURSEFORGE` is the address of somebody who answers as CurseForge
//! does, to try this program itself.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use moru_core::archive::Archive;
use moru_launcher::{
    CancellationToken, Channel, Config, Error, Instance, Item, Kind, Launcher, LoaderKind,
    LoaderVersion, Pack, Query, Release, Site, Stage, Version, Worlds,
};
use reqwest::header::HeaderValue;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

const REAL: &str = "https://api.curseforge.com/v1";
/// All of it, however many steps are left.
const LONGEST: Duration = Duration::from_secs(360);

/// A small pack that has a new version every few weeks.
const PACK: (&str, &str) = ("396246", "Fabulously Optimized");
const MOD: (&str, &str) = ("238222", "Just Enough Items");
/// Files for 1.20.1 whose makers have switched downloads by others off, so
/// that CurseForge gives no address for them. Some have names that an address
/// cannot have as they are, the last is a resource pack.
const CLOSED: [u32; 8] = [
    6_615_082, 6_931_667, 8_786_001, 8_796_589, 5_133_720, 6_863_220, 7_554_859, 5_918_840,
];
/// Old files of mods for 1.20.1 that have newer ones. Modrinth doesn't have
/// the first three.
const OLD: [u32; 4] = [5_470_032, 4_711_435, 4_691_510, 4_911_084];
const OLD_ONLY_HERE: usize = 3;

static KEY: LazyLock<Option<String>> = LazyLock::new(|| {
    let file = std::env::var_os("MORU_CURSEFORGE_KEY_FILE")?;
    let key = std::fs::read_to_string(file).ok()?;
    Some(key.trim().to_owned()).filter(|key| key.len() > 3)
});
static IS_RED: AtomicBool = AtomicBool::new(false);

/// The only way out for any text.
fn say(text: &str) {
    if KEY.as_ref().is_some_and(|key| text.contains(key.as_str())) {
        IS_RED.store(true, Relaxed);
        println!("     (a line is left out: the key was in it)");
        return;
    }
    println!("{text}");
}

type Asked = BTreeMap<(String, u16), u32>;

/// What this program asks by itself, to hold what the launcher does against
/// what CurseForge says.
struct Api {
    http: reqwest::Client,
    origin: String,
    key: HeaderValue,
    asked: Mutex<Asked>,
}

impl Api {
    fn new(origin: &str, key: &str) -> Result<Self, String> {
        let bad = |what: &str| format!("the {what} cannot be used");
        let mut key = HeaderValue::from_str(key).map_err(|_| bad("key"))?;
        key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build();
        Ok(Self {
            http: http.map_err(|_| bad("network"))?,
            origin: origin.to_owned(),
            key,
            asked: Mutex::default(),
        })
    }

    async fn ask(&self, path: &str, question: Option<Value>) -> Result<(u16, Value), String> {
        let url = format!("{}/{path}", self.origin);
        let request = match question {
            Some(question) => self
                .http
                .post(&url)
                .header("content-type", "application/json")
                .body(question.to_string()),
            None => self.http.get(&url),
        };
        let answer = request.header("x-api-key", self.key.clone()).send().await;
        let status = answer.as_ref().map_or(0, |answer| answer.status().as_u16());
        let host = host_of(&self.origin);
        *self
            .asked
            .lock()
            .unwrap()
            .entry((host, status))
            .or_default() += 1;
        let body = match answer {
            Ok(answer) => answer.bytes().await.unwrap_or_default(),
            Err(_) => return Err("nobody answered".to_owned()),
        };
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// What it says of these files.
    async fn files(&self, ids: &[u32]) -> Result<Vec<Listed>, String> {
        let question = json!({ "fileIds": ids });
        let (status, answer) = self.ask("mods/files", Some(question)).await?;
        let Some(all) = answer["data"].as_array().filter(|_| status == 200) else {
            return Err(format!("the list of files was answered with {status}"));
        };
        Ok(all.iter().map(Listed::read).collect())
    }
}

/// A file as CurseForge lists it.
struct Listed {
    id: u32,
    project: u32,
    name: String,
    bytes: u64,
    sha1: Option<String>,
    has_other_sum: bool,
    /// The host of its address, when it gives one.
    host: Option<String>,
}

impl Listed {
    fn read(file: &Value) -> Self {
        let number = |name: &str| file[name].as_u64().unwrap_or(0);
        let hashes = file["hashes"].as_array().into_iter().flatten();
        let hash = |algo: u64| {
            let mut hashes = hashes.clone().filter(|hash| hash["algo"] == algo);
            hashes.find_map(|hash| Some(hash["value"].as_str()?.to_ascii_lowercase()))
        };
        Self {
            id: number("id") as u32,
            project: number("modId") as u32,
            name: file["fileName"].as_str().unwrap_or_default().to_owned(),
            bytes: number("fileLength"),
            sha1: hash(1),
            has_other_sum: hash(2).is_some() || file["fileFingerprint"].as_u64().is_some(),
            host: file["downloadUrl"].as_str().map(host_of),
        }
    }
}

fn host_of(url: &str) -> String {
    let site = url.split_once("://").map_or(url, |(_, rest)| rest);
    site.split('/').next().unwrap_or_default().to_owned()
}

/// How often each of these is there, as `3 a, 1 b`.
fn counted<T: Ord + std::fmt::Display>(all: impl IntoIterator<Item = T>) -> String {
    let mut counts: BTreeMap<T, u32> = BTreeMap::new();
    for one in all {
        *counts.entry(one).or_default() += 1;
    }
    let counts: Vec<_> = counts.iter().map(|(one, n)| format!("{n} {one}")).collect();
    if counts.is_empty() {
        "none".to_owned()
    } else {
        counts.join(", ")
    }
}

/// The SHA-1 of everything in a folder, by its path from there on.
fn sums(folder: &Path) -> BTreeMap<String, String> {
    fn walk(folder: &Path, name: &str, all: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = format!("{name}{}", entry.file_name().to_string_lossy());
            if path.is_dir() {
                walk(&path, &format!("{name}/"), all);
            } else if let Ok(bytes) = std::fs::read(&path) {
                all.insert(name, hex(&Sha1::digest(&bytes)));
            }
        }
    }
    let mut all = BTreeMap::new();
    walk(folder, "", &mut all);
    all
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the ZIP of a pack says: the numbers of its files, and what it brings
/// along itself.
struct Zipped {
    ids: Vec<u32>,
    brings: BTreeSet<String>,
}

impl Zipped {
    fn read(path: &Path) -> Result<Self, String> {
        let bad = |what: &str| format!("the pack's ZIP: {what}");
        let mut zip = Archive::open(path).map_err(|_| bad("it cannot be opened"))?;
        let manifest = zip.read("manifest.json").ok().flatten();
        let manifest: Value = manifest
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| bad("it has no manifest"))?;
        let files = manifest["files"].as_array().into_iter().flatten();
        let ids = files.filter_map(|file| file["fileID"].as_u64());
        let folder = manifest["overrides"].as_str().unwrap_or("overrides");
        let folder = format!("{folder}/");
        let mut brings = BTreeSet::new();
        for name in zip.names() {
            let name = name
                .strip_prefix(&folder)
                .filter(|name| !name.ends_with('/'));
            brings.extend(name.map(str::to_owned));
        }
        Ok(Self {
            ids: ids.map(|id| id as u32).collect(),
            brings,
        })
    }
}

/// How much of what is listed lies in a pack's folder, byte for byte.
struct There {
    files: usize,
    bytes: u64,
}

fn compare(game: &Path, listed: &[Listed], brings: &Zipped) -> Result<There, String> {
    let sums = sums(game);
    let folders = ["mods", "resourcepacks", "shaderpacks", "datapacks"];
    let mut wrong = Vec::new();
    let mut there = There { files: 0, bytes: 0 };
    for file in listed {
        // What a maker lays over his own list wins.
        if folders
            .iter()
            .any(|folder| brings.brings.contains(&format!("{folder}/{}", file.name)))
        {
            continue;
        }
        let mut found = folders.iter().flat_map(|folder| {
            let name = format!("{folder}/{}", file.name);
            let off = format!("{name}.disabled");
            [sums.get(&name), sums.get(&off)].into_iter().flatten()
        });
        let is_right = match &file.sha1 {
            Some(sha1) => found.any(|sum| sum == sha1),
            None => found.next().is_some(),
        };
        if is_right {
            there.files += 1;
            there.bytes += file.bytes;
        } else {
            wrong.push(file.name.as_str());
        }
    }
    if wrong.is_empty() {
        return Ok(there);
    }
    Err(format!(
        "{} of {} files are missing or are others: {}",
        wrong.len(),
        listed.len(),
        wrong[..wrong.len().min(5)].join(", ")
    ))
}

/// Everything the steps share.
struct Trial {
    api: Api,
    launcher: Launcher,
    root: PathBuf,
    ends: Instant,
}

/// A pack that was brought in.
struct Brought {
    id: String,
    old: Release,
    new: Release,
    zip: PathBuf,
}

fn told(error: &Error) -> String {
    // An address in it has no query, and there is no other way to a key.
    error.to_string()
}

impl Trial {
    fn asked(&self) -> Asked {
        let mut all = self.api.asked.lock().unwrap().clone();
        for (what, count) in self.launcher.asked() {
            *all.entry(what).or_default() += count;
        }
        all
    }

    /// Tries something for so many seconds.
    async fn step<T>(
        &self,
        number: u32,
        what: &str,
        seconds: u64,
        work: impl AsyncFnOnce(&CancellationToken) -> Result<(T, String), String>,
    ) -> Option<T> {
        let cancel = CancellationToken::new();
        let (began, before) = (Instant::now(), self.asked().values().sum::<u32>());
        let left = self.ends.saturating_duration_since(began);
        let limit = Duration::from_secs(seconds).min(left);
        let done = tokio::time::timeout(limit, work(&cancel)).await;
        cancel.cancel();
        let done = done.unwrap_or_else(|_| Err(format!("not through in {} s", limit.as_secs())));
        let took = began.elapsed().as_secs_f64();
        let asked = self.asked().values().sum::<u32>() - before;
        let (sign, said, value) = match done {
            Ok((value, said)) => ("ok", said, Some(value)),
            Err(said) => {
                IS_RED.store(true, Relaxed);
                ("NO", said, None)
            }
        };
        say(&format!(
            "{sign:4} {number} {what} ({took:.1} s, {asked} requests)"
        ));
        for line in said.lines() {
            say(&format!("       {line}"));
        }
        value
    }

    fn left_out(number: u32, what: &str, needs: u32) {
        IS_RED.store(true, Relaxed);
        say(&format!("NO   {number} {what}: it needs {needs}"));
    }

    async fn key(&self) -> Result<((), String), String> {
        let (status, _) = self.api.ask("games/432", None).await?;
        let said = format!("CurseForge answers with {status}");
        if status == 200 {
            Ok(((), said))
        } else {
            Err(said)
        }
    }

    async fn search(&self, cancel: &CancellationToken) -> Result<(Vec<Release>, String), String> {
        let mut said = String::new();
        for (kind, (id, name)) in [(Kind::Modpack, PACK), (Kind::Mod, MOD)] {
            let query = Query {
                words: name.to_owned(),
                kind,
                limit: 10,
                ..Query::default()
            };
            let found = self.launcher.search(Site::CurseForge, &query, cancel).await;
            let found = found.map_err(|error| told(&error))?;
            let project = found.projects.iter().find(|project| project.id == id);
            let Some(project) = project else {
                return Err(format!(
                    "{name} is not among the first {} of {}",
                    found.projects.len(),
                    found.total
                ));
            };
            let icon = project.icon.as_deref().unwrap_or_default();
            let picture = self.api.http.get(icon).send().await;
            let picture = picture.map_or(0, |answer| answer.status().as_u16());
            said += &format!(
                "{kind:?}: {} by {}, for {} versions of the game, its picture {picture} from {}\n",
                project.name,
                project.author,
                project.games.len(),
                host_of(icon),
            );
            if project.name != name || project.games.is_empty() || picture != 200 {
                return Err(said);
            }
        }
        let releases = self.launcher.releases(Site::CurseForge, PACK.0, cancel);
        let releases = releases.await.map_err(|error| told(&error))?;
        let finished = releases
            .iter()
            .filter(|release| release.channel == Channel::Release);
        said += &format!(
            "{} has {} versions, {} of them finished",
            PACK.1,
            releases.len(),
            finished.count()
        );
        Ok((releases, said))
    }

    /// Gets what is noted for a pack. Nobody is there who could get a file by
    /// hand, so whoever asks for that is wrong.
    async fn go_on(&self, id: &str, cancel: &CancellationToken) -> Result<(), String> {
        let by_hand: Mutex<Vec<String>> = Mutex::default();
        let tell = |stage: Stage| {
            if let Stage::ByHand(files) = stage {
                let files = files.iter().filter(|file| !file.is_here);
                *by_hand.lock().unwrap() = files.map(|file| file.file.name.clone()).collect();
                cancel.cancel();
            }
        };
        let done = self.launcher.go_on(id, &tell, cancel).await;
        let by_hand = by_hand.into_inner().unwrap();
        if !by_hand.is_empty() {
            return Err(format!(
                "a person is asked for {} files: {}",
                by_hand.len(),
                by_hand.join(", ")
            ));
        }
        done.map_err(|error| told(&error))
    }

    /// The file a pack came in.
    fn zip_of(&self, id: &str) -> Result<PathBuf, String> {
        let bad = || "the pack's own file is not noted".to_owned();
        let home = self.launcher.home(id).map_err(|error| told(&error))?;
        let base = std::fs::read(home.join("base.json")).map_err(|_| bad())?;
        let base: Value = serde_json::from_slice(&base).map_err(|_| bad())?;
        let sha1 = base["archive"].as_str().ok_or_else(bad)?;
        Ok(self.launcher.store().file(sha1))
    }

    async fn instance(&self, id: &str) -> Result<Instance, String> {
        let instance = self.launcher.instance(id).await;
        instance.map_err(|error| told(&error))
    }

    /// Whether a pack has all files of its version, as CurseForge lists them.
    async fn is_whole(&self, id: &str) -> Result<(There, Vec<Listed>), String> {
        let zip = Zipped::read(&self.zip_of(id)?)?;
        let listed = self.api.files(&zip.ids).await?;
        if listed.len() != zip.ids.len() {
            return Err(format!(
                "CurseForge knows {} of its {} files",
                listed.len(),
                zip.ids.len()
            ));
        }
        let game = self.launcher.game_folder(&self.instance(id).await?);
        Ok((compare(&game, &listed, &zip)?, listed))
    }

    async fn pack(
        &self,
        releases: &[Release],
        cancel: &CancellationToken,
    ) -> Result<(Brought, String), String> {
        let (old, new) = neighbours(releases).ok_or("no two versions follow each other")?;
        let begun = self
            .launcher
            .begin_release(PACK.1, &old, Some("ko_kr"), None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, listed) = self.is_whole(&id).await?;
        let instance = self.instance(&id).await?;
        let source = instance.source.as_ref();
        if source.and_then(|source| source.version.as_ref()) != old.item.version.as_ref() {
            return Err("it doesn't know which version it is".to_owned());
        }
        let said = format!(
            "{} for {}: {} files, {:.1} MB, each with the checksum that CurseForge gives\n{}",
            old.name,
            old.games.join(", "),
            there.files,
            there.bytes as f64 / 1e6,
            about(&listed)
        );
        let zip = self.zip_of(&id)?;
        Ok((Brought { id, old, new, zip }, said))
    }

    /// A pack of these files, as somebody who has their numbers could make it.
    async fn made(
        &self,
        ids: &[u32],
        version: &Version,
        cancel: &CancellationToken,
    ) -> Result<(PathBuf, String), String> {
        let listed = self.api.files(ids).await?;
        let files: Vec<_> = listed
            .iter()
            .map(|file| json!({"projectID": file.project, "fileID": file.id, "required": true}))
            .collect();
        let loader = version.loader.as_ref().ok_or("no loader")?;
        let kind = format!("{:?}", loader.kind).to_lowercase();
        let loader = json!({"id": format!("{kind}-{}", loader.version), "primary": true});
        let manifest = json!({
            "manifestType": "minecraftModpack", "manifestVersion": 1, "name": "By numbers",
            "version": "1", "author": "", "files": files, "overrides": "overrides",
            "minecraft": {"version": version.game, "modLoaders": [loader]},
        });
        let path = self.root.join(format!("{}-files.zip", ids.len()));
        write_zip(&path, &manifest.to_string()).map_err(|error| error.to_string())?;

        let before = self.launcher.asked();
        let pack = self.launcher.open_file(&path, cancel).await;
        let pack = pack.map_err(|error| told(&error))?;
        let by_hand = pack.blocked(&self.launcher).len();
        let begun = self.launcher.begin_new("By numbers", &pack, None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, listed) = self.is_whole(&id).await?;
        let closed = listed.iter().filter(|file| file.host.is_none()).count();
        let mut from = self.launcher.asked();
        from.retain(|what, count| {
            *count -= before.get(what).copied().unwrap_or(0);
            *count > 0
        });
        let said = format!(
            "{closed} of {} files without an address, all {} came, nobody was asked\n\
             before it began {by_hand} of them had to be got by hand\n{}\nasked: {}",
            listed.len(),
            there.files,
            about(&listed),
            requests(&from)
        );
        let game = self.launcher.game_folder(&self.instance(&id).await?);
        if closed == 0 && ids.len() > OLD.len() {
            return Err(format!(
                "{said}\nevery one has an address by now: take others"
            ));
        }
        Ok((game, said))
    }

    async fn zip(&self, of: &Brought, cancel: &CancellationToken) -> Result<((), String), String> {
        let path = self.root.join("downloaded.zip");
        std::fs::copy(&of.zip, &path).map_err(|error| error.to_string())?;
        let pack = self.launcher.open_file(&path, cancel).await;
        let mut pack = pack.map_err(|error| told(&error))?;
        self.launcher.recognize(&mut pack, cancel).await;
        let begun = self.launcher.begin_new(&pack.source.name, &pack, None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, _) = self.is_whole(&id).await?;
        let source = &pack.source;
        let is_known =
            source.project.as_deref() == Some(PACK.0) && source.version == of.old.item.version;
        let said = format!(
            "{} {}: {} files, each with its checksum\n{}",
            source.name,
            source.version_name,
            there.files,
            if is_known {
                "it is known which version of which pack that is"
            } else {
                "it is not known which version of which pack that is"
            }
        );
        if is_known { Ok(((), said)) } else { Err(said) }
    }

    /// There and back with a world, a setting and a mod of the person's own.
    async fn version(
        &self,
        of: &Brought,
        cancel: &CancellationToken,
    ) -> Result<((), String), String> {
        let id = of.id.as_str();
        let game = self.launcher.game_folder(&self.instance(id).await?);
        let own = [
            ("saves/A world/level.dat", &b"a level"[..]),
            ("saves/A world/region/r.0.0.mca", b"a region"),
            ("mods/own-1.0.jar", b"a jar of the person's"),
        ];
        for (name, bytes) in own {
            let path = game.join(name);
            let made = std::fs::create_dir_all(path.parent().unwrap_or(&game));
            made.and_then(|()| std::fs::write(&path, bytes))
                .map_err(|error| error.to_string())?;
        }
        let setting = Setting::change(&game, &Zipped::read(&of.zip)?)?;
        let before = sums(&game);

        let pack = self.launcher.open_release(&of.new.item, &|_| {}, cancel);
        let pack: Pack = pack.await.map_err(|error| told(&error))?;
        let preview = self.launcher.preview(id, &pack, cancel).await;
        let preview = preview.map_err(|error| told(&error))?;
        let begun = self.launcher.begin_change(id, &pack, Worlds::AsTheyAre);
        begun.await.map_err(|error| told(&error))?;
        self.go_on(id, cancel).await?;
        let (there, _) = self.is_whole(id).await?;
        let source = self.instance(id).await?.source;
        if source.and_then(|source| source.version) != of.new.item.version {
            return Err("it doesn't know that it is the newer version".to_owned());
        }
        for (name, bytes) in own {
            let off = game.join(format!("{name}.disabled"));
            let found = std::fs::read(game.join(name)).or_else(|_| std::fs::read(off));
            if found.ok().as_deref() != Some(bytes) {
                return Err(format!("{name} was lost on the way to the newer version"));
            }
        }
        if !setting.is_kept(&game) {
            return Err(format!("the setting in {} was lost", setting.file));
        }

        let undone = self
            .launcher
            .undo_change(id, Worlds::AsTheyAre, &|_| {}, cancel);
        undone.await.map_err(|error| told(&error))?;
        let mut after = sums(&game);
        let mut before = before;
        for all in [&mut before, &mut after] {
            // The worlds are copied before anything happens to them.
            all.retain(|name, _| !name.starts_with("backups/"));
        }
        let changed = before
            .iter()
            .filter(|(name, sum)| after.get(*name) != Some(*sum));
        let new = after.keys().filter(|name| !before.contains_key(*name));
        let others: Vec<_> = changed.map(|(name, _)| name).chain(new).collect();
        if !others.is_empty() {
            let first: Vec<_> = others.iter().take(5).map(|name| name.as_str()).collect();
            return Err(format!(
                "{} files are not as before after the way back: {}",
                others.len(),
                first.join(", ")
            ));
        }
        let said = format!(
            "{} to {}: {} mods newer, {} more, {} fewer; {} files with their checksums\n\
             kept: a world, an own mod, a setting in {}\n\
             back: all {} files are as before",
            of.old.name,
            of.new.name,
            preview.updates.len(),
            preview.adds.len(),
            preview.drops.len(),
            there.files,
            setting.file,
            before.len()
        );
        Ok(((), said))
    }

    /// Jars from nowhere, in a pack of the person's own.
    async fn loose(
        &self,
        from: Option<&Path>,
        of: &Version,
        cancel: &CancellationToken,
    ) -> Result<((), String), String> {
        let from = match from {
            Some(from) => from.to_owned(),
            None => self.made(&OLD, of, cancel).await?.0,
        };
        let version = Version {
            game: "1.20.1".to_owned(),
            loader: Some(LoaderVersion {
                kind: LoaderKind::Forge,
                version: "47.4.0".to_owned(),
            }),
        };
        let bad = |error: Error| told(&error);
        let instance = Instance::new("Loose", &version).map_err(bad)?;
        self.launcher.save(&instance).await.map_err(bad)?;
        let mods = self.launcher.game_folder(&instance).join("mods");
        let failed = |error: std::io::Error| error.to_string();
        std::fs::create_dir_all(&mods).map_err(failed)?;
        for entry in std::fs::read_dir(from.join("mods")).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            std::fs::copy(entry.path(), mods.join(entry.file_name())).map_err(failed)?;
        }
        let mut all = self
            .launcher
            .contents(&instance, Kind::Mod)
            .await
            .map_err(bad)?;
        if all.iter().any(|one| one.item.is_some()) {
            return Err("their numbers are known before anybody was asked".to_owned());
        }
        let looked = self.launcher.look_up(&instance, &mut all, cancel);
        looked.await.map_err(bad)?;
        let sites = all.iter().map(|one| match &one.item {
            Some(item) => format!("{:?}", item.site),
            None => "nobody".to_owned(),
        });
        let mut said = format!("{} jars, known by: {}\n", all.len(), counted(sites));
        let newer: Vec<_> = all.iter().filter(|one| one.update.is_some()).collect();
        let number = |item: &Item| item.version.as_ref()?.parse::<u32>().ok();
        let here = newer.iter().filter(|one| {
            let item = one.update.as_ref().map(|release| &release.item);
            item.is_some_and(|item| item.site == Site::CurseForge)
                && one
                    .item
                    .as_ref()
                    .and_then(number)
                    .is_some_and(|had| OLD.contains(&had))
        });
        let here = here.count();
        said += &format!(
            "{} have a newer version, {here} of the old ones here",
            newer.len()
        );
        if all.iter().any(|one| one.item.is_none()) || here < OLD_ONLY_HERE {
            return Err(said);
        }
        let mut puts = Vec::new();
        for one in &newer {
            let one = std::slice::from_ref(*one);
            let update = self.launcher.update(&instance, one, &|_| {}, cancel);
            puts.extend(update.await.map_err(bad)?);
        }
        let replaced = puts.iter().filter(|put| put.instead.is_some()).count();
        said += &format!("\n{replaced} were brought to it");
        if replaced < here {
            Err(said)
        } else {
            Ok(((), said))
        }
    }

    async fn wrong_key(
        &self,
        origin: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<((), String), String> {
        let config = config(&self.root.join("other"), "not-a-key", origin);
        let launcher = Launcher::new(config).map_err(|error| told(&error))?;
        let query = Query {
            words: PACK.1.to_owned(),
            limit: 1,
            ..Query::default()
        };
        let mut said = Vec::new();
        for _ in 0..2 {
            match launcher.search(Site::CurseForge, &query, cancel).await {
                Ok(_) => return Err("CurseForge answers without a good key".to_owned()),
                Err(error) => said.push(error),
            }
        }
        let asked: u32 = launcher.asked().values().sum();
        let modrinth = launcher.search(Site::Modrinth, &query, cancel).await;
        let modrinth = modrinth.map_err(|error| format!("Modrinth stops too: {error}"))?;
        let said = format!(
            "`{}`: {}\nafter two tries it was asked {asked} times\nModrinth goes on: {} found",
            said[0].code(),
            told(&said[0]),
            modrinth.total
        );
        if modrinth.total == 0 {
            Err(said)
        } else {
            Ok(((), said))
        }
    }
}

/// What CurseForge lists of some files, for whoever wrote what reads it.
fn about(listed: &[Listed]) -> String {
    let without = listed.iter().filter(|file| file.sha1.is_none());
    let (sums, others) = (
        without.clone().count(),
        without.filter(|file| file.has_other_sum).count(),
    );
    let hosts = listed.iter().map(|file| match &file.host {
        Some(host) => format!("at {host}"),
        None => "without an address".to_owned(),
    });
    format!(
        "{}; {sums} without a SHA-1, {others} of those with another sum",
        counted(hosts)
    )
}

fn requests(asked: &Asked) -> String {
    let all = asked.iter().map(|((host, status), count)| match status {
        0 => format!("{host} no answer x{count}"),
        status => format!("{host} {status} x{count}"),
    });
    let all: Vec<_> = all.collect();
    if all.is_empty() {
        "nothing".to_owned()
    } else {
        all.join(", ")
    }
}

/// A finished version and the one before it, both for the same version of the
/// game, so that the game has to come only once.
fn neighbours(releases: &[Release]) -> Option<(Release, Release)> {
    let finished: Vec<_> = releases
        .iter()
        .filter(|release| release.channel == Channel::Release)
        .collect();
    let two = finished
        .windows(2)
        .find(|two| two[0].games == two[1].games)?;
    Some((two[1].clone(), two[0].clone()))
}

/// A line in one of the pack's settings files that the person has changed.
struct Setting {
    file: String,
    line: String,
}

impl Setting {
    /// Turns the first thing off that is on.
    fn change(game: &Path, zip: &Zipped) -> Result<Self, String> {
        let names = zip.brings.iter().filter(|name| {
            let kind = name.rsplit_once('.').map(|(_, kind)| kind);
            name.starts_with("config/") && matches!(kind, Some("json" | "toml" | "properties"))
        });
        for name in names {
            let path = game.join(name);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let is_on = |line: &&str| {
                let line = line.trim_end_matches(',').trim_end();
                line.ends_with("=true") || line.ends_with("= true") || line.ends_with(": true")
            };
            let Some(line) = text.lines().find(is_on) else {
                continue;
            };
            let changed = line.replace("true", "false");
            let text = text.replacen(line, &changed, 1);
            std::fs::write(&path, text).map_err(|error| error.to_string())?;
            let line = changed.trim().trim_end_matches(',').to_owned();
            return Ok(Self {
                file: name.clone(),
                line,
            });
        }
        Err("no settings file of the pack has anything to switch off".to_owned())
    }

    fn is_kept(&self, game: &Path) -> bool {
        let text = std::fs::read_to_string(game.join(&self.file)).unwrap_or_default();
        let mut lines = text.lines().map(|line| line.trim().trim_end_matches(','));
        lines.any(|line| line == self.line)
    }
}

fn write_zip(path: &Path, manifest: &str) -> zip::result::ZipResult<()> {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path)?);
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, manifest.as_bytes())?;
    zip.finish()?;
    Ok(())
}

/// How many files below a folder have the key in them.
fn with_key(folder: &Path, key: &str) -> (usize, usize) {
    let (mut all, mut found) = (0, 0);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (more, others) = with_key(&path, key);
            (all, found) = (all + more, found + others);
        } else if let Ok(bytes) = std::fs::read(&path) {
            all += 1;
            let mut parts = bytes.windows(key.len());
            found += usize::from(parts.any(|part| part == key.as_bytes()));
        }
    }
    (all, found)
}

fn config(root: &Path, key: &str, origin: Option<&str>) -> Config {
    Config {
        curseforge_key: Some(key.to_owned()),
        curseforge: origin.map(str::to_owned),
        ..Config::new(root, "moru-gg/moru-app/tests (moru.gg)")
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    // What a panic says could have anything in it.
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map(ToString::to_string);
        say(&format!(
            "NO   it broke off at {}",
            place.unwrap_or_default()
        ));
    }));
    let Some(key) = KEY.as_deref() else {
        println!("RED: MORU_CURSEFORGE_KEY_FILE names no file with a key in it");
        return ExitCode::from(2);
    };
    let origin = std::env::var("MORU_CURSEFORGE").ok();
    let own = std::env::args_os().nth(1).map(PathBuf::from);
    let root = own.clone().unwrap_or_else(|| {
        let folder = std::env::var_os("RUNNER_TEMP").map(PathBuf::from);
        let folder = folder.unwrap_or_else(std::env::temp_dir);
        folder.join(format!("moru-curseforge-{}", std::process::id()))
    });
    let began = Instant::now();
    let failed = match try_all(&root, key, origin.as_deref()).await {
        Ok(()) => IS_RED.load(Relaxed),
        Err(error) => {
            say(&format!("NO   {error}"));
            true
        }
    };
    if own.is_none() {
        let _ = std::fs::remove_dir_all(&root);
    }
    let took = began.elapsed().as_secs();
    let whom = if origin.is_some() {
        "a stand-in"
    } else {
        "CurseForge"
    };
    say(&format!(
        "{}: {whom}, {took} s",
        if failed { "RED" } else { "GREEN" }
    ));
    ExitCode::from(u8::from(failed))
}

async fn try_all(root: &Path, key: &str, origin: Option<&str>) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(root.join("i"));
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let trial = Trial {
        api: Api::new(origin.unwrap_or(REAL), key)?,
        launcher: Launcher::new(config(root, key, origin)).map_err(|error| told(&error))?,
        root: root.to_owned(),
        ends: Instant::now() + LONGEST,
    };
    trial
        .step(1, "the key", 30, async |_| trial.key().await)
        .await;
    let what = "search";
    let releases = trial
        .step(2, what, 60, async |cancel| trial.search(cancel).await)
        .await;
    let what = "a pack from beginning to end";
    let pack = match &releases {
        Some(releases) => {
            let work = async |cancel: &_| trial.pack(releases, cancel).await;
            trial.step(3, what, 200, work).await
        }
        None => {
            Trial::left_out(3, what, 2);
            None
        }
    };
    let after = [
        (4, "files without an address"),
        (5, "a ZIP from the computer"),
        (6, "to a newer version and back"),
        (7, "newer versions of loose jars"),
    ];
    if let Some(pack) = &pack {
        let version = trial.instance(&pack.id).await?.version();
        let ids: Vec<u32> = CLOSED.into_iter().chain(OLD).collect();
        let work = async |cancel: &_| trial.made(&ids, &version, cancel).await;
        let game = trial.step(4, after[0].1, 90, work).await;
        let work = async |cancel: &_| trial.zip(pack, cancel).await;
        trial.step(5, after[1].1, 60, work).await;
        let work = async |cancel: &_| trial.version(pack, cancel).await;
        trial.step(6, after[2].1, 120, work).await;
        let work = async |cancel: &_| trial.loose(game.as_deref(), &version, cancel).await;
        trial.step(7, after[3].1, 90, work).await;
    } else {
        for (number, what) in after {
            Trial::left_out(number, what, 3);
        }
    }
    let work = async |cancel: &_| trial.wrong_key(origin, cancel).await;
    trial.step(8, "a wrong key", 60, work).await;

    let (files, found) = with_key(root, key);
    if found > 0 {
        IS_RED.store(true, Relaxed);
    }
    let sign = if found > 0 { "NO" } else { "ok" };
    say(&format!("{sign:4} the key is in {found} of {files} files"));
    let asked = trial.asked();
    say(&format!(
        "     {} requests in all, by host and status:",
        asked.values().sum::<u32>()
    ));
    for ((host, status), count) in &asked {
        say(&format!("       {host} {status}: {count}"));
    }
    Ok(())
}
