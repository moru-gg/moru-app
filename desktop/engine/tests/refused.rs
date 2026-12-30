//! CurseForge takes moru's key no longer. What needs it goes another way, or says so, and nothing is blamed on a file or on
//! the network.

mod apart;

use std::{
    env, fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::Path,
    thread,
};

use gpui::{AppContext as _, TestAppContext};
use moru_core::archive::{NewMember, write_zip};
use moru_engine::{Engine, Kept};
use moru_frame::{Language, NoCurseForge};
use moru_import::data::{Act as Import, Refusal};
use moru_launcher::{Config, Instance, Launcher, Site, Source, Version};
use moru_open::data::{App, Nowhere, Opened, State};
use moru_pack::data::{Act, Dropped, State as Looked};
use moru_ui::Tone;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

const GAME: &str = "1.21.1";
/// What moru.gg calls the translation.
const TRANSLATION: &str = "11111111-1111-4111-8111-111111111111";

/// Stands in for moru.gg, which knows a pack of CurseForge's with its versions, and for CurseForge, which says no.
fn answer(mut stream: TcpStream) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let (status, answer) = match question.split(' ').nth(1).unwrap_or_default() {
        path if path.starts_with("/curseforge/") => ("403 Forbidden", Value::Null),
        path if path.ends_with(TRANSLATION) => (
            "200 OK",
            json!({
                "id": TRANSLATION, "kind": "modpack", "url": "", "name": "Tales",
                "game_versions": [GAME], "curseforge": {"project": 900}, "target_lang": "ko_kr",
                "modpack_version": "1.4", "by": "model",
            }),
        ),
        "/api/modpacks/900/versions" => (
            "200 OK",
            json!({"versions": [{
                "fileId": 14, "version": "1.4", "fileName": "Tales-1.4.zip", "releaseType": 1,
                "minecraftVersions": [GAME],
            }]}),
        ),
        _ => ("404 Not Found", Value::Null),
    };
    let answer = answer.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.len()
    );
    stream.write_all((head + &answer).as_bytes()).ok();
}

/// A pack as CurseForge gives it to people: of its mods it only has the numbers.
fn write_archive(path: &Path) {
    let manifest = json!({
        "minecraft": {"version": GAME, "modLoaders": []}, "name": "Tales", "version": "1.5",
        "files": [{"projectID": 1, "fileID": 1, "required": true}], "overrides": "overrides",
    });
    let manifest = manifest.to_string();
    let member = NewMember {
        name: "manifest.json",
        data: manifest.as_bytes(),
        deflate: true,
    };
    fs::write(path, write_zip(&[member]).unwrap()).unwrap();
}

#[test]
fn a_key_that_is_refused_is_the_only_thing_to_blame() {
    let folder = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || listener.incoming().flatten().for_each(answer));
    apart::start("a_refused_key", folder.path(), &site);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_refused_key(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let root = folder.join("moru");
    let config = Config {
        sites: env::var("MORU_SITE").ok(),
        curseforge_key: Some("old".to_owned()),
        ..Config::new(&root, "test")
    };
    let launcher = Launcher::new(config).unwrap();
    let mut pack = Instance::new("Craft", &Version::vanilla(GAME)).unwrap();
    pack.source = Some(Source {
        site: Site::CurseForge,
        project: Some("800".to_owned()),
        version: Some("13".to_owned()),
        name: "Craft".to_owned(),
        version_name: "1.3".to_owned(),
    });
    let threads = Runtime::new().unwrap();
    threads.block_on(launcher.save(&pack)).unwrap();
    let engine = cx.update(|cx| {
        moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
        cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx))
    });
    let until = |what: &str, is_so: &dyn Fn() -> bool| {
        if apart::until(cx, is_so).is_err() {
            panic!("it never came to it that {what}");
        }
    };
    until("the packs are read", &|| {
        engine.read_with(cx, |engine, _| engine.knows_packs())
    });

    // The CurseForge app may have the pack all the same.
    let links = cx.update(|cx| moru_engine::open(&engine, cx));
    let lead = |link: &str| {
        engine.update(&mut cx.clone(), |engine, cx| engine.follow_link(link, cx));
        let opened = || links.read_with(cx, |links, _| links.opened(link));
        until("the link has led somewhere", &|| {
            *opened() != Opened::Looking
        });
        opened()
    };
    let opened = lead(&format!("moru://pack/curseforge/900/{TRANSLATION}"));
    let Opened::Found(found) = &*opened else {
        panic!("{opened:?}");
    };
    assert_eq!(
        (found.version.as_str(), &found.state),
        ("1.4", &State::App(App::Missing))
    );
    // Of one that moru.gg has nothing about, nobody could say any more.
    let opened = lead("moru://pack/curseforge/901");
    let closed = Nowhere::NoCurseForge(NoCurseForge::Closed);
    assert_eq!(*opened, Opened::Nowhere(closed));

    let archive = folder.join("Tales-1.5.zip");
    write_archive(&archive);
    let import = cx.update(|cx| moru_engine::import(&engine, cx));
    import.update(&mut cx.clone(), |import, cx| {
        import.act(cx, |import| import.act(Import::Look(vec![archive.clone()])))
    });
    let refused = || import.read_with(cx, |import, _| import.found().refused.clone());
    until("the file is looked into", &|| refused().is_some());
    assert_eq!(refused().unwrap().0, Refusal::CurseForgeArchive);

    let page = cx.update(|cx| moru_engine::pack(&engine, cx));
    let act = |act: Act| {
        page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&pack.id, act))
        })
    };
    let versions = || page.read_with(cx, |page, _| page.versions(&pack.id));
    act(Act::Open);
    act(Act::FindVersions);
    until("nobody says which there are", &|| {
        versions().state == Looked::Failed
    });
    assert_eq!(versions().unanswered, Some(NoCurseForge::Closed));
    act(Act::LookAtFile(archive));
    let closed = |file: &Dropped| {
        let why = match file {
            Dropped::NoAnswer { why, .. } => Some(*why),
            _ => None,
        };
        why == Some(NoCurseForge::Closed)
    };
    until("it says why nothing came of the file", &|| {
        versions().file.as_ref().is_some_and(closed)
    });
}
