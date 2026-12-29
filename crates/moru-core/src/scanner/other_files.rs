//! The files of a pack whose format nobody here knows. Only when the code of
//! every mod has been read is it known which of them have something to read, so
//! they are looked at after everything else.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rayon::prelude::*;
use xxhash_rust::xxh3::xxh3_64;

use super::cache::{MemberRecord, ScanCache};
use super::{
    ArchiveKind, ControlledScanError, LangType, Observer, Source, TranslationFile, mod_category,
};
use crate::archive::{self, Archive, Overlay};
use crate::handlers::{self, Handler};
use crate::jar::code_text::{CodeMod, Reads};
use crate::parsers::Entries;
use crate::structured::{menu, other};

/// Folders of a mod whose files the game reads itself, and which have nothing
/// in them that anybody reads.
const GAMES: [&str; 24] = [
    "advancement",
    "advancements",
    "atlases",
    "blockstates",
    "dimension",
    "dimension_type",
    "equipment",
    "font",
    "items",
    "lang",
    "loot_table",
    "loot_tables",
    "models",
    "particles",
    "patchouli_books",
    "post_effect",
    "shaders",
    "sounds",
    "structure",
    "structures",
    "tags",
    "texts",
    "textures",
    "worldgen",
];

/// What an earlier scan found in the archives.
pub(super) struct Kept<'c> {
    pub cache: &'c ScanCache,
    pub key: &'c str,
    /// All archives are as they were then.
    pub is_right: bool,
}

/// Whose a file is, for its row.
struct Owner<'o> {
    file_type: &'static str,
    category: String,
    jar_name: Option<&'o str>,
}

pub(super) fn find<O: Observer>(
    root: &Path,
    sources: &[Source],
    code: &[CodeMod],
    excluded: &[&str],
    overlay: Option<&Overlay>,
    kept: &Kept<'_>,
    observer: &O,
) -> Result<Vec<TranslationFile>, ControlledScanError> {
    let reads = Reads::of(code);
    let mut owners = HashMap::new();
    for source in sources {
        if let Source::Archive { rel, kind, .. } = source {
            let owner = Owner::of_archive(rel, *kind);
            if !owner.jar_name.is_some_and(|name| excluded.contains(&name)) {
                owners.insert(rel.as_str(), owner);
            }
        }
    }
    let known = kept.is_right.then(|| kept.cache.get_of_all(kept.key));
    let in_archives = match known.flatten() {
        Some(found) => found,
        None => {
            let found: Result<Vec<_>, ControlledScanError> = sources
                .par_iter()
                .filter_map(|source| match source {
                    Source::Archive { rel, .. } if owners.contains_key(rel.as_str()) => Some(rel),
                    _ => None,
                })
                .map(|rel| in_archive(root, rel, &reads, observer))
                .collect();
            let found: Vec<MemberRecord> = found?.into_iter().flatten().collect();
            kept.cache.put_of_all(kept.key, &found)?;
            found
        }
    };
    let in_archives = in_archives.into_iter().filter_map(|member| {
        let owner = owners.get(archive::split_member(&member.name)?.0)?;
        Some(owner.file(member))
    });
    let mut files: Vec<TranslationFile> = in_archives.collect();

    let read = |rel: &str| archive::read_path_over(root, rel, overlay).ok();
    // The screens of the pack can show what is in other files, such as tips.
    let on_screens: HashSet<String> = sources
        .iter()
        .filter_map(|source| match source {
            Source::Loose {
                rel,
                handler: Handler::Menu,
                ..
            } => Some(menu::files_shown(rel, &read(rel)?)),
            _ => None,
        })
        .flatten()
        .collect();
    let loose: Result<Vec<_>, ControlledScanError> = sources
        .par_iter()
        .map(|source| {
            let Source::Loose {
                rel,
                handler: Handler::Other,
                file_type,
                category,
            } = source
            else {
                return Ok(None);
            };
            observer.check()?;
            if folder(rel).is_some_and(|folder| GAMES.contains(&folder)) {
                return Ok(None);
            }
            let owner = Owner {
                file_type,
                category: (*category).to_owned(),
                jar_name: None,
            };
            let found = read(rel).and_then(|bytes| {
                let entries = match on_screens.contains(&rel.to_lowercase()) {
                    true => other::texts_of_page(rel, &bytes),
                    false => other::texts(rel, &bytes, &reads.in_file(rel)),
                };
                member(rel.clone(), &bytes, entries)
            });
            Ok(found.map(|found| owner.file(found)))
        })
        .collect();
    files.extend(loose?.into_iter().flatten());
    Ok(files)
}

impl<'o> Owner<'o> {
    fn of_archive(rel: &'o str, kind: ArchiveKind) -> Self {
        let file_type = match kind {
            ArchiveKind::ModJar => {
                let jar_name = handlers::file_name(rel);
                return Owner {
                    file_type: "mod",
                    category: mod_category(jar_name),
                    jar_name: Some(jar_name),
                };
            }
            ArchiveKind::ResourcePack => "resourcepacks",
            ArchiveKind::DataPack => "datapacks",
        };
        Owner {
            file_type,
            category: "Resource/Data Packs".to_owned(),
            jar_name: None,
        }
    }

    fn file(&self, found: MemberRecord) -> TranslationFile {
        TranslationFile {
            input_path: found.name,
            file_type: self.file_type,
            lang_type: LangType::Source,
            jar_name: self.jar_name.map(str::to_owned),
            category: self.category.clone(),
            handler: Handler::Other,
            hash: found.hash,
            entries: found.entries,
            parse_error: None,
            manual_review: Vec::new(),
        }
    }
}

fn in_archive<O: Observer>(
    root: &Path,
    rel: &str,
    reads: &Reads<'_>,
    observer: &O,
) -> Result<Vec<MemberRecord>, ControlledScanError> {
    observer.check()?;
    let opened = archive::confined_path(root, &root.join(rel)).map(|path| Archive::open(&path));
    let Ok(Ok(mut zip)) = opened else {
        return Ok(Vec::new());
    };
    let members = (0..zip.member_count()).filter_map(|index| {
        let name = zip.member_name(index)?;
        folder(&name).filter(|folder| !GAMES.contains(folder))?;
        if !other::accepts(&name)
            || handlers::is_beside(&name)
            || handlers::handler_for(&name).is_some()
        {
            return None;
        }
        let path = archive::member_path(rel, &name);
        let in_file = reads.in_file(&path);
        if !in_file.shows_something() && !can_have_items(&name) {
            return None;
        }
        let bytes = zip.read_index(index).ok()?;
        Some((index, path, in_file, bytes))
    });
    // One mod can have more of them than all others.
    let found: Result<Vec<_>, ControlledScanError> = members
        .par_bridge()
        .map(|(index, path, in_file, bytes)| {
            observer.check()?;
            let entries = other::texts(&path, &bytes, &in_file);
            Ok(member(path, &bytes, entries).map(|found| (index, found)))
        })
        .collect();
    let mut found: Vec<_> = found?.into_iter().flatten().collect();
    found.sort_unstable_by_key(|(index, _)| *index);
    Ok(found.into_iter().map(|(_, found)| found).collect())
}

/// The file at `path` with the texts in it, if there are any.
fn member(path: String, bytes: &[u8], entries: Entries) -> Option<MemberRecord> {
    (!entries.is_empty()).then(|| MemberRecord {
        name: path,
        hash: xxh3_64(bytes),
        entries: Some(entries),
        parse_error: None,
        manual_review: Vec::new(),
    })
}

/// Whether the file can have items, whose names the game shows whatever a mod
/// does with it: what a villager sells, and what a monster has in its hand.
fn can_have_items(name: &str) -> bool {
    let is_data = name.starts_with("data/") || name.contains("/data/");
    is_data && handlers::suffix(name) == ".json"
}

/// The folder of a mod that the file is in, `lamps` for
/// `assets/mod/lamps/a.json`.
fn folder(path: &str) -> Option<&str> {
    let mut parts = path.split('/');
    loop {
        parts.find(|part| matches!(*part, "assets" | "data"))?;
        // `config/pack/data/more/data/mod/lamps/a.json`
        let mut below = parts.clone().skip(1);
        if let (Some(folder), Some(_)) = (below.next(), below.next())
            && !matches!(folder, "assets" | "data")
        {
            return Some(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::folder;

    #[test]
    fn a_folder_of_a_mod_is_below_its_name() {
        for (path, of) in [
            ("assets/lamps/books/a.json", Some("books")),
            (
                "config/pack/data/more/data/lamps/worldgen/a/b.json",
                Some("worldgen"),
            ),
            ("data/lamps/a.json", None),
            ("config/lamps/a.json", None),
        ] {
            assert_eq!(folder(path), of, "{path}");
        }
    }
}
