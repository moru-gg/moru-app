//! The resource pack in a world: its language files, the few texts the game
//! has in files of their own, and the fonts a translation needs letters of.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::{Arc, LazyLock, OnceLock};

use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::copy;
use super::document::{Edits, Text};
use super::lines;
use super::look::fonts::{Files, Fonts, bare};
use super::look::lacking::lacking;
use super::plan::is_rows;
use super::rules::Rules;
use super::save::Save;
use super::scan::{self, Kind};
use super::text::{Answers, worded};
use crate::archive::member_path;
use crate::handlers::extract_language_text;
use crate::progress::ScanError;
use crate::structured::datapack::node::Node;
use crate::structured::datapack::value;
use crate::translated::FileOutput;

/// A file of the pack with text in it, which is no language file.
pub(super) struct Member {
    /// Its index in the pack.
    pub index: usize,
    pub name: String,
    pub kind: Kind,
    pub bytes: Vec<u8>,
}

/// Java 1.13, whose language files are JSON; the ones before are `.lang`.
const JSON_LANGUAGES: i32 = 1519;

/// The resource pack a map is read with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapPack {
    /// Its file or folder.
    pub name: String,
    /// A person chose it, instead of what the map has itself.
    pub chosen: bool,
    /// Whether it says it is for the map's game version.
    pub fits: bool,
    pub bytes: u64,
}

#[derive(Default)]
pub(super) struct Resources {
    /// The first of those all this is from.
    pub pack: Option<MapPack>,
    /// By their whole path, as a scan lists them.
    pub languages: Vec<(String, Vec<u8>)>,
    /// The map's own, where another pack was chosen instead of that.
    pub replaced: Option<Vec<(String, Vec<u8>)>>,
    /// Those of the packs that were shared with the map, for a player to put
    /// into the game.
    pub beside: Vec<(String, Vec<u8>)>,
    /// What gives a thing its look by its name.
    pub rules: Rules,
    /// How letters look and how wide they are.
    pub fonts: Fonts,
    pub texts: Vec<Member>,
    /// Those of both that can't be read, or the pack itself, by whole path.
    pub unreadable: Vec<String>,
    /// What its language files have lines for, once somebody asks.
    keys: OnceLock<HashSet<String>>,
    /// The lines in the language of the map: see [`Self::speak`].
    lines: HashMap<String, Line>,
}

/// A line of a language file.
pub(super) struct Line {
    /// The file, as a scan lists it.
    pub path: Arc<str>,
    pub text: String,
}

impl Resources {
    pub fn of(save: &Save) -> Result<Self, ScanError> {
        let mut fonts = Files::default();
        let mut found = Self::own(save, &mut fonts)?;
        for (path, mut pack) in save.beside() {
            if found.pack.is_none() && is_resource_pack(&pack) {
                found.pack = Some(MapPack {
                    name: path.clone(),
                    chosen: false,
                    fits: lines::fits(&mut pack, save),
                    // All but its list of files.
                    bytes: pack.central_directory_start(),
                });
            }
            let languages = languages(&path, &mut pack, save.version, &mut found.unreadable);
            found.beside.extend(languages);
            found.rules.read(&path, &mut pack);
            fonts.read(&mut pack);
        }
        found.fonts = Fonts::of(fonts, save.version);
        Ok(found)
    }

    /// Have the lines of `locale` at hand, for what the map says with them.
    pub fn speak(&mut self, locale: &str) {
        let mut said = HashMap::new();
        for (path, bytes) in self.all_languages() {
            let name = path.rsplit('/').next().unwrap_or(path);
            let own = name.rsplit_once('.').map_or(name, |(own, _)| own);
            if !own.eq_ignore_ascii_case(locale) {
                continue;
            }
            let Ok(lines) = extract_language_text(path, &crate::text::decode(bytes)) else {
                continue;
            };
            let path: Arc<str> = path.as_str().into();
            for (key, text) in lines {
                let line = || Line {
                    path: Arc::clone(&path),
                    text,
                };
                said.entry(key).or_insert_with(line);
            }
        }
        self.lines = said;
    }

    /// What the game says for `key` in the language of the map.
    pub fn line(&self, key: &str) -> Option<&Line> {
        self.lines.get(key)
    }

    pub fn has_lines(&self) -> bool {
        !self.lines.is_empty()
    }

    /// Every language file a player of the map can have.
    pub fn all_languages(&self) -> impl Iterator<Item = &(String, Vec<u8>)> {
        self.languages.iter().chain(&self.beside)
    }

    /// What is in the world's own pack.
    fn own(save: &Save, fonts: &mut Files) -> Result<Self, ScanError> {
        let Some(index) = scan::resources(save) else {
            return Ok(Resources::default());
        };
        let path = &save.files[index].path;
        let mut reader = save.reader();
        let changed = |error| ScanError(format!("world-changed: {path}: {error}"));
        let bytes = reader.pack(index).map_err(changed)?;
        // The game goes on without a pack it can't open, and so does the map.
        let Ok(mut pack) = scan::open_pack(bytes) else {
            return Ok(Resources {
                unreadable: vec![path.clone()],
                ..Resources::default()
            });
        };
        let chosen = save.chosen_pack();
        let mut found = Resources {
            pack: Some(MapPack {
                name: chosen.unwrap_or(path).to_owned(),
                chosen: chosen.is_some(),
                fits: lines::fits(&mut pack, save),
                bytes: save.files[index].size,
            }),
            ..Resources::default()
        };
        found.languages = languages(path, &mut pack, save.version, &mut found.unreadable);
        if chosen.is_some() {
            let own = reader.own_pack().transpose().map_err(changed)?;
            let own = own.and_then(|own| scan::open_pack(own).ok());
            let own = own.map(|mut own| languages(path, &mut own, save.version, &mut Vec::new()));
            found.replaced = Some(own.unwrap_or_default());
        }
        let texts: Vec<(usize, String, Kind)> = (0..pack.len())
            .filter_map(|index| {
                let name = pack.name_for_index(index)?.ok()?;
                let kind = kind(&name)?;
                Some((index, name.into_owned(), kind))
            })
            .collect();
        for (index, name, kind) in texts {
            match scan::read_member(&mut pack, index) {
                Ok(bytes) => found.texts.push(Member {
                    index,
                    name,
                    kind,
                    bytes,
                }),
                Err(_) => found.unreadable.push(member_path(path, &name)),
            }
        }
        found.rules.read(path, &mut pack);
        fonts.read(&mut pack);
        Ok(found)
    }

    /// Whether the game shows `key` itself where it looks for a line of that
    /// name, as it does when there is none. All of its own have a dot and no
    /// spaces, and so do most a map adds.
    pub fn says(&self, key: &str) -> bool {
        let word = || {
            let code = key.starts_with(|c: char| c.is_ascii_lowercase());
            !code && !key.contains(['.', '_', ':', '/']) && worded(key)
        };
        (key.trim().contains(' ') || word()) && !self.keys().contains(key)
    }

    fn keys(&self) -> &HashSet<String> {
        self.keys.get_or_init(|| {
            let files = self.all_languages();
            let lines = files.filter_map(|(path, bytes)| {
                extract_language_text(path, &crate::text::decode(bytes)).ok()
            });
            lines.flat_map(|lines| lines.into_keys()).collect()
        })
    }
}

/// The language files in the pack at `path` that a game of `version` reads,
/// and in `unreadable` those nobody can.
fn languages<R: Read + Seek>(
    path: &str,
    pack: &mut ZipArchive<R>,
    version: i32,
    unreadable: &mut Vec<String>,
) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    for (index, path) in scan::languages(path, pack) {
        // One that doesn't say its version has whatever it has.
        if version > 0 && path.ends_with(".json") != (version >= JSON_LANGUAGES) {
            continue;
        }
        match scan::read_member(pack, index) {
            Ok(bytes) => found.push((path, bytes)),
            Err(_) => unreadable.push(path),
        }
    }
    found
}

/// Whether a zip is a resource pack, not a data pack or anything else.
pub(super) fn is_resource_pack<R: Read + Seek>(pack: &ZipArchive<R>) -> bool {
    let mut names = pack.file_names().filter_map(Result::ok);
    pack.index_for_name("pack.mcmeta").is_some() && names.any(|name| name.starts_with("assets/"))
}

/// A member's path below `assets/`, there or in an overlay's folder.
pub(super) fn asset(name: &str) -> Option<&str> {
    let own = name.strip_prefix("assets/");
    own.or_else(|| name.split_once('/')?.1.strip_prefix("assets/"))
}

fn kind(name: &str) -> Option<Kind> {
    if name == "pack.mcmeta" {
        return Some(Kind::PackMeta);
    }
    let inside = asset(name)?;
    if inside.split_once('/')?.1 == "sounds.json" {
        return Some(Kind::Sounds);
    }
    Some(match inside.strip_prefix("minecraft/texts/")? {
        // The credits were lines of text before Java 1.17.
        "end.txt" | "credits.txt" | "postcredits.txt" => Kind::Ending,
        "credits.json" => Kind::Credits,
        "splashes.txt" => Kind::Splashes,
        _ => return None,
    })
}

/// Digests of the lines of the game's own ending and splashes, and of the
/// headings of its credits, from Java 1.12.2 to 26.4.
static GAMES: LazyLock<HashSet<u32>> =
    LazyLock::new(|| digests(include_str!("../../assets/vanilla/texts.txt")));

/// Digests of `key=text` for the lines of its English language files, from
/// Java 1.8.9 to 26.4, that are not in the one moru has.
static OTHER_LINES: LazyLock<HashSet<u32>> =
    LazyLock::new(|| digests(include_str!("../../assets/vanilla/lines.txt")));

fn digests(list: &str) -> HashSet<u32> {
    let digests = list.split_whitespace();
    let digests = digests.filter_map(|digest| u32::from_str_radix(digest, 16).ok());
    digests.collect()
}

fn digest(text: &str) -> u32 {
    let digest = Sha256::digest(text.as_bytes());
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
}

/// Whether a line is the game's own: a pack made to change one splash often
/// has all the others too.
pub(crate) fn is_games(line: &str) -> bool {
    GAMES.contains(&digest(line.trim()))
}

/// Whether some version of the game says `text` by this key in English.
pub(super) fn is_other_line(key: &str, text: &str) -> bool {
    OTHER_LINES.contains(&digest(&format!("{key}={text}")))
}

// --- fonts -------------------------------------------------------------------------

/// Java 1.16: a component can say which font it is in.
const FONTS: i32 = 2566;
/// Java 1.20, whose fonts are made of others.
const REFERENCES: i32 = 3463;
/// The game puts its own letters below what a pack has in these.
const GAMES_FONTS: [&str; 4] = ["default", "uniform", "alt", "illageralt"];

/// Whether `name` is a font only the pack has: its letters are all there are.
pub(super) fn is_own_font(name: &str) -> bool {
    let inside = |rest: &'_ str| -> Option<(String, String)> {
        let (namespace, rest) = rest.split_once('/')?;
        let font = rest.strip_prefix("font/")?.strip_suffix(".json")?;
        Some((namespace.to_owned(), font.to_owned()))
    };
    asset(name)
        .and_then(inside)
        .is_some_and(|(namespace, font)| {
            namespace != "minecraft"
                || !(GAMES_FONTS.contains(&font.as_str()) || font.starts_with("include/"))
        })
}

/// What a font has the game's letters by, where a component can say which font
/// it is in.
fn games_letters(version: i32) -> Option<&'static str> {
    if version >= REFERENCES {
        Some(r#"{"type":"reference","id":"minecraft:default"}"#)
    } else if version >= FONTS {
        Some(concat!(
            r#"{"type":"legacy_unicode","sizes":"minecraft:font/glyph_sizes.bin","#,
            r#""template":"minecraft:font/unicode_page_%s.png"}"#
        ))
    } else {
        None
    }
}

/// The fonts of a map that get the game's letters behind their own, without
/// the game's namespace.
#[derive(Default)]
pub(super) struct Filled(HashSet<String>);

impl Filled {
    /// Those that words of the translation stand in without all letters of
    /// them, but none of the ones a person `kept` as they are. `lines` are the
    /// language files of `files`, and `answers` what is written into the map.
    pub fn of(
        save: &Save,
        resources: &Resources,
        answers: Option<&Answers>,
        files: &[FileOutput],
        kept: &BTreeSet<String>,
    ) -> Result<Self, String> {
        let fonts = &resources.fonts;
        let mut filled = Filled::default();
        if !fonts.any_boxes() {
            return Ok(filled);
        }
        let found = scan::from_packs((save, resources))?;
        let lines = files.iter().filter(|file| !is_rows(&file.source_path));
        let line = |key: &str| {
            let mut lines = lines.clone();
            lines.find_map(|file| {
                Some((file.source.get(key)?.as_str(), file.full.get(key)?.as_str()))
            })
        };
        lacking(fonts, &found.in_fonts, (answers, &line), &mut |words, _| {
            if fonts.takes_letters(&words.font) {
                filled.add(&words.font);
            }
        });
        let written = files
            .iter()
            .filter(|file| answers.is_some() || !is_rows(&file.source_path));
        let written = copy::letters(written);
        fonts
            .alphabets_without(&written)
            .for_each(|font| filled.add(font));
        for font in kept {
            filled.0.remove(bare(font));
        }
        Ok(filled)
    }

    fn add(&mut self, font: &str) {
        self.0.insert(bare(font).to_owned());
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The font `source` of the file `name` in a pack with those letters,
    /// when it is one of them.
    pub fn font(&self, name: &str, source: &str, version: i32) -> Option<String> {
        let (namespace, rest) = asset(name)?.split_once('/')?;
        let font = rest.strip_prefix("font/")?.strip_suffix(".json")?;
        let id = format!("{namespace}:{font}");
        self.0.contains(bare(&id)).then_some(())?;
        with_games(source, version)
    }
}

/// The font `source` with the game's letters behind its own.
fn with_games(source: &str, version: i32) -> Option<String> {
    let games = games_letters(version)?;
    let document = Text::whole(source);
    let root = document.value(value::parse_json(source, 0).ok()?);
    let [providers] = root.fields(["providers"]).ok()?;
    let providers = providers?;
    let mut comma = "";
    let count = providers.items(&mut |_| {
        comma = ",";
        Ok(())
    });
    count.ok()?;
    let end = providers.value.range().end - 1;
    let mut edits = Edits::default();
    edits.put(end..end, format!("{comma}{games}"), document.map);
    edits.write_text(source)
}
