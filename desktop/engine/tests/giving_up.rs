//! Somebody begins to bring a pack to another version, and leaves it at that: the pack is as it was.

mod apart;

use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    thread,
};

use gpui::{AppContext as _, TestAppContext};
use moru_core::archive::{NewMember, write_zip};
use moru_engine::{Engine, Kept};
use moru_frame::Language;
use moru_launcher::{CancellationToken, Config, Instance, Launcher, SHARED, Version, Worlds};
use moru_pack::data::Act;
use moru_ui::Tone;
use serde_json::json;
use tokio::runtime::Runtime;

const GAME: &str = "1.21.1";
/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";
/// What moru.gg calls the translation.
const TRANSLATION: &str = "11111111-1111-4111-8111-111111111111";

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let members = files.iter().map(|(name, text)| NewMember {
        name,
        data: text.as_bytes(),
        deflate: true,
    });
    write_zip(&members.collect::<Vec<_>>()).unwrap()
}

/// Stands in for moru.gg, and has the resource pack of that translation and nothing else.
fn moru_gg() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let pack = zip(&[
        (
            "pack.mcmeta",
            r#"{"pack": {"pack_format": 34, "description": "x"}}"#,
        ),
        (
            "assets/tales/lang/ko_kr.json",
            r#"{"item.tales.quill": "깃펜"}"#,
        ),
    ]);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            answer(stream, &pack);
        }
    });
    address
}

fn answer(mut stream: TcpStream, pack: &[u8]) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let asked = |what: &str| question.contains(what);
    let (head, bytes) = if asked("/stored/pack") {
        ("200 OK", pack)
    } else if asked("kind=resource_pack") {
        ("302 Found\r\nlocation: /stored/pack", &[][..])
    } else {
        ("404 Not Found", &[][..])
    };
    let head = format!(
        "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(&[head.as_bytes(), bytes].concat()).ok();
}

#[test]
fn a_pack_has_its_translation_back_when_another_version_is_given_up() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_version_that_never_comes", folder.path(), &moru_gg());
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_version_that_never_comes(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let root = folder.join("moru");
    let config = Config {
        sites: Some(NOWHERE.to_owned()),
        ..Config::new(&root, "test")
    };
    let launcher = Launcher::new(config).unwrap();
    let pack = Instance::new("Tales", &Version::vanilla(GAME)).unwrap();
    let missing = json!({
        "path": "mods/more.jar", "hashes": { "sha1": "0".repeat(40) }, "fileSize": 7,
        "downloads": [format!("{NOWHERE}/more.jar")],
    });
    let next = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "2.0", "name": "Tales",
        "files": [missing], "dependencies": { "minecraft": GAME },
    });
    let file = folder.join("Tales 2.0.mrpack");
    fs::write(&file, zip(&[("modrinth.index.json", &next.to_string())])).unwrap();
    Runtime::new().unwrap().block_on(async {
        launcher.save(&pack).await.unwrap();
        let never = CancellationToken::new();
        let next = launcher.open_file(&file, &never).await.unwrap();
        let change = launcher.begin_change(&pack.id, &next, Worlds::AsTheyAre);
        change.await.unwrap();
    });
    let tales = zip(&[
        ("fabric.mod.json", r#"{"id": "tales", "version": "1"}"#),
        (
            "assets/tales/lang/en_us.json",
            r#"{"item.tales.quill": "Quill"}"#,
        ),
    ]);
    let mods = launcher.game_folder(&pack).join("mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("tales.jar"), tales).unwrap();
    // While another version is on its way, the translation is out.
    let note = json!({ "id": TRANSLATION, "language": "ko_kr", "has_resource_pack": true });
    let shared = launcher.home(&pack.id).unwrap().join(SHARED);
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("note.json"), note.to_string()).unwrap();

    let (engine, page) = cx.update(|cx| {
        moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
        let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
        let page = moru_engine::pack(&engine, cx);
        (engine, page)
    });
    let until_korean = |lines: usize| {
        apart::until(cx, || {
            let tally = engine.read_with(cx, |engine, _| engine.tally(&pack.id));
            tally.is_some_and(|tally| tally.done == lines)
        })
    };
    let act = |act| {
        page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&pack.id, act))
        });
    };
    until_korean(0).expect("nothing in it is in Korean");
    act(Act::Open);
    act(Act::CancelChange);
    until_korean(1).expect("its translation is in the game again");
}

#[test]
fn a_pack_that_is_given_up_is_gone_and_its_page_knows() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_pack_that_never_comes", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_pack_that_never_comes(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let root = folder.join("moru");
    let config = Config {
        sites: Some(NOWHERE.to_owned()),
        ..Config::new(&root, "test")
    };
    let launcher = Launcher::new(config).unwrap();
    let missing = json!({
        "path": "mods/more.jar", "hashes": { "sha1": "0".repeat(40) }, "fileSize": 7,
        "downloads": [format!("{NOWHERE}/more.jar")],
    });
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "1.0", "name": "Tales",
        "files": [missing], "dependencies": { "minecraft": GAME },
    });
    let file = folder.join("Tales.mrpack");
    fs::write(&file, zip(&[("modrinth.index.json", &index.to_string())])).unwrap();
    let pack = Runtime::new().unwrap().block_on(async {
        let pack = launcher.open_file(&file, &CancellationToken::new()).await;
        launcher.begin_new("Tales", &pack.unwrap(), None).await
    });
    let pack = pack.unwrap();

    let (engine, page) = cx.update(|cx| {
        moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
        let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
        let page = moru_engine::pack(&engine, cx);
        (engine, page)
    });
    let shown = || page.read_with(cx, |page, _| page.pack(&pack.id));
    // Before anybody knows which packs there are, none is gone.
    assert!(!shown().is_gone);
    apart::until(cx, || shown().coming.is_some()).expect("it is on its way");
    let act = |act| {
        page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&pack.id, act))
        });
    };
    act(Act::Open);
    act(Act::RemovePack);
    apart::until(cx, || shown().is_gone).expect("it is gone");
    engine.read_with(cx, |engine, _| assert!(engine.packs().is_empty()));
}
