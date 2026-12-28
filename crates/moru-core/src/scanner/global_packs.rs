//! Global Packs loads packs from folders its config names, each a pack or a
//! folder of packs, besides those a scan looks in anyway.
//! https://github.com/BrazierModding/Global-Packs

use std::path::Path;

use crate::archive::{self, Overlay};
use crate::handlers::PACK_ROOTS;
use crate::text;

/// It went by another name until Java 1.21.
const CONFIGS: [&str; 2] = [
    "config/global_packs.toml",
    "config/global_data_and_resourcepacks.toml",
];

/// Folder → file type, as in [`PACK_ROOTS`].
pub(super) fn roots(modpack: &Path, overlay: Option<&Overlay>) -> Vec<(String, &'static str)> {
    let read = |path: &&str| archive::read_path_over(modpack, path, overlay).ok();
    let Some(config) = CONFIGS.iter().find_map(read) else {
        return Vec::new();
    };
    let config: toml::Table = text::decode(&config).parse().unwrap_or_default();
    let mut found = Vec::new();
    for file_type in ["datapacks", "resourcepacks"] {
        for list in ["required", "optional"] {
            let folders = config.get(file_type).and_then(|lists| lists.get(list));
            for folder in folders
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(folder) = folder.as_str().map(|folder| folder.trim_matches('/')) else {
                    continue;
                };
                let is_known = PACK_ROOTS.iter().any(|(root, _)| *root == folder);
                if archive::is_safe_name(folder) && !is_known {
                    found.push((folder.to_owned(), file_type));
                }
            }
        }
    }
    found
}
