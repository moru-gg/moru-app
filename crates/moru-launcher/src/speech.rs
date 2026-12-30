//! How much of a pack can be read in the person's language. A line is a row of
//! a file with a word in it whose translation can get into the game, be it
//! only through Mangchi: what the translator works on and Mangchi counts, so
//! that a number means the same wherever it stands. It is there when the game
//! would show it in the person's language if it were started now.

mod choices;
mod judge;
mod kept;
mod look;
mod shelf;
#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use moru_core::archive::split_member;
use moru_core::entry::Literal;
use moru_core::lock::Lock;
use moru_core::scanner::normalize_mod_id;
use rayon::{ThreadPool, ThreadPoolBuilder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::mangchi::WithMangchi;
use crate::pack::Pack;
use crate::time::millis;
use crate::{CancellationToken, Launcher};

pub use choices::{Choice, Maker, Reviews};
use judge::{Had, judged};
use kept::{Counted, Of};
pub use kept::{Shown, Stayed, Wording};
use look::{How, Seen};
pub use moru_core::purpose::{Purpose, What};
use shelf::Listed;

/// From which language into which, as the game writes them: `en_us`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Languages {
    pub from: String,
    pub to: String,
}

/// Whose words a line has in the person's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// The mod or the modpack came with them.
    Own,
    Site,
    /// They were made on this computer.
    Here,
    /// Some other resource pack has them.
    Pack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    In(By),
    /// Somebody has words for it that nobody has put in yet: moru.gg, or the mod
    /// itself in a file that the game can't read.
    Free,
    Open,
}

/// Why a line is left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stays {
    /// Who made something, and what he calls it.
    Credit,
    /// What programs go by.
    Id,
    /// Numbers and signs without a word.
    Wordless,
    /// What explains a setting in its file.
    Setting,
    /// What only shows to who looks for a mistake in a mod.
    Debug,
    /// A text in the code of a mod that is longer than any screen, like the
    /// script of a film. Only who asks for it gets it translated.
    Long,
    /// The game reads it where nobody else can put anything.
    NoPlace,
    /// Only Mangchi could show it: it is translated and the pack is without, or
    /// there is none for this version of the game.
    NeedsMangchi,
}

impl From<Literal> for Stays {
    fn from(why: Literal) -> Self {
        match why {
            Literal::Credit => Self::Credit,
            Literal::Id => Self::Id,
            // The latter is only said of a map's lines.
            Literal::Wordless | Literal::Drawn => Self::Wordless,
        }
    }
}

/// Where a line is from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    /// A mod, by its file from the game folder on.
    Mod(String),
    /// A resource pack or data pack, by where it is as well.
    Pack(String),
    /// The modpack's own quests, scripts and menus.
    Itself,
}

/// How many lines there are, and whose words those have that are there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Lines {
    pub all: usize,
    pub own: usize,
    pub site: usize,
    pub here: usize,
    pub packs: usize,
    /// Of those that are not there, how many moru.gg has.
    pub free: usize,
}

impl Lines {
    /// Those the game shows in the person's language.
    pub fn there(&self) -> usize {
        self.own + self.site + self.here + self.packs
    }

    pub fn left(&self) -> usize {
        self.all - self.there()
    }

    /// None when there is nothing to read. A hundred only when that is all,
    /// and something as soon as there is any.
    pub fn percent(&self) -> Option<u8> {
        percent(self.there(), self.all)
    }

    fn add(&mut self, stands: Stands) {
        self.all += 1;
        match stands {
            Stands::In(By::Own) => self.own += 1,
            Stands::In(By::Site) => self.site += 1,
            Stands::In(By::Here) => self.here += 1,
            Stands::In(By::Pack) => self.packs += 1,
            Stands::Free => self.free += 1,
            Stands::Open => {}
        }
    }
}

/// How many hundredths `there` lines are of `all`, as every screen says it.
pub fn percent(there: usize, all: usize) -> Option<u8> {
    let least = usize::from(there > 0);
    (all > 0).then(|| (there * 100 / all).max(least) as u8)
}

impl std::ops::AddAssign for Lines {
    fn add_assign(&mut self, other: Self) {
        self.all += other.all;
        self.own += other.own;
        self.site += other.site;
        self.here += other.here;
        self.packs += other.packs;
        self.free += other.free;
    }
}

impl std::iter::Sum for Lines {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |mut sum, lines| {
            sum += lines;
            sum
        })
    }
}

/// A mod, a pack or the modpack itself, with what it has to say.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Speaker {
    pub whose: Whose,
    /// What the mod calls itself.
    pub name: Option<String>,
    pub lines: BTreeMap<Purpose, Lines>,
    /// A line that is not there for each purpose that has one, for somebody to
    /// see what is left: what a thing is called, if it can be.
    pub examples: BTreeMap<Purpose, String>,
}

impl Speaker {
    pub fn all(&self) -> Lines {
        self.lines.values().copied().sum()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Speech {
    /// Only those that have a line, in the order of [`Whose`].
    pub speakers: Vec<Speaker>,
    pub stays: BTreeMap<Stays, usize>,
    /// Pictures that may have words. How many lines those are is known once
    /// somebody has read them.
    pub pictures: usize,
    /// [`Lines::free`] is known, not just nothing.
    pub knows_free: bool,
}

impl Speech {
    pub fn all(&self) -> Lines {
        self.speakers.iter().map(Speaker::all).sum()
    }

    /// Of the mod at `path`, from the game folder on. None when it says
    /// nothing.
    pub fn of_mod(&self, path: &str) -> Option<Lines> {
        let found = self
            .speakers
            .binary_search_by(|speaker| match &speaker.whose {
                Whose::Mod(file) => file.as_str().cmp(path),
                Whose::Pack(_) | Whose::Itself => Ordering::Greater,
            });
        Some(self.speakers[found.ok()?].all())
    }
}

/// A pack as it speaks now, and in another version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Voices {
    pub now: Speech,
    pub then: Speech,
    /// Lines that are new in the other version and that nobody has translated.
    pub new_lines: usize,
}

/// What the game folder does not say by itself.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// The files somebody has put there to translate the pack, by their paths
    /// from the game folder on.
    pub placed: BTreeMap<String, By>,
    /// The locks of the translations those are of, and whose they are. They tell
    /// an answer that reads like the original from a line nobody has translated.
    pub locks: Vec<(PathBuf, By)>,
    /// The translation moru.gg has for the pack, if nobody has put it in.
    pub offer: Option<Offered>,
    /// The mods the person wants left as they are, by their ids. What they say
    /// counts nowhere.
    pub skips: BTreeSet<String>,
}

/// A translation, as far as one can tell from afar what is in it.
#[derive(Clone, Debug)]
pub enum Offered {
    /// One that moru.gg has a list of the words of.
    Listed(Choice),
    /// By the hash of the lock it came with.
    Locked { lock: Arc<Lock>, sum: u64 },
}

impl Offered {
    fn sum(&self) -> u64 {
        match self {
            Self::Listed(choice) => moru_core::lock::hash(choice.sha256.as_bytes()),
            Self::Locked { sum, .. } => *sum,
        }
    }
}

/// Counting is done beside a game that runs or a list that is scrolled.
static HALF: LazyLock<ThreadPool> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let pool = ThreadPoolBuilder::new()
        .num_threads(cores.div_ceil(2))
        .thread_name(|at| format!("moru-count-{at}"));
    pool.build().expect("the threads can start")
});

/// File work on as many threads as a count may have.
async fn at_work<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    worker(move || HALF.install(work)).await
}

impl Launcher {
    /// How much of a pack is in the person's language. As long as neither the
    /// pack nor its translations change this is only counted once.
    pub async fn speech(
        &self,
        instance: &Instance,
        languages: &Languages,
        sources: &Sources,
        cancel: &CancellationToken,
    ) -> Result<Speech, Error> {
        let home = self.home(&instance.id)?;
        let _one = self.0.counting.lock().await;
        let shows = self.shows_words(instance).await;
        // Without Mangchi in the pack nobody shows what is in the index.
        let index = if shows {
            let version = instance.version();
            self.index(&version, &languages.to, cancel).await?
        } else {
            Listed::default()
        };
        let stamp = {
            let (game, instance) = (self.game_folder(instance), instance.clone());
            let (languages, sources) = (languages.clone(), sources.clone());
            let (home, sum) = (home.clone(), index.sum);
            worker(move || {
                let stamp = stamp(&game, &instance, &languages, &sources, shows, sum);
                Counted::read(&home, &languages)
                    .ok()
                    .filter(|counted| counted.stamp == stamp)
                    .map(|counted| counted.speech)
                    .ok_or(stamp)
            })
            .await
        };
        let stamp = match stamp {
            Ok(known) => return Ok(known),
            Err(stamp) => stamp,
        };
        let how = self.how(instance, languages, sources, shows);
        let game = self.game_folder(instance);
        let stop = cancel.clone();
        let seen = at_work(move || look::look(&game, &how, &stop)).await?;
        let had = self
            .had(instance, languages, sources, &index, &seen, cancel)
            .await?;
        let languages = languages.clone();
        Ok(at_work(move || {
            let judged = judged(&seen, &had);
            // Without its file it is counted again the next time.
            let _ = kept::write(&home, &languages, stamp, &judged);
            judged.speech
        })
        .await)
    }

    /// How a pack speaks now and as `pack`, before anybody changes it. Of mods
    /// that are not here yet only their words are downloaded.
    pub async fn voices(
        &self,
        id: &str,
        pack: &Pack,
        languages: &Languages,
        sources: &Sources,
        cancel: &CancellationToken,
    ) -> Result<Voices, Error> {
        let _hold = self.store().hold()?;
        let instance = self.instance(id).await?;
        let shows = self.shows_words(&instance).await;
        let how = self.how(&instance, languages, sources, shows);
        let (game, stop) = (self.game_folder(&instance), cancel.clone());
        let looked = how.clone();
        let now = at_work(move || look::look(&game, &looked, &stop)).await?;
        let how = How {
            game: pack.version.game.clone(),
            runs: self.runs_mangchi(&pack.version),
            shows: shows && self.runs_mangchi(&pack.version),
            pictures: false,
            scans: None,
            ..how
        };
        let then = self.look_ahead(&instance, pack, &how, cancel).await?;
        let mut had = Vec::new();
        for (seen, version, shows) in [
            (&now, instance.version(), shows),
            (&then, pack.version.clone(), how.shows),
        ] {
            let index = if shows {
                self.index(&version, &languages.to, cancel).await?
            } else {
                Listed::default()
            };
            had.push(
                self.had(&instance, languages, sources, &index, seen, cancel)
                    .await?,
            );
        }
        Ok(at_work(move || {
            let (will, was) = (had.pop(), had.pop());
            let was = judged(&now, &was.unwrap_or_default());
            let will = judged(&then, &will.unwrap_or_default());
            let known: HashSet<u64> = now.tables.iter().flat_map(look::Table::sums).collect();
            let new = will.open.iter().filter(|(sum, _)| !known.contains(sum));
            Voices {
                new_lines: new.map(|(_, lines)| lines).sum(),
                now: was.speech,
                then: will.speech,
            }
        })
        .await)
    }

    /// The lines of one that speaks in a pack, as they were when they were
    /// counted.
    pub async fn wording(
        &self,
        id: &str,
        languages: &Languages,
        whose: &Whose,
    ) -> Result<Vec<Wording>, Error> {
        let of = Of::Whose(whose.clone());
        self.kept(id, languages, of).await
    }

    /// The lines that are left as they are for one reason.
    pub async fn stayed(
        &self,
        id: &str,
        languages: &Languages,
        why: Stays,
    ) -> Result<Vec<Stayed>, Error> {
        self.kept(id, languages, Of::Stays(why)).await
    }

    /// The lines that only Mangchi showed when they were counted, as far as
    /// moru.gg has words for them. None of them is in the pack's files, so
    /// whoever translates those finds them there untranslated.
    pub async fn shown(&self, id: &str, languages: &Languages) -> Result<Vec<Shown>, Error> {
        self.kept(id, languages, Of::Shown).await
    }

    async fn kept<T: DeserializeOwned + Send + 'static>(
        &self,
        id: &str,
        languages: &Languages,
        of: Of,
    ) -> Result<Vec<T>, Error> {
        let (home, languages) = (self.home(id)?, languages.clone());
        worker(move || kept::read(&home, &languages, &of)).await
    }

    /// Whether what moru.gg has is shown in a pack without being put in.
    pub async fn shows_words(&self, instance: &Instance) -> bool {
        matches!(
            self.with_mangchi(instance).await,
            WithMangchi::Wanted { .. } | WithMangchi::Theirs
        )
    }

    fn how(
        &self,
        instance: &Instance,
        languages: &Languages,
        sources: &Sources,
        shows: bool,
    ) -> How {
        How {
            languages: languages.clone(),
            game: instance.game.clone(),
            ours: instance.mangchi.clone(),
            placed: Arc::new(sources.placed.clone()),
            locks: sources.locks.clone(),
            skips: sources
                .skips
                .iter()
                .map(|id| normalize_mod_id(id))
                .collect(),
            runs: self.runs_mangchi(&instance.version()),
            shows,
            pictures: true,
            scans: self.0.scans.clone(),
        }
    }

    /// Everything that could give the lines of `seen` their words.
    async fn had(
        &self,
        instance: &Instance,
        languages: &Languages,
        sources: &Sources,
        index: &Listed,
        seen: &Seen,
        cancel: &CancellationToken,
    ) -> Result<Had, Error> {
        let shelf = self.shelf(index, seen, cancel).await?;
        let offer = match &sources.offer {
            Some(Offered::Listed(choice)) => self.offered(choice, cancel).await?,
            Some(Offered::Locked { lock, .. }) => {
                Some(judge::Offer::locked(lock.clone(), languages))
            }
            None => None,
        };
        let given = if seen.shows {
            self.chosen(instance).await
        } else {
            Vec::new()
        };
        Ok(Had {
            shelf,
            given,
            offer,
        })
    }
}

/// Whose a file is that the game folder has: `placed` knows of some.
fn whose(archive: &str, path: &str) -> Whose {
    use moru_core::handlers::PACK_ROOTS;
    if crate::pack::is_mod(archive) {
        return Whose::Mod(archive.to_owned());
    }
    if !archive.is_empty() {
        return Whose::Pack(archive.to_owned());
    }
    // A pack that is a folder.
    let folder = PACK_ROOTS.iter().find_map(|(root, _)| {
        let rest = path.strip_prefix(root)?.strip_prefix('/')?;
        let (name, _) = rest.split_once('/')?;
        Some(&path[..root.len() + 1 + name.len()])
    });
    folder.map_or(Whose::Itself, |folder| Whose::Pack(folder.to_owned()))
}

/// Whose the words in the file at `path` are.
fn by(path: &str, placed: &BTreeMap<String, By>) -> By {
    let archive = split_member(path).map_or("", |(archive, _)| archive);
    let is_placed = |path: &str| placed.get(path).copied();
    is_placed(archive)
        .or_else(|| is_placed(path))
        .unwrap_or_else(|| match whose(archive, path) {
            Whose::Pack(pack) if pack.starts_with("resourcepacks/") => By::Pack,
            _ => By::Own,
        })
}

/// Changes with whatever could change the count: the files with words by
/// their names, sizes and ages, and what is known of translations for them.
fn stamp(
    game: &Path,
    instance: &Instance,
    languages: &Languages,
    sources: &Sources,
    shows: bool,
    index: u64,
) -> u64 {
    let offer = sources.offer.as_ref().map(Offered::sum);
    let mut all = format!(
        "{RULES} {languages:?} {:?} {shows} {index} {offer:?} {:?} {:?}",
        instance.version(),
        sources.placed,
        sources.skips
    );
    let mut add = |name: &str, path: &Path| {
        let about = path.metadata().ok();
        let age = about.as_ref().and_then(|about| about.modified().ok());
        let size = about.map_or(0, |about| about.len());
        all.push_str(&format!("\n{name} {size} {}", age.map_or(0, millis)));
    };
    for folder in moru_core::scanner::FOLDERS {
        for name in files::all_in(&game.join(folder)) {
            add(&name, &game.join(folder).join(&name));
        }
    }
    add("options.txt", &game.join("options.txt"));
    let locks = sources.locks.iter().map(|(path, _)| path);
    for path in instance.translations.iter().chain(locks) {
        add("translation", path);
    }
    moru_core::lock::hash(all.as_bytes())
}

/// Another moru may see other lines in the same files. The number goes up when
/// this one does.
const RULES: &str = concat!(env!("CARGO_PKG_VERSION"), " 11");
