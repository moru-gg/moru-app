//! Packs of Prism and MultiMC: a folder with a list of parts and one of
//! settings, and the game folder beside them; or a ZIP of such a folder.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{Item, Pieces, Told};
use crate::archive::{Member, Zip};
use crate::error::Error;
use crate::files;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::setup::Version;
use crate::sites::Site;

pub(crate) const SETTINGS: &str = "instance.cfg";
pub(crate) const PARTS: &str = "mmc-pack.json";
/// What the game folder is called, the way of today first.
pub(crate) const GAMES: [&str; 2] = [".minecraft", "minecraft"];

/// What they call the game and each loader.
pub(crate) const GAME: &str = "net.minecraft";
pub(crate) const LOADERS: [(&str, LoaderKind); 4] = [
    ("net.fabricmc.fabric-loader", LoaderKind::Fabric),
    ("org.quiltmc.quilt-loader", LoaderKind::Quilt),
    ("net.neoforged", LoaderKind::NeoForge),
    ("net.minecraftforge", LoaderKind::Forge),
];

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Parts {
    pub components: Vec<Part>,
    #[serde(default)]
    pub format_version: u32,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Part {
    pub uid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub important: bool,
}

impl Parts {
    pub(crate) fn version(&self) -> Option<Version> {
        let of = |uid: &str| {
            let part = self.components.iter().find(|part| part.uid == uid);
            part.and_then(|part| part.version.clone())
        };
        Some(Version {
            game: of(GAME)?,
            loader: LOADERS.iter().find_map(|(uid, kind)| {
                Some(LoaderVersion {
                    kind: *kind,
                    version: of(uid)?,
                })
            }),
        })
    }
}

/// `key=value` lines, as Qt writes them: a value may stand in quotes, and
/// what would end it has a backslash before it.
pub(crate) fn settings(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            Some((key.trim().to_owned(), unquoted(value.trim())))
        })
        .collect()
}

fn unquoted(value: &str) -> String {
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    let mut out = String::with_capacity(value.len());
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('x') => {
                // Up to four digits of a letter's number, and as many again
                // for one that needs two numbers.
                let digits: String = letters
                    .clone()
                    .take_while(char::is_ascii_hexdigit)
                    .collect();
                let digits = &digits[..digits.len().min(4)];
                letters.by_ref().take(digits.len()).for_each(drop);
                let number = u32::from_str_radix(digits, 16).ok();
                out.extend(number.and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// What it says about memory and Java, when it wants something of its own.
pub(crate) fn memory(settings: &HashMap<String, String>) -> Option<u32> {
    let of = |key: &str| settings.get(key).map(String::as_str);
    (of("OverrideMemory") == Some("true"))
        .then(|| of("MaxMemAlloc")?.parse().ok())
        .flatten()
}

pub(crate) fn java_args(settings: &HashMap<String, String>) -> Vec<String> {
    if settings.get("OverrideJavaArgs").map(String::as_str) != Some("true") {
        return Vec::new();
    }
    let args = settings.get("JvmArgs").map(String::as_str).unwrap_or("");
    args.split_whitespace()
        // Memory goes by its own setting.
        .filter(|arg| !arg.starts_with("-Xmx") && !arg.starts_with("-Xms"))
        .map(str::to_owned)
        .collect()
}

/// What is written down of a file that came from a site.
pub(crate) struct Note {
    pub name: String,
    pub item: Item,
    pub sha1: Option<String>,
}

/// What the mods with a note in `index` are at their sites, by file name.
pub(crate) fn items(index: &std::path::Path) -> HashMap<String, Item> {
    let notes = notes(index).map(|note| (note.name, note.item));
    notes.collect()
}

/// The notes in `index`. Prism keeps them as packwiz has them.
pub(crate) fn notes(index: &std::path::Path) -> impl Iterator<Item = Note> {
    let notes = std::fs::read_dir(index).into_iter().flatten().flatten();
    let notes = notes.filter_map(|entry| std::fs::read_to_string(entry.path()).ok());
    notes.filter_map(|text| note(&text))
}

fn note(text: &str) -> Option<Note> {
    let note: toml::Table = text.parse().ok()?;
    let name = note.get("filename")?.as_str()?.to_owned();
    let of = |key: &str| note.get("download")?.get(key)?.as_str();
    let sha1 = of("hash").filter(|_| of("hash-format") == Some("sha1"));
    let sha1 = sha1.map(str::to_lowercase);
    let site = note.get("update")?;
    let item = if let Some(modrinth) = site.get("modrinth") {
        Item {
            site: Site::Modrinth,
            project: modrinth.get("mod-id")?.as_str()?.to_owned(),
            version: modrinth
                .get("version")
                .and_then(|version| Some(version.as_str()?.to_owned())),
        }
    } else {
        let curseforge = site.get("curseforge")?;
        Item {
            site: Site::CurseForge,
            project: curseforge.get("project-id")?.as_integer()?.to_string(),
            version: curseforge
                .get("file-id")
                .and_then(|file| Some(file.as_integer()?.to_string())),
        }
    };
    Some(Note { name, item, sha1 })
}

pub(super) fn read(zip: &mut Zip, members: &[Member]) -> Result<Option<Told>, Error> {
    // In a folder of its own, or not.
    let above = members.iter().find_map(|member| {
        let above = member.name.strip_suffix(PARTS)?;
        (above.is_empty() || above.ends_with('/') && above.matches('/').count() == 1)
            .then(|| above.to_owned())
    });
    let Some(above) = above else {
        return Ok(None);
    };
    let parts = zip.read(&format!("{above}{PARTS}"))?.unwrap_or_default();
    let parts: Parts = files::json(&parts, PARTS)?;
    let version = parts
        .version()
        .ok_or_else(|| Error::unreadable(PARTS, "no version of the game"))?;
    let settings_file = zip.read(&format!("{above}{SETTINGS}"))?.unwrap_or_default();
    let settings = settings(&String::from_utf8_lossy(&settings_file));
    let of = |key: &str| settings.get(key).cloned().unwrap_or_default();
    let mut folders = GAMES.map(|name| format!("{above}{name}/"));
    // The newer name goes over the older one.
    folders.reverse();
    Ok(Some(Told {
        name: of("name"),
        version_name: match of("ExportVersion") {
            version if version.is_empty() => of("ManagedPackVersionName"),
            version => version,
        },
        site: Site::File,
        version: version.checked()?,
        advised_memory_mb: memory(&settings),
        java_args: java_args(&settings),
        pieces: Pieces::new(),
        folders: folders.into(),
        numbers: Vec::new(),
    }))
}
