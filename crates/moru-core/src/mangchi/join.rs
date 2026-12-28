//! Puts a translation to what is installed, line by line, as the `core` of
//! the mod does. The cases in `tests/fixtures/mangchi/found.json` hold the two
//! together: the mod's own tests read the same ones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::installed::Installed;
use super::{Row, Texts, Translation, pages};
use crate::entry;
use crate::glossary::LangPair;
use crate::jar::code_text;
use crate::lock::hash;
use crate::order;

// Anyone can upload a line, so no two parts of these may read the same
// character: that would take n² steps.
static SLOT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"%(?:(\d+)\$)?[-#+,(<]*\d*(?:\.\d+)?([a-zA-Z%])").expect("the pattern compiles")
});
static READ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"%%|%(?:\d+\$)?[-#+,(<]*\d*(?:\.\d+)?[a-zA-Z]").expect("the pattern compiles")
});
/// What is the same in every language: values and colours.
static CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"%(?:\d+\$)?[a-zA-Z]|§.").expect("the pattern compiles"));
/// `tooltip.1`, `lore[0]`, `line_09`.
static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)(\d{1,8})(\]?)$").expect("the pattern compiles"));

/// Why the mod does not show a line of a translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    /// The installed mod has no such line, or the book no such page.
    Missing,
    /// Its English is another one by now.
    Changed,
    /// The mod says it in this language itself.
    Own,
    /// `%s` and its kind do not fit.
    Values,
    /// It is no word, or an abbreviation that the mod has in this language too.
    Wordless,
}

/// What the mod would have the game show.
#[derive(Debug, Default)]
pub struct Joined {
    /// Translated lines by namespace and key.
    pub lang: BTreeMap<String, BTreeMap<String, String>>,
    /// Lines that go in as they are in English: a modpack gives them another
    /// name, and what the mod says in this language is still the old one.
    pub renamed: BTreeMap<String, BTreeMap<String, String>>,
    /// Pages by their paths, from the namespace on.
    pub pages: BTreeMap<String, String>,
    /// Texts without a key, by the hash of the original.
    pub shown: HashMap<u64, String>,
    /// Why other lines and pages of the translation are not among those above,
    /// by namespace and by key or path.
    pub left: BTreeMap<String, BTreeMap<String, Left>>,
}

impl Installed {
    /// What comes of `translations`, of which the first has the first word.
    pub fn join(&self, translations: &[&Translation]) -> Joined {
        let mut joined = Joined::default();
        let namespaces = translations.iter().flat_map(|one| one.mods.keys());
        for namespace in namespaces.collect::<BTreeSet<_>>() {
            let texts = translations
                .iter()
                .filter_map(|one| one.mods.get(namespace));
            let texts: Vec<&Texts> = texts.collect();
            if self.namespaces.contains(namespace) {
                self.join_lines(namespace, &texts, &mut joined);
                self.join_pages(namespace, &texts, &mut joined);
            } else {
                let lines = texts.iter().flat_map(|texts| texts.lang.keys());
                let keys = lines.chain(texts.iter().flat_map(|texts| texts.pages.keys()));
                let left = joined.left.entry(namespace.clone()).or_default();
                left.extend(keys.map(|key| (key.clone(), Left::Missing)));
            }
        }
        for translation in translations {
            let quests = self.quests.by_hash(&translation.quests);
            let shown = translation
                .shown
                .iter()
                .map(|(hash, text)| (*hash, text.clone()));
            for (hash, text) in quests.into_iter().chain(shown) {
                joined.shown.entry(hash).or_insert(text);
            }
        }
        joined
    }

    fn join_lines(&self, namespace: &str, translations: &[&Texts], joined: &mut Joined) {
        let none = HashMap::new();
        let english = self.english.get(namespace).unwrap_or(&none);
        let own = self.own.get(namespace).unwrap_or(&none);
        let lines = joined.lang.entry(namespace.to_owned()).or_default();
        let left = joined.left.entry(namespace.to_owned()).or_default();
        let says_itself = |key: &str| {
            let said = own.get(key);
            said.is_some_and(|said| Some(said) != english.get(key) && self.is_translated(said))
        };
        let keys = translations.iter().flat_map(|texts| texts.lang.keys());
        for key in keys.collect::<BTreeSet<_>>() {
            if lines.contains_key(key) {
                continue;
            }
            let rows = translations.iter().filter_map(|texts| texts.lang.get(key));
            let rows: Vec<&Row> = rows.flatten().collect();
            if code_text::is_key(key) {
                // Its English is part of the key.
                lines.extend(rows.first().map(|row| (key.clone(), row.text.clone())));
                continue;
            }
            let Some(source) = english.get(key) else {
                left.insert(key.clone(), Left::Missing);
                continue;
            };
            let sentence = rows.iter().find_map(|row| {
                let lines = self.sentence(key, row, english)?;
                Some((row.corrects, lines))
            });
            if let Some((corrects, sentence)) = sentence
                && (corrects || !sentence.iter().any(|(key, _)| says_itself(key)))
            {
                lines.extend(sentence);
                continue;
            }
            if is_the_same(source, own.get(key)) && !rows.iter().any(|row| row.corrects) {
                left.insert(key.clone(), Left::Wordless);
                continue;
            }
            match self.fitting(source, &rows) {
                Err(why) => {
                    left.insert(key.clone(), why);
                }
                Ok((row, _)) if says_itself(key) && !row.corrects => {
                    left.insert(key.clone(), Left::Own);
                }
                Ok((_, text)) => {
                    lines.insert(key.clone(), text);
                }
            }
        }
        let renamed = self.renamed.get(namespace).into_iter().flatten();
        let renamed = renamed.filter(|key| !lines.contains_key(*key));
        let renamed = renamed.filter_map(|key| Some((key.clone(), english.get(key)?.clone())));
        let mut renamed: BTreeMap<String, String> = renamed.collect();
        for (key, blanks) in self.blanks.get(namespace).into_iter().flatten() {
            if let Some(line) = lines.get_mut(key).or_else(|| renamed.get_mut(key)) {
                *line = blanks.around(line);
            }
        }
        if !renamed.is_empty() {
            joined.renamed.insert(namespace.to_owned(), renamed);
        }
    }

    /// Whether `line` is in the player's language. A mod's own file is often a
    /// copy of the English one, of an older version too, or has empty lines.
    pub(super) fn is_translated(&self, line: &str) -> bool {
        is_in(&self.language, line)
    }

    /// A sentence that goes over several lines, `tooltip.1` and those after
    /// it, stands at the first of them with the hash of them all. `None` when
    /// `row` is no such sentence, or not of these lines.
    fn sentence(
        &self,
        key: &str,
        row: &Row,
        english: &HashMap<String, String>,
    ) -> Option<Vec<(String, String)>> {
        let (source, parts) = (row.source?, row.text.split('\n'));
        if !row.text.contains('\n') {
            return None;
        }
        let mut lines: Vec<(String, &str, &str)> = Vec::new();
        for part in parts {
            let key = match lines.last() {
                Some((before, ..)) => next(before)?,
                None => key.to_owned(),
            };
            let line = english.get(&key)?;
            lines.push((key, line, part));
        }
        let whole = lines.iter().map(|line| line.1).collect::<Vec<_>>();
        if hash(whole.join("\n").as_bytes()) != source {
            return None;
        }
        let lines = lines.into_iter();
        lines
            .map(|(key, line, part)| Some((key, self.right(line, part)?)))
            .collect()
    }

    /// The first of `rows` that is a translation of `source`, as the game may
    /// show it.
    fn fitting<'r>(&self, source: &str, rows: &[&'r Row]) -> Result<(&'r Row, String), Left> {
        let made_of = hash(source.as_bytes());
        let mut same = rows
            .iter()
            .filter(|row| row.source.is_none_or(|source| source == made_of))
            .peekable();
        if same.peek().is_none() {
            return Err(Left::Changed);
        }
        same.find_map(|row| Some((*row, self.right(source, &row.text)?)))
            .ok_or(Left::Values)
    }

    /// `line` as the game may show it for `source`; `None` when it may not.
    fn right(&self, source: &str, line: &str) -> Option<String> {
        let slots = slots(source);
        let text = if slots.len() < 2 {
            line.into()
        } else {
            order::set_right(&LangPair::new("en_us", &self.language), source, line)?
        };
        // A mod that fills in more than a line takes can crash.
        let fits = self::slots(&text) == slots
            && (slots.is_empty() || !has_loose(&text) || has_loose(source));
        fits.then(|| text.into_owned())
    }

    fn join_pages(&self, namespace: &str, translations: &[&Texts], joined: &mut Joined) {
        // AE2's guide has learned languages with GuideME. The one before shows
        // a page beside the English one as one more page.
        let guide_is_english = !self.namespaces.contains("guideme");
        let all = translations.iter().flat_map(|texts| &texts.pages);
        for (below, text) in all {
            let path = format!("{namespace}/{below}");
            match self.page(&path, text) {
                Ok((original, page)) => {
                    let is_english = guide_is_english && original.contains("/ae2guide/");
                    let at = if is_english { original } else { path };
                    joined.pages.entry(at).or_insert(page);
                }
                Err(why) => {
                    let left = joined.left.entry(namespace.to_owned()).or_default();
                    left.insert(below.clone(), why);
                }
            }
        }
    }

    /// The page `path` as the game may show it, and which one it is in
    /// English.
    fn page(&self, path: &str, text: &str) -> Result<(String, String), Left> {
        let original = pages::original(path, &self.language);
        let original = original.filter(|original| self.pages.contains(original));
        let original = original.ok_or(Left::Missing)?;
        let english = self.originals.get(&original);
        let mut page = match english {
            Some(english) => pages::fitted(english, text).ok_or(Left::Missing)?,
            None => text.to_owned(),
        };
        if self.pages.contains(path) {
            // The mod has it in this language itself, if not all of it.
            let (theirs, english) = (self.translated.get(path).zip(english)).ok_or(Left::Own)?;
            let is_translated = |text: &str| self.is_translated(text);
            page = pages::completed(theirs, english, &page, is_translated).ok_or(Left::Own)?;
        }
        Ok((original, page))
    }
}

/// Whether a line stays as it is in English. What a translation has for a
/// letter is from another place with the same one.
fn is_the_same(english: &str, own: Option<&String>) -> bool {
    let text = CODE.replace_all(english, "");
    !entry::has_word(&text) && slots(english).is_empty()
        || entry::is_colour(&text)
        || own.is_some_and(|own| own == english) && !entry::has_word(&entry::unshortened(&text))
}

/// `tooltip.1` → `tooltip.2`, `lore[0]` → `lore[1]`, `line_09` → `line_10`.
fn next(key: &str) -> Option<String> {
    let (_, [before, number, after]) = NUMBERED.captures(key)?.extract();
    let next = number.parse::<u32>().ok()? + 1;
    Some(format!(
        "{before}{next:0width$}{after}",
        width = number.len()
    ))
}

/// Which value goes in and as what; the order is a language's own business.
fn slots(text: &str) -> HashSet<(usize, &str)> {
    let mut next = 0;
    let found = SLOT.captures_iter(text).filter_map(|slot| {
        let kind = slot.get(2)?.as_str();
        if kind == "%" {
            return None;
        }
        let place = match slot.get(1) {
            Some(place) => place.as_str().parse().ok()?,
            None => {
                next += 1;
                next
            }
        };
        Some((place, kind))
    });
    found.collect()
}

/// Whether a `%` in it belongs to nothing. The game shows such a line as it
/// is written, `%s` and all.
fn has_loose(text: &str) -> bool {
    READ.replace_all(text, "").contains('%')
}

/// Whether a letter in `line` is of `language`. For those in Latin letters
/// nobody can tell.
fn is_in(language: &str, line: &str) -> bool {
    let is_letter: fn(char) -> bool = match language.split('_').next().unwrap_or_default() {
        "ko" => |c| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '가'..='힣'),
        "ja" => |c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'),
        "zh" => |c| matches!(c, '\u{4e00}'..='\u{9fff}'),
        "ru" | "uk" | "be" | "bg" | "kk" => |c| matches!(c, '\u{400}'..='\u{4ff}'),
        "el" => |c| matches!(c, '\u{370}'..='\u{3ff}'),
        "he" => |c| matches!(c, '\u{590}'..='\u{5ff}'),
        "ar" | "fa" => |c| matches!(c, '\u{600}'..='\u{6ff}'),
        "th" => |c| matches!(c, '\u{e00}'..='\u{e7f}'),
        _ => |c| !c.is_whitespace(),
    };
    line.contains(is_letter)
}
