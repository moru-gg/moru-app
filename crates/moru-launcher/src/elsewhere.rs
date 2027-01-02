//! Packs other launchers have on this computer: found, read, and then played
//! where they are or copied. None of the launchers' own files is written to.

mod modrinth;
mod partly;
mod records;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::Base;
use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::{BASE, GAME, Instance, Place, RECORD, Source, is_trace};
use crate::pack::{Pieces, prism};
use crate::progress::{Stage, Tell, aloud};
use crate::setup::Version;
use crate::sites::Site;
use crate::{CancellationToken, Launcher, LoaderVersion};

pub(crate) use records::is_theirs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Other {
    CurseForge,
    Modrinth,
    Prism,
    MultiMc,
    Ftb,
    AtLauncher,
    GdLauncher,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub mods: usize,
    pub bytes: u64,
}

/// How long what was read of a pack is as good as what could be read now:
/// all that are found at once are taken in one after the other.
const JUST_READ: Duration = Duration::from_secs(10);

/// A pack of another launcher's.
#[derive(Clone, Debug)]
pub struct Theirs {
    pub place: Place,
    pub name: String,
    pub version: Version,
    pub source: Option<Source>,
    pub group: Option<String>,
    pub memory_mb: Option<u32>,
    pub java: Option<PathBuf>,
    pub java_args: Vec<String>,
    /// Seconds it was played there.
    pub played: u64,
    /// In milliseconds since 1970.
    pub last_played: Option<u64>,
    pub icon: Option<PathBuf>,
    /// Addresses its launcher had its picture from, the best one first: for
    /// when there is no `icon`.
    pub pictures: Vec<String>,
    /// The pack here that is this one.
    pub linked: Option<String>,
    /// What its launcher says that the pack brought.
    pub(crate) pieces: Pieces,
    /// As it was when this was read of it, where reading it takes a while.
    written: Option<Written>,
    read: Instant,
}

/// When a file was written, and how long it is: as long as both stay the
/// same, so does what is in it.
type Written = (SystemTime, u64);

/// What was found, and the packs nobody could make sense of.
#[derive(Debug, Default)]
pub struct Elsewhere {
    pub packs: Vec<Theirs>,
    pub broken: Vec<Error>,
}

impl Other {
    pub const ALL: [Self; 7] = [
        Self::CurseForge,
        Self::Modrinth,
        Self::Prism,
        Self::MultiMc,
        Self::Ftb,
        Self::AtLauncher,
        Self::GdLauncher,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::CurseForge => "CurseForge",
            Self::Modrinth => "Modrinth App",
            Self::Prism => "Prism Launcher",
            Self::MultiMc => "MultiMC",
            Self::Ftb => "FTB App",
            Self::AtLauncher => "ATLauncher",
            Self::GdLauncher => "GDLauncher",
        }
    }
}

impl Theirs {
    /// The same, if what it runs on can be. Its launcher only hands on what
    /// the pack says.
    fn checked(mut self) -> Result<Self, Error> {
        self.version = self.version.checked()?;
        Ok(self)
    }

    /// One without anything but what it cannot be without.
    fn new(launcher: Other, home: &Path, game: PathBuf, name: String, version: Version) -> Self {
        let folder = || {
            let name = home.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        Self {
            name: if name.trim().is_empty() {
                folder()
            } else {
                name
            },
            place: Place {
                launcher,
                home: home.to_owned(),
                game,
            },
            version,
            source: None,
            group: None,
            memory_mb: None,
            java: None,
            java_args: Vec::new(),
            played: 0,
            last_played: None,
            icon: None,
            pictures: Vec::new(),
            linked: None,
            pieces: Pieces::new(),
            written: None,
            read: Instant::now(),
        }
    }
}

/// A file that a record names by its whole way, on this computer. Any other
/// would be looked for from wherever moru runs, or on a computer that is asked
/// for it as soon as somebody looks.
fn whole(text: &str) -> Option<PathBuf> {
    // `\\?\C:\…` is on this one, too.
    let plain = text.strip_prefix(r"\\?\");
    let plain = plain.filter(|plain| plain.as_bytes().get(1) == Some(&b':'));
    let mut start = plain.unwrap_or(text).bytes().take(2);
    let is_far = start.len() == 2 && start.all(|byte| matches!(byte, b'/' | b'\\'));
    let path = PathBuf::from(text);
    (!is_far && path.is_absolute() && path.is_file()).then_some(path)
}

/// Where a system keeps what belongs to programs.
struct Folders {
    home: PathBuf,
    /// `AppData\Roaming`, `Application Support`, `.local/share`.
    data: PathBuf,
}

impl Folders {
    fn here() -> Option<Self> {
        let home = std::env::home_dir().filter(|home| home.is_absolute())?;
        let named = |name: &str| {
            let folder = std::env::var_os(name).map(PathBuf::from);
            folder.filter(|folder| folder.is_absolute())
        };
        let data = if cfg!(windows) {
            named("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming"))
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else {
            named("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"))
        };
        Some(Self { home, data })
    }

    /// The folders launchers keep their own in, as they are when nobody has
    /// changed them.
    fn roots(&self) -> Vec<PathBuf> {
        let Self { home, data } = self;
        let flatpak = |id: &str, name: &str| home.join(".var/app").join(id).join("data").join(name);
        vec![
            home.join("curseforge/minecraft"),
            home.join("Documents/curseforge/minecraft"),
            data.join("ModrinthApp"),
            data.join("com.modrinth.theseus"),
            flatpak("com.modrinth.ModrinthApp", "ModrinthApp"),
            data.join("PrismLauncher"),
            home.join("scoop/persist/prismlauncher"),
            flatpak("org.prismlauncher.PrismLauncher", "PrismLauncher"),
            data.join("multimc"),
            home.join(".ftba"),
            home.join("AppData/Local/.ftba"),
            data.join(".ftba"),
            data.join("ATLauncher"),
            data.join("atlauncher"),
            home.join("ATLauncher"),
            flatpak("com.atlauncher.ATLauncher", "ATLauncher"),
            data.join("gdlauncher_carbon/data"),
        ]
    }

    /// Where the CurseForge app says its packs are, when somebody moved them.
    /// Its settings have no name for that anyone could rely on.
    fn moved_curseforge(&self) -> Option<PathBuf> {
        fn look(value: &Value) -> Option<PathBuf> {
            match value {
                Value::String(text) => {
                    let path = Path::new(text.trim());
                    let all = [path.join("minecraft"), path.to_owned()];
                    let mut all = all.into_iter().filter(|path| path.is_absolute());
                    all.find(|path| path.join("Instances").is_dir())
                }
                Value::Array(all) => all.iter().find_map(look),
                Value::Object(all) => all.values().find_map(look),
                _ => None,
            }
        }
        look(&files::read_json(&self.data.join("CurseForge/settings.json")).ok()?)
    }
}

/// The folders with packs of the launcher that keeps its own in `root`, or
/// whatever else somebody chose there.
fn packs_of(root: &Path) -> Vec<PathBuf> {
    // By their own names: Windows and macOS find them by others too, and a
    // pack has one place.
    let named = |folder: &Path| {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let packs = entries.filter(|entry| entry.file_name().eq_ignore_ascii_case("instances"));
        packs.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    let mut all = named(root);
    all.extend(named(&root.join("minecraft")));
    all.push(root.to_owned());
    let at = |text: &str| {
        let path = Path::new(text);
        if path.is_absolute() {
            path.to_owned()
        } else {
            root.join(path)
        }
    };
    for name in ["prismlauncher.cfg", "multimc.cfg"] {
        let Ok(text) = fs::read_to_string(root.join(name)) else {
            continue;
        };
        let settings = prism::settings(&text);
        all.extend(settings.get("InstanceDir").map(|folder| at(folder)));
        let more = settings.get("AdditionalInstanceDirs");
        let more = more.and_then(|list| serde_json::from_str::<Vec<String>>(list).ok());
        all.extend(more.into_iter().flatten().map(|folder| at(&folder)));
    }
    if let Ok(settings) = files::read_json::<Value>(&root.join("storage/settings.json")) {
        all.extend(settings["instanceLocation"].as_str().map(at));
    }
    if let Some(moved) = root
        .parent()
        .map(|above| above.join("runtime_path_override"))
        && let Ok(folder) = fs::read_to_string(moved)
    {
        all.push(at(folder.trim()).join("instances"));
    }
    all
}

/// Where the CurseForge app may have its packs.
pub(crate) fn app_folders(also: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = also.to_vec();
    if let Some(folders) = Folders::here() {
        roots.extend(folders.moved_curseforge());
        roots.extend(folders.roots());
    }
    let all = roots.iter().flat_map(|root| packs_of(root));
    all.filter(|folder| folder.ends_with("Instances")).collect()
}

fn look_in(roots: &[PathBuf], known: &[Arc<Theirs>]) -> Elsewhere {
    let known = known.iter().map(|theirs| (&*theirs.place.home, &**theirs));
    let known: HashMap<_, _> = known.collect();
    let mut found = Elsewhere::default();
    let mut seen = HashSet::new();
    let (mut folders, mut read) = (Vec::new(), Vec::new());
    for root in roots {
        for packs in packs_of(root) {
            let Ok(real) = packs.canonicalize() else {
                continue;
            };
            if !seen.insert(real) {
                continue;
            }
            folders.push(packs.clone());
            let entries = fs::read_dir(&packs).into_iter().flatten().flatten();
            folders.extend(entries.map(|entry| entry.path()));
        }
        match modrinth::packs(root) {
            Ok(packs) => read.extend(packs.into_iter().map(Ok)),
            Err(error) => found.broken.push(error),
        }
    }
    let records = folders
        .par_iter()
        .filter(|folder| folder.is_dir())
        .filter_map(|folder| records::read(folder, known.get(&**folder).copied()));
    read.par_extend(records);
    for pack in read {
        match pack.and_then(Theirs::checked) {
            Ok(pack) => found.packs.push(pack),
            Err(error) => found.broken.push(error),
        }
    }
    let mut seen = HashSet::new();
    found.packs.retain(|pack| {
        let home = &pack.place.home;
        seen.insert(home.canonicalize().unwrap_or_else(|_| home.clone()))
    });
    found.packs.sort_by(|left, right| {
        let order = right.last_played.cmp(&left.last_played);
        order.then_with(|| left.name.cmp(&right.name))
    });
    found
}

/// The pack in `place` as its launcher has it now.
fn read_again(place: &Place) -> Option<Theirs> {
    if place.launcher == Other::Modrinth {
        let root = place.home.parent()?.parent()?;
        let mut all = modrinth::packs(root).ok()?.into_iter();
        let pack = all.find(|pack| pack.place.home == place.home);
        return pack?.checked().ok();
    }
    records::read(&place.home, None)?
        .and_then(Theirs::checked)
        .ok()
}

/// Whether the game in a pack certainly takes the resource pack at `file` for
/// one of its own version. Another launcher may have brought its pack to
/// another since: it is asked again, and has to say the same as moru's record.
pub fn surely_fits(instance: &Instance, file: &Path) -> bool {
    let is_still = |place: &Place| {
        let theirs = read_again(place);
        theirs.is_some_and(|theirs| theirs.version.game == instance.game)
    };
    moru_core::mcmeta::surely_fits(file, &instance.game)
        && instance.place.as_ref().is_none_or(is_still)
}

impl Launcher {
    /// All packs other launchers have, those played last first. `also` are
    /// folders the person chose: of a launcher, of its packs, or a pack.
    pub async fn elsewhere(&self, also: &[PathBuf]) -> Result<Elsewhere, Error> {
        self.elsewhere_again(also, Vec::new()).await
    }

    /// The same once more: what is `known` isn't read anew where nobody has
    /// written to it since.
    pub async fn elsewhere_again(
        &self,
        also: &[PathBuf],
        known: Vec<Arc<Theirs>>,
    ) -> Result<Elsewhere, Error> {
        let mut roots = also.to_vec();
        if let Some(folders) = Folders::here() {
            roots.extend(folders.moved_curseforge());
            roots.extend(folders.roots());
        }
        self.look_for_theirs(roots, known).await
    }

    pub(crate) async fn look_for_theirs(
        &self,
        roots: Vec<PathBuf>,
        known: Vec<Arc<Theirs>>,
    ) -> Result<Elsewhere, Error> {
        let here = self.instances().await?.all;
        worker(move || {
            let mut found = look_in(&roots, &known);
            for pack in &mut found.packs {
                let mut here = here.iter();
                let linked = here.find(|here| here.place.as_ref() == Some(&pack.place));
                pack.linked = linked.map(|here| here.id.clone());
            }
            Ok(found)
        })
        .await
    }

    /// How many mods a pack has, and how much of the disk it takes. Every file
    /// of it is looked at for that.
    pub async fn weigh(&self, theirs: &Theirs) -> Weight {
        let game = theirs.place.game.clone();
        worker(move || Weight {
            mods: crate::swap::mods(&game).len(),
            bytes: crate::worlds::size(&game),
        })
        .await
    }

    /// Takes a pack into moru's list, played where it is. Nothing is copied.
    pub async fn link(&self, theirs: &Theirs) -> Result<Instance, Error> {
        let theirs = as_it_is(theirs).await;
        let mut instance = instance_of(&theirs)?;
        instance.place = Some(theirs.place);
        let base = Base::partial(theirs.pieces);
        let home = self.home(&instance.id)?;
        worker(move || base.write(&home)).await?;
        self.save(&instance).await?;
        Ok(instance)
    }

    /// Copies a pack into moru's own folder, with its worlds. Theirs stays as
    /// it is.
    pub async fn copy(
        &self,
        theirs: &Theirs,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Instance, Error> {
        let theirs = as_it_is(theirs).await;
        let instance = instance_of(&theirs)?;
        let home = self.home(&instance.id)?;
        let from = theirs.place.game;
        let mut base = Base::partial(theirs.pieces);
        let stop = cancel.clone();
        let record = self.record(&instance)?;
        aloud(tell, move |told| {
            let part = files::part(&home);
            let done = (|| {
                let all: Vec<String> = files::all_in(&from)
                    .into_iter()
                    .filter(|name| !is_trace(name) && !is_theirs(name))
                    .collect();
                let (count, of) = (AtomicU32::new(0), all.len() as u32);
                let game = part.join(GAME);
                fs::create_dir_all(&game).map_err(|error| Error::file(&game, error))?;
                all.par_iter().try_for_each(|name| {
                    if stop.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    files::copy_with_time(&from.join(name), &game.join(name))?;
                    let done = count.fetch_add(1, Relaxed) + 1;
                    if done.is_multiple_of(64) || done == of {
                        told(Stage::Placing { done, of });
                    }
                    Ok(())
                })?;
                base.note_times(&[&game]);
                files::write(&part.join(BASE), &base.bytes()?)?;
                files::write(&part.join(RECORD), &record)?;
                files::rename(&part, &home).map_err(|error| Error::file(&home, error))
            })();
            if done.is_err() {
                let _ = files::remove(&part);
            }
            done.map(|()| instance)
        })
        .await
    }

    /// Their launcher may have brought the pack to another version since.
    pub(crate) async fn look_again(&self, instance: &mut Instance) -> Result<(), Error> {
        let Some(place) = instance.place.clone() else {
            return Ok(());
        };
        let Some(theirs) = worker(move || read_again(&place)).await else {
            // Played as it was the last time, if it still is there at all.
            return Ok(());
        };
        if theirs.version == instance.version() && theirs.source == instance.source {
            return Ok(());
        }
        instance.game.clone_from(&theirs.version.game);
        instance.loader.clone_from(&theirs.version.loader);
        instance.source.clone_from(&theirs.source);
        let base = Base::partial(theirs.pieces);
        let home = self.home(&instance.id)?;
        worker(move || base.write(&home)).await?;
        self.save(instance).await
    }
}

/// Its launcher may have got more of a pack since somebody has looked: what
/// isn't known to be the pack's would be taken for the person's own.
async fn as_it_is(theirs: &Theirs) -> Theirs {
    let theirs = theirs.clone();
    if theirs.read.elapsed() < JUST_READ {
        return theirs;
    }
    worker(move || read_again(&theirs.place).unwrap_or(theirs)).await
}

fn instance_of(theirs: &Theirs) -> Result<Instance, Error> {
    let mut instance = Instance::new(&theirs.name, &theirs.version)?;
    instance.source.clone_from(&theirs.source);
    instance.group.clone_from(&theirs.group);
    instance.memory_mb = theirs.memory_mb;
    instance.java.clone_from(&theirs.java);
    instance.java_args.clone_from(&theirs.java_args);
    instance.played_before = theirs.played;
    Ok(instance)
}

/// A loader as version files are named after it: `1.20.1-forge-47.4.0`,
/// `neoforge-21.1.172`, `fabric-loader-0.16.10-1.21.1`.
fn loader_of_id(id: &str, game: &str) -> Option<LoaderVersion> {
    let plain = id.to_lowercase();
    let plain = plain.replace("-loader-", "-");
    let plain = plain
        .strip_prefix(&format!("{game}-"))
        .unwrap_or(&plain)
        .to_owned();
    crate::pack::loader_of(&plain, game)
}

fn source(site: Site, project: String, version: String, name: &str, called: &str) -> Source {
    Source {
        site,
        project: Some(project),
        version: Some(version),
        name: name.to_owned(),
        version_name: called.to_owned(),
    }
}
