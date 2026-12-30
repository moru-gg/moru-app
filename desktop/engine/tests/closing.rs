//! A game that somebody wants closed may take as long as it needs, and nobody but he himself ends it before that.
// What stands in for a game is found by its name, as on Linux.
#![cfg(target_os = "linux")]

mod apart;

use std::{fs, os::unix::fs::symlink, process::Command};

use gpui::{AppContext as _, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Closing, Language};
use moru_launcher::{Config, Instance, Launcher, LoaderKind, LoaderVersion, Version};
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// It hears that it should close, and has other things to do.
const GAME: &str = "trap '' TERM; while true; do sleep 0.05; done";

#[test]
fn a_game_that_does_not_close_is_left_to_the_person() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_game_that_goes_on", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_game_that_goes_on(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let launcher = Launcher::new(Config {
        curseforge: Some(NOWHERE.to_owned()),
        sites: Some(NOWHERE.to_owned()),
        words: Some(NOWHERE.to_owned()),
        ..Config::new(folder.join("moru"), "test")
    });
    let launcher = launcher.unwrap();
    let version = Version {
        game: "1.20.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.16.9".to_owned(),
        }),
    };
    let pack = Instance::new("Played", &version).unwrap();
    let saved = Runtime::new().unwrap().block_on(launcher.save(&pack));
    saved.unwrap();

    let (java, there) = (folder.join("java"), launcher.game_folder(&pack));
    symlink("/bin/sh", &java).unwrap();
    fs::create_dir_all(&there).unwrap();
    let mut game = Command::new(java);
    let game = game.args(["-c", GAME]).current_dir(there);
    let mut game = game.spawn().unwrap();

    let kept = Kept::read(&folder.join("moru"));
    let engine = cx.update(|cx| cx.new(|cx| Engine::new(launcher, kept, cx)));
    let is_on = || {
        engine.read_with(cx, |engine, _| {
            let pack = engine.pack(&pack.id);
            pack.is_some_and(|pack| pack.phase.is_on())
        })
    };
    let closing = || engine.read_with(cx, |engine, _| engine.pack(&pack.id).unwrap().closing);
    apart::until(cx, is_on).expect("the game is seen");
    assert_eq!(closing(), None);

    cx.update(|cx| engine.update(cx, |engine, cx| engine.stop(&pack.id, cx)));
    assert_eq!(closing(), Some(Closing::Asked));
    apart::until(cx, || closing() == Some(Closing::Stays)).expect("he is told that it goes on");
    assert!(game.try_wait().unwrap().is_none());

    engine.read_with(cx, |engine, _| engine.stop_by_force(&pack.id));
    apart::until(cx, || !is_on()).expect("it is over");
    assert_eq!(closing(), None);
    assert!(!game.wait().unwrap().success());
}
