//! A translation that somebody shared on moru.gg, in its own archives. It goes
//! into a game folder by the same hands as one made here and comes out again
//! the same way, but there is no job behind it: what it replaced is kept where
//! the caller says, which is never in the game folder.
//!
//! Strangers made these archives, and some are older than what the site checks
//! today. So only what a translation consists of goes in, and only where one
//! belongs.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use moru_core::output::with_words_of;

use super::map::change_options;
use super::root::Dir;
use super::{
    Datapack, GameState, Plan, Receipt, Role, Rows, SAVES, Store, game, options, revert, said_in,
    take_over,
};
use crate::{Workbench, detail};

/// Where a shared translation goes, and where what it replaced is kept.
#[derive(Clone, Debug)]
pub struct SharedFiles {
    game: PathBuf,
    store: PathBuf,
}

/// The archives as moru.gg hands them out. The resource pack keeps the name of
/// its file: the game shows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Archives<'a> {
    pub resource_pack: Option<&'a Path>,
    pub overrides: Option<&'a Path>,
    /// Whether the game certainly takes the resource pack for one of its own
    /// version.
    pub fits: bool,
    /// What the game is set to with them, `ko_kr`: in another language nobody
    /// would see them.
    pub language: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    pub files: usize,
    /// Those that could not go in, and `mods/*.zip` for each that is no part of
    /// a translation.
    pub left_out: Vec<String>,
    /// Whether the game has the resource pack on from its next start.
    pub is_on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotPut {
    /// The game runs there.
    Running,
    Failed(String),
}

fn failed(error: impl std::fmt::Display) -> NotPut {
    NotPut::Failed(detail(error))
}

impl SharedFiles {
    pub fn new(game: PathBuf, store: PathBuf) -> Self {
        Self { game, store }
    }

    fn receipt(&self) -> Result<Option<Receipt>, NotPut> {
        match Store(self.store.clone()).read_receipt() {
            Ok(bytes) => Store::checked(&bytes).map(Some).map_err(NotPut::Failed),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    pub fn is_in(&self) -> bool {
        self.store.join(super::RECEIPT).is_file()
    }

    /// The files of it that are in there, by their paths in the game folder.
    pub fn files(&self) -> Vec<String> {
        let receipt = self.receipt().ok().flatten();
        let written = receipt.map(|receipt| receipt.files).unwrap_or_default();
        let ours = written
            .into_iter()
            .filter(|file| file.role != Role::Options);
        ours.map(|file| file.path).collect()
    }

    /// Whether there is a world they aren't in, as it was made after them and
    /// nothing in the pack gives them to every world.
    pub fn misses_a_world(&self) -> bool {
        let Ok(Some(receipt)) = self.receipt() else {
            return false;
        };
        let has_datapack = matches!(
            receipt.datapack,
            Some(Datapack::Worlds { .. } | Datapack::Manual)
        );
        if !has_datapack {
            return false;
        }
        let place = Dir::open(&self.game).and_then(|root| super::datapack_place(&root, ""));
        let Ok((Datapack::Worlds { .. }, folders)) = place else {
            return false;
        };
        folders.iter().any(|folder| {
            let ours = format!("{folder}/{}/", super::DATAPACK);
            !receipt
                .files
                .iter()
                .any(|file| file.path.starts_with(&ours))
        })
    }

    /// The caller knows about the games it has started itself. This finds one
    /// that somebody else did.
    fn unless_it_runs(&self) -> Result<(), NotPut> {
        match game::state(&self.game) {
            GameState::Running => Err(NotPut::Running),
            GameState::Closed | GameState::Unknown => Ok(()),
        }
    }

    /// Puts them in. The one that was there before goes out first. When it
    /// can't be done everything is as it was.
    pub fn put(&self, archives: &Archives, minecraft: &str) -> Result<Put, NotPut> {
        let root = Dir::open(&self.game).map_err(failed)?;
        let before = self.receipt()?.map(|receipt| said_in(&root, &receipt));
        self.take_out(None)?;
        let format =
            moru_core::output::pack_format_for_minecraft_version(Some(minecraft), u32::MAX);
        let mut plan = Plan::new(&root, "");
        plan.is_shared = true;
        plan.saves = self.game.join(SAVES);
        plan.before = before.unwrap_or_default();
        let rows = Rows(None);
        if let Some(overrides) = archives.overrides {
            plan.overrides(overrides, &rows).map_err(NotPut::Failed)?;
        }
        if let Some(pack) = archives.resource_pack {
            plan.resource_pack(pack, &rows).map_err(NotPut::Failed)?;
        }
        let language = archives.language;
        let language = language.map(|language| options::game_language(language, format <= 2));
        plan.options(language.as_deref(), format <= 3, !archives.fits);
        if !plan.installs() {
            return Err(failed("nothing in it could be put in"));
        }
        self.unless_it_runs()?;
        let store = Store(self.store.clone()).emptied().map_err(failed)?;
        let mut receipt = plan.backup(&store, (None, 0)).map_err(NotPut::Failed)?;
        let write = |receipt: &Receipt| {
            let bytes = serde_json::to_vec(receipt).map_err(failed)?;
            store.write_receipt(&bytes).map_err(failed)
        };
        write(&receipt)?;
        let installed = plan.install(|_| {}).and_then(|()| match plan.installs() {
            true => Ok(()),
            false => Err("nothing in it could be written".into()),
        });
        if let Err(error) = installed {
            revert(&root, &store, &receipt).map_err(NotPut::Failed)?;
            store.clear().map_err(failed)?;
            return Err(NotPut::Failed(error));
        }
        if plan.steps.len() < receipt.files.len() {
            plan.keep_written(&mut receipt);
            write(&receipt)?;
        }
        let files = plan.steps.iter().filter(|step| step.role != Role::Options);
        Ok(Put {
            files: files.count(),
            is_on: plan.options.is_some_and(|edit| edit.pack.is_some()),
            left_out: plan.left_out.into_iter().map(|left| left.file).collect(),
        })
    }

    /// An earlier moru marked every resource pack as one for another version,
    /// and the game goes without one of its own version that is. This takes the
    /// mark off ours when it `fits`, and off nothing else.
    pub fn unmark(&self, fits: impl FnOnce(&Path) -> bool) -> Result<(), NotPut> {
        let receipt = self.receipt()?;
        let ours = receipt.and_then(|receipt| receipt.options?.pack.zip(receipt.resource_pack));
        let Some((id, name)) = ours else {
            return Ok(());
        };
        let pack = self.game.join(super::PACKS).join(&name);
        let unmarked = |text: &str| {
            let text = options::unmark(text, &id)?;
            (fits(&pack) && self.unless_it_runs().is_ok()).then_some((text, ()))
        };
        change_options(&self.game, unmarked).map_err(NotPut::Failed)?;
        Ok(())
    }

    /// A translation that was made here leaves the game: see [`take_over`].
    pub(super) fn take_over(&self, below: &Store, leaves: &Receipt) -> Result<(), String> {
        let store = Store(self.store.clone());
        let Ok(Some(mut receipt)) = self.receipt() else {
            return Ok(());
        };
        if take_over(below, leaves, &store, &mut receipt)? {
            let bytes = serde_json::to_vec(&receipt).map_err(detail)?;
            store.write_receipt(&bytes).map_err(detail)?;
        }
        Ok(())
    }

    /// Everything is as it was before. A file somebody has changed since stays;
    /// says how many. None when there is nothing to take out. `own` knows of
    /// the translations that were made here, which may lie over this one.
    pub fn take_out(&self, own: Option<&Workbench>) -> Result<Option<usize>, NotPut> {
        let Some(receipt) = self.receipt()? else {
            return Ok(None);
        };
        self.unless_it_runs()?;
        let root = Dir::open(&self.game).map_err(failed)?;
        let store = Store(self.store.clone());
        if let Some(own) = own {
            let taken = own.take_over(&self.game, &store, &receipt);
            taken.map_err(NotPut::Failed)?;
        }
        let kept = revert(&root, &store, &receipt).map_err(NotPut::Failed)?;
        store.clear().map_err(failed)?;
        Ok(Some(kept))
    }
}

/// What a computer runs, a game loads as a mod, or a system opens as something
/// of the kind.
const PROGRAMS: &[&str] = &[
    "jar", "class", "litemod", "exe", "com", "scr", "pif", "cpl", "msc", "dll", "ocx", "sys",
    "msi", "msp", "msix", "appx", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "jse", "wsf", "wsh",
    "hta", "chm", "reg", "lnk", "scf", "url", "so", "dylib", "jnilib", "sh", "command", "desktop",
    "app", "appimage", "deb", "rpm", "dmg", "pkg", "apk", "ipa",
];

fn is_program(name: &str) -> bool {
    // Windows drops dots and spaces at the end, and launchers switch a mod off
    // by one more ending.
    let name = name.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    let name = name.strip_suffix(".disabled").unwrap_or(&name);
    let mut endings = name.rsplit('/').next().unwrap_or(name).split('.').skip(1);
    let is_mac = name.contains(".app/contents/");
    // `libx.so.1` has its ending in the middle.
    is_mac || endings.any(|ending| PROGRAMS.contains(&ending))
}

/// Folders of a game that translations have files in.
const PLACES: &[&str] = &[
    "config",
    "kubejs",
    "kubegroovy",
    "resourcepacks",
    "resources",
    "datapacks",
    "global_datapacks",
    "global_packs",
    "openloader",
    "patchouli_books",
    "paxi",
    "ftbguides",
    "tacz",
    "moru-world-datapacks",
];

/// Where packs of texts and pictures are, also in a `.zip`.
const PACKS: &[&str] = &[
    "resourcepacks/",
    "datapacks/",
    "global_datapacks/",
    "global_packs/",
    "openloader/",
    "paxi/",
    "config/openloader/",
    "config/paxi/",
];

/// The settings of these do more than show something: they let scripts do
/// more, fetch programs or start one.
const ACTING: &[&str] = &[
    "kubejs/config/",
    "kubegroovy/config/",
    "config/custommainmenu/",
    "config/mcef/",
    "config/replaymod",
    "config/watermedia/",
];

/// Menus that somebody has laid out. A button or the menu itself may do
/// something, so of a layout only the words go in.
const MENUS: &[&str] = &["config/fancymenu/", "config/drippyloadingscreen/"];

/// What a translation consists of.
const TEXTS: &str =
    "json json5 jsonc snbt nbt lang txt md mdx toml cfg properties yaml mcfunction mcmeta";
const SHOWN: &str = "local png jpg jpeg gif ogg ttf otf ttc";

/// What some mod runs, also out of a data pack.
const SCRIPTS: &str = "js ts mjs cjs zs groovy lua py";

fn is_of(kinds: &str, ending: &str) -> bool {
    kinds.split(' ').any(|kind| kind == ending)
}

/// Whether nothing in a packed pack is run.
fn is_only_data(pack: &[u8]) -> bool {
    let Ok(mut pack) = zip::ZipArchive::new(Cursor::new(pack)) else {
        return false;
    };
    (0..pack.len()).all(|index| {
        let member = pack.by_index_raw(index).ok();
        let name = member.and_then(|member| Some(folded(&member.name().ok()?)));
        name.is_some_and(|name| !is_program(&name) && !is_of(SCRIPTS, place_and_ending(&name).1))
    })
}

/// A path as Windows reads it, which knows no case and drops dots and spaces
/// at the end of a name.
fn folded(path: &str) -> String {
    let names = path
        .split('/')
        .map(|name| name.trim_end_matches(['.', ' ']));
    names.collect::<Vec<_>>().join("/").to_lowercase()
}

/// The folder of the game a folded path leads into, and its ending.
fn place_and_ending(folded: &str) -> (&str, &str) {
    let (place, rest) = folded.split_once('/').unwrap_or(("", folded));
    let name = rest.rsplit('/').next().unwrap_or(rest);
    (
        place,
        name.rsplit_once('.').map_or("", |(_, ending)| ending),
    )
}

/// What goes in at `path`, if the file is part of a translation and a place
/// where one belongs. Of what a mod runs only the words do, into the pack's own
/// file at that place, which `there` reads.
fn taken(path: &str, bytes: Vec<u8>, there: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let folded = folded(path);
    let (place, ending) = place_and_ending(&folded);
    let is_acting = ACTING.iter().any(|acting| folded.contains(acting));
    if !PLACES.contains(&place) || is_program(path) || is_acting {
        return None;
    }
    let mut menus = MENUS.iter().filter_map(|menu| folded.split_once(menu));
    let menu = menus.next().map(|(_, file)| file);
    let is_shown = menu.is_some_and(|file| file.starts_with("assets/"));
    let goes_in = match ending {
        "js" | "ts" => return with_words_of(path, &there(path)?, &bytes),
        "zip" => PACKS.iter().any(|packs| folded.starts_with(packs)) && is_only_data(&bytes),
        "txt" if menu.is_some() && !is_shown => {
            return with_words_of(path, &there(path)?, &bytes);
        }
        "txt" | "md" if is_shown => true,
        _ if menu.is_some() => is_of(SHOWN, ending),
        _ => is_of(TEXTS, ending) || is_of(SHOWN, ending),
    };
    goes_in.then_some(bytes)
}

/// Where a file was to go and its kind, `mods/*.zip`. What else its path says
/// may be somebody's name.
fn outline(path: &str) -> String {
    const OTHERS: &[&str] = &[
        "",
        "mods",
        "coremods",
        "libraries",
        "versions",
        "saves",
        "shaderpacks",
    ];
    let folded = folded(path);
    let (place, ending) = place_and_ending(&folded);
    let is_known = PLACES.contains(&place) || OTHERS.contains(&place);
    let is_short = ending.len() <= 10 && ending.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let place = if is_known { place } else { "?" };
    format!("{place}/*.{}", if is_short { ending } else { "?" })
}

/// Some have packed the folder instead of what is in it: `overrides/config/…`.
fn wrapping(names: &[&str]) -> Option<String> {
    let top = names.first()?.split_once('/')?.0;
    let inside: Vec<&str> = names
        .iter()
        .map(|name| name.strip_prefix(top)?.strip_prefix('/'))
        .collect::<Option<_>>()?;
    let first = |name: &&str| {
        name.split('/')
            .next()
            .is_some_and(|name| PLACES.contains(&name))
    };
    (!PLACES.contains(&top) && inside.iter().any(first)).then(|| format!("{top}/"))
}

type Files = Vec<(String, Vec<u8>)>;

/// The files of a stranger's archive that may go into a pack, and the outlines
/// of those that may not. `there` reads what the pack has at a place.
pub(super) fn tidy(files: Files, there: impl Fn(&str) -> Option<Vec<u8>>) -> (Files, Vec<String>) {
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    let around = wrapping(&names).unwrap_or_default();
    let (mut ours, mut others) = (Files::with_capacity(files.len()), Vec::new());
    for (name, bytes) in files {
        let path = name.strip_prefix(&around).unwrap_or(&name);
        match taken(path, bytes, &there) {
            Some(bytes) => ours.push((path.to_owned(), bytes)),
            None => others.push(outline(path)),
        }
    }
    (ours, others)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use moru_core::archive::{NewMember, write_zip};
    use moru_core::mcmeta::surely_fits;

    use super::*;

    const QUESTS: &str = "config/ftbquests/quests/lang/en_us.snbt";

    struct Lab {
        folder: tempfile::TempDir,
    }

    impl Lab {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let game = folder.path().join("game");
            fs::create_dir_all(game.join("config/ftbquests/quests/lang")).unwrap();
            fs::create_dir_all(game.join("mods")).unwrap();
            fs::write(game.join(QUESTS), "{ quest.1: \"Dig\" }").unwrap();
            fs::write(
                game.join("options.txt"),
                "version:3465\nresourcePacks:[\"vanilla\",\"file/Pack.zip\"]\nlang:ko_kr\n",
            )
            .unwrap();
            Self { folder }
        }

        fn files(&self) -> SharedFiles {
            let folder = self.folder.path();
            SharedFiles::new(folder.join("game"), folder.join("shared"))
        }

        fn zip(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
            let members: Vec<_> = files
                .iter()
                .map(|(name, text)| NewMember {
                    name,
                    data: text.as_bytes(),
                    deflate: true,
                })
                .collect();
            let path = self.folder.path().join(name);
            fs::write(&path, write_zip(&members).unwrap()).unwrap();
            path
        }

        fn game(&self) -> BTreeMap<String, String> {
            fn walk(folder: &Path, root: &Path, all: &mut BTreeMap<String, String>) {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        walk(&path, root, all);
                    } else {
                        let name = path.strip_prefix(root).unwrap().to_string_lossy();
                        let bytes = fs::read(&path).unwrap();
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        all.insert(name.replace('\\', "/"), text);
                    }
                }
            }
            let game = self.folder.path().join("game");
            let mut all = BTreeMap::new();
            walk(&game, &game, &mut all);
            all
        }
    }

    #[test]
    fn it_goes_in_and_comes_out_without_a_trace() {
        let lab = Lab::new();
        let before = lab.game();
        let pack = lab.zip("Pack ko_kr.zip", &[("pack.mcmeta", "{}")]);
        let overrides = lab.zip(
            "o.zip",
            &[
                (QUESTS, "{ quest.1: \"파기\" }"),
                ("kubejs/assets/a/lang/ko_kr.json", "{}"),
            ],
        );
        let files = lab.files();
        assert!(!files.is_in());
        assert_eq!(files.take_out(None), Ok(None));
        let archives = Archives {
            resource_pack: Some(&pack),
            overrides: Some(&overrides),
            ..Archives::default()
        };
        let put = files.put(&archives, "1.20.1").unwrap();
        assert_eq!((put.files, put.is_on), (3, true));
        assert!(put.left_out.is_empty() && files.is_in());
        let there = lab.game();
        assert_eq!(there[QUESTS], "{ quest.1: \"파기\" }");
        assert_eq!(
            there["options.txt"],
            "version:3465\nresourcePacks:[\"vanilla\",\"file/Pack.zip\",\"file/Pack ko_kr.zip\"]\nlang:ko_kr\n\
             incompatibleResourcePacks:[\"file/Pack ko_kr.zip\"]\n"
        );
        // The next one takes its place, and what was there first is still known.
        let other = lab.zip("p.zip", &[(QUESTS, "{ quest.1: \"캐기\" }")]);
        let archives = Archives {
            overrides: Some(&other),
            ..Archives::default()
        };
        assert_eq!(files.put(&archives, "1.20.1").unwrap().files, 1);
        assert_eq!(lab.game()[QUESTS], "{ quest.1: \"캐기\" }");
        assert_eq!(files.take_out(None), Ok(Some(0)));
        let mut after = lab.game();
        // The list the game would write itself is left there, empty.
        let options = after.get_mut("options.txt").unwrap();
        *options = options.replace("incompatibleResourcePacks:[]\n", "");
        assert_eq!(after, before);
        assert!(!files.is_in());
    }

    /// The game leaves one that is on the list of those for another version out
    /// of its next start when it is for its own.
    #[test]
    fn only_a_pack_for_another_version_is_marked_as_one() {
        let lab = Lab::new();
        let marked = |format: u32, minecraft: &str| {
            let metadata = moru_core::mcmeta::pack_metadata(format, "");
            let pack = lab.zip("Pack ko_kr.zip", &[("pack.mcmeta", &metadata)]);
            let archives = Archives {
                resource_pack: Some(&pack),
                fits: surely_fits(&pack, minecraft),
                ..Archives::default()
            };
            assert!(lab.files().put(&archives, minecraft).unwrap().is_on);
            let options = lab.game()["options.txt"].clone();
            assert!(options.contains("\"file/Pack.zip\",\"file/Pack ko_kr.zip\"]"));
            lab.files().take_out(None).unwrap();
            options.contains("incompatibleResourcePacks:[\"file/Pack ko_kr.zip\"]")
        };
        assert!(!marked(15, "1.20.1"));
        assert!(marked(34, "1.20.1"));
        assert!(!marked(84, "26.1.2"));
        assert!(marked(84, "26.3"));
    }

    #[test]
    fn the_mark_of_an_earlier_moru_goes_from_ours_alone() {
        let lab = Lab::new();
        let options = lab.folder.path().join("game/options.txt");
        let unmarked = |format: u32| {
            let metadata = moru_core::mcmeta::pack_metadata(format, "");
            let pack = lab.zip("Pack ko_kr.zip", &[("pack.mcmeta", &metadata)]);
            let archives = Archives {
                resource_pack: Some(&pack),
                ..Archives::default()
            };
            lab.files().put(&archives, "1.20.1").unwrap();
            let marked = "version:3465\nresourcePacks:[\"vanilla\",\"file/Pack.zip\",\"file/Pack ko_kr.zip\"]\n\
                          incompatibleResourcePacks:[\"file/Pack.zip\",\"file/Pack ko_kr.zip\"]\nlang:ko_kr\n";
            fs::write(&options, marked).unwrap();
            let fits = |pack: &Path| surely_fits(pack, "1.20.1");
            lab.files().unmark(fits).unwrap();
            let is = fs::read_to_string(&options).unwrap();
            lab.files().take_out(None).unwrap();
            let was = marked.replace(",\"file/Pack ko_kr.zip\"]\nlang", "]\nlang");
            assert!(is == marked || is == was, "{is}");
            is == was
        };
        assert!(unmarked(15));
        assert!(!unmarked(34));
        // Nothing of ours is in there any more.
        lab.files().unmark(|_| panic!("nothing to ask")).unwrap();
    }

    #[test]
    fn a_game_in_another_language_is_set_to_that_of_the_translation() {
        let lab = Lab::new();
        let options = lab.folder.path().join("game/options.txt");
        fs::write(&options, "version:3465\nlang:en_us\n").unwrap();
        let pack = lab.zip("Pack ko_kr.zip", &[("pack.mcmeta", "{}")]);
        let archives = Archives {
            resource_pack: Some(&pack),
            language: Some("ko_kr"),
            ..Archives::default()
        };
        lab.files().put(&archives, "1.20.1").unwrap();
        assert!(lab.game()["options.txt"].contains("lang:ko_kr\n"));
        assert_eq!(lab.files().files(), ["resourcepacks/Pack ko_kr.zip"]);
        lab.files().take_out(None).unwrap();
        assert!(lab.game()["options.txt"].contains("lang:en_us\n"));
        assert!(lab.files().files().is_empty());
    }

    #[test]
    fn what_somebody_changed_since_stays() {
        let lab = Lab::new();
        let overrides = lab.zip("o.zip", &[(QUESTS, "{ quest.1: \"파기\" }")]);
        let archives = Archives {
            overrides: Some(&overrides),
            ..Archives::default()
        };
        lab.files().put(&archives, "1.20.1").unwrap();
        fs::write(lab.folder.path().join("game").join(QUESTS), "{ mine }").unwrap();
        assert_eq!(lab.files().take_out(None), Ok(Some(1)));
        assert_eq!(lab.game()[QUESTS], "{ mine }");
    }

    #[test]
    fn a_list_stays_as_it_is_once_a_world_knows_what_is_done_of_it() {
        let lab = Lab::new();
        let tasks = "config/lamps/tasks.txt";
        let english = "#The first night\nLight a lamp\nFeed the fire\n";
        let korean = "#첫날 밤\n등불 켜기\n불 지피기\n";
        let game = lab.folder.path().join("game");
        fs::create_dir_all(game.join("config/lamps")).unwrap();
        fs::write(game.join(tasks), english).unwrap();
        let known = game.join("saves/World/data/lamps.json");
        fs::create_dir_all(known.parent().unwrap()).unwrap();
        let put = |list: &str| {
            let quests = (QUESTS, "{ quest.1: \"파기\" }");
            let overrides = lab.zip("o.zip", &[(tasks, list), quests]);
            let archives = Archives {
                overrides: Some(&overrides),
                ..Archives::default()
            };
            lab.files().put(&archives, "1.20.1").unwrap().left_out
        };

        assert!(put(korean).is_empty());
        assert_eq!(lab.game()[tasks], korean);
        // Done while it was in Korean: that line stays, and any other can change.
        fs::write(&known, r#"["등불 켜기"]"#).unwrap();
        assert!(put(&korean.replace("등불 켜기", "등불을 켜요")).is_empty());
        assert_eq!(lab.game()[tasks], korean);
        let better = korean.replace("불 지피기", "불을 지펴요");
        assert!(put(&better).is_empty());
        assert_eq!(lab.game()[tasks], better);

        lab.files().take_out(None).unwrap();
        assert_eq!(lab.game()[tasks], english);
        fs::write(&known, r#"["Light a lamp"]"#).unwrap();
        assert_eq!(put(korean), [tasks]);
        assert_eq!(lab.game()[tasks], english);
    }

    #[test]
    fn only_a_translation_goes_in_and_only_where_one_belongs() {
        let lab = Lab::new();
        let before = lab.game();
        let own = [
            "Patchouli_Books/names.json",
            "config/fancymenu/locals/ko_kr.local",
            "config/openloader/resources/names.zip",
            "datapacks/quests.zip",
            "kubejs/assets/a/lang/ko_kr.json",
            "tacz/guns/assets/a/lang/ko_kr.json",
            "moru-world-datapacks/moru-translation/pack.mcmeta",
        ];
        let others = [
            "config/copies/config/fancymenu/customization/title.txt",
            "config/fancymenu/customization/title.txt",
            "config/fancymenu/schedule.json",
            "config/fancymenu/schedule.txt",
            "config/helper.zip",
            "config/tool.py",
            "coremods/a.json",
            "kubejs/client_scripts/names.js",
            "kubejs/config/common.properties",
            "Mods/1.12.2/helper.zip",
            "mods./helper.zip",
            "mods/helper.zip",
            "openloader/runs.zip",
            "options.txt",
            "saves/World/level.dat",
            "versions/1.21.1/1.21.1.json",
            "누구의 번역/읽어 주세요.txt",
        ];
        let packed = |name: &str| {
            let member = NewMember {
                name,
                data: b"{}",
                deflate: true,
            };
            write_zip(&[member]).unwrap()
        };
        let pack = packed("assets/a/lang/ko_kr.json");
        let runs = packed("data/a/kubejs/more.js");
        let member = |name: &&'static str| NewMember {
            name,
            data: match *name {
                "openloader/runs.zip" => &runs,
                name if name.ends_with(".zip") => &pack,
                _ => b"{}",
            },
            deflate: true,
        };
        let files: Vec<_> = own.iter().chain(&others).map(member).collect();
        let overrides = lab.folder.path().join("o.zip");
        fs::write(&overrides, write_zip(&files).unwrap()).unwrap();
        let archives = Archives {
            overrides: Some(&overrides),
            ..Archives::default()
        };
        let put = lab.files().put(&archives, "1.21.1").unwrap();
        assert_eq!(
            put.left_out,
            [
                "mods/*.zip",
                "config/*.txt",
                "config/*.txt",
                "config/*.json",
                "config/*.txt",
                "config/*.zip",
                "config/*.py",
                "coremods/*.json",
                "kubejs/*.js",
                "kubejs/*.properties",
                "mods/*.zip",
                "mods/*.zip",
                "openloader/*.zip",
                "/*.txt",
                "saves/*.dat",
                "versions/*.json",
                "?/*.txt",
            ]
        );
        let mut there = lab.game();
        for name in &own[..6] {
            assert!(there.remove(*name).is_some(), "{name}");
        }
        assert_eq!(there, before);
    }

    const SCRIPT: &str = "kubejs/startup_scripts/names.js";
    const NAMES: &str =
        "onEvent('item.registry', event => {\n  event.create('a').displayName('Axe')\n})";

    #[test]
    fn a_script_says_other_words_and_does_nothing_else() {
        let put = |text: &str| {
            let lab = Lab::new();
            let place = lab.folder.path().join("game").join(SCRIPT);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(&place, NAMES).unwrap();
            let overrides = lab.zip("o.zip", &[(SCRIPT, text), ("config/a.json", "{}")]);
            let archives = Archives {
                overrides: Some(&overrides),
                ..Archives::default()
            };
            lab.files().put(&archives, "1.18.2").unwrap();
            fs::read_to_string(&place).unwrap()
        };
        let korean = NAMES.replace("Axe", "도끼");
        assert_eq!(put(&korean), korean);
        assert_eq!(put(&korean.replace('\n', "\r\n")), korean);
        let does_more = korean.replace("displayName", "maxStackSize(1).displayName");
        assert_eq!(put(&does_more), NAMES);
        assert_eq!(put(&korean.replace("'도끼'", "`${more()}`")), NAMES);
        // Words that end before their quote does, or go on in the next line.
        for words in [
            "도끼'); more('",
            "도끼\\\\'); more('",
            "도끼\n",
            "도끼\u{2028}",
        ] {
            assert_eq!(put(&NAMES.replace("Axe", words)), NAMES, "{words:?}");
        }
    }

    #[test]
    fn a_menu_says_other_words_and_does_nothing_else() {
        let menu = "config/fancymenu/customization/title.txt";
        let english = "type = fancymenu_layout\n\nelement {\n  element_type = custom_button\n  \
                       label = Play\n  value = /say Hi\n}\n";
        let put = |text: &str| {
            let lab = Lab::new();
            let place = lab.folder.path().join("game").join(menu);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(&place, english).unwrap();
            let overrides = lab.zip("o.zip", &[(menu, text), ("config/a.json", "{}")]);
            let archives = Archives {
                overrides: Some(&overrides),
                ..Archives::default()
            };
            lab.files().put(&archives, "1.20.1").unwrap();
            fs::read_to_string(&place).unwrap()
        };
        let korean = english.replace("Play", "놀기");
        assert_eq!(put(&korean), korean);
        assert_eq!(put(&korean.replace("/say Hi", "/say Ho")), english);
        assert_eq!(put(&format!("{korean}more {{\n}}\n")), english);
    }

    #[test]
    fn a_script_of_another_version_of_the_pack_stays_out_alone() {
        let lab = Lab::new();
        let other = "kubejs/startup_scripts/tools.js";
        let newer = NAMES.replace("create('a')", "create('b')");
        let game = lab.folder.path().join("game");
        fs::create_dir_all(game.join("kubejs/startup_scripts")).unwrap();
        fs::write(game.join(SCRIPT), NAMES).unwrap();
        fs::write(game.join(other), &newer).unwrap();
        let korean = NAMES.replace("Axe", "도끼");
        let files = [
            (SCRIPT, &*korean),
            (other, &*korean),
            ("config/a.json", "{}"),
        ];
        let overrides = lab.zip("o.zip", &files);
        let archives = Archives {
            overrides: Some(&overrides),
            ..Archives::default()
        };
        let put = lab.files().put(&archives, "1.18.2").unwrap();
        assert_eq!(
            (put.files, put.left_out),
            (2, vec!["kubejs/*.js".to_owned()])
        );
        let there = lab.game();
        assert_eq!((&there[SCRIPT], &there[other]), (&korean, &newer));
    }

    #[test]
    fn no_program_goes_in_and_a_folder_around_it_all_is_no_matter() {
        let lab = Lab::new();
        let overrides = lab.zip(
            "o.zip",
            &[
                ("overrides/config/a.json", "{}"),
                ("overrides/kubejs/assets/a/lang/ko_kr.json", "{}"),
                ("overrides/mods/helper.jar", "PK"),
                ("overrides/mods/off.JAR.disabled", "PK"),
                ("overrides/config/run.bat ", "x"),
                ("overrides/lib/a.so.1", "x"),
                ("overrides/읽어 주세요.url", "x"),
            ],
        );
        let archives = Archives {
            overrides: Some(&overrides),
            ..Archives::default()
        };
        let put = lab.files().put(&archives, "1.21.1").unwrap();
        assert_eq!((put.files, put.left_out.len()), (2, 5));
        let there = lab.game();
        assert!(there.contains_key("config/a.json"));
        assert!(there.contains_key("kubejs/assets/a/lang/ko_kr.json"));
        assert!(there.keys().all(|name| !name.starts_with("mods/")));
        // One with nothing else in it leaves nothing behind.
        let bad = lab.zip("b.zip", &[("mods/helper.jar", "PK")]);
        let archives = Archives {
            overrides: Some(&bad),
            ..Archives::default()
        };
        let lab = Lab::new();
        assert!(matches!(
            lab.files().put(&archives, "1.21.1"),
            Err(NotPut::Failed(_))
        ));
        assert!(!lab.files().is_in());
    }

    #[test]
    fn a_world_made_later_misses_them_until_they_go_in_again() {
        let lab = Lab::new();
        let game = lab.folder.path().join("game");
        let world = |name: &str| {
            let world = game.join("saves").join(name);
            fs::create_dir_all(&world).unwrap();
            fs::write(world.join("level.dat"), "a world").unwrap();
        };
        let overrides = lab.zip(
            "overrides.zip",
            &[
                ("moru-world-datapacks/moru-translation/pack.mcmeta", "{}"),
                (QUESTS, "{ quest.1: \"파기\" }"),
            ],
        );
        let archives = Archives {
            overrides: Some(&overrides),
            ..Archives::default()
        };
        let files = lab.files();
        assert!(!files.misses_a_world());
        // Also where there was no world at all.
        files.put(&archives, "1.20.1").unwrap();
        assert!(!files.misses_a_world());
        world("Alpha");
        assert!(files.misses_a_world());
        files.put(&archives, "1.20.1").unwrap();
        assert!(!files.misses_a_world());
        world("Beta");
        assert!(files.misses_a_world());
        files.take_out(None).unwrap();
        assert!(!files.misses_a_world());
    }
}
