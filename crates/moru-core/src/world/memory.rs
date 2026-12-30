//! What a mod keeps in a world by the very words of a file, such as which
//! lines of a list are done. With other words in the file none of them is.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::nbt::{COMPOUND, LIST, STRING, Tag};
use super::scan::unpack;
use crate::mangchi::is_phrase;
use crate::parallel::*;
use crate::text;

/// Folders of a world that have its blocks, or keep nothing by its words.
const OTHERS: [&str; 6] = [
    "region",
    "entities",
    "poi",
    "datapacks",
    "advancements",
    "stats",
];
/// What is larger is a map of the world or the like.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// Whether a world in the folder `saves` has something written down that the
/// file `before` says and `after`, which is to replace it, doesn't. A word by
/// itself can be anything there.
pub fn remembers(saves: &Path, before: &[u8], after: &[u8]) -> bool {
    let mut lost = HashSet::new();
    says(&text::decode(before), &mut |said| {
        lost.insert(said.to_owned());
        false
    });
    says(&text::decode(after), &mut |said| {
        lost.remove(said);
        false
    });
    let is_lost = |text: &str| says(text, &mut |said| lost.contains(said));
    !lost.is_empty() && files(saves).par_iter().any(|path| has(path, &is_lost))
}

/// Whether one of the lines of a text, or of what stands between quotes in it,
/// `is_one`. Each comes without its colours and what is around its words.
fn says(text: &str, is_one: &mut dyn FnMut(&str) -> bool) -> bool {
    let mut is_one = |text: &str| {
        let mut is_code = false;
        let bare: Cow<'_, str> = match text.contains('§') {
            true => text
                .chars()
                .filter(|&c| {
                    let is_colour = is_code || c == '§';
                    is_code = c == '§';
                    !is_colour
                })
                .collect(),
            false => text.into(),
        };
        let words = bare.trim_matches(|c: char| !c.is_alphanumeric());
        is_phrase(words) && is_one(words)
    };
    text.split(['\n', '|', ';']).any(&mut is_one) || quoted(text).any(|text| is_one(&text))
}

/// What stands between quotes, as in JSON.
fn quoted(text: &str) -> impl Iterator<Item = Cow<'_, str>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let inside = rest.split_once('"')?.1;
        let mut is_escaped = false;
        let end = inside.find(|c: char| {
            let is_end = c == '"' && !is_escaped;
            is_escaped = c == '\\' && !is_escaped;
            is_end
        })?;
        let said = &inside[..end];
        rest = &inside[end + 1..];
        let plain = said.contains('\\').then(|| format!("\"{said}\""));
        let plain = plain.and_then(|json| serde_json::from_str(&json).ok());
        Some(plain.map_or(Cow::Borrowed(said), Cow::Owned))
    })
}

/// The files of the worlds in `saves` that a mod may keep something in.
fn files(saves: &Path) -> Vec<PathBuf> {
    let below = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten();
    let worlds = below(saves).map(|entry| entry.path());
    // A world itself can be a link to where somebody has the room for it.
    let mut folders: Vec<PathBuf> = worlds.filter(|path| path.is_dir()).collect();
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in below(&folder) {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !OTHERS.contains(&&*name) => {
                    folders.push(entry.path());
                }
                Ok(kind) if kind.is_file() && may_keep(&name) => files.push(entry.path()),
                _ => {}
            }
        }
    }
    files
}

fn may_keep(name: &str) -> bool {
    let is_picture = name.starts_with("map_") && name.ends_with(".dat");
    let others = [".mca", ".mcc", ".mcr", ".png", ".lock", ".zip", ".jar"];
    !is_picture && !others.iter().any(|end| name.ends_with(end))
}

fn has(path: &Path, is_lost: &impl Fn(&str) -> bool) -> bool {
    if fs::metadata(path).is_ok_and(|file| file.len() > MAX_FILE) {
        return false;
    }
    // Nobody can say of a file that can't be read that there is nothing in it.
    let Ok(bytes) = fs::read(path) else {
        return true;
    };
    let Ok((_, bytes)) = unpack(&bytes) else {
        return false;
    };
    match Tag::root(&bytes) {
        Ok(root) => is_in(root, is_lost),
        Err(_) => std::str::from_utf8(&bytes).is_ok_and(is_lost),
    }
}

fn is_in(tag: Tag<'_>, is_lost: &impl Fn(&str) -> bool) -> bool {
    match tag.ty {
        STRING => tag.string().is_some_and(|text| is_lost(&text)),
        LIST => tag.list().any(|tag| is_in(tag, is_lost)),
        COMPOUND => tag
            .compound()
            .any(|(name, tag)| std::str::from_utf8(name).is_ok_and(is_lost) || is_in(tag, is_lost)),
        _ => false,
    }
}
