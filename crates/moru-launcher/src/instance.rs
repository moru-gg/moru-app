//! The packs on this computer. Each has a folder with a record of what it is,
//! and beside it the game folder with mods, settings and worlds, unless that
//! is another launcher's.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::defaults::Window;
use crate::download::worker;
use crate::elsewhere::{Other, is_theirs};
use crate::error::Error;
use crate::files;
use crate::loader::LoaderVersion;
use crate::progress::{Stage, Tell, aloud};
use crate::setup::Version;
use crate::sites::Site;
use crate::swap;
use crate::time::now;
use crate::trash::Removed;
use crate::{CancellationToken, Launcher};

const FORMAT: u32 = 1;
pub(crate) const RECORD: &str = "instance.json";
const RUNS: &str = "runs.jsonl";
/// What its pack put into the game folder.
pub(crate) const BASE: &str = "base.json";
pub(crate) const GAME: &str = "game";
/// Pictures of the pack, which whoever shows it keeps here.
const LOOK: &str = "look";
/// Where whoever puts more into a game folder keeps, beside the pack's
/// record, which files those are and what was there before.
pub const SHARED: &str = "shared";
/// Long names of folders are what breaks on Windows, where a path ends after
/// 260 letters and mods bring long ones of their own.
const LONGEST_NAME: usize = 20;

/// A pack and how it is started. Where there is no value it goes by what is
/// usual ([`crate::Defaults`]).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    format: u32,
    /// The name of its folder: plain letters, whatever the pack is called.
    pub id: String,
    pub name: String,
    pub game: String,
    #[serde(default)]
    pub loader: Option<LoaderVersion>,
    /// The pack it is a version of; none for one's own.
    #[serde(default)]
    pub source: Option<Source>,
    /// Set when its game folder is another launcher's.
    #[serde(default)]
    pub place: Option<Place>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least_memory_mb: Option<u32>,
    /// It gets what its mods need, whatever all packs get.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub memory_by_mods: bool,
    /// What its maker advises.
    #[serde(default)]
    pub advised_memory_mb: Option<u32>,
    /// A Java the person chose.
    #[serde(default)]
    pub java: Option<PathBuf>,
    /// More arguments for Java, from the pack's maker: they change with its
    /// versions.
    #[serde(default)]
    pub java_args: Vec<String>,
    /// The person's, instead of those and the usual ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_java_args: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<Window>,
    /// Commands for this pack alone; an empty one is none. No file from
    /// elsewhere brings any along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub account: Option<String>,
    /// The game's language, as the game writes it: `ko_kr`.
    #[serde(default)]
    pub language: Option<String>,
    /// The one the game goes back to, after it was in another only for a
    /// translation. The mod keeps to the last one unless it is told outright.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_before: Option<String>,
    /// Translations the person chose, the first one first: files as the mod
    /// Mangchi reads them.
    #[serde(default)]
    pub translations: Vec<PathBuf>,
    /// The one of them that is from moru.gg, by what it is called there.
    #[serde(default)]
    pub choice: Option<String>,
    /// The mod's file, when it was moru that put it there.
    #[serde(default)]
    pub mangchi: Option<String>,
    /// What the person said when he was asked whether it should.
    #[serde(default)]
    pub wants_mangchi: Option<bool>,
    /// In milliseconds since 1970.
    pub created: u64,
    /// Seconds it was played in another launcher.
    #[serde(default)]
    pub played_before: u64,
    /// What a newer moru wrote and this one does not know.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// Where a pack comes from, in the words of the site.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub site: Site,
    /// The site's id for the pack; none for a file from who knows where.
    #[serde(default)]
    pub project: Option<String>,
    /// The site's id for this version of it.
    #[serde(default)]
    pub version: Option<String>,
    /// As its maker calls the pack and the version.
    pub name: String,
    pub version_name: String,
}

/// Another launcher's pack, played where it is. Its launcher's own files are
/// never touched.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub launcher: Other,
    /// What the other launcher calls its folder for the pack.
    pub home: PathBuf,
    /// The game folder in it, or the same.
    pub game: PathBuf,
}

/// Once from start to end.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Run {
    /// In milliseconds since 1970.
    pub started: u64,
    pub ended: u64,
    /// How long it took until it had a window, and until everything was
    /// loaded, in milliseconds. None of what never came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<u64>,
    /// The address of the last server it was on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default)]
    pub crashed: bool,
}

impl Run {
    /// Not when it broke off before anybody could play.
    pub fn was_played(&self) -> bool {
        self.ready.is_some() || !self.crashed
    }
}

/// All packs, and the records that nobody can read any more.
#[derive(Debug, Default)]
pub struct Instances {
    pub all: Vec<Instance>,
    pub broken: Vec<Error>,
}

impl Instance {
    /// In another language than its own nobody sees a translation, so it
    /// brings that along where nobody has chosen one for the pack. Says
    /// whether it did.
    pub(crate) fn go_into(&mut self, language: Option<&str>) -> bool {
        let Some(language) = language.filter(|_| self.language.is_none()) else {
            return false;
        };
        self.language = Some(language.to_owned());
        self.language_before = None;
        true
    }

    /// A new one, that is nowhere yet.
    pub fn new(name: &str, version: &Version) -> Result<Self, Error> {
        // Whoever looks at a pack asks for what belongs to its version.
        version.id()?;
        Ok(Self {
            format: FORMAT,
            id: new_id(name)?,
            name: name.to_owned(),
            game: version.game.clone(),
            loader: version.loader.clone(),
            source: None,
            place: None,
            group: None,
            memory_mb: None,
            least_memory_mb: None,
            memory_by_mods: false,
            advised_memory_mb: None,
            java: None,
            java_args: Vec::new(),
            own_java_args: None,
            window: None,
            before: None,
            after: None,
            variables: None,
            account: None,
            language: None,
            language_before: None,
            translations: Vec::new(),
            choice: None,
            mangchi: None,
            wants_mangchi: None,
            created: now(),
            played_before: 0,
            rest: Map::new(),
        })
    }

    pub fn version(&self) -> Version {
        Version {
            game: self.game.clone(),
            loader: self.loader.clone(),
        }
    }
}

/// Folders with what the person did in a game, not what the pack is.
const PLAYED: [&str; 12] = [
    "saves/",
    "backups/",
    "screenshots/",
    "schematics/",
    "replay_recordings/",
    "journeymap/data/",
    "xaero/",
    "XaeroWaypoints/",
    "XaeroWorldMap/",
    "Distant_Horizons_server_data/",
    ".bobby/",
    "servers.dat",
];

/// What the game leaves and makes anew.
const TRACES: [&str; 7] = [
    "logs/",
    "crash-reports/",
    "debug/",
    ".mixin.out/",
    ".cache/",
    "mangchi/",
    "hs_err_pid",
];

/// Whether a file of the game folder is something the person did or found
/// while playing.
pub(crate) fn is_played(name: &str) -> bool {
    PLAYED.iter().any(|start| name.starts_with(start))
}

pub(crate) fn is_trace(name: &str) -> bool {
    TRACES.iter().any(|start| name.starts_with(start))
}

/// Plain letters of the name and four of our own, which nobody else has.
pub(crate) fn new_id(name: &str) -> Result<String, Error> {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut id = String::with_capacity(LONGEST_NAME + 5);
    for letter in name.chars() {
        if id.len() == LONGEST_NAME {
            break;
        }
        if letter.is_ascii_alphanumeric() {
            id.push(letter.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let mut id = id.trim_end_matches('-').to_owned();
    if id.is_empty() {
        id.push_str("pack");
    }
    let mut random = [0; 4];
    getrandom::fill(&mut random).map_err(|error| Error::unreadable("random numbers", error))?;
    id.push('-');
    id.extend(random.map(|byte| char::from(LETTERS[usize::from(byte) % LETTERS.len()])));
    Ok(id)
}

impl Launcher {
    /// The folder with the homes of all packs.
    pub fn packs(&self) -> PathBuf {
        self.0.root.join("i")
    }

    /// The folder with a pack's record. `id` may come from a link somebody
    /// clicked. What lies in `look` there goes along with a copy.
    pub fn home(&self, id: &str) -> Result<PathBuf, Error> {
        files::single(id)?;
        Ok(self.packs().join(id))
    }

    /// The folder the game runs in.
    pub fn game_folder(&self, instance: &Instance) -> PathBuf {
        match &instance.place {
            Some(place) => place.game.clone(),
            None => self.packs().join(&instance.id).join(GAME),
        }
    }

    /// A pack as it is noted: what is in moru's folder is noted from there on,
    /// so that it is found when the folder is moved.
    pub(crate) fn record(&self, instance: &Instance) -> Result<Vec<u8>, Error> {
        let root = &self.0.root;
        let from_root = |path: &mut PathBuf| {
            if let Ok(rest) = path.strip_prefix(root) {
                *path = rest.to_owned();
            }
        };
        let mut noted = instance.clone();
        noted.translations.iter_mut().for_each(from_root);
        noted.java.iter_mut().for_each(from_root);
        serde_json::to_vec_pretty(&noted).map_err(|error| Error::unreadable(RECORD, error))
    }

    pub async fn instances(&self) -> Result<Instances, Error> {
        let (packs, root) = (self.packs(), self.0.root.clone());
        worker(move || {
            let mut found = Instances::default();
            let folders = match fs::read_dir(&packs) {
                Ok(folders) => folders,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(found),
                Err(error) => return Err(Error::file(packs, error)),
            };
            for folder in folders.flatten() {
                let folder_path = folder.path();
                let record = folder_path.join(RECORD);
                if !record.is_file() {
                    continue;
                }
                // Cut off in the middle of a change: first back to what it
                // was. While one is under way this does nothing.
                if swap::is_torn(&folder_path) {
                    let _ = swap::hold(&folder_path);
                }
                match read_record(&record, &root) {
                    // Who copies a folder has two of the same name.
                    Ok(mut instance) => {
                        instance.id = folder.file_name().to_string_lossy().into_owned();
                        found.all.push(instance);
                    }
                    Err(error) => found.broken.push(error),
                }
            }
            found.all.sort_by(|left, right| left.name.cmp(&right.name));
            Ok(found)
        })
        .await
    }

    pub async fn instance(&self, id: &str) -> Result<Instance, Error> {
        let (record, root) = (self.home(id)?.join(RECORD), self.0.root.clone());
        let mut instance = worker(move || read_record(&record, &root)).await?;
        instance.id = id.to_owned();
        Ok(instance)
    }

    pub async fn save(&self, instance: &Instance) -> Result<(), Error> {
        let (to, record) = (
            self.home(&instance.id)?.join(RECORD),
            self.record(instance)?,
        );
        worker(move || files::write(&to, &record)).await
    }

    /// A copy of a pack under another name in moru's own folder, also of one
    /// that another launcher has. What one played stays with the first unless
    /// `with_worlds`; what is only a trace of playing always does.
    pub async fn duplicate(
        &self,
        id: &str,
        name: &str,
        with_worlds: bool,
    ) -> Result<Instance, Error> {
        let first = self.instance(id).await?;
        let wanted = move |file: &str| with_worlds || !is_played(file);
        self.copy_pack(&first, name, wanted, &|_| {}, &CancellationToken::new())
            .await
    }

    /// A copy with those files that `wanted` says, which is never asked about
    /// mere traces of playing.
    pub(crate) async fn copy_pack(
        &self,
        first: &Instance,
        name: &str,
        wanted: impl Fn(&str) -> bool + Send + Sync + 'static,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Instance, Error> {
        let mut copy = first.clone();
        copy.id = new_id(name)?;
        name.clone_into(&mut copy.name);
        copy.created = now();
        copy.place = None;
        copy.played_before = 0;
        let _hold = self.0.store.hold()?;
        let (from, home) = (self.home(&first.id)?, self.home(&copy.id)?);
        let game = self.game_folder(first);
        let is_linked = first.place.is_some();
        let record = self.record(&copy)?;
        let stop = cancel.clone();
        aloud(tell, move |told| {
            let part = files::part(&home);
            let done = (|| {
                // What the other launcher keeps there about its own pack.
                let is_note = |name: &str| is_trace(name) || is_linked && is_theirs(name);
                let wanted = |name: &str| !is_note(name) && wanted(name);
                let each = |done: u32, of: u32| {
                    if stop.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    if done.is_multiple_of(64) || done == of {
                        told(Stage::Placing { done, of });
                    }
                    Ok(())
                };
                files::copy_folder_with(&game, &part.join(GAME), &wanted, &each)?;
                for beside in [LOOK, SHARED] {
                    let there = from.join(beside);
                    if there.is_dir() {
                        files::copy_folder(&there, &part.join(beside), &|_| true)?;
                    }
                }
                let base = from.join(BASE);
                if base.is_file() {
                    files::copy(&base, &part.join(BASE))?;
                }
                files::write(&part.join(RECORD), &record)?;
                files::rename(&part, &home).map_err(|error| Error::file(&home, error))
            })();
            if done.is_err() {
                let _ = fs::remove_dir_all(&part);
            }
            done
        })
        .await?;
        Ok(copy)
    }

    /// Takes a pack away: one of moru's own goes into the trash with its
    /// worlds, another launcher's stays where it is without what moru put in.
    pub async fn remove(&self, id: &str) -> Result<Removed, Error> {
        let instance = self.instance(id).await?;
        let folder = self.game_folder(&instance);
        if self.running(&instance).await?.is_some() {
            return Err(Error::Running { folder });
        }
        if instance.place.is_some() {
            self.take_mangchi(&instance).await?;
        }
        let home = self.home(id)?;
        self.throw_away(&instance, &home, &instance.name).await
    }

    /// Every time a pack was played, the last one at the end.
    pub async fn runs(&self, id: &str) -> Result<Vec<Run>, Error> {
        let path = self.home(id)?.join(RUNS);
        worker(move || match fs::read_to_string(&path) {
            // A line that broke off is one time less.
            Ok(text) => Ok(text
                .lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(Error::file(path, error)),
        })
        .await
    }

    /// Whether anything was played here before.
    pub(crate) fn has_played(&self) -> bool {
        let packs = fs::read_dir(self.packs()).into_iter().flatten().flatten();
        packs
            .into_iter()
            .any(|pack| pack.path().join(RUNS).is_file())
    }

    /// How long a pack was played in all.
    pub async fn played(&self, instance: &Instance) -> Result<Duration, Error> {
        let runs = self.runs(&instance.id).await?;
        let here = runs
            .iter()
            .filter(|run| run.was_played())
            .map(|run| run.ended.saturating_sub(run.started))
            .sum();
        Ok(Duration::from_secs(instance.played_before) + Duration::from_millis(here))
    }
}

fn read_record(record: &Path, root: &Path) -> Result<Instance, Error> {
    let mut instance: Instance = files::read_json(record)?;
    // One from elsewhere stays what it is.
    let there = |path: &mut PathBuf| *path = root.join(&path);
    instance.translations.iter_mut().for_each(there);
    instance.java.iter_mut().for_each(there);
    Ok(instance)
}

pub(crate) fn add_run(home: &Path, run: &Run) -> Result<(), Error> {
    use std::io::Write;
    let path = home.join(RUNS);
    let mut line = serde_json::to_string(run)
        .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
    line.push('\n');
    let file = fs::OpenOptions::new().create(true).append(true).open(&path);
    file.and_then(|mut file| file.write_all(line.as_bytes()))
        .map_err(|error| Error::file(path, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_gets_a_plain_short_name() {
        let start = |name: &str| {
            let id = new_id(name).unwrap();
            let (start, end) = id.rsplit_once('-').unwrap();
            assert_eq!(end.len(), 4);
            start.to_owned()
        };
        assert_eq!(start("All the Mods 10™"), "all-the-mods-10");
        assert_eq!(
            start("../../Prominence II [RPG]: Hasturian Era!"),
            "prominence-ii-rpg-ha"
        );
        assert_eq!(start("우리 서버"), "pack");
        assert_ne!(new_id("a").unwrap(), new_id("a").unwrap());
    }

    #[tokio::test]
    async fn a_start_that_came_to_nothing_is_no_time_played() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(crate::Config::new(folder.path(), "test")).unwrap();
        let mut pack = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        pack.played_before = 60;
        launcher.save(&pack).await.unwrap();
        let run = |seconds: u64, ready: Option<u64>, crashed| Run {
            started: 1_000,
            ended: 1_000 + seconds * 1_000,
            window: None,
            ready,
            server: None,
            crashed,
        };
        let home = launcher.home(&pack.id).unwrap();
        // One that nobody followed to its end was played all the same.
        for run in [
            run(600, Some(9_000), false),
            run(300, Some(9_000), true),
            run(30, None, false),
            run(7, None, true),
        ] {
            add_run(&home, &run).unwrap();
        }
        let played = launcher.played(&pack).await.unwrap();
        assert_eq!(played, Duration::from_secs(60 + 600 + 300 + 30));
    }

    #[tokio::test]
    async fn a_copy_has_the_pack_and_not_what_was_played() {
        let folder = tempfile::tempdir().unwrap();
        let launcher =
            Launcher::new(crate::Config::new(folder.path().join("moru"), "test")).unwrap();
        let mut first = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        let theirs = folder.path().join("theirs");
        first.place = Some(Place {
            launcher: Other::Prism,
            home: theirs.clone(),
            game: theirs.join(".minecraft"),
        });
        launcher.save(&first).await.unwrap();
        let look = launcher.home(&first.id).unwrap().join(LOOK);
        files::write(&look.join("icon.png"), b"a picture").unwrap();
        let shared = launcher.home(&first.id).unwrap().join(SHARED);
        files::write(&shared.join("receipt.json"), b"{}").unwrap();
        for name in ["mods/a.jar", "saves/World/level.dat", "logs/latest.log"] {
            files::write(&theirs.join(".minecraft").join(name), b"it").unwrap();
        }
        let copy = |worlds| launcher.duplicate(&first.id, "Again", worlds);
        let plain = copy(false).await.unwrap();
        assert_eq!(plain.place, None);
        let all = |instance: &Instance| files::all_in(&launcher.game_folder(instance));
        assert_eq!(all(&plain), ["mods/a.jar"]);
        let look = launcher.home(&plain.id).unwrap().join(LOOK);
        assert!(look.join("icon.png").is_file());
        let shared = launcher.home(&plain.id).unwrap().join(SHARED);
        assert!(shared.join("receipt.json").is_file());
        let whole = copy(true).await.unwrap();
        assert_eq!(all(&whole), ["mods/a.jar", "saves/World/level.dat"]);

        // Theirs only leaves the list.
        launcher.remove(&first.id).await.unwrap();
        let removed = launcher.remove(&plain.id).await.unwrap();
        let known = launcher.instances().await.unwrap().all;
        assert_eq!(known, [whole]);
        assert_eq!(all(&first).len(), 3);
        launcher.bring_back(&removed).await.unwrap();
        assert_eq!(all(&plain), ["mods/a.jar"]);
    }

    #[test]
    fn what_a_newer_moru_wrote_stays() {
        let version = Version::vanilla("1.21.1");
        let mut record = serde_json::to_value(Instance::new("A", &version).unwrap()).unwrap();
        record["shine"] = serde_json::json!({"on": true});
        let read: Instance = serde_json::from_value(record.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), record);
    }
}
