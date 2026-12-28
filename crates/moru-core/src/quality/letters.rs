//! Letters and words that a translation should not have: those of the source,
//! or of a third language.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::{Flaw, FlawKind};
use crate::glossary::LangPair;
use crate::placeholder::plain;
use crate::script::{self, SIMPLIFIED, Script, TRADITIONAL};

/// Simplified characters no Japanese text has either.
const NOT_JAPANESE: &str = "们这说时过发对为东车门见长马鸟鱼龙风飞书买卖读语话请谁调谈论记计许设试该详误谢让认识讲经给还进远运选边达级红绿纸线组织终结绝统维缩总绕动务劳势励战戏观欢权难";

/// Words of the source language that any language of the game keeps.
pub(super) const KEPT: [&str; 26] = [
    "mods",
    "modpack",
    "modpacks",
    "datapack",
    "tick",
    "ticks",
    "config",
    "http",
    "https",
    "json",
    "toml",
    "minecraft",
    "forge",
    "fabric",
    "neoforge",
    "quilt",
    "discord",
    "github",
    "patreon",
    "jade",
    "true",
    "false",
    "null",
    "shift",
    "ctrl",
    "boss",
];

/// What stands for itself: `'random'`, `/create overlay reset`, `%player%`.
static LITERAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"'[^'\n]+'|"[^"\n]+"|`[^`\n]+`|/[a-z][\w-]*(?: [a-z][\w-]*)*|%\w+%"#)
        .expect("quoted literal pattern compiles")
});

/// The scripts a language is written in. Latin is everybody's.
#[derive(Clone, Copy)]
struct Own(Option<&'static [&'static str]>);

impl Own {
    fn of(locale: &str) -> Self {
        Own(script::names(&locale.to_ascii_lowercase()))
    }

    /// Of a language nobody knows, any script may be its own.
    fn has(self, script: Script) -> bool {
        self.0.is_none_or(|names| script.is_of(names))
    }
}

/// Letters in a row that belong to one script.
struct Run<'t> {
    script: Script,
    letters: &'t str,
    /// Whether a letter of the language stands right beside them.
    in_word: bool,
}

/// The runs of `text` that a language with the scripts `own` has no use for.
/// A Greek letter alone is a sign, `μ` or `Ω`, and Chinese characters in
/// brackets tell which word a Korean one is, `주신(主神)`.
fn runs(text: &str, own: Own) -> impl Iterator<Item = Run<'_>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let rest = &text[at..];
            let mut letters = rest.char_indices();
            let (start, script) =
                letters.find_map(|(start, c)| Some((start, Script::of_char(c)?)))?;
            let run = &rest[start..];
            let end = run.find(|c| Script::of_char(c) != Some(script));
            let letters = &run[..end.unwrap_or(run.len())];
            let place = at + start..at + start + letters.len();
            at = place.end;
            if own.has(script) {
                continue;
            }
            let before = text[..place.start].chars().next_back();
            let after = text[place.end..].chars().next();
            let is_ours = |c: Option<char>| {
                let script = c.and_then(Script::of_char);
                script.is_some_and(|script| own.has(script))
            };
            let is_sign = script == Script::Greek && letters.chars().nth(1).is_none();
            if is_sign && !is_ours(before) || script == Script::Han && explains(text, &place, own) {
                continue;
            }
            return Some(Run {
                script,
                letters,
                in_word: is_ours(before) || is_ours(after),
            });
        }
    })
}

/// Whether the characters at `at` stand in brackets of their own behind a
/// Korean word.
fn explains(text: &str, at: &Range<usize>, own: Own) -> bool {
    const BRACKETS: [char; 4] = ['(', ')', '（', '）'];
    let open = text[..at.start].rfind(BRACKETS);
    let close = text[at.end..].find(BRACKETS);
    let (Some(open), Some(close)) = (open, close) else {
        return false;
    };
    let inside = text[open..at.end + close].strip_prefix(['(', '（']);
    own.has(Script::Hangul)
        && text[at.end + close..].starts_with([')', '）'])
        && inside.is_some_and(|inside| {
            let mut scripts = inside.chars().filter_map(Script::of_char);
            scripts.all(|script| script == Script::Han)
        })
}

/// Letters no reader of the translation can read: `사일ენტ` for `Silent`.
/// Their script is neither the language's own nor in the source, and a model
/// that slips into it has lost the word.
pub fn strange(pair: &LangPair, source: &str, translated: &str) -> Option<Flaw> {
    if translated.is_ascii() {
        return None;
    }
    let own = Own::of(&pair.target);
    // Nearly every line has none, whatever its codes are.
    runs(translated, own).next()?;
    let (seen, shown) = (plain(source), plain(translated));
    let given = |script: Script| seen.chars().any(|c| Script::of_char(c) == Some(script));
    let run = runs(&shown, own).find(|run| !given(run.script))?;
    Some(Flaw {
        kind: FlawKind::Script,
        about: run.letters.to_owned(),
    })
}

/// Whether a name has letters of another language in it, `ナ` in a Korean
/// one. A line may show a letter alone, a name has no use for one. What is
/// all as in the source keeps its letters.
pub fn is_mixed(pair: &LangPair, source: &str, name: &str) -> bool {
    let (own, given) = (Own::of(&pair.target), Own::of(&pair.source));
    let strange = |c: char| {
        Script::of_char(c)
            .is_some_and(|script| !own.has(script) && (given.has(script) || !source.contains(c)))
    };
    name != source
        && (name.chars().any(strange) || wrong_characters(&pair.target, source, name).is_some())
}

pub(super) fn foreign(pair: &LangPair, source: &str, translated: &str, flaws: &mut Vec<Flaw>) {
    let own = Own::of(&pair.target);
    let given = Script::of(&pair.source);
    for run in runs(translated, own) {
        // One letter alone may be a sign; in a word it is a slip.
        if run.letters.chars().nth(1).is_none() && !run.in_word {
            continue;
        }
        let kind = if Some(run.script) == given {
            FlawKind::Untranslated
        } else if source.contains(run.letters) {
            continue;
        } else {
            FlawKind::Script
        };
        flaws.push(Flaw {
            kind,
            about: run.letters.to_owned(),
        });
    }
    if let Some(about) = wrong_characters(&pair.target, source, translated) {
        flaws.push(Flaw {
            kind: FlawKind::Script,
            about,
        });
    }
    // Between two languages in Latin letters a word tells nothing, and a row
    // without a letter of its language is another matter than a word in it.
    let translated_at_all = translated
        .chars()
        .filter_map(Script::of_char)
        .any(|script| own.has(script));
    if translated_at_all && given.is_none() {
        let left = left_words(source, translated);
        if !left.is_empty() {
            flaws.push(Flaw {
                kind: FlawKind::Untranslated,
                about: left,
            });
        }
    }
}

/// Characters of the other way to write Chinese, at least two different ones
/// unless Japanese has none of them at all.
fn wrong_characters(locale: &str, source: &str, translated: &str) -> Option<String> {
    let (wrong, least) = match locale {
        "zh_cn" => (TRADITIONAL, 2),
        "zh_tw" | "zh_hk" => (SIMPLIFIED, 2),
        "ja_jp" => (NOT_JAPANESE, 1),
        _ => return None,
    };
    let found: HashSet<char> = translated
        .chars()
        .filter(|c| wrong.contains(*c) && !source.contains(*c))
        .collect();
    (found.len() >= least).then(|| {
        translated
            .chars()
            .filter(|c| found.contains(c))
            .take(8)
            .collect()
    })
}

/// Lower-case words of the source still in the translation, the longest run
/// of them. Names have capitals, and IDs and addresses other marks.
fn left_words(source: &str, translated: &str) -> String {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| c.is_whitespace() || (!c.is_ascii() && c.is_alphabetic()))
            .map(|word| word.trim_matches(|c: char| c.is_ascii_punctuation() || !c.is_ascii()))
            .map(str::to_owned)
            .collect()
    };
    let translated = LITERAL_RE.replace_all(translated, "\n");
    let theirs: HashSet<String> = words(source).into_iter().collect();
    let is_left = |word: &str| {
        word.len() >= 4
            && word.bytes().all(|byte| byte.is_ascii_lowercase())
            && !KEPT.contains(&word)
            && theirs.contains(word)
    };
    let mut longest: Vec<String> = Vec::new();
    let mut run: Vec<String> = Vec::new();
    for word in words(&translated) {
        if is_left(&word) {
            run.push(word);
            if run.len() > longest.len() {
                longest.clone_from(&run);
            }
        } else {
            run.clear();
        }
    }
    longest.join(" ")
}
