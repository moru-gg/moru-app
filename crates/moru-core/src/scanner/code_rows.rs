//! The texts in the code of mods as rows of the mods' language files. The
//! game mod looks for their translation there, so whatever becomes of a
//! language file's rows becomes of these too.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::{LangType, ScanResult, TranslationFile, mod_category, overrides};
use crate::archive;
use crate::handlers::{self, Handler};
use crate::jar::code_text::{self, CodeMod, CodeText, LineValue, Place, TextUse, values_note};
use crate::placeholder;
use crate::scene::{RowRef, Scene, SceneKind};

/// Rows in one scene, unless one class has more.
const MAX_ROWS: usize = 30;
/// Names shorter than this are what a shrinker leaves of one.
const MIN_NAME: usize = 4;
/// Methods with a shorter name do what others do too: `render`, `tick`.
const MIN_METHOD: usize = 7;
/// Characters shown of a line on either side of a piece of it.
const AROUND: usize = 60;

/// Adds the texts players see, and of those too long for a screen the ones in
/// `chosen`, by their keys. What only shows in F3 or explains a setting in its
/// file is not worth translating.
///
/// The mods in the jars of others come here too, behind those with a jar of
/// their own.
pub(super) fn add(result: &mut ScanResult, chosen: &HashSet<String>) {
    let nested: Vec<TranslationFile> = result
        .translation_files
        .extract_if(.., |file| {
            file.handler == Handler::Language
                && overrides::asset_language(&file.input_path)
                    .is_some_and(|(mount, ..)| archive::split_member(mount).is_some())
        })
        .collect();
    // The language file each jar has for each mod, and how it is written. The
    // folder of a mod before 1.13 may be small letters where its name isn't.
    // Some still have the file of an older game beside the one that is read.
    let mut json: HashMap<(String, String), usize> = HashMap::new();
    let mut lang = HashMap::new();
    for (index, file) in result.translation_files.iter().enumerate() {
        if file.handler != Handler::Language || file.file_type != "mod" || file.entries.is_none() {
            continue;
        }
        if let Some((mount, namespace, locale, format)) =
            overrides::asset_language(&file.input_path)
            && locale.eq_ignore_ascii_case(&result.source_locale)
        {
            let tables = if format == "lang" {
                &mut lang
            } else {
                &mut json
            };
            tables.insert((mount.to_owned(), namespace.to_ascii_lowercase()), index);
        }
    }
    let (format, mut tables) = if lang.len() > json.len() {
        ("lang", lang)
    } else {
        ("json", json)
    };
    let place = |found: &CodeMod| {
        // The names of some mods before 1.13 have capitals. The keys keep
        // them, but the game reads no folder that has any.
        let folder = found.id.to_ascii_lowercase();
        let name = format!("assets/{folder}/lang/{}.{format}", result.source_locale);
        archive::member_path(&found.jar, &name)
    };
    // One the game knows how to read.
    let mut nested: IndexMap<String, TranslationFile> = nested
        .into_iter()
        .filter(|file| handlers::suffix(&file.input_path)[1..] == *format)
        .map(|file| (file.input_path.clone(), file))
        .collect();
    let files = &mut result.translation_files;
    for found in &result.code {
        let texts: Vec<&CodeText> = found
            .texts
            .iter()
            .filter(|text| match text.used {
                TextUse::Shown => true,
                TextUse::Long => chosen.contains(&code_text::key(&found.id, &text.text)),
                TextUse::Debug | TextUse::Setting => false,
            })
            .collect();
        if texts.is_empty() {
            continue;
        }
        let table = (found.jar.clone(), found.id.to_ascii_lowercase());
        let index = *tables.entry(table).or_insert_with(|| {
            let path = place(found);
            let file = nested.shift_remove(&path);
            files.push(file.unwrap_or_else(|| new_file(found, path)));
            files.len() - 1
        });
        let file = &mut files[index];
        let entries = file.entries.get_or_insert_default();
        for text in &texts {
            let key = code_text::key(&found.id, &text.text);
            entries.insert(key, source(text).into_owned());
        }
        let own = result.mods.iter().find(|jar| jar.path == found.jar);
        let whose = match own.and_then(|jar| jar.name.as_deref()) {
            Some(name) => format!("\"{name}\""),
            None => found.id.clone(),
        };
        scenes(found, &whose, &texts, &file.input_path, &mut result.scenes);
    }
    files.extend(nested.into_values());
}

/// For a mod that has no language file of its own.
fn new_file(found: &CodeMod, input_path: String) -> TranslationFile {
    let jar_name = handlers::file_name(&found.jar).to_owned();
    TranslationFile {
        input_path,
        file_type: "mod",
        lang_type: LangType::Source,
        category: mod_category(&jar_name),
        jar_name: Some(jar_name),
        handler: Handler::Language,
        hash: 0,
        entries: None,
        parse_error: None,
        manual_review: Vec::new(),
    }
}

/// The key of such a row says nothing, but the class it is in does, and so
/// does where it stands and the line it is a piece of.
fn scenes(found: &CodeMod, whose: &str, texts: &[&CodeText], file: &str, scenes: &mut Vec<Scene>) {
    let mut left = texts;
    while !left.is_empty() {
        let mut end = 0;
        for class in left.chunk_by(|a, b| a.class == b.class) {
            if end > 0 && end + class.len() > MAX_ROWS {
                break;
            }
            end += class.len();
        }
        let (rows, rest) = left.split_at(end);
        left = rest;
        let key = |text: &CodeText| code_text::key(&found.id, &text.text);
        scenes.push(Scene {
            id: format!("{file}#{}", key(rows[0])),
            kind: SceneKind::Interface,
            rows: rows
                .iter()
                .map(|text| RowRef {
                    file: file.to_owned(),
                    key: key(text),
                })
                .collect(),
            about: format!("Text in the code of the mod {whose}"),
            notes: rows.iter().map(|text| note(text)).collect(),
            shown: Vec::new(),
            texts: Vec::new(),
        });
    }
}

/// `%s points` for `%s point%s`: the code picks an English ending or word by
/// the number, which no other language has. The game drops a value that a
/// translation has no place for.
fn source(text: &CodeText) -> Cow<'_, str> {
    placeholder::written_out(&text.text, |place| {
        match text.values.get(place.checked_sub(1)?)? {
            LineValue::OneOf(texts) => of_several(texts),
            _ => None,
        }
    })
}

/// How English says it of more than one, when the code chooses by the number:
/// `""` or `s`, `item` or `items`, `is` or `are`.
fn of_several(texts: &[String]) -> Option<&str> {
    let [a, b] = texts else { return None };
    let is_more = |one: &str, more: &str| {
        let ies = |word: &str| more.strip_suffix("ies") == Some(word);
        matches!(more.strip_prefix(one), Some("s" | "es"))
            || one.strip_suffix('y').is_some_and(ies)
            || matches!(
                (one, more),
                ("is", "are") | ("was", "were") | ("has", "have")
            )
    };
    if is_more(a, b) {
        Some(b)
    } else {
        is_more(b, a).then_some(a)
    }
}

fn note(text: &CodeText) -> String {
    let mut note = Vec::new();
    match text.place {
        Some(Place::Button) => note.push("button".to_owned()),
        Some(Place::Tooltip) => note.push("tooltip".to_owned()),
        None => {}
    }
    note.extend(text.id.as_ref().map(|id| format!("called {id}")));
    note.extend(around(text).map(|line| format!("in the line \"{line}\"")));
    note.extend(written_in(text).map(|place| format!("in {place}")));
    note.extend(values_note(&source(text), &text.values));
    note.join(", ")
}

/// Where in the code it is, as far as the names there are words:
/// `MillScreen.drawSpeed`.
fn written_in(text: &CodeText) -> Option<String> {
    let class = text.class.rsplit('/').next().unwrap_or_default();
    let mut classes = class.split('$').filter(|name| name.len() >= MIN_NAME);
    let (outer, inner) = (classes.next(), classes.next_back());
    // `lambda$drawSpeed$3`
    let method = text.method.strip_prefix("lambda$").unwrap_or(&text.method);
    let method = method.split(['$', '-']).next().unwrap_or(method);
    // What the game's own methods are called in a mod: `m_6305_`.
    let is_word = method.len() >= MIN_METHOD && !method.contains(|c: char| c.is_ascii_digit());
    let method = Some(method).filter(|name| is_word && !name.starts_with('<'));
    let place: Vec<&str> = [outer, inner, method].into_iter().flatten().collect();
    (!place.is_empty()).then(|| place.join("."))
}

/// The line on the screen that `text` is a piece of, with `…` for the values;
/// `None` when nothing else is in it.
fn around(text: &CodeText) -> Option<String> {
    // With `%s` for the rest, a translation of the piece gets one too.
    let seen = |text: &str| text.replace("%%", "%").replace("%s", "…");
    let (whole, own) = (seen(text.whole.as_deref()?), seen(&text.text));
    let own = own.trim();
    let at = whole.find(own)?;
    let (before, after) = (&whole[..at], &whole[at + own.len()..]);
    let before = before.rsplit('\n').next().unwrap_or(before).trim_start();
    let after = after.split('\n').next().unwrap_or(after).trim_end();
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let from = before.char_indices().rev().nth(AROUND);
    let to = after.char_indices().nth(AROUND);
    let before = from.map_or(before, |(at, _)| &before[at..]);
    let after = to.map_or(after, |(at, _)| &after[..at]);
    let cut = |is_cut| if is_cut { "…" } else { "" };
    let (from, to) = (cut(from.is_some()), cut(to.is_some()));
    Some(format!("{from}{before}{own}{after}{to}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str, whole: &str) -> CodeText {
        CodeText {
            text: text.to_owned(),
            used: TextUse::Shown,
            class: "mill/client/MillScreen$1".to_owned(),
            method: "draw".to_owned(),
            place: None,
            whole: Some(whole.to_owned()),
            values: Vec::new(),
            id: None,
        }
    }

    #[test]
    fn a_piece_is_told_the_line_on_the_screen_that_it_is_in() {
        for (text, whole, line) in [
            ("Speed: ", "Speed: %s blocks", Some("Speed: … blocks")),
            (" blocks", "Speed: %s blocks", Some("Speed: … blocks")),
            (
                "%s of %s bags",
                "The mill\n%s of %s bags full, %s%% done",
                Some("… of … bags full, …% done"),
            ),
            // A format says the same in the line, where it is no value.
            ("Wind: %s", "Wind: %%s (%s)", Some("Wind: … (…)")),
            // It has its line for itself.
            ("The mill", "The mill\nturns", None),
            ("The mill ", "The mill", None),
        ] {
            assert_eq!(around(&piece(text, whole)).as_deref(), line, "{text}");
        }
        let long = format!("{}Stop{}", "a ".repeat(80), " b".repeat(80));
        let line = around(&piece("Stop", &long)).unwrap();
        assert!(line.starts_with('…') && line.ends_with('…'), "{line}");
        assert!(line.chars().count() < 2 * AROUND + 8, "{line}");
        assert_eq!(
            note(&CodeText {
                place: Some(Place::Button),
                ..piece("Grind", "Grind %s")
            }),
            "button, in the line \"Grind …\", in MillScreen"
        );
    }

    #[test]
    fn an_english_ending_is_written_out_and_a_value_is_told() {
        let one_of = |texts: [&str; 2]| LineValue::OneOf(texts.map(str::to_owned).to_vec());
        let number = || LineValue::Number;
        for (text, values, read, told) in [
            (
                "%s point%s",
                vec![number(), one_of(["", "s"])],
                "%s points",
                "{{ARG}} is a number",
            ),
            (
                "%s point%s in %s",
                vec![number(), one_of(["s", ""]), LineValue::Item],
                "%1$s points in %3$s",
                "{{ARG1}} is a number, {{ARG2}} is an item's name",
            ),
            (
                "There %s %s entr%s",
                vec![one_of(["is", "are"]), number(), one_of(["y", "ies"])],
                "There are %2$s entries",
                "{{ARG}} is a number",
            ),
            (
                "You got %s%s from %s",
                vec![number(), one_of([" item", " items"]), LineValue::Player],
                "You got %1$s items from %3$s",
                "{{ARG1}} is a number, {{ARG2}} is a player's name",
            ),
            (
                "Nothing to %s!",
                vec![one_of(["pause", "resume"])],
                "Nothing to %s!",
                "{{ARG}} is \"pause\" or \"resume\"",
            ),
        ] {
            let text = CodeText {
                values,
                id: Some("points".to_owned()),
                ..piece(text, text)
            };
            assert_eq!(source(&text), read);
            assert_eq!(note(&text), format!("called points, in MillScreen, {told}"));
        }
    }

    #[test]
    fn where_a_text_is_written_is_told_in_words() {
        for (class, method, place) in [
            (
                "mill/client/MillScreen",
                "drawSpeed",
                Some("MillScreen.drawSpeed"),
            ),
            (
                "mill/client/MillScreen$2",
                "lambda$drawSpeed$3",
                Some("MillScreen.drawSpeed"),
            ),
            (
                "mill/Models$Kinds$Wheels",
                "<clinit>",
                Some("Models.Wheels"),
            ),
            ("mill/client/MillScreen", "m_6305_", Some("MillScreen")),
            ("mill/client/MillScreen", "render", Some("MillScreen")),
            ("a/b/c", "lambda$static$1", None),
            ("a/b/c", "a", None),
        ] {
            let text = CodeText {
                class: class.to_owned(),
                method: method.to_owned(),
                ..piece("Speed", "Speed")
            };
            assert_eq!(written_in(&text).as_deref(), place, "{class}.{method}");
        }
    }
}
