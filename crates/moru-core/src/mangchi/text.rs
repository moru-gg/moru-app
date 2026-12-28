//! What the mod asks of a text before it changes it.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::placeholder::{Piece, pieces};

/// `{@pagebreak}`, `{image:…}`, `{the.key.of.a.line}`, and `&a`.
static NO_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{[^{}]*\}|[&§](?:#[0-9a-fA-F]{6}|.)").expect("the pattern compiles")
});
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\p{L}{2}").expect("the pattern compiles"));
/// A letter, and whether it is one of those a language writes without spaces.
static LETTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\p{Lo})|\p{L}").expect("the pattern compiles"));
static UNSEEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x00-\x08\x0b-\x1f\x7f-\x9f]").expect("the pattern compiles"));
static MANY_BACKSLASHES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\{2,}&").expect("the pattern compiles"));

/// A text without the characters that have no place in one.
pub(super) fn clean(text: &str) -> String {
    UNSEEN.replace_all(text, "").into_owned()
}

/// The strings somebody reads of a line that may be JSON, as `/tellraw` takes
/// it; the line itself when it is none.
pub(super) fn strings(line: &str) -> Vec<String> {
    fn collect(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) if !text.trim().is_empty() => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| collect(item, found)),
            Value::Object(fields) => {
                for (name, value) in fields {
                    // Not what a click does or the mouse shows over it.
                    if name == "text" && value.is_string() || name == "extra" && value.is_array() {
                        collect(value, found);
                    }
                }
            }
            _ => {}
        }
    }
    let Some(value) = component(line) else {
        return vec![line.to_owned()];
    };
    let mut found = Vec::new();
    collect(&value, &mut found);
    found
}

/// The JSON a line is, when it is some.
pub(super) fn component(line: &str) -> Option<Value> {
    let is_json = line.trim_start().starts_with(['{', '[']);
    is_json.then(|| serde_json::from_str(line).ok()).flatten()
}

/// Whether there is something to read in a line of a quest.
pub(super) fn has_words(line: &str) -> bool {
    strings(line).iter().any(|text| is_text(text))
}

pub(super) fn is_text(text: &str) -> bool {
    WORD.is_match(&NO_WORDS.replace_all(text, ""))
}

/// A text without its pictures, new pages and colours.
pub(super) fn plain(text: &str) -> String {
    NO_WORDS.replace_all(text, "").into_owned()
}

/// FTB Quests shows an `&` for `\&`. Many translations have more backslashes
/// there, and a player would see those. In JSON two are right.
pub(super) fn without_extra_backslashes(line: &str) -> String {
    match component(line) {
        Some(_) => line.to_owned(),
        None => MANY_BACKSLASHES.replace_all(line, r"\&").into_owned(),
    }
}

/// A text without its colours and tags; `None` for one that has none.
pub(super) fn uncoloured(text: &str) -> Option<String> {
    let pieces = pieces(text);
    let has_some = pieces.iter().any(|piece| matches!(piece, Piece::Code(_)));
    let said = pieces.iter().map(|piece| match piece {
        Piece::Code(_) => "",
        Piece::Text(text) | Piece::Value(text) | Piece::Break(text) => text,
    });
    has_some.then(|| said.collect())
}

/// Whether a text has two words or more, or five letters of a language that
/// writes without spaces. The mod takes any other for somebody's own, such as
/// the name of a chest, unless it knows where it is from.
pub(super) fn is_phrase(text: &str) -> bool {
    let mut letters = LETTER
        .captures_iter(text)
        .map(|found| (found.get_match().start(), found.get(1).is_some()))
        .peekable();
    let (mut words, mut signs, mut is_in_word) = (0, 0, false);
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        let letter = letters.next_if(|(start, _)| *start == at);
        if c == '§' {
            // The letter behind it is a colour.
            if let Some((next, _)) = chars.next() {
                letters.next_if(|(start, _)| *start == next);
            }
            continue;
        }
        // The mod sees characters beyond these as two halves.
        let letter = letter.filter(|_| c <= '\u{ffff}');
        if let Some((_, is_sign)) = letter {
            words += usize::from(!is_in_word);
            signs += usize::from(is_sign && !('가'..='힣').contains(&c));
        }
        is_in_word = letter.is_some() || is_in_word && !is_blank(c);
    }
    words > 1 || signs > 4
}

/// What Java calls whitespace: without the blanks that hold two words together.
fn is_blank(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_by_itself_is_no_phrase() {
        for text in [
            "Fire",
            "§6Fire",
            "Fire!",
            "Fire-proof",
            "불꽃",
            "炎",
            "12 34",
            "§aO§bK",
        ] {
            assert!(!is_phrase(text), "{text}");
        }
        for text in ["Fire Sword", "Speed: %s", "불꽃 검", "溶岩の洞窟", "- a b"] {
            assert!(is_phrase(text), "{text}");
        }
    }

    #[test]
    fn words_are_what_is_neither_a_colour_nor_a_picture() {
        for line in [
            "{@pagebreak}",
            "&6&l",
            "",
            "-----",
            r#"{"text":"","color":"gold"}"#,
        ] {
            assert!(!has_words(line), "{line}");
        }
        for line in ["&aOK", "[Optional]", r#"["",{"text":"CurseForge"}]"#] {
            assert!(has_words(line), "{line}");
        }
    }

    #[test]
    fn backslashes_before_an_ampersand() {
        for (line, shown) in [
            (r"M\\&S and \\\\\&", r"M\&S and \&"),
            (r"&6Gold&r \& one", r"&6Gold&r \& one"),
            (r"C:\\games", r"C:\\games"),
            (r#"{"text":"M\\&S"}"#, r#"{"text":"M\\&S"}"#),
        ] {
            assert_eq!(without_extra_backslashes(line), shown);
        }
    }
}
