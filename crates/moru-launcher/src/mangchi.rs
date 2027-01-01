//! Mangchi, the mod that shows the translations. Where it runs, the person is
//! asked once whether he wants it in a pack. From then on it is moru that puts
//! it in, keeps it there and brings it up to date, and tells it which language
//! and which translations he chose.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar;
use crate::pack::OFF;
use crate::process::runs_in;
use crate::settings::options;
use crate::setup::Version;
use crate::swap;
use crate::{CancellationToken, Launcher};

const NAME: &str = "mangchi";
pub(crate) const TOLD: &str = "mangchi/launcher.json";
/// What the mod keeps for itself, with the language its game is in.
const KEPT: &str = "mangchi/state.json";
/// The only language the mod takes over from the computer. A game nobody has
/// said anything to stays in English everywhere else.
const OF_COMPUTER: &str = "ko_kr";
/// Where a pack somebody passes on has the translations that belong to it.
pub(crate) const GIVEN: &str = "mangchi/given";
/// What the person wants for all packs that come.
const WISH: &str = "mangchi.json";
/// Which commit a build is of, in its manifest.
const COMMIT: &str = "Mangchi-Commit";
/// At its end a jar has a list with a checksum of each file in it. In so much
/// there is room for ten thousand, ten times what ours has.
const LIST: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Mangchi {
    /// Its name says which version it is.
    pub jar: PathBuf,
    /// Where files of translations lie that are already here, for all packs.
    pub files: Option<PathBuf>,
    /// The fonts the translator draws pictures with, each called by its
    /// SHA-256. The mod draws the same ones, and need not fetch any.
    pub fonts: Option<PathBuf>,
}

/// How a pack stands with Mangchi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithMangchi {
    /// It does not run in this version of the game, or this moru has none.
    Unsupported,
    /// The pack brings one, or the person put one there. moru leaves it alone.
    Theirs,
    /// Nobody has said yet whether it should be in there.
    Unasked,
    /// It is in there, or comes with the next start.
    Wanted {
        is_there: bool,
    },
    Unwanted,
}

/// What the jar in a pack says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MangchiBuild {
    pub version: String,
    /// The commit it was made from, where it names one.
    pub commit: Option<String>,
}

impl MangchiBuild {
    fn read(jar: &Path) -> Option<Self> {
        let manifest = jar::manifest(jar)?;
        Some(Self {
            version: jar::entry(&manifest, jar::VERSION)?.to_owned(),
            commit: jar::entry(&manifest, COMMIT).map(str::to_owned),
        })
    }
}

/// 「0.1.0 · 17b0edf」
impl fmt::Display for MangchiBuild {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.version)?;
        match &self.commit {
            Some(commit) => write!(f, " · {commit:.7}"),
            None => Ok(()),
        }
    }
}

/// Whether two jars are one and the same. Two builds can be equally long, and
/// neither has to be read whole to tell them apart.
fn is_same_jar(mut one: impl Read + Seek, mut other: impl Read + Seek) -> io::Result<bool> {
    let length = one.seek(SeekFrom::End(0))?;
    if other.seek(SeekFrom::End(0))? != length {
        return Ok(false);
    }
    let list = SeekFrom::Start(length.saturating_sub(LIST));
    let (mut its, mut theirs) = (Vec::new(), Vec::new());
    one.seek(list)?;
    one.read_to_end(&mut its)?;
    other.seek(list)?;
    other.read_to_end(&mut theirs)?;
    Ok(its == theirs)
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct Wish {
    #[serde(default)]
    without_asking: bool,
}

/// Which one there is among a pack's mods.
#[derive(Debug, PartialEq, Eq)]
enum There {
    Ours { name: String, is_on: bool },
    Theirs,
    Nowhere,
}

/// What is known of the language of a game with the mod, each as `ko_kr`. The
/// mod asks for a wish when the game starts, and obeys the same one only once:
/// after that the person's choice in the game counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Speaks {
    /// The one it is in, or was in last. None where nobody knows.
    pub now: Option<String>,
    /// The one it starts in the next time. None where nobody has said
    /// anything, and the mod goes by the computer.
    pub next: Option<String>,
    obeyed: Option<String>,
    /// Nobody has chosen one for the pack, so a translation brings its own.
    is_open: bool,
}

impl Speaks {
    fn read(game: &Path, instance: &Instance) -> Self {
        let kept: serde_json::Value = files::read_json(&game.join(KEPT)).unwrap_or_default();
        let kept = |key: &str| kept[key].as_str().map(str::to_ascii_lowercase);
        let options = fs::read_to_string(game.join(options::FILE)).unwrap_or_default();
        let set = options::language(&options);
        let (language, obeyed) = (kept("language"), kept("launcherLanguage"));
        let wish = instance
            .language
            .as_ref()
            .or(instance.language_before.as_ref());
        let wish = wish.filter(|wish| Some(*wish) != obeyed.as_ref());
        // Every game is in English to begin with, so in the options that is
        // nobody's choice.
        let stays = match set.as_deref() {
            None | Some("en_us") => language.as_ref(),
            Some(_) => set.as_ref(),
        };
        Self {
            next: wish.or(stays).cloned(),
            now: language.or(set),
            obeyed,
            is_open: instance.language.is_none(),
        }
    }

    /// Whether the game starts in `language` the next time.
    pub fn starts_in(&self, language: &str) -> bool {
        self.next.as_deref().unwrap_or(OF_COMPUTER) == language
    }

    /// The same once the person has translated something into it.
    pub fn will_start_in(&self, language: &str) -> bool {
        let is_new = self.is_open && self.obeyed.as_deref() != Some(language);
        is_new || self.starts_in(language)
    }
}

/// What is in [`TOLD`] in the game folder. Without it the mod does what
/// it does for people who only have the mod.
#[derive(Serialize)]
struct Told<'t> {
    format: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'t str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    first: Vec<String>,
    files: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fonts: Option<String>,
}

/// The folders of moru's that the mod reads in as well.
struct Shelves {
    files: PathBuf,
    fonts: Option<PathBuf>,
}

impl Mangchi {
    /// Has the one that a program carries lie at `jar`, from where it gets into
    /// the packs.
    pub fn lay(jar: &Path, content: &[u8]) -> Result<(), Error> {
        let is_there =
            File::open(jar).and_then(|there| is_same_jar(there, io::Cursor::new(content)));
        if is_there.unwrap_or(false) {
            return Ok(());
        }
        files::write(jar, content)
    }

    fn name(&self) -> String {
        let name = self.jar.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// `ours` is the name of the one that moru put there last.
    fn look(&self, mods: &Path, ours: Option<&str>) -> There {
        let size = |path: &Path| path.metadata().map(|found| found.len()).ok();
        let mut there = There::Nowhere;
        for (path, name, is_on) in all_in(mods) {
            // Somebody may have had it back from the trash.
            let is_it = || name == self.name() && size(&path) == size(&self.jar);
            if ours != Some(name.as_str()) && !is_it() {
                return There::Theirs;
            }
            if is_on || there == There::Nowhere {
                there = There::Ours { name, is_on };
            }
        }
        there
    }

    /// Whether the file at `path` is this one.
    fn is_at(&self, path: &Path) -> bool {
        let is_same = || is_same_jar(File::open(path)?, File::open(&self.jar)?);
        is_same().unwrap_or(false)
    }

    /// Whether one of ours is among `mods`, and not this one.
    fn is_behind(&self, mods: &Path, ours: Option<&str>) -> bool {
        match self.look(mods, ours) {
            There::Ours { name, is_on } => {
                name != self.name() || !self.is_at(&file_in(mods, &name, is_on))
            }
            There::Theirs | There::Nowhere => false,
        }
    }

    /// Puts it into `mods`, switched on or off, in place of an older one of
    /// ours.
    fn put(&self, mods: &Path, ours: Option<&str>, is_on: bool) -> Result<String, Error> {
        let name = self.name();
        let to = file_in(mods, &name, is_on);
        if !self.is_at(&to) {
            files::write(&to, &files::read(&self.jar)?)?;
        }
        if let Some(old) = ours.filter(|old| *old != name) {
            take(mods, old)?;
        }
        let other = file_in(mods, &name, !is_on);
        files::remove(&other).map_err(|error| Error::file(other, error))?;
        Ok(name)
    }
}

/// Every one there is among the mods, whoever put it there: its file, its
/// name while it is switched on, and whether it is.
fn all_in(mods: &Path) -> impl Iterator<Item = (PathBuf, String, bool)> {
    let all = fs::read_dir(mods).into_iter().flatten().flatten();
    all.filter_map(|entry| {
        let found = entry.file_name().to_string_lossy().into_owned();
        let name = found.strip_suffix(OFF).unwrap_or(&found);
        let is_one = name.to_ascii_lowercase().starts_with(NAME) && name.ends_with(".jar");
        is_one.then(|| (entry.path(), name.to_owned(), name == found))
    })
}

fn file_in(mods: &Path, name: &str, is_on: bool) -> PathBuf {
    mods.join(if is_on {
        name.to_owned()
    } else {
        format!("{name}{OFF}")
    })
}

/// Takes the one called `name` away, switched on or off.
fn take(mods: &Path, name: &str) -> Result<(), Error> {
    files::single(name)?;
    for is_on in [true, false] {
        let file = file_in(mods, name, is_on);
        files::remove(&file).map_err(|error| Error::file(file, error))?;
    }
    Ok(())
}

impl Launcher {
    /// Whether there is one to put into packs. Not every moru brings it along.
    pub fn brings_mangchi(&self) -> bool {
        self.0.mangchi.is_some()
    }

    /// Whether Mangchi runs in a version of the game with its loader, for a
    /// pack that is not here yet.
    pub fn runs_mangchi(&self, version: &Version) -> bool {
        let runs = version.loader.as_ref().is_some_and(|loader| {
            moru_core::mangchi::runs_under(&version.game, loader.kind.name())
        });
        self.brings_mangchi() && runs
    }

    /// How a pack stands with Mangchi. What lies among its mods counts for
    /// more than what somebody once said.
    pub async fn with_mangchi(&self, instance: &Instance) -> WithMangchi {
        let runs = self.runs_mangchi(&instance.version());
        let Some(mangchi) = self.0.mangchi.clone().filter(|_| runs) else {
            return WithMangchi::Unsupported;
        };
        let (mods, wish) = (self.mods_of(instance), self.0.root.join(WISH));
        let (ours, answer) = (instance.mangchi.clone(), instance.wants_mangchi);
        worker(move || match mangchi.look(&mods, ours.as_deref()) {
            There::Theirs => WithMangchi::Theirs,
            There::Ours { is_on: true, .. } => WithMangchi::Wanted { is_there: true },
            There::Ours { is_on: false, .. } => WithMangchi::Unwanted,
            There::Nowhere => match answer.or_else(|| is_without_asking(&wish).then_some(true)) {
                Some(true) => WithMangchi::Wanted { is_there: false },
                Some(false) => WithMangchi::Unwanted,
                None => WithMangchi::Unasked,
            },
        })
        .await
    }

    /// What the one in a pack says of itself, whoever put it there: the one
    /// that is switched on, if any is.
    pub async fn mangchi_in(&self, instance: &Instance) -> Option<MangchiBuild> {
        let mods = self.mods_of(instance);
        worker(move || {
            let (jar, ..) = all_in(&mods).max_by_key(|(.., is_on)| *is_on)?;
            MangchiBuild::read(&jar)
        })
        .await
    }

    /// Brings the one of this moru into every pack that has another one of
    /// ours, switched on or off: whoever starts his games from the official
    /// launcher's list has nobody else who does it. A pack that is in use stays
    /// as it is. Says of the others how it went.
    pub async fn renew_mangchi(&self) -> Result<Vec<(Instance, Result<(), Error>)>, Error> {
        let Some(mangchi) = self.0.mangchi.clone() else {
            return Ok(Vec::new());
        };
        let has_ours =
            |pack: &Instance| pack.mangchi.is_some() && self.runs_mangchi(&pack.version());
        let packs = self.instances().await?.all.into_iter().filter(has_ours);
        let packs: Vec<_> = packs.map(|pack| (self.mods_of(&pack), pack)).collect();
        let behind = worker(move || {
            let behind = packs
                .into_iter()
                .filter(|(mods, pack)| mangchi.is_behind(mods, pack.mangchi.as_deref()));
            behind.map(|(_, pack)| pack).collect::<Vec<_>>()
        });
        let mut renewed = Vec::new();
        for pack in behind.await {
            match self.renew_mangchi_in(&pack.id).await {
                Ok(false) => {}
                done => renewed.push((pack, done.map(|_| ()))),
            }
        }
        Ok(renewed)
    }

    /// Whether the pack was free for it.
    async fn renew_mangchi_in(&self, id: &str) -> Result<bool, Error> {
        let home = self.home(id)?;
        let held = worker(move || swap::hold(&home)).await?;
        let (Some(_held), Some(mangchi)) = (held, self.0.mangchi.clone()) else {
            return Ok(false);
        };
        let mut instance = self.instance(id).await?;
        if self.running(&instance).await?.is_some() {
            return Ok(false);
        }
        let (game, mods) = (self.game_folder(&instance), self.mods_of(&instance));
        let ours = instance.mangchi.clone();
        let put = worker(move || match mangchi.look(&mods, ours.as_deref()) {
            // Another launcher's game has the file open as well.
            There::Ours { is_on, .. } if runs_in(&game).is_none() => {
                mangchi.put(&mods, ours.as_deref(), is_on).map(Some)
            }
            _ => Ok(None),
        });
        let put = put.await?;
        if put.is_some() && instance.mangchi != put {
            instance.mangchi.clone_from(&put);
            self.save(&instance).await?;
        }
        Ok(put.is_some())
    }

    /// Takes the person's answer for some packs. It is in there at once, or
    /// gone; one that runs, or is still on its way, gets it with its start.
    pub async fn answer_mangchi(&self, ids: &[String], wanted: bool) -> Result<(), Error> {
        for id in ids {
            let _held = self.held(id, &CancellationToken::new()).await?;
            let mut instance = self.instance(id).await?;
            let is_running = self.running(&instance).await?.is_some();
            // The game has the file open, if there is one.
            if is_running && !wanted && instance.mangchi.is_some() {
                let folder = self.game_folder(&instance);
                return Err(Error::Running { folder });
            }
            instance.wants_mangchi = Some(wanted);
            self.save(&instance).await?;
            let mods = self.mods_of(&instance);
            let is_coming = self.coming(id).await?.is_some_and(|coming| coming.is_new);
            let Some(mangchi) = self.0.mangchi.clone().filter(|_| !is_running && !is_coming) else {
                continue;
            };
            let ours = instance.mangchi.clone();
            worker(move || match mangchi.look(&mods, ours.as_deref()) {
                There::Ours { name, is_on } if is_on != wanted => {
                    crate::content::switch_file(&mods, &name, wanted)
                }
                _ => Ok(()),
            })
            .await?;
            if wanted {
                // What does not come now comes with the next start.
                let _ = self.bring_mangchi(&mut instance).await;
            }
        }
        Ok(())
    }

    /// Whether every pack it runs in gets it without a question.
    pub async fn puts_mangchi_unasked(&self) -> bool {
        let wish = self.0.root.join(WISH);
        worker(move || is_without_asking(&wish)).await
    }

    pub async fn put_mangchi_unasked(&self, without_asking: bool) -> Result<(), Error> {
        let wish = self.0.root.join(WISH);
        worker(move || files::write_json(&wish, &Wish { without_asking })).await
    }

    fn mods_of(&self, instance: &Instance) -> PathBuf {
        self.game_folder(instance).join("mods")
    }

    /// Puts it into a pack that is to have it, and tells it what the person
    /// chose. Out of one it does not run in any more it goes.
    pub(crate) async fn bring_mangchi(&self, instance: &mut Instance) -> Result<(), Error> {
        let stands = self.with_mangchi(instance).await;
        let (mods, ours) = (self.mods_of(instance), instance.mangchi.clone());
        let Some(mangchi) = self.0.mangchi.clone() else {
            return Ok(());
        };
        if matches!(stands, WithMangchi::Unsupported | WithMangchi::Theirs)
            && let Some(ours) = ours.clone()
        {
            // Two of them, or one that is for another version, and the game
            // does not start.
            worker(move || take(&mods, &ours)).await?;
            instance.mangchi = None;
            self.save(instance).await?;
        }
        let is_wanted = matches!(stands, WithMangchi::Wanted { .. });
        if !is_wanted && stands != WithMangchi::Theirs {
            return Ok(());
        }
        let (mods, mut wanted) = (self.mods_of(instance), instance.clone());
        let game = self.game_folder(instance);
        let kept = self.0.root.join("translations");
        let shelves = self.shelves();
        let (ours, translations) = worker(move || {
            if wanted.translations.is_empty() {
                wanted.translations = given(&game, &kept);
            }
            say(&game, &wanted, &shelves)?;
            let ours = is_wanted.then(|| mangchi.put(&mods, wanted.mangchi.as_deref(), true));
            Ok::<_, Error>((ours.transpose()?, wanted.translations))
        })
        .await?;
        if instance.mangchi != ours || instance.translations != translations {
            instance.mangchi = ours;
            instance.translations = translations;
            self.save(instance).await?;
        }
        Ok(())
    }

    /// Tells the mod what the person chose in the meantime, where it has been
    /// told anything before. A game that runs notices.
    pub(crate) async fn tell_mangchi(&self, instance: &Instance) -> Result<(), Error> {
        let (game, shelves) = (self.game_folder(instance), self.shelves());
        let instance = instance.clone();
        worker(move || {
            if game.join(TOLD).is_file() {
                say(&game, &instance, &shelves)?;
            }
            Ok(())
        })
        .await
    }

    fn shelves(&self) -> Shelves {
        let mangchi = self.0.mangchi.as_ref();
        Shelves {
            files: self.words_folder(),
            fonts: mangchi.and_then(|mangchi| mangchi.fonts.clone()),
        }
    }

    /// Whether it is in a pack and switched on, whoever put it there. What a
    /// pack is told shows then, also in a game that runs.
    pub async fn has_mangchi(&self, instance: &Instance) -> bool {
        match self.with_mangchi(instance).await {
            WithMangchi::Wanted { is_there } => is_there,
            // Somebody may have switched his own off.
            WithMangchi::Theirs => {
                let mods = self.mods_of(instance);
                worker(move || all_in(&mods).any(|(.., is_on)| is_on)).await
            }
            WithMangchi::Unsupported | WithMangchi::Unasked | WithMangchi::Unwanted => false,
        }
    }

    /// Puts it into a pack that is to have it and does not have it yet, unless
    /// a game runs there, and tells it anew what another moru has told it: the
    /// game may be started without this one. Says whether it is in there now.
    pub async fn ready_mangchi(&self, id: &str, cancel: &CancellationToken) -> Result<bool, Error> {
        let mut instance = self.instance(id).await?;
        let comes = WithMangchi::Wanted { is_there: false };
        if self.with_mangchi(&instance).await == comes && self.running(&instance).await?.is_none() {
            let _held = self.held(id, cancel).await?;
            instance = self.instance(id).await?;
            self.bring_mangchi(&mut instance).await?;
        }
        self.tell_mangchi(&instance).await?;
        Ok(self.has_mangchi(&instance).await)
    }

    /// Has the mod show a translation the person made before all others: what
    /// he did last goes first. A game that runs changes over at once.
    /// `language` is what the game is in with it, unless he chose another.
    /// Whether it is in that one only because of this.
    pub async fn show_own(
        &self,
        id: &str,
        file: &Path,
        language: Option<&str>,
    ) -> Result<bool, Error> {
        let mut instance = self.instance(id).await?;
        let goes_into_it = instance.go_into(language);
        if put_first(&mut instance.translations, files::plain(file)) || goes_into_it {
            self.save(&instance).await?;
        }
        let (game, shelves) = (self.game_folder(&instance), self.shelves());
        // Also where moru has never started the game.
        worker(move || say(&game, &instance, &shelves)).await?;
        Ok(goes_into_it)
    }

    /// The game goes back into the language it was in `before` a translation
    /// brought it into `after`.
    pub async fn language_back(
        &self,
        id: &str,
        before: Option<&str>,
        after: &str,
    ) -> Result<(), Error> {
        let mut instance = self.instance(id).await?;
        if instance.language.as_deref() != Some(after) {
            return Ok(());
        }
        instance.language = None;
        instance.language_before = before.map(str::to_owned);
        self.save(&instance).await?;
        self.tell_mangchi(&instance).await
    }

    /// The language of its game, now and at the next start.
    pub async fn speaks(&self, instance: &Instance) -> Speaks {
        let (game, instance) = (self.game_folder(instance), instance.clone());
        worker(move || Speaks::read(&game, &instance)).await
    }

    /// And no more.
    pub async fn hide_own(&self, id: &str, file: &Path) -> Result<(), Error> {
        let mut instance = self.instance(id).await?;
        let (file, all) = (files::plain(file), instance.translations.len());
        instance
            .translations
            .retain(|path| files::plain(path) != file);
        if instance.translations.len() == all {
            return Ok(());
        }
        self.save(&instance).await?;
        self.tell_mangchi(&instance).await
    }

    /// Takes away again what moru put into a game folder.
    pub(crate) async fn take_mangchi(&self, instance: &Instance) -> Result<(), Error> {
        let Some(ours) = instance.mangchi.clone() else {
            return Ok(());
        };
        let (game, mods) = (self.game_folder(instance), self.mods_of(instance));
        worker(move || {
            take(&mods, &ours)?;
            // What the mod itself keeps there: all of it can be had again.
            let _ = fs::remove_dir_all(game.join(NAME));
            Ok(())
        })
        .await
    }
}

fn is_without_asking(wish: &Path) -> bool {
    files::read_json::<Wish>(wish).is_ok_and(|wish| wish.without_asking)
}

/// Whether that changed anything. One noted the way Windows writes it is the
/// same file.
fn put_first(all: &mut Vec<PathBuf>, file: PathBuf) -> bool {
    if all.first() == Some(&file) {
        return false;
    }
    all.retain(|path| files::plain(path) != file);
    all.insert(0, file);
    true
}

/// A way as the mod reads it, which is the same on every system: `C:/…`.
fn as_told(path: &Path) -> String {
    let path = files::plain(path);
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

fn say(game: &Path, instance: &Instance, shelves: &Shelves) -> Result<(), Error> {
    let told = Told {
        format: 1,
        language: instance
            .language
            .as_deref()
            .or(instance.language_before.as_deref()),
        first: instance
            .translations
            .iter()
            .map(|path| as_told(path))
            .collect(),
        files: as_told(&shelves.files),
        fonts: shelves.fonts.as_deref().map(as_told),
    };
    let path = game.join(TOLD);
    let bytes = serde_json::to_vec_pretty(&told)
        .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
    // The mod reads it anew whenever it changes.
    if fs::read(&path).ok().as_ref() != Some(&bytes) {
        files::write(&path, &bytes)?;
    }
    Ok(())
}

/// The translations a pack brings along, in `kept` from now on, where a copy
/// of the pack has them too.
fn given(game: &Path, kept: &Path) -> Vec<PathBuf> {
    let told: serde_json::Value = files::read_json(&game.join(TOLD)).unwrap_or_default();
    let first = told["first"].as_array().into_iter().flatten();
    let first = first.filter_map(|name| {
        let name = name.as_str()?.strip_prefix(GIVEN)?.strip_prefix('/')?;
        let from = game.join(GIVEN).join(files::single(name).ok()?);
        let sha1 = crate::pack::sha1_of(&from).ok()?;
        let to = kept.join(format!("{}-{name}", &sha1[..12]));
        if !to.is_file() {
            files::write(&to, &files::read(&from).ok()?).ok()?;
        }
        Some(to)
    });
    first.collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::loader::LoaderKind;

    #[test]
    fn a_pack_brings_its_translations_and_nothing_from_elsewhere() {
        let folder = tempfile::tempdir().unwrap();
        let (game, kept) = (folder.path().join("game"), folder.path().join("kept"));
        files::write(&game.join(GIVEN).join("0-ko.json.gz"), b"lines").unwrap();
        let told = serde_json::json!({"format": 1, "first": [
            "mangchi/given/0-ko.json.gz", "/etc/hostname", "mangchi/given/../../secret", "mangchi/given/gone",
        ]});
        files::write_json(&game.join(TOLD), &told).unwrap();
        let first = given(&game, &kept);
        assert_eq!(first.len(), 1);
        assert_eq!(files::read(&first[0]).unwrap(), b"lines");
        assert_eq!(given(&game, &kept), first);
        assert!(given(&folder.path().join("nowhere"), &kept).is_empty());
    }

    fn names(mods: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(mods)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn version(kind: LoaderKind, game: &str) -> Version {
        Version {
            game: game.to_owned(),
            loader: Some(crate::LoaderVersion {
                kind,
                version: "1".to_owned(),
            }),
        }
    }

    struct Lab {
        folder: tempfile::TempDir,
        launcher: Launcher,
    }

    /// A launcher with a Mangchi of this version.
    fn lab(folder: tempfile::TempDir, name: &str) -> Lab {
        let jar = folder.path().join(name);
        fs::write(&jar, name).unwrap();
        let mangchi = Some(Mangchi {
            jar,
            files: None,
            fonts: Some(folder.path().join("fonts")),
        });
        let launcher = Launcher::new(crate::Config {
            mangchi,
            ..crate::Config::new(folder.path().join("moru"), "test")
        });
        Lab {
            launcher: launcher.unwrap(),
            folder,
        }
    }

    /// The same packs with a moru that has this one.
    fn lab_of(before: Lab, name: &str) -> Lab {
        lab(before.folder, name)
    }

    impl Lab {
        async fn pack(&self, version: &Version) -> Instance {
            let pack = Instance::new("Pack", version).unwrap();
            self.launcher.save(&pack).await.unwrap();
            pack
        }

        /// How it stands now, and what is among the mods after a start.
        async fn start(&self, id: &str) -> (WithMangchi, Vec<String>) {
            let mut pack = self.launcher.instance(id).await.unwrap();
            let stands = self.launcher.with_mangchi(&pack).await;
            self.launcher.bring_mangchi(&mut pack).await.unwrap();
            (stands, names(&self.launcher.mods_of(&pack)))
        }

        async fn answer(&self, id: &str, wanted: bool) {
            let ids = [id.to_owned()];
            let answer = self.launcher.answer_mangchi(&ids, wanted);
            answer.await.unwrap();
        }

        /// As if its game had been started, which is this test.
        fn runs(&self, pack: &Instance) {
            let me = crate::Process::of(std::process::id()).unwrap();
            let note = serde_json::json!({"pid": me.pid, "born": me.born, "started": 0,
                "memory_mb": 0, "log": "log.txt"});
            let home = self.launcher.home(&pack.id).unwrap();
            files::write_json(&home.join("running.json"), &note).unwrap();
        }

        /// What is in a pack's Mangchi, by the name of its file.
        fn inside(&self, pack: &Instance, name: &str) -> String {
            fs::read_to_string(self.launcher.mods_of(pack).join(name)).unwrap()
        }

        /// Another build, with the same name and as long as the one before.
        fn build(&self, content: &str) {
            let mangchi = self.launcher.0.mangchi.as_ref().unwrap();
            assert_eq!(files::read(&mangchi.jar).unwrap().len(), content.len());
            fs::write(&mangchi.jar, content).unwrap();
        }
    }

    const THERE: WithMangchi = WithMangchi::Wanted { is_there: true };
    const COMES: WithMangchi = WithMangchi::Wanted { is_there: false };

    #[tokio::test]
    async fn it_is_put_in_after_one_question_and_only_where_it_runs() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let forge = version(LoaderKind::Forge, "1.20.1");
        let old = version(LoaderKind::Fabric, "1.16.5");
        assert!(launcher.runs_mangchi(&forge) && !launcher.runs_mangchi(&old));
        assert!(launcher.runs_mangchi(&version(LoaderKind::Forge, "1.16.5")));
        assert!(!launcher.runs_mangchi(&Version::vanilla("1.20.1")));
        assert!(launcher.runs_mangchi(&version(LoaderKind::NeoForge, "1.21.1")));
        let older = lab.pack(&old).await;
        assert_eq!(
            lab.start(&older.id).await,
            (WithMangchi::Unsupported, Vec::new())
        );

        let pack = lab.pack(&forge).await;
        // Nothing comes that nobody asked for.
        assert_eq!(
            lab.start(&pack.id).await,
            (WithMangchi::Unasked, Vec::new())
        );
        lab.answer(&pack.id, false).await;
        assert_eq!(
            lab.start(&pack.id).await,
            (WithMangchi::Unwanted, Vec::new())
        );
        lab.answer(&pack.id, true).await;
        let there = vec!["mangchi-1.jar".to_owned()];
        assert_eq!(lab.start(&pack.id).await, (THERE, there.clone()));
        // Another launcher may have cleaned up.
        let mods = launcher.mods_of(&pack);
        fs::remove_file(mods.join("mangchi-1.jar")).unwrap();
        assert_eq!(lab.start(&pack.id).await, (COMES, there));
        lab.answer(&pack.id, false).await;
        let off = vec!["mangchi-1.jar.disabled".to_owned()];
        assert_eq!(lab.start(&pack.id).await, (WithMangchi::Unwanted, off));

        // Somebody may say no while the game runs that asked for it. Out of
        // one that has it, it does not go then.
        let asked = lab.pack(&forge).await;
        lab.runs(&asked);
        lab.answer(&asked.id, false).await;
        let answered = launcher.instance(&asked.id).await.unwrap();
        assert_eq!(answered.wants_mangchi, Some(false));
        lab.answer(&pack.id, true).await;
        lab.runs(&pack);
        let ids = [pack.id.clone()];
        let refused = launcher.answer_mangchi(&ids, false).await;
        assert!(matches!(refused, Err(Error::Running { .. })));

        // And without a question from now on.
        assert!(!launcher.puts_mangchi_unasked().await);
        launcher.put_mangchi_unasked(true).await.unwrap();
        let next = lab.pack(&forge).await;
        let (stands, there) = lab.start(&next.id).await;
        assert_eq!((stands, there.len()), (COMES, 1));
        assert_eq!(
            launcher.with_mangchi(&answered).await,
            WithMangchi::Unwanted
        );
    }

    #[tokio::test]
    async fn the_list_of_mods_has_it_and_switches_it_off() {
        use crate::{Kind, Origin};
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let pack = lab.pack(&version(LoaderKind::Fabric, "1.20.1")).await;
        lab.answer(&pack.id, true).await;
        let pack = launcher.instance(&pack.id).await.unwrap();
        let mods = launcher.contents(&pack, Kind::Mod).await.unwrap();
        assert_eq!(mods[0].origin, Origin::Moru);
        let path = [mods[0].path.clone()];
        let never = CancellationToken::new();
        launcher
            .switch(&pack, Kind::Mod, &path, false, &|_| {}, &never)
            .await
            .unwrap();
        let (stands, _) = lab.start(&pack.id).await;
        assert_eq!(stands, WithMangchi::Unwanted);
        let pack = launcher.instance(&pack.id).await.unwrap();
        assert!(!launcher.contents(&pack, Kind::Mod).await.unwrap()[0].is_on);
        launcher
            .switch(&pack, Kind::Mod, &path, true, &|_| {}, &never)
            .await
            .unwrap();
        assert_eq!(lab.start(&pack.id).await.0, THERE);

        let pack = launcher.instance(&pack.id).await.unwrap();
        let removed = launcher.remove_contents(&pack, &path, &|_| {}, &never);
        let removed = removed.await.unwrap();
        assert_eq!(
            lab.start(&pack.id).await,
            (WithMangchi::Unwanted, Vec::new())
        );
        launcher.bring_back(&removed[0]).await.unwrap();
        assert_eq!(lab.start(&pack.id).await.0, THERE);
    }

    /// What the mod is told to show first, by the names of the files.
    fn told(launcher: &Launcher, pack: &Instance) -> (Vec<String>, Option<String>) {
        let told: serde_json::Value =
            files::read_json(&launcher.game_folder(pack).join(TOLD)).unwrap_or_default();
        let first = told["first"].as_array().into_iter().flatten();
        let name = |path: &serde_json::Value| {
            let path = path.as_str().unwrap();
            path.rsplit('/').next().unwrap().to_owned()
        };
        let language = told["language"].as_str().map(str::to_owned);
        (first.map(name).collect(), language)
    }

    #[tokio::test]
    async fn what_the_person_translated_last_is_shown_first_and_goes_again() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        lab.answer(&pack.id, true).await;
        let made = |name: &str| lab.folder.path().join(name);
        let (one, two) = (made("one.json.gz"), made("two.json.gz"));
        launcher
            .show_own(&pack.id, &one, Some("ko_kr"))
            .await
            .unwrap();
        launcher
            .show_own(&pack.id, &two, Some("ko_kr"))
            .await
            .unwrap();
        let fonts = files::read_json::<serde_json::Value>(&launcher.game_folder(&pack).join(TOLD));
        let fonts = fonts.unwrap()["fonts"].as_str().map(PathBuf::from);
        assert_eq!(fonts, Some(lab.folder.path().join("fonts")));
        let both = ["two.json.gz", "one.json.gz"].map(str::to_owned).to_vec();
        let korean = Some("ko_kr".to_owned());
        assert_eq!(told(launcher, &pack), (both, korean.clone()));
        // Brought up to date it is no second one.
        launcher
            .show_own(&pack.id, &one, Some("ko_kr"))
            .await
            .unwrap();
        assert_eq!(told(launcher, &pack).0, ["one.json.gz", "two.json.gz"]);
        launcher.hide_own(&pack.id, &one).await.unwrap();
        launcher.hide_own(&pack.id, &one).await.unwrap();
        assert_eq!(
            told(launcher, &pack),
            (vec!["two.json.gz".to_owned()], korean)
        );

        // Whoever chose a language for the pack keeps it.
        let mut other = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        other.language = Some("ja_jp".to_owned());
        launcher.save(&other).await.unwrap();
        launcher
            .show_own(&other.id, &one, Some("ko_kr"))
            .await
            .unwrap();
        assert_eq!(told(launcher, &other).1.as_deref(), Some("ja_jp"));
    }

    #[tokio::test]
    async fn the_game_is_told_outright_to_go_back_into_its_language() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        lab.answer(&pack.id, true).await;
        let file = lab.folder.path().join("one.json.gz");
        let show = async || launcher.show_own(&pack.id, &file, Some("ko_kr")).await;
        let said = || told(launcher, &pack).1;
        for _ in 0..2 {
            assert!(show().await.unwrap());
            assert!(!show().await.unwrap());
            assert_eq!(said().as_deref(), Some("ko_kr"));
            let back = launcher.language_back(&pack.id, Some("en_us"), "ko_kr");
            back.await.unwrap();
            assert_eq!(said().as_deref(), Some("en_us"));
            // Also with every later start.
            lab.start(&pack.id).await;
            assert_eq!(said().as_deref(), Some("en_us"));
        }
        // One the person chose was never changed, so it doesn't go back.
        let mut other = launcher.instance(&pack.id).await.unwrap();
        other.language = Some("ja_jp".to_owned());
        launcher.save(&other).await.unwrap();
        assert!(!show().await.unwrap());
        let back = launcher.language_back(&pack.id, Some("en_us"), "ko_kr");
        back.await.unwrap();
        assert_eq!(said().as_deref(), Some("ja_jp"));
    }

    #[tokio::test]
    async fn a_game_goes_into_a_language_only_when_it_starts() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        lab.answer(&pack.id, true).await;
        let game = launcher.game_folder(&pack);
        let speaks = async || {
            let pack = launcher.instance(&pack.id).await.unwrap();
            launcher.speaks(&pack).await
        };
        let keeps = |language: &str, obeyed: &str| {
            let kept = serde_json::json!({ "language": language, "launcherLanguage": obeyed });
            files::write_json(&game.join(KEPT), &kept).unwrap();
        };
        let set = |language: &str| {
            let options = format!("fov:0.0\nlang:{language}\n");
            fs::write(game.join("options.txt"), options).unwrap();
        };
        let show = async |language: &str| {
            let file = lab.folder.path().join("one.json.gz");
            let shown = launcher.show_own(&pack.id, &file, Some(language)).await;
            shown.unwrap();
        };
        // Nobody has played it, and the mod goes by the computer.
        assert_eq!(speaks().await.now, None);
        assert!(speaks().await.starts_in("ko_kr"));
        assert!(!speaks().await.starts_in("ja_jp"));

        // It runs in English. An older game writes the region in capitals.
        set("en_US");
        files::write_json(
            &game.join(KEPT),
            &serde_json::json!({ "language": "en_us" }),
        )
        .unwrap();
        let before = speaks().await;
        assert_eq!(before.now.as_deref(), Some("en_us"));
        assert!(!before.starts_in("ko_kr") && before.will_start_in("ko_kr"));
        show("ko_kr").await;
        let told = speaks().await;
        assert_eq!(told.now.as_deref(), Some("en_us"));
        assert!(told.starts_in("ko_kr"));

        // Started again, the mod goes on in it before the game writes it down.
        keeps("ko_kr", "ko_kr");
        assert_eq!(speaks().await.now.as_deref(), Some("ko_kr"));
        // One into another language leaves the pack in the one it has.
        show("ja_jp").await;
        assert!(!speaks().await.will_start_in("ja_jp"));

        // What the person chooses in the game stays.
        keeps("en_us", "ko_kr");
        assert!(!speaks().await.will_start_in("ko_kr"));
        set("ja_jp");
        keeps("ja_jp", "ko_kr");
        assert!(speaks().await.starts_in("ja_jp"));
    }

    /// On every system, with what Windows says.
    #[test]
    fn a_way_is_told_as_everybody_writes_it() {
        let told = |path: &str| as_told(Path::new(path)).replace('\\', "/");
        assert_eq!(told(r"\\?\C:\moru\a.json.gz"), "C:/moru/a.json.gz");
        assert_eq!(told(r"C:\moru\a.json.gz"), "C:/moru/a.json.gz");
        assert_eq!(told(r"\\?\UNC\nas\moru\a.gz"), "//nas/moru/a.gz");
        assert_eq!(told("/home/a/a.json.gz"), "/home/a/a.json.gz");

        let (own, other) = (r"C:\moru\a.json.gz", r"C:\moru\b.json.gz");
        let mut all = vec![other.into(), r"\\?\C:\moru\a.json.gz".into()];
        assert!(put_first(&mut all, own.into()));
        assert_eq!(all, [Path::new(own), Path::new(other)]);
        assert!(!put_first(&mut all, own.into()));
    }

    #[tokio::test]
    async fn what_another_moru_told_it_is_told_anew() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let (launcher, cancel) = (&lab.launcher, CancellationToken::new());
        let mut pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        pack.wants_mangchi = Some(true);
        pack.translations = vec![r"\\?\C:\moru\a.json.gz".into()];
        launcher.save(&pack).await.unwrap();
        let path = launcher.game_folder(&pack).join(TOLD);
        let wrong = || {
            let wrong = br#"{"format": 1, "first": ["//?/C:/moru/a.json.gz"]}"#;
            files::write(&path, wrong).unwrap();
        };
        let first = || {
            let told: serde_json::Value = files::read_json(&path).unwrap();
            told["first"][0].as_str().unwrap().replace('\\', "/")
        };
        // When its game starts.
        wrong();
        launcher.bring_mangchi(&mut pack).await.unwrap();
        assert_eq!(first(), "C:/moru/a.json.gz");

        // When moru does, as another launcher may start the game.
        let own = launcher.root().join("a.json.gz");
        pack.translations = vec![own.clone()];
        launcher.save(&pack).await.unwrap();
        wrong();
        launcher.ready_mangchi(&pack.id, &cancel).await.unwrap();
        assert_eq!(first(), as_told(&own).replace('\\', "/"));
    }

    #[tokio::test]
    async fn it_shows_only_where_it_is_and_is_switched_on() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let (launcher, cancel) = (&lab.launcher, CancellationToken::new());
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        let shows = async || {
            let ready = launcher.ready_mangchi(&pack.id, &cancel).await.unwrap();
            let pack = launcher.instance(&pack.id).await.unwrap();
            assert_eq!(launcher.has_mangchi(&pack).await, ready);
            ready
        };
        // Nobody has asked for it.
        assert!(!shows().await);
        lab.answer(&pack.id, true).await;
        assert!(shows().await);
        // Another launcher cleaned up: it is put there again.
        let mods = launcher.mods_of(&pack);
        fs::remove_file(mods.join("mangchi-1.jar")).unwrap();
        let there = launcher.instance(&pack.id).await.unwrap();
        assert!(!launcher.has_mangchi(&there).await);
        assert!(shows().await);
        lab.answer(&pack.id, false).await;
        assert!(!shows().await);

        // One the pack brought, on and off.
        let theirs = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        let mods = launcher.mods_of(&theirs);
        files::write(&mods.join("Mangchi-0.9.jar"), b"theirs").unwrap();
        assert!(launcher.has_mangchi(&theirs).await);
        fs::rename(
            mods.join("Mangchi-0.9.jar"),
            mods.join("Mangchi-0.9.jar.disabled"),
        )
        .unwrap();
        assert!(!launcher.has_mangchi(&theirs).await);
        // It doesn't run in there, whoever put one in.
        let old = lab.pack(&version(LoaderKind::Forge, "1.7.10")).await;
        files::write(&launcher.mods_of(&old).join("mangchi-1.jar"), b"x").unwrap();
        assert!(!launcher.has_mangchi(&old).await);
    }

    #[test]
    fn jars_of_the_same_length_are_told_apart_by_what_is_in_them() {
        // Longer than the list at its end, and nothing that could be packed.
        let mut noise = 1_u32;
        let mut large: Vec<u8> = std::iter::repeat_with(|| {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            noise.to_be_bytes()[0]
        })
        .take(2 * 1024 * 1024)
        .collect();
        let jar = |large: &[u8]| crate::fake::zipped(&[("large", large), ("small", b"class")]);
        let one = jar(&large);
        large[7] ^= 1;
        let other = jar(&large);
        assert_eq!(one.len(), other.len());
        let is_same = |one: &[u8], other: &[u8]| {
            is_same_jar(io::Cursor::new(one), io::Cursor::new(other)).unwrap()
        };
        assert!(is_same(&one, &one));
        assert!(!is_same(&one, &other));
        assert!(!is_same(&one, &one[1..]));
    }

    #[test]
    fn the_one_a_program_carries_is_laid_over_an_older_one_of_the_same_length() {
        let folder = tempfile::tempdir().unwrap();
        let jar = folder.path().join("mangchi/mangchi-1.jar");
        for content in [b"one", b"two"] {
            Mangchi::lay(&jar, content).unwrap();
            assert_eq!(files::read(&jar).unwrap(), content);
        }
    }

    #[tokio::test]
    async fn another_build_with_the_same_name_and_length_takes_the_place_of_the_old_one() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        lab.answer(&pack.id, true).await;
        lab.build("another build");
        assert_eq!(lab.start(&pack.id).await.1, ["mangchi-1.jar"]);
        assert_eq!(lab.inside(&pack, "mangchi-1.jar"), "another build");
    }

    #[tokio::test]
    async fn a_newer_moru_brings_its_own_into_every_pack_that_has_ours() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let mut packs = Vec::new();
        for _ in 0..5 {
            let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
            lab.answer(&pack.id, true).await;
            packs.push(pack);
        }
        let [on, off, played, own, without] = packs.try_into().unwrap();
        lab.answer(&off.id, false).await;
        lab.runs(&played);
        let mods = launcher.mods_of(&own);
        fs::rename(mods.join("mangchi-1.jar"), mods.join("mangchi-0.jar")).unwrap();
        fs::remove_file(launcher.mods_of(&without).join("mangchi-1.jar")).unwrap();
        assert!(launcher.renew_mangchi().await.unwrap().is_empty());

        lab.build("another build");
        let renewed = async || {
            let renewed = launcher.renew_mangchi().await.unwrap();
            let done = |(pack, done): (Instance, Result<(), Error>)| (pack.id, done.unwrap());
            renewed.into_iter().map(done).collect::<BTreeMap<_, _>>()
        };
        let both = [&on, &off].map(|pack| (pack.id.clone(), ()));
        assert_eq!(renewed().await, both.into());
        assert_eq!(lab.inside(&on, "mangchi-1.jar"), "another build");
        // It stays off, and is the new one whoever switches it on.
        let mods = launcher.mods_of(&off);
        assert_eq!(names(&mods), ["mangchi-1.jar.disabled"]);
        assert_eq!(lab.inside(&off, "mangchi-1.jar.disabled"), "another build");
        // The game has read it, and gets the new one with its next start.
        assert_eq!(lab.inside(&played, "mangchi-1.jar"), "mangchi-1.jar");
        assert_eq!(lab.inside(&own, "mangchi-0.jar"), "mangchi-1.jar");
        assert!(names(&launcher.mods_of(&without)).is_empty());
        assert!(renewed().await.is_empty());

        // A new version has a new name, and the record of the pack has it too.
        let newer = lab_of(lab, "mangchi-1.1.jar");
        let launcher = &newer.launcher;
        assert_eq!(launcher.renew_mangchi().await.unwrap().len(), 2);
        let there = names(&launcher.mods_of(&off));
        assert_eq!(there, ["mangchi-1.1.jar.disabled"]);
        let off = launcher.instance(&off.id).await.unwrap();
        assert_eq!(off.mangchi.as_deref(), Some("mangchi-1.1.jar"));
        assert_eq!(launcher.with_mangchi(&off).await, WithMangchi::Unwanted);
        let there = names(&launcher.mods_of(&on));
        assert_eq!(there, ["mangchi-1.1.jar"]);
    }

    #[tokio::test]
    async fn the_jar_in_a_pack_says_which_one_it_is() {
        let lab = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let launcher = &lab.launcher;
        let pack = lab.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        assert_eq!(launcher.mangchi_in(&pack).await, None);
        let put = |name: &str, manifest: &str| {
            let jar = crate::fake::zipped(&[("META-INF/MANIFEST.MF", manifest.as_bytes())]);
            files::write(&launcher.mods_of(&pack).join(name), &jar).unwrap();
        };
        let build = |version: &str, commit: Option<&str>| {
            Some(MangchiBuild {
                version: version.to_owned(),
                commit: commit.map(str::to_owned),
            })
        };
        // The person put it there himself, and has switched it off.
        let old = "Manifest-Version: 1.0\r\nImplementation-Version: 0.1.0\r\n\r\n";
        put("mangchi-0.1.0-mine.jar.disabled", old);
        assert_eq!(launcher.mangchi_in(&pack).await, build("0.1.0", None));
        let new = "Manifest-Version: 1.0\r\nImplementation-Version: 0.2.0\r\nMangchi-Commit: 17b0edf\r\n\r\n";
        put("mangchi-0.2.0.jar", new);
        let on = build("0.2.0", Some("17b0edf"));
        assert_eq!(launcher.mangchi_in(&pack).await, on);
    }

    #[tokio::test]
    async fn a_newer_one_replaces_ours_and_anybody_elses_stays() {
        let first = lab(tempfile::tempdir().unwrap(), "mangchi-1.jar");
        let pack = first.pack(&version(LoaderKind::Forge, "1.20.1")).await;
        first.answer(&pack.id, true).await;
        let second = lab_of(first, "mangchi-1.1.jar");
        let there = vec!["mangchi-1.1.jar".to_owned()];
        assert_eq!(second.start(&pack.id).await, (THERE, there));

        // The pack's next version brings its own.
        let mods = second.launcher.mods_of(&pack);
        fs::write(mods.join("Mangchi-0.9.jar"), "theirs").unwrap();
        let theirs = vec!["Mangchi-0.9.jar".to_owned()];
        assert_eq!(second.start(&pack.id).await, (WithMangchi::Theirs, theirs));

        // Up to a version it does not run in, and back.
        fs::remove_file(mods.join("Mangchi-0.9.jar")).unwrap();
        assert_eq!(second.start(&pack.id).await.1.len(), 1);
        let mut there = second.launcher.instance(&pack.id).await.unwrap();
        there.game = "1.21.4".to_owned();
        second.launcher.save(&there).await.unwrap();
        assert_eq!(
            second.start(&pack.id).await,
            (WithMangchi::Unsupported, Vec::new())
        );
        there = second.launcher.instance(&pack.id).await.unwrap();
        there.game = "1.20.1".to_owned();
        second.launcher.save(&there).await.unwrap();
        assert_eq!(second.start(&pack.id).await.1, ["mangchi-1.1.jar"]);
    }
}
