//! CurseForge's packs: a ZIP with the numbers of files at CurseForge, and
//! what goes over them.

use serde::Deserialize;

use super::{Number, Pieces, Told, loader_number};
use crate::error::Error;
use crate::files;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::setup::Version;
use crate::sites::Site;

pub(crate) const MANIFEST: &str = "manifest.json";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    minecraft: Minecraft,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    files: Vec<Listed>,
    #[serde(default)]
    overrides: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Minecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ModLoader>,
    #[serde(default)]
    recommended_ram: Option<u32>,
}

#[derive(Deserialize)]
struct ModLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct Listed {
    #[serde(rename = "projectID")]
    project: u32,
    #[serde(rename = "fileID")]
    file: u32,
    #[serde(default = "yes")]
    required: bool,
}

fn yes() -> bool {
    true
}

/// None for a `manifest.json` of something else.
pub(crate) fn read(manifest: &[u8]) -> Result<Option<Told>, Error> {
    let value: serde_json::Value = files::json(manifest, MANIFEST)?;
    if value.get("minecraft").is_none() || value.get("files").is_none() {
        return Ok(None);
    }
    let manifest: Manifest =
        serde_json::from_value(value).map_err(|error| Error::unreadable(MANIFEST, error))?;
    let game = manifest.minecraft.version;
    let loaders = &manifest.minecraft.mod_loaders;
    let loader = loaders
        .iter()
        .find(|loader| loader.primary)
        .or(loaders.first())
        .map(|listed| {
            loader(&listed.id, &game)
                .ok_or_else(|| Error::unreadable(MANIFEST, format!("no loader is {}", listed.id)))
        })
        .transpose()?;
    let folder = match manifest.overrides.trim_matches('/') {
        "" => "overrides",
        folder => folder,
    };
    let numbers = manifest.files.iter().map(|file| Number {
        project: file.project,
        file: file.file,
        is_off: !file.required,
    });
    Ok(Some(Told {
        numbers: numbers.collect(),
        folders: vec![format!("{folder}/")],
        name: manifest.name,
        version_name: manifest.version,
        site: Site::CurseForge,
        advised_memory_mb: manifest.minecraft.recommended_ram.filter(|mb| *mb > 0),
        version: Version { game, loader }.checked()?,
        java_args: Vec::new(),
        pieces: Pieces::new(),
    }))
}

/// `forge-47.4.0`, `neoforge-1.20.1-47.1.106`, `fabric-0.16.10-1.21.1`.
pub(crate) fn loader(id: &str, game: &str) -> Option<LoaderVersion> {
    let (kind, version) = id.split_once('-')?;
    Some(LoaderVersion {
        kind: LoaderKind::parse(kind)?,
        version: loader_number(version, game),
    })
}
