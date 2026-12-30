//! Files in a format nobody here knows. The code of the mods says which of
//! the values in one get on the screen ([`InFile`]), so all there is to do here
//! is to find the values, and what a mod would call each.
//!
//! Nothing is written into such a file: the game mod shows the translation
//! wherever the text turns up. Only a page of text ([`page`]) has a form that
//! can't break.

mod calls;
mod fields;
mod page;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

use super::datapack;
use crate::handlers::{file_name, suffix};
use crate::jar::code_text::{Answer, InFile, ReadKey};
use crate::parsers::Entries;
use crate::placeholder;
use crate::text;

pub(super) use page::{apply, check};
pub(crate) use page::{is_page, is_written};

/// A value in a file.
struct Value<'v> {
    /// What its row is called: `[3].title`, `setTitle.2`.
    key: &'v str,
    /// What a mod may read it as, the nearest first.
    asked: &'v [ReadKey],
    text: Cow<'v, str>,
}

type Visit<'v> = dyn FnMut(Value<'_>) + 'v;

impl Value<'_> {
    /// Whether somebody reads it as it is.
    fn is_text(&self, path: &str) -> bool {
        let is_id = is_id(&self.text) || self.is_kind();
        // A part of a sentence can be one small word.
        let is_id = is_id && self.field() != Some("text");
        let is_code = is_call(&self.text) || has_setting(&self.text) || self.is_for_makers();
        !is_id && !is_code && has_word(&self.text) && !self.is_name_to_pick(path)
    }

    /// The innermost name that a mod may know it by.
    fn field(&self) -> Option<&str> {
        match self.asked.first() {
            Some(ReadKey::Field(names)) => names.last().map(String::as_str),
            _ => None,
        }
    }

    /// Whether it says which thing is meant and how that is: `fox snowy`.
    fn is_kind(&self) -> bool {
        let is_word = |word: &str| {
            word.starts_with(|c: char| c.is_ascii_lowercase())
                && word.bytes().all(
                    |byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b':' | b'-' | b'='),
                )
        };
        let mut words = self.text.split(' ');
        self.field().is_some()
            && !self.key.ends_with(']')
            && words.clone().count() == 2
            && words.all(is_word)
    }

    /// Whether it is run, or tells whoever changes the file what to do:
    /// `onUseCommand`, `_comment`.
    fn is_for_makers(&self) -> bool {
        let field = self.field().map(str::to_ascii_lowercase);
        field.is_some_and(|field| {
            ["cmd", "command", "commands", "comment", "comments"]
                .iter()
                .any(|of| field.ends_with(of))
        })
    }

    /// Whether it is what is left to do for an advancement of a script. The
    /// code says nothing of that: another mod lists them.
    fn is_goal(&self) -> bool {
        let is_name = matches!(
            self.asked.first(),
            Some(ReadKey::Call { name, arg: 0, .. }) if name == "addCriteria"
        );
        is_name && datapack::is_goal(&self.text)
    }

    /// Whether it is one of many names, as for villagers and towns. Those stay
    /// as they are.
    fn is_name_to_pick(&self, path: &str) -> bool {
        let of = self.field().unwrap_or_else(|| file_name(path));
        self.key.ends_with(']') && of.to_ascii_lowercase().contains("name")
    }
}

/// `item.lamps.red_lamp` is the key of a line in a language file,
/// `lamps:red_lamp` an item, and `red-lamp` something that a mod knows.
fn is_id(text: &str) -> bool {
    let word = text.trim_end_matches(['.', ':', '!', '?']);
    !word.contains(char::is_whitespace)
        && (word.contains(['.', ':', '_', '/'])
            || word
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-')))
}

/// `q.look('head', 4)` and `lamps(red, idle)`.
fn is_call(text: &str) -> bool {
    let in_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_');
    let is_part = |part: &str| part.starts_with(|c: char| c.is_ascii_alphabetic());
    text.match_indices('(').any(|(at, _)| {
        let before = &text[..at];
        let name = &before[before.trim_end_matches(in_name).len()..];
        name.split(['.', '_']).filter(|part| is_part(part)).count() > 1
            || name.len() == at
                && name.starts_with(|c: char| c.is_ascii_lowercase())
                && text.ends_with(')')
    })
}

/// `fox level=5`
fn has_setting(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        word.split_once('=').is_some_and(|(name, value)| {
            let is_name = name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            // `<a href="…">` is in a text.
            is_name && !name.is_empty() && !value.is_empty() && !value.starts_with('"')
        })
    })
}

/// Whether there is a word of letters alone outside of `{}`, where the names
/// of what a mod puts in are.
fn has_word(text: &str) -> bool {
    let text = placeholder::visible_text(text);
    let mut depth = 0_usize;
    let words = text.split(|c: char| {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let in_word = c.is_alphanumeric() || "_.:/=#$@-'’".contains(c);
        depth > 0 || !in_word
    });
    words
        .map(|word| word.trim_matches(['_', '.', ':', '/', '=', '-', '\'', '’']))
        .any(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
        })
}

/// Whether the texts in it are what songs and resource packs are called, and
/// who made them.
fn is_of_titles(path: &str) -> bool {
    path.rsplit('/').take(2).any(|name| {
        let name = name.to_ascii_lowercase();
        ["music", "songs", "resourcepackoverrides"]
            .iter()
            .any(|of| name.contains(of))
    })
}

/// Whether a file of this name can have values that are read here.
pub(crate) fn accepts(path: &str) -> bool {
    let is_known = matches!(
        suffix(path).as_str(),
        ".json"
            | ".json5"
            | ".snbt"
            | ".toml"
            | ".cfg"
            | ".properties"
            | ".txt"
            | ".md"
            | ".zs"
            | ".groovy"
    ) || !file_name(path).contains('.');
    is_known && !is_of_titles(path)
}

/// The texts of a file that a mod shows. A file that can't be read has none:
/// its mod may take what these readers don't.
pub(crate) fn texts(path: &str, bytes: &[u8], reads: &InFile<'_>) -> Entries {
    // A mod that reads any other file whole takes it apart by itself.
    if page::is_one(path)
        && let Some(is_sure) = reads.shows_all()
    {
        return page::rows(path, bytes, is_sure);
    }
    let mut found = Entries::new();
    let source = text::decode(bytes);
    let mut visit = |value: Value<'_>| {
        let answers = value.asked.iter().map(|asked| reads.ask(asked));
        let known = answers
            .into_iter()
            .find(|answer| !matches!(answer, Answer::Unknown));
        if matches!(known, Some(Answer::Shown(_))) && value.is_text(path) || value.is_goal() {
            found.insert(value.key.to_owned(), value.text.into_owned());
        }
    };
    // What was read until then is right.
    let _ = match suffix(path).as_str() {
        ".json" | ".json5" => fields::json(&source, &mut visit),
        ".snbt" => fields::snbt(&source, &mut visit),
        ".toml" => fields::toml(&source, &mut visit),
        ".cfg" => fields::cfg(&source, &mut visit),
        ".properties" => fields::properties(&source, &mut visit),
        _ => calls::visit(&source, &mut visit),
    };
    found
}

/// The texts of a file that another one shows by its path.
pub(crate) fn texts_of_page(path: &str, bytes: &[u8]) -> Entries {
    page::rows(path, bytes, true)
}
