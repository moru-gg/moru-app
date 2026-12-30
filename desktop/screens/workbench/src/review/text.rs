//! What is in a line that must stay as it is, how a line differs from another, and what the engine says against one.

use std::ops::Range;

use gpui::{App, SharedString};
use moru_frame::Word;

use super::words as say;
use crate::{
    data::{
        Reason,
        review::{Change, Row, RowStatus},
    },
    words::fill,
};

// --- What must stay ---

/// What a protected piece stands for in the token the engine gives a model for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Color,
    Reset,
    Arg,
    Var,
    Tag,
    Br,
}

impl Token {
    fn name(self) -> &'static str {
        match self {
            Self::Color => "COLOR",
            Self::Reset => "RESET",
            Self::Arg => "ARG",
            Self::Var => "VAR",
            Self::Tag => "TAG",
            Self::Br => "BR",
        }
    }
}

/// The kinds of protected pieces, as the engine finds them: where two overlap, the one that comes first here stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    Patchouli,
    JsTemplate,
    JavaFormat,
    SectionColor,
    AmpersandColor,
    Named,
    Xml,
    Escaped,
}

const PIECES: [(Piece, &str); 8] = [
    (Piece::Patchouli, "patchouli_macro"),
    (Piece::JsTemplate, "js_template"),
    (Piece::JavaFormat, "java_format"),
    (Piece::SectionColor, "mc_color_section"),
    (Piece::AmpersandColor, "mc_color_ampersand"),
    (Piece::Named, "named_placeholder"),
    (Piece::Xml, "xml_tags"),
    (Piece::Escaped, "special_chars"),
];

/// How long the piece at the start of `text` is, if there is one.
fn length(piece: Piece, text: &str) -> Option<usize> {
    let closed = |open: &str, close: char, not: &[char]| {
        let inside = text.strip_prefix(open)?;
        let end = inside.find(|letter| letter == close || not.contains(&letter))?;
        inside[end..]
            .starts_with(close)
            .then(|| open.len() + end + close.len_utf8())
    };
    let color = |sign: char| {
        let mut letters = text.strip_prefix(sign)?.chars();
        let code = letters.next()?;
        // Rust's `(?i)` also takes the Kelvin sign for a k.
        (code.is_ascii_hexdigit() || matches!(code, 'k'..='o' | 'K'..='O' | 'r' | 'R' | '\u{212a}'))
            .then(|| sign.len_utf8() + code.len_utf8())
    };
    match piece {
        Piece::Patchouli if text.starts_with("/$") => Some(2),
        Piece::Patchouli => closed("$(", ')', &[]),
        Piece::JsTemplate => closed("${", '}', &['{']),
        Piece::JavaFormat => {
            let rest = text.strip_prefix('%')?;
            let digits: usize = rest
                .chars()
                .take_while(|letter| letter.is_numeric())
                .map(char::len_utf8)
                .sum();
            let place = match rest[digits..].starts_with('$') && digits > 0 {
                true => digits + 1,
                false => 0,
            };
            let kind = rest[place..].chars().next()?;
            "sdfxXobeEgGaAcChHn%"
                .contains(kind)
                .then_some(1 + place + 1)
        }
        Piece::SectionColor => color('§'),
        Piece::AmpersandColor => color('&'),
        Piece::Named => closed("{", '}', &[]).filter(|length| *length > 2),
        Piece::Xml => tag(text),
        Piece::Escaped => {
            let kind = text.strip_prefix('\\')?.chars().next()?;
            matches!(kind, 'n' | 'r' | 't').then_some(2)
        }
    }
}

/// `<red>`, `</red>`, `<hover text="a b">`, `<br />`.
fn tag(text: &str) -> Option<usize> {
    let inside = text.strip_prefix('<')?;
    let plain = inside.find(|letter: char| letter == '>' || letter.is_whitespace())?;
    if plain > 0 && inside[plain..].starts_with('>') {
        return Some(1 + plain + 1);
    }
    // One with something in it: a name, then `name=value` as often as it takes.
    let name = |text: &str| {
        let first = text.chars().next().filter(char::is_ascii_alphabetic)?;
        let rest = text[first.len_utf8()..]
            .find(|letter: char| !(letter.is_alphanumeric() || "_:.-".contains(letter)))
            .unwrap_or(text.len() - first.len_utf8());
        Some(first.len_utf8() + rest)
    };
    let spaces = |text: &str| text.len() - text.trim_start().len();
    let mut at = name(inside)?;
    loop {
        let gap = spaces(&inside[at..]);
        let rest = &inside[at + gap..];
        for end in ["/>", ">"] {
            if rest.starts_with(end) {
                return Some(1 + at + gap + end.len());
            }
        }
        if gap == 0 {
            return None;
        }
        let key = name(rest)?;
        let before = spaces(&rest[key..]);
        let value = rest[key + before..].strip_prefix('=')?;
        let after = spaces(value);
        let value = &value[after..];
        let long = match value.chars().next()? {
            quote @ ('"' | '\'') => value[1..].find(quote)? + 2,
            _ => value.find(|letter: char| letter == '>' || letter.is_whitespace())?,
        };
        if long == 0 {
            return None;
        }
        at += gap + key + before + 1 + after + long;
    }
}

fn token(piece: Piece, literal: &str) -> Token {
    match piece {
        Piece::Patchouli if literal == "/$" => Token::Reset,
        Piece::Patchouli => match &literal[2..literal.len() - 1] {
            "" | "reset" | "clear" | "nocolor" => Token::Reset,
            "br" | "br2" | "2br" | "p" | "li" => Token::Br,
            "/l" | "/t" | "/c" => Token::Tag,
            "playername" => Token::Var,
            body if body.strip_prefix("li").is_some_and(|digit| {
                digit.chars().count() == 1 && digit.chars().all(char::is_numeric)
            }) =>
            {
                Token::Br
            }
            body => match body.split_once(':') {
                Some(("k", _)) => Token::Var,
                Some((key, _)) if !key.is_empty() => Token::Tag,
                _ => Token::Color,
            },
        },
        Piece::JsTemplate | Piece::Named => Token::Var,
        Piece::JavaFormat => Token::Arg,
        Piece::SectionColor | Piece::AmpersandColor => {
            match literal.to_ascii_lowercase().ends_with('r') {
                true => Token::Reset,
                false => Token::Color,
            }
        }
        Piece::Xml => Token::Tag,
        Piece::Escaped => Token::Br,
    }
}

/// Where one kind of piece is, one after the other.
fn all(piece: Piece, text: &str) -> Vec<Range<usize>> {
    // `/$` closes what a `$(…)` opened. Without one, "$5/$10" is a price.
    if piece == Piece::Patchouli && !text.contains("$(") {
        return Vec::new();
    }
    let signs: &[char] = match piece {
        Piece::Patchouli => &['/', '$'],
        Piece::JsTemplate => &['$'],
        Piece::JavaFormat => &['%'],
        Piece::SectionColor => &['§'],
        Piece::AmpersandColor => &['&'],
        Piece::Named => &['{'],
        Piece::Xml => &['<'],
        Piece::Escaped => &['\\'],
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(sign) = text[from..].find(signs) {
        let at = from + sign;
        match length(piece, &text[at..]) {
            Some(length) => {
                found.push(at..at + length);
                from = at + length;
            }
            None => from = at + text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

fn protected(text: &str) -> Vec<(Range<usize>, Token)> {
    let mut claimed: Vec<(Range<usize>, Token)> = Vec::new();
    for (piece, _) in PIECES {
        for range in all(piece, text) {
            let free = claimed
                .iter()
                .all(|(other, _)| range.end <= other.start || other.end <= range.start);
            if free {
                let token = token(piece, &text[range.clone()]);
                claimed.push((range, token));
            }
        }
    }
    claimed.sort_by_key(|(range, _)| range.start);
    claimed
}

/// The pieces of a text that must stay as they are: codes, placeholders and tags.
pub fn marks(text: &str) -> Vec<Range<usize>> {
    protected(text)
        .into_iter()
        .map(|(range, _)| range)
        .collect()
}

/// Without its codes for colours and letters, where it is only read.
pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut at = 0;
    for range in marks(text) {
        if text[range.clone()].starts_with('§') {
            plain.push_str(&text[at..range.start]);
            at = range.end;
        }
    }
    plain.push_str(&text[at..]);
    plain
}

/// What each token the engine gives a model for this source stands for.
pub fn tokens(source: &str) -> Vec<(String, &str)> {
    let pieces = protected(source);
    let mut kinds: Vec<(Token, Vec<&str>)> = Vec::new();
    for (range, token) in &pieces {
        let literal = &source[range.clone()];
        match kinds.iter_mut().find(|(kind, _)| kind == token) {
            Some((_, seen)) if seen.contains(&literal) => {}
            Some((_, seen)) => seen.push(literal),
            None => kinds.push((*token, vec![literal])),
        }
    }
    kinds
        .into_iter()
        .flat_map(|(kind, literals)| {
            // A kind is numbered only when there is more than one of it.
            let many = literals.len() > 1;
            literals.into_iter().enumerate().map(move |(ix, literal)| {
                let number = if many {
                    (ix + 1).to_string()
                } else {
                    String::new()
                };
                (format!("{{{{{}{number}}}}}", kind.name()), literal)
            })
        })
        .collect()
}

/// The translation as it is shown and corrected. One that failed can still have the model's tokens in it: what they stand
/// for is what a person knows.
pub fn shown(row: &Row) -> Option<SharedString> {
    let text = row.text.as_ref()?;
    if row.status != RowStatus::Failed || !text.contains("{{") {
        return Some(text.clone());
    }
    let mut words = text.to_string();
    for (token, literal) in tokens(&row.source) {
        words = words.replace(&token, literal);
    }
    Some(words.into())
}

// --- What differs ---

/// What two texts have in common at their start and end, in bytes.
pub fn changed(before: &str, after: &str) -> (usize, usize) {
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(one, other)| one == other)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    let end = before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
        .take_while(|(one, other)| one == other)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    (start, end)
}

// --- What the engine says ---

/// The parts of `message` that stand where `pattern` has `{}`. A pattern that ends in `…` leaves open how it goes on.
fn fits<'a>(pattern: &str, message: &'a str) -> Option<Vec<&'a str>> {
    let (pattern, open) = match pattern.strip_suffix('…') {
        Some(start) => (start, true),
        None => (pattern, false),
    };
    let mut literals = pattern.split("{}");
    let mut rest = message.strip_prefix(literals.next()?)?;
    let mut parts = Vec::new();
    let mut literals = literals.peekable();
    while let Some(literal) = literals.next() {
        let last = literals.peek().is_none();
        let at = match (last && !open, literal.is_empty()) {
            (true, true) => rest.len(),
            (true, false) => rest.len().checked_sub(literal.len())?,
            (false, _) => rest.find(literal)?,
        };
        if !rest.is_char_boundary(at) || !rest[at..].starts_with(literal) {
            return None;
        }
        parts.push(&rest[..at]);
        rest = &rest[at + literal.len()..];
    }
    (open || rest.is_empty()).then_some(parts)
}

/// How a message is said once it is known.
enum Say {
    /// Just that.
    Plain(Word),
    /// With what it is about behind it.
    About(Word),
    /// What is missing or too much: said of one, and of more than one.
    Count(Word, Word),
    /// How often something is there in the source and in the translation.
    Counts(Word, &'static str),
    /// The same, with the name of what it is in the message.
    Counted,
    /// One thing, and what stands for it.
    Pair(Word),
    /// So many times as much.
    Times(Word),
    /// Tokens that stayed in the answer.
    Tokens(Word),
    /// How long it is, and how long it may be.
    Room(Word),
    /// How many lines there have to be.
    Lines(Word),
    /// What is said twice, and what of it stands there in colour.
    Twice(Word),
}

use Say::{About, Count, Counted, Counts, Lines, Pair, Plain, Room, Times, Tokens, Twice};

const RULES: &[(&str, Reason, Say)] = &[
    (
        "missing translation for this key",
        Reason::NoAnswer,
        Plain(say::MISSING),
    ),
    (
        "translation is empty",
        Reason::NoAnswer,
        Plain(say::MISSING),
    ),
    (
        "Translation is empty",
        Reason::NoAnswer,
        Plain(say::MISSING),
    ),
    (
        "Translation missing for key:…",
        Reason::NoAnswer,
        Plain(say::MISSING),
    ),
    (
        "Translation appears unchanged from source",
        Reason::Unchanged,
        Plain(say::SAME_AS_SOURCE),
    ),
    (
        "Glossary term mismatch: source has '{}' but translation doesn't contain '{}'",
        Reason::Name,
        Pair(say::GLOSSARY),
    ),
    (
        "Glossary proper noun mismatch: source has '{}' but translation doesn't contain '{}'",
        Reason::Name,
        Pair(say::GLOSSARY),
    ),
    (
        "Translation is much longer than source (ratio: {}x)",
        Reason::Length,
        Times(say::LENGTH),
    ),
    (
        "Translation is much shorter than source (ratio: {}x)",
        Reason::Length,
        Times(say::LENGTH),
    ),
    (
        "placeholder {} dropped ({}x);…",
        Reason::Marks,
        Count(say::DROPPED_ONCE, say::DROPPED),
    ),
    (
        "placeholder {} added or duplicated ({}x);…",
        Reason::Marks,
        Count(say::EXTRA_ONCE, say::EXTRA),
    ),
    (
        "Color code count mismatch: source={}, translated={}",
        Reason::Marks,
        Counts(say::CODES, "mc_color_section"),
    ),
    (
        "Ampersand color code count mismatch: source={}, translated={}",
        Reason::Marks,
        Counts(say::CODES, "mc_color_ampersand"),
    ),
    (
        "Placeholder count mismatch for {}: source={}, translated={}",
        Reason::Marks,
        Counted,
    ),
    (
        "Unrestored placeholder tokens found: {}",
        Reason::Marks,
        Tokens(say::PLACEHOLDER),
    ),
    (
        "Keep the source placeholder values and unnumbered argument order",
        Reason::Marks,
        Plain(say::DIFFERS),
    ),
    (
        "The model changed protected placeholders",
        Reason::Marks,
        Plain(say::DIFFERS),
    ),
    (
        "Placeholder validation failed for original text: …",
        Reason::Marks,
        Plain(say::DIFFERS),
    ),
    (
        "Numbered placeholder order changed",
        Reason::Marks,
        Plain(say::ORDER),
    ),
    (
        "Extra {} placeholders in translation",
        Reason::Marks,
        Plain(say::TOO_MANY),
    ),
    (
        "no usable model answer",
        Reason::NoAnswer,
        Plain(say::NO_ANSWER),
    ),
    (
        "no translation returned",
        Reason::NoAnswer,
        Plain(say::NO_ANSWER),
    ),
    (
        "The model did not return a translation for this key",
        Reason::NoAnswer,
        Plain(say::NO_ANSWER),
    ),
    (
        "No review answer for this row.",
        Reason::NoAnswer,
        Plain(say::NO_ANSWER),
    ),
    (
        "provider unavailable after retries",
        Reason::NoAnswer,
        Plain(say::UNAVAILABLE),
    ),
    (
        "Model request unavailable: …",
        Reason::NoAnswer,
        Plain(say::UNAVAILABLE),
    ),
    ("Model quota exhausted: …", Reason::Limit, Plain(say::QUOTA)),
    (
        "Model credit exhausted: …",
        Reason::Credit,
        Plain(say::CREDIT),
    ),
    (
        "Model account refused: …",
        Reason::Account,
        Plain(say::ACCOUNT),
    ),
    (
        "Model response could not be read: …",
        Reason::NoAnswer,
        Plain(say::UNREADABLE),
    ),
    (
        "Invalid AI review response: …",
        Reason::NoAnswer,
        Plain(say::UNREADABLE),
    ),
    (
        "The review response was incomplete …",
        Reason::NoAnswer,
        Plain(say::UNREADABLE),
    ),
    (
        "The model returned an unselected review row.",
        Reason::NoAnswer,
        Plain(say::UNREADABLE),
    ),
    (
        "The model returned a duplicate review row.",
        Reason::NoAnswer,
        Plain(say::UNREADABLE),
    ),
    (
        "Model request was cancelled",
        Reason::NoAnswer,
        Plain(say::STOPPED),
    ),
    (
        "Retranslation timed out.…",
        Reason::NoAnswer,
        Plain(say::TIMED_OUT),
    ),
    (
        "AI review timed out.…",
        Reason::NoAnswer,
        Plain(say::TIMED_OUT),
    ),
    (
        "The source is a literal with no text to translate",
        Reason::Unchanged,
        Plain(say::LITERAL),
    ),
    (
        "Another operation is still using this job or session.",
        Reason::NoAnswer,
        Plain(say::BUSY_JOB),
    ),
    (
        "This row's text is too large for one AI review request…",
        Reason::Length,
        Plain(say::TOO_LARGE),
    ),
    (
        "{}: the row changed after preview; generate a new preview",
        Reason::SourceChanged,
        Plain(say::STALE),
    ),
    (
        "{}: the source row is missing or has changed",
        Reason::SourceChanged,
        Plain(say::SOURCE_CHANGED),
    ),
    (
        "the source text changed after the translation",
        Reason::SourceChanged,
        Plain(say::SOURCE_CHANGED),
    ),
    (
        "No failed or warning rows are left for AI review.",
        Reason::Other,
        Plain(say::NOTHING_FOR_AI),
    ),
    (
        "markup {} dropped ({}x);…",
        Reason::Marks,
        Count(say::DROPPED_ONCE, say::DROPPED),
    ),
    (
        "markup {} added or duplicated ({}x);…",
        Reason::Marks,
        Count(say::EXTRA_ONCE, say::EXTRA),
    ),
    (
        "text is too long here ({}, at most {}); shorten it",
        Reason::Length,
        Room(say::TOO_LONG),
    ),
    (
        "text reads as code here; it must stay plain text",
        Reason::Marks,
        Plain(say::READS_AS_CODE),
    ),
    (
        "text breaks the line; it must stay on one line",
        Reason::Lines,
        Plain(say::ONE_LINE),
    ),
    (
        "text is too long for a sign (…",
        Reason::Length,
        Plain(say::MAP_SIGN),
    ),
    (
        "text is too long for a hanging sign (…",
        Reason::Length,
        Plain(say::MAP_HANGING_SIGN),
    ),
    (
        "text is too long for a book page (…",
        Reason::Length,
        Plain(say::MAP_PAGE),
    ),
    (
        "text must keep its {} lines, blank ones included",
        Reason::Lines,
        Lines(say::MAP_LINES),
    ),
    (
        "the styled pieces changed order;…",
        Reason::Marks,
        Plain(say::MAP_ORDER),
    ),
    (
        "every tag and value of the source must be there exactly once,…",
        Reason::Marks,
        Plain(say::MAP_MARKS),
    ),
    (
        "the name of a function or a file changed …",
        Reason::Marks,
        Plain(say::MAP_ID),
    ),
    (
        "a picture letter of the map's font (…",
        Reason::Marks,
        Plain(say::MAP_PICTURE),
    ),
    (
        "there are words beside a value where the source has none;…",
        Reason::Marks,
        Plain(say::MAP_PLACE),
    ),
    (
        "a piece that can be clicked is empty;…",
        Reason::Marks,
        Plain(say::MAP_EVENT),
    ),
    (
        "target selectors (@p, @a) changed;…",
        Reason::Marks,
        Plain(say::MAP_SELECTOR),
    ),
    (
        "another name in this map has the same translation,…",
        Reason::Name,
        Plain(say::MAP_SAME_NAME),
    ),
    (
        "text can't be written in every place its source stands in",
        Reason::Place,
        Plain(say::MAP_UNWRITABLE),
    ),
    (
        "Translated another way elsewhere: '{}'",
        Reason::Name,
        About(say::UNEVEN),
    ),
    (
        "Left untranslated: '{}'",
        Reason::Unchanged,
        About(say::UNTRANSLATED),
    ),
    (
        "Written in another language: '{}'",
        Reason::Other,
        About(say::SCRIPT),
    ),
    (
        "Missing or changed value: '{}'",
        Reason::Marks,
        About(say::VALUE),
    ),
    (
        "Much shorter than its source: something is left out",
        Reason::Other,
        Plain(say::SHORT),
    ),
    (
        "Much longer than its source: something is added",
        Reason::Length,
        Plain(say::LONG),
    ),
    (
        "'{}' is there twice and once in the source",
        Reason::Other,
        About(say::REPEATED),
    ),
    (
        "'{}' is there twice and once in the source: what this line says in colour is '{}'",
        Reason::Other,
        Twice(say::REPEATED),
    ),
    (
        "Changes its tone within one text: {}",
        Reason::Other,
        About(say::REGISTER),
    ),
    ("Wrong particle: '{}'", Reason::Other, About(say::GRAMMAR)),
    (
        "The game cannot read '{}'",
        Reason::Marks,
        About(say::UNREADABLE_FORMAT),
    ),
    (
        "Extra key in translation: {}",
        Reason::Marks,
        About(say::EXTRA_KEY),
    ),
];

/// What is known of a message, with the parts of it that differ.
fn known(message: &str) -> Option<(Vec<&str>, Reason, &'static Say)> {
    let mut rules = RULES.iter();
    rules.find_map(|(pattern, reason, say)| Some((fits(pattern, message)?, *reason, say)))
}

/// Why a line stayed as it was: what the first of its messages says that says something.
pub fn reason<'a>(messages: impl IntoIterator<Item = &'a str>) -> Reason {
    let mut known = messages.into_iter().filter_map(known);
    known.next().map_or(Reason::Other, |(_, reason, _)| reason)
}

/// One message in words, `None` for what nobody foresaw. `source` tells what a token in it stands for.
pub fn message(message: &str, source: &str, cx: &App) -> Option<SharedString> {
    let literals = |name: &str| {
        let piece = PIECES.iter().find(|(_, known)| *known == name);
        let mut found: Vec<&str> = Vec::new();
        for range in piece
            .map(|(piece, _)| all(*piece, source))
            .unwrap_or_default()
        {
            if !found.contains(&&source[range.clone()]) {
                found.push(&source[range]);
            }
        }
        found.join(" ")
    };
    let counts = |word: Word, name: &str, from: &str, to: &str| {
        let (word, shown) = (word.say(cx), literals(name));
        let gap = if shown.is_empty() { "" } else { " " };
        format!("{word}{gap}{shown} · {from} → {to}")
    };
    let (parts, _, say) = known(message)?;
    let one = parts.first().copied().unwrap_or_default();
    let two = parts.get(1).copied().unwrap_or_default();
    Some(match say {
        Plain(word) => word.say(cx),
        About(word) => format!("{}: {one}", word.say(cx)).into(),
        Pair(word) => format!("{}: {one} → {two}", word.say(cx)).into(),
        Twice(word) => format!("{}: {one} ({two})", word.say(cx)).into(),
        Times(word) => format!("{} · {one}×", word.say(cx)).into(),
        Room(word) => format!("{} · {one} / {two}", word.say(cx)).into(),
        Lines(word) => fill(*word, &[("n", one)], cx),
        Counts(word, name) => counts(*word, name, one, two).into(),
        Counted => {
            let word = match one.starts_with("mc_color") {
                true => say::CODES,
                false => say::PLACEHOLDER,
            };
            counts(word, one, two, parts[2]).into()
        }
        Tokens(word) => {
            let known = tokens(source);
            let named =
                one.split(", ").map(
                    |found| match known.iter().find(|(token, _)| token == found) {
                        Some((_, literal)) => format!("{found} → {literal}"),
                        None => found.to_owned(),
                    },
                );
            let named = named.collect::<Vec<_>>().join(", ");
            format!("{} {named}", word.say(cx)).into()
        }
        Count(once, often) => {
            let known = tokens(source);
            let what = known
                .iter()
                .find(|(token, _)| token == one)
                .map_or(one, |(_, literal)| *literal);
            let word = if two == "1" { once } else { often };
            fill(*word, &[("what", what), ("n", two)], cx)
        }
    })
}

/// All that speaks against a line, each thing once; `fallback` where nothing of it is known.
pub fn reasons(
    messages: &[SharedString],
    source: &str,
    fallback: SharedString,
    cx: &App,
) -> Vec<SharedString> {
    // The engine's last word on placeholders repeats what a count of them already says, and a count what the writer of a
    // file has named.
    let specific = messages.iter().any(|message| {
        fits("placeholder {} dropped …", message).is_some()
            || fits("placeholder {} added or duplicated …", message).is_some()
    });
    let named: Vec<&str> = messages
        .iter()
        .filter_map(|message| {
            fits("markup {} dropped ({}x);…", message)
                .or_else(|| fits("markup {} added or duplicated ({}x);…", message))
        })
        .map(|parts| parts[0])
        .collect();
    let repeats = |message: &str| {
        let counted = fits("Placeholder count mismatch for {}: …", message).map(|parts| parts[0]);
        let name = match counted {
            None if message.starts_with("Color code count mismatch:") => Some("mc_color_section"),
            counted => counted,
        };
        let piece = name.and_then(|name| PIECES.iter().find(|(_, known)| *known == name));
        piece.is_some_and(|(piece, _)| {
            all(*piece, source)
                .into_iter()
                .any(|range| named.contains(&&source[range]))
        })
    };
    let mut lines: Vec<SharedString> = Vec::new();
    for text in messages {
        let again = specific
            && text.starts_with("Placeholder validation failed for original text: ")
            || !named.is_empty() && (repeats(text) || text.starts_with("Extra "));
        if again {
            continue;
        }
        if let Some(line) = message(text, source, cx).filter(|line| !lines.contains(line)) {
            lines.push(line)
        }
    }
    if lines.is_empty() {
        lines.push(fallback)
    }
    lines
}

/// What speaks against a change, what keeps it from being saved first.
pub fn against(change: &Change) -> Vec<SharedString> {
    let part = |blocks: bool| {
        change
            .issues
            .iter()
            .filter(move |(_, blocking)| *blocking == blocks)
            .map(|(message, _)| message.clone())
    };
    part(true).chain(part(false)).collect()
}

/// Why a line is not on its picture.
pub fn not_drawn(reason: &str, cx: &App) -> SharedString {
    let mut said: Vec<SharedString> = Vec::new();
    for part in reason
        .split("; ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let words = match part {
            "the letters of this text were not found in its picture" => {
                say::LETTERS_NOT_FOUND.say(cx)
            }
            "no font has the letters of this translation" => say::NO_FONT.say(cx),
            "a translation would be too small to be read in its place" => say::TOO_SMALL.say(cx),
            _ => match fits("the font {} could not be fetched: …", part) {
                Some(parts) => fill(say::FONT_MISSING, &[("font", parts[0])], cx),
                None => say::NOT_DRAWN.say(cx),
            },
        };
        if !said.contains(&words) {
            said.push(words)
        }
    }
    match said.is_empty() {
        true => say::NOT_DRAWN.say(cx),
        false => said.join(" · ").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<&str> {
        marks(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn codes_and_placeholders_are_found_as_the_engine_finds_them() {
        for (text, found) in [
            (
                "§aBring %1$s to {player}§r!",
                vec!["§a", "%1$s", "{player}", "§r"],
            ),
            ("50% off & more, 100%", vec![]),
            ("50%% off", vec!["%%"]),
            ("&6Gold &z", vec!["&6"]),
            ("a ${it.name} b", vec!["${it.name}"]),
            (
                "$(l:intro/start)The start$(/l) and $5/$10",
                vec!["$(l:intro/start)", "$(/l)", "/$"],
            ),
            ("a price: $5/$10", vec![]),
            ("<red>Hot</red> <3 < 5", vec!["<red>", "</red>"]),
            (
                "<hover text=\"a > b\" x='1'>x",
                vec!["<hover text=\"a > b\" x='1'>"],
            ),
            ("<br /> line\\nnext", vec!["<br />", "\\n"]),
            ("{} and {0}", vec!["{0}"]),
            ("한국어 {이름} 글", vec!["{이름}"]),
        ] {
            assert_eq!(pieces(text), found, "{text}");
        }
    }

    #[test]
    fn a_failed_line_shows_what_its_tokens_stand_for() {
        let row = |status, text: &str| Row {
            id: crate::data::review::RowId {
                file: "a".into(),
                key: "b".into(),
            },
            source: "§aOpen §cthe {door} with %s".into(),
            text: Some(text.to_owned().into()),
            status,
            messages: Vec::new(),
            revision: 0,
            reviewed: false,
            changed: false,
            corrected: None,
            drawn: false,
        };
        let text = "{{COLOR1}}{{VAR}} {{COLOR2}}열기 {{ARG}} {{BR}}";
        assert_eq!(
            shown(&row(RowStatus::Failed, text)).unwrap(),
            "§a{door} §c열기 %s {{BR}}"
        );
        assert_eq!(shown(&row(RowStatus::Passed, text)).unwrap(), text);
    }

    #[test]
    fn a_change_is_what_lies_between_what_stayed() {
        let cut = |before: &'static str, after: &'static str| {
            let (start, end) = changed(before, after);
            (
                &before[start..before.len() - end],
                &after[start..after.len() - end],
            )
        };
        assert_eq!(cut("유물 검 #1", "유물 칼날 #1"), ("검", "칼날"));
        assert_eq!(cut("같다", "같다"), ("", ""));
        assert_eq!(cut("aa", "aaa"), ("", "a"));
        assert_eq!(cut("", "새 글"), ("", "새 글"));
    }

    #[test]
    fn a_line_stays_for_the_first_reason_that_is_known() {
        for (messages, why) in [
            (
                &[
                    "what is this",
                    "text breaks the line; it must stay on one line",
                ][..],
                Reason::Lines,
            ),
            (
                &["Model quota exhausted: later", "translation is empty"],
                Reason::Limit,
            ),
            (
                &["Glossary term mismatch: source has 'a' but translation doesn't contain 'b'"],
                Reason::Name,
            ),
            (
                &["placeholder {{ARG}} dropped (2x); keep it"],
                Reason::Marks,
            ),
            (&["what is this"], Reason::Other),
            (&[], Reason::Other),
        ] {
            assert_eq!(reason(messages.iter().copied()), why, "{messages:?}");
        }
    }

    #[test]
    fn a_text_is_read_without_its_colours_and_with_all_else() {
        assert_eq!(
            plain("§6§l신록의 씨앗§r 6: %s이 남긴 § 문<br>"),
            "신록의 씨앗 6: %s이 남긴 § 문<br>"
        );
        assert_eq!(plain("강화 드릴 8"), "강화 드릴 8");
    }

    #[test]
    fn a_pattern_gives_back_what_it_leaves_open() {
        assert_eq!(
            fits("Left untranslated: '{}'", "Left untranslated: 'it's'"),
            Some(vec!["it's"])
        );
        assert_eq!(
            fits(
                "placeholder {} dropped ({}x);…",
                "placeholder {{ARG}} dropped (2x); keep it"
            ),
            Some(vec!["{{ARG}}", "2"])
        );
        assert_eq!(fits("exactly this", "exactly this and more"), None);
        assert_eq!(fits("this…", "this and more"), Some(vec![]));
        assert_eq!(fits("{}: gone", "a: b: gone"), Some(vec!["a: b"]));
    }
}
