//! Looking through a folder of mods or packs.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use moru_core::archive::Archive;
use rayon::prelude::*;
use serde_json::Value;

use super::{Content, Origin, Problem, chosen_shader, pack_id};
use crate::base::{Base, Now, whereabouts};
use crate::catalog::{Kind, runs_with};
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar::{ModInfo, Need};
use crate::pack::{OFF, is_mod};
use crate::settings::options;
use crate::store::Store;
use crate::version::compare;
use crate::worlds::SAVES;

/// What every loader answers to by itself.
const BUILT_IN: [&str; 9] = [
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "quilt_loader",
    "forge",
    "Forge",
    "neoforge",
    "mcp",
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

fn mods(game: &Path, base: &Base, store: &Store, instance: &Instance) -> Vec<Content> {
    let ours = instance.mangchi.as_ref().map(|name| format!("mods/{name}"));
    let mut all: Vec<(Content, Option<ModInfo>)> = files::all_in(&game.join("mods"))
        .into_par_iter()
        .filter_map(|on_disk| {
            let on_disk = format!("mods/{on_disk}");
            let path = on_disk.strip_suffix(OFF).unwrap_or(&on_disk).to_owned();
            if !is_mod(&path) {
                return None;
            }
            let file = game.join(&on_disk);
            let info = ModInfo::read(&file);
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
            Some((content, info))
        })
        .collect();
    changed(&mut all, game, base, store);
    needs(&mut all, instance);
    let mut all: Vec<Content> = all.into_iter().map(|(content, _)| content).collect();
    all.sort_by_key(|content| content.name.to_lowercase());
    all
}

/// Which of the person's mods are the pack's in another version.
fn changed(all: &mut [(Content, Option<ModInfo>)], game: &Path, base: &Base, store: &Store) {
    let is_settled = |origin: &Origin| matches!(origin, Origin::Pack | Origin::Moru);
    if all.iter().all(|(content, _)| is_settled(&content.origin)) {
        return;
    }
    let mut stock = crate::base::Stock::open(store, base.archive.as_deref());
    let gone: Vec<(&String, ModInfo)> = base
        .pieces
        .iter()
        .filter(|(name, _)| is_mod(name) && base.state(game, name).now != Now::AsItWas)
        .filter_map(|(name, piece)| Some((name, stock.info(piece)?)))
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
fn needs(all: &mut [(Content, Option<ModInfo>)], instance: &Instance) {
    // Every id somebody answers to, and by whom.
    let mut known: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut own: HashMap<&str, usize> = HashMap::new();
    for (place, (content, info)) in all.iter().enumerate() {
        let Some(info) = info.as_ref().filter(|_| content.is_on) else {
            continue;
        };
        for id in std::iter::once(&info.id).chain(&info.also) {
            known.entry(id).or_default().push(place);
        }
        if !info.id.is_empty() {
            *own.entry(&info.id).or_default() += 1;
        }
    }
    let loader = instance.loader.as_ref().map(|loader| loader.kind);
    let runs = loader.map_or_else(Vec::new, |loader| runs_with(loader, &instance.game));
    let mut needed: Vec<Vec<String>> = vec![Vec::new(); all.len()];
    let mut problems = Vec::with_capacity(all.len());
    for (place, (content, info)) in all.iter().enumerate() {
        let Some(info) = info.as_ref().filter(|_| content.is_on) else {
            problems.push(None);
            continue;
        };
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
        let is_foreign = !info.loaders.is_empty()
            && !runs.is_empty()
            && !info.loaders.iter().any(|kind| runs.contains(kind));
        problems.push(if is_foreign {
            Some(Problem::OtherLoader)
        } else if own.get(info.id.as_str()).is_some_and(|count| *count > 1) {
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
