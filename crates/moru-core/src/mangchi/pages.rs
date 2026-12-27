//! Guide books: text in files of their own, one for each page and language.
//! All paths here begin with the namespace.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::parsers::json;

/// Folders of a namespace with nothing but pages in them.
const FOLDERS: [&str; 5] = ["patchouli_books", "ae2guide", "guides", "book", "books"];
const LONGEST: usize = 255;
/// What pages of a mod's own kind end with. Whoever knows none of those finds
/// them by the language in the path.
const OWN_KIND: [&str; 3] = [".md", ".txt", ".xml"];
static IN_A_LANGUAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[/_.-][a-z]{2,3}_[a-z0-9]{2,8}(?:_\d+)?[/.]").expect("the pattern compiles")
});

fn pattern(pattern: &str) -> Regex {
    let whole = pattern.replace("LANGUAGE", "[a-z]{2,3}_[a-z0-9]{2,8}");
    Regex::new(&format!("^(?:{whole})$")).expect("the pattern compiles")
}

/// English is a language beside the others in Patchouli's books.
static BESIDE: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        pattern(r"([a-z0-9_.-]+/patchouli_books/[^/]+/)(LANGUAGE)(/.+\.json)"),
        pattern(r"([a-z0-9_.-]+/books?/(?:.+/)?)(LANGUAGE)(/.+\.json)"),
    ]
});
/// A language file where the game has none, which the mod reads itself: the
/// journal of Blue Skies.
static ALONE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"([a-z0-9_.-]+/(?:.+/)?)(LANGUAGE)(\.json)"));
/// In GuideME's it is what is there without one.
static BELOW: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        pattern(r"([a-z0-9_.-]+/[a-z0-9_.-]+/)_(LANGUAGE)/(.+\.md)"),
        pattern(r"([a-z0-9_.-]+/guides/[^/]+/[^/]+/)_(LANGUAGE)/(.+\.md)"),
    ]
});
/// Oracle Index has English there without a language too, and the others below
/// `translated`, or `.translated` in a book without `content` and `docs`.
static ORACLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(oracle_index/books/[^/]+/)\.?translated/(LANGUAGE)/(.+\.mdx|(?:.+/)?_meta\.json)")
});
static ORACLE_TITLES: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"oracle_index/books/[^/]+/(.*/)?_meta\.json"));
static PART: LazyLock<Regex> = LazyLock::new(|| pattern(r"[a-z0-9_.-]+"));

/// The folder, the language and the page of a path in a book that has a
/// language beside the others.
fn beside(path: &str) -> Option<[&str; 3]> {
    let found = BESIDE.iter().find_map(|place| parts(place, path));
    let Some(found) = found else {
        return alone(path);
    };
    // A template says nothing itself: it has the names of what a page fills
    // in, and with those translated all pages it is for come out wrong.
    (!(found[0].contains("/patchouli_books/") && found[2].starts_with("/templates/")))
        .then_some(found)
}

fn alone(path: &str) -> Option<[&str; 3]> {
    // The game has its own in `lang`, also in a pack inside of the mod.
    let is_games =
        |folder: &str| folder.split('/').nth(1) == Some("lang") || folder.contains("/assets/");
    parts(&ALONE, path).filter(|[folder, ..]| !is_games(folder))
}

fn parts<'p>(place: &Regex, path: &'p str) -> Option<[&'p str; 3]> {
    Some(place.captures(path)?.extract().1)
}

/// Whether the file `path` may be a page. A guide of GuideME can be in a folder
/// of any name, so there all Markdown may be.
pub(super) fn may_be(folder: &str, path: &str, language: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let named = name.strip_suffix(".json");
    FOLDERS.contains(&folder)
        || path.ends_with(".md")
        || is_own_kind(path) && IN_A_LANGUAGE.is_match(path)
        || named.is_some_and(|name| name == "en_us" || name == language)
}

/// Whether `path` is a language file that the mod reads itself.
pub(super) fn is_own_language(path: &str) -> bool {
    alone(path).is_some()
}

fn is_own_kind(path: &str) -> bool {
    OWN_KIND.iter().any(|ending| path.ends_with(ending))
}

/// Whether `path` is a page in English, and in JSON.
pub(super) fn is_english(path: &str) -> bool {
    match beside(path) {
        Some([_, language, _]) => language == "en_us",
        None => ORACLE_TITLES.is_match(path) && !ORACLE.is_match(path),
    }
}

/// The English page that `path` is a translation of. `None` when it is not a
/// page in `language`, or when it leads out of its folder.
pub(super) fn original(path: &str, language: &str) -> Option<String> {
    let is_part = |part: &str| PART.is_match(part) && part.bytes().any(|byte| byte != b'.');
    if path.len() > LONGEST || !path.split('/').all(is_part) {
        return None;
    }
    if let Some([book, found, page]) = parts(&ORACLE, path) {
        return (found == language).then(|| format!("{book}{page}"));
    }
    if let Some([folder, found, page]) = beside(path) {
        return (found == language).then(|| format!("{folder}en_us{page}"));
    }
    if let Some([folder, found, page]) = BELOW.iter().find_map(|place| parts(place, path)) {
        return (found == language).then(|| format!("{folder}{page}"));
    }
    is_own_kind(path)
        .then(|| of_own_kind(path, language))
        .flatten()
}

/// The page in English where a mod has a folder for each language,
/// `manual/ko_kr/drill.txt` or `bestiary/ko_kr_0/drill.txt`, or a name,
/// `text/drill_ko_kr.txt`. In Lavender's books English has no folder.
fn of_own_kind(path: &str, language: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    if let [_, "lavender", "entries" | "categories", rest @ ..] = &parts[..] {
        let is_page = rest.len() > 2 && rest[1] == language;
        return is_page.then(|| [&parts[..4], &parts[5..]].concat().join("/"));
    }
    let last = parts.len() - 1;
    (2..=last).find_map(|at| {
        let english = if at == last {
            of_name(parts[at], language)?
        } else {
            of_folder(parts[at], language)?
        };
        let english = [english.as_str()];
        Some(
            [&parts[..at], &english, &parts[at + 1..]]
                .concat()
                .join("/"),
        )
    })
}

fn of_folder(name: &str, language: &str) -> Option<String> {
    let number = name.strip_prefix(language)?;
    let digits = number.strip_prefix('_').unwrap_or("0");
    let is_one = (number.is_empty() || number.starts_with('_'))
        && !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_one.then(|| format!("en_us{number}"))
}

fn of_name(file: &str, language: &str) -> Option<String> {
    let (name, _) = file.rsplit_once('.')?;
    let before = name.strip_suffix(language)?;
    let is_apart = before.is_empty() || before.ends_with(['_', '-', '.']);
    is_apart.then(|| format!("{before}en_us{}", &file[name.len()..]))
}

/// The installed page with what a translation says in it. That one may be for
/// another version of the mod, where an item, a chapter or a boss goes by
/// another name, and with one name that the game doesn't know Patchouli shows
/// nothing of the whole book. `None` when `said` is no page.
pub(super) fn fitted(english: &str, said: &str) -> Option<String> {
    let translation = json::read_as_game(said).ok()?;
    let Ok(page) = json::read_as_game(english) else {
        return Some(said.to_owned());
    };
    let fitted = fit(&page, &translation);
    Some(if fitted == translation {
        said.to_owned()
    } else {
        fitted.to_string()
    })
}

fn fit(english: &Value, said: &Value) -> Value {
    match (english, said) {
        (Value::Object(english), Value::Object(said)) => {
            let fields = english.iter().map(|(name, value)| {
                let fitted = said.get(name).map(|said| fit(value, said));
                (name.clone(), fitted.unwrap_or_else(|| value.clone()))
            });
            Value::Object(fields.collect())
        }
        (Value::Array(english), Value::Array(said)) if english.len() == said.len() => {
            let fitted = english.iter().zip(said).map(|(one, other)| fit(one, other));
            Value::Array(fitted.collect())
        }
        // One more or one less, and nobody can tell which it is. As a whole
        // they do if they name nothing new.
        (Value::Array(_), Value::Array(_)) if names(english).is_superset(&names(said)) => {
            said.clone()
        }
        (Value::String(text), Value::String(_)) if !is_name(text) => said.clone(),
        _ => english.clone(),
    }
}

/// The mod's own page, `theirs`, with what it has left in English or does not
/// say at all from `ours`, which fits `english`. `None` when there is nothing
/// to add.
pub(super) fn completed(
    theirs: &str,
    english: &str,
    ours: &str,
    is_translated: impl Fn(&str) -> bool,
) -> Option<String> {
    let read = |page| json::read_as_game(page).ok();
    let mut page = read(theirs)?;
    let (english, ours) = (read(english)?, read(ours)?);
    let mut added = false;
    complete(&mut page, &english, &ours, &mut added, &is_translated);
    added.then(|| page.to_string())
}

fn complete(
    theirs: &mut Value,
    english: &Value,
    ours: &Value,
    added: &mut bool,
    is_translated: &impl Fn(&str) -> bool,
) {
    match (theirs, english, ours) {
        (Value::Object(theirs), Value::Object(english), Value::Object(ours)) => {
            for (name, english) in english {
                let Some(ours) = ours.get(name) else { continue };
                match theirs.get_mut(name) {
                    Some(value) => complete(value, english, ours, added, is_translated),
                    None if ours != english && names(ours).is_empty() => {
                        theirs.insert(name.clone(), ours.clone());
                        *added = true;
                    }
                    None => {}
                }
            }
        }
        (Value::Array(theirs), Value::Array(english), Value::Array(ours))
            if english.len() == ours.len() && is_beginning(theirs, english) =>
        {
            for ((value, english), ours) in theirs.iter_mut().zip(english).zip(ours) {
                complete(value, english, ours, added, is_translated);
            }
            // Made when the English one had no more.
            let more = theirs.len()..;
            if ours[more.clone()] != english[more.clone()] {
                theirs.extend_from_slice(&ours[more]);
                *added = true;
            }
        }
        (Value::String(theirs), Value::String(english), Value::String(ours))
            if theirs == english && ours != english && !is_translated(theirs) =>
        {
            theirs.clone_from(ours);
            *added = true;
        }
        _ => {}
    }
}

/// Whether a list goes on where `theirs` ends: until there both are about the
/// same things.
fn is_beginning(theirs: &[Value], english: &[Value]) -> bool {
    theirs.len() == english.len()
        || theirs.len() < english.len()
            && theirs
                .iter()
                .zip(english)
                .all(|(one, other)| names(one) == names(other))
}

fn names(value: &Value) -> HashSet<&str> {
    match value {
        Value::Object(fields) => fields.values().flat_map(names).collect(),
        Value::Array(items) => items.iter().flat_map(names).collect(),
        Value::String(text) if is_name(text) => HashSet::from([text.as_str()]),
        _ => HashSet::new(),
    }
}

/// What stands for something in the game, such as `minecraft:stone`, a number
/// or a color, and is read by nobody.
fn is_name(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_graphic())
        && (!text.bytes().any(|byte| byte.is_ascii_uppercase())
            || text.contains([':', '/', '_', '{', '}', '[', ']', '#', '=']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_its_original_beside_it_or_above() {
        for (path, english) in [
            (
                "mod/patchouli_books/guide/ko_kr/entries/a/b.json",
                Some("mod/patchouli_books/guide/en_us/entries/a/b.json"),
            ),
            ("mod/patchouli_books/guide/ko_kr/templates/a.json", None),
            (
                "tconstruct/book/materials/ko_kr/iron.json",
                Some("tconstruct/book/materials/en_us/iron.json"),
            ),
            ("ae2/ae2guide/_ko_kr/a/b.md", Some("ae2/ae2guide/a/b.md")),
            (
                "mod/guides/mod/guide/_ko_kr/a.md",
                Some("mod/guides/mod/guide/a.md"),
            ),
            (
                "oracle_index/books/swords/translated/ko_kr/content/a.mdx",
                Some("oracle_index/books/swords/content/a.mdx"),
            ),
            (
                "oracle_index/books/swords/.translated/ko_kr/.content/_meta.json",
                Some("oracle_index/books/swords/.content/_meta.json"),
            ),
            ("mod/patchouli_books/guide/ja_jp/entries/a.json", None),
            ("mod/patchouli_books/guide/ko_kr/../a.json", None),
            ("mod/patchouli_books/guide/ko_kr/A.json", None),
            ("mod/lang/ko_kr.json", None),
        ] {
            assert_eq!(original(path, "ko_kr").as_deref(), english, "{path}");
        }
        assert!(is_english("mod/patchouli_books/guide/en_us/entries/a.json"));
        assert!(!is_english(
            "mod/patchouli_books/guide/en_us/templates/a.json"
        ));
        assert!(is_english("oracle_index/books/swords/content/_meta.json"));
        assert!(!is_english(
            "oracle_index/books/swords/translated/ko_kr/_meta.json"
        ));
    }

    /// Mangchi and moru.gg have the same file.
    #[test]
    fn a_page_stands_where_its_mod_has_one_in_english_for_it() {
        let known = include_str!("../../tests/fixtures/mangchi/pages.json");
        let known: Value = serde_json::from_str(known).unwrap();
        let language = known["language"].as_str().unwrap();
        for (path, english) in known["pages"].as_object().unwrap() {
            assert_eq!(
                original(path, language).as_deref(),
                english.as_str(),
                "{path}"
            );
            let folder = path.split('/').nth(1).unwrap();
            assert!(
                english.is_null() || may_be(folder, path, language),
                "{path}"
            );
        }
        assert!(!may_be("credits", "gears/credits/thanks.txt", language));
        assert!(!may_be(
            "models",
            "gears/models/item/oak_log.json",
            language
        ));
    }

    #[test]
    fn a_page_keeps_the_names_of_the_installed_one() {
        let english = r#"{"name":"Iron Tools","icon":"mod:tool","pages":[{"type":"text","text":"Dig."},{"type":"mod:new","text":"More."}]}"#;
        let said = r#"{"name":"철 도구","icon":"mod:old","pages":[{"type":"text","text":"파요."},{"type":"mod:old","text":"더 있어요."}],"gone":1}"#;
        assert_eq!(
            fitted(english, said).as_deref(),
            Some(
                r#"{"name":"철 도구","icon":"mod:tool","pages":[{"type":"text","text":"파요."},{"type":"mod:new","text":"더 있어요."}]}"#
            )
        );
        // With a page more, a list goes in as a whole or not at all.
        let more = r#"{"pages":["하나","둘","셋"]}"#;
        assert_eq!(
            fitted(r#"{"pages":["One.","Two."]}"#, more).as_deref(),
            Some(more)
        );
        assert_eq!(
            fitted(r#"{"pages":["One.","mod:a"]}"#, r#"{"pages":["mod:b"]}"#).as_deref(),
            Some(r#"{"pages":["One.","mod:a"]}"#)
        );
        assert_eq!(fitted(english, "{"), None);
    }
}
