//! Modrinth's packs, `.mrpack`: a list of files with their addresses, and
//! what goes over them.
//! <https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack>

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Item, Piece, Pieces, Told, loader_number, switched};
use crate::error::Error;
use crate::files;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::setup::Version;
use crate::sites::Site;

pub(crate) const INDEX: &str = "modrinth.index.json";

/// What the format calls each loader.
pub(crate) const LOADERS: [(&str, LoaderKind); 4] = [
    ("fabric-loader", LoaderKind::Fabric),
    ("quilt-loader", LoaderKind::Quilt),
    ("neoforge", LoaderKind::NeoForge),
    ("forge", LoaderKind::Forge),
];

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Index {
    pub format_version: u32,
    pub game: String,
    pub version_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub files: Vec<Listed>,
    pub dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Listed {
    pub path: String,
    pub hashes: Hashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Env>,
    pub downloads: Vec<String>,
    #[serde(default)]
    pub file_size: u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Hashes {
    pub sha1: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Env {
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub server: String,
}

pub(crate) fn read(index: &[u8], hosts: &[String]) -> Result<Told, Error> {
    let index: Index = files::json(index, INDEX)?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err(Error::unreadable(INDEX, "a newer format than moru knows"));
    }
    let game = index
        .dependencies
        .get("minecraft")
        .ok_or_else(|| Error::unreadable(INDEX, "no version of the game"))?;
    let loader = LOADERS.iter().find_map(|(name, kind)| {
        let version = index.dependencies.get(*name)?;
        Some(LoaderVersion {
            kind: *kind,
            version: loader_number(version, game),
        })
    });
    let mut pieces = Pieces::new();
    for file in index.files {
        if file.env.is_some_and(|env| env.client == "unsupported") {
            continue;
        }
        let path = file.path.replace('\\', "/");
        files::inside(std::path::Path::new(""), &path)?;
        let is_allowed = |url: &String| hosts.iter().any(|host| url.starts_with(host.as_str()));
        let mut urls = file.downloads;
        // Anybody can make such a file, and what it names is run.
        if !urls.iter().any(is_allowed) {
            let from = urls.first().cloned().unwrap_or_default();
            return Err(Error::unreadable(path, format!("it is from {from}")));
        }
        urls.retain(is_allowed);
        let (path, is_off) = switched(path);
        let piece = Piece {
            is_off,
            item: urls.iter().find_map(|url| item(url)),
            sha1: file.hashes.sha1.to_ascii_lowercase(),
            sha512: file.hashes.sha512,
            size: file.file_size,
            urls,
            ..Piece::default()
        };
        pieces.insert(path, piece);
    }
    Ok(Told {
        name: index.name,
        version_name: index.version_id,
        site: Site::File,
        version: Version {
            game: game.clone(),
            loader,
        }
        .checked()?,
        advised_memory_mb: None,
        java_args: Vec::new(),
        pieces,
        folders: ["overrides/", "client-overrides/"]
            .map(str::to_owned)
            .into(),
        numbers: Vec::new(),
    })
}

/// `https://cdn.modrinth.com/data/<project>/versions/<version>/<file>`
pub(crate) fn item(url: &str) -> Option<Item> {
    let (_, rest) = url.split_once("/data/")?;
    let mut parts = rest.split('/');
    let (project, word, version) = (parts.next()?, parts.next()?, parts.next()?);
    (word == "versions").then(|| Item {
        site: Site::Modrinth,
        project: project.to_owned(),
        version: Some(version.to_owned()),
    })
}
