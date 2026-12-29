//! What Mangchi, the mod for a running game, shows in another language, and
//! the file it takes the translation of a modpack from.
//!
//! [`Translation::of`] makes that file of the rows that
//! [`output::generate`](crate::output::generate) makes the resource pack and
//! the overrides of, for whoever plays without the mod. [`Kind`] is the list
//! of what the mod can show at all, and [`Installed`] tells which rows it
//! would find in a pack.

mod installed;
mod join;
mod kind;
mod make;
mod pages;
mod pictures;
mod quests;
#[cfg(test)]
mod tests;
mod text;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, BufWriter, Read};
use std::sync::LazyLock;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use regex::Regex;
use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub use installed::{Installed, InstalledLine};
pub use join::{Joined, Left};
pub use kind::{Kind, knows, only_here, without};
pub use make::{Unused, Why};
pub use pictures::{MAX_LETTERS, MAX_PICTURES, PicturePlace, Pictures, Recipe};
pub(crate) use text::is_phrase;

/// The versions of the game that the mod is released for, each with its
/// loaders. The mod has the same file, and a test that it is right.
const GAMES: &str = include_str!("mangchi/games.txt");

fn loaders(game: &str) -> impl Iterator<Item = &'static str> {
    let mut lines = GAMES.lines();
    let found = lines.find_map(|line| line.strip_prefix(game)?.strip_prefix(' '));
    found.into_iter().flat_map(|loaders| loaders.split(' '))
}

/// Whether there is a mod for this version of the game, under some loader.
pub fn runs_in(game: &str) -> bool {
    loaders(game).next().is_some()
}

/// Whether a pack with this loader, `fabric` or `Fabric`, may have it in.
pub fn runs_under(game: &str, loader: &str) -> bool {
    loaders(game).any(|one| one.eq_ignore_ascii_case(loader))
}

/// The same where nobody may know the loader: then it is enough that there is
/// a mod for some.
pub fn may_run(game: &str, loader: Option<&str>) -> bool {
    loader.map_or_else(|| runs_in(game), |loader| runs_under(game, loader))
}

/// What the game calls the mod, and its texts.
pub(crate) const ID: &str = "mangchi";

/// What the file is called where it lies beside the job it is of.
pub const FILE_NAME: &str = "moru.json.gz";
/// Unpacked. The mod throws away what is larger.
pub const MAX_BYTES: usize = 32 << 20;

static NAMESPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9_.-]{1,64}$").expect("the pattern compiles"));

/// Whether the mod takes texts for a namespace of this name.
fn is_namespace(name: &str) -> bool {
    NAMESPACE.is_match(name) && name.bytes().any(|byte| byte != b'.')
}

/// The translations of a line by its key, the first that fits first.
pub type Rows = BTreeMap<String, Vec<Row>>;

/// The translation of a modpack, in the form of the mod.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Translation {
    /// The version of the game it is for, which only moru.gg reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// By namespace.
    #[serde(deserialize_with = "read_mods")]
    pub mods: BTreeMap<String, Texts>,
    /// By the keys FTB Quests has in its own language files, with `.3` for
    /// the fourth line of a list.
    pub quests: Rows,
    /// Texts without a key, by the hash of the original.
    #[serde(serialize_with = "write_shown", deserialize_with = "read_shown")]
    pub shown: BTreeMap<u64, String>,
    /// Which of those above may be shown although they are a word by itself,
    /// and where the mod has to find them for that. On a sign it is not the
    /// word but the two lines it is one of, with a break between them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(serialize_with = "write_words", deserialize_with = "read_words")]
    pub words: BTreeMap<WordPlace, BTreeSet<u64>>,
    /// Texts whose original nobody knows, by the file of the modpack they
    /// stand in and the way to them in there. The app makes none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, BTreeMap<String, String>>,
    /// Pictures of no namespace, by their path in the game folder.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "read_pictures")]
    pub pictures: Pictures,
    /// The pages that are of files the modpack brings itself, by namespace. Only
    /// moru.gg reads it: they are not for somebody who has just the mod.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub own: BTreeMap<String, BTreeSet<String>>,
}

/// Where a text comes from, for one that is a word by itself. Anybody may have
/// written the same on a sign or a chest, and that stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WordPlace {
    /// The title or the description of one.
    Advancement,
    /// The name of an item, or what stands below it.
    Item,
    /// What a function says in the chat, as a title or over a boss's bar, and
    /// what a dialog says.
    Said,
    /// On a sign in a building the game puts into the world.
    Sign,
}

impl WordPlace {
    const ALL: [WordPlace; 4] = [
        WordPlace::Advancement,
        WordPlace::Item,
        WordPlace::Said,
        WordPlace::Sign,
    ];

    fn name(self) -> &'static str {
        match self {
            WordPlace::Advancement => "advancement",
            WordPlace::Item => "item",
            WordPlace::Said => "said",
            WordPlace::Sign => "sign",
        }
    }
}

/// The translation of what one namespace has. moru.gg has a file with nothing
/// else for each mod.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    /// Lines by their keys, those in the code of the mod by
    /// [`code_text::key`](crate::jar::code_text::key).
    pub lang: Rows,
    /// Whole pages of guide books, by their paths below the namespace.
    pub pages: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "read_pictures")]
    pub pictures: Pictures,
}

/// One translation of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    /// The [`hash`](crate::lock::hash) of what it was made of. None for one
    /// whose sentence goes on in the next line, which only says something
    /// together with those, and in translations from before that was kept.
    pub source: Option<u64>,
    /// Whether it goes over what the mod itself says in this language.
    pub corrects: bool,
}

impl Translation {
    /// The file, unless there are more quests and texts than it has room for.
    /// The same translation always makes the same bytes.
    pub fn write(&self) -> Vec<u8> {
        // With no time in its head.
        let packed = GzEncoder::new(Vec::new(), Compression::best());
        let mut out = BufWriter::new(packed);
        serde_json::to_writer(&mut out, self).expect("a translation is plain data");
        let packed = out.into_inner().map_err(io::IntoInnerError::into_error);
        let bytes = packed.and_then(GzEncoder::finish);
        bytes.expect("nothing goes wrong in memory")
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        unpacked(bytes)
    }

    /// Takes out what the file has no room for: first the pictures, then the
    /// texts by their place, then the last mods. False when not even the
    /// quests and the texts without a key fit.
    #[must_use]
    pub fn fit(&mut self) -> bool {
        self.fit_into(MAX_BYTES)
    }

    fn fit_into(&mut self, most: usize) -> bool {
        if size(self) <= most {
            return true;
        }
        self.pictures.clear();
        for texts in self.mods.values_mut() {
            texts.pictures.clear();
        }
        self.mods.retain(|_, texts| !texts.is_empty());
        if size(self) > most {
            self.files.clear();
        }
        loop {
            let over = size(self).saturating_sub(most);
            if over == 0 || self.mods.is_empty() {
                return over == 0;
            }
            // As many as make up for it, since it takes long to measure all.
            let mut gone = 0;
            while gone < over
                && let Some((name, texts)) = self.mods.pop_last()
            {
                self.own.remove(&name);
                gone += size(&name) + size(&texts) + 2;
            }
        }
    }

    /// Puts in how the picture is drawn that a scan calls `path`. `recipe` is
    /// a `moru_recipe::Recipe`. False when the game has no way to such a
    /// picture, or the file as many as it takes.
    pub fn add_picture(&mut self, path: &str, recipe: &impl Serialize) -> bool {
        let (Some(place), Some(recipe)) = (PicturePlace::of(path), Recipe::new(recipe)) else {
            return false;
        };
        let has_room = self.count_pictures() < MAX_PICTURES;
        let of = match place.namespace {
            Some(namespace) if !is_namespace(namespace) => return false,
            Some(namespace) => &mut self.mods.entry(namespace.to_owned()).or_default().pictures,
            None => &mut self.pictures,
        };
        match of.get_mut(&*place.name) {
            Some(all) => recipe.add_to(all),
            None if has_room => {
                of.insert(place.name.into_owned(), vec![recipe]);
                true
            }
            None => false,
        }
    }

    fn count_pictures(&self) -> usize {
        let of_mods = self.mods.values().map(|texts| texts.pictures.len());
        of_mods.sum::<usize>() + self.pictures.len()
    }

    fn has_picture(&self, place: &PicturePlace<'_>) -> bool {
        let of = match place.namespace {
            Some(namespace) => self.mods.get(namespace).map(|texts| &texts.pictures),
            None => Some(&self.pictures),
        };
        of.is_some_and(|pictures| pictures.contains_key(&*place.name))
    }

    /// Adds what `other` says and this doesn't.
    pub fn add(&mut self, other: Translation) {
        fn put<K: Ord, V>(into: &mut BTreeMap<K, V>, from: BTreeMap<K, V>) {
            for (key, value) in from {
                into.entry(key).or_insert(value);
            }
        }
        for (namespace, texts) in other.mods {
            let into = self.mods.entry(namespace).or_default();
            add_rows(&mut into.lang, texts.lang);
            put(&mut into.pages, texts.pages);
            add_pictures(&mut into.pictures, texts.pictures);
        }
        add_rows(&mut self.quests, other.quests);
        put(&mut self.shown, other.shown);
        for (place, words) in other.words {
            self.words.entry(place).or_default().extend(words);
        }
        for (file, texts) in other.files {
            put(self.files.entry(file).or_default(), texts);
        }
        add_pictures(&mut self.pictures, other.pictures);
        for (namespace, pages) in other.own {
            self.own.entry(namespace).or_default().extend(pages);
        }
    }
}

fn add_rows(into: &mut Rows, from: Rows) {
    for (key, rows) in from {
        let all = into.entry(key).or_default();
        for row in rows {
            if all.iter().all(|other| other.source != row.source) {
                all.push(row);
            }
        }
        // One without its original fits anything.
        all.sort_by_key(|row| row.source.is_none());
    }
}

fn add_pictures(into: &mut Pictures, from: Pictures) {
    for (path, recipes) in from {
        let all = into.entry(path).or_default();
        for recipe in recipes {
            recipe.add_to(all);
        }
    }
}

impl Texts {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        unpacked(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.lang.is_empty() && self.pages.is_empty() && self.pictures.is_empty()
    }
}

fn unpacked<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    let mut json = Vec::new();
    let read = GzDecoder::new(bytes)
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut json);
    read.map_err(|error| error.to_string())?;
    if json.len() > MAX_BYTES {
        return Err("it is larger than the mod takes".to_owned());
    }
    serde_json::from_slice(&json).map_err(|error| error.to_string())
}

/// How long the JSON of `value` is.
fn size(value: &impl Serialize) -> usize {
    struct Count(usize);
    impl io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).expect("a translation is plain data");
    count.0
}

/// `[text]`, `[text, hash]` or `[text, hash, 1]`.
impl Serialize for Row {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut row = to.serialize_seq(None)?;
        row.serialize_element(&self.text)?;
        if self.source.is_some() || self.corrects {
            let source = self.source.map(|hash| format!("{hash:016x}"));
            row.serialize_element(&source)?;
        }
        if self.corrects {
            row.serialize_element(&1)?;
        }
        row.end()
    }
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Parts;
        impl<'de> Visitor<'de> for Parts {
            type Value = Row;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a translation and the hash of its original")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut parts: A) -> Result<Row, A::Error> {
                let text = parts.next_element()?.unwrap_or_default();
                let source = parts.next_element::<Option<String>>()?.flatten();
                let corrects = parts.next_element::<Option<u8>>()?.flatten() == Some(1);
                while parts.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Row {
                    text,
                    source: source.and_then(|hash| read_hash(&hash)),
                    corrects,
                })
            }
        }
        from.deserialize_seq(Parts)
    }
}

fn read_hash(hash: &str) -> Option<u64> {
    let is_one = hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_one.then(|| u64::from_str_radix(hash, 16).ok()).flatten()
}

fn write_shown<S: Serializer>(shown: &BTreeMap<u64, String>, to: S) -> Result<S::Ok, S::Error> {
    to.collect_map(
        shown
            .iter()
            .map(|(hash, text)| (format!("{hash:016x}"), text)),
    )
}

fn read_shown<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<u64, String>, D::Error> {
    let shown = BTreeMap::<String, String>::deserialize(from)?.into_iter();
    let shown = shown.filter_map(|(hash, text)| Some((read_hash(&hash)?, text)));
    Ok(shown.collect())
}

fn write_words<S: Serializer>(
    words: &BTreeMap<WordPlace, BTreeSet<u64>>,
    to: S,
) -> Result<S::Ok, S::Error> {
    let hashes = |words: &BTreeSet<u64>| -> Vec<String> {
        words.iter().map(|hash| format!("{hash:016x}")).collect()
    };
    to.collect_map(
        words
            .iter()
            .map(|(place, words)| (place.name(), hashes(words))),
    )
}

fn read_words<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<WordPlace, BTreeSet<u64>>, D::Error> {
    let named = BTreeMap::<String, Vec<String>>::deserialize(from)?;
    let words = WordPlace::ALL.into_iter().filter_map(|place| {
        let words = named.get(place.name())?.iter();
        Some((place, words.filter_map(|hash| read_hash(hash)).collect()))
    });
    Ok(words.collect())
}

fn read_mods<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<String, Texts>, D::Error> {
    let mut mods = BTreeMap::deserialize(from)?;
    mods.retain(|name: &String, _| is_namespace(name));
    Ok(mods)
}

fn read_pictures<'de, D: Deserializer<'de>>(from: D) -> Result<Pictures, D::Error> {
    let pictures = BTreeMap::<String, Vec<serde_json::Value>>::deserialize(from)?.into_iter();
    let pictures = pictures.map(|(path, recipes)| {
        let recipes = recipes.into_iter().filter_map(Recipe::read);
        (path, recipes.collect())
    });
    Ok(pictures.collect())
}
