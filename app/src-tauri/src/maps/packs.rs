//! Which resource pack a map is played with, when the two came apart.

use std::fs;
use std::path::{Path, PathBuf};

use moru_core::scanner::overrides::parse_enabled_packs;
use moru_core::world::{self, AskedFor, MapInfo};
use moru_runtime::{PACKS, game_of};
use serde::Serialize;

use crate::{Selection, Workbench, path_text};

/// Files beside a map that are looked into for its resource pack: a folder of
/// downloads can have thousands.
const LOOKED_INTO: usize = 200;

/// The resource pack a map is read with.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PackInUse {
    pub name: String,
    pub path: String,
    pub from: PackFrom,
    pub bytes: u64,
    /// Whether it says it is for the map's game version.
    pub fits: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackFrom {
    /// The map has it itself.
    Map,
    Given,
    /// Found in the `resourcepacks` of the game the world is played in.
    Instance,
}

/// One that lies beside the map and seems to be its: only offered.
/// [`Workbench::give_map_pack`] takes its path.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PackOffer {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    /// How many of the lines, fonts and models that the map asks for by name
    /// are in it, and how many it asks for.
    pub has: usize,
    pub of: usize,
}

impl PackInUse {
    pub(crate) fn of(map: &Selection, info: &MapInfo) -> Option<Self> {
        let pack = info.pack.as_ref()?;
        let (from, path) = match &map.map_pack {
            Some(pack) if map.pack_said => (PackFrom::Given, pack.clone()),
            Some(pack) => (PackFrom::Instance, pack.clone()),
            None => (PackFrom::Map, map.path.join(&pack.name)),
        };
        let name = Path::new(&pack.name).file_name();
        Some(Self {
            name: name.unwrap_or_default().to_string_lossy().into_owned(),
            path: path_text(&path),
            from,
            bytes: pack.bytes,
            fits: pack.fits,
        })
    }
}

/// A resource pack that may be a map's.
struct Candidate {
    path: PathBuf,
    /// How much of what the map asks for by name it has.
    has: usize,
    /// The game has it switched on.
    on: bool,
    /// It is called after the map.
    named: bool,
}

/// The one of `packs` that is the most likely the pack of the map called
/// `name`. What the map asks for is the surest sign; only a map that asks for
/// nothing goes by the others.
fn likeliest(
    packs: impl IntoIterator<Item = PathBuf>,
    asks: &AskedFor,
    name: &str,
    on: &[String],
) -> Option<Candidate> {
    let of_map = packs.into_iter().filter_map(|path| {
        let file = path.file_name()?.to_string_lossy().into_owned();
        let pack = Candidate {
            has: world::pack_has(&path, asks).ok()?,
            on: on.contains(&format!("file/{file}")),
            named: is_named_after(&file, name),
            path,
        };
        let is_its = match asks.is_empty() {
            true => pack.named,
            false => pack.has > 0,
        };
        is_its.then_some(pack)
    });
    of_map.max_by_key(|pack| (pack.has, pack.on, pack.named))
}

/// Whether two names share a word that only one map is called by.
fn is_named_after(pack: &str, map: &str) -> bool {
    const ANY: [&str; 12] = [
        "resource",
        "resources",
        "resourcepack",
        "texture",
        "textures",
        "pack",
        "world",
        "adventure",
        "minecraft",
        "java",
        "edition",
        "version",
    ];
    let words = |name: &str| -> Vec<String> {
        name.to_lowercase()
            .split(|char: char| !char.is_alphanumeric())
            .filter(|word| word.chars().count() > 3 && !ANY.contains(word))
            .filter(|word| !word.chars().all(|char| char.is_ascii_digit()))
            .map(str::to_owned)
            .collect()
    };
    let map = words(map);
    words(pack).iter().any(|word| map.contains(word))
}

/// What could be a resource pack in `folder`, the newest first.
fn packs_among(folder: &Path, not: &[PathBuf]) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut packs: Vec<_> = entries
        .filter_map(|entry| {
            let path = entry.path();
            let ext = path.extension().map(|ext| ext.to_ascii_lowercase());
            let is_file = ext.is_some_and(|ext| ext == "zip" || ext == "mrpack");
            let meta = path.metadata().ok()?;
            let is_pack = is_file || path.join("pack.mcmeta").is_file();
            (is_pack && !not.contains(&path)).then(|| (meta.modified().ok(), path))
        })
        .collect();
    packs.sort_by(|a, b| b.cmp(a));
    packs.truncate(LOOKED_INTO);
    packs.into_iter().map(|(_, path)| path).collect()
}

/// The one of the packs in `file`, a modpack's, that the map asks for. When
/// none of them is that, the error names them all.
pub(crate) fn pack_among(file: &Path, info: &MapInfo) -> Result<PathBuf, String> {
    let packs = world::packs_in(file).unwrap_or_default();
    let packs = packs.into_iter().map(|pack| pack.path);
    match likeliest(packs, &info.asks, &info.name, &[]) {
        Some(found) => Ok(found.path),
        None => world::find_pack(file),
    }
}

impl Workbench {
    /// The resource pack in the game's folder that the world `map` is played
    /// with.
    pub(crate) fn pack_in_game(&self, map: &Selection, info: &MapInfo) -> Option<PathBuf> {
        let game = game_of(&world::folder(&map.path)?)?;
        let options = fs::read_to_string(game.join("options.txt")).unwrap_or_default();
        let on = parse_enabled_packs(&options).unwrap_or_default();
        let packs = packs_among(&game.join(PACKS), &self.packs_made(&map.path));
        let found = likeliest(packs, &info.asks, &info.name, &on)?;
        Some(found.path)
    }

    /// The resource pack of `map` among the files beside it, to be asked for.
    pub(crate) fn pack_beside(&self, map: &Selection, info: &MapInfo) -> Option<PackOffer> {
        let mut not = self.packs_made(&map.path);
        not.push(map.path.clone());
        let files = packs_among(map.path.parent()?, &not);
        let packs = files
            .into_iter()
            .flat_map(|file| match world::pack_at(&file) {
                Some(pack) => vec![pack],
                None => world::packs_in(&file).unwrap_or_default(),
            });
        let packs: Vec<world::PackAt> = packs.collect();
        let paths = packs.iter().map(|pack| pack.path.clone());
        let found = likeliest(paths, &info.asks, &info.name, &[])?;
        let pack = packs.into_iter().find(|pack| pack.path == found.path)?;
        Some(PackOffer {
            name: pack.name,
            path: path_text(&pack.path),
            bytes: pack.bytes,
            has: found.has,
            of: info.asks.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_called_after_its_map() {
        let after = |pack, map| is_named_after(pack, map);
        assert!(after(
            "Castle Resource Pack v2.2.2f.zip",
            "Castle APOTHEOSIS 2.2.2f"
        ));
        assert!(!after(
            "Faithful 32x - 1.20.1.zip",
            "Castle APOTHEOSIS 2.2.2f"
        ));
        // Any map is a world, and many packs are for the same game version.
        assert!(!after(
            "World Resource Pack 1.20.1.zip",
            "Castle World 1.20.1"
        ));
    }
}
