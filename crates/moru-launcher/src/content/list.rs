//! Looking through a folder of mods or packs.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use moru_core::archive::Archive;
use moru_core::jar::code_text::annotated_mods;
use rayon::prelude::*;
use serde_json::Value;

use super::{Content, Origin, Problem, chosen_shader, pack_id};
use crate::base::{Base, Now, whereabouts};
use crate::catalog::{Kind, runs_with};
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar::{ModInfo, Need};
use crate::loader::LoaderKind;
use crate::pack::{OFF, is_mod};
use crate::settings::options;
use crate::setup::Version;
use crate::store::Store;
use crate::version::compare;
use crate::worlds::SAVES;

/// What every loader answers to by itself.
const BUILT_IN: [&str; 10] = [
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "quilt_loader",
    "forge",
    "Forge",
    "neoforge",
    "mcp",
    "mixinextras",
];
/// Mods with which a loader runs what is made for others.
const BRIDGES: [(&str, &[LoaderKind]); 3] = [
    ("connector", &[LoaderKind::Fabric]),
    ("connectormod", &[LoaderKind::Fabric]),
    ("kilt", &[LoaderKind::Forge, LoaderKind::NeoForge]),
];
const LARGEST: u64 = 4 * 1024 * 1024;

pub(super) fn contents(
    game: &Path,
    base: &Base,
    store: &Store,
    instance: &Instance,
    kind: Kind,
) -> Result<Vec<Content>, Error> {
    match kind {
        Kind::Mod => Ok(mods(game, base, store, instance)),
        Kind::ResourcePack => {
            let mut all = packs(game, base, kind, "resourcepacks/");
            let text = fs::read(game.join(options::FILE)).unwrap_or_default();
            let order = options::packs(&String::from_utf8_lossy(&text));
            let is_old = compare(&instance.game, "1.13").is_lt();
            let place = |content: &Content| {
                let id = pack_id(&content.path, is_old);
                order.iter().position(|name| *name == id)
            };
            for content in &mut all {
                content.is_on = place(content).is_some();
            }
            // Those that are off come last.
            all.sort_by_key(|content| std::cmp::Reverse(place(content)));
            Ok(all)
        }
        Kind::Shader => {
            let mut all = packs(game, base, kind, "shaderpacks/");
            let chosen = chosen_shader(game);
            for content in &mut all {
                let name = content.path.rsplit('/').next();
                content.is_on = name.is_some() && name == chosen.as_deref();
            }
            Ok(all)
        }
        Kind::DataPack => {
            let mut all = packs(game, base, kind, "datapacks/");
            for world in crate::worlds::names(game) {
                let folder = format!("{SAVES}/{world}/datapacks/");
                all.extend(packs(game, base, kind, &folder));
            }
            Ok(all)
        }
        Kind::Modpack => Ok(Vec::new()),
    }
}

/// The files that are mods, switched off or not, as they are called on the disk.
pub(super) fn mod_files(game: &Path) -> Vec<String> {
    let files = files::all_in(&game.join("mods")).into_iter();
    let files = files.map(|on_disk| format!("mods/{on_disk}"));
    files
        .filter(|on_disk| is_mod(on_disk.strip_suffix(OFF).unwrap_or(on_disk)))
        .collect()
}

fn mods(game: &Path, base: &Base, store: &Store, instance: &Instance) -> Vec<Content> {
    let ours = instance.mangchi.as_ref().map(|name| format!("mods/{name}"));
    let version = instance.version();
    let mut read: Vec<(String, Option<ModInfo>)> = mod_files(game)
        .into_par_iter()
        .map(|on_disk| {
            let info = ModInfo::read(&game.join(&on_disk), &version);
            (on_disk, info)
        })
        .collect();
    match version.loader.as_ref().map(|loader| loader.kind) {
        Some(LoaderKind::Forge) if compare(&version.game, "1.13").is_lt() => {
            by_code(&mut read, game);
        }
        Some(LoaderKind::Fabric) => leave_out(&mut read, game),
        _ => {}
    }
    let mut all: Vec<(Content, Option<ModInfo>)> = read
        .into_par_iter()
        .map(|(on_disk, info)| {
            let path = on_disk.strip_suffix(OFF).unwrap_or(&on_disk).to_owned();
            let file = game.join(&on_disk);
            let piece = base.added.get(&path).or_else(|| base.pieces.get(&path));
            let is_the_packs = base.pieces.contains_key(&path);
            let origin = if ours.as_ref() == Some(&path) {
                Origin::Moru
            } else if !is_the_packs {
                Origin::Mine
            } else if base.state(game, &path).now == Now::AsItWas || base.is_partial {
                Origin::Pack
            } else {
                Origin::Changed {
                    pack: String::new(),
                }
            };
            let file_name = path.rsplit('/').next().unwrap_or(&path);
            let about = info.clone().unwrap_or_default();
            let named = |name: String| {
                let plain = file_name
                    .rsplit_once('.')
                    .map_or(file_name, |(name, _)| name);
                if name.is_empty() {
                    plain.to_owned()
                } else {
                    name
                }
            };
            let content = Content {
                kind: Kind::Mod,
                name: named(about.name),
                version: about.version,
                authors: about.authors,
                about: about.about,
                bytes: file.metadata().map_or(0, |found| found.len()),
                is_on: on_disk == path,
                item: piece.and_then(|piece| piece.item.clone()),
                update: None,
                origin,
                needed_by: Vec::new(),
                problem: info.is_none().then_some(Problem::Broken),
                loaders: about.loaders,
                has_things: about.has_things,
                icon: about.icon,
                ids: std::iter::once(about.id)
                    .chain(about.also)
                    .filter(|id| !id.is_empty())
                    .collect(),
                path,
            };
            (content, info)
        })
        .collect();
    changed(&mut all, game, base, store, &version);
    needs(&mut all, &version);
    let mut all: Vec<Content> = all.into_iter().map(|(content, _)| content).collect();
    all.sort_by_key(|content| content.name.to_lowercase());
    all
}

/// Up to 1.12 Forge knows mods by their code alone. What is written beside it
/// may be left from the mod that one began as, or be for another loader.
fn by_code(all: &mut [(String, Option<ModInfo>)], game: &Path) {
    let mut own: HashMap<String, usize> = HashMap::new();
    for (on_disk, info) in all.iter() {
        if let Some(info) = info
            && !on_disk.ends_with(OFF)
        {
            *own.entry(info.id.clone()).or_default() += 1;
        }
    }
    all.par_iter_mut().for_each(|(on_disk, info)| {
        let Some(info) = info.as_mut().filter(|_| !on_disk.ends_with(OFF)) else {
            return;
        };
        let is_foreign = !info.loaders.is_empty() && !info.loaders.contains(&LoaderKind::Forge);
        let is_twice = !info.id.is_empty() && own[&info.id] > 1;
        if !is_foreign && !is_twice {
            return;
        }
        let jar = Archive::open(&game.join(&*on_disk));
        let ids = jar.map_or_else(|_| Vec::new(), |mut jar| annotated_mods(&mut jar));
        if ids.is_empty() {
            return;
        }
        if is_foreign {
            info.loaders.push(LoaderKind::Forge);
        }
        if !ids.contains(&info.id) {
            let mut ids = ids.into_iter();
            *info = ModInfo {
                id: ids.next().unwrap_or_default(),
                also: ids.collect(),
                loaders: std::mem::take(&mut info.loaders),
                has_things: info.has_things,
                ..ModInfo::default()
            };
        }
    });
}

/// Packs can have Fabric leave out what a mod says it needs.
fn leave_out(all: &mut [(String, Option<ModInfo>)], game: &Path) {
    const FILE: &str = "config/fabric_loader_dependencies.json";
    let Ok(bytes) = fs::read(game.join(FILE)) else {
        return;
    };
    let file: Value = files::json(&bytes, FILE).unwrap_or_default();
    for info in all.iter_mut().filter_map(|(_, info)| info.as_mut()) {
        let said = &file["overrides"][info.id.as_str()];
        let (out, only) = (&said["-depends"], said["depends"].as_object());
        info.needs.retain(|need| {
            out.get(&need.id).is_none() && only.is_none_or(|only| only.contains_key(&need.id))
        });
    }
}

/// Whether two files with the same mod keep the game from starting. All others
/// take the newest.
fn stops_at_two(version: &Version) -> bool {
    let Some(loader) = &version.loader else {
        return false;
    };
    match loader.kind {
        LoaderKind::Quilt => true,
        LoaderKind::Fabric => compare(&loader.version, "0.12").is_lt(),
        LoaderKind::Forge | LoaderKind::NeoForge => compare(&version.game, "1.13").is_lt(),
    }
}

/// Which of the person's mods are the pack's in another version.
fn changed(
    all: &mut [(Content, Option<ModInfo>)],
    game: &Path,
    base: &Base,
    store: &Store,
    version: &Version,
) {
    let is_settled = |origin: &Origin| matches!(origin, Origin::Pack | Origin::Moru);
    if all.iter().all(|(content, _)| is_settled(&content.origin)) {
        return;
    }
    let mut stock = crate::base::Stock::open(store, base.archive.as_deref());
    let gone: Vec<(&String, ModInfo)> = base
        .pieces
        .iter()
        .filter(|(name, _)| is_mod(name) && base.state(game, name).now != Now::AsItWas)
        .filter_map(|(name, piece)| Some((name, stock.info(piece, version)?)))
        .collect();
    for (content, info) in all {
        if is_settled(&content.origin) {
            continue;
        }
        let same = gone.iter().find(|(name, was)| {
            let id = info
                .as_ref()
                .map(|info| info.id.as_str())
                .unwrap_or_default();
            **name == content.path || !id.is_empty() && was.id == id
        });
        if let Some((_, was)) = same {
            content.origin = Origin::Changed {
                pack: was.version.clone(),
            };
        }
    }
}

/// Who needs whom, and what is wrong with it.
fn needs(all: &mut [(Content, Option<ModInfo>)], version: &Version) {
    let loader = version.loader.as_ref().map(|loader| loader.kind);
    let mut runs = loader.map_or_else(Vec::new, |loader| runs_with(loader, &version.game));
    if !runs.is_empty() {
        let is_there = |id: &str| {
            all.iter().any(|(content, info)| {
                content.is_on && info.as_ref().is_some_and(|info| info.answers_to(id))
            })
        };
        for (_, loaders) in BRIDGES.iter().filter(|(id, _)| is_there(id)) {
            runs.extend_from_slice(loaders);
        }
    }
    let is_foreign = |info: &ModInfo| {
        !info.loaders.is_empty()
            && !runs.is_empty()
            && !info.loaders.iter().any(|kind| runs.contains(kind))
    };
    // Every id somebody answers to, and by whom.
    let mut known: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut own: HashMap<&str, usize> = HashMap::new();
    for (place, (content, info)) in all.iter().enumerate() {
        let is_in = |info: &&ModInfo| content.is_on && !is_foreign(info);
        let Some(info) = info.as_ref().filter(is_in) else {
            continue;
        };
        for id in std::iter::once(&info.id).chain(&info.also) {
            known.entry(id).or_default().push(place);
        }
        if !info.id.is_empty() {
            *own.entry(&info.id).or_default() += 1;
        }
    }
    let stops_at_two = stops_at_two(version);
    let mut needed: Vec<Vec<String>> = vec![Vec::new(); all.len()];
    let mut problems = Vec::with_capacity(all.len());
    for (place, (content, info)) in all.iter().enumerate() {
        let Some(info) = info.as_ref().filter(|_| content.is_on) else {
            problems.push(None);
            continue;
        };
        if is_foreign(info) {
            problems.push(Some(Problem::OtherLoader));
            continue;
        }
        let mut missing: Vec<Need> = Vec::new();
        for need in &info.needs {
            match known.get(need.id.as_str()) {
                Some(places) => {
                    for other in places {
                        if *other != place && !needed[*other].contains(&content.name) {
                            needed[*other].push(content.name.clone());
                        }
                    }
                }
                None if BUILT_IN.contains(&need.id.as_str()) => {}
                None => missing.push(need.clone()),
            }
        }
        let is_twice = own.get(info.id.as_str()).is_some_and(|count| *count > 1);
        problems.push(if is_twice && stops_at_two {
            Some(Problem::Twice)
        } else if !missing.is_empty() {
            Some(Problem::Missing(missing))
        } else {
            None
        });
    }
    for ((content, _), (needed, problem)) in all.iter_mut().zip(needed.into_iter().zip(problems)) {
        content.needed_by = needed;
        if content.problem.is_none() {
            content.problem = problem;
        }
    }
}

/// Resource packs, shaders and data packs: archives, or folders.
fn packs(game: &Path, base: &Base, kind: Kind, folder: &str) -> Vec<Content> {
    let entries: Vec<_> = fs::read_dir(game.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    let mut all: Vec<Content> = entries
        .into_par_iter()
        .filter_map(|on_disk| pack(game, base, kind, folder, on_disk))
        .collect();
    all.sort_by_key(|content| content.name.to_lowercase());
    all
}

fn pack(game: &Path, base: &Base, kind: Kind, folder: &str, on_disk: String) -> Option<Content> {
    let name = on_disk.strip_suffix(OFF).unwrap_or(&on_disk);
    let path = format!("{folder}{name}");
    let file = game.join(folder).join(&on_disk);
    let is_folder = file.is_dir();
    let plain = if is_folder {
        name
    } else {
        name.strip_suffix(".zip").or(name.strip_suffix(".jar"))?
    };
    let read = |name: &str| {
        if is_folder {
            return files::read(&file.join(name)).ok();
        }
        let mut zip = Archive::open(&file).ok()?;
        zip.read_capped(name, LARGEST).ok()?
    };
    let (mut about, mut icon) = (String::new(), None);
    let mut problem = None;
    if kind == Kind::Shader {
        if is_folder && !file.join("shaders").is_dir() {
            return None;
        }
    } else {
        match read("pack.mcmeta") {
            Some(bytes) => {
                let file: Value = files::json(&bytes, "pack.mcmeta").unwrap_or_default();
                about = plain_text(&file["pack"]["description"]);
                icon = Some("pack.png".to_owned());
            }
            // A folder somebody keeps other things in.
            None if is_folder => return None,
            None => problem = Some(Problem::Broken),
        }
    }
    let piece = base.added.get(&path).or_else(|| base.pieces.get(&path));
    let is_the_packs = base.pieces.contains_key(&path)
        || is_folder && {
            let inside = format!("{path}/");
            let mut from = base.pieces.range(inside.clone()..);
            from.next()
                .is_some_and(|(name, _)| name.starts_with(&inside))
        };
    let is_on = whereabouts(game, &path).is_none_or(|(_, is_on)| is_on);
    let bytes = if is_folder {
        crate::worlds::size(&file)
    } else {
        file.metadata().map_or(0, |found| found.len())
    };
    Some(Content {
        kind,
        name: plain.to_owned(),
        version: String::new(),
        authors: Vec::new(),
        about,
        bytes,
        is_on,
        item: piece.and_then(|piece| piece.item.clone()),
        update: None,
        origin: if is_the_packs {
            Origin::Pack
        } else {
            Origin::Mine
        },
        needed_by: Vec::new(),
        problem,
        loaders: Vec::new(),
        has_things: false,
        icon,
        ids: Vec::new(),
        path,
    })
}

/// What a text of the game's says, without how it looks: `§` and a letter
/// after it, or a tree with colours.
pub(crate) fn plain_text(text: &Value) -> String {
    let mut out = String::new();
    fn add(text: &Value, out: &mut String) {
        match text {
            Value::String(text) => out.push_str(text),
            Value::Array(all) => all.iter().for_each(|one| add(one, out)),
            Value::Object(one) => {
                for key in ["text", "fallback", "extra"] {
                    if let Some(text) = one.get(key) {
                        add(text, out);
                    }
                }
            }
            _ => {}
        }
    }
    add(text, &mut out);
    without_codes(&out)
}

/// `§lPARKOUR §bALPINE` is `PARKOUR ALPINE`.
pub(crate) fn without_codes(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter == '§' {
            letters.next();
        } else {
            plain.push(letter);
        }
    }
    plain
}
