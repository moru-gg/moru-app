//! The translations of a pack that moru.gg has, for who would rather choose
//! than have the best one by itself.

use std::cmp::Reverse;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use super::Languages;
use super::look;
use super::shelf::{Marks, folder_of, unpacked};
use crate::download::worker;
use crate::error::Error;
use crate::instance::Instance;
use crate::setup::Version;
use crate::{CancellationToken, Launcher};

/// It is written anew every six hours, and only read when somebody looks.
const FRESH: Duration = Duration::from_secs(60 * 60);

/// A translation of a pack that somebody shared.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// What moru.gg calls it.
    pub id: String,
    /// The pack it was made for, and the version of that.
    pub name: String,
    pub version: String,
    pub uploader: Option<String>,
    pub by: Maker,
    /// The day its file changed last: `2026-12-01`.
    pub date: String,
    pub lines: usize,
    pub reviews: Option<Reviews>,
    /// How many said in the game whether it works, and how many that it does.
    pub checks: Option<(u32, u32)>,
    pub is_chosen: bool,
    pub(super) sha256: String,
    pub(super) size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Maker {
    Hand,
    #[serde(other)]
    Model,
}

/// What people said of it on moru.gg.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Reviews {
    pub count: u32,
    /// How many of them say that it works.
    pub works: u32,
    /// Out of five.
    pub stars: f32,
}

#[derive(Deserialize)]
struct Choices {
    format: u32,
    #[serde(default)]
    modpacks: Vec<Modpack>,
    #[serde(default)]
    packs: Vec<Shared>,
}

#[derive(Deserialize)]
struct Modpack {
    files: Vec<File>,
    #[serde(flatten)]
    marks: Marks,
}

/// Which translation it is of, the file's SHA-256, its size, its lines, and
/// perhaps a mark.
#[derive(Deserialize)]
struct File(
    usize,
    String,
    u64,
    usize,
    #[serde(default)] serde::de::IgnoredAny,
);

#[derive(Deserialize)]
struct Shared {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    by: Maker,
    #[serde(default)]
    date: String,
    #[serde(default)]
    reviews: Option<Reviews>,
    #[serde(default)]
    checks: Option<Checks>,
}

#[derive(Deserialize)]
struct Checks {
    count: u32,
    works: u32,
}

impl Launcher {
    /// The list of them for a version of the game, and where it is from. There
    /// is none where nobody has translated anything.
    async fn choices(
        &self,
        version: &Version,
        language: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<(Vec<u8>, String)>, Error> {
        let Some(folder) = folder_of(version, language)? else {
            return Ok(None);
        };
        let address = self.0.sites.words.trim_end_matches('/');
        let url = format!("{address}/{folder}/choices.json.gz");
        let kept = format!("words-{}-choices.json.gz", folder.replace('/', "-"));
        let kept = self.store().lists().join(kept);
        match self.0.downloads.document(&url, &kept, FRESH, cancel).await {
            Ok(found) => Ok(Some((found.bytes, url))),
            Err(Error::Refused { status: 404, .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether the mod can show this very translation in a pack that is not
    /// here yet. `id` is what moru.gg calls it.
    pub async fn can_show(
        &self,
        id: &str,
        version: &Version,
        language: &str,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let Some((bytes, url)) = self.choices(version, language, cancel).await? else {
            return Ok(false);
        };
        let id = id.to_owned();
        worker(move || {
            let choices: Choices = unpacked(&bytes, &url)?;
            let mut files = choices.modpacks.iter().flat_map(|pack| &pack.files);
            let is_it = |File(place, ..): &File| {
                let shared = choices.packs.get(*place);
                shared.is_some_and(|shared| shared.id == id)
            };
            Ok(choices.format == 1 && files.any(is_it))
        })
        .await
    }

    /// The translations moru.gg has for a pack, the best first, which is the
    /// one that is shown as long as nobody has chosen.
    pub async fn translations(
        &self,
        instance: &Instance,
        languages: &Languages,
        cancel: &CancellationToken,
    ) -> Result<Vec<Choice>, Error> {
        let version = instance.version();
        let Some((bytes, url)) = self.choices(&version, &languages.to, cancel).await? else {
            return Ok(Vec::new());
        };
        let (game, chosen) = (self.game_folder(instance), instance.choice.clone());
        worker(move || {
            let choices: Choices = unpacked(&bytes, &url)?;
            if choices.format != 1 {
                return Ok(Vec::new());
            }
            let names = look::names(&game);
            let mut packs: Vec<_> = choices
                .modpacks
                .into_iter()
                .filter_map(|pack| Some((pack.marks.fits(&names)?, pack.files)))
                .collect();
            packs.sort_by_key(|(fits, _)| Reverse(*fits));
            let files = packs.into_iter().next().map(|(_, files)| files);
            let all = files.into_iter().flatten().filter_map(|file| {
                let File(place, sha256, size, lines, _) = file;
                let shared = choices.packs.get(place)?;
                Some(Choice {
                    id: shared.id.clone(),
                    name: shared.name.clone(),
                    version: shared.version.clone().unwrap_or_default(),
                    uploader: shared.uploader.clone(),
                    by: shared.by,
                    date: shared.date.clone(),
                    lines,
                    reviews: shared.reviews,
                    checks: shared
                        .checks
                        .as_ref()
                        .map(|checks| (checks.count, checks.works)),
                    is_chosen: chosen.as_ref() == Some(&shared.id),
                    sha256,
                    size,
                })
            });
            Ok(all.collect())
        })
        .await
    }

    /// Shows this translation of a pack before all others, and with `None`
    /// again the best there is. A game that runs changes over at once. What
    /// the person translated himself still comes with it. `language` is what
    /// the game is in with it, unless he chose another.
    pub async fn choose(
        &self,
        instance: &Instance,
        choice: Option<&Choice>,
        language: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Instance, Error> {
        let mut first: Option<PathBuf> = None;
        if let Some(choice) = choice {
            let file = self.file_of(choice)?;
            self.0.downloads.get(vec![file], &|_| {}, cancel).await?;
            first = Some(self.word_file(&choice.sha256));
        }
        // The record as it is now: a page may have been open for long.
        let mut instance = self.instance(&instance.id).await?;
        let theirs = self.words_folder();
        instance
            .translations
            .retain(|path| !path.starts_with(&theirs));
        instance.translations.splice(..0, first);
        instance.choice = choice.map(|choice| choice.id.clone());
        instance.go_into(language);
        self.save(&instance).await?;
        self.tell_mangchi(&instance).await?;
        Ok(instance)
    }

    /// Gets the chosen translation of a pack once more if somebody corrected
    /// it since. The best time is while the game runs. Says whether it did.
    pub async fn renew_choice(
        &self,
        instance: &Instance,
        languages: &Languages,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        if instance.choice.is_none() {
            return Ok(false);
        }
        let all = self.translations(instance, languages, cancel).await?;
        let Some(chosen) = all.into_iter().find(|choice| choice.is_chosen) else {
            // Taken away again on moru.gg; what is here goes on.
            return Ok(false);
        };
        let path = self.word_file(&chosen.sha256);
        if instance.translations.contains(&path) {
            return Ok(false);
        }
        self.choose(instance, Some(&chosen), None, cancel).await?;
        Ok(true)
    }
}
