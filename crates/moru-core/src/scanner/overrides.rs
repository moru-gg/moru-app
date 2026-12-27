//! Resolve client language tables in the enabled resource-pack stack. A
//! resource pack can supply just a target locale, and a higher pack wins
//! per key, including when its value is empty.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use indexmap::IndexMap;

use super::{
    ControlledScanError, LanguageFilePair, Observer, ScanPhase, SourceOverride, TranslationFile,
};
use crate::archive;
use crate::handlers::{Handler, SCRIPT_FOLDERS, in_script_folder};
use crate::jar::code_text;
use crate::text;
use crate::textures::Texture;

const OPTIONS_FILE: &str = "options.txt";

/// `(options.txt folder, game directory)`: the installed options outrank
/// configured defaults shipped by the pack.
const OPTIONS_CANDIDATES: [(&str, &str); 6] = [
    ("", ""),
    (".minecraft", ".minecraft"),
    ("minecraft", "minecraft"),
    ("configureddefaults", ""),
    ("config/defaultoptions", ""),
    ("config/yosbr", ""),
];

const RESOURCE_PACKS_PREFIX: &str = "resourcePacks:";
const PACK_FILE_PREFIX: &str = "file/";

const LOADER_PACK_ROOTS: [&str; 5] = [
    "openloader/resources",
    "config/openloader/resources",
    "paxi/resourcepacks",
    "config/paxi/resourcepacks",
    "global_packs/required_resources",
];

/// The packs that are on: path → whether it is a folder, in lowest to highest
/// priority order.
#[derive(Default)]
pub(crate) struct EnabledPacks {
    packs: IndexMap<String, bool>,
    /// The options say which. Until a game was started nobody may know, and
    /// some mods put packs on by themselves.
    is_known: bool,
}

impl std::ops::Deref for EnabledPacks {
    type Target = IndexMap<String, bool>;

    fn deref(&self) -> &Self::Target {
        &self.packs
    }
}

impl IntoIterator for EnabledPacks {
    type Item = (String, bool);
    type IntoIter = indexmap::map::IntoIter<String, bool>;

    fn into_iter(self) -> Self::IntoIter {
        self.packs.into_iter()
    }
}

impl EnabledPacks {
    /// Whether the game shows nothing of the pack at `path`.
    pub(super) fn is_off(&self, path: &str) -> bool {
        self.is_known && !self.contains_key(path)
    }
}

/// Pack names on the `resourcePacks:` line, lowest priority first. `None`
/// without such a line, and when it is not a JSON list.
pub fn parse_enabled_packs(text: &str) -> Option<Vec<String>> {
    let payload = text
        .split(['\n', '\r'])
        .find_map(|line| line.strip_prefix(RESOURCE_PACKS_PREFIX))?;
    let items: Vec<serde_json::Value> = serde_json::from_str(payload.trim()).ok()?;
    let names = items.into_iter().filter_map(|item| match item {
        serde_json::Value::String(name) if !name.is_empty() => Some(name),
        _ => None,
    });
    Some(names.collect())
}

pub(crate) fn enabled_packs(
    modpack: &Path,
    overlay: Option<&archive::Overlay>,
    observer: &impl Observer,
) -> Result<EnabledPacks, ControlledScanError> {
    let options = OPTIONS_CANDIDATES.iter().find_map(|&(dir, game)| {
        let relative = if dir.is_empty() {
            OPTIONS_FILE.to_owned()
        } else {
            format!("{dir}/{OPTIONS_FILE}")
        };
        let present = match overlay.and_then(|overlay| overlay.read(&relative)) {
            Some(read) => read.is_ok(),
            None => modpack.join(&relative).is_file(),
        };
        present.then_some((relative, game))
    });
    let mut packs = IndexMap::new();
    let game_dir = options.as_ref().map_or("", |(_, game_dir)| *game_dir);
    let bytes = options
        .and_then(|(options, _)| archive::read_path_over(modpack, &options, overlay).ok())
        .unwrap_or_default();
    let named = parse_enabled_packs(&text::decode(&bytes));
    let is_known = named.is_some();
    for id in named.unwrap_or_default() {
        observer.check()?;
        if let Some((path, folder)) = resolve_pack(modpack, game_dir, &id) {
            packs.insert(path, folder);
        }
    }
    // The loaders' packs cannot be put off. One that the options say nothing
    // of, as in a pack nobody has started yet, comes on top of the others.
    for root in LOADER_PACK_ROOTS {
        observer.check()?;
        let folder = modpack.join(game_dir).join(root);
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        names.sort_unstable();
        let found = names
            .iter()
            .filter_map(|name| pack_at(modpack, game_dir, root, name));
        for (path, folder) in found {
            packs.entry(path).or_insert(folder);
        }
    }
    Ok(EnabledPacks { packs, is_known })
}

/// The pack called `name` in the folder `parent`, and whether it is a folder.
fn pack_at(modpack: &Path, game_dir: &str, parent: &str, name: &str) -> Option<(String, bool)> {
    if name.starts_with('.') || !archive::portable_component(name) {
        return None;
    }
    let relative = if game_dir.is_empty() {
        format!("{parent}/{name}")
    } else {
        format!("{game_dir}/{parent}/{name}")
    };
    let path = archive::confined_path(modpack, &modpack.join(&relative)).ok()?;
    let folder = path.is_dir();
    let archive = name.ends_with(".zip")
        || (parent.ends_with("openloader/resources") && name.ends_with(".jar"));
    (folder || archive && path.is_file()).then_some((relative, folder))
}

fn resolve_pack(modpack: &Path, game_dir: &str, id: &str) -> Option<(String, bool)> {
    let resolve = |parent: &str, name: &str| pack_at(modpack, game_dir, parent, name);
    if let Some(name) = id.strip_prefix(PACK_FILE_PREFIX) {
        return resolve("resourcepacks", name);
    }
    if matches!(
        id,
        "vanilla"
            | "fabric"
            | "mod_resources"
            | "programer_art"
            | "programmer_art"
            | "high_contrast"
    ) {
        return None;
    }
    // Open Loader publishes `resources/<name>` IDs; Paxi uses the bare name.
    let (roots, name) = if let Some(name) = id
        .strip_prefix("resources/")
        .or_else(|| id.strip_prefix("openloader/resources/"))
    {
        (&LOADER_PACK_ROOTS[..2], name)
    } else {
        (&LOADER_PACK_ROOTS[2..4], id)
    };
    let mut mounted = roots.iter().filter_map(|root| resolve(root, name));
    if let Some(first) = mounted.next() {
        return mounted.next().is_none().then_some(first);
    }
    // Older versions store vanilla file-pack names without `file/`.
    resolve("resourcepacks", id)
}

pub(super) fn is_pack_root(root: &str) -> bool {
    root == "resourcepacks" || LOADER_PACK_ROOTS.contains(&root)
}

/// The pack that the file at `path` is of, when a player can put it on and off.
pub(super) fn resource_pack(path: &str) -> Option<&str> {
    const FOLDER: &str = "resourcepacks/";
    let (name, _) = path.strip_prefix(FOLDER)?.split_once('/')?;
    let name = name.strip_suffix('!').unwrap_or(name);
    Some(&path[..FOLDER.len() + name.len()])
}

/// The layer an active asset file belongs to and its path below `assets/`,
/// which names the same resource in every layer. `None` for a pack that may
/// not be on.
pub(super) fn mounted<'a>(path: &'a str, enabled: &EnabledPacks) -> Option<(usize, &'a str)> {
    if let Some(asset) = path.strip_prefix("resources/") {
        return Some((OVERLAY, asset));
    }
    let (layer, member) = if let Some((archive, member)) = archive::split_member(path) {
        let layer = if archive.starts_with("mods/") {
            MOD
        } else {
            enabled.get_index_of(archive)? + FIRST_PACK
        };
        (layer, member)
    } else if let Some(member) = in_script_folder(path) {
        (OVERLAY, member)
    } else {
        enabled
            .iter()
            .enumerate()
            .filter(|(_, (_, folder))| **folder)
            .find_map(|(index, (pack, _))| {
                let member = path.strip_prefix(pack.as_str())?.strip_prefix('/')?;
                Some((index + FIRST_PACK, member))
            })?
    };
    Some((layer, member.strip_prefix("assets/")?))
}

/// Whether `pack` is in a folder whose packs a loader puts on without asking.
pub(super) fn always_mounted(pack: &str) -> bool {
    let parent = pack.rsplit_once('/').map(|(parent, _)| parent);
    parent.is_some_and(|parent| LOADER_PACK_ROOTS.contains(&parent))
}

/// The path below `assets/` by which the game knows a picture that a scan
/// found; `None` for one that only a menu knows by its file.
pub fn asset(path: &str) -> Option<&str> {
    if let Some((_, member)) = archive::split_member(path) {
        return member.strip_prefix("assets/");
    }
    let folder = path.strip_prefix("resources/");
    let scripts = || in_script_folder(path)?.strip_prefix("assets/");
    if let Some(asset) = folder.or_else(scripts) {
        return Some(asset);
    }
    let (pack, asset) = path.split_once("/assets/")?;
    let (parent, _) = pack.rsplit_once('/')?;
    (is_pack_root(parent) || parent.ends_with("/resourcepacks")).then_some(asset)
}

/// [`mounted`], also for the packs a loader puts on without asking.
pub(super) fn shown<'a>(path: &'a str, enabled: &EnabledPacks) -> Option<(usize, &'a str)> {
    mounted(path, enabled).or_else(|| {
        let (pack, asset) = path.split_once("/assets/")?;
        let pack = pack.strip_suffix('!').unwrap_or(pack);
        always_mounted(pack).then_some((OVERLAY, asset))
    })
}

/// The pictures the game shows: of those for one asset the one in the highest
/// layer, and none that is the letters of a font. `textures` come in the
/// order of a scan.
pub(super) fn on_top(
    textures: Vec<Texture>,
    glyphs: &HashSet<String>,
    enabled: &EnabledPacks,
) -> Vec<Texture> {
    let mut top: HashMap<String, (usize, usize)> = HashMap::new();
    for (at, texture) in textures.iter().enumerate() {
        if let Some((layer, asset)) = shown(&texture.path, enabled) {
            let best = top.entry(asset.to_owned()).or_insert((layer, at));
            if layer > best.0 {
                *best = (layer, at);
            }
        }
    }
    let mut at = 0..;
    let mut textures = textures;
    textures.retain(|texture| {
        let at = at.next().expect("numbers don't end");
        shown(&texture.path, enabled).is_none_or(|(_, asset)| {
            top[asset].1 == at && !glyphs.contains(&format!("assets/{asset}"))
        })
    });
    textures
}

/// Exact language resource location and its mount. Other handlers and
/// config language tables cannot draw from this stack.
pub(crate) fn asset_language(path: &str) -> Option<(&str, &str, &str, &'static str)> {
    let (dir, file) = path.rsplit_once('/')?;
    let (assets, namespace) = dir.strip_suffix("/lang")?.rsplit_once('/')?;
    let (mount, part) = assets.rsplit_once('/').unwrap_or(("", assets));
    if part != "assets" || namespace.starts_with('.') {
        return None;
    }
    let (locale, extension) = file.rsplit_once('.')?;
    let format = if extension.eq_ignore_ascii_case("json") {
        "json"
    } else if extension.eq_ignore_ascii_case("lang") {
        "lang"
    } else {
        return None;
    };
    Some((
        mount.strip_suffix('!').unwrap_or(mount),
        namespace,
        locale,
        format,
    ))
}

/// The language table a mod has in its `data`, for what it says from a server.
/// Many are a copy of the one for the player, who sees that.
pub(super) fn server_language(path: &str) -> Option<(&str, &str, &'static str)> {
    let member = path.rsplit(archive::MEMBER_SEPARATOR).next()?;
    let (namespace, file) = member.strip_prefix("data/")?.split_once("/lang/")?;
    let locale = file.strip_suffix(".json")?;
    let is_table = !namespace.contains('/') && !locale.contains('/');
    is_table.then_some((namespace, locale, "json"))
}

/// Whether the jar of a mod is mounted there, or one inside it, and not a
/// pack the mod brings.
fn is_mod_jar(mount: &str) -> bool {
    let jar = mount.rsplit(archive::MEMBER_SEPARATOR).next();
    jar.is_some_and(|jar| jar.to_ascii_lowercase().ends_with(".jar"))
}

/// Whether a language table in the jar of a mod is that of a pack among the
/// assets of the mod. The mod opens such a pack itself, so that no translation
/// gets into it, and says all of its lines in its own table, too.
pub(super) fn is_of_pack_in_assets(member: &str) -> bool {
    asset_language(member).is_some_and(|(mount, ..)| mount.starts_with("assets/"))
}

/// The language table an always-on folder holds, as [`asset_language`] names it.
fn always_on_language(path: &str) -> Option<(&str, &str, &'static str)> {
    if let Some((mount, namespace, locale, format)) = asset_language(path) {
        // Over every mod and below the selected packs, whether or not
        // options.txt names them.
        return (SCRIPT_FOLDERS.contains(&mount) || mount == "resources")
            .then_some((namespace, locale, format));
    }
    // Resource Loader's folder is an assets folder itself.
    let (namespace, file) = path.strip_prefix("resources/")?.split_once("/lang/")?;
    let (locale, extension) = file.rsplit_once('.')?;
    let format = match extension.to_ascii_lowercase().as_str() {
        "json" => "json",
        "lang" => "lang",
        _ => return None,
    };
    (!namespace.contains('/') && !locale.contains('/')).then_some((namespace, locale, format))
}

pub(crate) fn is_config_pack_lang_member(path: &str) -> bool {
    let Some((archive, _)) = archive::split_member(path) else {
        return false;
    };
    let Some((parent, _)) = archive.rsplit_once('/') else {
        return false;
    };
    let parent = parent
        .strip_prefix(".minecraft/")
        .or_else(|| parent.strip_prefix("minecraft/"))
        .unwrap_or(parent);
    LOADER_PACK_ROOTS.contains(&parent)
        && parent.starts_with("config/")
        && asset_language(path).is_some_and(|(mount, _, _, _)| mount == archive)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Row {
    pub file: usize,
    pub entry: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Resolution {
    /// Source rows owned by another active layer or ambiguous optional packs.
    pub shadowed: Vec<usize>,
    /// `(source row, effective target row)` when the pair alone is not enough.
    pub overlay_targets: Vec<(usize, Row)>,
}

/// Layer priorities: mod assets, the always-on folders, then the selected
/// packs in their order. Only the packs also change the words in the table of
/// the mod.
const MOD: usize = 0;
const OVERLAY: usize = 1;
const FIRST_PACK: usize = 2;

#[derive(Clone, Copy)]
struct Layer {
    file: usize,
    /// `None` for a pack nobody may have put on: one that is only there, as
    /// far as anybody knows, or one that a mod has in its jar for who wants it.
    /// The same goes for what only a server says.
    priority: Option<usize>,
    /// Of a mod in the jar of another one. The game takes the newest it finds,
    /// which is the one the pack has by itself. These come last in a scan.
    is_nested: bool,
}

#[derive(Default)]
struct Slot {
    sources: Vec<Layer>,
    targets: Vec<Layer>,
}

#[derive(Clone, Copy)]
enum Owner {
    Active(Row, usize),
    Optional(usize),
    Ambiguous,
}

/// Build narrow references into the parsed inventory rather than re-opening
/// packs or copying every language table. The inventory and v1 pairing stay
/// intact; only the translation lane consumes the effective layer choices.
pub(super) fn resolve<'a>(
    enabled: &EnabledPacks,
    source_locale: &str,
    target_locale: &str,
    pairs: impl Iterator<Item = &'a LanguageFilePair>,
    files: &mut [TranslationFile],
    observer: &impl Observer,
) -> Result<(HashMap<usize, Resolution>, Vec<SourceOverride>), ControlledScanError> {
    let mut pair_indices = HashMap::new();
    for pair in pairs {
        observer.check()?;
        pair_indices.insert(pair.source_index, pair.target_index);
    }
    let mut slots: HashMap<(&str, &str), Slot> = HashMap::new();
    for (index, file) in files.iter().enumerate() {
        observer.check()?;
        if file.handler != Handler::Language || file.entries.as_ref().is_none_or(|e| e.is_empty()) {
            continue;
        }
        let layer = |priority, is_nested| Layer {
            file: index,
            priority,
            is_nested,
        };
        let in_pack = || {
            let path = &file.input_path;
            if let Some((namespace, locale, format)) = server_language(path) {
                return Some((namespace, locale, format, layer(None, false)));
            }
            let (mount, namespace, locale, format) = asset_language(path)?;
            let parent = mount.rsplit_once('/').map(|(parent, _)| parent);
            let priority = if file.file_type == "mod" && is_mod_jar(mount) {
                Some(MOD)
            } else if let Some(index) = enabled.get_index_of(mount) {
                Some(index + FIRST_PACK)
            } else if file.file_type == "mod" || parent.is_some_and(is_pack_root) {
                None
            } else {
                return None;
            };
            let is_nested = archive::split_member(mount).is_some();
            Some((namespace, locale, format, layer(priority, is_nested)))
        };
        let always_on = always_on_language(&file.input_path).map(|(namespace, locale, format)| {
            (namespace, locale, format, layer(Some(OVERLAY), false))
        });
        let Some((namespace, locale, format, layer)) = always_on.or_else(in_pack) else {
            continue;
        };
        if locale.eq_ignore_ascii_case(source_locale) {
            slots
                .entry((namespace, format))
                .or_default()
                .sources
                .push(layer);
        } else if layer.priority.is_some() && locale.eq_ignore_ascii_case(target_locale) {
            slots
                .entry((namespace, format))
                .or_default()
                .targets
                .push(layer);
        }
    }

    let mut resolutions = HashMap::<usize, Resolution>::new();
    let mut replacements = Vec::new();
    observer.begin(ScanPhase::Overlay, Some(slots.len()));
    for slot in slots.values_mut() {
        observer.check()?;
        if slot.sources.is_empty() {
            observer.advance();
            continue;
        }
        if let [source] = slot.sources.as_slice()
            && (slot.targets.is_empty()
                || slot.targets.len() == 1
                    && pair_indices.get(&source.file) == Some(&Some(slot.targets[0].file)))
        {
            observer.advance();
            continue;
        }
        slot.sources
            .sort_unstable_by_key(|layer| (layer.priority, layer.file));
        slot.targets
            .sort_unstable_by_key(|layer| (layer.priority, !layer.is_nested, layer.file));
        resolve_slot(
            slot,
            &pair_indices,
            files,
            &mut resolutions,
            &mut replacements,
            observer,
        )?;
        observer.advance();
    }
    drop(slots);

    let mut applied = vec![0; enabled.len()];
    for (source, target, priority) in replacements {
        observer.check()?;
        let [source_file, target_file] = files
            .get_disjoint_mut([source.file, target.file])
            .expect("a pack overlay and mod file are distinct");
        let (_, current) = source_file
            .entries
            .as_mut()
            .unwrap()
            .get_index_mut(source.entry)
            .unwrap();
        let (_, replacement) = target_file
            .entries
            .as_ref()
            .unwrap()
            .get_index(target.entry)
            .unwrap();
        current.clone_from(replacement);
        applied[priority - FIRST_PACK] += 1;
    }
    let summary = enabled
        .keys()
        .zip(applied)
        .filter(|(_, keys)| *keys > 0)
        .map(|(path, keys)| SourceOverride {
            pack: crate::handlers::file_name(path).to_owned(),
            keys,
        })
        .collect();
    Ok((resolutions, summary))
}

fn resolve_slot(
    slot: &Slot,
    pairs: &HashMap<usize, Option<usize>>,
    files: &[TranslationFile],
    resolutions: &mut HashMap<usize, Resolution>,
    replacements: &mut Vec<(Row, Row, usize)>,
    observer: &impl Observer,
) -> Result<(), ControlledScanError> {
    let entries = |file: usize| files[file].entries.as_ref().unwrap();
    // Up through the layers. One that calls a thing otherwise ends what those
    // below have for it: that is the translation of the old name.
    let mut targets: HashMap<&str, Row> = HashMap::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    // What a mod says in its own jar goes over the copy in another one.
    let active = |layers: &[Layer], is_target: bool| {
        let order = |layer: &Layer| {
            let is_own = !layer.is_nested;
            Some((layer.priority?, is_target, is_own, layer.file))
        };
        layers.iter().filter_map(order).collect::<Vec<_>>()
    };
    let mut layers = active(&slot.sources, false);
    layers.extend(active(&slot.targets, true));
    layers.sort_unstable();
    for (priority, is_target, _, file) in layers {
        observer.check()?;
        let is_refused = files[file].parse_error.is_some();
        for (entry, (key, name)) in entries(file).iter().enumerate() {
            if entry.is_multiple_of(128) {
                observer.check()?;
            }
            if is_target && is_refused {
                // The game has no such line from here, and another one may.
                targets.entry(key).or_insert(Row { file, entry });
            } else if is_target {
                targets.insert(key, Row { file, entry });
            } else if let Some(before) = names.insert(key, name)
                && priority > MOD
                && !text::has_same_words(before, name)
            {
                targets.remove(key.as_str());
            }
        }
    }
    let mut owners = HashMap::new();
    for layer in &slot.sources {
        observer.check()?;
        if !pairs.contains_key(&layer.file) {
            continue;
        }
        for (entry, key) in entries(layer.file).keys().enumerate() {
            if entry.is_multiple_of(128) {
                observer.check()?;
            }
            let row = Row {
                file: layer.file,
                entry,
            };
            if let Some(priority) = layer.priority {
                // The texts in its code are the same in every jar of a mod.
                let gives_way = layer.is_nested && !code_text::is_key(key);
                let is_owned = matches!(owners.get(key.as_str()), Some(Owner::Active(..)));
                if !(gives_way && is_owned) {
                    owners.insert(key.as_str(), Owner::Active(row, priority));
                }
            } else {
                owners
                    .entry(key.as_str())
                    .and_modify(|owner| *owner = Owner::Ambiguous)
                    .or_insert(Owner::Optional(layer.file));
            }
        }
    }
    for layer in &slot.sources {
        observer.check()?;
        let pair = pairs.get(&layer.file);
        for (entry, (key, value)) in entries(layer.file).iter().enumerate() {
            if entry.is_multiple_of(128) {
                observer.check()?;
            }
            let owner = owners.get(key.as_str());
            if layer.priority == Some(MOD)
                && let Some(&Owner::Active(row, priority)) = owner
                && priority >= FIRST_PACK
                && entries(row.file)
                    .get_index(row.entry)
                    .is_some_and(|(_, ov)| ov != value)
            {
                replacements.push((
                    Row {
                        file: layer.file,
                        entry,
                    },
                    row,
                    priority,
                ));
            }
            let Some(&paired_target) = pair else {
                continue;
            };
            let target = targets.get(key.as_str()).copied();
            let owns_output = match owner {
                Some(Owner::Active(row, _)) => row.file == layer.file,
                Some(Owner::Optional(file)) => *file == layer.file && target.is_none(),
                _ => false,
            };
            if !owns_output {
                resolutions
                    .entry(layer.file)
                    .or_default()
                    .shadowed
                    .push(entry);
            } else if layer.priority.is_some()
                && let Some(target) = target
                && Some(target.file) != paired_target
            {
                resolutions
                    .entry(layer.file)
                    .or_default()
                    .overlay_targets
                    .push((entry, target));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incompatible_pack_line_is_not_the_enabled_list() {
        let text = "incompatibleResourcePacks:[\"file/Old.zip\"]\nresourcePacks:[\"vanilla\",\"file/New.zip\"]\n";
        let names = parse_enabled_packs(text).unwrap();
        assert_eq!(names, ["vanilla", "file/New.zip"]);
        assert_eq!(parse_enabled_packs("resourcePacks:[]"), Some(Vec::new()));
    }

    #[test]
    fn a_line_that_is_not_a_list_says_nothing() {
        for text in [
            "resourcePacks:[\"vanilla\",\n",
            "resourcePacks:5",
            "resourcePacks:\"ab\"",
            "lang:ko_kr",
        ] {
            assert_eq!(parse_enabled_packs(text), None, "{text}");
        }
    }
}
