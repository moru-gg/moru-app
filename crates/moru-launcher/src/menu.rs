//! What a pack shows behind its title: the picture its maker chose for that in
//! FancyMenu, or else a panorama in place of the game's own. And the icon that
//! some bring along.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use moru_core::archive::Archive;
use moru_core::lock::hash;
use rayon::prelude::*;

use crate::Launcher;
use crate::download::worker;
use crate::files::{self, inside};
use crate::instance::Instance;
use crate::pack::is_mod;
use crate::settings::options;

const FANCY: &str = "config/fancymenu";
const PANORAMA: &str = "minecraft/textures/gui/title/background/panorama_0.png";
/// What is [`Noted`] of a pack, beside its record.
const NOTE: &str = "menu.json";
/// Beyond that it is no picture of a menu.
const MOST: u64 = 64 * 1024 * 1024;
/// A smaller one is there to hide what the game shows.
const LEAST: u32 = 256;

/// What packs call their icon.
const ICONS: [&str; 9] = [
    "icon",
    "pack_icon",
    "packicon",
    "modpack_icon",
    "modpackicon",
    "modpack",
    "pack",
    "logo",
    "icon_256x256",
];
/// A smaller one looks like nothing where packs are shown.
const LEAST_ICON: u32 = 64;

/// What the title screen was called over the years.
const TITLE: [&str; 5] = [
    "title_screen",
    "net.minecraft.client.gui.screens.TitleScreen",
    "net.minecraft.class_442",
    "net.minecraft.client.gui.screen.MainMenuScreen",
    "net.minecraft.client.gui.GuiMainMenu",
];

impl Launcher {
    /// The picture a pack shows behind its title screen, as its maker made
    /// it: a PNG or a JPEG. None when that is the game's own.
    pub async fn menu_picture(&self, instance: &Instance) -> Option<Vec<u8>> {
        let game = self.game_folder(instance);
        let note = self.home(&instance.id).ok()?.join(NOTE);
        let look = move || of_layouts(&game, &note).or_else(|| asset(&game, &note, PANORAMA));
        worker(look).await
    }

    /// The icon that a pack has among its own files, for its window or its
    /// menu.
    pub async fn own_icon(&self, instance: &Instance) -> Option<PathBuf> {
        let game = self.game_folder(instance);
        worker(move || icon_in(&game)).await
    }
}

/// What lies nearest to the pack's own folder is the likeliest.
fn icon_in(game: &Path) -> Option<PathBuf> {
    let top = fs::read_dir(game).into_iter().flatten().flatten();
    let top = top.filter_map(|entry| entry.file_name().into_string().ok());
    let below = files::all_in(&game.join("config")).into_iter();
    let mut all: Vec<_> = top
        .chain(below.map(|name| format!("config/{name}")))
        .filter(|name| is_icon(name))
        .collect();
    all.sort_by_key(|name| (name.matches('/').count(), rank(name)));
    let mut all = all.iter().map(|name| game.join(name));
    all.find(|path| is_square(path))
}

/// Its place among [`ICONS`].
fn rank(name: &str) -> Option<usize> {
    let name = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    let name = name.strip_suffix(".png")?;
    ICONS.iter().position(|icon| *icon == name)
}

fn is_icon(name: &str) -> bool {
    rank(name).is_some()
}

/// Whether a PNG is as wide as high, or nearly.
fn is_square(path: &Path) -> bool {
    let mut start = [0; 24];
    let read = fs::File::open(path).and_then(|mut file| file.read_exact(&mut start));
    if read.is_err() || !start.starts_with(b"\x89PNG\r\n\x1a\n") {
        return false;
    }
    let [width, height] = [16, 20].map(|at| {
        let side = start[at..at + 4].try_into().expect("four of 24 bytes");
        u32::from_be_bytes(side)
    });
    width.min(height) >= LEAST_ICON && width.abs_diff(height) * 10 <= width
}

/// FancyMenu's layouts, in a format of its own: `element {`, a line for each
/// setting, `}`.
pub(crate) fn layouts(game: &Path) -> Vec<String> {
    let folder = game.join(FANCY).join("customization");
    let names = files::all_in(&folder).into_iter();
    let texts = names
        .filter(|name| name.ends_with(".txt"))
        .filter_map(|name| fs::read(folder.join(name)).ok());
    texts
        .map(|text| String::from_utf8_lossy(&text).into_owned())
        .collect()
}

pub(crate) fn blocks(layout: &str) -> impl Iterator<Item = &str> {
    layout.split("\n}")
}

pub(crate) fn value<'b>(block: &'b str, key: &str) -> Option<&'b str> {
    let mut lines = block.lines().filter_map(|line| line.split_once('='));
    let (_, value) = lines.find(|(known, _)| known.trim() == key)?;
    Some(value.trim()).filter(|value| !value.is_empty())
}

fn of_layouts(game: &Path, note: &Path) -> Option<Vec<u8>> {
    let mut layouts = layouts(game);
    let about = |layout: &str| -> Option<String> {
        let mut blocks = blocks(layout);
        let block = blocks.find(|block| value(block, "identifier").is_some())?;
        Some(block.to_owned())
    };
    layouts.retain(|layout| {
        about(layout).is_some_and(|about| {
            value(&about, "identifier").is_some_and(|name| TITLE.contains(&name))
                && value(&about, "is_enabled") != Some("false")
        })
    });
    // One for the case that a mod is missing is not what the pack looks like.
    layouts.sort_by_key(|layout| {
        about(layout).is_some_and(|about| about.contains("[requirement_mode:if_not]"))
    });
    layouts.iter().find_map(|layout| {
        blocks(layout)
            .filter(|block| value(block, "show_background") != Some("false"))
            .find_map(|block| background(game, note, block))
    })
}

/// What a block shows, if it is one for the background: the first are of
/// FancyMenu 3, the others of FancyMenu 2.
fn background(game: &Path, note: &Path, block: &str) -> Option<Vec<u8>> {
    let one_of = |key: &str| value(block, key).and_then(|way| picture(game, note, way));
    let kind = value(block, "background_type").or_else(|| value(block, "action"))?;
    match kind {
        "image" => one_of("image_path").or_else(|| one_of("fallback_path")),
        "slideshow" => first_of(game, "slideshows", value(block, "slideshow_name")?),
        "panorama" => first_of(game, "panoramas", value(block, "panorama_name")?),
        "texturizebackground" => one_of("path"),
        "setbackgroundslideshow" => first_of(game, "slideshows", value(block, "name")?),
        "setbackgroundpanorama" => first_of(game, "panoramas", value(block, "name")?),
        _ => None,
    }
}

/// The first picture of a slideshow or a panorama, which goes by the name in
/// its settings and not by that of its folder.
fn first_of(game: &Path, kind: &str, name: &str) -> Option<Vec<u8>> {
    let all = fs::read_dir(game.join(FANCY).join(kind)).ok()?;
    let mut folders = all.flatten().map(|entry| entry.path());
    let folder = folders.find(|folder| {
        let settings = fs::read(folder.join("properties.txt")).unwrap_or_default();
        let settings = String::from_utf8_lossy(&settings);
        settings
            .split(['{', '}'])
            .any(|block| value(block, "name") == Some(name))
    })?;
    let pictures = files::all_in(&folder).into_iter();
    let mut pictures = pictures.filter(|name| is_picture(name) && !name.contains("overlay"));
    pictures.find_map(|name| read(&folder.join(name)))
}

/// A picture as FancyMenu points to it: a file of the game's folder, or one
/// that a mod or a resource pack has.
fn picture(game: &Path, note: &Path, way: &str) -> Option<Vec<u8>> {
    if let Some(name) = way.strip_prefix("[source:location]") {
        return asset(game, note, &name.replacen(':', "/", 1));
    }
    let way = way.strip_prefix("[source:local]").unwrap_or(way);
    let way = way.trim_start_matches(['/', '\\']).replace('\\', "/");
    let path = inside(game, &way).ok()?;
    if way.to_ascii_lowercase().ends_with(".fma") {
        // FancyMenu's own animations: an archive with a picture for each step.
        let mut first = ["frames/0.png", "frames/1.png"].iter();
        return first.find_map(|name| of_pack(&path, name).ok()?);
    }
    is_picture(&way).then(|| read(&path)).flatten()
}

fn is_picture(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"]
        .iter()
        .any(|kind| name.ends_with(kind))
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let size = path.metadata().ok()?.len();
    (size <= MOST)
        .then(|| fs::read(path).ok())
        .flatten()
        .filter(|bytes| is_shown(bytes))
}

/// Whether it is a picture at all, and large enough for one.
fn is_shown(bytes: &[u8]) -> bool {
    let is_jpeg = bytes.starts_with(&[0xff, 0xd8]);
    let width = bytes
        .starts_with(b"\x89PNG\r\n\x1a\n")
        .then(|| bytes.get(16..20))
        .flatten()
        .and_then(|width| width.try_into().ok())
        .map(u32::from_be_bytes);
    is_jpeg || width.is_some_and(|width| width >= LEAST)
}

/// A file that the game would take from its resources, from whoever comes
/// first there: the pack's scripts, the resource packs that are on, the mods.
fn asset(game: &Path, note: &Path, name: &str) -> Option<Vec<u8>> {
    // Resource Loader's folder, from before there were scripts.
    if let Some(found) = read(&game.join("resources").join(name)) {
        return Some(found);
    }
    let name = format!("assets/{name}");
    let settings = fs::read_to_string(game.join(options::FILE)).unwrap_or_default();
    let packs = options::packs(&settings).into_iter().rev().map(|pack| {
        let folder = game.join("resourcepacks");
        folder.join(pack.strip_prefix("file/").unwrap_or(&pack))
    });
    let always = [
        "config/openloader/resources",
        "config/openloader/packs",
        "config/paxi/resourcepacks",
        "global_packs/required_resources",
    ];
    let always = always.iter().flat_map(|folder| {
        let all: BTreeSet<PathBuf> = fs::read_dir(game.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        all
    });
    let scripts = std::iter::once(game.join("kubejs"));
    let mut folders = scripts.chain(packs).chain(always);
    let found = folders.find_map(|pack| of_pack(&pack, &name).ok()?);
    found.or_else(|| of_mods(&game.join("mods"), note, &name))
}

/// A number that changes with the mods, and by the name of a picture which of
/// them has it, or that none does.
type Noted = (u64, BTreeMap<String, Option<String>>);

/// From the first mod that has it. There are hundreds, so they are only opened
/// again when one was added, changed or taken out.
fn of_mods(mods: &Path, note: &Path, name: &str) -> Option<Vec<u8>> {
    let mut jars = files::all_in(mods);
    jars.retain(|jar| is_mod(&format!("mods/{jar}")));
    let about = |jar: &String| {
        let about = mods.join(jar).metadata().ok()?;
        Some((about.len(), about.modified().ok()?))
    };
    let all: Vec<_> = jars.iter().map(|jar| (jar, about(jar))).collect();
    let now = hash(format!("{all:?}").as_bytes());
    let noted = files::read_json::<Noted>(note).ok();
    let mut whose = noted.filter(|(then, _)| *then == now).unwrap_or_default().1;
    if let Some(jar) = whose.get(name) {
        return of_pack(&mods.join(jar.as_ref()?), name).ok()?;
    }
    let is_sure = AtomicBool::new(true);
    let found = jars.into_par_iter().find_map_first(|jar| {
        let found = of_pack(&mods.join(&jar), name);
        // One that is held at the moment, as by a virus scanner, may have it.
        let is_held = |error: &io::Error| error.raw_os_error().is_some();
        is_sure.fetch_and(!found.as_ref().is_err_and(is_held), Relaxed);
        Some((jar, found.ok()??))
    });
    let (jar, bytes) = found.unzip();
    if is_sure.into_inner() {
        whose.insert(name.to_owned(), jar);
        // It makes no folder: the pack may have been thrown away meanwhile.
        let _ = serde_json::to_vec(&(now, whose)).map(|noted| fs::write(note, noted));
    }
    bytes
}

fn of_pack(pack: &Path, name: &str) -> io::Result<Option<Vec<u8>>> {
    if pack.is_dir() {
        return Ok(read(&pack.join(name)));
    }
    let bytes = Archive::open(pack)?.read_capped(name, MOST)?;
    Ok(bytes.filter(|bytes| is_shown(bytes)))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::Config;
    use crate::fake::zipped;
    use crate::setup::Version;

    /// Enough of a PNG to be told from others.
    fn png(width: u32, mark: u8) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.push(mark);
        bytes
    }

    fn layout(about: &str, background: &str) -> String {
        format!(
            "type = fancymenu_layout\n\nlayout-meta {{\n  {about}\n}}\n\n\
             menu_background {{\n  background_type = image\n  show_background = false\n\
             \x20 image_path = [source:local]/config/fancymenu/assets/other.png\n}}\n\n\
             menu_background {{\n  {background}\n}}\n"
        )
    }

    #[tokio::test]
    async fn the_icon_of_a_pack_is_square_and_near_its_top() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(Config::new(folder.path(), "test")).unwrap();
        let instance = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        let game = launcher.game_folder(&instance);
        let write = |name: &str, width: u32, height: u32| {
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            bytes.extend(width.to_be_bytes());
            bytes.extend(height.to_be_bytes());
            files::write(&game.join(name), &bytes).unwrap();
        };
        assert_eq!(launcher.own_icon(&instance).await, None);
        // A title is wide, and a mod's own icon isn't the pack's.
        write("config/fancymenu/assets/logo.png", 900, 200);
        write("config/some_mod/other.png", 256, 256);
        write("config/tiny/icon.png", 16, 16);
        assert_eq!(launcher.own_icon(&instance).await, None);
        write("config/fancymenu/assets/icon.png", 256, 256);
        let icon = launcher.own_icon(&instance).await.unwrap();
        assert!(icon.ends_with("config/fancymenu/assets/icon.png"));
        write("icon.png", 128, 128);
        let icon = launcher.own_icon(&instance).await.unwrap();
        assert_eq!(icon, game.join("icon.png"));
    }

    #[tokio::test]
    async fn a_pack_has_the_picture_of_its_title_screen() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(Config::new(folder.path(), "test")).unwrap();
        let instance = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        let game = launcher.game_folder(&instance);
        let write = |name: &str, bytes: &[u8]| files::write(&game.join(name), bytes).unwrap();
        assert_eq!(launcher.menu_picture(&instance).await, None);

        // A mod's panorama, one that only hides the game's, and a pack that
        // is on.
        let panorama = format!("assets/{PANORAMA}");
        write("mods/a.jar", &zipped(&[(&panorama, &png(1024, 1))]));
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1024, 1)));
        write(
            "resourcepacks/Off.zip",
            &zipped(&[(&panorama, &png(1024, 2))]),
        );
        write(
            "resourcepacks/Small.zip",
            &zipped(&[(&panorama, &png(16, 3))]),
        );
        write(
            "options.txt",
            b"resourcePacks:[\"vanilla\",\"file/On\",\"file/Small.zip\"]\n",
        );
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1024, 1)));
        write(&format!("resourcepacks/On/{panorama}"), &png(1024, 4));
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1024, 4)));

        // The layout for who lacks a mod, and that for everybody else.
        let layouts = "config/fancymenu/customization";
        let missing = "identifier = title_screen\n  [loading_requirement:is_mod_loaded][requirement_mode:if_not][req_id:1] = a";
        let image = "background_type = image\n  image_path = [source:local]/config/fancymenu/assets/moving.fma\n  fallback_path = [source:local]/config/fancymenu/assets/still.png";
        write("config/fancymenu/assets/other.png", &png(1920, 5));
        write("config/fancymenu/assets/still.png", &png(1920, 6));
        write(
            &format!("{layouts}/a.txt"),
            layout(missing, image).as_bytes(),
        );
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1920, 6)));
        let frames = zipped(&[("metadata.json", b"{}"), ("frames/1.png", &png(1600, 8))]);
        write("config/fancymenu/assets/moving.fma", &frames);
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1600, 8)));
        let show = "background_type = slideshow\n  show_background = true\n  slideshow_name = main";
        write(
            "config/fancymenu/slideshows/MM/properties.txt",
            b"type = slideshow\n\nslideshow-meta {\n  name = main\n  x = 0\n}",
        );
        write("config/fancymenu/slideshows/MM/images/1.png", &png(2560, 7));
        write(
            &format!("{layouts}/b.txt"),
            layout("identifier = title_screen", show).as_bytes(),
        );
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(2560, 7)));

        // As FancyMenu 2 wrote it.
        fs::remove_dir_all(game.join(layouts)).unwrap();
        let old = "type = menu\n\ncustomization-meta {\n  identifier = net.minecraft.client.gui.screens.TitleScreen\n}\n\n\
                   customization {\n  path = config/fancymenu/assets/other.png\n  action = texturizebackground\n}\n";
        write(&format!("{layouts}/old.txt"), old.as_bytes());
        assert_eq!(launcher.menu_picture(&instance).await, Some(png(1920, 5)));
    }

    /// A pack and its mods, each put there with a picture and an age.
    struct Modded {
        launcher: Launcher,
        instance: Instance,
        _folder: tempfile::TempDir,
    }

    impl Modded {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            Self {
                launcher: Launcher::new(Config::new(folder.path(), "test")).unwrap(),
                instance: Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap(),
                _folder: folder,
            }
        }

        fn jar(&self, name: &str) -> PathBuf {
            let game = self.launcher.game_folder(&self.instance);
            game.join("mods").join(name)
        }

        /// As long with a panorama as with another picture.
        fn put(&self, jar: &str, has_panorama: bool, mark: u8, age: u64) {
            let picture = match has_panorama {
                true => format!("assets/{PANORAMA}"),
                false => format!("assets/{PANORAMA}").replace("_0", "_1"),
            };
            let path = self.jar(jar);
            files::write(&path, &zipped(&[(&picture, &png(1024, mark))])).unwrap();
            let file = fs::File::options().write(true).open(path).unwrap();
            let written = SystemTime::UNIX_EPOCH + Duration::from_secs(age);
            file.set_modified(written).unwrap();
        }

        /// By its mark, whose panorama is shown.
        async fn shown(&self) -> Option<u8> {
            let picture = self.launcher.menu_picture(&self.instance).await;
            picture.and_then(|picture| picture.last().copied())
        }
    }

    #[tokio::test]
    async fn mods_that_were_looked_through_are_not_opened_again() {
        let pack = Modded::new();
        pack.put("a.jar", false, 1, 100);
        pack.put("b.jar", false, 2, 100);
        assert_eq!(pack.shown().await, None);
        // It has one now and still looks the same, so nobody has looked into it.
        pack.put("b.jar", true, 2, 100);
        assert_eq!(pack.shown().await, None);
        // The same where one of them has it: only that one is opened.
        pack.put("c.jar", true, 3, 100);
        assert_eq!(pack.shown().await, Some(2));
        pack.put("a.jar", true, 1, 100);
        assert_eq!(pack.shown().await, Some(2));
    }

    #[tokio::test]
    async fn mods_are_looked_through_again_when_one_of_them_is_another() {
        let pack = Modded::new();
        pack.put("b.jar", false, 1, 100);
        assert_eq!(pack.shown().await, None);
        pack.put("c.jar", true, 2, 100);
        assert_eq!(pack.shown().await, Some(2));
        pack.put("a.jar", true, 3, 100);
        assert_eq!(pack.shown().await, Some(3));
        fs::remove_file(pack.jar("a.jar")).unwrap();
        assert_eq!(pack.shown().await, Some(2));
        pack.put("b.jar", true, 4, 200);
        assert_eq!(pack.shown().await, Some(4));

        // One that could not be opened for a moment may have had it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let allow = |mode| {
                let mode = fs::Permissions::from_mode(mode);
                fs::set_permissions(pack.jar("b.jar"), mode).unwrap();
            };
            pack.put("b.jar", true, 5, 300);
            allow(0o000);
            assert_eq!(pack.shown().await, Some(2));
            allow(0o644);
            assert_eq!(pack.shown().await, Some(5));
        }
    }
}
