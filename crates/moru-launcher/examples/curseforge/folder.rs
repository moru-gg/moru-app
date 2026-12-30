//! What lies in a pack's folder, and what its ZIP says that should.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use moru_core::archive::Archive;
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::site::Listed;

/// The SHA-1 of everything in a folder, by its path from there on.
pub(crate) fn sums(folder: &Path) -> BTreeMap<String, String> {
    fn walk(folder: &Path, name: &str, all: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = format!("{name}{}", entry.file_name().to_string_lossy());
            if path.is_dir() {
                walk(&path, &format!("{name}/"), all);
            } else if let Ok(bytes) = std::fs::read(&path) {
                all.insert(name, hex(&Sha1::digest(&bytes)));
            }
        }
    }
    let mut all = BTreeMap::new();
    walk(folder, "", &mut all);
    all
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the ZIP of a pack says: the numbers of its files, and what it brings
/// along itself.
pub(crate) struct Zipped {
    pub(crate) ids: Vec<u32>,
    brings: BTreeSet<String>,
}

impl Zipped {
    pub(crate) fn read(path: &Path) -> Result<Self, String> {
        let bad = |what: &str| format!("the pack's ZIP: {what}");
        let mut zip = Archive::open(path).map_err(|_| bad("it cannot be opened"))?;
        let manifest = zip.read("manifest.json").ok().flatten();
        let manifest: Value = manifest
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .ok_or_else(|| bad("it has no manifest"))?;
        let files = manifest["files"].as_array().into_iter().flatten();
        let ids = files.filter_map(|file| file["fileID"].as_u64());
        let folder = manifest["overrides"].as_str().unwrap_or("overrides");
        let folder = format!("{folder}/");
        let mut brings = BTreeSet::new();
        for name in zip.names() {
            let name = name
                .strip_prefix(&folder)
                .filter(|name| !name.ends_with('/'));
            brings.extend(name.map(str::to_owned));
        }
        Ok(Self {
            ids: ids.map(|id| id as u32).collect(),
            brings,
        })
    }
}

/// How much of what is listed lies in a pack's folder, byte for byte.
pub(crate) struct There {
    pub(crate) files: usize,
    pub(crate) bytes: u64,
}

pub(crate) fn compare(game: &Path, listed: &[Listed], brings: &Zipped) -> Result<There, String> {
    let sums = sums(game);
    let folders = ["mods", "resourcepacks", "shaderpacks", "datapacks"];
    let mut wrong = Vec::new();
    let mut there = There { files: 0, bytes: 0 };
    for file in listed {
        // What a maker lays over his own list wins.
        if folders
            .iter()
            .any(|folder| brings.brings.contains(&format!("{folder}/{}", file.name)))
        {
            continue;
        }
        let mut found = folders.iter().flat_map(|folder| {
            let name = format!("{folder}/{}", file.name);
            let off = format!("{name}.disabled");
            [sums.get(&name), sums.get(&off)].into_iter().flatten()
        });
        let is_right = match &file.sha1 {
            Some(sha1) => found.any(|sum| sum == sha1),
            None => found.next().is_some(),
        };
        if is_right {
            there.files += 1;
            there.bytes += file.bytes;
        } else {
            wrong.push(file.id.to_string());
        }
    }
    if wrong.is_empty() {
        return Ok(there);
    }
    Err(format!(
        "{} of {} files are missing or are others: {}",
        wrong.len(),
        listed.len(),
        wrong[..wrong.len().min(5)].join(", ")
    ))
}

/// A line in one of the pack's settings files that the person has changed.
pub(crate) struct Setting {
    file: String,
    line: String,
}

impl Setting {
    /// Turns the first thing off that is on.
    pub(crate) fn change(game: &Path, zip: &Zipped) -> Result<Self, String> {
        let names = zip.brings.iter().filter(|name| {
            let kind = name.rsplit_once('.').map(|(_, kind)| kind);
            name.starts_with("config/") && matches!(kind, Some("json" | "toml" | "properties"))
        });
        for name in names {
            let path = game.join(name);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let is_on = |line: &&str| {
                let line = line.trim_end_matches(',').trim_end();
                line.ends_with("=true") || line.ends_with("= true") || line.ends_with(": true")
            };
            let Some(line) = text.lines().find(is_on) else {
                continue;
            };
            let changed = line.replace("true", "false");
            let text = text.replacen(line, &changed, 1);
            std::fs::write(&path, text).map_err(|error| error.to_string())?;
            let line = changed.trim().trim_end_matches(',').to_owned();
            return Ok(Self {
                file: name.clone(),
                line,
            });
        }
        Err("no settings file of the pack has anything to switch off".to_owned())
    }

    pub(crate) fn is_kept(&self, game: &Path) -> bool {
        let text = std::fs::read_to_string(game.join(&self.file)).unwrap_or_default();
        let mut lines = text.lines().map(|line| line.trim().trim_end_matches(','));
        lines.any(|line| line == self.line)
    }
}

pub(crate) fn write_zip(path: &Path, manifest: &str) -> zip::result::ZipResult<()> {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path)?);
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, manifest.as_bytes())?;
    zip.finish()?;
    Ok(())
}

/// How many files there are below a folder, how many of them have the key in
/// them, and how long the longest way to one is.
pub(crate) fn with_key(folder: &Path, key: &str) -> (usize, usize, usize) {
    let (mut all, mut found, mut longest) = (0, 0, 0);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (more, others, long) = with_key(&path, key);
            (all, found, longest) = (all + more, found + others, longest.max(long));
        } else if let Ok(bytes) = std::fs::read(&path) {
            all += 1;
            longest = longest.max(path.to_string_lossy().chars().count());
            let mut parts = bytes.windows(key.len());
            found += usize::from(parts.any(|part| part == key.as_bytes()));
        }
    }
    (all, found, longest)
}
