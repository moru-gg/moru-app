//! Names of one word, and how far one holds.
//!
//! `Hide` is an item of one mod and a button of ten others. What a mod calls
//! a thing by one word is its name in that mod's own rows. For the rest of a
//! pack it is a hint at most, and not even that once other mods use the word
//! as a word.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use super::filter::{forms_of, inflected};
use super::miner::{capitalised_inside, clean_text, is_name_key, is_name_value};
use super::{TermRule, is_key_scope_pattern, key_scope_covers, normalize_key_scope};
use crate::placeholder::plain;

/// Mods that write a word in small letters before it is everybody's.
const EVERYDAY: usize = 3;
/// What is shorter is an initial, and `a` is in every sentence.
const MIN_CHARS: usize = 3;
/// `NBT`, `GUI`: no thing's name, whatever a mod files them under.
const MAX_ABBREVIATION_CHARS: usize = 4;
/// A shorter text may be a name itself, small letters or not.
const MIN_TEXT_WORDS: usize = 4;

/// One text of a pack.
#[derive(Debug, Clone, Copy)]
pub struct Said<'t> {
    /// The mod that says it, or whatever else of the pack does; empty in a
    /// map, which is one work.
    pub by: &'t str,
    /// Its key, while its translation is still to be written.
    pub key: Option<&'t str>,
    pub text: &'t str,
}

/// Where a name of one word holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// In every row, whatever `scope` says.
    pub everywhere: bool,
    /// The keys of the rows whose own name it is.
    pub scope: Vec<String>,
    /// Whether the other rows are told.
    pub hint: bool,
    /// Other mods use the word as a word.
    pub everyday: bool,
}

impl Place {
    /// The scope of a rule there: none where it holds everywhere.
    pub fn scope(self) -> Vec<String> {
        match self.everywhere {
            true => Vec::new(),
            false => self.scope,
        }
    }
}

/// Whether `rule` is about one word and holds everywhere so far.
pub fn is_one_word(rule: &TermRule) -> bool {
    rule.key_scope.is_empty() && is_word(&rule.source)
}

/// Whether `name` is one word, in a script that has words, and capitals to
/// tell a name by.
pub fn is_word(name: &str) -> bool {
    let name = name.trim();
    !name.contains(char::is_whitespace)
        && name.contains(|c: char| c.is_uppercase() || c.is_lowercase())
}

/// `names`, each with the mods that call something so, as they hold in the
/// pack that has `texts`. A name of several words is nobody else's, and one
/// of a map holds in all of it: both stay as they are. `None` when stopped.
pub fn confined<'t>(
    names: Vec<(TermRule, BTreeSet<String>)>,
    texts: impl IntoIterator<Item = Said<'t>>,
    stop: impl Fn() -> bool,
) -> Option<Vec<TermRule>> {
    let words: Vec<(&str, &BTreeSet<String>)> = names
        .iter()
        .filter(|(rule, _)| is_one_word(rule))
        .map(|(rule, homes)| (rule.source.as_str(), homes))
        .collect();
    let mut places = places(&words, texts, stop)?.into_iter();
    let mut rules = Vec::with_capacity(names.len());
    for (rule, _) in names {
        let place = match is_one_word(&rule) {
            true => places.next()?,
            false => Place::default(),
        };
        if place.everywhere || !is_one_word(&rule) {
            rules.push(rule);
            continue;
        }
        if !place.scope.is_empty() {
            rules.push(rule.clone().with_scope(&place.scope));
        }
        if place.hint {
            rules.push(TermRule { hint: true, ..rule });
        }
    }
    Some(rules)
}

/// Where each of `words` holds, a name that nobody but a model gave its
/// rendering: everywhere once several mods write it as a name, else in the
/// rows of the one that does. `None` when stopped.
pub fn reach<'t>(
    words: &[&str],
    texts: impl IntoIterator<Item = Said<'t>> + Clone,
    stop: impl Fn() -> bool,
) -> Option<Vec<Place>> {
    if words.is_empty() {
        return Some(Vec::new());
    }
    let forms = Forms::new(words.iter().copied(), forms_of);
    // Those that write it as a name for sure, and those with a capital that
    // may only begin a sentence.
    let mut named: Vec<BTreeSet<String>> = vec![BTreeSet::new(); words.len()];
    let mut capital = named.clone();
    let open = texts.clone().into_iter().filter(|said| said.key.is_some());
    for (index, said) in open.enumerate() {
        if index.is_multiple_of(128) && stop() {
            return None;
        }
        let row = clean_text(said.text);
        let found = |word: &str, by: &mut Vec<BTreeSet<String>>| {
            for &id in forms.of(word) {
                if !by[id].contains(said.by) {
                    by[id].insert(said.by.to_owned());
                }
            }
        };
        let begins = |word: &&str| word.starts_with(char::is_uppercase);
        for word in tokens(&row).filter(begins) {
            found(word, &mut capital);
        }
        if said.key.is_some_and(is_name_key) && is_name_value(&row) {
            for word in tokens(&row).filter(begins) {
                found(word, &mut named);
            }
        } else {
            for (_, word) in capitalised_inside(&row) {
                found(word, &mut named);
            }
        }
    }
    let homes: Vec<BTreeSet<String>> = named
        .into_iter()
        .zip(capital)
        .map(|(named, capital)| if named.is_empty() { capital } else { named })
        .collect();
    let words: Vec<(&str, &BTreeSet<String>)> = words.iter().copied().zip(&homes).collect();
    let mut places = places(&words, texts, stop)?;
    for (place, homes) in places.iter_mut().zip(&homes) {
        place.everywhere |= homes.len() > 1;
    }
    Some(places)
}

/// Where each of `words` holds beside the mods that call something so.
fn places<'t>(
    words: &[(&str, &BTreeSet<String>)],
    texts: impl IntoIterator<Item = Said<'t>>,
    stop: impl Fn() -> bool,
) -> Option<Vec<Place>> {
    if words.is_empty() {
        return Some(Vec::new());
    }
    let own: Vec<Vec<String>> = words
        .iter()
        .map(|(_, homes)| {
            let keys = homes
                .iter()
                .flat_map(|home| [format!("{home}.*"), format!("*.{home}.*")]);
            keys.filter(|keys| is_key_scope_pattern(keys)).collect()
        })
        .collect();
    let mut rows: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); words.len()];
    let mut users: Vec<HashSet<&str>> = vec![HashSet::new(); words.len()];
    let mut mods = HashSet::new();
    let names = Forms::new(words.iter().map(|(word, _)| *word), forms_of);
    let used = Forms::new(words.iter().map(|(word, _)| *word), inflected);
    for (index, said) in texts.into_iter().enumerate() {
        if index.is_multiple_of(128) && stop() {
            return None;
        }
        mods.insert(said.by);
        let text = plain(said.text);
        let long = text.split_whitespace().nth(MIN_TEXT_WORDS - 1).is_some();
        for word in tokens(&text) {
            if let Some(key) = said.key {
                for &id in names.of(word) {
                    if words[id].1.contains(said.by) && !key_scope_covers_any(&own[id], key) {
                        rows[id].insert(key);
                    }
                }
            }
            if long && !word.contains(char::is_uppercase) {
                for &id in used.of(word) {
                    if users[id].len() < EVERYDAY && !words[id].1.contains(said.by) {
                        users[id].insert(said.by);
                    }
                }
            }
        }
    }
    let found = words.iter().zip(own).zip(rows.into_iter().zip(users));
    let places = found.map(|(((word, homes), own), (rows, users))| {
        let word = word.trim();
        let length = word.chars().count();
        let abbreviation =
            length <= MAX_ABBREVIATION_CHARS && !word.contains(|c: char| c.is_lowercase());
        if homes.contains("") {
            return Place {
                everywhere: true,
                ..Place::default()
            };
        }
        if length < MIN_CHARS || abbreviation {
            return Place::default();
        }
        let everyday = users.len() >= EVERYDAY;
        Place {
            everywhere: false,
            scope: normalize_key_scope(own.iter().map(String::as_str).chain(rows)),
            // `Sodium` is a mod before it is an element.
            hint: !everyday && !mods.contains(word.to_lowercase().as_str()),
            everyday,
        }
    });
    Some(places.collect())
}

/// [`key_scope_covers`], where no pattern covers nothing.
fn key_scope_covers_any(patterns: &[String], key: &str) -> bool {
    !patterns.is_empty() && key_scope_covers(patterns, key)
}

/// Words by each form of theirs, lower case.
struct Forms(HashMap<String, Vec<usize>>);

impl Forms {
    fn new<'w>(words: impl Iterator<Item = &'w str>, others: fn(&str) -> Vec<String>) -> Self {
        let mut forms: HashMap<String, Vec<usize>> = HashMap::new();
        for (id, word) in words.enumerate() {
            let word = word.trim().to_lowercase();
            for form in others(&word) {
                forms.entry(form).or_default().push(id);
            }
            forms.entry(word).or_default().push(id);
        }
        Forms(forms)
    }

    /// The words that `token` is, in any case.
    fn of(&self, token: &str) -> &[usize] {
        let token = match token.contains(char::is_uppercase) {
            true => Cow::Owned(token.to_lowercase()),
            false => Cow::Borrowed(token),
        };
        self.0.get(&*token).map_or(&[], Vec::as_slice)
    }
}

/// `word` in every number, lower case: what a name of one word was looked for
/// by before moru 3, which made `red` of `Reds`.
pub fn numbers(word: &str) -> Vec<String> {
    let word = word.trim().to_lowercase();
    let mut forms = inflected(&word);
    forms.push(word);
    forms
}

/// The words of `text`.
pub fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}
