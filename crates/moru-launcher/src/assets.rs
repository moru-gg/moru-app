//! The game's sounds and languages: thousands of files by their hash, and an
//! index with their names.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::Deserialize;

use crate::download::{Checksum, Fetch};
use crate::error::Error;
use crate::files;
use crate::sites::Sites;
use crate::store::{Store, place};

#[derive(Debug, Deserialize)]
pub(crate) struct Index {
    /// Until 1.7.2 the game looks for them by name.
    #[serde(default, rename = "virtual")]
    by_name: bool,
    /// Until 1.5.2, and in the game folder.
    #[serde(default)]
    map_to_resources: bool,
    objects: BTreeMap<String, Object>,
}

#[derive(Debug, Deserialize)]
struct Object {
    hash: String,
    size: u64,
}

/// Which of the files are meant.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Which<'l> {
    All,
    /// What the game does not start without, and these languages. Music,
    /// records and the languages nobody chose are most of the bytes (693 MB
    /// of 829 in 1.21.1).
    First(&'l [String]),
}

impl Index {
    pub(crate) fn files(
        &self,
        which: Which<'_>,
        store: &Store,
        sites: &Sites,
    ) -> Result<Vec<Fetch>, Error> {
        let wanted = self.objects.iter().filter(|(name, _)| match which {
            Which::First(languages) if !self.is_by_name() => !can_wait(name, languages),
            _ => true,
        });
        wanted
            .map(|(name, object)| {
                let checksum = Checksum::parse(&object.hash)
                    .filter(|checksum| matches!(checksum, Checksum::Sha1(_)))
                    .ok_or_else(|| Error::unreadable(name, "a bad checksum"))?;
                let hash = checksum.to_string();
                let url = format!("{}/{}/{hash}", sites.assets, &hash[..2]);
                let file = Fetch::new(url, store.asset(&hash), checksum);
                Ok(file.size(object.size).called(name).listed())
            })
            .collect()
    }

    fn is_by_name(&self) -> bool {
        self.by_name || self.map_to_resources
    }

    /// The folder the game is given, with every file under its name where an
    /// old version needs that.
    pub(crate) fn folder(&self, id: &str, store: &Store, game: &Path) -> Result<PathBuf, Error> {
        if !self.is_by_name() {
            return Ok(store.assets());
        }
        let folder = if self.map_to_resources {
            game.join("resources")
        } else {
            files::inside(&store.assets().join("virtual"), id)?
        };
        let objects: Vec<_> = self.objects.iter().collect();
        objects.par_iter().try_for_each(|(name, object)| {
            let path = files::inside(&folder, name)?;
            if path
                .metadata()
                .is_ok_and(|found| found.len() == object.size)
            {
                return Ok(());
            }
            place(&store.asset(&object.hash.to_ascii_lowercase()), &path).map(|_| ())
        })?;
        Ok(folder)
    }
}

fn can_wait(name: &str, languages: &[String]) -> bool {
    let Some((_, path)) = name.split_once('/') else {
        return false;
    };
    if let Some(file) = path.strip_prefix("lang/") {
        let language = file.split('.').next().unwrap_or(file);
        // English is what the game falls back to.
        return !language.eq_ignore_ascii_case("en_us")
            && !languages
                .iter()
                .any(|chosen| chosen.eq_ignore_ascii_case(language));
    }
    path.starts_with("sounds/music/") || path.starts_with("sounds/records/")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn music_and_other_languages_wait() {
        let hash = |digit: &str| digit.repeat(40);
        let index: Index = serde_json::from_value(json!({"objects": {
            "minecraft/lang/en_us.json": {"hash": hash("1"), "size": 1},
            "minecraft/lang/ko_kr.json": {"hash": hash("2"), "size": 2},
            "minecraft/lang/ja_jp.json": {"hash": hash("3"), "size": 3},
            "minecraft/sounds/music/game/creative/creative1.ogg": {"hash": hash("4"), "size": 4},
            "minecraft/sounds/records/blocks.ogg": {"hash": hash("5"), "size": 5},
            "minecraft/sounds/dig/cloth1.ogg": {"hash": hash("6"), "size": 6},
            "pack.mcmeta": {"hash": hash("7"), "size": 7},
        }}))
        .unwrap();
        let store = Store::new("store");
        let korean = ["ko_KR".to_owned()];
        let files = |which| index.files(which, &store, &Sites::default()).unwrap();
        let sizes = |files: &[Fetch]| {
            files
                .iter()
                .filter_map(|file| file.size)
                .collect::<Vec<_>>()
        };
        let first = files(Which::First(&korean));
        assert_eq!(sizes(&first), [1, 2, 6, 7]);
        assert_eq!(files(Which::All).len(), 7);
        assert_eq!(
            first[0].urls,
            [format!(
                "https://resources.download.minecraft.net/11/{}",
                hash("1")
            )]
        );
    }

    #[test]
    fn an_old_version_finds_them_by_their_names() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("store"));
        let hash = "a".repeat(40);
        files::write(&store.asset(&hash), b"a sound").unwrap();
        let index: Index = serde_json::from_value(json!({
            "virtual": true,
            "objects": {"sounds/step/snow1.ogg": {"hash": hash, "size": 7}},
        }))
        .unwrap();
        let named = index.folder("legacy", &store, folder.path()).unwrap();
        assert_eq!(named, store.assets().join("virtual/legacy"));
        assert_eq!(
            files::read(&named.join("sounds/step/snow1.ogg")).unwrap(),
            b"a sound"
        );
    }
}
