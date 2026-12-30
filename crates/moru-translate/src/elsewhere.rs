//! Lines that are in the target language only because somebody has put another
//! translation into this game: a resource pack, or files in the place of the
//! pack's own. What a job makes goes without them, and whoever gets that alone
//! reads them in the source language.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::iter::Sum;
use std::ops::AddAssign;
use std::path::Path;

use moru_core::archive::{self, Archive};
use moru_core::entry::{EntryAction, classify_entry};
use moru_core::output;
use moru_core::scanner::ScanResult;
use serde::{Deserialize, Serialize};

use crate::lane::LaneFile;
use crate::scope::TextKind;

/// Who has put something into a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    WithPack,
    Added,
    /// It is of a translation that moru.gg has.
    FromSite,
}

/// How many lines those are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lines {
    pub all: usize,
    /// Of a translation that moru.gg has.
    #[serde(default)]
    pub on_site: usize,
}

impl Lines {
    /// So many of a translation there.
    pub fn on_site(lines: usize) -> Self {
        Self {
            all: lines,
            on_site: lines,
        }
    }
}

impl AddAssign for Lines {
    fn add_assign(&mut self, more: Self) {
        self.all += more.all;
        self.on_site += more.on_site;
    }
}

impl Sum for Lines {
    fn sum<I: Iterator<Item = Self>>(each: I) -> Self {
        let mut all = Self::default();
        each.for_each(|lines| all += lines);
        all
    }
}

/// Those of a pack, by the scan paths of their files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Elsewhere(BTreeMap<String, Lines>);

impl Elsewhere {
    /// Those among `files`, the whole lane input of `scan`. `who` is asked for
    /// what is in the folder of the game, and says nothing where nobody knows.
    pub fn find(scan: &ScanResult, files: &[LaneFile], who: impl Fn(&str) -> Option<Came>) -> Self {
        let (root, target) = (Path::new(&scan.modpack_path), &scan.target_locale);
        let pairs = scan.all_translation_pairs();
        let pairs: HashMap<&str, _> = pairs
            .map(|pair| (pair.source_path.as_str(), pair))
            .collect();
        let mut known: HashMap<&str, Came> = HashMap::new();
        let mut came = |path| {
            let Some(name) = put_in(path) else {
                return Came::WithPack;
            };
            let guess = || match is_translation(&root.join(name), target) {
                true => Came::Added,
                false => Came::WithPack,
            };
            let ask = || who(name).unwrap_or_else(guess);
            *known.entry(name).or_insert_with(ask)
        };
        let mut found = BTreeMap::new();
        for file in files {
            let Some(pair) = pairs.get(file.path.as_str()) else {
                continue;
            };
            let mut lines = Lines::default();
            for line in scan.target_lines(pair) {
                // One without a file of its own is translated where it stands.
                let theirs = came(line.path.unwrap_or(&pair.source_path));
                if theirs == Came::WithPack {
                    continue;
                }
                let Some(text) = file.source.get(line.key) else {
                    continue;
                };
                let says = |words: Option<&str>| {
                    let action = classify_entry(target, line.key, text, words);
                    matches!(action, EntryAction::Reuse(_))
                };
                // Beneath it the pack may have words of its own.
                let own = line.beside.filter(|(_, path)| line.path != Some(*path));
                let is_own = own
                    .is_some_and(|(words, path)| came(path) == Came::WithPack && says(Some(words)));
                if !is_own && says(file.existing.get(line.key).map(String::as_str)) {
                    lines.all += 1;
                    lines.on_site += usize::from(theirs == Came::FromSite);
                }
            }
            if lines.all > 0 {
                found.insert(file.path.clone(), lines);
            }
        }
        Self(found)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Those that a translation goes without. Of a file it `has` something new
    /// for, all lines may go along: [`output::goes_whole`].
    pub fn missing(&self, has: impl Fn(&str) -> bool) -> Lines {
        self.missing_in(has).map(|(_, lines)| lines).sum()
    }

    /// The same by their files.
    pub fn missing_in(&self, has: impl Fn(&str) -> bool) -> impl Iterator<Item = (&str, Lines)> {
        let missing = move |path: &str| !(output::goes_whole(path) && has(path));
        let files = self.0.iter().filter(move |(path, _)| missing(path));
        files.map(|(path, lines)| (path.as_str(), *lines))
    }
}

/// What somebody would have put into the game's folder to have the file at a
/// scan path in it: an archive, a resource pack or the file itself. `None` for
/// what the mods bring along or write by themselves.
fn put_in(path: &str) -> Option<&str> {
    if path.starts_with("mods/") {
        return None;
    }
    if let Some((archive, _)) = archive::split_member(path) {
        return Some(archive);
    }
    if path.starts_with("resourcepacks/")
        && let Some((pack, _)) = path.split_once("/assets/")
    {
        return Some(pack);
    }
    let is_setting = path.starts_with("config/")
        && !["/assets/", "/data/"].iter().any(|of| path.contains(of))
        && TextKind::of(path) != TextKind::Quests;
    (!is_setting).then_some(path)
}

/// Whether the resource pack at `path` has nothing but the target language in
/// its language files: that is somebody's translation. One that belongs to a
/// modpack has the words for what it brings in the source language, too.
fn is_translation(path: &Path, target: &str) -> bool {
    let names = match path.is_dir() {
        true => language_files(path),
        false => Archive::open(path).map_or_else(|_| Vec::new(), |pack| pack.names()),
    };
    let mut languages = names.iter().filter_map(|name| {
        let (folder, file) = name.rsplit_once('/')?;
        let (language, _) = file.rsplit_once('.')?;
        (folder.starts_with("assets/") && folder.ends_with("/lang")).then_some(language)
    });
    let is_target = |language: &str| language.eq_ignore_ascii_case(target);
    languages.next().is_some_and(is_target) && languages.all(is_target)
}

/// The language files of a resource pack that is a folder.
fn language_files(pack: &Path) -> Vec<String> {
    let names = |folder: &Path| -> Vec<String> {
        let all = fs::read_dir(folder).into_iter().flatten().flatten();
        all.filter_map(|entry| entry.file_name().into_string().ok())
            .collect()
    };
    let assets = pack.join("assets");
    let files = names(&assets).into_iter().flat_map(|name| {
        let files = names(&assets.join(&name).join("lang")).into_iter();
        files.map(move |file| format!("assets/{name}/lang/{file}"))
    });
    files.collect()
}

#[cfg(test)]
mod tests {
    use moru_core::archive::{NewMember, write_zip};
    use moru_core::scanner::Scanner;

    use super::*;

    const EN: &str = "assets/a/lang/en_us.json";
    const KO: &str = "assets/a/lang/ko_kr.json";

    fn write(path: &Path, text: impl AsRef<[u8]>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn zip(path: &Path, files: &[(&str, &str)]) {
        let members: Vec<NewMember> = files
            .iter()
            .map(|(name, text)| NewMember {
                name,
                data: text.as_bytes(),
                deflate: true,
            })
            .collect();
        write(path, write_zip(&members).unwrap());
    }

    fn found(root: &Path, who: impl Fn(&str) -> Option<Came>) -> Elsewhere {
        let scan = Scanner::new("en_us", "ko_kr", &[]).scan(root).unwrap();
        let (files, _) = crate::lane_files(&scan, Some("1.20.1"), Some("forge"));
        Elsewhere::find(&scan, &files, who)
    }

    fn lines(all: usize, on_site: usize) -> Lines {
        Lines { all, on_site }
    }

    #[test]
    fn lines_of_another_translation_are_told_from_those_of_the_pack() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let source = r#"{"item.a.one":"Copper hammer","item.a.two":"Iron hammer","item.a.three":"Golden hammer","item.a.four":"Wooden hammer"}"#;
        let own = r#"{"item.a.one":"구리 망치","item.a.two":"Iron hammer"}"#;
        zip(&root.join("mods/a.jar"), &[(EN, source), (KO, own)]);
        // The mod has the first line itself, and the second only in English.
        let theirs =
            r#"{"item.a.one":"구리로 된 망치","item.a.two":"철 망치","item.a.three":"금 망치"}"#;
        zip(&root.join("resourcepacks/Theirs.zip"), &[(KO, theirs)]);
        write(
            &root.join("options.txt"),
            r#"resourcePacks:["vanilla","file/Theirs.zip"]"#,
        );
        write(
            &root.join("kubejs/assets/b/lang/en_us.json"),
            r#"{"b.one":"The old well","b.two":"The new well"}"#,
        );
        write(
            &root.join("kubejs/assets/b/lang/ko_kr.json"),
            r#"{"b.one":"오래된 우물"}"#,
        );
        let (jar, script) = (
            "mods/a.jar!/assets/a/lang/en_us.json",
            "kubejs/assets/b/lang/en_us.json",
        );

        assert!(found(root, |_| Some(Came::WithPack)).is_empty());
        let by_itself = found(root, |_| None);
        let theirs: Vec<_> = by_itself.missing_in(|_| true).collect();
        assert_eq!(theirs, [(jar, lines(2, 0))]);

        let both = found(root, |name| {
            assert!(!name.starts_with("mods/"), "a mod's words are its own");
            Some(match name {
                "resourcepacks/Theirs.zip" => Came::FromSite,
                "kubejs/assets/b/lang/ko_kr.json" => Came::Added,
                _ => Came::WithPack,
            })
        });
        assert_eq!(both.missing(|_| false), lines(3, 2));
        // The whole file of a script goes along, a resource pack has new lines.
        assert_eq!(both.missing(|_| true), lines(2, 2));
        assert_eq!(both.missing(|path| path == script), lines(2, 2));
    }

    #[test]
    fn lines_that_somebody_translated_in_their_place_are_not_the_packs() {
        let root = tempfile::tempdir().unwrap();
        let path = "config/ftbquests/quests/chapters/one.snbt";
        let quest = |id: char, title: &str| {
            let id: String = std::iter::repeat_n(id, 16).collect();
            format!("\t\t{{\n\t\t\tid: \"{id}\"\n\t\t\ttitle: \"{title}\"\n\t\t}}\n")
        };
        let quests = [quest('2', "시작하기"), quest('3', "Far away")].concat();
        let chapter = format!("{{\n\tid: \"1111111111111111\"\n\tquests: [\n{quests}\t]\n}}\n");
        write(&root.path().join(path), chapter);
        assert!(found(root.path(), |_| None).is_empty());
        let theirs = found(root.path(), |name| (name == path).then_some(Came::Added));
        assert_eq!(theirs.missing(|_| false), lines(1, 0));
    }

    #[test]
    fn what_mods_bring_and_write_is_not_somebodys() {
        for (path, name) in [
            ("mods/a.jar!/assets/a/lang/ko_kr.json", None),
            ("config/flan/lang/ko_kr.json", None),
            (
                "resourcepacks/T.zip!/assets/a/lang/ko_kr.json",
                Some("resourcepacks/T.zip"),
            ),
            (
                "resourcepacks/T/assets/a/lang/ko_kr.json",
                Some("resourcepacks/T"),
            ),
            (
                "kubejs/assets/a/lang/ko_kr.json",
                Some("kubejs/assets/a/lang/ko_kr.json"),
            ),
            (
                "config/ftbquests/quests/lang/ko_kr.snbt",
                Some("config/ftbquests/quests/lang/ko_kr.snbt"),
            ),
            (
                "config/openloader/resources/t.zip!/assets/a/lang/ko_kr.json",
                Some("config/openloader/resources/t.zip"),
            ),
        ] {
            assert_eq!(put_in(path), name, "{path}");
        }
    }

    #[test]
    fn a_resource_pack_in_one_language_is_a_translation() {
        let root = tempfile::tempdir().unwrap();
        let at = |name: &str| root.path().join(name);
        zip(&at("translation.zip"), &[(KO, "{}"), ("pack.mcmeta", "{}")]);
        zip(&at("own.zip"), &[(KO, "{}"), (EN, "{}")]);
        zip(&at("pictures.zip"), &[("assets/a/textures/a.png", "")]);
        write(&at("folder").join(KO), "{}");
        write(&at("both").join(KO), "{}");
        write(&at("both").join(EN), "{}");
        let is_one = |name: &str| is_translation(&at(name), "ko_kr");
        assert!(is_one("translation.zip") && is_one("folder"));
        for other in ["own.zip", "pictures.zip", "both", "nothing"] {
            assert!(!is_one(other), "{other}");
        }
    }
}
