//! The quests of FTB Quests in a game folder, and how the mod puts a
//! translation to them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use super::installed::Places;
use super::{Row, Rows, text};
use crate::lock::hash;
use crate::structured::ftb::keys::{self, BookLine};

const BOOK: &str = "config/ftbquests/quests";
const OLD_BOOKS: &str = "config/ftbquests";
const MOST_LINES: usize = 1000;

static FALLBACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bfallback_locale: "(\w+)""#).expect("the pattern compiles"));
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]+(?:[.,][0-9]+)*").expect("the pattern compiles"));

/// What the installed quests say.
#[derive(Debug, Default)]
pub(super) struct Quests {
    /// From the key of a line, as translations have it, to the line.
    english: IndexMap<String, String>,
    /// Those of `english` that are a list, with the empty lines, pictures and
    /// new pages between them.
    lists: HashMap<String, Vec<String>>,
}

impl Quests {
    pub(super) fn read(places: &Places<'_>) -> Self {
        let mut quests = Quests::default();
        for path in files(places) {
            // Of a file that is broken FTB Quests has nothing either.
            let bytes = places.bytes(&path);
            let lines = bytes.map(|bytes| keys::lines(&path, &bytes));
            quests.add(lines.into_iter().flatten().flatten());
        }
        quests
    }

    fn add(&mut self, lines: impl Iterator<Item = BookLine>) {
        let mut lists: HashMap<String, Vec<String>> = HashMap::new();
        for line in lines {
            if line.place.ends_with(']') {
                let list = lists.entry(list(&line.key).to_owned()).or_default();
                list.push(line.text.clone());
            }
            if text::has_words(&line.text) {
                self.english.insert(line.key, line.text);
            }
        }
        self.lists.extend(lists);
    }

    /// Translations by the hash of what they are for. Most say it themselves,
    /// and go in whatever the quests here say: a server may have others.
    /// Those that don't are for the line that has their key.
    pub(super) fn by_hash(&self, rows: &Rows) -> HashMap<u64, String> {
        let mut found: HashMap<u64, String> = HashMap::new();
        let mut put = |source: u64, text: &str| {
            found.entry(source).or_insert_with(|| text.to_owned());
        };
        for (key, translations) in rows {
            for row in translations {
                let Some(source) = row.source else { continue };
                put(source, &row.text);
                for (line, text) in self.parts(key, row) {
                    if text::is_text(line) {
                        put(hash(line.as_bytes()), text);
                    }
                }
            }
        }
        // With paragraphs at other places than here, it is a translation of
        // what a description said before.
        let is_new = |key: &&str| is_line(key) && !rows.contains_key(*key);
        let here = self.english.keys().map(String::as_str).filter(is_new);
        let gone = rows.iter().filter(|(key, rows)| {
            is_line(key)
                && !self.english.contains_key(*key)
                && rows.iter().any(|row| row.source.is_none())
        });
        let changed = here.chain(gone.map(|(key, _)| key.as_str()));
        let changed: HashSet<&str> = changed.map(list).collect();
        for (key, line) in &self.english {
            let mut own = rows.get(key).into_iter().flatten();
            let Some(row) = own.find(|row| row.source.is_none()) else {
                continue;
            };
            if is_line(key) && changed.contains(list(key)) {
                continue;
            }
            let (from, to) = (text::strings(line), text::strings(&row.text));
            if from.len() == to.len() {
                for (from, to) in from.iter().zip(&to) {
                    put(hash(from.as_bytes()), to);
                }
            }
        }
        let mut lists: BTreeMap<&str, BTreeMap<usize, &str>> = BTreeMap::new();
        let mut proven: HashSet<&str> = HashSet::new();
        let loose = rows.iter().filter(|(key, _)| is_line(key));
        for (key, rows) in loose.filter(|(key, _)| changed.contains(list(key))) {
            let line = key.rsplit('.').next().and_then(|line| line.parse().ok());
            match (line, rows.first()) {
                (Some(line), Some(row)) if row.source.is_none() => {
                    lists.entry(list(key)).or_default().insert(line, &row.text);
                }
                _ => {
                    proven.insert(list(key));
                }
            }
        }
        for (list, lines) in lists {
            let whole = self.lists.get(list).map(|lines| lines.join("\n"));
            let whole = whole.filter(|whole| !proven.contains(list) && text::is_text(whole));
            if let Some(whole) = whole
                && let Some(text) = rewritten(&whole, &lines)
            {
                put(hash(whole.as_bytes()), &text);
            }
        }
        found
    }

    /// A sentence that goes over several lines stands at the first of them,
    /// with the hash of them all.
    fn parts<'r>(&self, key: &str, row: &'r Row) -> Vec<(&str, &'r str)> {
        let first = key.rsplit('.').next().and_then(|line| line.parse().ok());
        let Some(first) = first.filter(|_: &usize| row.text.contains('\n')) else {
            return Vec::new();
        };
        let line = |at: usize| {
            let line = self.english.get(&format!("{}.{}", list(key), first + at));
            line.map_or("", String::as_str)
        };
        let texts = row.text.split('\n').enumerate();
        let parts: Vec<(&str, &str)> = texts.map(|(at, text)| (line(at), text)).collect();
        let lines: Vec<&str> = parts.iter().map(|part| part.0).collect();
        let is_of_these = Some(hash(lines.join("\n").as_bytes())) == row.source;
        if is_of_these { parts } else { Vec::new() }
    }
}

fn is_line(key: &str) -> bool {
    key.ends_with(|c: char| c.is_ascii_digit())
}

fn list(key: &str) -> &str {
    key.rsplit_once('.').map_or(key, |(list, _)| list)
}

/// Whoever translates by hand makes paragraphs of their own, and then the
/// description is one text. That it is about what stands here the numbers in
/// it have to tell. `None` where nobody can tell what belongs where: between
/// pictures and pages, and in JSON.
fn rewritten(whole: &str, lines: &BTreeMap<usize, &str>) -> Option<String> {
    let (first, last) = (*lines.keys().next()?, *lines.keys().next_back()?);
    if last > MOST_LINES {
        return None;
    }
    let line = |at| lines.get(&at).copied().unwrap_or_default();
    let translation = (first..=last).map(line).collect::<Vec<_>>().join("\n");
    let mut all = whole.split('\n').chain(translation.split('\n'));
    let is_plain = !all.any(|line| line.trim_start().starts_with(['{', '[']));
    (is_plain && numbers(whole) == numbers(&translation)).then_some(translation)
}

fn numbers(text: &str) -> Vec<String> {
    let text = text::plain(text);
    let found = NUMBER.find_iter(&text);
    let mut numbers: Vec<String> = found.map(|number| number.as_str().to_owned()).collect();
    numbers.sort_unstable();
    numbers
}

/// All that have a text the book shows to somebody whose language it does
/// not have.
fn files(places: &Places<'_>) -> Vec<String> {
    let is_there = |file: &str| places.game.join(BOOK).join(file).is_file();
    // What they are written in since 26.1, and before that.
    let end = if is_there("data.json5") {
        ".json5"
    } else {
        ".snbt"
    };
    let data = places.bytes(&format!("{BOOK}/data{end}")).ok();
    let data = data.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let language = data.as_deref().and_then(|data| FALLBACK.captures(data));
    let language = language.map_or("en_us".to_owned(), |found| found[1].to_owned());
    let under = |folder: &str, ends: &[&str]| {
        let mut files = places.files(folder);
        files.retain(|file| ends.iter().any(|end| file.ends_with(end)));
        files
    };
    let mut found = Vec::new();
    for file in ["data", "chapter_groups"] {
        found.extend(is_there(&format!("{file}{end}")).then(|| format!("{BOOK}/{file}{end}")));
    }
    for folder in ["chapters", "reward_tables"] {
        found.extend(under(&format!("{BOOK}/{folder}"), &[end]));
    }
    let table = format!("lang/{language}{end}");
    found.extend(is_there(&table).then(|| format!("{BOOK}/{table}")));
    // Some modpacks have a folder for a language, with a file for each chapter.
    found.extend(under(&format!("{BOOK}/lang/{language}"), &[end]));
    // Until 1.12 every mode a modpack has has quests of its own.
    for book in places.children(OLD_BOOKS) {
        if book != BOOK {
            for folder in ["chapters", "reward_tables"] {
                let mut files = under(&format!("{book}/{folder}"), &[".snbt", ".nbt"]);
                files.retain(|file| !file.contains("/index."));
                found.append(&mut files);
            }
        }
    }
    found
}
