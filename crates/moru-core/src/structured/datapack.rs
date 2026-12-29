//! Localizable server-side data pack prose, spliced into the original files:
//! functions, advancements, dialogs, the loot tables and item modifiers that
//! name items and fill books, and the structure templates generated buildings
//! carry. And the few names and messages a modpack gives in the files of single
//! mods.

pub(crate) mod command;
pub(crate) mod component;
mod dialog;
mod literals;
mod loot;
mod names;
pub(crate) mod node;
pub(crate) mod structure;
#[cfg(test)]
mod tests;
pub(crate) mod value;

use std::{fmt, fmt::Write, ops::Range};

use super::{Picks, Reasons};
#[cfg(feature = "native")]
use crate::mangchi::WordPlace;
use crate::parsers::Entries;
use command::SourceMap;
use component::Said;
use value::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileKind {
    Function,
    Advancement,
    Dialog,
    LootTable,
    ItemModifier,
    Structure,
    Names(&'static names::Names),
}

/// What a text is to whoever plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataText {
    /// A command says it in the chat or on the screen.
    Said,
    Advancement,
    /// In a window, or on a button in it.
    Dialog,
    /// The name of an item, or a line under it.
    Item,
    /// The title of a book, or a page.
    Book,
    Sign,
    /// It stands in the air by itself.
    Floating,
    /// The name over a mob.
    Mob,
    /// The name of a chest, over what is in it.
    Chest,
    /// A modpack wrote it into the file of a mod, which has it for this.
    Given(&'static str),
}

/// What the row `key` of the file at `path` is, `None` for one of another
/// kind of file.
pub fn data_text(path: &str, key: &str) -> Option<DataText> {
    let has = |field: &str| key.split('.').any(|part| part == field);
    let kind = file_kind(path)?;
    Some(match kind {
        FileKind::Names(names) => DataText::Given(names.about),
        FileKind::Advancement => DataText::Advancement,
        _ if is_in_dialog(kind, key) && !is_in_data(kind, key) => DataText::Dialog,
        FileKind::Function if !is_in_data(kind, key) => DataText::Said,
        _ if has("pages") || has("title") => DataText::Book,
        _ if has("text") => DataText::Floating,
        FileKind::Structure if key.starts_with("sign.") => DataText::Sign,
        FileKind::Structure if has("custom_name") => match key.starts_with("container.") {
            true => DataText::Chest,
            false => DataText::Mob,
        },
        _ if has("CustomName") => DataText::Mob,
        _ => DataText::Item,
    })
}

/// The text component that a row is in, and which text of it: `sign.7.front.2`
/// and 1 of `sign.7.front.2.0001`.
pub fn component_of(key: &str) -> Option<(&str, u64)> {
    let (component, number) = key.rsplit_once('.')?;
    let number = number.strip_prefix(Said::AsKey.mark()).unwrap_or(number);
    Some((component, number.parse().ok()?))
}

/// Whether a player's own settings are in the file too, so that nobody else
/// should get it. The game mod shows the names in it without.
pub(crate) fn has_settings(path: &str) -> bool {
    names::in_config(path).is_some_and(|names| names.has_settings)
}

pub(crate) fn accepts(path: &str) -> bool {
    file_kind(path).is_some()
}

/// Where the game has the words of a row; `None` where anybody's stand beside
/// them, as on signs and over the heads of animals.
#[cfg(feature = "native")]
pub(crate) fn word_place(path: &str, key: &str) -> Option<WordPlace> {
    let kind = file_kind(path)?;
    Some(match kind {
        FileKind::Function | FileKind::Dialog if is_in_data(kind, key) => {
            let is_of_entity = [".CustomName.", ".text."].iter().any(|at| key.contains(at));
            return (!is_of_entity).then_some(WordPlace::Item);
        }
        FileKind::Function | FileKind::Dialog => WordPlace::Said,
        FileKind::Advancement => WordPlace::Advancement,
        FileKind::LootTable | FileKind::ItemModifier => WordPlace::Item,
        FileKind::Structure | FileKind::Names(_) => return None,
    })
}

/// Whether a row is in what an item or an entity has, and not what the file
/// says itself. What a function says is `line.4.0001`.
fn is_in_data(kind: FileKind, key: &str) -> bool {
    match kind {
        FileKind::Advancement => false,
        _ if is_in_dialog(kind, key) => key.contains(".item."),
        FileKind::Function => key.matches('.').count() > 2,
        _ => true,
    }
}

/// A function can have one in its line: `line.4.dialog.title.0001`.
fn is_in_dialog(kind: FileKind, key: &str) -> bool {
    match kind {
        FileKind::Dialog => true,
        FileKind::Function => key.split('.').nth(2) == Some("dialog"),
        _ => false,
    }
}

/// Before the name of a criterion in the key of its row.
const GOAL: &str = "criteria.";

/// Whether the name of a criterion is for people to read: some mods list them
/// as what is left to do. A program makes `has_item` and
/// `has_TagKey[minecraft:item / c:ingots]`.
pub(crate) fn is_goal(name: &str) -> bool {
    let has = |of: fn(char) -> bool| name.chars().any(of);
    let is_foreign = |c: char| c.is_alphabetic() && !c.is_ascii();
    !name.contains(['_', ':', '[', ']'])
        && (has(is_foreign) || has(char::is_whitespace) && has(char::is_uppercase))
}

/// Whether the row is the name of a criterion. The game keeps what a player
/// has done by these names, so nobody writes into them.
pub(crate) fn is_of_goal(path: &str, key: &str) -> bool {
    key.starts_with(GOAL) && file_kind(path) == Some(FileKind::Advancement)
}

/// Whether it is the file of a single mod, with names a modpack gives.
#[cfg(feature = "native")]
pub(crate) fn has_names(path: &str) -> bool {
    matches!(file_kind(path), Some(FileKind::Names(_)))
}

/// Most loot tables, item modifiers and structures drop blocks or place
/// buildings without a word of text, and few files of a mod give a name. A
/// dialog may have only keys of a language file. The scan keeps them, since
/// each still owns its ID, but only one with text is work.
pub(crate) fn work_only_with_text(path: &str) -> bool {
    matches!(
        file_kind(path),
        Some(
            FileKind::Dialog
                | FileKind::LootTable
                | FileKind::ItemModifier
                | FileKind::Structure
                | FileKind::Names(_)
        )
    )
}

fn file_kind(path: &str) -> Option<FileKind> {
    if let Some(names) = names::in_config(path) {
        return Some(FileKind::Names(names));
    }
    let path = path.rsplit_once("!/").map_or(path, |(_, member)| member);
    let (stem, extension) = path.rsplit('/').next()?.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    // Java 1.21 renamed the registries' directories. A pack overlay can add
    // a prefix before `data/`, as can a loose or zipped pack on disk.
    // https://www.minecraft.net/en-us/article/minecraft-java-edition-1-21
    let mut parts = path.split('/');
    while let Some(part) = parts.next() {
        if part != "data" {
            continue;
        }
        let mut tail = parts.clone();
        if tail.next().is_some_and(resource_part)
            && let Some(kind) = tail.next().and_then(|part| registry(part, extension))
            && tail.clone().next().is_some()
            && tail.all(resource_part)
        {
            return Some(kind);
        }
    }
    None
}

fn registry(directory: &str, extension: &str) -> Option<FileKind> {
    Some(match (directory, extension) {
        ("function" | "functions", "mcfunction") => FileKind::Function,
        ("advancement" | "advancements", "json") => FileKind::Advancement,
        ("dialog", "json") => FileKind::Dialog,
        ("loot_table" | "loot_tables", "json") => FileKind::LootTable,
        ("item_modifier" | "item_modifiers", "json") => FileKind::ItemModifier,
        ("structure" | "structures", "nbt") => FileKind::Structure,
        ("bounty_pools" | "bounty_decrees", "json") => FileKind::Names(&names::BOUNTIFUL),
        _ => return None,
    })
}

fn resource_part(part: &str) -> bool {
    !matches!(part, "" | "." | "..")
        && part.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
}

pub(super) fn extract(path: &str, bytes: &[u8]) -> Result<Entries, String> {
    if file_kind(path) == Some(FileKind::Structure) {
        return structure::extract(bytes);
    }
    let source = source_text(bytes)?;
    let mut entries = Entries::new();
    walk(path, source, |key, text, _, _| {
        entries.insert(key.to_owned(), text.to_owned());
    })?;
    Ok(entries)
}

/// The game refuses a book past these UTF-16 lengths, and the loot table or
/// building with it: a title, and a book and quill's page since 1.20.5.
const MAX_TITLE: usize = 32;
const MAX_PAGE: usize = 1024;

/// What the game needs of a translated slot in item data. What functions and
/// dialogs say and advancements have are whole text components, which take any
/// text.
pub(super) fn check(path: &str, key: &str, source: &str, target: &str, reasons: &mut Reasons) {
    if file_kind(path).is_some_and(|kind| !is_in_data(kind, key)) {
        return;
    }
    // `….title.0001`, `….pages.3.0001`: the last number counts literals.
    let mut segments = key.rsplit('.').skip(1);
    let limit = match (segments.next(), segments.next()) {
        (Some("title"), _) => Some(MAX_TITLE),
        (_, Some("pages")) => Some(MAX_PAGE),
        _ => None,
    };
    let units = |text: &str| text.encode_utf16().count();
    if let Some(limit) = limit
        && units(source) <= limit
        && units(target) > limit
    {
        reasons.too_long(units(target), limit);
    }
    // Some of these strings are read as a component whenever they parse.
    if is_component(target) && !is_component(source) {
        reasons.code();
    }
    // Until Java 1.21.5 the string of a command has no way to break a line.
    if file_kind(path) == Some(FileKind::Function)
        && target.contains('\n')
        && !source.contains('\n')
    {
        reasons.line_break();
    }
}

/// Whether the text is JSON the game would take for a text component. In
/// quotes it reads the same without them, so that stays text.
fn is_component(text: &str) -> bool {
    text.trim_start().starts_with(['{', '['])
        && serde_json::from_str::<&serde_json::value::RawValue>(text).is_ok()
}

pub(super) fn apply(path: &str, bytes: &[u8], picks: &mut Picks<'_>) -> Result<Vec<u8>, String> {
    if file_kind(path) == Some(FileKind::Structure) {
        return structure::apply(bytes, picks);
    }
    let source = source_text(bytes)?;
    let mut patch = Patch {
        source,
        result: String::new(),
        copied: 0,
    };
    walk(path, source, |key, text, value, map| {
        if !is_of_goal(path, key)
            && let Some(target) = picks.take(key, text)
        {
            patch.replace(value, map, target);
        }
    })?;
    if patch.copied == 0 {
        return Ok(bytes.to_vec());
    }
    patch.result.push_str(&source[patch.copied..]);
    Ok(patch.result.into_bytes())
}

fn source_text(bytes: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(bytes).map_err(|error| format!("invalid datapack UTF-8: {error}"))
}

/// Text worth a translator's time; macro lines are filled in at run time.
fn eligible(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains("$(")
}

fn walk(
    path: &str,
    source: &str,
    emit: impl FnMut(&str, &str, Value<'_>, SourceMap<'_>),
) -> Result<(), String> {
    let mut walk = Walk {
        key: String::new(),
        emit,
    };
    let input = source.strip_prefix('\u{feff}').unwrap_or(source);
    let base = source.len() - input.len();
    match file_kind(path) {
        Some(FileKind::Function) => command::visit(source, |number, argument, map| {
            loot::of_command(number, argument, map, &mut walk)
                .map_err(|error| format!("mcfunction line {number}: {error}"))
        }),
        Some(FileKind::Advancement) => {
            let root = value::parse_advancement(input, base)?;
            let [display, criteria] = root.fields(["display", "criteria"])?;
            if let Some(display) = display {
                let [title, description] = display.fields(["title", "description"])?;
                let mut fields = [("description", description), ("title", title)];
                fields.sort_unstable_by_key(|(_, value)| {
                    value.map_or(usize::MAX, |value| value.start)
                });
                for (field, value) in fields {
                    if let Some(value) = value {
                        walk.component(
                            format_args!("display.{field}"),
                            value,
                            SourceMap::Direct(0),
                        )?;
                    }
                }
            }
            if let Some(criteria) = criteria {
                criteria.members(|name, value| {
                    if is_goal(&name) {
                        let key = format!("{GOAL}{name}");
                        (walk.emit)(&key, &name, value, SourceMap::Direct(0));
                    }
                    Ok(())
                })?;
            }
            Ok(())
        }
        Some(kind @ (FileKind::LootTable | FileKind::ItemModifier | FileKind::Dialog)) => {
            let name = match kind {
                FileKind::ItemModifier => "item modifier",
                FileKind::Dialog => "dialog",
                _ => "loot table",
            };
            let root = value::parse_file(input, base)
                .map_err(|error| format!("invalid {name} JSON: {error}"))?;
            loot::visit(root, kind, &mut walk).map_err(|error| format!("{name}: {error}"))
        }
        Some(FileKind::Names(names)) => {
            let root = value::parse_lenient(input, base)?;
            for (key, value) in names::find(root, names)? {
                walk.component(format_args!("{key}"), value, SourceMap::Direct(0))?;
            }
            Ok(())
        }
        Some(FileKind::Structure) | None => Err("not a supported datapack path".into()),
    }
}

struct Walk<Emit> {
    key: String,
    emit: Emit,
}

impl<Emit: FnMut(&str, &str, Value<'_>, SourceMap<'_>)> Walk<Emit> {
    fn component(
        &mut self,
        prefix: fmt::Arguments<'_>,
        value: Value<'_>,
        map: SourceMap<'_>,
    ) -> value::Parse<()> {
        self.key.clear();
        self.key.write_fmt(prefix).expect("writing to a String");
        let prefix_len = self.key.len();
        let (mut ordinal, mut words) = (0, 0);
        component::visit(value, &mut |literal, said| {
            // Count even skipped strings so later keys are unchanged when a
            // translation subsequently makes an earlier string empty.
            let count = match said {
                Said::AsText => &mut ordinal,
                Said::AsKey => &mut words,
            };
            *count += 1;
            let mark = said.mark();
            if let Some(text) = literal.text()?
                && eligible(&text)
            {
                self.key.truncate(prefix_len);
                write!(&mut self.key, ".{mark}{count:04}").expect("writing to a String");
                (self.emit)(&self.key, &text, literal, map);
            }
            Ok(())
        })
    }
}

struct Patch<'a> {
    source: &'a str,
    result: String,
    copied: usize,
}

impl Patch<'_> {
    fn replace(&mut self, value: Value<'_>, map: SourceMap<'_>, text: &str) {
        let mut token = String::new();
        let (range, mut token, map) = if let SourceMap::Nested(layer) = map {
            value.write_token(&mut token, text);
            layer.lift(value.range(), &token)
        } else {
            let last = value.write_head(&mut token, text);
            token.push(last);
            (value.range(), token, map)
        };
        match map {
            SourceMap::Direct(base) => {
                self.splice(base + range.start..base + range.end);
                self.result.push_str(&token);
            }
            SourceMap::Continued(pieces) => {
                // The last character is for the final line of a token that
                // goes on in others: at the end of a file one with nothing
                // on it is none.
                let last = token.pop();
                let first = pieces.partition_point(|piece| piece.logical.end <= range.start);
                for piece in &pieces[first..] {
                    let start = range.start.max(piece.logical.start);
                    let end = range.end.min(piece.logical.end);
                    if start < end {
                        let base = piece.original;
                        self.splice(
                            base + start - piece.logical.start..base + end - piece.logical.start,
                        );
                        self.result.push_str(&std::mem::take(&mut token));
                    }
                    if end == range.end {
                        self.result.extend(last);
                        break;
                    }
                }
            }
            SourceMap::Nested(_) => unreachable!("lifted out of every token around it"),
        }
    }

    fn splice(&mut self, range: Range<usize>) {
        if self.copied == 0 {
            self.result.reserve(self.source.len());
        }
        self.result.push_str(&self.source[self.copied..range.start]);
        self.copied = range.end;
    }
}
