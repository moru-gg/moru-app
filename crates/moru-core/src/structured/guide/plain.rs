//! Pages that are no Markdown: lines of text, and XML.

use std::borrow::Cow;
use std::fmt::Write;
use std::iter;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::{Kind, Slot, Style, guarded, push_prose, readable};
use crate::placeholder;
use crate::structured::inline;

/// What a mod makes something of: `<np>`, `[item name=data_pad]`, `[i]`,
/// `$itemName`. A link of Immersive Engineering, `<link;page;words;place>`,
/// has words in it, and so has one as in Markdown.
static MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"<link;(?P<page>[^;<>]+);(?P<label>[^;<>]+)(?P<place>;[^;<>]*)?>|<[^<>\s][^<>\n]*>",
        r"|\[(?P<words>[^\[\]\n]+)\](?P<to>\([^()\s]+\))",
        r"|\[[a-z]+(?: [a-z]+=[^\]\s]+)+ ?\]|\[/?(?P<name>[a-z]+)(?:=[^\]\s]+)?\]",
        r"|\$[A-Za-z]\w*|\{[^{}\n]+\}",
    ))
    .expect("mark pattern")
});
/// What is no text in XML. Comments can have tags in them.
static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<!--.*?-->|<!\[CDATA\[.*?\]\]>|<[^>]*>").expect("XML pattern")
});
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&(?:#(\d+)|#x([0-9a-fA-F]+)|(\w+));").expect("entity pattern"));
/// Colours and styles in a row: `§3§l`.
static STYLES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(?i)(?:§[0-9a-fk-or])+").expect("style pattern"));

struct Mark {
    range: Range<usize>,
    /// The words of a link, and where it leads.
    link: Option<(Range<usize>, String)>,
}

fn marks(text: &str) -> Vec<Mark> {
    MARK.captures_iter(text)
        .filter(|found| {
            // `[i]` is one only where `[/i]` is too.
            let name = found.name("name").map(|name| name.as_str());
            name.is_none_or(|name| text.contains(&format!("[/{name}]")))
        })
        .map(|found| {
            let part = |name| found.name(name).map_or("", |part| part.as_str());
            let words = found.name("label").or_else(|| found.name("words"));
            Mark {
                range: found.get(0).expect("a match has a whole").range(),
                link: words.map(|words| {
                    let target = format!("{}{}{}", part("page"), part("place"), part("to"));
                    (words.range(), target)
                }),
            }
        })
        .collect()
}

/// The text in `range` with its marks as tags, which a translator moves.
fn protected(text: &str, range: Range<usize>, marks: &[Mark]) -> String {
    let mut out = String::with_capacity(range.len());
    let mut last = range.start;
    let inside = |mark: &&Mark| range.start <= mark.range.start && mark.range.end <= range.end;
    for mark in marks.iter().filter(inside) {
        out.push_str(&text[last..mark.range.start]);
        match &mark.link {
            Some((words, target)) => {
                out.push_str(&inline::link_open(target));
                out.push_str(&text[words.clone()]);
                out.push_str(inline::LINK_CLOSE);
            }
            None => out.push_str(&guarded(&text[mark.range.clone()])),
        }
        last = mark.range.end;
    }
    out.push_str(&text[last..range.end]);
    out
}

/// `range` without the spaces and marks around its words, which stay where
/// they are.
fn words(text: &str, mut range: Range<usize>, marks: &[Mark]) -> Range<usize> {
    loop {
        let inside = &text[range.clone()];
        range.start += inside.len() - inside.trim_start().len();
        range.end = range.start + text[range.clone()].trim_end().len();
        let around = marks.iter().find(|mark| {
            mark.link.is_none()
                && !range.is_empty()
                && (mark.range.start == range.start || mark.range.end == range.end)
        });
        match around {
            Some(mark) if mark.range.start == range.start => range.start = mark.range.end,
            Some(mark) => range.end = mark.range.start,
            None => return range,
        }
    }
}

fn slot(key: String, range: Range<usize>, source: String, kind: Kind) -> Slot {
    Slot {
        key,
        range,
        source,
        kind,
        style: Style::Plain,
    }
}

/// `text.3.0` is the first line of the third paragraph. Whoever had to break
/// their lines to fit a page did so within sentences: there the lines that
/// follow each other are one paragraph, translated as one and cut again. In any
/// other file each line is one.
pub(in crate::structured) fn lines(text: &str) -> Vec<Slot> {
    let marks = marks(text);
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let read: Vec<(usize, Range<usize>, String)> = super::lines(text, start)
        .into_iter()
        .enumerate()
        .filter_map(|(at, line)| {
            let range = words(text, line, &marks);
            let source = protected(text, range.clone(), &marks);
            readable(&source).then_some((at, range, source))
        })
        .collect();
    let (mut breaks, mut going_on) = (0, 0);
    for pair in read.windows(2).filter(|pair| pair[0].0 + 1 == pair[1].0) {
        breaks += 1;
        let next = placeholder::visible_text(&pair[1].2);
        let first = next.chars().find(|c| c.is_alphabetic());
        going_on += usize::from(first.is_some_and(char::is_lowercase));
    }
    let is_broken = going_on * 4 > breaks;
    let (mut paragraph, mut line, mut before) = (0, 0, None);
    read.into_iter()
        .map(|(at, range, source)| {
            if is_broken && before.is_some_and(|before| before + 1 == at) {
                line += 1;
            } else {
                paragraph += 1;
                line = 0;
            }
            before = Some(at);
            slot(
                format!("text.{paragraph}.{line}"),
                range,
                source,
                Kind::Line,
            )
        })
        .collect()
}

/// What stands between the tags of an XML page. Breaks and spaces in a row are
/// one space there.
pub(super) fn nodes(text: &str) -> Vec<Slot> {
    let mut slots = Vec::new();
    let mut last = 0;
    let ends = MARKUP.find_iter(text).map(|tag| tag.range());
    for tag in ends.chain(iter::once(text.len()..text.len())) {
        let range = words(text, last..tag.start, &[]);
        last = tag.end;
        let words: Vec<&str> = text[range.clone()].split_whitespace().collect();
        let words = unescaped(&words.join(" ")).into_owned();
        let source = protected(&words, 0..words.len(), &marks(&words));
        if readable(&source) {
            let key = format!("text.{}", slots.len() + 1);
            slots.push(slot(key, range, source, Kind::Node));
        }
    }
    slots
}

fn unescaped(text: &str) -> Cow<'_, str> {
    ENTITY.replace_all(text, |found: &regex::Captures<'_>| {
        let number = |at: usize, base| {
            let digits = found.get(at)?.as_str();
            char::from_u32(u32::from_str_radix(digits, base).ok()?)
        };
        let named = match found.get(3).map(|name| name.as_str()) {
            Some("lt") => Some('<'),
            Some("gt") => Some('>'),
            Some("amp") => Some('&'),
            Some("quot") => Some('"'),
            Some("apos") => Some('\''),
            _ => None,
        };
        named
            .or_else(|| number(1, 10))
            .or_else(|| number(2, 16))
            .map_or_else(|| found[0].to_owned(), String::from)
    })
}

/// `Find §e==§0red§e==` ends in its colour, and what comes behind that in
/// another language would have it too.
pub(crate) fn ended<'t>(source: &str, translated: &'t str) -> Cow<'t, str> {
    let last = |text: &str| STYLES.find_iter(text).last().map(|styles| styles.range());
    let ended = || {
        let plain = &source[..STYLES.find(source)?.start()];
        let styles = last(source)?;
        let coloured = source[styles.end..].trim();
        let rest = translated[last(translated)?.end..].strip_prefix(coloured)?;
        let is_open = !coloured.is_empty() && !source[styles].ends_with(['r', 'R']);
        let in_word = |c: char| c.is_ascii_alphanumeric();
        let is_cut = coloured.ends_with(in_word) && rest.starts_with(in_word);
        let has_letter = |text: &str| text.contains(char::is_alphabetic);
        let before = &translated[..translated.len() - rest.len()];
        (is_open && !is_cut && has_letter(plain) && has_letter(rest))
            .then(|| format!("{before}§r{rest}"))
    };
    ended().map_or(Cow::Borrowed(translated), Cow::Owned)
}

/// A translated line as its page has it.
pub(super) fn written(translated: &str) -> String {
    inline::restore(
        translated,
        |out, prose| push_prose(out, prose, false),
        |out, words, target| {
            if target.starts_with('(') {
                let _ = write!(out, "[{words}]{target}");
                return;
            }
            let (page, place) = target
                .find(';')
                .map_or((target, ""), |at| target.split_at(at));
            // A `;` would end the words.
            let _ = write!(out, "<link;{page};{}{place}>", words.replace(';', ","));
        },
    )
}

pub(super) fn written_node(translated: &str) -> String {
    let text = written(translated);
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}
