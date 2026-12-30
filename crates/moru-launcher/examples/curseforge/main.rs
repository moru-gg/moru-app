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

mod folder;
mod site;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use moru_launcher::{
    CancellationToken, Channel, Config, Error, Instance, Item, Kind, Launcher, LoaderKind,
    LoaderVersion, Pack, Project, Query, Release, Site, Sort, Stage, Version, Worlds,
};
use serde_json::{Value, json};

use folder::{Setting, There, Zipped, compare, sums, with_key, write_zip};
use site::{Api, Asked, Listed, about, counted, host_of, is_for_files, requests};

const REAL: &str = "https://api.curseforge.com/v1";
/// All of it, however many steps are left.
const LONGEST: Duration = Duration::from_secs(1500);
/// How long the way to moru's folder is on a PC, with a name of twenty
/// letters: `C:\Users\abcdefghijklmnopqrst\moru`.
const DEEP: usize = 34;

/// A small pack that has a new version every few weeks.
const PACK: (&str, &str) = ("396246", "Fabulously Optimized");
const MOD: (&str, &str) = ("238222", "Just Enough Items");
/// Files for 1.20.1 without a `downloadUrl`. Some have names that an address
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

    async fn search(&self, cancel: &CancellationToken) -> Result<((), String), String> {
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
                "{kind:?}: {}, for {} versions of the game, its picture {picture} from {}\n",
                project.name,
                project.games.len(),
                host_of(icon),
            );
            let wrong = [
                (!project.name.starts_with(name), "the name"),
                (project.games.is_empty(), "the versions of the game"),
                (picture != 200, "the picture"),
            ];
            if let Some((_, what)) = wrong.iter().find(|(is_wrong, _)| *is_wrong) {
                return Err(format!("{said}{what} is not right"));
            }
        }
        let find = async |query: Query| {
            let found = self.launcher.search(Site::CurseForge, &query, cancel).await;
            found.map_err(|error| told(&error))
        };
        let of = |loader| Query {
            loader: Some(loader),
            game: Some("1.20.1".to_owned()),
            sort: Sort::Downloads,
            limit: 40,
            ..Query::default()
        };
        // NeoForge 1.20.1 runs Forge's mods too, so it is asked for both.
        let both = find(of(LoaderKind::NeoForge)).await?;
        let forge = find(of(LoaderKind::Forge)).await?;
        let runs = |project: &&Project| {
            let mut loaders = project.loaders.iter();
            loaders.any(|loader| matches!(loader, LoaderKind::Forge | LoaderKind::NeoForge))
        };
        let runs = both.projects.iter().filter(runs).count();
        said += &format!(
            "Mods for NeoForge 1.20.1: {}, of the first {} run {runs}; for Forge alone: {}\n",
            both.total,
            both.projects.len(),
            forge.total
        );
        if both.total < forge.total || both.projects.is_empty() || runs < both.projects.len() {
            return Err(format!("{said}that is not right"));
        }
        for kind in [Kind::ResourcePack, Kind::Shader, Kind::DataPack] {
            let query = Query {
                kind,
                limit: 1,
                ..Query::default()
            };
            let total = find(query).await?.total;
            said += &format!("{kind:?}: {total}\n");
            if total == 0 {
                return Err(said);
            }
        }
        Ok(((), said))
    }

    async fn releases(&self, cancel: &CancellationToken) -> Result<(Vec<Release>, String), String> {
        let releases = self.launcher.releases(Site::CurseForge, PACK.0, cancel);
        let releases = releases.await.map_err(|error| told(&error))?;
        let finished = releases
            .iter()
            .filter(|release| release.channel == Channel::Release);
        let said = format!(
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
                self.api.numbers(&by_hand)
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

    async fn pack(&self, cancel: &CancellationToken) -> Result<(Brought, String), String> {
        let (releases, all) = self.releases(cancel).await?;
        let (old, new) = neighbours(&releases).ok_or("no two versions follow each other")?;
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
            "{all}\n{} for {}: {} files, {:.1} MB, each with the checksum that CurseForge gives\n{}",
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
        let begun = self.launcher.begin_new("By numbers", &pack, None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, listed) = self.is_whole(&id).await?;
        let closed: Vec<_> = listed.iter().filter(|file| file.host.is_none()).collect();
        let mut from = self.launcher.asked();
        from.retain(|what, count| {
            *count -= before.get(what).copied().unwrap_or(0);
            *count > 0
        });
        // A file that was sent on counts where it came from in the end.
        let came = |is_it: &dyn Fn(&str) -> bool| -> usize {
            let came = from
                .iter()
                .filter(|((host, status), _)| matches!(status, 200 | 206) && is_it(host));
            came.map(|(_, count)| *count as usize).sum()
        };
        let modrinth = came(&|host| host == "cdn.modrinth.com").min(closed.len());
        let here = came(&|host| is_for_files(host, &self.api.origin));
        let made = here.saturating_sub(listed.len() - closed.len());
        // Of what came there not all has to be right.
        let made = made.min(closed.len() - modrinth);
        let mut said = format!(
            "all {} files came, and nobody was asked for one\n\
             {} without a downloadUrl: {made} came from the address made of their numbers, \
             {modrinth} from Modrinth, {} from this computer\n{}\nasked: {}",
            there.files,
            closed.len(),
            closed.len().saturating_sub(made + modrinth),
            about(&listed),
            requests(&from)
        );
        if made < closed.len() {
            for file in &closed {
                let status = self.api.made_address(file).await;
                said += &format!("\nthe address made for {}: {status}", file.id);
            }
        }
        let game = self.launcher.game_folder(&self.instance(&id).await?);
        if closed.is_empty() && ids.len() > OLD.len() {
            return Err(format!(
                "{said}\nevery one has a downloadUrl by now: take others"
            ));
        }
        Ok((game, said))
    }

    async fn zip(&self, of: &Brought, cancel: &CancellationToken) -> Result<((), String), String> {
        let path = self.root.join("downloaded.zip");
        std::fs::copy(&of.zip, &path).map_err(|error| error.to_string())?;
        let pack = self.launcher.open_file(&path, cancel).await;
        let pack = pack.map_err(|error| told(&error))?;
        let begun = self.launcher.begin_new(&pack.source.name, &pack, None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, _) = self.is_whole(&id).await?;
        let said = format!(
            "{} {}: {} files, each with its checksum",
            pack.source.name, pack.source.version_name, there.files,
        );
        Ok(((), said))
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
            return Err("the setting was lost".to_owned());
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
            let folder = |name: &&String| name.split('/').next().unwrap_or_default().to_owned();
            return Err(format!(
                "after the way back not all is as before: {}",
                counted(others.iter().map(folder))
            ));
        }
        let said = format!(
            "{} to {}: {} mods newer, {} more, {} fewer; {} files with their checksums\n\
             kept: a world, an own mod, a line in one of its settings files\n\
             back: all {} files are as before",
            of.old.name,
            of.new.name,
            preview.updates.len(),
            preview.adds.len(),
            preview.drops.len(),
            there.files,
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

    async fn whole(
        &self,
        (project, name): (&str, &str),
        cancel: &CancellationToken,
    ) -> Result<((), String), String> {
        let releases = self.launcher.releases(Site::CurseForge, project, cancel);
        let releases = releases.await.map_err(|error| told(&error))?;
        let finished = |release: &&Release| release.channel == Channel::Release;
        let release = releases.iter().find(finished).ok_or("no version")?;
        let begun = self
            .launcher
            .begin_release(name, release, Some("ko_kr"), None);
        let id = begun.await.map_err(|error| told(&error))?.id;
        self.go_on(&id, cancel).await?;
        let (there, listed) = self.is_whole(&id).await?;
        let said = format!(
            "{name} {}: {} files, {:.1} MB, each with its checksum\n{}",
            release.name,
            there.files,
            there.bytes as f64 / 1e6,
            about(&listed)
        );
        Ok(((), said))
    }

    async fn apart(&self, cancel: &CancellationToken) -> Result<((), String), String> {
        let query = Query {
            kind: Kind::Modpack,
            sort: Sort::Downloads,
            limit: 50,
            ..Query::default()
        };
        let found = self.launcher.search(Site::CurseForge, &query, cancel).await;
        let found = found.map_err(|error| told(&error))?;
        let fabric = Query {
            loader: Some(LoaderKind::Fabric),
            limit: 40,
            ..query
        };
        let only = self
            .launcher
            .search(Site::CurseForge, &fabric, cancel)
            .await;
        let only = only.map_err(|error| told(&error))?;
        let others = only.projects.iter().filter(|project| {
            !project.loaders.is_empty() && !project.loaders.contains(&LoaderKind::Fabric)
        });
        let mut said = format!(
            "packs for Fabric and no version: {} of {}, {} of them say other loaders only\n",
            only.projects.len(),
            only.total,
            others.count()
        );
        let newest = self.launcher.newest(&found.projects, cancel).await;
        let newest = newest.map_err(|error| told(&error))?;
        let is_it = [
            "Better MC [FORGE] BMC4",
            "Better MC [NEOFORGE] BMC5",
            "Fear Nightfall",
            "Beyond Depth",
        ];
        for project in &found.projects {
            let Some(release) = newest.get(&project.id) else {
                continue;
            };
            if !is_it.iter().any(|name| project.name.starts_with(name)) {
                continue;
            }
            let opened = self
                .launcher
                .open_release(&release.item, &|_| {}, cancel)
                .await;
            let pack = opened.map_err(|error| told(&error))?;
            let id = release.item.version.as_deref().unwrap_or_default();
            let listed = self.api.files(&[id.parse().unwrap_or(0)]).await?;
            let sha1 = listed.first().and_then(|file| file.sha1.clone());
            let zip = self.launcher.store().file(&sha1.unwrap_or_default());
            let zip = std::fs::read(&zip).map_err(|error| error.to_string())?;
            said += &format!("{}: {} mods; {}\n", project.name, pack.mods(), form(&zip));
        }
        Ok(((), said))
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
        // The second time it doesn't even ask.
        let is_right = said.iter().all(|error| error.code() == "key-refused");
        let asked: u32 = launcher.asked().values().sum();
        let modrinth = launcher.search(Site::Modrinth, &query, cancel).await;
        let modrinth = modrinth.map_err(|error| format!("Modrinth stops too: {error}"))?;
        let said = format!(
            "{}\nafter two tries it was asked {asked} times\nModrinth goes on: {} found",
            told(&said[0]),
            modrinth.total
        );
        if is_right && asked == 1 && modrinth.total > 0 {
            Ok(((), said))
        } else {
            Err(said)
        }
    }
}

/// How a ZIP is put together.
fn form(zip: &[u8]) -> String {
    let short = |at: usize| {
        zip.get(at..at + 2)
            .map_or(0, |two| u16::from_le_bytes([two[0], two[1]]))
    };
    let long = |at: usize| u32::from(short(at)) | u32::from(short(at + 2)) << 16;
    let find = |what: &[u8]| zip.windows(4).rposition(|four| four == what);
    let Some(end) = find(b"PK\x05\x06") else {
        return format!("{} bytes and no end", zip.len());
    };
    let mut said = format!(
        "{} bytes, the end at {end}, {} entries, their list of {} bytes at {}, a comment of {}, \
         {} bytes behind that, a large end {}",
        zip.len(),
        short(end + 10),
        long(end + 12),
        long(end + 16),
        short(end + 20),
        zip.len() as i64 - end as i64 - 22 - i64::from(short(end + 20)),
        find(b"PK\x06\x07").is_some()
    );
    let mut at = long(end + 16) as usize;
    let mut methods: Vec<String> = Vec::new();
    for _ in 0..short(end + 10) {
        if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
            said += &format!("; no entry at {at}");
            break;
        }
        let name = short(at + 28) as usize;
        let text = String::from_utf8_lossy(zip.get(at + 46..at + 46 + name).unwrap_or_default());
        methods.push(format!("method {}", short(at + 10)));
        if text.contains("manifest.json") && !text.contains("overrides") {
            let own = long(at + 42) as usize;
            said += &format!(
                "; {text}: flags {:#x}, method {}, {} of {} bytes at {own}, its head {:?} with a \
                 name of {} and {} more",
                short(at + 8),
                short(at + 10),
                long(at + 20),
                long(at + 24),
                zip.get(own..own + 4),
                short(own + 26),
                short(own + 28)
            );
        }
        at += 46 + name + usize::from(short(at + 30)) + usize::from(short(at + 32));
    }
    format!("{said}; {}", counted(methods))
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

fn config(root: &Path, key: &str, origin: Option<&str>) -> Config {
    Config {
        curseforge_key: Some(key.to_owned()),
        curseforge: origin.map(str::to_owned),
        ..Config::new(root, "moru-gg/moru-app/tests (moru.gg)")
    }
}

fn new_folder() -> PathBuf {
    let within = std::env::var_os("RUNNER_TEMP").map(PathBuf::from);
    let within = within.unwrap_or_else(std::env::temp_dir);
    let name = format!("모루 {}", std::process::id());
    let rest = DEEP.saturating_sub(within.to_string_lossy().chars().count() + 1);
    within.join(format!("{name:-<rest$}"))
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
    let root = own.clone().unwrap_or_else(new_folder);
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
    let search = async |cancel: &_| trial.search(cancel).await;
    trial.step(2, "search", 60, search).await;
    let work = async |cancel: &_| trial.pack(cancel).await;
    let what = "a pack from beginning to end";
    let pack = trial.step(3, what, 200, work).await;
    let after = [
        (4, "files without a downloadUrl"),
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

    if origin.is_none() {
        let work = async |cancel: &_| trial.apart(cancel).await;
        trial
            .step(9, "packs without a list from afar", 180, work)
            .await;
        let pack = ("1134605", "Beyond Depth");
        let work = async |cancel: &_| trial.whole(pack, cancel).await;
        let what = "a large pack from beginning to end";
        trial.step(10, what, 600, work).await;
    }

    let (files, found, longest) = with_key(root, key);
    if found > 0 {
        IS_RED.store(true, Relaxed);
    }
    let sign = if found > 0 { "NO" } else { "ok" };
    say(&format!("{sign:4} the key is in {found} of {files} files"));
    say(&format!(
        "     the longest way to one of them has {longest} letters"
    ));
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
