//! What is installed in a game folder, as the mod sees it: the English a
//! translation has to be of, what the mods say in a language themselves, the
//! pages of their books, and the quests.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;
use serde_json::Value;

use super::pages;
use super::quests::Quests;
use crate::archive::{Archive, Overlay, read_path_over};
use crate::mcmeta;
use crate::parsers::{self, json};
use crate::progress::Inventory;
use crate::scanner::overrides;
use crate::script::has_letter_of;
use crate::text::has_same_words;

/// Each a resource pack itself: of the script mods, of PackMenu's title screen,
/// and of the classes in DawnCraft.
const PACKS: [&str; 4] = [
    "kubejs",
    "kubegroovy",
    "packmenu/resources",
    "config/dcclasses",
];
/// Where Open Loader, Paxi and Global Packs have the resource packs of a
/// modpack.
const LOADED_FROM: [&str; 4] = [
    "config/openloader/resources",
    "config/openloader/packs",
    "config/paxi/resourcepacks",
    "global_packs/required_resources",
];
/// Nearly all files of a modpack's resource pack are in these.
const WITHOUT_TEXTS: [&str; 4] = ["textures", "models", "blockstates", "sounds"];
const NESTED: [&str; 2] = ["META-INF/jars/", "META-INF/jarjar/"];
/// Folders in folders, further down than anyone puts a file.
const DEEPEST: usize = 12;

static MOD_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*modId\s*=\s*["']([a-z0-9_.-]+)["']"#).expect("the pattern compiles")
});

pub(super) type Lines = HashMap<String, HashMap<String, String>>;

/// What stands on both sides of a text in a file of lines. The game keeps it
/// and mods rely on it, but nobody translates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Blanks {
    before: String,
    after: String,
}

impl Blanks {
    pub(super) fn around(&self, line: &str) -> String {
        format!("{}{}{}", self.before, line.trim(), self.after)
    }
}

/// A game folder as it was when it was read.
#[derive(Debug, Default)]
pub struct Installed {
    pub(super) language: String,
    /// Every one there is a folder or a mod for.
    pub(super) namespaces: HashSet<String>,
    /// Lines by namespace and key, as a player gets them.
    pub(super) english: Lines,
    /// Those of `english` that had some.
    pub(super) blanks: HashMap<String, HashMap<String, Blanks>>,
    /// What is there in the player's language already.
    pub(super) own: Lines,
    /// Lines of the mods that a modpack says something else in, and for which
    /// `own` had only the old name.
    pub(super) renamed: HashMap<String, HashSet<String>>,
    /// Paths of the files of guide books in every language, from the
    /// namespace on.
    pub(super) pages: HashSet<String>,
    /// What is in those of `pages` that are in English and JSON.
    pub(super) originals: HashMap<String, String>,
    /// The same for the player's language.
    pub(super) translated: HashMap<String, String>,
    pub(super) quests: Quests,
    /// What is in resource packs that a mod has inside.
    inner: Option<Box<Installed>>,
}

/// A line of a language file, as a player gets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstalledLine<'i> {
    pub namespace: &'i str,
    pub key: &'i str,
    pub english: &'i str,
    /// What it says in the player's language without anybody's translation.
    pub own: Option<&'i str>,
}

impl Installed {
    /// Every line there is in English, in no order. One that is made of
    /// coloured parts is a line for each.
    pub fn lines(&self) -> impl Iterator<Item = InstalledLine<'_>> {
        self.english.iter().flat_map(move |(namespace, lines)| {
            let own = self.own.get(namespace);
            lines.iter().map(move |(key, english)| InstalledLine {
                namespace,
                key,
                english,
                own: own
                    .and_then(|own| own.get(key))
                    .filter(|own| *own != english && self.is_translated(own))
                    .map(String::as_str),
            })
        })
    }

    /// Reads the mods in `game`, with the jars inside them, and what a
    /// modpack lays over them. `overlay` has what loose files said before the
    /// app put a translation into them.
    pub fn read(
        game: &Path,
        overlay: Option<&Overlay>,
        minecraft_version: Option<&str>,
        language: &str,
    ) -> Self {
        let language = language.to_lowercase();
        let places = Places {
            game,
            overlay,
            language: &language,
            old: minecraft_version.filter(|version| mcmeta::reads_lang_files(version)),
        };
        let roots = places.roots();
        let found: Vec<Installed> = roots.par_iter().map(|root| places.read(root)).collect();
        let mut all = Installed::default();
        let mut inner = Vec::new();
        for (root, mut found) in roots.iter().zip(found) {
            inner.extend(found.inner.take());
            all.add(found, root.renames());
        }
        for inner in inner {
            all.add_under(*inner);
        }
        for book in places.files("patchouli_books") {
            if book.ends_with(".json") {
                // A page nobody can read is none.
                let path = format!("patchouli/{book}");
                let _ = all.add_page(&path, &language, || places.bytes(&book));
            }
        }
        all.quests = Quests::read(&places);
        all.language = language;
        all
    }

    /// Puts `over` over what is here. In what a modpack `renames`, another
    /// English is another name and not another version.
    fn add(&mut self, over: Installed, renames: bool) {
        self.namespaces.extend(over.namespaces);
        for (namespace, lines) in over.english {
            let here = self.english.entry(namespace.clone()).or_default();
            if let Some(own) = self.own.get_mut(&namespace).filter(|_| renames) {
                let renamed = self.renamed.entry(namespace.clone()).or_default();
                for (key, line) in &lines {
                    let before = here.get(key);
                    if before.is_some_and(|before| !has_same_words(before, line))
                        && own.remove(key).is_some()
                    {
                        renamed.insert(key.clone());
                    }
                }
            }
            if let Some(blanks) = self.blanks.get_mut(&namespace) {
                blanks.retain(|key, _| !lines.contains_key(key));
            }
            here.extend(lines);
        }
        for (namespace, blanks) in over.blanks {
            self.blanks.entry(namespace).or_default().extend(blanks);
        }
        for (namespace, lines) in over.own {
            if let Some(renamed) = self.renamed.get_mut(&namespace) {
                renamed.retain(|key| !lines.contains_key(key));
            }
            self.own.entry(namespace).or_default().extend(lines);
        }
        self.pages.extend(over.pages);
        self.originals.extend(over.originals);
        self.translated.extend(over.translated);
    }

    /// Puts under what is here the lines that only `under` has. Whether a pack
    /// inside of a mod is switched on is up to the player, but where a line has
    /// no other English nothing can be wrong with it.
    fn add_under(&mut self, mut under: Installed) {
        for (namespace, lines) in under.english {
            if namespace == GAME || !self.namespaces.contains(&namespace) {
                continue;
            }
            let mut said = under.own.remove(&namespace).unwrap_or_default();
            let own = self.own.entry(namespace.clone()).or_default();
            let here = self.english.entry(namespace).or_default();
            for (key, line) in lines {
                if let Entry::Vacant(place) = here.entry(key) {
                    own.extend(said.remove_entry(place.key()));
                    place.insert(line);
                }
            }
        }
    }

    fn add_page(
        &mut self,
        path: &str,
        language: &str,
        read: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        self.pages.insert(path.to_owned());
        if pages::is_english(path) {
            self.originals.insert(path.to_owned(), utf8(read()?));
        } else if path.ends_with(".json") && pages::original(path, language).is_some() {
            self.translated.insert(path.to_owned(), utf8(read()?));
        }
        Ok(())
    }
}

fn utf8(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

fn below(folder: &str, name: &str) -> String {
    match folder {
        "" => name.to_owned(),
        folder => format!("{folder}/{name}"),
    }
}

/// The names in a folder, in their order; none for one that is not there or
/// that nobody may read, nor of a link to nowhere.
fn children(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|entry| entry.path().exists())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names
}

/// The game's own namespace.
const GAME: &str = "minecraft";
/// Where Resource Loader has what others have in an `assets` folder, under
/// the mods and over them.
const RESOURCES: [&str; 2] = ["resources", "oresources"];

/// Something with `assets`. The paths go from the game folder on.
enum Root {
    /// A jar or a ZIP.
    Packed(String),
    /// The folder itself, which is `assets` or has another name for it.
    Assets(String),
}

impl Root {
    fn path(&self) -> &str {
        let (Root::Packed(path) | Root::Assets(path)) = self;
        path
    }

    fn renames(&self) -> bool {
        !self.path().starts_with("mods/") && self.path() != RESOURCES[0]
    }

    /// Whether it is a resource pack somebody has put on.
    fn is_chosen(&self) -> bool {
        self.path().starts_with(CHOSEN)
    }
}

const CHOSEN: &str = "resourcepacks/";

/// The places in a game folder that texts come from.
pub(super) struct Places<'g> {
    pub(super) game: &'g Path,
    overlay: Option<&'g Overlay>,
    language: &'g str,
    /// The version of the game when a language is still a file of lines, and
    /// a mod may be a ZIP.
    old: Option<&'g str>,
}

impl Places<'_> {
    fn is_folder(&self, path: &str) -> bool {
        self.game.join(path).is_dir()
    }

    pub(super) fn children(&self, folder: &str) -> Vec<String> {
        let names = children(&self.game.join(folder)).into_iter();
        names.map(|name| below(folder, &name)).collect()
    }

    /// All files in a folder and the folders in it, but for those the app has
    /// put there.
    pub(super) fn files(&self, folder: &str) -> Vec<String> {
        let mut found = Vec::new();
        self.collect(folder, 0, &mut found);
        found
    }

    fn collect(&self, folder: &str, depth: usize, found: &mut Vec<String>) {
        for child in self.children(folder) {
            if self.is_folder(&child) {
                if depth < DEEPEST {
                    self.collect(&child, depth + 1, found);
                }
            } else if !self.overlay.is_some_and(|overlay| overlay.absent(&child)) {
                found.push(child);
            }
        }
    }

    pub(super) fn bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        read_path_over(self.game, path, self.overlay)
    }

    /// Jars, ZIPs and folders with texts, the later over the earlier.
    fn roots(&self) -> Vec<Root> {
        let mut mods = self.children("mods");
        if let Some(version) = self.old {
            mods.extend(self.children(&format!("mods/{version}")));
        }
        let is_mod =
            |path: &String| path.ends_with(".jar") || self.old.is_some() && path.ends_with(".zip");
        let mods = mods.into_iter().filter(is_mod).map(Root::Packed);
        let pack = |path: String| {
            if self.is_folder(&path) {
                Some(Root::Assets(format!("{path}/assets")))
            } else {
                path.ends_with(".zip").then_some(Root::Packed(path))
            }
        };
        let given = PACKS.map(str::to_owned);
        let given = given.into_iter().filter(|path| self.is_folder(path));
        let loaded = LOADED_FROM.iter().flat_map(|folder| self.children(folder));
        let packs = given.chain(loaded).filter_map(pack);
        let old = RESOURCES.iter().filter(|_| self.old.is_some());
        let old = old.map(|folder| Root::Assets((*folder).to_owned()));
        // Those that are switched on in the game itself.
        let chosen = overrides::enabled_packs(self.game, self.overlay, &Inventory);
        let chosen = chosen.into_iter().flatten().map(|(path, _)| path);
        let chosen = chosen.filter(|path| path.starts_with(CHOSEN));
        let packs = mods.chain(packs).chain(old);
        packs.chain(chosen.filter_map(pack)).collect()
    }

    /// What cannot be read has nothing to translate.
    fn read(&self, root: &Root) -> Installed {
        let mut found = Installed::default();
        let _ = match root {
            Root::Packed(path) => Archive::open(&self.game.join(path))
                .and_then(|mut archive| self.read_archive(&mut archive, &mut found, false)),
            Root::Assets(folder) => self.texts(folder).into_iter().try_for_each(|path| {
                let below = &path[folder.len()..];
                self.take(&format!("assets{below}"), &mut found, || self.bytes(&path))
            }),
        };
        if root.is_chosen() {
            // Many bring textures for mods that are not here, or a copy of the
            // game's own file, which it knows better.
            found.english.remove(GAME);
            found.own.remove(GAME);
            let books = found.pages.iter().filter_map(|page| page.split('/').next());
            let lines = found.english.keys().chain(found.own.keys());
            found.namespaces = lines
                .map(String::as_str)
                .chain(books)
                .map(str::to_owned)
                .collect();
        }
        found
    }

    fn read_archive<R: io::Read + io::Seek>(
        &self,
        archive: &mut Archive<R>,
        found: &mut Installed,
        is_nested: bool,
    ) -> io::Result<()> {
        for member in archive.members() {
            if !member.name.ends_with(".jar") {
                let read = || archive.read_index(member.index);
                self.take(&member.name, found, read)?;
            } else if !is_nested && NESTED.iter().any(|folder| member.name.starts_with(folder)) {
                // Jars in the jar's jars are libraries.
                let mut inner = Archive::from_bytes(archive.read_index(member.index)?)?;
                self.read_archive(&mut inner, found, true)?;
            }
        }
        Ok(())
    }

    /// The files of an `assets` folder that may matter.
    fn texts(&self, assets: &str) -> Vec<String> {
        let folders = self.children(assets).into_iter();
        let folders = folders.flat_map(|namespace| self.children(&namespace));
        let mut found = Vec::new();
        for folder in folders {
            let name = folder.rsplit('/').next().unwrap_or_default().to_owned();
            if WITHOUT_TEXTS.contains(&name.as_str()) || !self.is_folder(&folder) {
                continue;
            }
            let mut files = self.files(&folder);
            let may_be_page = |path: &str| pages::may_be(&name, path, self.language);
            files.retain(|path| name == "lang" || may_be_page(path));
            found.append(&mut files);
        }
        found
    }

    fn take(
        &self,
        path: &str,
        found: &mut Installed,
        read: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        if let Some(at) = path
            .rfind("/assets/")
            .filter(|at| is_language(&path[*at..]))
        {
            let inner = found.inner.get_or_insert_default();
            return self.take(&path[at + 1..], inner, read);
        }
        if let Some(rest) = path.strip_prefix("assets/") {
            let mut parts = rest.splitn(3, '/');
            let (Some(namespace), Some(folder)) = (parts.next(), parts.next()) else {
                return Ok(());
            };
            if namespace.is_empty() {
                return Ok(());
            }
            found.namespaces.insert(namespace.to_owned());
            // A mod can have pages in a folder there, too.
            let file = parts.next().filter(|file| !file.contains('/'));
            match file.filter(|_| folder == "lang") {
                Some(file) => {
                    let file = file.to_lowercase();
                    let ending = self.old.map_or(".json", |_| ".lang");
                    let namespace = namespace.to_owned();
                    let into = match file.strip_suffix(ending) {
                        Some("en_us") => &mut found.english,
                        Some(language) if language == self.language => &mut found.own,
                        _ => return Ok(()),
                    };
                    let text = utf8(read()?);
                    let lines = into.entry(namespace.clone()).or_default();
                    let mut read = self.lines(&text);
                    if read.is_empty()
                        && self.old.is_none()
                        && file == format!("{}.json", self.language)
                    {
                        let whole = json::whole_lines(&text).into_iter();
                        read.extend(whole.filter(|(_, line)| has_letter_of(self.language, line)));
                    }
                    lines.extend(read);
                    if self.old.is_some() && file.starts_with("en_us") {
                        let blanks = found.blanks.entry(namespace).or_default();
                        blanks.extend(blanks_in(&text));
                    }
                }
                None if pages::may_be(folder, path, self.language) => {
                    found.add_page(rest, self.language, read)?;
                }
                None => {}
            }
        } else if let Some(rest) = path.strip_prefix("data/") {
            // Patchouli has its books there until 1.16, and until 1.19 it
            // takes them from there too.
            if rest.contains("/patchouli_books/") {
                found.add_page(rest, self.language, read)?;
            }
        } else if path == "fabric.mod.json" {
            let about = json::read_as_game(&utf8(read()?)).unwrap_or_default();
            let id = about.get("id").and_then(Value::as_str);
            found.namespaces.extend(id.map(str::to_owned));
        } else if path == "mcmod.info" {
            let about = json::read_as_game(&utf8(read()?)).unwrap_or_default();
            let list = about.get("modList").unwrap_or(&about);
            let ids = list.as_array().into_iter().flatten();
            let ids = ids.filter_map(|about| about.get("modid")?.as_str());
            found.namespaces.extend(ids.map(str::to_lowercase));
        } else if path == "META-INF/mods.toml" || path == "META-INF/neoforge.mods.toml" {
            let about = utf8(read()?);
            let id = MOD_ID.captures(&about).map(|found| found[1].to_owned());
            found.namespaces.extend(id);
        }
        Ok(())
    }

    fn lines(&self, text: &str) -> HashMap<String, String> {
        if self.old.is_some() {
            return parsers::lang::parse_text(text.trim_start_matches('\u{feff}'))
                .into_iter()
                .collect();
        }
        let mut found = HashMap::new();
        if let Ok(Value::Object(lines)) = json::read_as_game(text) {
            for (key, line) in lines {
                add_line(key, line, true, &mut found);
            }
        }
        found
    }
}

/// `/assets/<namespace>/lang/<file>`, with nothing more behind it.
fn is_language(path: &str) -> bool {
    let mut parts = path.split('/').skip(2);
    let [namespace, folder, file, more] = std::array::from_fn(|_| parts.next());
    let is_name = |part: Option<&str>| part.is_some_and(|part| !part.is_empty());
    is_name(namespace) && folder == Some("lang") && is_name(file) && more.is_none()
}

fn blanks_in(file: &str) -> impl Iterator<Item = (String, Blanks)> {
    let lines = file.split(['\n', '\r']);
    let lines = lines.filter(|line| !line.trim_start().starts_with('#'));
    lines.filter_map(|line| {
        let (key, written) = line.split_once('=')?;
        let text = written.trim();
        let at = written.find(text).filter(|_| !text.is_empty())?;
        let (before, after) = (&written[..at], &written[at + text.len()..]);
        let blanks = Blanks {
            before: before.to_owned(),
            after: after.to_owned(),
        };
        (text.len() < written.len()).then(|| (key.trim().to_owned(), blanks))
    })
}

/// A line may be a list of parts, each with a colour of its own, as owo-lib
/// and NeoForge read them. Every text in one counts as a line here, by the way
/// to it: `key[1].text`, `key[2]`. Other fields say how a part looks.
fn add_line(key: String, line: Value, is_text: bool, found: &mut HashMap<String, String>) {
    match line {
        Value::String(line) if is_text => {
            found.insert(key, line);
        }
        Value::Array(parts) => {
            for (at, part) in parts.into_iter().enumerate() {
                add_line(format!("{key}[{at}]"), part, true, found);
            }
        }
        Value::Object(fields) => {
            for (name, part) in fields {
                add_line(format!("{key}.{name}"), part, is_text_field(&name), found);
            }
        }
        _ => {}
    }
}

fn is_text_field(name: &str) -> bool {
    matches!(name, "text" | "fallback")
}

/// Whether `key` leads to a text in such a list.
pub(super) fn is_text_in_line(key: &str) -> bool {
    key.ends_with(']') || key.rsplit('.').next().is_some_and(is_text_field)
}
