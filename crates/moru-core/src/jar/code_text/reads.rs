//! What the mods read out of the pack's files, and which of it they show.
//!
//! Whoever reads those files without knowing their format asks here first:
//! the code of the mod says which of the values somebody gets to see.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::{CodeMod, Given, Place};

/// A text a mod reads out of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadText {
    /// Which files, below the game's folder: `config/triumph/script/**.txt`,
    /// `data/*/rewards/**.json`. `None` when the code doesn't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub key: ReadKey,
    /// Whether it gets on the screen. The others are for the program: an ID,
    /// a command.
    pub is_shown: bool,
    /// Whether it is a component as the game writes one, `{"text": "…"}`,
    /// with all its texts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_component: bool,
    /// Where it stands there, `None` unless that is sure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Where it is read.
    pub class: String,
    pub method: String,
    /// Where it is shown: `com/jarhax/prestige/client/gui/GuiPrestige.drawText`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<String>,
}

/// Which of the texts in a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadKey {
    /// All that is in the file.
    Text,
    /// The names it is under, from the outside in, without the numbers of
    /// lists: `["rewards", "title"]`. The keys of maps can be among them or
    /// not. What was found in the code may lack some at the start, and has `*`
    /// for the keys of a map. Empty for the values of a file that is one list.
    Field(Vec<String>),
    /// What a script calls something with: `setTitle("…")`. `arg` counts every
    /// argument from 0. A script that sets `x.displayName = "…"` calls
    /// `displayName=`.
    Call {
        /// What the script calls it on, where that has a name of its own:
        /// `mods.prestige.Rewards`.
        on: Option<String>,
        name: String,
        arg: usize,
    },
}

/// What the mods' code says about a text in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer<'a> {
    Shown(&'a ReadText),
    NotShown(&'a ReadText),
    /// No mod is known to read it.
    Unknown,
}

/// What all mods of a pack read.
pub struct Reads<'a> {
    /// The files the code names, and what is read in them.
    files: Vec<Files<'a>>,
    /// Where those are in `files`, by the folder that says what they are.
    by_folder: HashMap<String, Vec<usize>>,
    /// What each mod reads without a file its code names, by the letters of
    /// its ID.
    by_mod: Vec<(Vec<u8>, Texts<'a>)>,
    /// What scripts call.
    calls: Texts<'a>,
}

struct Files<'a> {
    pattern: Cow<'a, str>,
    /// The same folder in other mods.
    of_any_mod: Option<String>,
    texts: Texts<'a>,
}

/// In the order of what they are called.
#[derive(Default)]
struct Texts<'a> {
    all: Vec<&'a ReadText>,
    shows_something: bool,
}

/// How the code that reads a file says which one it is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    /// Not at all: it is only one like those it names.
    Alike,
    /// As one of many: `data/*/books/**.json`.
    OneOfMany,
    /// By its own path, or the folder of the mod it is in.
    Itself,
}

/// What the mods read in one file.
pub struct InFile<'r> {
    texts: Vec<(&'r Texts<'r>, Named)>,
    calls: &'r Texts<'r>,
    by_the_game: Vec<&'static ReadText>,
    /// Whoever asks may know only the innermost names of an element.
    is_loose: bool,
    is_translation: bool,
}

/// How many files a mod with a file for everything has at least.
const MANY_FILES: usize = 24;

/// Under what the texts without a name are in [`Texts`].
const NAMELESS: &str = "";
/// What stands for the keys of a map in the names found in code.
pub const EACH: &str = "*";

impl<'a> Reads<'a> {
    pub fn of(mods: &'a [CodeMod]) -> Self {
        let mut by_pattern: HashMap<Cow<str>, Vec<&ReadText>> = HashMap::new();
        let mut by_mod = Vec::new();
        let mut calls = Vec::new();
        let given: Vec<_> = mods.iter().flat_map(|of| &of.given).collect();
        for of in mods {
            let mut nowhere = Vec::new();
            let mut files: HashSet<&str> = HashSet::new();
            for read in &of.reads {
                files.extend(read.path.as_deref());
                match (&read.path, &read.key) {
                    (Some(path), _) if path.contains('<') => {
                        for path in given.iter().filter_map(|given| given.in_place_of(path)) {
                            by_pattern.entry(path.into()).or_default().push(read);
                        }
                    }
                    (Some(path), _) => by_pattern.entry(path.into()).or_default().push(read),
                    // A script can call whatever any mod has.
                    (None, ReadKey::Call { .. }) => calls.push(read),
                    (None, _) => nowhere.push(read),
                }
            }
            // Where a mod has many files, `name` says nothing about one of them.
            nowhere.retain(|read| files.len() < MANY_FILES || is_telling(&read.key));
            if !nowhere.is_empty() {
                by_mod.push((letters(&of.id), Texts::of(nowhere)));
            }
        }
        let mut by_folder: HashMap<String, Vec<usize>> = HashMap::new();
        let mut files = Vec::new();
        for (pattern, texts) in by_pattern {
            by_folder
                .entry(folder(&pattern))
                .or_default()
                .push(files.len());
            files.push(Files {
                of_any_mod: for_any_mod(&pattern),
                pattern,
                texts: Texts::of(texts),
            });
        }
        Reads {
            files,
            by_folder,
            by_mod,
            calls: Texts::of(calls),
        }
    }

    /// What becomes of the text at `key` in the file at `path` in the pack.
    /// `mods/x.jar!/data/…` is a file in a jar.
    pub fn ask(&self, path: &str, key: &ReadKey) -> Answer<'_> {
        self.in_file(path).ask(key)
    }

    /// What the mods read in the file at `path`, for more than one question.
    pub fn in_file(&self, path: &str) -> InFile<'_> {
        let mut texts = Vec::new();
        let is_translation = is_translation(path);
        if !is_translation {
            let known = folders(path)
                .into_iter()
                .filter_map(|of| self.by_folder.get(&of));
            for &at in known.flatten() {
                let files = &self.files[at];
                if is_at(&files.pattern, path) {
                    let named = match says_which(&files.pattern) {
                        true => Named::Itself,
                        false => Named::OneOfMany,
                    };
                    texts.push((&files.texts, named));
                } else if files
                    .of_any_mod
                    .as_ref()
                    .is_some_and(|any| is_at(any, path))
                {
                    texts.push((&files.texts, Named::Alike));
                }
            }
            let names: Vec<Vec<u8>> = inside(path).split('/').map(letters).collect();
            let own = self
                .by_mod
                .iter()
                .filter(|(id, _)| names.iter().any(|name| name.starts_with(id)));
            texts.extend(own.map(|(_, own)| (own, Named::Alike)));
        }
        InFile {
            texts,
            calls: &self.calls,
            by_the_game: GAMES
                .iter()
                .filter(|read| {
                    read.path
                        .as_ref()
                        .is_none_or(|pattern| is_at(pattern, path))
                })
                .collect(),
            is_loose: path.ends_with(".xml"),
            is_translation,
        }
    }
}

impl<'r> InFile<'r> {
    pub fn ask(&self, key: &ReadKey) -> Answer<'r> {
        if self.is_translation {
            return Answer::Unknown;
        }
        let around = around_component(key);
        let mut names = vec![name(key)];
        names.extend(around.iter().flatten().map(name));
        names.push(EACH);
        let is_call = matches!(key, ReadKey::Call { .. });
        let texts = self.texts.iter().copied();
        // The nearest wins: whose code names the file, and says more of the key.
        let mut nearest = None;
        for (texts, named) in texts.chain(is_call.then_some((self.calls, Named::Alike))) {
            for read in names.iter().flat_map(|name| texts.called(name)) {
                let fits_as = |key| fits(&read.key, key, self.is_loose);
                let says = fits_as(key).or_else(|| {
                    let around = around.as_ref().filter(|_| read.is_component)?;
                    around.iter().find_map(fits_as)
                });
                let Some(says) = says else {
                    continue;
                };
                // Where one part of the code shows it, another that only reads
                // it doesn't matter.
                let rank = (says, read.is_shown, named);
                if nearest.is_none_or(|(before, _)| before < rank) {
                    nearest = Some((rank, *read));
                }
            }
        }
        match nearest {
            Some((_, read)) if read.is_shown => Answer::Shown(read),
            Some((_, read)) => Answer::NotShown(read),
            None => {
                let is_it = |read: &ReadText, asked: &ReadKey| match (&read.key, asked) {
                    // What an item is called is in the item.
                    (ReadKey::Field(known), ReadKey::Field(asked)) if read.path.is_none() => {
                        asked.ends_with(known)
                    }
                    (known, asked) => fits(known, asked, false).is_some(),
                };
                // That can be a component, too.
                let asked = || std::iter::once(key).chain(around.iter().flatten());
                let game = self
                    .by_the_game
                    .iter()
                    .find(|read| asked().any(|asked| is_it(read, asked)));
                game.map_or(Answer::Unknown, |read| Answer::Shown(read))
            }
        }
    }

    /// Whether a mod shows all that is in the file, and then whether its code
    /// says that it is this one.
    pub fn shows_all(&self) -> Option<bool> {
        let shown = self.texts.iter().filter(|(texts, _)| {
            let mut all = texts.called(NAMELESS).iter();
            all.any(|read| read.key == ReadKey::Text && read.is_shown)
        });
        shown.map(|(_, named)| *named == Named::Itself).max()
    }

    /// Whether anything in the file is known to get on the screen, besides
    /// what a script calls and the names of items, which can be in any file.
    pub fn shows_something(&self) -> bool {
        self.texts.iter().any(|(texts, _)| texts.shows_something)
            || !self.is_translation && self.by_the_game.iter().any(|read| read.path.is_some())
    }
}

impl<'a> Texts<'a> {
    fn of(mut all: Vec<&'a ReadText>) -> Self {
        all.sort_by_key(|read| name(&read.key));
        Texts {
            shows_something: all.iter().any(|read| read.is_shown),
            all,
        }
    }

    fn called(&self, by: &str) -> &[&'a ReadText] {
        let from = self.all.partition_point(|read| name(&read.key) < by);
        let of = &self.all[from..];
        &of[..of.partition_point(|read| name(&read.key) == by)]
    }
}

impl Given {
    /// The files `pattern` stands for, where this is the folder it asks for:
    /// `assets/*/<Book.folder>**`.
    fn in_place_of(&self, pattern: &str) -> Option<String> {
        let (before, rest) = pattern.split_once('<')?;
        let (asked, behind) = rest.split_once('>')?;
        if asked.rsplit_once('.')? != (self.class.as_str(), self.method.as_str()) {
            return None;
        }
        // `alexsmobs:book/` behind the folder of any mod is in its own.
        let of_any = before.strip_suffix("*/").zip(self.text.split_once(':'));
        Some(match of_any {
            Some((top, (of, folder))) => format!("{top}{of}/{folder}{behind}"),
            None => format!("{before}{}{behind}", self.text),
        })
    }
}

/// Whether the names found in the code are more than one common word, so that
/// hardly anything else is called so.
fn is_telling(key: &ReadKey) -> bool {
    let ReadKey::Field(names) = key else {
        return false;
    };
    let mut names = names.iter().filter(|name| *name != EACH);
    match (names.next(), names.next()) {
        (Some(one), None) => {
            one.contains(['_', '-', ' ', '.']) || one.bytes().any(|b| b.is_ascii_uppercase())
        }
        (one, _) => one.is_some(),
    }
}

/// The folder that says what the files of `pattern` are: `data/books` for
/// `data/*/books/**.json`, `config/triumph` for `config/triumph/script/*.txt`,
/// as much of it as the pattern says.
fn folder(pattern: &str) -> String {
    let mut names = pattern.split('/');
    let top = names.next().unwrap_or_default();
    let of = if is_in_pack(top) {
        names.nth(1)
    } else {
        names.next()
    };
    let known = |name: &str| match name.contains('*') {
        true => String::new(),
        false => name.to_ascii_lowercase(),
    };
    match known(top) {
        top if top.is_empty() => top,
        top => format!("{top}/{}", of.map_or(String::new(), known)),
    }
}

/// Every [`folder`] that a pattern for the file at `path` can have.
fn folders(path: &str) -> Vec<String> {
    let names: Vec<&str> = inside(path).split('/').collect();
    let mut found = vec![String::new()];
    for (at, top) in names.iter().enumerate() {
        let is_in_pack = is_in_pack(top);
        if at > 0 && !is_in_pack {
            continue;
        }
        let top = top.to_ascii_lowercase();
        let of = names.get(at + if is_in_pack { 2 } else { 1 });
        found.extend(of.map(|of| format!("{top}/{}", of.to_ascii_lowercase())));
        found.push(top + "/");
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The path of a file in the jar or the pack it is in.
fn inside(path: &str) -> &str {
    path.rsplit("!/").next().unwrap_or(path)
}

fn is_in_pack(top: &str) -> bool {
    matches!(top, "data" | "assets")
}

/// How a mod's ID begins the name of a folder or a file of its own:
/// `collapsible_groups` keeps its settings in `config/collapsiblegroups`.
fn letters(name: &str) -> Vec<u8> {
    let letters = name.bytes().filter(|letter| !matches!(letter, b'_' | b'-'));
    letters.map(|letter| letter.to_ascii_lowercase()).collect()
}

/// What the game shows by itself, whoever has the file: the yellow words of
/// the title and the ending, and what an item is called, which is written the
/// same in every file that has items.
static GAMES: LazyLock<Vec<ReadText>> = LazyLock::new(|| {
    let shown = |path: Option<&str>, key, drawn: &str| ReadText {
        path: path.map(str::to_owned),
        key,
        is_shown: true,
        is_component: false,
        place: None,
        class: "net/minecraft".to_owned(),
        method: String::new(),
        drawn: Some(drawn.to_owned()),
    };
    let names = |names: &[&str]| {
        let names = names.iter().map(|&name| name.to_owned());
        ReadKey::Field(names.collect())
    };
    vec![
        shown(Some("assets/*/texts/**.txt"), ReadKey::Text, "title"),
        // A language file by its name, whoever reads it.
        shown(Some("assets/**/en_us.json"), names(&[EACH]), "language"),
        shown(None, names(&["display", "Name"]), "item"),
        shown(None, names(&["display", "Lore"]), "item"),
        shown(None, names(&["minecraft:item_name"]), "item"),
        shown(None, names(&["minecraft:custom_name"]), "item"),
        shown(None, names(&["minecraft:lore"]), "item"),
    ]
});

/// What a text in a component is under without the names a component has of its
/// own: `title` for `title.extra.text`.
fn around_component(key: &ReadKey) -> Option<Vec<ReadKey>> {
    let ReadKey::Field(names) = key else {
        return None;
    };
    let of_component = |name: &String| {
        matches!(
            name.as_str(),
            "text" | "extra" | "with" | "translate" | "fallback" | "hoverEvent" | "contents"
        )
    };
    let own = names.iter().rev().take_while(|name| of_component(name));
    let count = own.count();
    let less = (1..=count).map(|less| ReadKey::Field(names[..names.len() - less].to_vec()));
    (count > 0).then(|| less.collect())
}

fn name(key: &ReadKey) -> &str {
    match key {
        ReadKey::Text => NAMELESS,
        ReadKey::Field(names) => names.last().map_or(NAMELESS, String::as_str),
        ReadKey::Call { name, .. } => name,
    }
}

/// How much of `asked` the key found in the code says, `None` when it is
/// another one.
fn fits(found: &ReadKey, asked: &ReadKey, is_loose: bool) -> Option<usize> {
    match (found, asked) {
        (ReadKey::Text, ReadKey::Text) => Some(0),
        (ReadKey::Field(found), ReadKey::Field(asked)) => {
            // The keys of a map are among what is asked for, but not in the code.
            let is_of_map = found.last().is_some_and(|name| name == EACH);
            let found: Vec<&String> = found.iter().filter(|name| *name != EACH).collect();
            let holds = |all: &[&String], some: &[&String]| {
                let mut names = all.iter();
                all.last() == some.last()
                    && some.iter().all(|name| names.any(|other| other == name))
            };
            let asked: Vec<&String> = asked.iter().collect();
            let above = asked.split_last().map_or(&[][..], |(_, above)| above);
            let is_same = holds(&asked, &found)
                || is_of_map && holds(above, &found)
                || is_loose
                    && (holds(&found, &asked)
                        || is_of_map && (above.is_empty() || holds(&found, above)));
            is_same.then_some(found.len())
        }
        (
            ReadKey::Call { on, name, arg },
            ReadKey::Call {
                on: asked_on,
                name: asked,
                arg: asked_arg,
            },
        ) if name == asked && arg == asked_arg => match (on, asked_on) {
            (Some(on), Some(asked)) if on != asked => None,
            (Some(_), Some(_)) => Some(1),
            _ => Some(0),
        },
        _ => None,
    }
}

/// `assets/*/doc/**` for the folder of one mod, `assets/a/doc/**`.
fn for_any_mod(pattern: &str) -> Option<String> {
    let (top, rest) = pattern.split_once('/')?;
    let (_, rest) = rest.split_once('/')?;
    let folder = rest.split_once('/').map(|(folder, _)| folder);
    // The language files are the game's, whoever else reads its own.
    let has_folder = folder.is_some_and(|folder| !folder.contains('*') && folder != "lang");
    (is_in_pack(top) && has_folder).then(|| format!("{top}/*/{rest}"))
}

/// Whether the file is somebody's translation into another language: there is
/// one in English that says the same.
fn is_translation(path: &str) -> bool {
    inside(path).split('/').any(|name| {
        let name = name.split('.').next().unwrap_or(name);
        // `_ko_kr` for the pages of one language among all others.
        let mut parts = name.trim_start_matches('_').split('_');
        let is_letters = |part: &str| part.bytes().all(|b| b.is_ascii_lowercase());
        match (parts.next(), parts.next(), parts.next()) {
            (Some(language), Some(country), None) => {
                language != "en"
                    && matches!(language.len(), 2 | 3)
                    && (country.len() == 2 && is_letters(country) || country == "419")
                    && is_letters(language)
            }
            _ => false,
        }
    })
}

/// Whether the file at `path` is one that `pattern` stands for: `*` for
/// anything in a name, `**` for any folders and the start of the name.
/// Capitals are the same as small letters, as for Windows.
fn is_at(pattern: &str, path: &str) -> bool {
    let inside = inside(path);
    let top = pattern.split('/').next().unwrap_or(pattern);
    let is_in_pack = is_in_pack(top);
    // What a pack calls a file by can have folders in it.
    if matches_all(pattern.as_bytes(), inside.as_bytes(), is_in_pack) {
        return true;
    }
    // A data pack or a resource pack can be anywhere.
    is_in_pack
        && inside
            .match_indices(top)
            .filter(|&(at, _)| at > 0 && inside.as_bytes()[at - 1] == b'/')
            .any(|(at, _)| matches_all(pattern.as_bytes(), &inside.as_bytes()[at..], true))
}

/// Whether `pattern` is one file, or all in a folder of one mod:
/// `config/lamps/pages/**.txt`, and not `scripts/**`.
fn says_which(pattern: &str) -> bool {
    let star = pattern.find('*');
    star.is_none_or(|star| pattern[..star].matches('/').count() > 1)
}

/// Goes through the path once for all of the stars. To try them one after the
/// other takes as many times longer for each, and what is put together from
/// code can have a dozen.
fn matches_all(pattern: &[u8], path: &[u8], has_folders: bool) -> bool {
    let Some(star) = pattern.iter().position(|&byte| byte == b'*') else {
        return pattern.eq_ignore_ascii_case(path);
    };
    let (start, mut rest) = pattern.split_at(star);
    let Some((before, path)) = path.split_at_checked(star) else {
        return false;
    };
    if !before.eq_ignore_ascii_case(start) {
        return false;
    }
    // How much of the path the pattern can have used up so far.
    let mut used = vec![false; path.len() + 1];
    used[0] = true;
    while let Some(&byte) = rest.first() {
        let Some(least) = used.iter().position(|&is| is) else {
            return false;
        };
        let is_deep = rest.starts_with(b"**");
        let len = if is_deep && rest.get(2) == Some(&b'/') {
            for at in least..path.len() {
                used[at + 1] |= path[at] == b'/';
            }
            3
        } else if is_deep {
            used[least..].fill(true);
            2
        } else if byte == b'*' {
            for at in least..path.len() {
                used[at + 1] |= used[at] && (has_folders || path[at] != b'/');
            }
            1
        } else {
            for at in (least..path.len()).rev() {
                used[at + 1] = used[at] && path[at].eq_ignore_ascii_case(&byte);
            }
            used[least] = false;
            1
        };
        rest = &rest[len..];
    }
    used[path.len()]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn read(path: Option<&str>, key: ReadKey, is_shown: bool) -> ReadText {
        ReadText {
            path: path.map(str::to_owned),
            key,
            is_shown,
            is_component: false,
            place: None,
            class: String::new(),
            method: String::new(),
            drawn: None,
        }
    }

    fn field(names: &[&str]) -> ReadKey {
        ReadKey::Field(names.iter().map(|&name| name.to_owned()).collect())
    }

    fn call(on: Option<&str>, name: &str, arg: usize) -> ReadKey {
        ReadKey::Call {
            on: on.map(str::to_owned),
            name: name.to_owned(),
            arg,
        }
    }

    fn mods(of: &[(&str, Vec<ReadText>)]) -> Vec<CodeMod> {
        of.iter()
            .map(|(id, reads)| CodeMod {
                id: (*id).to_owned(),
                version: None,
                jar: String::new(),
                texts: Vec::new(),
                reads: reads.clone(),
                given: Vec::new(),
                values: BTreeMap::new(),
            })
            .collect()
    }

    fn is_shown(answer: Answer) -> Option<bool> {
        match answer {
            Answer::Shown(_) => Some(true),
            Answer::NotShown(_) => Some(false),
            Answer::Unknown => None,
        }
    }

    #[test]
    fn a_pattern_stands_for_the_files_a_mod_opens() {
        for (pattern, path, is) in [
            ("config/a/rewards.json", "config/a/rewards.json", true),
            ("config/A/rewards.json", "config/a/Rewards.json", true),
            (
                "config/a/script/**.txt",
                "config/a/script/x/y/root.txt",
                true,
            ),
            ("config/a/script/**.txt", "config/a/script/root.txt", true),
            ("config/a/script/**.txt", "config/a/other/root.txt", false),
            ("config/a/*.json", "config/a/b/c.json", false),
            ("**/rewards.json", "config/a/rewards.json", true),
            ("**/rewards.json", "rewards.json", true),
            (
                "data/*/books/**.json",
                "mods/a.jar!/data/a/books/b/c.json",
                true,
            ),
            ("data/*/books/**.json", "kubejs/data/a/books/c.json", true),
            (
                "data/*/books/**.json",
                "packs/a.zip!/x/data/a/books/c.json",
                true,
            ),
            (
                "data/*/books/**.json",
                "config/mydata/a/books/c.json",
                false,
            ),
            (
                "assets/a/books/*.json",
                "mods/a.jar!/assets/a/books/b/c.json",
                true,
            ),
            ("config/a*.toml", "config/a-common.toml", true),
            ("config/**/a*b/**.json", "config/x/y/a-b/c/d.json", true),
            ("config/**/a*b/**.json", "config/x/y/a/b/c/d.json", false),
            // Has no end in sight if each star is tried for itself.
            (
                "****/****/****/****/****/****/..old/**",
                "mods/a.jar!/data/a/a_long/way/down/to/a_file/with_a/longer_name/than/that.json",
                false,
            ),
            (
                "****{\"a\":\"**\"}********",
                "config/a/{\"a\":\"b\"}.json",
                true,
            ),
        ] {
            assert_eq!(is_at(pattern, path), is, "{pattern} for {path}");
            let is_looked_for = folders(path).contains(&folder(pattern));
            assert!(is_looked_for || !is, "{pattern} for {path}");
        }
    }

    #[test]
    fn the_code_that_says_most_of_a_text_is_asked() {
        let mods = mods(&[
            (
                "prestige",
                vec![
                    read(
                        Some("config/prestige/rewards.json"),
                        field(&["title"]),
                        true,
                    ),
                    read(
                        Some("config/prestige/rewards.json"),
                        field(&["identifier"]),
                        false,
                    ),
                    read(
                        Some("config/prestige/rewards.json"),
                        field(&["icon", "title"]),
                        false,
                    ),
                ],
            ),
            ("other", vec![read(None, field(&["title"]), false)]),
            (
                "names",
                vec![read(Some("config/names/**.json"), field(&[]), true)],
            ),
            (
                "books",
                vec![read(
                    Some("data/books/books/**.json"),
                    field(&["summary"]),
                    true,
                )],
            ),
            (
                "lines",
                vec![read(
                    Some("assets/names/lang/en_us.json"),
                    field(&["a.b"]),
                    true,
                )],
            ),
        ]);
        let reads = Reads::of(&mods);
        let ask = |path, names: &[&str]| is_shown(reads.ask(path, &field(names)));
        assert_eq!(ask("config/prestige/rewards.json", &["title"]), Some(true));
        assert_eq!(
            ask("config/prestige/rewards.json", &["rewards", "title"]),
            Some(true)
        );
        assert_eq!(
            ask("config/prestige/rewards.json", &["icon", "title"]),
            Some(false)
        );
        assert_eq!(
            ask("config/prestige/rewards.json", &["identifier"]),
            Some(false)
        );
        assert_eq!(ask("config/prestige/rewards.json", &["cost"]), None);
        // `{"icon": {"stone": {"title": …}}}`: the code only knows a map is there.
        let of_a_map = ["icon", "stone", "title"];
        assert_eq!(ask("config/prestige/rewards.json", &of_a_map), Some(false));
        // One that doesn't say which file is asked only about its own.
        assert_eq!(ask("config/other-common.toml", &["title"]), Some(false));
        assert_eq!(ask("config/another.json", &["title"]), None);
        assert_eq!(ask("config/names/a/b.json", &[]), Some(true));
        assert_eq!(ask("config/names/a/b.json", &["title"]), None);
        // The game shows what an item is called, whatever file it is in.
        assert_eq!(
            ask("config/shop.snbt", &["item", "tag", "display", "Lore"]),
            Some(true)
        );
        assert_eq!(ask("config/shop.snbt", &["item", "tag", "Lore"]), None);
        // The books of a mod are read for any mod that has some.
        let of_another = "mods/x.jar!/data/x/books/y.json";
        assert_eq!(ask(of_another, &["summary"]), Some(true));
        assert_eq!(ask("mods/x.jar!/data/x/other/y.json", &["summary"]), None);
        assert_eq!(
            ask("mods/names.jar!/assets/names/lang/en_us.json", &["a.b"]),
            Some(true)
        );
        assert_eq!(
            ask(
                "mods/books.jar!/data/books/books/de_de/y.json",
                &["summary"]
            ),
            None
        );
        assert_eq!(ask("mods/x.jar!/assets/x/lang/names.json", &["a.b"]), None);
        assert_eq!(
            ask("mods/x.jar!/assets/x/more_lang/en_us.json", &["a.b"]),
            Some(true)
        );
    }

    #[test]
    fn a_file_nobody_shows_need_not_be_opened() {
        let mods = mods(&[
            (
                "some_books",
                vec![read(Some("data/*/books/**.json"), field(&["title"]), true)],
            ),
            ("scripts", vec![read(None, call(None, "setTitle", 0), true)]),
            ("some_shop", vec![read(None, field(&["title"]), true)]),
            (
                "recipes",
                vec![read(
                    Some("data/*/recipes/**.json"),
                    field(&["type"]),
                    false,
                )],
            ),
        ]);
        let reads = Reads::of(&mods);
        for (path, is) in [
            ("mods/a.jar!/data/a/books/b.json", true),
            ("mods/a.jar!/data/a/books/ja_jp/b.json", false),
            ("mods/a.jar!/data/a/books/_ja_jp/b.json", false),
            ("mods/a.jar!/data/a/recipes/b.json", false),
            ("config/someshop.json", true),
            ("config/other.json", false),
            ("mods/a.jar!/assets/a/texts/splashes.txt", true),
        ] {
            assert_eq!(reads.in_file(path).shows_something(), is, "{path}");
        }
    }

    #[test]
    fn a_page_is_sure_where_the_code_says_whose_it_is() {
        let mods = mods(&[(
            "lamps",
            vec![
                read(Some("config/lamps/tasks.txt"), ReadKey::Text, true),
                read(Some("config/lamps/pages/**.txt"), ReadKey::Text, true),
                read(Some("config/lamps/state.txt"), ReadKey::Text, false),
                read(Some("scripts/**"), ReadKey::Text, true),
            ],
        )]);
        let reads = Reads::of(&mods);
        for (path, is_sure) in [
            ("config/lamps/tasks.txt", Some(true)),
            ("config/lamps/pages/a/b.txt", Some(true)),
            ("config/lamps/state.txt", None),
            ("config/lamps/other.txt", None),
            ("scripts/a.txt", Some(false)),
        ] {
            assert_eq!(reads.in_file(path).shows_all(), is_sure, "{path}");
        }
    }

    #[test]
    fn one_mod_opens_the_folder_another_names() {
        let open = "assets/*/<lib/Book.folder>en_us/**";
        let mut mods = mods(&[
            ("lib", vec![read(Some(open), ReadKey::Text, true)]),
            ("animals", vec![]),
        ]);
        let ask = |mods: &[CodeMod], path| is_shown(Reads::of(mods).ask(path, &ReadKey::Text));
        let page = "mods/animals.jar!/assets/animals/book/en_us/bear.txt";
        assert_eq!(ask(&mods, page), None);
        mods[1].given.push(Given {
            class: "lib/Book".to_owned(),
            method: "folder".to_owned(),
            text: "animals:book/".to_owned(),
        });
        assert_eq!(ask(&mods, page), Some(true));
        assert_eq!(
            ask(
                &mods,
                "mods/animals.jar!/assets/animals/other/en_us/bear.txt"
            ),
            None
        );
    }

    #[test]
    fn a_script_is_asked_by_what_it_calls() {
        let mods = mods(&[(
            "triumph",
            vec![
                read(None, call(None, "setTitle", 0), true),
                read(None, call(None, "addParent", 0), false),
                read(None, call(Some("mods.triumph.Tab"), "setName", 1), true),
            ],
        )]);
        let reads = Reads::of(&mods);
        let ask = |key| is_shown(reads.ask("config/triumph/script/root.txt", &key));
        assert_eq!(ask(call(None, "setTitle", 0)), Some(true));
        assert_eq!(ask(call(Some("x"), "setTitle", 0)), Some(true));
        assert_eq!(ask(call(None, "setTitle", 1)), None);
        assert_eq!(ask(call(None, "addParent", 0)), Some(false));
        assert_eq!(
            ask(call(Some("mods.triumph.Tab"), "setName", 1)),
            Some(true)
        );
        assert_eq!(ask(call(Some("mods.other.Tab"), "setName", 1)), None);
        assert_eq!(ask(ReadKey::Text), None);
    }
}
