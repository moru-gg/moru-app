//! Files with settings, three of a kind: as the pack's old version had one,
//! as it is now, and as the new version has it. They are compared by what
//! they say and not by how it is written, since mods write theirs anew every
//! time the game starts.

pub(crate) mod first_packs;
mod json;
mod lines;
pub(crate) mod options;
mod toml;

use std::collections::BTreeMap;

use json::Json;
use lines::{Config, Options, Properties};
use toml::Toml;

type Path = Vec<String>;
type Values = BTreeMap<Path, Plain>;

/// A value without what it looks like in its file.
#[derive(Clone, Debug, PartialEq)]
enum Plain {
    Nothing,
    Truth(bool),
    Number(f64),
    Text(String),
    List(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

/// A file that can be changed in one place and stays as it is in all others.
trait Document: Sized {
    /// None for what is no such file, or damaged.
    fn read(bytes: &[u8]) -> Option<Self>;
    fn values(&self) -> Values;
    /// Has the value at `path` as `other` has it.
    fn take(&mut self, path: &[String], other: &Self);
    fn remove(&mut self, path: &[String]);
    fn write(&self) -> Vec<u8>;
}

/// What came of three files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Merged {
    pub bytes: Vec<u8>,
    /// What the person had changed, and still has.
    pub mine: usize,
    /// What the new version changed, and is so now.
    pub theirs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Toml,
    Json,
    Properties,
    Options,
    Config,
}

fn kind(name: &str) -> Option<Kind> {
    let file = name.rsplit('/').next()?;
    let (stem, kind) = file.rsplit_once('.')?;
    Some(match kind.to_ascii_lowercase().as_str() {
        "toml" => Kind::Toml,
        "json" | "json5" | "jsonc" => Kind::Json,
        "properties" => Kind::Properties,
        // What the game and OptiFine write.
        "txt" if stem.starts_with("options") => Kind::Options,
        "cfg" => Kind::Config,
        _ => return None,
    })
}

/// Puts what the new version changed into what the person has, except where he
/// changed it himself. Nothing when one of them cannot be read: then there is
/// no telling whose is what.
pub(crate) fn merge(name: &str, base: &[u8], mine: &[u8], new: &[u8]) -> Option<Merged> {
    match kind(name)? {
        Kind::Toml => merge_as::<Toml>(base, mine, new),
        Kind::Json => merge_as::<Json>(base, mine, new),
        Kind::Properties => merge_as::<Properties>(base, mine, new),
        Kind::Options => merge_as::<Options>(base, mine, new),
        Kind::Config => merge_as::<Config>(base, mine, new),
    }
}

/// Has everything in `mine` as `new` has it, for a file of the pack where the
/// person, or a mod, had one before. Says also how much of it was different.
pub(crate) fn overlay(name: &str, mine: &[u8], new: &[u8]) -> Option<(Vec<u8>, usize)> {
    fn over<D: Document>(mine: &[u8], new: &[u8]) -> Option<(Vec<u8>, usize)> {
        let (mut mine, new) = (D::read(mine)?, D::read(new)?);
        let is = mine.values();
        let mut different = 0;
        for (path, value) in new.values() {
            let had = is.get(&path);
            if had != Some(&value) {
                mine.take(&path, &new);
                different += usize::from(had.is_some());
            }
        }
        Some((mine.write(), different))
    }
    match kind(name)? {
        Kind::Toml => over::<Toml>(mine, new),
        Kind::Json => over::<Json>(mine, new),
        Kind::Properties => over::<Properties>(mine, new),
        Kind::Options => over::<Options>(mine, new),
        Kind::Config => over::<Config>(mine, new),
    }
}

/// Whether a file still says what it did when the pack put it there. A mod
/// that adds its own settings to it changes nothing of that.
pub(crate) fn is_untouched(name: &str, base: &[u8], mine: &[u8]) -> bool {
    fn same<D: Document>(base: &[u8], mine: &[u8]) -> bool {
        let (Some(base), Some(mine)) = (D::read(base), D::read(mine)) else {
            return false;
        };
        let mine = mine.values();
        let mut base = base.values().into_iter();
        base.all(|(path, value)| mine.get(&path) == Some(&value))
    }
    match kind(name) {
        Some(Kind::Toml) => same::<Toml>(base, mine),
        Some(Kind::Json) => same::<Json>(base, mine),
        Some(Kind::Properties) => same::<Properties>(base, mine),
        Some(Kind::Options) => same::<Options>(base, mine),
        Some(Kind::Config) => same::<Config>(base, mine),
        None => base == mine,
    }
}

fn merge_as<D: Document>(base: &[u8], mine: &[u8], new: &[u8]) -> Option<Merged> {
    let (base, mut mine, new) = (D::read(base)?, D::read(mine)?, D::read(new)?);
    let (was, is, will) = (base.values(), mine.values(), new.values());
    let changed = was
        .iter()
        .filter(|(path, value)| is.get(*path) != Some(value));
    let mine_count = changed
        .filter(|(path, _)| is.get(*path) != will.get(*path))
        .count();
    let mut theirs = 0;
    for (path, value) in &will {
        let (had, has) = (was.get(path), is.get(path));
        if has != Some(value) && had != Some(value) && has == had {
            mine.take(path, &new);
            theirs += 1;
        }
    }
    for (path, value) in &was {
        if !will.contains_key(path) && is.get(path) == Some(value) {
            mine.remove(path);
            theirs += 1;
        }
    }
    Some(Merged {
        bytes: mine.write(),
        mine: mine_count,
        theirs,
    })
}

/// Without the mark some editors put before everything.
fn text(bytes: &[u8]) -> Option<&str> {
    let text = str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').unwrap_or(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(name: &str, base: &str, mine: &str, new: &str) -> (String, usize, usize) {
        let merged = merge(name, base.as_bytes(), mine.as_bytes(), new.as_bytes()).unwrap();
        let text = String::from_utf8(merged.bytes).unwrap();
        (text, merged.mine, merged.theirs)
    }

    #[test]
    fn toml_keeps_mine_and_takes_the_rest() {
        let base = "[general]\nspeed = 1\nname = \"a\"\nold = true\n[deep.er]\nlist = [1, 2]\n";
        // The mod wrote it anew: comments, order, and a setting of its own.
        let mine = "#The mod's file\n[deep]\n\n\t[deep.er]\n\t\t#Numbers\n\t\tlist = [1, 2]\n[general]\n\tname = \"a\"\n\t#How fast\n\tspeed = 5.0\n\told = true\n\textra = 7\n";
        let new =
            "[general]\nspeed = 2\nname = \"b\"\n[deep.er]\nlist = [1, 2, 3]\n[fresh]\non = true\n";
        let (text, kept, taken) = merged("config/a.toml", base, mine, new);
        assert_eq!((kept, taken), (1, 4));
        let table: ::toml::Table = text.parse().unwrap();
        assert_eq!(table["general"]["speed"].as_float(), Some(5.0));
        assert_eq!(table["general"]["name"].as_str(), Some("b"));
        assert_eq!(table["general"]["extra"].as_integer(), Some(7));
        assert!(table["general"].get("old").is_none());
        assert_eq!(table["deep"]["er"]["list"].as_array().unwrap().len(), 3);
        assert_eq!(table["fresh"]["on"].as_bool(), Some(true));
        assert!(text.contains("#How fast") && text.starts_with("#The mod's file"));
    }

    #[test]
    fn json_is_read_with_comments_and_compared_by_value() {
        let base = r#"{"a": 1, "b": {"c": "x", "d": [1, 2]}, "gone": null}"#;
        let mine = "{\n  // written by the mod\n  a: 1.0,\n  \"b\": {\"c\": \"mine\", \"d\": [1, 2],},\n  gone: null,\n}";
        let new = r#"{"a": 2, "b": {"c": "y", "d": [3], "e": false}}"#;
        let (text, kept, taken) = merged("config/a.json5", base, mine, new);
        assert_eq!((kept, taken), (1, 4));
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let expected = serde_json::json!({"a": 2, "b": {"c": "mine", "d": [3], "e": false}});
        assert_eq!(value, expected);
        assert!(is_untouched(
            "a.json",
            b"{\"a\": 1}",
            b"{\"b\": 2, \"a\": 1.0}"
        ));
        assert!(!is_untouched("a.json", b"{\"a\": 1}", b"{\"b\": 2}"));
        // A list is one thing: there is no saying whose entry is whose.
        assert_eq!(merge("a.json", b"[1]", b"[2]", b"[3]"), None);
        assert_eq!(merge("a.toml", b"a = 1", b"a = ", b"a = 2"), None);
        assert_eq!(merge("a.js", b"1", b"2", b"3"), None);
    }

    #[test]
    fn old_forge_configs_have_their_categories() {
        let base = "# Configuration file\n\ngeneral {\n    B:shine=true\n    I:count=3\n    S:names <\n        a\n        b\n     >\n}\n";
        let mine = "# Configuration file\n\ngeneral {\n    # Whether it shines [default: true]\n    B:shine=false\n    I:count=3\n    S:names <\n        a\n        b\n     >\n    \"far away\" {\n        D:distance=1.5\n    }\n}\n";
        let new = "general {\n    B:shine=true\n    I:count=4\n    S:names <\n        a\n        c\n     >\n    \"far away\" {\n        D:height=2.0\n    }\n}\n\nclient {\n    B:fast=true\n}\n";
        let (text, kept, taken) = merged("config/a.cfg", base, mine, new);
        assert_eq!((kept, taken), (1, 4));
        let expected = "# Configuration file\n\ngeneral {\n    # Whether it shines [default: true]\n    B:shine=false\n    I:count=4\n    S:names <\n        a\n        c\n     >\n    \"far away\" {\n        D:distance=1.5\n        D:height=2.0\n    }\n}\n\nclient {\n    B:fast=true\n}\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn plain_lines_are_settings_too() {
        let base = "#1\na=1\nb=2\n";
        let mine = "#2\r\nb=3\r\na = 1\r\n";
        let new = "a=5\nb=2\nc=x=y\n";
        let (text, kept, taken) = merged("config/a.properties", base, mine, new);
        assert_eq!(
            (text.as_str(), kept, taken),
            ("#2\r\nb=3\r\na=5\r\nc=x=y\r\n", 1, 2)
        );
        let (text, ..) = merged("optionsof.txt", "ofA:1\n", "ofA:1\nofB:2\n", "ofA:3\n");
        assert_eq!(text, "ofA:3\nofB:2\n");
    }
}
