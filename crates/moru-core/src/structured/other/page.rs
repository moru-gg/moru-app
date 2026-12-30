//! Files that a mod shows all of, line by line. What else is in one only the
//! mod knows: the dividers, the `#` before a title, the lines it passes over.
//! All of that stays to the byte.

use std::sync::LazyLock;

use regex::Regex;

use super::has_word;
use crate::archive;
use crate::handlers::{file_name, suffix};
use crate::mangchi::is_phrase;
use crate::parsers::Entries;
use crate::placeholder::visible_text;
use crate::structured::guide::{self, Slot};
use crate::structured::{Picks, Reasons, inline};
use crate::text;

/// What the key of a line begins with that is written into the file:
/// `page.3.0` for the first line of the third paragraph.
const WRITTEN: &str = "page.";
/// One line in so many may look like a setting and be none.
const SETTINGS: usize = 10;
/// And one in so many at least is a sentence.
const SENTENCES: usize = 4;

/// What a mod may tell a line by: `# `, `- `, `[ ] `, `===`. The sign of
/// `+5 hearts` is none, nor is what makes a word bold.
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(?:[#=•]+|[-*+>~;|!]+\s|\[[ xX]\])\s*)+").expect("the pattern compiles")
});

/// Whether the mod that shows it may take the file for a page.
pub(super) fn is_one(path: &str) -> bool {
    matches!(suffix(path).as_str(), ".txt" | ".md" | "")
}

/// The rows of the page at `path`. `is_sure`: this very file is shown, and not
/// only files like it.
pub(super) fn rows(path: &str, bytes: &[u8], is_sure: bool) -> Entries {
    let source = text::decode(bytes);
    let said: Vec<&str> = source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let count = |is: fn(&str) -> bool| said.iter().filter(|line| is(line)).count();
    let settings = count(is_setting);
    if is_for_makers(path)
        || settings * SETTINGS > said.len()
        || count(is_phrase) * SENTENCES < said.len()
    {
        return Entries::new();
    }
    if is_sure && settings == 0 && takes_lines(path, bytes) {
        let rows = written(&source).into_iter();
        return rows.map(|line| (line.key, line.source)).collect();
    }
    let rows: Entries = match suffix(path).as_str() {
        ".md" => guide::read(&source),
        _ => lines(&source)
            .into_iter()
            .map(|line| (line.key, inline::said(&line.source).into_owned()))
            .collect(),
    };
    rows.into_iter()
        .filter(|(_, line)| has_word(line) && !is_setting(line))
        .collect()
}

/// `README.txt` is for whoever makes the pack, and a licence for a court.
fn is_for_makers(path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    [
        "readme",
        "read me",
        "license",
        "licence",
        "copying",
        "changelog",
        "credit",
        "contributors",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// `minimap:true`, `gui.scale = 2`, `module;id=lamp;x=4`: what a program reads,
/// and not `Note: bring food`.
fn is_setting(line: &str) -> bool {
    let Some(at) = line.find(['=', ':']) else {
        return false;
    };
    let (name, value) = (&line[..at], &line[at + 1..]);
    let is_name = |name: &str| {
        let name = name.trim_matches(['"', '\'', ' ', '\t']);
        let is_in_name = |byte| matches!(byte, b'_' | b'.' | b'-' | b'0'..=b'9' | b'a'..=b'z');
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name
                .bytes()
                .all(|byte| is_in_name(byte.to_ascii_lowercase()))
    };
    if let Some((first, _)) = name.split_once(';') {
        return is_name(first);
    }
    if !is_name(name) || value.starts_with("//") {
        return false;
    }
    if line[at..].starts_with('=') {
        return !value.starts_with('=');
    }
    let of_program = |value: &str| {
        let value = value.trim().trim_end_matches([',', ';']);
        value.starts_with(['"', '\'', '[', '{'])
            || matches!(value, "true" | "false" | "null")
            || value.parse::<f64>().is_ok()
    };
    value.starts_with(|c: char| !c.is_whitespace())
        || name.starts_with(|c: char| c.is_ascii_lowercase() || c == '"') && of_program(value)
}

/// Whether other words in a line of it change nothing else: it is no part of
/// an archive, nobody has to guess what its bytes say, and it has no tables or
/// code.
fn takes_lines(path: &str, bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let has_matter = text.lines().next().is_some_and(|line| line.trim() == "---");
    let is_block = |line: &str| line.starts_with('|') || line.starts_with("```");
    archive::split_member(path).is_none()
        && !has_matter
        && !text.lines().any(|line| is_block(line.trim_start()))
}

/// The lines that say something. The `#` of a title is no part of them.
fn lines(text: &str) -> Vec<Slot> {
    let mut lines = guide::plain::lines(text);
    lines.retain_mut(|line| {
        let title = line.source.trim_start_matches('#').trim_start();
        let before = line.source.len() - title.len();
        if line.source.starts_with('#') {
            line.source.drain(..before);
            line.range.start += before;
        }
        has_word(&line.source)
    });
    lines
}

fn written(text: &str) -> Vec<Slot> {
    let mut lines = lines(text);
    for line in &mut lines {
        let place = line.key.trim_start_matches("text.");
        line.key = format!("{WRITTEN}{place}");
    }
    lines
}

/// Whether the translation of the rows `source` is written into the file at
/// `path`. All of a page is, or nothing.
pub(crate) fn is_page(path: &str, source: &Entries) -> bool {
    let mut keys = source.keys();
    keys.next().is_some_and(|key| is_written(path, key))
}

/// Whether the row `key` of the file at `path` is a line written into it.
pub(crate) fn is_written(path: &str, key: &str) -> bool {
    let place = key.strip_prefix(WRITTEN).and_then(|of| of.split_once('.'));
    let is_number = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    place.is_some_and(|(paragraph, line)| is_number(paragraph) && is_number(line)) && is_one(path)
}

pub(in crate::structured) fn apply(
    path: &str,
    original: &[u8],
    picks: &mut Picks<'_>,
) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(original).map_err(|error| format!("{path}: {error}"))?;
    Ok(guide::filled(text, written(text), picks))
}

/// The translation begins with the same mark as the line.
pub(in crate::structured) fn check(source: &str, target: &str, reasons: &mut Reasons) {
    fn mark(line: &str) -> Option<&str> {
        MARK.find(line).map(|mark| mark.as_str().trim())
    }
    let (source, target) = (visible_text(source), visible_text(target));
    let before = mark(&source);
    // `Find ==red==` can begin with that word in another language.
    let is_moved = |mark: &&str| mark.bytes().all(|byte| byte == b'=') && source.contains(mark);
    let after = mark(&target).filter(|mark| before.is_some() || !is_moved(mark));
    reasons.literals(before.into_iter(), after.into_iter());
}
