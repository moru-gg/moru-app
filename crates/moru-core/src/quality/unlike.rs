//! Rows that say in another way what others say too, as far as that can be
//! told without reading them.

use std::collections::HashMap;

use super::{NUMBER, inflects, korean, numberless};
use crate::glossary::miner::clean_text;

/// A row as [`unlike`] compares them.
#[derive(Debug, Clone)]
pub struct Said<'a> {
    /// The file of a map, or the mod it is in.
    pub home: &'a str,
    pub source: &'a str,
    pub translated: &'a str,
    /// The names in `source`, as it writes them, and what each is called.
    pub names: Vec<(String, String)>,
}

/// Words a sentence has besides its names before it is taken for another one
/// that only has other names.
const MIN_WORDS: usize = 3;
/// The same for two texts of one map.
const MIN_LABEL_WORDS: usize = 2;

/// The rows that say something in another way than most that say the same,
/// each with how those would say it: sentences with another name or number
/// in them, and the texts of one home that differ in no more than what is
/// drawn around them, or in a `map` in a name. Each may be right where it
/// stands: whoever reads it decides.
pub fn unlike<'a>(
    locale: &str,
    map: bool,
    rows: impl IntoIterator<Item = Said<'a>>,
) -> Vec<(usize, String)> {
    /// What is said, and the rows that say it.
    type Readings<'r> = Vec<(String, Vec<Row<'r>>)>;
    let mut groups: HashMap<(String, Option<&'a str>), Readings<'a>> = HashMap::new();
    for (index, row) in rows.into_iter().enumerate() {
        let home = row.home;
        let Some((source, said, row)) = bared(locale, index, row) else {
            continue;
        };
        let words = source
            .split(' ')
            .filter(|word| word.contains(char::is_alphabetic));
        let words = words.count();
        let place = if row.names.is_empty() {
            if source.chars().filter(|c| c.is_alphabetic()).count() < 2 {
                continue;
            }
            Some(home)
        } else if words >= MIN_WORDS {
            None
        } else if map && words >= MIN_LABEL_WORDS {
            Some(home)
        } else {
            continue;
        };
        let readings = groups.entry((source, place)).or_default();
        match readings.iter_mut().find(|(text, _)| *text == said) {
            Some((_, rows)) => rows.push(row),
            None => readings.push((said, vec![row])),
        }
    }
    let mut found = Vec::new();
    for readings in groups.into_values().filter(|readings| readings.len() > 1) {
        // The first of the most frequent ones.
        let most = readings.iter().map(|(_, rows)| rows.len()).max();
        let common = readings
            .iter()
            .position(|(_, rows)| Some(rows.len()) == most)
            .unwrap_or(0);
        for (at, (_, rows)) in readings.iter().enumerate() {
            if at != common {
                let common = &readings[common].0;
                found.extend(rows.iter().map(|row| (row.index, row.fill(locale, common))));
            }
        }
    }
    found.sort_by_key(|(row, _)| *row);
    found
}

/// What a row has in place of the marks in its text.
struct Row<'a> {
    index: usize,
    source: &'a str,
    /// In the order of its source.
    names: Vec<String>,
    /// In the order of its translation.
    numbers: Vec<String>,
}

impl Row<'_> {
    fn fill(&self, locale: &str, text: &str) -> String {
        let mut numbers = self.numbers.iter();
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match place_of(c) {
                Some(at) => out.push_str(self.names.get(at).map_or("…", String::as_str)),
                None if c == NUMBER => out.push_str(numbers.next().map_or("…", String::as_str)),
                None => out.push(c),
            }
        }
        if locale == "ko_kr" {
            for (range, right) in korean::particles(self.source, &out).into_iter().rev() {
                out.replace_range(range, right);
            }
        }
        out
    }
}

/// Stands for the `at`th name of a text. No font has these.
fn name_mark(at: usize) -> char {
    char::from_u32(FIRST_MARK + at as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}

const FIRST_MARK: u32 = 0x10_0000;

fn place_of(c: char) -> Option<usize> {
    (c as u32).checked_sub(FIRST_MARK).map(|at| at as usize)
}

/// The source and the translation of `row` without what is drawn around
/// them, with marks for the names and numbers. `None` when the translation
/// calls a name something else.
fn bared<'a>(locale: &str, index: usize, row: Said<'a>) -> Option<(String, String, Row<'a>)> {
    let (mut source, mut said) = (clean_text(row.source), clean_text(row.translated));
    let mut names = row.names;
    // `Khive` is a part of `Elder Khive`.
    names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let mut called = Vec::new();
    for (name, target) in names {
        let Some(bare) = replaced(&source, &name, name_mark(called.len())) else {
            continue;
        };
        if target.is_empty() || !said.contains(&target) {
            return None;
        }
        source = bare;
        said = said.replace(&target, name_mark(called.len()).encode_utf8(&mut [0; 4]));
        called.push(target);
    }
    // Numbered as the source has them.
    let mut order: Vec<usize> = Vec::new();
    for at in source.chars().filter_map(place_of) {
        if !order.contains(&at) {
            order.push(at);
        }
    }
    let ordered = |text: &str| -> String {
        let marks = text.chars().map(|c| {
            let at = place_of(c).and_then(|at| order.iter().position(|&own| own == at));
            at.map_or(c, name_mark)
        });
        marks.collect()
    };
    // Another number bends the word behind it in some languages.
    let numbered = !inflects(locale);
    let (source, _) = numberless(&ordered(&source), numbered);
    let (mut said, numbers) = numberless(&ordered(&said), numbered);
    if locale == "ko_kr" {
        for mark in (0..order.len()).map(name_mark).chain([NUMBER]) {
            said = korean::either(&said, mark);
        }
    }
    let drawn = |c: char| !c.is_alphanumeric() && c != NUMBER && place_of(c).is_none();
    let row = Row {
        index,
        source: row.source,
        names: order.iter().map(|&at| called[at].clone()).collect(),
        numbers,
    };
    Some((
        source.trim_matches(drawn).to_owned(),
        said.trim_matches(drawn).to_owned(),
        row,
    ))
}

/// `text` with `mark` for every `name` that is a word of its own in it.
fn replaced(text: &str, name: &str, mark: char) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (at, _) in text.match_indices(name) {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        if [before, after]
            .into_iter()
            .flatten()
            .any(char::is_alphanumeric)
        {
            continue;
        }
        out.push_str(&text[copied..at]);
        out.push(mark);
        copied = at + name.len();
    }
    out.push_str(&text[copied..]);
    (copied > 0).then_some(out)
}
