//! Lang JSON, flattened to dotted keys; write-back fills the original
//! structure.
//!
//! Mod authors ship hand-edited JSON, so a file that is none is read the way
//! the game does: with comments, trailing commas, line breaks in its strings
//! and words without quotes. There a tab reads as a space. A key given twice
//! keeps its first position and its last value, as Minecraft's own loader
//! ends up with the last value.

use std::borrow::Cow;
use std::collections::HashSet;

use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use super::{Entries, ParserError, is_metadata_key};
use crate::structured::datapack::component::{self, Said};
use crate::structured::datapack::value::{
    Kind, Parse, Value as Node, parse_as_game, parse_document, parse_json,
};

pub type Object = Map<String, Value>;

fn as_object(value: Value) -> Object {
    match value {
        Value::Object(map) => map,
        other => Object::from_iter([("_root".to_owned(), other)]),
    }
}

fn without_mark(content: &str) -> &str {
    content.strip_prefix('\u{FEFF}').unwrap_or(content)
}

/// The document as written, or else as the game reads it and a little beyond:
/// a mod whose English file has a mistake in it is still worth a translation.
pub(crate) fn read(content: &str) -> Result<Value, serde_json::Error> {
    let content = without_mark(content);
    serde_json::from_str(content).or_else(|error| {
        let content = content.replace('\t', " ");
        match parse_document(&content) {
            // To that reader any word is a value.
            Ok(root) if matches!(root.kind, Kind::Object | Kind::List) => {
                root.to_json().map_err(|_| error)
            }
            _ => Err(error),
        }
    })
}

/// The document as the game reads it. Of one it refuses the game has nothing at
/// all, however little is wrong with it.
#[cfg(feature = "native")]
pub(crate) fn read_as_game(content: &str) -> Parse<Value> {
    let content = without_mark(content);
    serde_json::from_str(content).or_else(|_| parse_as_game(content)?.to_json())
}

/// The lines of a language file that the game refuses, each read by itself.
/// Mostly there is a comma too few, and everything else is as somebody wrote it.
/// 망치 reads them the same way.
#[cfg(feature = "native")]
pub(crate) fn whole_lines(content: &str) -> Entries {
    let mut found = Entries::new();
    for line in without_mark(content).lines().map(str::trim) {
        let line = line.strip_suffix(',').unwrap_or(line);
        if !line.starts_with('"') {
            continue;
        }
        if let Ok(Value::Object(one)) = read_as_game(&format!("{{{line}}}")) {
            let texts = one.into_iter().filter_map(|(key, line)| match line {
                Value::String(line) => Some((key, line)),
                _ => None,
            });
            found.extend(texts);
        }
    }
    found
}

/// Why the game refuses the document.
pub(crate) fn refusal(content: &str) -> Option<&'static str> {
    let content = without_mark(content);
    if serde_json::from_str::<IgnoredAny>(content).is_ok() {
        return None;
    }
    parse_as_game(content).and_then(Node::to_json).err()
}

/// The document as an object. A non-object root sits under `_root`, a
/// metadata key, so it yields no entries.
pub fn load_json_content(content: &str) -> Result<Object, serde_json::Error> {
    read(content).map(as_object)
}

/// String leaves under dotted / indexed keys, metadata subtrees pruned. Of a
/// text component only what the game shows.
pub fn flatten(data: &Object) -> Entries {
    let mut result = Entries::new();
    for (key, line) in data {
        if is_metadata_key(key) {
            continue;
        }
        match parts(key, line) {
            Some(parts) => result.extend(
                parts
                    .into_iter()
                    .filter(|part| part.is_shown)
                    .map(|part| (part.key, part.text)),
            ),
            None => flatten_value(line, key.clone(), &mut result),
        }
    }
    result
}

/// A string somewhere in a line that is a text component.
struct Part {
    key: String,
    text: String,
    is_shown: bool,
}

/// The strings of a line that is no string itself. owo-lib and NeoForge take
/// a text component for one: `["", {"text": "[", "color": "gray"}, " Shown"]`.
/// `None` for anything else, and for a group of lines, whose name has no dot.
fn parts(key: &str, line: &Value) -> Option<Vec<Part>> {
    if !(line.is_array() || line.is_object()) || !key.contains('.') {
        return None;
    }
    let document = line.to_string();
    let line = parse_json(&document, 0).ok()?;
    if !component::is_component(line).ok()? {
        return None;
    }
    let mut shown = HashSet::new();
    component::visit(line, &mut |text, said| {
        // Here the words may be the key of another line.
        if said == Said::AsText {
            shown.insert(text.start);
        }
        Ok(())
    })
    .ok()?;
    let mut parts = Vec::new();
    strings(line, key.to_owned(), &mut |key, text, start| {
        parts.push(Part {
            key,
            text: text.into_owned(),
            is_shown: shown.contains(&start),
        });
    })
    .ok()?;
    Some(parts)
}

/// Every string in `value` with its flattened key and where it starts.
fn strings<'a>(
    value: Node<'a>,
    key: String,
    found: &mut dyn FnMut(String, Cow<'a, str>, usize),
) -> Parse<()> {
    match value.kind {
        Kind::String => {
            if let Some(text) = value.text()? {
                found(key, text, value.start);
            }
            Ok(())
        }
        Kind::List => {
            let mut index = 0;
            value.items(|item| {
                index += 1;
                strings(item, index_key(&key, index - 1), found)
            })
        }
        Kind::Object => value.members(|name, item| strings(item, child_key(&key, &name), found)),
        Kind::Other => Ok(()),
    }
}

fn child_key(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_owned()
    } else {
        format!("{prefix}.{key}")
    }
}

fn index_key(prefix: &str, index: usize) -> String {
    format!("{prefix}[{index}]")
}

fn flatten_object(data: &Object, prefix: &str, result: &mut Entries) {
    for (key, value) in data {
        if is_metadata_key(key) {
            continue;
        }
        flatten_value(value, child_key(prefix, key), result);
    }
}

fn flatten_value(value: &Value, key: String, result: &mut Entries) {
    match value {
        Value::String(text) => {
            result.insert(key, text.clone());
        }
        Value::Object(map) => flatten_object(map, &key, result),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                flatten_value(item, index_key(&key, index), result);
            }
        }
        _ => {}
    }
}

/// Flattened strings from raw JSON text.
pub fn parse_text(content: &str) -> Result<Entries, ParserError> {
    load_json_content(content)
        .map(|data| flatten(&data))
        .map_err(|error| ParserError::Syntax(format!("Invalid JSON syntax: {error}")))
}

/// Puts the translations into a line; into a component only where the game
/// shows them, whatever an older job has for the rest.
fn update_line(key: &str, line: &mut Value, flat: &Entries) {
    let Some(parts) = parts(key, line) else {
        return update_leaf(line, flat, key.to_owned());
    };
    let shown = parts
        .into_iter()
        .filter(|part| part.is_shown)
        .filter_map(|part| {
            let text = flat.get(&part.key)?.clone();
            Some((part.key, text))
        })
        .collect();
    update_nested(line, &shown, key);
}

/// Replace string leaves whose flattened key has a translation (metadata
/// keys included).
fn update_nested(value: &mut Value, flat: &Entries, prefix: &str) {
    match value {
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                update_leaf(item, flat, child_key(prefix, key));
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                update_leaf(item, flat, index_key(prefix, index));
            }
        }
        _ => {}
    }
}

fn update_leaf(item: &mut Value, flat: &Entries, key: String) {
    match item {
        Value::String(text) => {
            if let Some(translated) = flat.get(&key) {
                text.clone_from(translated);
            }
        }
        Value::Object(_) | Value::Array(_) => update_nested(item, flat, &key),
        _ => {}
    }
}

/// Pretty JSON with the given indent; non-ASCII text is written as is.
pub fn to_pretty(value: &Value, indent: usize) -> String {
    use serde::Serialize;
    let indent = " ".repeat(indent);
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    value
        .serialize(&mut serializer)
        .expect("a Value always serializes");
    String::from_utf8(out).expect("serde_json writes UTF-8")
}

/// A flat string mapping as a JSON object, in order.
pub fn object_of<'a>(entries: impl IntoIterator<Item = (&'a String, &'a String)>) -> Object {
    entries
        .into_iter()
        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
        .collect()
}

/// The keys of the texts in the components among the lines of a language
/// file. The game never asks for one of them by itself.
#[cfg(feature = "native")]
pub(crate) fn component_parts(source: &str) -> HashSet<String> {
    let Ok(source) = load_json_content(source) else {
        return HashSet::new();
    };
    let parts = source.iter().filter_map(|(key, line)| parts(key, line));
    let keys = parts.flatten().map(|part| part.key);
    keys.filter(|key| !source.contains_key(key)).collect()
}

/// Makes the components among a language file's new `lines` whole again: the
/// game never asks for one of their texts by itself. The other texts of such
/// a line are as `full` has them, or else as in `source`.
pub(crate) fn join_components(source: &str, full: &Entries, lines: &mut Object) {
    let Ok(source) = load_json_content(source) else {
        return;
    };
    for (key, line) in &source {
        let mut is_new = false;
        for part in parts(key, line).into_iter().flatten() {
            if !source.contains_key(&part.key) {
                is_new |= lines.remove(&part.key).is_some() && part.is_shown;
            }
        }
        if is_new {
            let mut line = line.clone();
            update_line(key, &mut line, full);
            lines.insert(key.clone(), line);
        }
    }
}

/// The original structure (or the flat data, when the original does not
/// load) with translated leaves, indented by four.
pub fn dump_text(original_content: &str, data: &Entries) -> String {
    dump(original_content, data, None)
}

/// An override replaces the entire locale file, unlike an in-game pack
/// stack. Keep target-only fields and leave untranslated slots as installed.
pub(crate) fn dump_preserving_target(original: &str, target: &str, data: &Entries) -> String {
    dump(original, data, load_json_content(target).ok())
}

fn dump(original_content: &str, data: &Entries, target: Option<Object>) -> String {
    let mut lines = load_json_content(original_content).unwrap_or_else(|_| object_of(data));
    if let Some(mut target) = target {
        // `data` has the texts it has for a component, and an older job may
        // have put words where the colors are.
        target.retain(|key, _| {
            let parts = lines.get(key).and_then(|line| parts(key, line));
            parts.is_none_or(|parts| parts.iter().all(|part| part.is_shown))
        });
        let mut merged = Value::Object(lines);
        merge_target(&mut merged, Value::Object(target));
        lines = as_object(merged);
    }
    for (key, line) in &mut lines {
        update_line(key, line, data);
    }
    to_pretty(&Value::Object(lines), 4)
}

fn merge_target(original: &mut Value, target: Value) {
    match (original, target) {
        (Value::Object(original), Value::Object(target)) => {
            for (key, value) in target {
                if is_metadata_key(&key) {
                    continue;
                }
                match original.entry(key) {
                    serde_json::map::Entry::Occupied(mut entry) => {
                        merge_target(entry.get_mut(), value);
                    }
                    serde_json::map::Entry::Vacant(entry) => {
                        entry.insert(value);
                    }
                }
            }
        }
        (Value::Array(original), Value::Array(target)) => {
            for (index, item) in target.into_iter().enumerate() {
                if let Some(value) = original.get_mut(index) {
                    merge_target(value, item);
                } else {
                    original.push(item);
                }
            }
        }
        (original @ Value::String(_), target @ Value::String(_)) => *original = target,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::look::runs::color_of;

    fn entries(pairs: &[(&str, &str)]) -> Entries {
        pairs
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }

    #[test]
    fn recovers_trailing_commas_and_comments() {
        assert_eq!(
            parse_text("{\"a\": \"x\",\n}").unwrap(),
            entries(&[("a", "x")])
        );
        assert_eq!(
            parse_text("{\n  // note\n  \"a\": \"x\" // tail\n}").unwrap(),
            entries(&[("a", "x")])
        );
        assert_eq!(
            parse_text(
                "{ /* \"old\": */\n  \"a\": \"see \\\"https://x.net\\\"\", // a link, kept\n  \"b\": \"y\", // tail\n}"
            )
            .unwrap(),
            entries(&[("a", "see \"https://x.net\""), ("b", "y")])
        );
        assert!(matches!(
            parse_text("{\"a\": }"),
            Err(ParserError::Syntax(_))
        ));
    }

    /// Shoulder Surfing, Hwyla and More Sniffer Flowers have such files.
    #[test]
    fn reads_what_the_games_own_reader_takes() {
        let source = "# the menu\n{\n  \"a\": \"two\nlines\", /* { */\n  'b' = \"It\\'s\";\n  \"c\": [word, TRUE, 1.0.7, 3],\n}";
        assert_eq!(
            parse_text(source).unwrap(),
            entries(&[
                ("a", "two\nlines"),
                ("b", "It's"),
                ("c[0]", "word"),
                ("c[2]", "1.0.7")
            ])
        );
        let read = load_json_content(source).unwrap();
        assert_eq!(read["c"], serde_json::json!(["word", true, "1.0.7", 3]));
        assert!(matches!(
            parse_text("{\"a\": \"x\" \"b\": \"y\"}"),
            Err(ParserError::Syntax(_))
        ));
    }

    /// Gson, which the game reads its files with, does the same with each.
    #[test]
    fn takes_no_more_than_the_games_own_reader() {
        for (source, read) in [
            (
                "{\"a\"=>\"x\"; b: [,1,,2]}",
                serde_json::json!({"a": "x", "b": [1, 2]}),
            ),
            (
                "{'a': 01, // one\r'b': NaN, 'c': tru}",
                serde_json::json!({"a": "01", "b": "NaN", "c": "tru"}),
            ),
        ] {
            let found = Value::Object(load_json_content(source).unwrap());
            assert_eq!(found, read, "{source}");
        }
        for source in [
            "{\"a\": \"x\"} extra",
            "{\"a\": \"x\"}}",
            "{'a': 'x'} {'b': 'y'}",
            "{'a': 'x'} /* no end",
            "\u{c}{'a': 'x'}",
            "{'a': '\\x'}",
            "{'a': '\\u12'}",
            "{'a': }",
        ] {
            assert!(load_json_content(source).is_err(), "{source}");
        }
    }

    /// Every version of Gson that Minecraft has had says the same.
    #[test]
    fn knows_what_the_game_refuses() {
        use serde_json::json;
        for refused in [
            r#"{"a": "x",}"#,
            r#"{"a": "x";}"#,
            r#"{"a": {"b": "x",}}"#,
            "{\"a\": \"x\"} // a note",
            "{\"a\": \"x\"}\n# a note\n",
            "{\"a\": \"x\"} /* a note */",
            r#"{"a": "x"} more"#,
            r#"{"a": "x"}{"b": "y"}"#,
            r#"{"a": "x"}}"#,
            r#"{"a": "x""#,
            r#"{"a": "x}"#,
            "/* no end {\"a\": \"x\"}",
            r#"{"a": }"#,
            r#"{"a" "x"}"#,
            r#"{"a": "x" "b": "y"}"#,
            r#"{, "a": "x"}"#,
            r#"{"a": "\q"}"#,
            r#"{"a": "\u00g0"}"#,
            r#"[{"a": "x",}]"#,
            "",
        ] {
            assert!(refusal(refused).is_some(), "{refused}");
            assert!(read_as_game(refused).is_err(), "{refused}");
        }
        for (taken, says) in [
            ("\u{feff}{\"a\": \"x\"}\r\n\t \n", json!({"a": "x"})),
            (
                "{ // a note\n'a' = \"x\"; # more\n b: y /* and more */ }",
                json!({"a": "x", "b": "y"}),
            ),
            ("{\"a\": \"x\ty\nz\\'\"}", json!({"a": "x\ty\nz'"})),
            (
                "{\"a\": [1, 2.5, TRUE, 1.0.7,], \"a\": {}}",
                json!({"a": {}}),
            ),
            ("[{\"a\": '\\u0077\\ud83d\\ude00'},]", json!([{"a": "w😀"}])),
        ] {
            assert_eq!(refusal(taken), None, "{taken}");
            assert_eq!(read_as_game(taken).unwrap(), says, "{taken}");
        }
    }

    #[test]
    fn bom_tabs_and_duplicate_keys() {
        assert_eq!(
            parse_text("\u{FEFF}{\"a\": \"x\"}").unwrap(),
            entries(&[("a", "x")])
        );
        assert_eq!(
            parse_text("{\"a\": \"x\ty\"}").unwrap(),
            entries(&[("a", "x y")])
        );
        assert_eq!(
            parse_text(r#"{"a": "1", "b": "2", "a": "3"}"#).unwrap(),
            entries(&[("a", "3"), ("b", "2")])
        );
    }

    #[test]
    fn flattens_nested_and_prunes_metadata() {
        let parsed = parse_text(
            r#"{"_comment":"x","a":{"b":"1","_meta":{"c":"2"},"l":["p",{"q":"r"},3]},"n":1}"#,
        )
        .unwrap();
        assert_eq!(
            parsed,
            entries(&[("a.b", "1"), ("a.l[0]", "p"), ("a.l[1].q", "r")])
        );
    }

    #[test]
    fn top_level_array_is_a_metadata_root() {
        assert!(parse_text(r#"["a","b"]"#).unwrap().is_empty());
    }

    /// Lines of Accessories, Mythic Upgrades, owo-lib and Tempad.
    const COMPONENTS: &str = r##"{
        "accessories.unused_slots.toggle.enabled": ["", {"text": "[", "color": "gray"}, {"text": "✔", "color": "#28FFBF"}, {"text": "]", "color": "gray"}, " Shown"],
        "text.config.accessories.option.useExperimentalCaching.tooltip": ["Attempts to cache various ItemStack lookups\n", "to be more performant but may cause issues."],
        "text.config.mythicupgrades-config.title": [{"text": "Mythic Upgrades Config", "color": "aqua", "bold": true}],
        "text.owo.config.sections": {"text": "Sections", "underlined": true},
        "text.owo.itemGroup.tab_template": [{"index": 0}, {"text": " > ", "color": "gray"}, {"index": 1, "color": "dark_gray"}],
        "text.owo.itemGroup.plain": [{"index": 0, "color": "gray"}],
        "location.tempad.saved": ["", {"text": "Saved location: ", "color": "#ff6f00"}, {"index": 0, "color": "#91450d"}]
    }"##;

    /// Every string that says how something looks.
    fn colors(value: &Value) -> Vec<&str> {
        match value {
            Value::Array(items) => items.iter().flat_map(colors).collect(),
            Value::Object(map) => map
                .iter()
                .flat_map(|(key, item)| match item {
                    Value::String(color) if key == "color" => vec![color.as_str()],
                    _ => colors(item),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_component_gives_only_what_the_game_shows() {
        let rows = parse_text(COMPONENTS).unwrap();
        let title = "text.config.mythicupgrades-config.title[0].text";
        let tooltip = "text.config.accessories.option.useExperimentalCaching.tooltip";
        assert_eq!(
            rows,
            entries(&[
                ("accessories.unused_slots.toggle.enabled[0]", ""),
                ("accessories.unused_slots.toggle.enabled[1].text", "["),
                ("accessories.unused_slots.toggle.enabled[2].text", "✔"),
                ("accessories.unused_slots.toggle.enabled[3].text", "]"),
                ("accessories.unused_slots.toggle.enabled[4]", " Shown"),
                (
                    &format!("{tooltip}[0]"),
                    "Attempts to cache various ItemStack lookups\n"
                ),
                (
                    &format!("{tooltip}[1]"),
                    "to be more performant but may cause issues."
                ),
                (title, "Mythic Upgrades Config"),
                ("text.owo.config.sections.text", "Sections"),
                ("text.owo.itemGroup.tab_template[1].text", " > "),
                ("location.tempad.saved[0]", ""),
                ("location.tempad.saved[1].text", "Saved location: "),
            ])
        );
        assert_eq!(
            parse_text(
                r#"{"a.b": [{"translate": "x.y", "fallback": "Text", "with": ["one", {"text": "two", "font": "alt"}]},
                    {"text": "Open", "insertion": "code", "clickEvent": {"action": "open_url", "value": "https://moru.gg"},
                     "hoverEvent": {"action": "show_text", "contents": [{"text": "Hint", "color": "red"}]}, "extra": ["!"]},
                    {"keybind": "key.jump"}, {"selector": "@p", "separator": ", "}]}"#
            )
            .unwrap(),
            entries(&[
                ("a.b[0].fallback", "Text"),
                ("a.b[0].with[0]", "one"),
                ("a.b[0].with[1].text", "two"),
                ("a.b[1].text", "Open"),
                ("a.b[1].hoverEvent.contents[0].text", "Hint"),
                ("a.b[1].extra[0]", "!"),
                ("a.b[3].separator", ", "),
            ])
        );
    }

    #[test]
    fn a_group_of_lines_is_no_component() {
        assert_eq!(
            parse_text(r#"{"mmorpg": {"talent": {"text": "Talent", "color": "Color"}}}"#).unwrap(),
            entries(&[
                ("mmorpg.talent.text", "Talent"),
                ("mmorpg.talent.color", "Color")
            ])
        );
        assert_eq!(
            parse_text(r#"{"gui.colors": {"red": "Red", "list": ["One"]}}"#).unwrap(),
            entries(&[("gui.colors.red", "Red"), ("gui.colors.list[0]", "One")])
        );
    }

    /// A job from before has every string of a component translated, its
    /// colors too, and may already have delivered them.
    #[test]
    fn a_component_keeps_all_but_its_texts() {
        fn all(value: &Value, key: String, found: &mut Entries) {
            match value {
                Value::String(_) => _ = found.insert(key.clone(), format!("번역 {key}")),
                Value::Array(items) => (items.iter().enumerate())
                    .for_each(|(index, item)| all(item, index_key(&key, index), found)),
                Value::Object(map) => {
                    (map.iter()).for_each(|(name, item)| all(item, child_key(&key, name), found));
                }
                _ => {}
            }
        }
        let source = Value::Object(load_json_content(COMPONENTS).unwrap());
        let mut old = Entries::new();
        all(&source, String::new(), &mut old);
        assert!(old.contains_key("text.config.mythicupgrades-config.title[0].color"));
        let mut delivered = source.clone();
        update_nested(&mut delivered, &old, "");
        assert!(
            colors(&delivered)
                .iter()
                .all(|color| color_of(color).is_none())
        );

        let mut lines = object_of(&old);
        join_components(COMPONENTS, &old, &mut lines);
        let written = [
            Value::Object(lines),
            serde_json::from_str(&dump_text(COMPONENTS, &old)).unwrap(),
            serde_json::from_str(&dump_preserving_target(
                COMPONENTS,
                &delivered.to_string(),
                &old,
            ))
            .unwrap(),
        ];
        for (index, written) in written.iter().enumerate() {
            assert!(
                colors(written)
                    .iter()
                    .all(|color| color_of(color).is_some())
            );
            let mut expected = source.clone();
            let shown = parse_text(COMPONENTS).unwrap();
            let shown = shown.keys().map(|key| (key.clone(), old[key].clone()));
            update_nested(&mut expected, &shown.collect(), "");
            if index == 0 {
                // Nothing of it is text, so the game's own line stays.
                expected["text.owo.itemGroup.plain"].take();
                expected
                    .as_object_mut()
                    .unwrap()
                    .retain(|_, line| !line.is_null());
            }
            assert_eq!(*written, expected);
        }
    }

    /// Flan has a list of lines for a text, and a translation may need more.
    #[test]
    fn a_list_of_lines_keeps_those_only_the_translation_has() {
        let text = dump_preserving_target(
            r#"{"flan:edit_claim.desc": ["Gives permission to edit the claim"]}"#,
            r#"{"flan:edit_claim.desc": ["영토를 고칠", "권한을 줘요"]}"#,
            &entries(&[("flan:edit_claim.desc[0]", "영토를 고칠")]),
        );
        assert_eq!(
            parse_text(&text).unwrap(),
            entries(&[
                ("flan:edit_claim.desc[0]", "영토를 고칠"),
                ("flan:edit_claim.desc[1]", "권한을 줘요"),
            ])
        );
    }

    #[test]
    fn dump_fills_the_original_structure() {
        let text = dump_text(
            r#"{"a":"A","n":{"b":"B","k":2}}"#,
            &entries(&[("n.b", "비"), ("zzz", "ignored")]),
        );
        assert_eq!(
            text,
            "{\n    \"a\": \"A\",\n    \"n\": {\n        \"b\": \"비\",\n        \"k\": 2\n    }\n}"
        );
        assert_eq!(
            dump_text("not json", &entries(&[("a", "가")])),
            "{\n    \"a\": \"가\"\n}"
        );
    }
}
