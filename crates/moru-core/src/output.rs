//! Installable output for language files: the resource pack
//! (`pack.mcmeta`, `pack.png`, `assets/<ns>/lang/*` with fresh entries
//! only), override copies of loose lang files, and the zips. `moru.lock`,
//! when the source text is known, sits beside the trees, never inside one.
//!
//! Structured handlers edit only the translated slots of original game files.
//! Archived server functions and advancements ship in a separate installable datapack.

pub mod bilingual;
mod server_pack;
pub use server_pack::{
    ServerPackPreflight, preflight_server_pack, preflight_server_pack_controlled,
};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::Serialize;

use crate::archive;
use crate::cause::{at, cause};
use crate::handlers::{self, Handler};
use crate::jar::code_text;
use crate::language_folder::is_from_jar;
use crate::lines;
use crate::lock::{self, Lock, LockEntry, Modpack, Origin};
use crate::mangchi::Kind;
pub use crate::mcmeta::{
    self, DEFAULT_PACK_FORMAT, MINOR_VERSION_ERA_FORMAT, pack_format_for_minecraft_version,
    pack_metadata,
};
use crate::parsers::{self, Entries, Format, json::to_pretty};
use crate::scanner::{LanguageFilePair, ScanResult, overrides};
use crate::structured::datapack::{self, component::may_lead_into};
use crate::structured::{self, other};
pub use crate::structured::{RowRule, with_words_of};
use crate::text;
use crate::translated::localized;
pub use crate::translated::{FileOutput, RefusedRow, replace_locale_in_path};

pub const RESOURCEPACK_DIRNAME: &str = "resourcepack";
pub const OVERRIDES_DIRNAME: &str = "overrides";

/// Before a namespace whose own language files the game passes over
/// ([`OutputConfig::passed_over`]).
pub const OTHER_NAME: &str = "moru.";

/// The bundled anvil icon, shipped as `pack.png`.
pub const PACK_ICON: &[u8] = include_bytes!("../assets/pack.png");

/// Where one translated file goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    ResourcePack,
    Override,
    /// A jar's own `data/` tree: no channel can deliver it.
    SkipJarData,
    /// An override-type file inside an archive.
    SkipExtracted,
    /// Rows of a map, which only its translated copy takes.
    World,
    /// Names in a file with a player's own settings, and texts in a file whose
    /// format nobody here knows. The rows are for the game mod, and the file
    /// stays as it is.
    GameMod,
}

impl Route {
    pub fn as_str(self) -> &'static str {
        match self {
            Route::ResourcePack => "resource_pack",
            Route::Override => "override",
            Route::SkipJarData => "skip_jar_data",
            Route::SkipExtracted => "skip_extracted",
            Route::World => "world",
            Route::GameMod => "game_mod",
        }
    }
}

/// Whether the translation of the file goes into a data pack that every world
/// needs a copy of, for a game without a loader for those.
pub fn goes_into_worlds(source_path: &str) -> bool {
    server_pack::location(source_path).is_some()
}

const OVERRIDE_MARKERS: [&str; 6] = [
    "kubejs/",
    "kubegroovy/",
    "config/",
    "scripts/",
    "/ftbquests/",
    "patchouli_books/",
];

/// Where a scanned file's translation is delivered. Loose files in folders
/// the game reads directly become overrides; everything else, including
/// lang files inside jars and zipped packs, goes into the resource pack.
pub fn route_for(source_path: &str) -> Route {
    if crate::world::is_rows(source_path) {
        return Route::World;
    }
    let norm = source_path.replace('\\', "/").to_lowercase();
    let in_archive = norm.contains(archive::MEMBER_SEPARATOR);
    if in_archive && handlers::is_picture(&norm) {
        return Route::ResourcePack;
    }
    // Nobody writes into a file whose format nobody knows.
    if !handlers::is_picture(&norm) && handlers::handler_for(source_path).is_none() {
        return Route::GameMod;
    }
    if in_archive
        && crate::scanner::overrides::is_config_pack_lang_member(&norm)
        && handlers::handler_for(source_path) == Some(Handler::Language)
    {
        return Route::ResourcePack;
    }
    if crate::structured::menu::pack_relative(&norm).is_some() {
        return Route::ResourcePack;
    }
    // A page's folder may be named like one the override markers match.
    if in_archive && crate::structured::guide::accepts(&norm) {
        return Route::ResourcePack;
    }
    if crate::structured::datapack::has_settings(&norm) {
        return Route::GameMod;
    }
    if crate::structured::datapack::accepts(&norm) {
        return if !in_archive || server_pack::location(&norm).is_some() {
            Route::Override
        } else {
            Route::SkipExtracted
        };
    }
    if in_archive && norm.contains("/data/") {
        return Route::SkipJarData;
    }
    // A mod in an archive may be called what such a folder is, like
    // `assets/kubejs/lang` or `assets/fzzy_config/lang`.
    let place = match overrides::asset_language(&norm) {
        Some((mount, ..)) if in_archive => mount,
        _ => &norm,
    };
    if OVERRIDE_MARKERS.iter().any(|marker| place.contains(marker)) {
        if !in_archive {
            return Route::Override;
        }
        if norm.contains("patchouli_books/") && norm.contains("/assets/") {
            return Route::ResourcePack;
        }
        return Route::SkipExtracted;
    }
    Route::ResourcePack
}

/// Whether a translation brings every line of the file along as soon as it has
/// one of them. Of a language table in a resource pack only the new ones go.
pub fn goes_whole(source_path: &str) -> bool {
    match route_for(source_path) {
        Route::Override => true,
        Route::ResourcePack => handlers::handler_for(source_path) != Some(Handler::Language),
        _ => false,
    }
}

/// The files of a scan by whether their translation can get into the game.
#[derive(Debug, Default)]
pub struct Installable<'s> {
    pub pairs: Vec<&'s LanguageFilePair>,
    /// Those of the refused that the game or a mod reads all the same, and
    /// that [Mangchi](crate::mangchi) can show.
    pub only_mod: Vec<&'s LanguageFilePair>,
    /// Files that cannot be read, and those the game has no place for beside
    /// the pack's own.
    pub refused: Vec<String>,
}

/// [`route_for`] a file with the rows `source`. A page takes its translation
/// though nobody knows its format.
pub(crate) fn route_of(path: &str, source: &Entries) -> Route {
    match route_for(path) {
        Route::GameMod if other::is_page(path, source) => Route::Override,
        route => route,
    }
}

/// Whether any of the rows goes into their file. Some are for the game mod
/// alone.
fn changes(path: &str, rows: &Entries) -> bool {
    rows.keys().any(|key| !datapack::is_of_goal(path, key))
}

/// Which files of `scan` can be translated, of those the game reads. `None`
/// when interrupted.
pub fn installable<'s>(
    scan: &'s ScanResult,
    minecraft_version: Option<&str>,
    interrupted: &impl Fn() -> bool,
) -> Option<Installable<'s>> {
    let replaced = server_pack::replaced(&scan.translation_files);
    // Use the raw inventory: an otherwise empty member or one hidden by
    // pairing still owns its server ID and can make an overlay ambiguous.
    let mut interrupted_inventory = false;
    let server = preflight_server_pack_controlled(
        Path::new(&scan.modpack_path),
        minecraft_version,
        scan.translation_files
            .iter()
            .take_while(|_| {
                interrupted_inventory = interrupted();
                !interrupted_inventory
            })
            .filter(|file| file.handler == Handler::Datapack)
            .filter(|file| !replaced.contains(file.input_path.as_str()))
            .map(|file| {
                let path = file.input_path.as_str();
                let entries = file.entries.as_ref();
                (path, entries.is_some_and(|entries| changes(path, entries)))
            }),
        interrupted,
    )?;
    if interrupted_inventory || interrupted() {
        return None;
    }
    let unread = unread_languages(scan, minecraft_version);
    let mut found = Installable {
        pairs: Vec::with_capacity(scan.total_source_files),
        only_mod: Vec::new(),
        refused: server.blocked_paths().map(str::to_owned).collect(),
    };
    let is_unread =
        |path: &str| scan.is_off(path) || replaced.contains(path) || unread.contains(path);
    for pair in scan.all_translation_pairs() {
        if interrupted() {
            return None;
        }
        let file = scan.source_file(pair);
        let path = file.input_path.as_str();
        if is_unread(path) {
            continue;
        }
        let is_blocked = server.blocks(path);
        let route = match &file.entries {
            Some(entries) => route_of(path, entries),
            None => route_for(path),
        };
        // Names beside a player's settings are in a file of the pack.
        let is_unknown = route == Route::GameMod && file.handler == Handler::Other;
        let is_out = is_unknown
            || matches!(route, Route::SkipJarData | Route::SkipExtracted)
            || file
                .entries
                .as_ref()
                .is_some_and(|entries| !entries.is_empty() && !changes(path, entries));
        match &file.entries {
            Some(_) if !is_out && !is_blocked => {
                found.pairs.push(pair);
                continue;
            }
            Some(entries) if entries.is_empty() => continue,
            // What is extracted from a jar, and what it has for other versions
            // of the game, is not read from there.
            Some(_) if route != Route::SkipExtracted && Kind::of_file(path).is_some() => {
                found.only_mod.push(pair);
            }
            _ => {}
        }
        if !is_blocked {
            found.refused.push(path.to_owned());
        }
    }
    (!interrupted()).then_some(found)
}

/// Language files in the form of before 1.13 beside those of today, or the
/// other way round. Mods leave them in when they go on to another version, and
/// the game reads only its own.
fn unread_languages<'s>(scan: &'s ScanResult, minecraft_version: Option<&str>) -> HashSet<&'s str> {
    let Some(version) = minecraft_version else {
        return HashSet::new();
    };
    let (read, unread) = if mcmeta::reads_lang_files(version) {
        (".lang", ".json")
    } else {
        (".json", ".lang")
    };
    let languages = scan
        .all_translation_pairs()
        .map(|pair| scan.source_file(pair))
        .filter(|file| file.handler == Handler::Language)
        .map(|file| file.input_path.as_str());
    let (there, mut others): (Vec<&str>, Vec<&str>) =
        languages.partition(|path| handlers::suffix(path) == read);
    let name = |path: &str| path[..path.len() - read.len()].to_lowercase();
    let there: HashSet<String> = there.into_iter().map(name).collect();
    others.retain(|path| handlers::suffix(path) == unread && there.contains(&name(path)));
    others.into_iter().collect()
}

/// The archive's file name for a member path (`mods/m.jar!/…` → `m.jar`),
/// empty for a loose file.
pub fn jar_name_for(source_path: &str) -> String {
    archive::split_member(source_path)
        .map(|(archive, _)| handlers::file_name(&archive.replace('\\', "/")).to_owned())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputConfig {
    pub modpack_root: String,
    pub output_dir: String,
    pub source_locale: String,
    pub target_locale: String,
    pub pack_format: u32,
    pub minecraft_version: Option<String>,
    /// `None` for [`mcmeta::default_description`] in the target language.
    pub description: Option<String>,
    /// The release being translated, recorded in `moru.lock`; its version
    /// also goes into the default description.
    pub modpack: Option<Modpack>,
    pub glossary: Option<String>,
    /// The model behind entries without an origin of their own.
    pub model: Option<String>,
    /// Loose files read as they were before the app put a translation into
    /// the instance.
    pub overlay: Option<std::sync::Arc<archive::Overlay>>,
    /// Pictures with their words translated, by their paths in a scan. Their
    /// rows only go into the lock.
    pub pictures: Vec<(String, Vec<u8>)>,
    /// Files for the top of the resource pack, where the game passes them by.
    pub at_top: Vec<(&'static str, Vec<u8>)>,
    /// Namespaces the game takes no lines of the target language from
    /// ([`ScanResult::passed_over`](crate::scanner::ScanResult::passed_over)).
    pub passed_over: BTreeSet<String>,
}

fn join(base: &str, rel: &str) -> String {
    Path::new(base).join(rel).to_string_lossy().into_owned()
}

impl OutputConfig {
    pub fn new(modpack_root: &str, output_dir: &str) -> Self {
        OutputConfig {
            modpack_root: modpack_root.to_owned(),
            output_dir: output_dir.to_owned(),
            source_locale: "en_us".to_owned(),
            target_locale: "ko_kr".to_owned(),
            pack_format: DEFAULT_PACK_FORMAT,
            minecraft_version: None,
            description: None,
            modpack: None,
            glossary: None,
            model: None,
            overlay: None,
            pictures: Vec::new(),
            at_top: Vec::new(),
            passed_over: BTreeSet::new(),
        }
    }

    pub fn description(&self) -> String {
        self.description.clone().unwrap_or_else(|| {
            let version = self.modpack.as_ref().and_then(|m| m.version.as_deref());
            mcmeta::default_description(&self.target_locale, version)
        })
    }

    pub fn resourcepack_dir(&self) -> String {
        join(&self.output_dir, RESOURCEPACK_DIRNAME)
    }

    pub fn overrides_dir(&self) -> String {
        join(&self.output_dir, OVERRIDES_DIRNAME)
    }

    /// The source file's text, read from the modpack or the archive it
    /// sits in.
    fn source_text(&self, source_path: &str) -> io::Result<String> {
        archive::read_path_over(
            Path::new(&self.modpack_root),
            source_path,
            self.overlay.as_deref(),
        )
        .map(|bytes| text::decode(&bytes))
    }
}

/// A translated file no channel can deliver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarDataLoss {
    pub source_path: String,
    pub r#mod: String,
    pub entry_count: usize,
}

/// A source file the output goes without; its rows keep their source text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub source_path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GenerationResult {
    pub resourcepack_files: Vec<String>,
    pub override_files: Vec<String>,
    pub pack_mcmeta: Option<String>,
    pub pack_icon: Option<String>,
    pub skipped_existing: usize,
    pub jar_data_losses: Vec<JarDataLoss>,
    /// Files that could not be read or written.
    pub left_out: Vec<LeftOut>,
    pub refused: Vec<RefusedRow>,
    /// What this export translated, whenever some file came with its
    /// source text: the app keeps it with the job and sends it to moru.gg.
    pub lock: Option<Lock>,
    /// Where the lock was written: `moru.lock` in the output folder, beside
    /// `resourcepack/` and `overrides/`, so no archive of either carries it.
    pub lock_path: Option<String>,
    /// Translated keys left out of the lock for want of their source text.
    pub lock_skipped: usize,
}

/// Write the resource pack and overrides for `files`, and `moru.lock`
/// beside them. One bad file never stops the others: what could not be
/// delivered is listed in [`GenerationResult::refused`] and
/// [`GenerationResult::left_out`]. Only an output folder that can't be used
/// is an error.
pub fn generate(config: &OutputConfig, files: &[FileOutput]) -> io::Result<GenerationResult> {
    let mut result = generate_trees(config, files)?;
    let source = |file: &FileOutput| {
        let read = archive::read_path_over(
            Path::new(&config.modpack_root),
            &file.source_path,
            config.overlay.as_deref(),
        );
        read.or_else(|error| {
            // The texts in a mod's code make a file where the mod has none.
            let is_code = file.full.keys().all(|key| code_text::is_key(key));
            is_code.then(Vec::new).ok_or(error)
        })
    };
    result.lock = build_lock(config, files, &mut result, source);
    let path = join(&config.output_dir, lock::FILE_NAME);
    match &result.lock {
        Some(lock) => {
            write_file(&path, lock.to_string()).map_err(|error| at(&path, error))?;
            result.lock_path = Some(path);
        }
        // The trees were just replaced; an earlier export's lock would
        // describe what is no longer there.
        None => {
            if let Err(error) = fs::remove_file(&path)
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(at(path, error));
            }
        }
    }
    Ok(result)
}

/// The installable trees alone. The bilingual sibling is rendered with
/// this, so its parenthetical translations never reach a lock.
pub fn generate_trees(config: &OutputConfig, files: &[FileOutput]) -> io::Result<GenerationResult> {
    let server = preflight_server_pack(
        Path::new(&config.modpack_root),
        config.minecraft_version.as_deref(),
        files.iter().map(|file| {
            let path = file.source_path.as_str();
            (path, changes(path, &file.fresh))
        }),
    );
    let mut result = GenerationResult::default();
    for tree in [config.resourcepack_dir(), config.overrides_dir()] {
        if Path::new(&tree).exists() {
            fs::remove_dir_all(&tree).map_err(|error| at(tree, error))?;
        }
    }

    let mut buckets = LangFiles::new();
    for file in files {
        if handlers::is_picture(&file.source_path) {
            continue;
        }
        let route = match route_of(&file.source_path, &file.source) {
            Route::ResourcePack if file.source.keys().any(|key| is_from_jar(key)) => Route::GameMod,
            route => route,
        };
        match route {
            Route::SkipJarData => {
                if !file.fresh.is_empty() {
                    result.jar_data_losses.push(JarDataLoss {
                        source_path: file.source_path.clone(),
                        r#mod: jar_name_for(&file.source_path),
                        entry_count: file.fresh.len(),
                    });
                }
                continue;
            }
            Route::SkipExtracted | Route::World | Route::GameMod => continue,
            Route::ResourcePack | Route::Override => {}
        }
        if file.fresh.is_empty() {
            result.skipped_existing += 1;
            continue;
        }
        if !changes(&file.source_path, &file.fresh) {
            continue;
        }
        let structured = structured::writer(&file.source_path, &file.source);
        let written = if let Some(reason) = server.reason(&file.source_path) {
            Err(reason)
        } else if let Some(handler) = structured {
            write_structured(config, file, handler, route, &mut result)
        } else if route == Route::Override {
            write_override(config, file).map(|path| result.override_files.extend(path))
        } else {
            let (sources, rows) = buckets.entry(lang_output_path(config, file)).or_default();
            sources.push(file);
            rows.extend(file.fresh.iter().map(|(k, v)| (k.clone(), v.clone())));
            Ok(())
        };
        if let Err(reason) = written {
            result.leave_out(&file.source_path, reason);
        }
    }
    let overrides = PathBuf::from(config.overrides_dir());
    let datapack = overrides.join(server_pack::DIR);
    if let Some(metadata) = server.metadata(&config.target_locale)
        && result
            .override_files
            .iter()
            .any(|path| Path::new(path).starts_with(&datapack))
    {
        let install = overrides.join(server_pack::ROOT).join("INSTALL.txt");
        write_file(datapack.join("pack.mcmeta"), metadata)
            .and_then(|()| write_file(install, server_pack::INSTALL))
            .map_err(|error| at(server_pack::DIR, error))?;
    }
    if !(buckets.is_empty() && result.override_files.is_empty()) {
        buckets.extend(under_other_names(config, files));
    }
    for (output, (sources, data)) in buckets {
        match write_lang_file(config, &output, &sources, &data) {
            Ok(()) => result.resourcepack_files.push(output),
            Err(reason) => {
                for source in sources {
                    result.leave_out(&source.source_path, reason.clone());
                }
            }
        }
    }
    for (source_path, png) in &config.pictures {
        let id = file_id(config, source_path, "");
        let path = id.map(|id| join(&config.output_dir, &id));
        let written = path.ok_or("no resource pack or override can carry this file".to_owned());
        let written = written.and_then(|path| {
            write_file(&path, png).map_err(|error| cause(&error))?;
            Ok(path)
        });
        match written {
            Ok(path) if route_for(source_path) == Route::Override => {
                result.override_files.push(path);
            }
            Ok(path) => result.resourcepack_files.push(path),
            Err(reason) => result.leave_out(source_path, reason),
        }
    }
    for (name, contents) in &config.at_top {
        let path = join(&config.resourcepack_dir(), name);
        write_file(&path, contents).map_err(|error| at(&path, error))?;
        result.resourcepack_files.push(path);
    }
    if !result.resourcepack_files.is_empty() {
        let icon = join(&config.resourcepack_dir(), "pack.png");
        result.pack_mcmeta =
            Some(write_pack_mcmeta(config).map_err(|error| at("pack.mcmeta", error))?);
        write_file(&icon, PACK_ICON).map_err(|error| at("pack.png", error))?;
        result.pack_icon = Some(icon);
    }
    Ok(result)
}

/// Language files by where they go, each with what it is made of.
type LangFiles<'f> = IndexMap<String, (Vec<&'f FileOutput>, Entries)>;

/// All lines of the namespaces that the game passes over, under a name of ours.
/// It finds a line by its key, whoever's file that is in.
fn under_other_names<'f>(config: &OutputConfig, files: &'f [FileOutput]) -> LangFiles<'f> {
    let mut found = LangFiles::new();
    for file in files {
        let Some((_, namespace, _, "json")) = overrides::asset_language(&file.source_path) else {
            continue;
        };
        if !config.passed_over.contains(namespace) {
            continue;
        }
        let name = format!(
            "assets/{OTHER_NAME}{namespace}/lang/{}.json",
            config.target_locale
        );
        let output = join(&config.resourcepack_dir(), &name);
        let (sources, lines): &mut (Vec<_>, Entries) = found.entry(output).or_default();
        sources.push(file);
        lines.extend(file.full.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    found
}

impl GenerationResult {
    fn leave_out(&mut self, source_path: &str, reason: String) {
        // Some readers name the file first; it is already named here.
        let reason = reason
            .strip_prefix(source_path)
            .and_then(|rest| rest.strip_prefix(": "))
            .map(str::to_owned)
            .unwrap_or(reason);
        self.left_out.push(LeftOut {
            source_path: source_path.to_owned(),
            reason,
        });
    }
}

/// Writes the file, creating its folders.
fn write_file(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(parent) = path.as_ref().parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)
}

/// One structured file at its place in the pack or the overrides. A file
/// whose every translation was refused is not written: it would only cover
/// the game's own copy with the source text.
fn write_structured(
    config: &OutputConfig,
    file: &FileOutput,
    handler: Handler,
    route: Route,
    result: &mut GenerationResult,
) -> Result<(), String> {
    let path = if route == Route::Override {
        override_output_path(config, file)
    } else {
        let rel = asset_relative(config, &file.source_path)
            .ok_or("no resource pack or override can carry this file")?;
        join(&config.resourcepack_dir(), &format!("assets/{rel}"))
    };
    let original = archive::read_path_over(
        Path::new(&config.modpack_root),
        &file.source_path,
        config.overlay.as_deref(),
    )
    .map_err(|error| cause(&error))?;
    let written = structured::apply(
        handler,
        &file.source_path,
        &original,
        &file.full,
        &file.source,
    )?;
    if written.taken != 0 || written.refused.is_empty() {
        write_file(&path, written.contents).map_err(|error| cause(&error))?;
        if route == Route::Override {
            result.override_files.push(path);
        } else {
            result.resourcepack_files.push(path);
        }
    }
    result.refused.extend(
        written
            .refused
            .into_iter()
            .map(|(key, reasons)| RefusedRow {
                source_path: file.source_path.clone(),
                key,
                reasons,
            }),
    );
    Ok(())
}

/// The name `moru.lock` gives a translated file: where it lands in the
/// export, `resourcepack/<path in the pack>` or `overrides/<path in the
/// modpack>`. A map's rows are named by their list, since they land all over
/// its copy, and what only the game mod shows of a jar is `mod/<path in it>`.
/// `None` for files no channel delivers.
pub fn file_id(config: &OutputConfig, source_path: &str, namespace: &str) -> Option<String> {
    let id = match route_for(source_path) {
        Route::ResourcePack
            if handlers::is_picture(source_path)
                || handlers::handler_for(source_path).is_some_and(|h| h != Handler::Language) =>
        {
            format!(
                "{RESOURCEPACK_DIRNAME}/assets/{}",
                asset_relative(config, source_path)?
            )
        }
        Route::ResourcePack => format!(
            "{RESOURCEPACK_DIRNAME}/{}",
            lang_pack_path(config, source_path, namespace)
        ),
        // The jar has another name with every version of the mod.
        Route::GameMod if let Some((_, member)) = archive::split_member(source_path) => {
            format!("mod/{member}")
        }
        Route::Override | Route::GameMod => format!(
            "{OVERRIDES_DIRNAME}/{}",
            override_pack_path(config, source_path)
        ),
        Route::World => format!("map/{source_path}"),
        Route::SkipJarData | Route::SkipExtracted => return None,
    };
    Some(id.replace('\\', "/"))
}

/// What `files` translated, as `moru.lock` records it, for whoever has no pack
/// to read them in any more: a line goes by its own text, and no file by all of
/// it.
pub fn record(config: &OutputConfig, files: &[FileOutput]) -> Option<Lock> {
    let mut result = GenerationResult {
        refused: refused(files),
        ..GenerationResult::default()
    };
    build_lock(config, files, &mut result, |_| Ok(Vec::new()))
}

/// What `files` translated, as `moru.lock` records it; `None` when no file
/// came with its source text. It never claims a line the output went
/// without. `source` reads a file as the pack ships it.
fn build_lock(
    config: &OutputConfig,
    files: &[FileOutput],
    result: &mut GenerationResult,
    source: impl Fn(&FileOutput) -> io::Result<Vec<u8>>,
) -> Option<Lock> {
    if files.iter().all(|file| file.source.is_empty()) {
        return None;
    }
    let mut lock = Lock::new(&config.source_locale, &config.target_locale);
    lock.modpack.clone_from(&config.modpack);
    lock.glossary.clone_from(&config.glossary);
    let left_out: HashSet<&str> = result
        .left_out
        .iter()
        .map(|file| file.source_path.as_str())
        .collect();
    let refused: HashSet<(&str, &str)> = result
        .refused
        .iter()
        .map(|row| (row.source_path.as_str(), row.key.as_str()))
        .collect();
    let skipped = &mut result.lock_skipped;
    for file in files {
        if left_out.contains(file.source_path.as_str()) {
            continue;
        }
        let Some(id) = file_id(config, &file.source_path, &file.namespace) else {
            continue;
        };
        let mut entries = Vec::with_capacity(file.full.len());
        let texts = whole_texts(file, |key| {
            refused.contains(&(file.source_path.as_str(), key))
        });
        let model = config.model.as_deref();
        for (key, translation) in &file.full {
            if refused.contains(&(file.source_path.as_str(), key.as_str())) {
                continue;
            }
            if let Some(line) = texts.get(key.as_str()) {
                if let LineOf::Whole(text) = line {
                    entries.push((key.clone(), text.entry(model)));
                }
                continue;
            }
            let Some(source) = file.source.get(key) else {
                *skipped += 1;
                continue;
            };
            let (origin, model) = file
                .origins
                .get(key)
                .map_or((Origin::Model, None), |(origin, model)| {
                    (*origin, model.as_deref())
                });
            let model = model.or(config.model.as_deref());
            entries.push((
                key.clone(),
                LockEntry::new(source, translation, origin, model),
            ));
        }
        if entries.is_empty() {
            continue;
        }
        // Two sources can end in one output file (the same lang path in two
        // jars). Each line has a hash of its own text to go by.
        if let Some(recorded) = lock.entries_mut(&id) {
            for (key, entry) in entries {
                recorded.entry(key).or_insert(entry);
            }
            continue;
        }
        match source(file) {
            Ok(bytes) => lock.insert_file(id, &bytes, entries),
            // The translation is in the pack; only its record is missing.
            Err(_) => *skipped += entries.len(),
        }
    }
    Some(lock)
}

/// The rows of `files` their writers would refuse, for whoever does not write
/// the files.
pub fn refused(files: &[FileOutput]) -> Vec<RefusedRow> {
    let refused = files.iter().flat_map(|file| {
        let handler = structured::writer(&file.source_path, &file.source);
        let refused = handler.map(|handler| {
            structured::refused(handler, &file.source_path, &file.full, &file.source)
        });
        let row = |(key, reasons)| RefusedRow {
            source_path: file.source_path.clone(),
            key,
            reasons,
        };
        refused.unwrap_or_default().into_iter().map(row)
    });
    refused.collect()
}

/// A text of several lines ([`lines::texts`]) as the lock has it.
pub(crate) struct WholeText<'f> {
    pub(crate) source: String,
    pub(crate) translation: String,
    /// Whoever of its lines' makers counts for most.
    origin: &'f (Origin, Option<String>),
}

impl WholeText<'_> {
    fn entry(&self, model: Option<&str>) -> LockEntry {
        let (origin, own) = self.origin;
        let model = own.as_deref().or(model);
        LockEntry::new(&self.source, &*self.translation, *origin, model)
    }
}

/// What a line of a text of several rows has to say.
pub(crate) enum LineOf<'f> {
    /// It is the first, and has all of it.
    Whole(WholeText<'f>),
    /// The first has it.
    Rest,
    /// Not all lines were written, so together they are none.
    Torn,
}

/// The lines of the texts of `file` that are several rows, by their keys.
pub(crate) fn whole_texts<'f>(
    file: &'f FileOutput,
    refused: impl Fn(&str) -> bool,
) -> HashMap<&'f str, LineOf<'f>> {
    const MODEL: &(Origin, Option<String>) = &(Origin::Model, None);
    let mut texts = HashMap::new();
    let rows = file
        .source
        .iter()
        .map(|(key, text)| (key.as_str(), text.as_str()));
    for text in lines::texts(&file.source_path, rows) {
        let rows: Vec<(&str, &str)> = text
            .into_iter()
            .filter_map(|line| file.source.get_index(line))
            .map(|(key, source)| (key.as_str(), source.as_str()))
            .collect();
        let translated: Vec<&str> = rows
            .iter()
            .filter(|(key, _)| !refused(key))
            .filter_map(|(key, _)| file.full.get(*key).map(String::as_str))
            .collect();
        let mut keys = rows.iter().map(|row| row.0);
        if translated.len() < rows.len() {
            texts.extend(keys.map(|key| (key, LineOf::Torn)));
            continue;
        }
        let whole = LineOf::Whole(WholeText {
            source: lines::joined(rows.iter().map(|row| row.1)),
            translation: lines::joined(translated),
            origin: rows
                .iter()
                .filter_map(|(key, _)| file.origins.get(*key))
                .max_by_key(|(origin, _)| *origin)
                .unwrap_or(MODEL),
        });
        texts.extend(keys.next().map(|first| (first, whole)));
        texts.extend(keys.map(|key| (key, LineOf::Rest)));
    }
    texts
}

/// Some handler reads this extension, but no lang parser does.
fn parser_exists(path: &str) -> bool {
    parsers::SUPPORTED_EXTENSIONS.contains(&handlers::suffix(path).as_str())
}

/// The extension as written, dot included.
fn suffix_as_written(path: &str) -> &str {
    let name = handlers::file_name(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => &name[dot..],
        _ => "",
    }
}

/// The path below `/assets/` or `/resources/`, locale swapped. A
/// modpack-relative path counts as rooted, so `assets/…` at the top
/// matches too. A guide page moves into its language folder instead.
pub(crate) fn asset_relative(config: &OutputConfig, source_path: &str) -> Option<String> {
    if let Some(rel) = crate::structured::menu::pack_relative(source_path) {
        return Some(rel.to_owned());
    }
    let guide =
        crate::structured::guide::target_path(source_path, &config.target_locale.to_lowercase());
    let source = guide.as_deref().unwrap_or(source_path).replace('\\', "/");
    let rel = below_assets(&source)?;
    // Whatever shows a picture asks for it by its name.
    if guide.is_some() || handlers::is_picture(rel) {
        return Some(rel.to_owned());
    }
    Some(replace_locale_in_path(
        rel,
        &config.source_locale,
        &config.target_locale,
        config.pack_format < 3,
    ))
}

/// What of a path stands below the first folder that is one of assets, with
/// the namespace first.
pub(crate) fn below_assets(path: &str) -> Option<&str> {
    ["assets/", "resources/"].iter().find_map(|folder| {
        let mut starts = (0..path.len()).filter(|&at| at == 0 || path.as_bytes()[at - 1] == b'/');
        let is_folder = |at: &usize| {
            let name = path.as_bytes().get(*at..at + folder.len());
            name.is_some_and(|name| name.eq_ignore_ascii_case(folder.as_bytes()))
        };
        let at = starts.find(is_folder)?;
        Some(&path[at + folder.len()..])
    })
}

/// The lang file's path inside the resource pack.
fn lang_pack_path(config: &OutputConfig, source_path: &str, namespace: &str) -> String {
    if let Some(rel) = asset_relative(config, source_path) {
        return format!("assets/{rel}");
    }
    let namespace = if namespace.is_empty() {
        "minecraft"
    } else {
        namespace
    };
    let suffix = match suffix_as_written(source_path) {
        "" => ".json",
        suffix => suffix,
    };
    format!("assets/{namespace}/lang/{}{suffix}", config.target_locale)
}

fn lang_output_path(config: &OutputConfig, file: &FileOutput) -> String {
    join(
        &config.resourcepack_dir(),
        &lang_pack_path(config, &file.source_path, &file.namespace),
    )
}

/// `.lang` through its parser (sorted, the source's escape directive
/// kept), everything else as a flat sorted JSON object.
fn write_lang_file(
    config: &OutputConfig,
    output: &str,
    sources: &[&FileOutput],
    data: &Entries,
) -> Result<(), String> {
    let payload = if handlers::suffix(output) == ".lang" {
        let original = config.source_text(&sources[0].source_path);
        Format::Lang.dump_text(&original.unwrap_or_default(), data)
    } else {
        let mut lines = parsers::json::object_of(data);
        for file in sources {
            // Most files have none, and reading them all again takes long.
            if file.fresh.keys().any(|key| may_lead_into(key))
                && let Ok(source) = config.source_text(&file.source_path)
            {
                parsers::json::join_components(&source, &file.full, &mut lines);
            }
        }
        lines.sort_keys();
        to_pretty(&serde_json::Value::Object(lines), 2)
    };
    write_file(output, payload).map_err(|error| cause(&error))
}

fn write_pack_mcmeta(config: &OutputConfig) -> io::Result<String> {
    let path = join(&config.resourcepack_dir(), "pack.mcmeta");
    fs::create_dir_all(config.resourcepack_dir())?;
    fs::write(
        &path,
        pack_metadata(config.pack_format, &config.description()),
    )?;
    Ok(path)
}

/// The source's path below the modpack root: a scan path as it is, an
/// absolute path made relative (its file name when it lies elsewhere).
fn modpack_relative(config: &OutputConfig, source_path: &str) -> String {
    let source = Path::new(source_path);
    if source.is_relative() {
        return source_path.replace('\\', "/");
    }
    let resolve = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let root: PathBuf = resolve(Path::new(&config.modpack_root));
    match resolve(source).strip_prefix(&root) {
        Ok(rel) => rel.to_string_lossy().into_owned(),
        Err(_) => handlers::file_name(source_path).to_owned(),
    }
}

/// The override's path below the modpack root, locale swapped.
fn override_pack_path(config: &OutputConfig, source_path: &str) -> String {
    if let Some((_, member)) = server_pack::location(source_path) {
        return format!("{}/data/{member}", server_pack::DIR);
    }
    if crate::structured::datapack::accepts(source_path)
        || crate::structured::menu::accepts(source_path)
        || handlers::is_picture(source_path)
    {
        return modpack_relative(config, source_path);
    }
    let relative = modpack_relative(config, source_path);
    if let Some(path) =
        crate::structured::guide::target_path(&relative, &config.target_locale.to_lowercase())
    {
        return path;
    }
    replace_locale_in_path(
        &relative,
        &config.source_locale,
        &config.target_locale,
        true,
    )
}

fn override_output_path(config: &OutputConfig, file: &FileOutput) -> String {
    join(
        &config.overrides_dir(),
        &override_pack_path(config, &file.source_path),
    )
}

/// The full merged file at its modpack-relative path, through the lang
/// parser its name selects. The folder is created even when no parser takes
/// the file.
fn write_override(config: &OutputConfig, file: &FileOutput) -> Result<Option<String>, String> {
    let relative = override_pack_path(config, &file.source_path);
    let output = join(&config.overrides_dir(), &relative);
    let Some(format) = Format::for_path(&output) else {
        if parser_exists(&output) {
            return Err("this file type has no writer yet".to_owned());
        }
        return Path::new(&output)
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .map(|()| None)
            .map_err(|error| cause(&error));
    };
    let read = |path: &str| config.source_text(path);
    let original = read(&file.source_path).map_err(|error| cause(&error))?;
    let target = if file.source_path == relative {
        None
    } else {
        match read(&relative) {
            Ok(contents) => Some(contents),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(at(relative, error).to_string()),
        }
    };
    let contents = localized(format, &original, target.as_deref(), &file.full);
    write_file(&output, contents).map_err(|error| cause(&error))?;
    Ok(Some(output))
}

/// Publish an entire staged output without ever replacing an existing destination.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn publish_new_directory(stage: &Path, target: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(
        CWD,
        stage,
        CWD,
        target,
        RenameFlags::NOREPLACE,
    )?)
}

#[cfg(windows)]
pub fn publish_new_directory(stage: &Path, target: &Path) -> io::Result<()> {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    let moved = atomicwrites::move_atomic(stage, target);
    match &moved {
        // Windows moves no folder while anything reads a file in it, and virus
        // scanners and sync clients read every new file.
        Err(error)
            if matches!(
                error.raw_os_error(),
                Some(ACCESS_DENIED | SHARING_VIOLATION)
            ) =>
        {
            move_files(stage, target)
        }
        _ => moved,
    }
}

/// The new folder `target` with the files of `stage`, moved one at a time;
/// nothing of it stays when one of them can't be.
#[cfg(any(windows, test))]
fn move_files(stage: &Path, target: &Path) -> io::Result<()> {
    fn fill(from: &Path, to: &Path) -> io::Result<()> {
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let (source, target) = (entry.path(), to.join(entry.file_name()));
            if entry.file_type()?.is_dir() {
                fs::create_dir(&target)?;
                fill(&source, &target)?;
            } else {
                fs::rename(&source, &target).or_else(|_| fs::copy(&source, &target).map(drop))?;
            }
        }
        Ok(())
    }
    fs::create_dir(target)?;
    let filled = fill(stage, target);
    // Best effort: what a reader still holds can't go yet.
    let _ = fs::remove_dir_all(if filled.is_ok() { stage } else { target });
    filled
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn publish_new_directory(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Every file below `source_dir`, sorted by path components, under its
/// relative name, deflated.
pub fn create_zip_from_directory(source_dir: &Path, zip_path: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    collect_files(source_dir, &mut files)?;
    files.sort_unstable();
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut writer = zip::ZipWriter::new(fs::File::create(zip_path)?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for path in files {
        let name = path
            .strip_prefix(source_dir)
            .expect("collected below source directory");
        writer.start_file_from_path(name, options)?;
        io::copy(&mut fs::File::open(path)?, &mut writer)?;
    }
    writer.finish()?;
    Ok(())
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(&path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
