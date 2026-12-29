//! What a mod says of itself in its jar. Each loader has a file of its own
//! for that, and a jar may carry several of them. In a pack it goes by the
//! one that the pack's loader reads.

use std::io::{Read, Seek};
use std::path::Path;
use std::sync::LazyLock;

use moru_core::archive::Archive;
use regex::{Captures, Regex};
use serde_json::Value;

use crate::loader::{LoaderKind, LoaderVersion};
use crate::setup::Version;
use crate::version::{compare, is_within};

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
    /// All that load the jar. None when it does not say.
    pub loaders: Vec<LoaderKind>,
    /// Only what the pack's loader looks for before it starts the game.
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
    /// As it is in a pack of this version. None for what is not a jar, or a
    /// broken one.
    pub fn read(path: &Path, version: &Version) -> Option<Self> {
        Some(describe(&mut Archive::open(path).ok()?, version, DEPTH))
    }

    pub(crate) fn of(jar: Vec<u8>, version: &Version) -> Option<Self> {
        let mut jar = Archive::from_bytes(jar).ok()?;
        Some(describe(&mut jar, version, DEPTH))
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

    fn answer_to(&mut self, ids: impl IntoIterator<Item = String>) {
        for id in ids {
            if !id.is_empty() && !self.answers_to(&id) {
                self.also.push(id);
            }
        }
    }

    /// A second mod in the same file.
    fn join(&mut self, other: Self) {
        for need in other.needs {
            if self.needs.iter().all(|known| known.id != need.id) {
                self.needs.push(need);
            }
        }
        self.answer_to([other.id].into_iter().chain(other.also));
    }

    /// The same mod for another loader: what this one leaves open is there.
    fn fill(&mut self, other: Self) {
        for (own, other) in [
            (&mut self.id, other.id),
            (&mut self.name, other.name),
            (&mut self.version, other.version),
            (&mut self.about, other.about),
        ] {
            if own.is_empty() {
                *own = other;
            }
        }
        if self.authors.is_empty() {
            self.authors = other.authors;
        }
    }
}

/// The picture of the mod at `path`, as it is in the jar.
pub fn icon(path: &Path, name: &str) -> Option<Vec<u8>> {
    member(&mut Archive::open(path).ok()?, name)
}

/// A file that says what a jar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum File {
    Fabric,
    Quilt,
    NeoForge,
    Forge,
    /// Up to 1.12.
    OldForge,
}

impl File {
    const ALL: [Self; 5] = [
        Self::Fabric,
        Self::Quilt,
        Self::NeoForge,
        Self::Forge,
        Self::OldForge,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Fabric => "fabric.mod.json",
            Self::Quilt => "quilt.mod.json",
            Self::NeoForge => "META-INF/neoforge.mods.toml",
            Self::Forge => "META-INF/mods.toml",
            Self::OldForge => "mcmod.info",
        }
    }

    /// Those that a pack's loader looks for: it reads the first there is.
    /// Where there is no loader, that may be any.
    fn read_by(version: &Version) -> &'static [Self] {
        let is_before = |game: &str| compare(&version.game, game).is_lt();
        match version.loader.as_ref().map(|loader| loader.kind) {
            None => &Self::ALL,
            Some(LoaderKind::Fabric) => &[Self::Fabric],
            Some(LoaderKind::Quilt) => &[Self::Quilt, Self::Fabric],
            Some(LoaderKind::Forge) if is_before("1.13") => &[Self::OldForge],
            Some(LoaderKind::Forge) => &[Self::Forge],
            Some(LoaderKind::NeoForge) if is_before("1.20.5") => &[Self::Forge],
            Some(LoaderKind::NeoForge) => &[Self::NeoForge],
        }
    }

    /// The mods it names, and the jars in this one that come along.
    fn tell(self, bytes: &[u8]) -> Option<(Vec<ModInfo>, Vec<String>)> {
        Some(match self {
            Self::Fabric => {
                let file = json(bytes)?;
                (vec![fabric(&file)], paths(&file["jars"]))
            }
            Self::Quilt => {
                let file = json(bytes)?;
                (vec![quilt(&file)], paths(&file["quilt_loader"]["jars"]))
            }
            Self::NeoForge | Self::Forge => {
                let file = table(bytes)?;
                let mods = tables(&file, "mods").map(|item| forge(&file, item, self));
                (mods.collect(), Vec::new())
            }
            Self::OldForge => {
                let file = json(bytes)?;
                let mods = file.as_array().or_else(|| file["modList"].as_array())?;
                (mods.iter().map(old_forge).collect(), Vec::new())
            }
        })
    }

    /// Which loader it is there for. `by` is the pack's, when that reads it.
    fn loader(self, mods: &[ModInfo], by: Option<&LoaderVersion>) -> LoaderKind {
        match self {
            Self::Fabric => LoaderKind::Fabric,
            Self::Quilt => LoaderKind::Quilt,
            Self::NeoForge => LoaderKind::NeoForge,
            Self::OldForge => LoaderKind::Forge,
            // NeoForge had Forge's file at first, and only what a mod needs
            // tells them apart.
            Self::Forge => {
                let mut needs = mods.iter().flat_map(|one| &one.needs);
                let of = needs.find(|need| need.id == "forge" || need.id == "neoforge");
                let is_neos = of.map_or_else(
                    || by.is_some_and(|by| by.kind == LoaderKind::NeoForge),
                    |need| need.id == "neoforge",
                );
                if is_neos {
                    LoaderKind::NeoForge
                } else {
                    LoaderKind::Forge
                }
            }
        }
    }
}

fn describe<R: Read + Seek>(jar: &mut Archive<R>, version: &Version, depth: u32) -> ModInfo {
    let manifest = member(jar, MANIFEST).unwrap_or_default();
    let manifest = String::from_utf8_lossy(&manifest);
    let (mut found, mut inside) = told(jar, &manifest, version);

    // What takes part in the loader itself needs none of these files.
    let (mut in_forge, mut in_neoforge) = (false, false);
    jar.any_name(|name| {
        found.has_things |= is_of_a_thing(name);
        if let Some(service) = name.strip_prefix("META-INF/services/") {
            let is_shared = service.starts_with("cpw.mods.modlauncher.");
            in_forge |= is_shared || service.starts_with("net.minecraftforge.");
            in_neoforge |= is_shared || service.starts_with("net.neoforged.");
        }
        false
    });
    let loader = version.loader.as_ref().map(|loader| loader.kind);
    if !matches!(loader, Some(LoaderKind::Fabric | LoaderKind::Quilt)) {
        let listed = member(jar, "META-INF/jarjar/metadata.json").and_then(|bytes| json(&bytes));
        let jars = listed.iter().filter_map(|file| file["jars"].as_array());
        let jars = jars.flatten().filter_map(|jar| jar["path"].as_str());
        inside.extend(jars.map(str::to_owned));
        if in_forge || in_neoforge {
            // It may add any of them while the game starts.
            let jars = jar.names().into_iter();
            inside.extend(jars.filter(|name| name.ends_with(".jar")));
        }
    }
    let says = |name: &str| entry(&manifest, name).is_some();
    let is_old = File::read_by(version).contains(&File::OldForge);
    in_forge |= says("FMLModType") || is_old && (says("FMLCorePlugin") || says("TweakClass"));
    in_neoforge |= says("FMLModType");
    for (loader, is_in) in [
        (LoaderKind::Forge, in_forge),
        (LoaderKind::NeoForge, in_neoforge),
    ] {
        // One that says nothing at all may be for any of them.
        if is_in && !found.loaders.is_empty() && !found.loaders.contains(&loader) {
            found.loaders.push(loader);
        }
    }

    if depth > 0 {
        inside.sort_unstable();
        inside.dedup();
        for name in inside {
            let bytes = jar.read_capped(&name, u64::from(u32::MAX)).ok().flatten();
            let Some(mut jar) = bytes.and_then(|bytes| Archive::from_bytes(bytes).ok()) else {
                continue;
            };
            let other = describe(&mut jar, version, depth - 1);
            found.has_things |= other.has_things;
            // What is in it is no reason to call it something else.
            found.answer_to([other.id].into_iter().chain(other.also));
        }
    }
    found
}

/// What its files say, and the jars in it that come along.
fn told<R: Read + Seek>(
    jar: &mut Archive<R>,
    manifest: &str,
    version: &Version,
) -> (ModInfo, Vec<String>) {
    let own = File::read_by(version);
    let others = File::ALL.iter().filter(|file| !own.contains(file));
    let mut found: Option<ModInfo> = None;
    let (mut loaders, mut icons, mut inside) = (Vec::new(), Vec::new(), Vec::new());
    for file in own.iter().chain(others) {
        let Some(bytes) = member(jar, file.name()) else {
            continue;
        };
        let is_read = own.contains(file);
        let (mods, jars) = file.tell(&bytes).unwrap_or_default();
        let is_for = file.loader(&mods, version.loader.as_ref().filter(|_| is_read));
        // A newer Forge doesn't look at the old file.
        let is_said = *file != File::OldForge || is_read || loaders.is_empty();
        if is_said && !loaders.contains(&is_for) {
            loaders.push(is_for);
        }
        let mut mods = mods.into_iter();
        let Some(mut first) = mods.next() else {
            continue;
        };
        icons.extend(first.icon.take());
        if let Some(found) = &mut found {
            found.fill(first);
            continue;
        }
        mods.for_each(|other| first.join(other));
        if first.version.is_empty() {
            first.version = said(entry(manifest, VERSION).unwrap_or_default());
        }
        if !is_read {
            // Only the other loader would ask for them.
            first.needs.clear();
        }
        inside = jars;
        found = Some(first);
    }
    let mut found = found.unwrap_or_default();
    found.loaders = loaders;
    found.icon = icons.into_iter().find(|name| jar.has(name));
    (found, inside)
}

fn member<R: Read + Seek>(jar: &mut Archive<R>, name: &str) -> Option<Vec<u8>> {
    jar.read_capped(name, LIMIT).ok()?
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
fn json(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice(bytes).ok().or_else(|| {
        let plain: Vec<u8> = bytes
            .iter()
            .map(|byte| if *byte < b' ' { b' ' } else { *byte })
            .collect();
        serde_json::from_slice(&plain).ok()
    })
}

/// It is the same with TOML, for a text that starts with one `"`.
fn table(bytes: &[u8]) -> Option<toml::Table> {
    static TEXTS: LazyLock<Regex> = LazyLock::new(|| {
        let texts = r#"(?s)""".*?"""|'''.*?'''|'[^'\n]*'|#[^\n]*|("(?:[^"\\]|\\.)*")"#;
        Regex::new(texts).expect("the pattern compiles")
    });
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    text.parse().ok().or_else(|| {
        let plain = TEXTS.replace_all(text, |found: &Captures| match found.get(1) {
            Some(text) => text.as_str().replace('\r', "").replace('\n', "\\n"),
            None => found[0].to_owned(),
        });
        plain.parse().ok()
    })
}

/// Nothing for what a build should have filled in and did not, as `${name}`
/// or `@VERSION@`.
fn said(text: &str) -> String {
    static OPEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\$\{|@\w+@").expect("the pattern compiles"));
    let text = text.trim();
    if OPEN.is_match(text) {
        return String::new();
    }
    text.to_owned()
}

fn text(value: &Value) -> String {
    said(value.as_str().unwrap_or_default())
}

fn names<'a>(all: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let all = all.into_iter().map(said);
    all.filter(|name| !name.is_empty()).collect()
}

fn paths(jars: &Value) -> Vec<String> {
    let jars = jars.as_array().into_iter().flatten();
    jars.filter_map(|jar| Some(jar["file"].as_str().or(jar.as_str())?.to_owned()))
        .collect()
}

fn fabric(file: &Value) -> ModInfo {
    let authors = file["authors"].as_array().into_iter().flatten();
    // Where somebody plays, one for servers isn't even looked at.
    let is_here = file["environment"] != "server";
    let needs = file["depends"].as_object().filter(|_| is_here);
    ModInfo {
        id: text(&file["id"]),
        name: text(&file["name"]),
        version: text(&file["version"]),
        authors: names(authors.filter_map(|author| author["name"].as_str().or(author.as_str()))),
        about: text(&file["description"]),
        needs: (needs.into_iter().flatten())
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
        ..ModInfo::default()
    }
}

fn quilt(file: &Value) -> ModInfo {
    let is_here = file["minecraft"]["environment"] != "dedicated_server";
    let file = &file["quilt_loader"];
    let about = &file["metadata"];
    let needs = file["depends"].as_array().filter(|_| is_here);
    let contributors = about["contributors"].as_object();
    ModInfo {
        id: text(&file["id"]),
        name: text(&about["name"]),
        version: text(&file["version"]),
        authors: names(
            contributors
                .into_iter()
                .flat_map(|all| all.keys().map(String::as_str)),
        ),
        about: text(&about["description"]),
        needs: (needs.into_iter().flatten())
            // Several of which one is enough have no id.
            .filter(|need| need["optional"] != true && need["unless"].is_null())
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
        ..ModInfo::default()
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

fn forge(file: &toml::Table, item: &toml::Table, kind: File) -> ModInfo {
    let word = |table: &toml::Table, name: &str| {
        let value = table.get(name).and_then(toml::Value::as_str);
        said(value.unwrap_or_default())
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
                // Where neither is said, NeoForge asks for it.
                None => (need.get("mandatory").and_then(toml::Value::as_bool))
                    .unwrap_or(kind == File::NeoForge),
            };
            is_needed && !word(need, "side").eq_ignore_ascii_case("server")
        })
        .map(|need| Need {
            id: word(need, "modId"),
            range: word(need, "versionRange"),
        });
    let authors = match item.get("authors").or_else(|| file.get("authors")) {
        Some(toml::Value::Array(all)) => names(all.iter().filter_map(toml::Value::as_str)),
        Some(toml::Value::String(one)) => names(one.split([',', ';', '&'])),
        _ => Vec::new(),
    };
    let icon = [(item, "logoFile"), (item, "iconFile"), (file, "logoFile")];
    let mut icon = icon.into_iter().map(|(table, name)| word(table, name));
    ModInfo {
        name: word(item, "displayName"),
        // `${file.jarVersion}` is in the manifest.
        version: word(item, "version"),
        authors,
        about: word(item, "description"),
        needs: needs.collect(),
        icon: icon.find(|name| !name.is_empty()),
        id,
        ..ModInfo::default()
    }
}

fn old_forge(item: &Value) -> ModInfo {
    // `minecraft@[1.12.2,)`, or `Forge` alone. It is no more than a note,
    // unless it says that it counts.
    let mut needs = strings(&item["requiredMods"]);
    needs.retain(|_| item["useDependencyInformation"] == true);
    let authors = item["authorList"].as_array().or(item["authors"].as_array());
    ModInfo {
        id: text(&item["modid"]),
        name: text(&item["name"]),
        version: text(&item["version"]),
        authors: names(authors.into_iter().flatten().filter_map(Value::as_str)),
        about: text(&item["description"]),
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
        icon: Some(text(&item["logoFile"]).trim_start_matches('/').to_owned())
            .filter(|name| !name.is_empty()),
        ..ModInfo::default()
    }
}

const MANIFEST: &str = "META-INF/MANIFEST.MF";
pub(crate) const VERSION: &str = "Implementation-Version";

/// The manifest of the jar at `path`, if it is one.
pub(crate) fn manifest(path: &Path) -> Option<String> {
    let manifest = member(&mut Archive::open(path).ok()?, MANIFEST)?;
    Some(String::from_utf8_lossy(&manifest).into_owned())
}

/// What a manifest says under this name.
pub(crate) fn entry<'m>(manifest: &'m str, name: &str) -> Option<&'m str> {
    let mut lines = manifest.lines();
    let said = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    Some(said.trim()).filter(|said| !said.is_empty())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fake::zipped;

    /// In a pack without a loader.
    fn read(members: &[(&str, &[u8])]) -> ModInfo {
        ModInfo::of(zipped(members), &Version::vanilla("1.21.1")).unwrap()
    }

    fn read_on(kind: LoaderKind, game: &str, members: &[(&str, &[u8])]) -> ModInfo {
        let version = Version {
            game: game.to_owned(),
            loader: Some(LoaderVersion {
                kind,
                version: "1".to_owned(),
            }),
        };
        ModInfo::of(zipped(members), &version).unwrap()
    }

    fn needs(of: &ModInfo) -> Vec<&str> {
        of.needs.iter().map(|need| need.id.as_str()).collect()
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
            ("large.png", b""),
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
            ("logo.png", b""),
        ]);
        assert_eq!(
            (found.id.as_str(), found.version.as_str()),
            ("first", "3.1.4")
        );
        assert_eq!(found.authors, ["A", "B", "C"]);
        assert_eq!(found.also, ["second"]);
        assert_eq!(found.icon.as_deref(), Some("logo.png"));
        assert_eq!(needs(&found), ["geckolib", "curios"]);
        assert_eq!(found.loaders, [LoaderKind::Forge]);
        // In the first versions of NeoForge.
        let neo = "[[mods]]\nmodId = \"a\"\n[[dependencies.a]]\nmodId = \"neoforge\"\ntype = \"required\"";
        let found = read(&[("META-INF/mods.toml", neo.as_bytes())]);
        assert_eq!(found.loaders, [LoaderKind::NeoForge]);
    }

    #[test]
    fn an_old_mod_and_a_jar_without_a_word_are_read_too() {
        let mut info = json!([{"modid": "jei", "name": "JEI", "version": "@VERSION@",
            "authorList": ["mezz"], "requiredMods": ["Forge@[14,)"], "logoFile": ""}]);
        let found = read(&[("mcmod.info", info.to_string().as_bytes())]);
        assert_eq!((found.id.as_str(), found.version.as_str()), ("jei", ""));
        assert_eq!((found.icon, found.needs), (None, Vec::new()));
        info[0]["useDependencyInformation"] = json!(true);
        let found = read(&[("mcmod.info", info.to_string().as_bytes())]);
        assert_eq!(found.needs[0].range, "[14,)");
        assert_eq!(read(&[("a.class", b"")]), ModInfo::default());
    }

    #[test]
    fn a_jar_for_several_loaders_says_what_the_packs_loader_reads() {
        // The build filled in only what it made last.
        let fabric = br#"{"id": "config", "name": "${name}", "version": "${version}",
            "description": "Made with ${loader}", "authors": ["@AUTHOR@", "Mail (@home)"],
            "depends": {"fabric-api": "*"}, "icon": "fabric.png", "jars": [{"file": "inner.jar"}]}"#;
        let forge = r#"
            [[mods]]
            modId = "config_forge"
            displayName = "Config"
            version = "${file.jarVersion}"
            description = "Screens"
            logoFile = "forge.png"
            [[dependencies.config_forge]]
            modId = "forge"
            mandatory = true
            [[dependencies.config_forge]]
            modId = "forge_lib"
            mandatory = true
        "#;
        let neoforge = r#"
            [[mods]]
            modId = "config"
            displayName = "Config"
            [[dependencies.config]]
            modId = "neo_lib"
        "#;
        let inner = zipped(&[("fabric.mod.json", br#"{"id": "inner"}"#)]);
        let members: [(&str, &[u8]); 7] = [
            ("fabric.mod.json", fabric),
            ("META-INF/mods.toml", forge.as_bytes()),
            ("META-INF/neoforge.mods.toml", neoforge.as_bytes()),
            (MANIFEST, b"Implementation-Version: 3.2\n"),
            ("inner.jar", &inner),
            ("fabric.png", b""),
            ("forge.png", b""),
        ];
        for (kind, game, id, needed, icon) in [
            (
                LoaderKind::Forge,
                "1.20.1",
                "config_forge",
                ["forge", "forge_lib"].as_slice(),
                "forge.png",
            ),
            (
                LoaderKind::NeoForge,
                "1.21.1",
                "config",
                &["neo_lib"],
                "fabric.png",
            ),
            (
                LoaderKind::Fabric,
                "1.21.1",
                "config",
                &["fabric-api"],
                "fabric.png",
            ),
            (
                LoaderKind::Quilt,
                "1.21.1",
                "config",
                &["fabric-api"],
                "fabric.png",
            ),
        ] {
            let found = read_on(kind, game, &members);
            assert_eq!((found.id.as_str(), needs(&found)), (id, needed.to_vec()));
            assert_eq!(
                (found.name.as_str(), found.version.as_str()),
                ("Config", "3.2")
            );
            assert_eq!(found.icon.as_deref(), Some(icon));
            assert_eq!(found.about, "Screens");
            // Forge doesn't look for jars where Fabric does.
            let is_fabric = matches!(kind, LoaderKind::Fabric | LoaderKind::Quilt);
            assert_eq!(found.answers_to("inner"), is_fabric);
            assert_eq!(found.authors, ["Mail (@home)"]);
            for kind in [LoaderKind::Fabric, LoaderKind::Forge, LoaderKind::NeoForge] {
                assert!(found.loaders.contains(&kind));
            }
        }
        // Until 1.20.4 NeoForge reads Forge's.
        let found = read_on(LoaderKind::NeoForge, "1.20.4", &members);
        assert_eq!(found.id, "config_forge");
        // One for Fabric alone has no needs where nobody looks at them.
        let found = read_on(LoaderKind::Forge, "1.20.1", &members[..1]);
        assert_eq!(
            (needs(&found), found.loaders.as_slice()),
            (Vec::new(), [LoaderKind::Fabric].as_slice())
        );
    }

    #[test]
    fn what_a_loader_is_built_on_needs_no_file_of_its_own() {
        let about = ("fabric.mod.json", &br#"{"id": "hook", "name": "Hook"}"#[..]);
        let old = ("mcmod.info", &br#"[{"modid": "settings"}]"#[..]);
        let locator = "META-INF/services/net.minecraftforge.forgespi.locating.IModLocator";
        let shared = "META-INF/services/cpw.mods.modlauncher.api.ITransformationService";
        let newer = "META-INF/services/net.neoforged.neoforgespi.locating.IModFileCandidateLocator";
        let library = (MANIFEST, &b"FMLModType: GAMELIBRARY\r\n"[..]);
        let core = (MANIFEST, &b"FMLCorePlugin: hook.Core\r\n"[..]);
        let runs = |kind, game: &str, members: &[(&str, &[u8])]| {
            read_on(kind, game, members).loaders.contains(&kind)
        };
        assert!(runs(LoaderKind::Forge, "1.20.1", &[about, (locator, b"")]));
        assert!(runs(LoaderKind::Forge, "1.16.5", &[about, (shared, b"")]));
        assert!(runs(LoaderKind::NeoForge, "1.21.1", &[about, (newer, b"")]));
        assert!(runs(LoaderKind::NeoForge, "1.21.1", &[old, library]));
        assert!(runs(LoaderKind::Forge, "1.12.2", &[about, core]));
        // Forge has no core mods of this kind any more, and never read the
        // file of Fabric.
        assert!(!runs(LoaderKind::Forge, "1.20.1", &[about, core]));
        assert!(!runs(LoaderKind::Forge, "1.20.1", &[about, (newer, b"")]));
        assert!(!runs(LoaderKind::Forge, "1.20.1", &[about, old]));
        // It brings its mod in a jar, and names it when the game starts.
        let inner = zipped(&[("META-INF/mods.toml", b"[[mods]]\nmodId = \"real\"")]);
        let found = read_on(
            LoaderKind::Forge,
            "1.20.1",
            &[about, (locator, b""), ("a/b.jar", &inner)],
        );
        assert!(found.answers_to("real"));
    }

    #[test]
    fn what_a_server_alone_needs_does_not_count() {
        let server = json!({"id": "a", "environment": "server", "depends": {"b": "*"}}).to_string();
        let found = read_on(
            LoaderKind::Fabric,
            "1.21.1",
            &[("fabric.mod.json", server.as_bytes())],
        );
        assert_eq!((found.id.as_str(), needs(&found)), ("a", Vec::new()));
        let either = json!({"quilt_loader": {"id": "a", "depends": [
            "b", {"id": "c", "optional": true}, {"id": "d", "unless": "e"}, ["f", "g"]]}});
        let either = either.to_string();
        let found = read_on(
            LoaderKind::Quilt,
            "1.20.1",
            &[("quilt.mod.json", either.as_bytes())],
        );
        assert_eq!(needs(&found), ["b"]);
        let sides = r#"
            [[mods]]
            modId = "a"
            [[dependencies.a]]
            modId = "b"
            mandatory = true
            side = "SERVER"
            [[dependencies.a]]
            modId = "c"
            type = "optional"
            [[dependencies.a]]
            modId = "d"
        "#;
        let found = read_on(
            LoaderKind::Forge,
            "1.20.1",
            &[("META-INF/mods.toml", sides.as_bytes())],
        );
        assert_eq!(needs(&found), Vec::<&str>::new());
    }

    #[test]
    fn a_text_may_go_over_lines_where_toml_has_none() {
        let file = "[[mods]] # the \"first\nmodId = \"a\"\r\ndisplayName = \"A\\\"b\"\r\n\
            authors = \"One,\r\nTwo\"\r\nversion = '1\"'\ndescription = \"\"\"\nA \"b\"\nc\"\"\"\n";
        let found = read_on(
            LoaderKind::Forge,
            "1.20.1",
            &[("META-INF/mods.toml", file.as_bytes())],
        );
        assert_eq!((found.id.as_str(), found.name.as_str()), ("a", "A\"b"));
        assert_eq!(
            (found.authors, found.version.as_str()),
            (vec!["One".to_owned(), "Two".to_owned()], "1\"")
        );
        assert_eq!(found.about, "A \"b\"\nc");
    }
}
