//! A Java that only a pack names. Such a pack may have come from anybody, by way of another launcher: what is shown of its Java
//! is what stands beside that, and it isn't started before somebody plays.

#![cfg(unix)]

mod apart;

use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language, starting::Way};
use moru_launcher::{Config, Instance, Launcher, Version};
use moru_pack::data::{Act, Pack, Source};
use moru_settings::data::{self as all, Source as Settings};
use moru_ui::Tone;
use serde_json::json;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";
const GAME: &str = "1.21.1";

/// Stands in for Mojang, with the one version of the game that there is.
fn mojang() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || listener.incoming().flatten().for_each(answer));
    address
}

fn answer(mut stream: TcpStream) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let game = json!({
        "id": GAME, "type": "release", "releaseTime": "2024-08-08T12:24:45+00:00",
        "url": format!("{NOWHERE}/game.json"), "sha1": "0".repeat(40),
    });
    let games = json!({ "latest": { "release": GAME, "snapshot": GAME }, "versions": [game] });
    let (status, answer) = match question.contains("/games.json ") {
        true => ("200 OK", games.to_string()),
        false => ("404 Not Found", String::new()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.len()
    );
    stream.write_all((head + &answer).as_bytes()).ok();
}

fn put(file: &Path, words: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, words).unwrap();
}

/// One that leaves a mark whenever it is started.
fn java(home: &Path, mark: &Path) -> PathBuf {
    let program = home.join("bin/java");
    let says = format!(
        "#!/bin/sh\necho \"$0\" >> '{}'\necho '    java.version = 21.0.9' >&2\n",
        mark.display()
    );
    put(&program, &says);
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

struct Trial {
    engine: Entity<Engine>,
    page: Entity<Desk<dyn Source>>,
    settings: Entity<Desk<dyn Settings>>,
    cx: TestAppContext,
}

impl Trial {
    fn new(launcher: Launcher, cx: &TestAppContext) -> Self {
        let root = launcher.root().to_owned();
        let (engine, page, settings) = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
            let page = moru_engine::pack(&engine, cx);
            let settings = moru_engine::settings(&engine, cx);
            (engine, page, settings)
        });
        let cx = cx.clone();
        let trial = Self {
            engine,
            page,
            settings,
            cx,
        };
        trial.until("the packs are read", || {
            let knows = |engine: &Engine, _: &_| engine.knows_packs();
            trial.engine.read_with(&trial.cx, knows)
        });
        trial
    }

    fn now(&self, id: &str) -> Arc<Pack> {
        self.page.read_with(&self.cx, |page, _| page.pack(id))
    }

    /// What its Java is called on the page of a pack, and whether something is wrong with it.
    fn java_of(&self, id: &str) -> (String, bool) {
        let pack = self.now(id);
        let java = pack.settings.java.own.as_ref().unwrap();
        (java.name.to_string(), java.trouble.is_some())
    }

    /// What is listed for the versions that ask for Java 21, of those below this folder.
    fn listed(&self, folder: &Path) -> Vec<String> {
        let settings = self
            .settings
            .read_with(&self.cx, |settings, _| settings.settings());
        let mut uses = settings.java.uses.iter();
        let of = uses.find(|of| of.number == 21).unwrap();
        let others = of.others.iter();
        let own = others.filter(|java| Path::new(&*java.program).starts_with(folder));
        own.map(|java| java.name.to_string()).collect()
    }

    #[track_caller]
    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            panic!("it never came to it that {what}");
        }
    }
}

#[test]
fn whoever_looks_at_packs_starts_none_of_their_javas() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("somebody_looks_at_packs", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn somebody_looks_at_packs(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let config = Config {
        sites: Some(mojang()),
        ..Config::new(folder.join("moru"), "test")
    };
    let launcher = Launcher::new(config).unwrap();
    let (javas, mark) = (folder.join("javas"), folder.join("was-started"));
    let note = "JAVA_VERSION=\"21.0.4\"\nIMPLEMENTOR=\"Somebody\"\n";
    put(&javas.join("told/release"), note);
    let threads = Runtime::new().unwrap();
    let [told, silent] = ["told", "silent"].map(|home| {
        let mut pack = Instance::new(home, &Version::vanilla(GAME)).unwrap();
        pack.java = Some(java(&javas.join(home), &mark));
        threads.block_on(launcher.save(&pack)).unwrap();
        pack.id
    });

    let trial = Trial::new(launcher, cx);
    for id in [&told, &silent] {
        trial.page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(id, Act::Open))
        });
    }
    // Until then it goes by its folder, like one that says nothing of itself.
    trial.until("they have been looked for", || {
        trial.java_of(&told).0 != "told"
    });
    assert!(!mark.exists(), "one of them was started");
    assert_eq!(trial.java_of(&told), ("Somebody 21.0.4".to_owned(), false));
    assert_eq!(trial.java_of(&silent), ("silent".to_owned(), false));
    trial.until("both are in the settings", || {
        trial.listed(&javas) == ["Somebody 21.0.4", "silent"]
    });

    // Some Java tries the arguments for all packs, and nobody has chosen one of these for that.
    trial.settings.update(&mut cx.clone(), |settings, cx| {
        let way = Way::JavaArgs(Some("-Dtales=1".into()));
        settings.act(cx, |settings| settings.act(all::Act::Start(way)))
    });
    (0..20).for_each(|_| apart::go_on(cx));
    assert!(!mark.exists(), "one of them was started");
}
