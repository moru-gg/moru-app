//! What a map asks resource packs for by name: lines of language files, fonts
//! and the looks of items. A pack that came apart from its map is known by
//! having them.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use regex::bytes::Regex;

use super::resources::{Resources, asset};
use super::save::Archive;
use super::save::disk::{inventory, slashed};
use super::save::packs::{folder_of, open_pack};
use super::scan;
use super::{AskedFor, Asset};
use crate::glossary::vanilla;
use crate::handlers::extract_language_text;
use crate::progress::{ControlledScanError, CopyStep, Observer, ScanPhase};

/// Fonts of the game.
const GAMES_FONTS: [&str; 4] = ["default", "uniform", "alt", "illageralt"];

/// Hears what a scan reads for another observer, and notes the names in it.
pub(super) struct Asking<'o, O> {
    observer: &'o O,
    names: Mutex<AskedFor>,
}

impl<'o, O: Observer> Asking<'o, O> {
    pub fn new(observer: &'o O) -> Self {
        Asking {
            observer,
            names: Mutex::default(),
        }
    }

    /// The names a resource pack is needed for.
    pub fn into_names(self, resources: &Resources) -> AskedFor {
        let mut names = self
            .names
            .into_inner()
            .unwrap_or_else(|error| error.into_inner());
        let mut known: HashSet<String> = HashSet::new();
        for (path, bytes) in resources.all_languages() {
            let lines = extract_language_text(path, &crate::text::decode(bytes));
            known.extend(lines.into_iter().flat_map(|lines| lines.into_keys()));
        }
        let games = vanilla::lang_file("en_us").unwrap_or_default();
        names.retain(|(kind, name)| match kind {
            Asset::Line => !known.contains(name) && !games.contains_key(name),
            Asset::Font => {
                let own = name.strip_prefix("minecraft:").unwrap_or(name);
                !GAMES_FONTS.contains(&own)
            }
            Asset::Look => name.contains(':') && !name.starts_with("minecraft:"),
        });
        names
    }
}

impl<O: Observer> Observer for Asking<'_, O> {
    const PAIR_ONLY: bool = O::PAIR_ONLY;
    const TRANSLATIONS: bool = O::TRANSLATIONS;
    const TEXTS: bool = O::TEXTS;

    fn check(&self) -> Result<(), ControlledScanError> {
        self.observer.check()
    }

    fn begin(&self, phase: ScanPhase, total: Option<usize>) {
        self.observer.begin(phase, total);
    }

    fn wants(&self, bytes: &[u8]) -> bool {
        static NAMED: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("(?-u)translate|font|item_model").expect("a valid regex"));
        let found = NAMED.find_iter(bytes).filter_map(|named| {
            let kind = match named.as_bytes() {
                b"translate" => Asset::Line,
                b"font" => Asset::Font,
                _ => Asset::Look,
            };
            Some((kind, value_of(bytes, named.range())?.to_owned()))
        });
        let found: Vec<(Asset, String)> = found.collect();
        if !found.is_empty() {
            let mut names = self.names.lock().unwrap_or_else(|error| error.into_inner());
            names.extend(found);
        }
        self.observer.wants(bytes)
    }

    fn found(&self, read: &[crate::scanner::TranslationFile]) {
        self.observer.found(read);
    }

    fn advance(&self) {
        self.observer.advance();
    }

    fn done(&self, step: CopyStep, bytes: u64, of: u64) {
        self.observer.done(step, bytes, of);
    }
}

/// The name that is the value of the field called what stands at `field`: in
/// NBT, or in JSON or a command, however deep in quotes that is.
fn value_of(bytes: &[u8], field: Range<usize>) -> Option<&str> {
    let (before, after) = (&bytes[..field.start], &bytes[field.end..]);
    let is_name = |byte: &u8| byte.is_ascii_alphanumeric() || b"_.-:/".contains(byte);
    let name = if before.ends_with(&[8, 0, field.len() as u8]) {
        let (size, value) = after.split_first_chunk()?;
        let value = value.get(..usize::from(u16::from_be_bytes(*size)))?;
        value.iter().all(is_name).then_some(value)?
    } else {
        let start = after.iter().position(|byte| !b"\\\"'=: ".contains(byte))?;
        let (between, value) = after.split_at(start);
        let end = value.iter().position(|byte| !is_name(byte))?;
        // A sentence is no key.
        let is_value =
            between.iter().any(|byte| b":=".contains(byte)) && b"\\\"',}]".contains(&value[end]);
        is_value.then_some(&value[..end])?
    };
    let name = std::str::from_utf8(name).ok()?;
    (name.len() > 2 && name.contains(['.', ':', '_'])).then_some(name)
}

/// How many of the names in `asked` the resource pack at `path` has.
pub fn pack_has(path: &Path, asked: &AskedFor) -> Result<usize, String> {
    let mut pack = Members::of(path)?;
    let names = pack.names();
    let assets: HashSet<&str> = names.iter().filter_map(|name| asset(name)).collect();
    let mut lines: HashSet<String> = HashSet::new();
    for name in &names {
        let is_language = asset(name).is_some_and(|asset| {
            let name = asset.rsplit('/').next().unwrap_or_default();
            asset.contains("/lang/") && name.to_ascii_lowercase().starts_with("en_us.")
        });
        if is_language && let Ok(bytes) = pack.read(name) {
            let read = extract_language_text(name, &crate::text::decode(&bytes));
            lines.extend(read.into_iter().flat_map(|lines| lines.into_keys()));
        }
    }
    let has = |(kind, name): &&(Asset, String)| {
        let (space, own) = name.split_once(':').unwrap_or(("minecraft", name));
        match kind {
            Asset::Line => lines.contains(name),
            Asset::Font => assets.contains(&*format!("{space}/font/{own}.json")),
            Asset::Look => assets.contains(&*format!("{space}/items/{own}.json")),
        }
    };
    Ok(asked.iter().filter(has).count())
}

/// The files of a resource pack, as a zip or as a folder.
enum Members {
    Zip(Archive),
    Folder(PathBuf),
}

impl Members {
    fn of(path: &Path) -> Result<Self, String> {
        match path.is_dir() {
            true => folder_of(path).map(Members::Folder),
            false => open_pack(path).map(Members::Zip),
        }
    }

    fn names(&self) -> Vec<String> {
        match self {
            Members::Zip(zip) => {
                let names = zip.file_names().filter_map(Result::ok);
                names.map(|name| name.into_owned()).collect()
            }
            Members::Folder(root) => {
                let entries = inventory(root).unwrap_or_default();
                entries.iter().map(|entry| slashed(&entry.path)).collect()
            }
        }
    }

    fn read(&mut self, name: &str) -> io::Result<Vec<u8>> {
        match self {
            Members::Zip(zip) => {
                let index = zip.index_for_name(name).ok_or(io::ErrorKind::NotFound)?;
                scan::read_member(zip, index)
            }
            Members::Folder(root) => fs::read(root.join(name)),
        }
    }
}
