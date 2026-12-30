//! Bold and italics that close. In Markdown a mark can close behind a letter,
//! or behind a sign that a space or another sign follows. In languages that
//! write on without a space it often stands behind a sign and before a letter,
//! and the reader sees the stars: `**use (default: right click)**을`.
//!
//! The marks move and the words stay as they are, but for a space beside a
//! key or a picture of a language that has none.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::script::Script;

/// What is read as one thing: an escaped sign, code, a tag, a value, and where
/// a link leads. Links and code of guide pages are tags here
/// ([`super::inline`]); a book of a language file has them in Markdown.
static UNIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\[!-/:-@\[-`{-~]|`+[^`]+`+|<[^<>]*>|\{[^{}]*\}|\]\((?:[^()\s]|\([^()]*\))*\)")
        .expect("unit pattern")
});
/// A link with nothing beside it, and its words.
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?:<md-link to="[^"]*">([^<>]+)</md-link>|\[([^\[\]]+)\]\((?:[^()\s]|\([^()]*\))*\))$"#,
    )
    .expect("link pattern")
});
static SIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{P}\p{S}]").expect("sign pattern"));
static PUNCTUATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\p{P}").expect("punctuation pattern"));

/// Signs around words, by their two ends.
const AROUND: [(char, char); 13] = [
    ('(', ')'),
    ('（', '）'),
    ('[', ']'),
    ('【', '】'),
    ('"', '"'),
    ('\'', '\''),
    ('“', '”'),
    ('‘', '’'),
    ('「', '」'),
    ('『', '』'),
    ('《', '》'),
    ('〈', '〉'),
    ('«', '»'),
];
/// Those that put something aside.
const ASIDE: usize = 4;
/// More signs than this in front of one mark are nobody's words.
const MAX_STEPS: usize = 64;

/// `text` with its bold and italics where Markdown closes them; `None` when
/// they are.
pub(super) fn closed(text: &str) -> Option<String> {
    if !text.contains(['*', '_']) {
        return None;
    }
    let mended: Vec<Option<String>> = text.split('\n').map(closed_line).collect();
    mended.iter().any(Option::is_some).then(|| {
        let lines = mended.iter().zip(text.split('\n'));
        let lines: Vec<&str> = lines
            .map(|(mended, line)| mended.as_deref().unwrap_or(line))
            .collect();
        lines.join("\n")
    })
}

/// `None` for a line that is right as it is, or that nobody can make out.
fn closed_line(line: &str) -> Option<String> {
    let mut mended = step(line)?;
    for _ in 0..MAX_STEPS {
        match step(&mended) {
            Some(next) => mended = next,
            None => return Some(mended),
        }
    }
    None
}

/// The first pair that doesn't open or close, one move nearer to doing so.
fn step(line: &str) -> Option<String> {
    let units: Vec<Range<usize>> = UNIT.find_iter(line).map(|unit| unit.range()).collect();
    pairs(line, &units)
        .into_iter()
        .find_map(|pair| pair.mended(line, &units))
}

/// Two marks and what they stand around.
struct Pair {
    open: Range<usize>,
    close: Range<usize>,
}

/// The marks of `line` that belong together: of each kind the first and the
/// second, the third and the fourth. A kind that doesn't come out even, or has
/// a space where words should be, is something else.
fn pairs(line: &str, units: &[Range<usize>]) -> Vec<Pair> {
    let mut kinds: Vec<(&str, Vec<Range<usize>>)> = Vec::new();
    let mut at = 0;
    while let Some(found) = line[at..].find(['*', '_']) {
        let start = at + found;
        if let Some(unit) = units.iter().find(|unit| unit.contains(&start)) {
            at = unit.end;
            continue;
        }
        let sign = line.as_bytes()[start];
        let length = line[start..].bytes().take_while(|&b| b == sign).count();
        at = start + length;
        let (before, after) = beside(line, &(start..at));
        let is_word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        if length > 3
            || is_blank(before) && is_blank(after)
            // `iron_ingot`
            || sign == b'_' && is_word(before) && is_word(after)
        {
            continue;
        }
        let kind = &line[start..at];
        let known = kinds.iter().position(|(known, _)| *known == kind);
        let known = known.unwrap_or_else(|| {
            kinds.push((kind, Vec::new()));
            kinds.len() - 1
        });
        kinds[known].1.push(start..at);
    }
    let mut pairs = Vec::new();
    for (kind, places) in kinds {
        let (two, rest) = places.as_chunks::<2>();
        let holds = |[open, close]: &[Range<usize>; 2]| {
            let words = &line[open.end..close.start];
            let in_word = beside(line, open).0.is_some_and(char::is_alphanumeric);
            !words.is_empty()
                && !words.starts_with(char::is_whitespace)
                && !words.ends_with(char::is_whitespace)
                && !(in_word && kind.starts_with('_'))
        };
        if rest.is_empty() && two.iter().all(holds) {
            pairs.extend(two.iter().map(|[open, close]| Pair {
                open: open.clone(),
                close: close.clone(),
            }));
        }
    }
    pairs.sort_by_key(|pair| pair.open.start);
    pairs
}

impl Pair {
    /// `None` when it opens and closes as it stands.
    fn mended(&self, line: &str, units: &[Range<usize>]) -> Option<String> {
        let mark = &line[self.open.clone()];
        let words = &line[self.open.end..self.close.start];
        let (first, last) = (words.chars().next()?, words.chars().next_back()?);
        let before = beside(line, &self.open).0;
        let after = beside(line, &self.close).1;
        let ends = |c: Option<char>| is_blank(c) || c.is_some_and(is_punctuation);
        let opens = !is_sign(first) || ends(before);
        let closes = !is_sign(last) || ends(after);
        // An underscore inside a word is part of it.
        let in_word = mark.starts_with('_') && !(ends(before) && ends(after));
        if opens && closes && !in_word {
            return None;
        }
        let stars = "*".repeat(mark.len());
        let mark = if in_word { stars.as_str() } else { mark };
        let put = |head: &str, words: &str, tail: &str| {
            let (start, end) = (&line[..self.open.start], &line[self.close.end..]);
            Some([start, head, mark, words, mark, tail, end].concat())
        };
        if opens && closes {
            return put("", words, "");
        }
        if let Some(inside) = inside(words) {
            return put(
                &words[..inside.start],
                &words[inside.clone()],
                &words[inside.end..],
            );
        }
        let unit = |at: usize| units.iter().any(|unit| unit.contains(&at));
        if !closes {
            let is_unit = unit(self.close.start - 1);
            if !is_unit && let Some(at) = aside(words, last, Side::End) {
                let kept = words[..at].trim_end();
                return put("", kept, &words[kept.len()..]);
            }
            let rest = &line[self.close.end..];
            let word = rest.find(|c: char| !c.is_alphanumeric());
            let (word, rest) = rest.split_at(word.unwrap_or(rest.len()));
            if after.is_some_and(is_spaced) && !rest.starts_with(['*', '_']) {
                let start = &line[..self.open.start];
                return Some([start, mark, words, word, mark, rest].concat());
            }
            return match is_unit {
                true => put("", words, " "),
                false => {
                    let kept = words.len() - last.len_utf8();
                    put("", &words[..kept], &words[kept..])
                }
            };
        }
        let is_unit = unit(self.open.end);
        if !is_unit && let Some(at) = aside(words, first, Side::Start) {
            let kept = words[at..].trim_start();
            return put(&words[..words.len() - kept.len()], kept, "");
        }
        match is_unit {
            true => put(" ", words, ""),
            false => {
                let (sign, kept) = words.split_at(first.len_utf8());
                put(sign, kept, "")
            }
        }
    }
}

/// What stands right in front of `at` and behind it.
fn beside(line: &str, at: &Range<usize>) -> (Option<char>, Option<char>) {
    (
        line[..at.start].chars().next_back(),
        line[at.end..].chars().next(),
    )
}

/// The words of a link that is all of `text`, or what is between the brackets
/// or quotes around all of it.
fn inside(text: &str) -> Option<Range<usize>> {
    if let Some(link) = LINK.captures(text) {
        return link.get(1).or(link.get(2)).map(|words| words.range());
    }
    let (first, last) = (text.chars().next()?, text.chars().next_back()?);
    let inside = first.len_utf8()..text.len().checked_sub(last.len_utf8())?;
    let words = text.get(inside.clone())?;
    let fits = AROUND.contains(&(first, last))
        && !words.contains([first, last])
        && words.contains(char::is_alphanumeric)
        && !words.starts_with(char::is_whitespace)
        && !words.ends_with(char::is_whitespace);
    fits.then_some(inside)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Start,
    End,
}

/// Where the other words of `text` begin or end when `sign` at that side of it
/// belongs to brackets: before `(default: …)` or behind it.
fn aside(text: &str, sign: char, side: Side) -> Option<usize> {
    let (open, close) = *AROUND[..ASIDE].iter().find(|(open, close)| match side {
        Side::Start => sign == *open,
        Side::End => sign == *close,
    })?;
    let mut depth = 0i32;
    let count = |c: char, depth: &mut i32| {
        *depth += i32::from(c == open) - i32::from(c == close);
        *depth == 0
    };
    let at = match side {
        Side::End => {
            let mut from_end = text.char_indices().rev();
            from_end.find(|(_, c)| count(*c, &mut depth))?.0
        }
        Side::Start => {
            let mut from_start = text.char_indices();
            from_start.find(|(_, c)| count(*c, &mut depth))?.0 + close.len_utf8()
        }
    };
    let others = match side {
        Side::End => &text[..at],
        Side::Start => &text[at..],
    };
    others.contains(char::is_alphanumeric).then_some(at)
}

fn is_blank(c: Option<char>) -> bool {
    c.is_none_or(char::is_whitespace)
}

fn is_sign(c: char) -> bool {
    match c.is_ascii() {
        true => c.is_ascii_punctuation(),
        false => !c.is_alphanumeric() && SIGN.is_match(c.encode_utf8(&mut [0; 4])),
    }
}

/// Signs that every reader of Markdown takes for punctuation. Some take only
/// these.
fn is_punctuation(c: char) -> bool {
    match c.is_ascii() {
        true => c.is_ascii_punctuation(),
        false => !c.is_alphanumeric() && PUNCTUATION.is_match(c.encode_utf8(&mut [0; 4])),
    }
}

/// Whether `c` is of a language that puts spaces between its words, so that
/// what follows a word up to the next one is its ending.
fn is_spaced(c: char) -> bool {
    use Script::{Han, Kana, Lao, Other, Thai};
    !matches!(Script::of_char(c), Some(Han | Kana | Lao | Other | Thai))
}

#[cfg(test)]
mod tests;
