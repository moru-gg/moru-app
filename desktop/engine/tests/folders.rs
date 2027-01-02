//! Which folder the system is asked to show. Windows looks for a program of that name as well, and a pack may bring one.

mod apart;

use std::{fs, path::MAIN_SEPARATOR};

use gpui::{AppContext as _, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Folder, Language};
use moru_launcher::{Config, Instance, Launcher, Version};
use moru_pack::data::Act;
use moru_settings::data::Act as OnSettings;
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

#[test]
fn a_folder_is_opened_as_a_folder() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("somebody_opens_folders", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn somebody_opens_folders(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let root = folder.join("moru");
    let config = Config {
        sites: Some(NOWHERE.to_owned()),
        ..Config::new(&root, "test")
    };
    let launcher = Launcher::new(config).unwrap();
    let pack = Instance::new("Tales", &Version::vanilla("1.21.1")).unwrap();
    Runtime::new()
        .unwrap()
        .block_on(launcher.save(&pack))
        .unwrap();
    let game = launcher.game_folder(&pack);
    // Its own folders are only made when somebody wants to see them.
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::write(game.join("mods.bat"), "").unwrap();

    let (engine, page, settings) = cx.update(|cx| {
        moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
        let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
        let page = moru_engine::pack(&engine, cx);
        let settings = moru_engine::settings(&engine, cx);
        (engine, page, settings)
    });
    let knows_packs = || engine.read_with(cx, |engine, _| engine.knows_packs());
    apart::until(cx, knows_packs).unwrap();

    let is_opened = |wanted: &std::path::Path| {
        let opened = || cx.platform().opened_path().unwrap_or_default();
        apart::until(cx, || opened() == wanted).unwrap();
        // A path is the same with an end and without, as far as `==` goes.
        let opened = opened();
        assert!(opened.is_dir() && opened.to_str().unwrap().ends_with(MAIN_SEPARATOR));
    };
    for folder in Folder::ALL {
        page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&pack.id, Act::OpenFolder(folder)))
        });
        is_opened(&game.join(folder.name()));
    }
    settings.update(&mut cx.clone(), |settings, cx| {
        settings.act(cx, |settings| settings.act(OnSettings::OpenFolder))
    });
    is_opened(&root);
}
