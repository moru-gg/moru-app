//! What a mod says of itself in its jar. Each loader has a file of its own
//! for that, and a jar may carry several of them.

use std::io::{Read, Seek};
use std::path::Path;

use moru_core::archive::Archive;
use serde_json::Value;

use crate::loader::LoaderKind;
use crate::version::is_within;

/// Larger than any description of a mod.
const LIMIT: u64 = 4 * 1024 * 1024;
/// Jars in jars in jars.
const DEPTH: u32 = 3;

/// A mod as its maker describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModInfo {
    /// Empty when the jar does not say, as with some that only change others.
    pub id: String,
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub about: String,
    /// None for what every loader takes, or none.
    pub loaders: Vec<LoaderKind>,
    pub needs: Vec<Need>,
    /// Other ids it answers to, and those of the mods in it.
    pub also: Vec<String>,
    /// The picture's name in the jar.
    pub icon: Option<String>,
    /// It brings blocks or items, or a mod in it does. A world that is opened
    /// without it loses them.
    pub has_things: bool,
}

/// Something a mod does not start without.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub id: String,
    /// Which versions do, in the loader's words; empty for any.
    pub range: String,
}

impl ModInfo {
    /// None for what is not a jar, or a broken one.
    pub fn read(path: &Path) -> Option<Self> {
        Some(describe(&mut Archive::open(path).ok()?, DEPTH))
    }

    pub(crate) fn of(jar: Vec<u8>) -> Option<Self> {
        Some(describe(&mut Archive::from_bytes(jar).ok()?, DEPTH))
    }

    /// Whether it says that it runs in this version of the game; none when it
    /// says nothing.
    pub(crate) fn fits_game(&self, game: &str) -> Option<bool> {
        let need = self.needs.iter().find(|need| need.id == "minecraft")?;
        is_within(game, &need.range)
    }

    /// Whether something that needs `id` is content with this.
    pub fn answers_to(&self, id: &str) -> bool {
        self.id == id || self.also.iter().any(|also| also == id)
    }

    fn take(&mut self, other: Self) {
        if self.id.is_empty() {
            *self = Self {
                loaders: std::mem::take(&mut self.loaders),
                also: std::mem::take(&mut self.also),
                ..other
            };
            self.loaders.extend(other.loaders);
            self.also.extend(other.also);
            return;
        }
        // The same mod for another loader, or a second one in the jar.
        for loader in other.loaders {
            if !self.loaders.contains(&loader) {
                self.loaders.push(loader);
            }
        }
        for id in std::iter::once(other.id).chain(other.also) {
            if !id.is_empty() && !self.answers_to(&id) {
                self.also.push(id);
            }
        }
        if self.icon.is_none() {
            self.icon = other.icon;
        }
    }
}

/// The picture of the mod at `path`, as it is in the jar.
pub fn icon(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut jar = Archive::open(path).ok()?;
    jar.read_capped(name, LIMIT).ok()?
}

fn describe<R: Read + Seek>(jar: &mut Archive<R>, depth: u32) -> ModInfo {
    let mut found = ModInfo::default();
    let mut inside = Vec::new();
    let mut read = |name: &str| jar.read_capped(name, LIMIT).ok().flatten();
    if let Some(file) = read("fabric.mod.json").and_then(json) {
        found.take(fabric(&file));
        inside.extend(paths(&file["jars"]));
    }
    if let Some(file) = read("quilt.mod.json").and_then(json) {
        found.take(quilt(&file["quilt_loader"]));
        inside.extend(paths(&file["quilt_loader"]["jars"]));
    }
    for (name, loader) in [
        ("META-INF/neoforge.mods.toml", LoaderKind::NeoForge),
        ("META-INF/mods.toml", LoaderKind::Forge),
    ] {
        let Some(bytes) = read(name) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let Ok(file) = text.trim_start_matches('\u{feff}').parse::<toml::Table>() else {
            continue;
        };
        let manifest = read(MANIFEST);
        for (place, item) in tables(&file, "mods").enumerate() {
            let mut one = forge(&file, item, manifest.as_deref());
            if place == 0 {
                // NeoForge had Forge's file at first, and only what a mod
                // needs tells them apart.
                let is_neo = one.needs.iter().any(|need| need.id == "neoforge");
                one.loaders
                    .push(if is_neo { LoaderKind::NeoForge } else { loader });
            }
            found.take(one);
        }
    }
    if found.id.is_empty()
        && let Some(file) = read("mcmod.info").and_then(json)
    {
        let all = file.as_array().or_else(|| file["modList"].as_array());
        for item in all.into_iter().flatten() {
            found.take(old_forge(item));
        }
    }
    if let Some(file) = read("META-INF/jarjar/metadata.json").and_then(json) {
        let jars = file["jars"].as_array().into_iter().flatten();
        inside.extend(jars.filter_map(|jar| Some(jar["path"].as_str()?.to_owned())));
    }
    found.has_things = jar.any_name(is_of_a_thing);
    if depth > 0 {
        for name in inside {
            let bytes = jar.read_capped(&name, u64::from(u32::MAX)).ok().flatten();
            let Some(mut jar) = bytes.and_then(|bytes| Archive::from_bytes(bytes).ok()) else {
                continue;
            };
            let other = describe(&mut jar, depth - 1);
            found.has_things |= other.has_things;
            // What is in it is no reason to call it something else.
            for id in std::iter::once(other.id).chain(other.also) {
                if !id.is_empty() && !found.answers_to(&id) {
                    found.also.push(id);
                }
            }
        }
    }
    found
}

/// Where the game, in one version or another, looks for how a block or an item
/// looks. A mod that has something there for the game's own brings none.
fn is_of_a_thing(name: &str) -> bool {
    const FOLDERS: [&str; 5] = [
        "blockstates/",
        "items/",
        "models/item/",
        "textures/blocks/",
        "textures/items/",
    ];
    let inside = name.strip_prefix("assets/");
    inside
        .and_then(|name| name.split_once('/'))
        .is_some_and(|(of, name)| {
            of != "minecraft" && FOLDERS.iter().any(|folder| name.starts_with(folder))
        })
}

/// Some have line breaks in their texts, which JSON does not allow and the
/// loaders do.
fn json(bytes: Vec<u8>) -> Option<Value> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(bytes).ok().or_else(|| {
        let plain: Vec<u8> = bytes
            .iter()
            .map(|byte| if *byte < b' ' { b' ' } else { *byte })
            .collect();
        serde_json::from_slice(&plain).ok()
    })
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().trim().to_owned()
}

fn paths(jars: &Value) -> Vec<String> {
    let jars = jars.as_array().into_iter().flatten();
    jars.filter_map(|jar| Some(jar["file"].as_str().or(jar.as_str())?.to_owned()))
        .collect()
}

fn fabric(file: &Value) -> ModInfo {
    let authors = file["authors"].as_array().into_iter().flatten();
    ModInfo {
        id: text(&file["id"]),
        name: text(&file["name"]),
        version: version(&text(&file["version"]), None),
        authors: authors
            .filter_map(|author| author["name"].as_str().or(author.as_str()))
            .map(str::to_owned)
            .collect(),
        about: text(&file["description"]),
        loaders: vec![LoaderKind::Fabric],
        needs: (file["depends"].as_object().into_iter().flatten())
            .map(|(id, range)| Need {
                id: id.clone(),
                range: ranges(range),
            })
            .collect(),
        also: strings(&file["provides"]),
        icon: match &file["icon"] {
            Value::Object(sizes) => sizes.values().next_back().map(text),
            icon => icon.as_str().map(str::to_owned),
        }
        .map(|name| name.trim_start_matches('/').to_owned()),
        has_things: false,
    }
}

fn quilt(file: &Value) -> ModInfo {
    let about = &file["metadata"];
    let needs = file["depends"].as_array().into_iter().flatten();
    ModInfo {
        id: text(&file["id"]),
        name: text(&about["name"]),
        version: version(&text(&file["version"]), None),
        authors: (about["contributors"].as_object().into_iter().flatten())
            .map(|(name, _)| name.clone())
            .collect(),
        about: text(&about["description"]),
        loaders: vec![LoaderKind::Quilt],
        needs: needs
            .filter(|need| need["optional"].as_bool() != Some(true))
            .filter_map(|need| {
                Some(Need {
                    id: need["id"].as_str().or(need.as_str())?.to_owned(),
                    range: ranges(&need["versions"]),
                })
            })
            .collect(),
        also: (file["provides"].as_array().into_iter().flatten())
            .filter_map(|also| Some(also["id"].as_str().or(also.as_str())?.to_owned()))
            .collect(),
        icon: match &about["icon"] {
            Value::Object(sizes) => sizes.values().next_back().map(text),
            icon => icon.as_str().map(str::to_owned),
        },
        has_things: false,
    }
}

fn strings(all: &Value) -> Vec<String> {
    let all = all.as_array().into_iter().flatten();
    all.filter_map(|one| Some(one.as_str()?.to_owned()))
        .collect()
}

/// One range, or several of which one has to fit.
fn ranges(range: &Value) -> String {
    match range {
        Value::Array(_) => strings(range).join(" || "),
        range => text(range).trim_start_matches('*').to_owned(),
    }
}

fn tables<'t>(file: &'t toml::Table, name: &str) -> impl Iterator<Item = &'t toml::Table> {
    let all = file.get(name).and_then(toml::Value::as_array);
    all.into_iter().flatten().filter_map(toml::Value::as_table)
}

fn forge(file: &toml::Table, item: &toml::Table, manifest: Option<&[u8]>) -> ModInfo {
    let word = |table: &toml::Table, name: &str| {
        let value = table.get(name).and_then(toml::Value::as_str);
        value.unwrap_or_default().trim().to_owned()
    };
    let id = word(item, "modId");
    let needs = file
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|all| tables(all, &id))
        .filter(|need| {
            let is_needed = match need.get("type").and_then(toml::Value::as_str) {
                Some(kind) => kind.eq_ignore_ascii_case("required"),
                None => need.get("mandatory").and_then(toml::Value::as_bool) == Some(true),
            };
            is_needed && !word(need, "side").eq_ignore_ascii_case("server")
        })
        .map(|need| Need {
            id: word(need, "modId"),
            range: word(need, "versionRange"),
        });
    let authors = match item.get("authors").or_else(|| file.get("authors")) {
        Some(toml::Value::Array(all)) => all
            .iter()
            .filter_map(|one| Some(one.as_str()?.to_owned()))
            .collect(),
        Some(toml::Value::String(one)) => people(one),
        _ => Vec::new(),
    };
    let icon = ["logoFile", "iconFile"];
    let icon = icon.map(|name| word(item, name));
    let shared = word(file, "logoFile");
    ModInfo {
        name: word(item, "displayName"),
        version: version(&word(item, "version"), manifest),
        authors,
        about: word(item, "description"),
        loaders: Vec::new(),
        needs: needs.collect(),
        also: Vec::new(),
        icon: icon
            .into_iter()
            .chain([shared])
            .find(|name| !name.is_empty()),
        has_things: false,
        id,
    }
}

fn old_forge(item: &Value) -> ModInfo {
    // `minecraft@[1.12.2,)`, or `Forge` alone.
    let needs = strings(&item["requiredMods"]);
    let authors = item["authorList"].as_array().or(item["authors"].as_array());
    ModInfo {
        id: text(&item["modid"]),
        name: text(&item["name"]),
        version: version(&text(&item["version"]), None),
        authors: authors
            .into_iter()
            .flatten()
            .filter_map(|author| Some(author.as_str()?.to_owned()))
            .collect(),
        about: text(&item["description"]),
        loaders: vec![LoaderKind::Forge],
        needs: needs
            .iter()
            .map(|need| {
                let (id, range) = need.split_once('@').unwrap_or((need, ""));
                Need {
                    id: id.to_owned(),
                    range: range.to_owned(),
                }
            })
            .collect(),
        also: Vec::new(),
        icon: Some(text(&item["logoFile"]).trim_start_matches('/').to_owned())
            .filter(|name| !name.is_empty()),
        has_things: false,
    }
}

fn people(text: &str) -> Vec<String> {
    let all = text.split([',', ';', '&']).map(str::trim);
    all.filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

const MANIFEST: &str = "META-INF/MANIFEST.MF";
pub(crate) const VERSION: &str = "Implementation-Version";

/// The manifest of the jar at `path`, if it is one.
pub(crate) fn manifest(path: &Path) -> Option<String> {
    let mut jar = Archive::open(path).ok()?;
    let manifest = jar.read_capped(MANIFEST, LIMIT).ok()??;
    Some(String::from_utf8_lossy(&manifest).into_owned())
}

/// What a manifest says under this name.
pub(crate) fn entry<'m>(manifest: &'m str, name: &str) -> Option<&'m str> {
    let mut lines = manifest.lines();
    let said = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    Some(said.trim()).filter(|said| !said.is_empty())
}

/// `${file.jarVersion}` is what the jar's manifest has. Nothing for one that
/// was never filled in.
fn version(said: &str, manifest: Option<&[u8]>) -> String {
    if said == "${file.jarVersion}" {
        let manifest = String::from_utf8_lossy(manifest.unwrap_or_default());
        return entry(&manifest, VERSION).unwrap_or_default().to_owned();
    }
    if said.contains("${") || said.starts_with('@') {
        return String::new();
    }
    said.to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fake::zipped;

    fn read(members: &[(&str, &[u8])]) -> ModInfo {
        describe(&mut Archive::from_bytes(zipped(members)).unwrap(), DEPTH)
    }

    #[test]
    fn a_mod_brings_blocks_or_items_or_only_changes_how_things_look() {
        let has_things = |names: &[&str]| {
            let members: Vec<(&str, &[u8])> =
                names.iter().map(|name| (*name, &b"{}"[..])).collect();
            read(&members).has_things
        };
        assert!(has_things(&["assets/create/blockstates/shaft.json"]));
        assert!(has_things(&["assets/ic2/textures/items/dust.png"]));
        assert!(!has_things(&[
            "assets/minecraft/blockstates/stone.json",
            "assets/sodium/lang/en_us.json",
            "assets/sodium/textures/gui/icon.png",
        ]));
        let inner = zipped(&[
            ("fabric.mod.json", br#"{"id": "inner"}"#),
            ("assets/inner/items/book.json", b"{}"),
        ]);
        let outer = br#"{"id": "outer", "jars": [{"file": "inner.jar"}]}"#;
        let outer = read(&[("fabric.mod.json", outer), ("inner.jar", &inner)]);
        assert!(outer.has_things);
    }

    #[test]
    fn a_fabric_mod_answers_for_the_ones_in_it() {
        let inner = json!({"id": "lib-base", "version": "2"}).to_string();
        let inner = zipped(&[("fabric.mod.json", inner.as_bytes())]);
        // With a line break where JSON has none.
        let outer = "{\"id\": \"lib\", \"name\": \"The\nLib\", \"version\": \"1.2+1.21\", \
            \"authors\": [\"A\", {\"name\": \"B\"}], \"provides\": [\"old-lib\"], \
            \"depends\": {\"minecraft\": \">=1.21\", \"fabricloader\": [\">=0.15\", \"0.14\"], \"other\": \"*\"}, \
            \"icon\": {\"32\": \"small.png\", \"128\": \"large.png\"}, \"jars\": [{\"file\": \"META-INF/jars/base.jar\"}]}";
        let found = read(&[
            ("fabric.mod.json", outer.as_bytes()),
            ("META-INF/jars/base.jar", &inner),
        ]);
        assert_eq!((found.id.as_str(), found.name.as_str()), ("lib", "The Lib"));
        assert_eq!(found.version, "1.2+1.21");
        assert_eq!(found.authors, ["A", "B"]);
        assert_eq!(found.icon.as_deref(), Some("large.png"));
        assert_eq!(found.loaders, [LoaderKind::Fabric]);
        assert!(found.answers_to("lib-base") && found.answers_to("old-lib"));
        let needs: Vec<_> = found
            .needs
            .iter()
            .map(|need| (need.id.as_str(), need.range.as_str()))
            .collect();
        assert_eq!(
            needs,
            [
                ("minecraft", ">=1.21"),
                ("fabricloader", ">=0.15 || 0.14"),
                ("other", "")
            ]
        );
    }

    #[test]
    fn a_forge_mod_has_its_version_from_the_manifest_and_only_real_needs() {
        let file = r#"
            modLoader = "javafml"
            logoFile = "logo.png"
            [[mods]]
            modId = "first"
            version = "${file.jarVersion}"
            displayName = "First"
            authors = "A, B & C"
            [[mods]]
            modId = "second"
            [[dependencies.first]]
            modId = "geckolib"
            mandatory = true
            versionRange = "[4,)"
            side = "BOTH"
            [[dependencies.first]]
            modId = "jei"
            mandatory = false
            [[dependencies.first]]
            modId = "curios"
            type = "required"
        "#;
        let manifest = b"Manifest-Version: 1.0\r\nImplementation-Version: 3.1.4\r\n";
        let found = read(&[
            ("META-INF/mods.toml", file.as_bytes()),
            ("META-INF/MANIFEST.MF", manifest),
        ]);
        assert_eq!(
            (found.id.as_str(), found.version.as_str()),
            ("first", "3.1.4")
        );
        assert_eq!(found.authors, ["A", "B", "C"]);
        assert_eq!(found.also, ["second"]);
        assert_eq!(found.icon.as_deref(), Some("logo.png"));
        let needs: Vec<_> = found.needs.iter().map(|need| need.id.as_str()).collect();
        assert_eq!(needs, ["geckolib", "curios"]);
        assert_eq!(found.loaders, [LoaderKind::Forge]);
        // In the first versions of NeoForge.
        let neo = "[[mods]]\nmodId = \"a\"\n[[dependencies.a]]\nmodId = \"neoforge\"\ntype = \"required\"";
        let found = read(&[("META-INF/mods.toml", neo.as_bytes())]);
        assert_eq!(found.loaders, [LoaderKind::NeoForge]);
    }

    #[test]
    fn an_old_mod_and_a_jar_without_a_word_are_read_too() {
        let info = json!([{"modid": "jei", "name": "JEI", "version": "@VERSION@", "authorList": ["mezz"],
            "requiredMods": ["Forge@[14,)"], "logoFile": ""}]);
        let found = read(&[("mcmod.info", info.to_string().as_bytes())]);
        assert_eq!((found.id.as_str(), found.version.as_str()), ("jei", ""));
        assert_eq!(found.needs[0].range, "[14,)");
        assert_eq!(found.icon, None);
        assert_eq!(read(&[("a.class", b"")]), ModInfo::default());
    }
}
