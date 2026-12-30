//! What moru.gg has for the mods and packs of one version of the game, as it
//! lays it out for the mod Mangchi: an index, and a file for each mod and
//! each pack that is called by its checksum and never changes.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use moru_core::handlers::Handler;
use moru_core::rows;
use rayon::prelude::*;
use serde::de::{DeserializeOwned, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::By;
use super::choices::Choice;
use super::judge::{Offer, Text, Words};
use super::look::{Names, Now, Seen, Table};
use crate::download::{Checksum, Fetch, worker};
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::loader::LoaderKind;
use crate::setup::Version;
use crate::{CancellationToken, Launcher};

/// It is written anew every six hours.
const FRESH: Duration = Duration::from_secs(60 * 60);
/// Unpacked. Mangchi throws away what is larger, too.
const LARGEST: u64 = 32 * 1024 * 1024;

/// An index, and which one it is.
#[derive(Default)]
pub(super) struct Listed {
    pub sum: u64,
    index: Index,
}

#[derive(Default, Deserialize)]
struct Index {
    format: u32,
    /// By the namespace of the mod: the file's SHA-256, its size, and who made it.
    #[serde(default)]
    files: HashMap<String, (String, u64, IgnoredAny)>,
    #[serde(default)]
    modpacks: Vec<Modpack>,
}

#[derive(Deserialize)]
struct Modpack {
    file: (String, u64, IgnoredAny),
    #[serde(flatten)]
    marks: Marks,
}

/// What a pack is recognised by, whatever it is called.
#[derive(Deserialize)]
pub(super) struct Marks {
    #[serde(default)]
    marks: Vec<String>,
    #[serde(default)]
    mods: Vec<String>,
}

impl Marks {
    /// How surely this is the pack `names` are of: by half of its quests, or by
    /// three in four of the mods hardly anybody else has.
    pub(super) fn fits(&self, names: &Names) -> Option<(bool, usize)> {
        let marks = self.marks.iter();
        let marks = marks.filter(|mark| names.quests.contains(*mark));
        let marks = marks.count();
        if marks * 2 > self.marks.len() {
            return Some((true, marks));
        }
        let mods = self
            .mods
            .iter()
            .filter(|name| names.namespaces.contains(*name));
        let mods = mods.count();
        (!self.mods.is_empty() && mods * 4 >= self.mods.len() * 3).then_some((false, mods))
    }
}

/// `[translation, hash of the original, a mark]`. One without the hash says
/// nothing of what it was made for.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    words: Box<str>,
    of: Option<u64>,
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Rows;
        impl<'de> Visitor<'de> for Rows {
            type Value = Row;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a translation and the hash of its original")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut all: A) -> Result<Row, A::Error> {
                let words = all.next_element()?.unwrap_or_default();
                let hash = all.next_element::<Option<String>>()?.flatten();
                while all.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Row {
                    words,
                    of: hash.and_then(|hash| u64::from_str_radix(&hash, 16).ok()),
                })
            }
        }
        from.deserialize_seq(Rows)
    }
}

/// The words of one namespace.
#[derive(Debug, Default, Deserialize)]
struct Known {
    #[serde(default)]
    lang: HashMap<String, Vec<Row>>,
    /// Whole pages of books, by their way below the namespace's folder.
    #[serde(default)]
    pages: HashMap<String, IgnoredAny>,
    /// What [`rows::page`] says of them.
    #[serde(skip)]
    whole: HashSet<String>,
}

/// A file with the translation of a pack.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Given {
    #[serde(default)]
    mods: HashMap<String, Known>,
    #[serde(default)]
    quests: HashMap<String, Vec<Row>>,
    /// By the hash of what they were.
    #[serde(default)]
    shown: HashMap<String, Box<str>>,
    /// Those that are only known by their place in a file of the pack.
    #[serde(default)]
    files: HashMap<String, IgnoredAny>,
    #[serde(skip)]
    hashes: HashMap<u64, Box<str>>,
}

/// Everything there is for a pack.
#[derive(Default)]
pub(super) struct Shelf {
    mods: HashMap<String, Known>,
    packs: Vec<Given>,
}

impl Known {
    /// Its pages are known by what they are in every language from here on.
    fn settle(&mut self, name: &str) {
        let pages = std::mem::take(&mut self.pages).into_keys();
        let pages = pages.filter_map(|page| rows::page(&format!("assets/{name}/{page}")));
        self.whole = pages.collect();
    }

    fn find(&self, text: &Text) -> Option<Words<'_>> {
        if text.page.is_some_and(|page| self.whole.contains(page)) {
            return Some(vec![None; text.rows.len()]);
        }
        if text.table.kind != Handler::Language {
            return None;
        }
        let rows = |key: &str| self.lang.get(key).map_or(&[][..], Vec::as_slice);
        let whole = || {
            let mut first = rows(&text.rows.first()?.key).iter();
            let whole = first.find(|row| row.of == Some(text.sum))?;
            Some(text.cut(&whole.words))
        };
        let one = |row: &&super::look::Row| {
            let sum = moru_core::lock::hash(row.source.as_bytes());
            let mut rows = rows(&row.key).iter();
            let fits = rows.find(|row| row.of.is_none_or(|of| of == sum))?;
            Some(Some(&*fits.words))
        };
        let several = text.rows.len() > 1;
        several
            .then(whole)
            .flatten()
            .or_else(|| text.rows.iter().map(one).collect())
    }
}

impl Given {
    pub(super) fn read(path: &Path) -> Result<Self, Error> {
        let mut given: Self = unpacked(&files::read(path)?, &path.display().to_string())?;
        for (name, known) in &mut given.mods {
            known.settle(name);
        }
        let quests = given.quests.values().flatten();
        let quests = quests.filter_map(|row| Some((row.of?, row.words.clone())));
        let shown = std::mem::take(&mut given.shown).into_iter();
        let shown =
            shown.filter_map(|(hash, words)| Some((u64::from_str_radix(&hash, 16).ok()?, words)));
        given.hashes = quests.chain(shown).collect();
        Ok(given)
    }

    pub(super) fn find(&self, text: &Text) -> Option<Words<'_>> {
        if let Some(words) = self.hashes.get(&text.sum) {
            return Some(text.cut(words));
        }
        let table = text.table;
        let known = self.mods.get(table.holder());
        if let Some(words) = known.and_then(|known| known.find(text)) {
            return Some(words);
        }
        if table.kind == Handler::Language {
            return None;
        }
        let by_key = |row: &&super::look::Row| {
            let rows = self.quests.get(&row.key)?;
            let words = &rows.iter().find(|row| row.of.is_none())?.words;
            Some(Some(&**words))
        };
        let words: Option<Words> = text.rows.iter().map(by_key).collect();
        // A place in a file is written in another way there: the file is
        // translated as far as somebody went.
        words.or_else(|| {
            let is_there = self.files.contains_key(&table.path().to_lowercase());
            is_there.then(|| vec![None; text.rows.len()])
        })
    }
}

impl Shelf {
    pub(super) fn find(&self, text: &Text) -> Option<Words<'_>> {
        let mut packs = self.packs.iter();
        packs.find_map(|pack| pack.find(text)).or_else(|| {
            let known = self.mods.get(text.table.holder())?;
            known.find(text)
        })
    }
}

/// `1.20.1/fabric/ko_kr`; none for the game alone, which has no pack.
pub(super) fn folder_of(version: &Version, language: &str) -> Result<Option<String>, Error> {
    let Some(loader) = &version.loader else {
        return Ok(None);
    };
    // Quilt runs what is made for Fabric.
    let loader = match loader.kind {
        LoaderKind::Quilt => LoaderKind::Fabric,
        loader => loader,
    };
    let (game, language) = (files::single(&version.game)?, files::single(language)?);
    let loader = loader.name().to_lowercase();
    Ok(Some(format!("{game}/{loader}/{language}")))
}

/// JSON, packed or not.
pub(super) fn unpacked<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T, Error> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return files::json(bytes, what);
    }
    let mut out = Vec::new();
    let unpacked = flate2::read::GzDecoder::new(bytes)
        .take(LARGEST)
        .read_to_end(&mut out);
    unpacked.map_err(|error| Error::unreadable(what, error))?;
    files::json(&out, what)
}

impl Launcher {
    /// The folder with the files of translations, which Mangchi reads as well.
    pub(crate) fn words_folder(&self) -> PathBuf {
        let theirs = self
            .0
            .mangchi
            .as_ref()
            .and_then(|mangchi| mangchi.files.clone());
        theirs.unwrap_or_else(|| self.0.root.join("words"))
    }

    /// What moru.gg has for a version of the game: the last one it said
    /// without the network, and nothing if there was none.
    pub(super) async fn index(
        &self,
        version: &Version,
        language: &str,
        cancel: &CancellationToken,
    ) -> Result<Listed, Error> {
        let Some(folder) = folder_of(version, language)? else {
            return Ok(Listed::default());
        };
        let address = self.0.sites.words.trim_end_matches('/');
        let url = format!("{address}/{folder}.json.gz");
        let kept = format!("words-{}.json.gz", folder.replace('/', "-"));
        let kept = self.store().lists().join(kept);
        let found = self.0.downloads.document(&url, &kept, FRESH, cancel).await;
        let bytes = match found {
            Ok(found) => found.bytes,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => return Ok(Listed::default()),
        };
        let index: Index = unpacked(&bytes, &url)?;
        if index.format != 1 {
            return Ok(Listed::default());
        }
        Ok(Listed {
            sum: moru_core::lock::hash(&bytes),
            index,
        })
    }

    /// Gets what is in an index for what is in a pack.
    pub(super) async fn shelf(
        &self,
        listed: &Listed,
        seen: &Seen,
        cancel: &CancellationToken,
    ) -> Result<Shelf, Error> {
        let index = &listed.index;
        let address = self.0.sites.words.trim_end_matches('/');
        let downloads = &self.0.downloads;
        let mut packs: Vec<_> = index
            .modpacks
            .iter()
            .filter_map(|pack| Some((pack.marks.fits(&seen.names)?, &pack.file)))
            .collect();
        packs.sort_by_key(|(fits, _)| std::cmp::Reverse(*fits));
        let is_open = |table: &&Table| table.rows.iter().any(|row| row.now == Now::Open);
        let open = seen.tables.iter().filter(is_open);
        let spoken: HashSet<&str> = open.map(|table| table.namespace.as_str()).collect();
        let mods = index
            .files
            .iter()
            .filter(|(name, _)| spoken.contains(name.as_str()));
        let mods: Vec<(String, PathBuf)> = mods
            .map(|(name, file)| (name.clone(), self.word_file(&file.0)))
            .collect();
        let packs: Vec<&(String, u64, IgnoredAny)> =
            packs.into_iter().map(|(_, file)| file).collect();
        let all = packs.iter().copied().chain(
            index
                .files
                .iter()
                .filter(|(name, _)| spoken.contains(name.as_str()))
                .map(|(_, file)| file),
        );
        let fetches = all.map(|(sha256, size, _)| {
            let checksum = Checksum::parse(sha256);
            let checksum = checksum.ok_or_else(|| Error::unreadable(sha256, "a bad checksum"))?;
            let from = format!("{address}/files/{sha256}.json.gz");
            Ok(Fetch::new(from, self.word_file(sha256), checksum).size(*size))
        });
        let fetches = fetches.collect::<Result<Vec<_>, Error>>()?;
        // Whatever else goes wrong, what came until then still counts.
        if let Err(Error::Cancelled) = downloads.get(fetches, &|_| {}, cancel).await {
            return Err(Error::Cancelled);
        }
        let packs: Vec<PathBuf> = packs.iter().map(|file| self.word_file(&file.0)).collect();
        Ok(worker(move || Shelf {
            mods: mods
                .into_par_iter()
                .filter_map(|(name, path)| {
                    let bytes = files::read(&path).ok()?;
                    let mut known: Known = unpacked(&bytes, "words").ok()?;
                    known.settle(&name);
                    Some((name, known))
                })
                .collect(),
            packs: packs
                .par_iter()
                .filter_map(|path| Given::read(path).ok())
                .collect(),
        })
        .await)
    }

    /// What there is to a translation of a pack that moru.gg lists; nothing
    /// when it does not come.
    pub(super) async fn offered(
        &self,
        choice: &Choice,
        cancel: &CancellationToken,
    ) -> Result<Option<Offer>, Error> {
        let file = self.file_of(choice)?;
        match self.0.downloads.get(vec![file], &|_| {}, cancel).await {
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => return Ok(None),
            Ok(_) => {}
        }
        let path = self.word_file(&choice.sha256);
        Ok(worker(move || Given::read(&path).ok().map(Offer::Given)).await)
    }

    /// The file of a translation, to be fetched if it is not here yet.
    pub(super) fn file_of(&self, choice: &Choice) -> Result<Fetch, Error> {
        let bad = || Error::unreadable(&choice.sha256, "a bad checksum");
        let checksum = Checksum::parse(&choice.sha256).ok_or_else(bad)?;
        let address = self.0.sites.words.trim_end_matches('/');
        let url = format!("{address}/files/{}.json.gz", choice.sha256);
        Ok(Fetch::new(url, self.word_file(&choice.sha256), checksum).size(choice.size))
    }

    /// The translations the person chose for a pack, and whose they are.
    pub(super) async fn chosen(&self, instance: &Instance) -> Vec<(Given, By)> {
        let (paths, theirs) = (instance.translations.clone(), self.words_folder());
        worker(move || {
            let given = paths.iter().filter_map(|path| {
                let is_theirs = path.starts_with(&theirs);
                let by = if is_theirs { By::Site } else { By::Here };
                Some((Given::read(path).ok()?, by))
            });
            given.collect()
        })
        .await
    }

    pub(super) fn word_file(&self, sha256: &str) -> PathBuf {
        self.words_folder().join(format!("{sha256}.json.gz"))
    }
}
