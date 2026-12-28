//! A game that moru starts gets everything its own list names, also what its first start doesn't wait for, and nobody has to
//! wait for that.

mod apart;

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_downloads::data::Act;
use moru_engine::{Engine, Job, Kept};
use moru_frame::Language;
use moru_launcher::{Config, Door, Launcher, Version, download::Checksum};
use moru_ui::Tone;
use serde_json::{Map, Value, json};

const GAME: &str = "1.21.1";
/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// What its list names. It starts with the first of them.
const SOUND: (&str, &str) = ("minecraft/sounds/dig/stone1.ogg", "a sound");
const MUSIC: (&str, &str) = ("minecraft/sounds/music/game/one.ogg", "some music");
const RECORD: (&str, &str) = ("minecraft/sounds/records/cat.ogg", "a record");
const WORDS: (&str, &str) = ("minecraft/lang/ja_jp.json", "{}");

fn sha1(bytes: &str) -> String {
    Checksum::sha1_of(bytes.as_bytes()).to_string()
}

/// Where a file of the list is on the site.
fn place_of((_, bytes): (&str, &str)) -> String {
    let hash = sha1(bytes);
    format!("/assets/{}/{hash}", &hash[..2])
}

/// Everything a small game consists of, by its place on the site.
fn game(address: &str) -> BTreeMap<String, String> {
    let mut shelf = BTreeMap::new();
    let mut put = |place: &str, bytes: String| {
        let listed = json!({
            "url": format!("{address}{place}"), "sha1": sha1(&bytes), "size": bytes.len(),
        });
        shelf.insert(place.to_owned(), bytes);
        listed
    };
    let java = put("/java/program", "#!/bin/sh\n".to_owned());
    let java = json!({ "type": "file", "executable": true, "downloads": { "raw": java } });
    let programs = [
        "bin/java",
        "bin/javaw.exe",
        "jre.bundle/Contents/Home/bin/java",
    ];
    let files = programs.map(|name| (name.to_owned(), java.clone()));
    let files: Map<String, Value> = files.into_iter().collect();
    let manifest = put("/java/files", json!({ "files": files }).to_string());
    let build = json!([{ "manifest": manifest, "version": { "name": "21.0.1" } }]);
    let systems = ["linux", "mac-os", "mac-os-arm64", "windows-x64"];
    let javas = systems.map(|name| {
        let builds = json!({ "java-runtime-delta": build.clone() });
        (name.to_owned(), builds)
    });
    let javas: Map<String, Value> = javas.into_iter().collect();
    put("/java.json", Value::from(javas).to_string());
    let objects = [SOUND, MUSIC, RECORD, WORDS].map(|(name, bytes)| {
        put(&place_of((name, bytes)), bytes.to_owned());
        let listed = json!({ "hash": sha1(bytes), "size": bytes.len() });
        (name.to_owned(), listed)
    });
    let objects: Map<String, Value> = objects.into_iter().collect();
    let mut list = put("/index", json!({ "objects": objects }).to_string());
    list["id"] = json!("17");
    let program = put("/client", "the game".to_owned());
    let game = json!({
        "id": GAME, "type": "release", "mainClass": "Main",
        "javaVersion": { "component": "java-runtime-delta", "majorVersion": 21 },
        "assetIndex": list, "downloads": { "client": program }, "libraries": [],
        "arguments": { "game": [], "jvm": [] },
    });
    let mut game = put("/game.json", game.to_string());
    game["id"] = json!(GAME);
    game["type"] = json!("release");
    game["releaseTime"] = json!("2024-08-08T12:24:45+00:00");
    let latest = json!({ "release": GAME, "snapshot": GAME });
    let games = json!({ "latest": latest, "versions": [game] });
    put("/games.json", games.to_string());
    shelf
}

/// Has all of that, and nothing else.
struct Site {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
    /// Of these nothing comes for the time being.
    held: Arc<Mutex<HashSet<String>>>,
}

impl Site {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let shelf = Arc::new(game(&address));
        let site = Self {
            address,
            asked: Arc::default(),
            held: Arc::default(),
        };
        let (asked, held) = (site.asked.clone(), site.held.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (shelf, asked, held) = (shelf.clone(), asked.clone(), held.clone());
                thread::spawn(move || answer(stream, &shelf, &asked, &held));
            }
        });
        site
    }

    fn hold(&self, file: (&str, &str)) {
        self.held.lock().unwrap().insert(place_of(file));
    }

    fn let_go(&self) {
        self.held.lock().unwrap().clear();
    }

    /// How often a file was asked for.
    fn times(&self, file: (&str, &str)) -> usize {
        let (asked, place) = (self.asked.lock().unwrap(), place_of(file));
        asked.iter().filter(|asked| **asked == place).count()
    }
}

fn answer(
    mut stream: TcpStream,
    shelf: &BTreeMap<String, String>,
    asked: &Mutex<Vec<String>>,
    held: &Mutex<HashSet<String>>,
) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let place = question.split([' ', '?']).nth(1).unwrap_or_default();
    asked.lock().unwrap().push(place.to_owned());
    while held.lock().unwrap().contains(place) {
        thread::sleep(Duration::from_millis(5));
    }
    let (status, bytes) = match shelf.get(place) {
        Some(bytes) => ("200 OK", bytes.as_str()),
        None => ("404 Not Found", ""),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all((head + bytes).as_bytes()).ok();
}

struct Trial {
    site: Site,
    root: PathBuf,
    cx: TestAppContext,
}

impl Trial {
    /// With somebody who has signed in to play. None when the test wasn't started with a folder of its own.
    fn new(cx: &TestAppContext) -> Option<Self> {
        let trial = Self::with_nobody(cx)?;
        trial.sign_in();
        Some(trial)
    }

    fn with_nobody(cx: &TestAppContext) -> Option<Self> {
        let root = apart::folder(cx)?.join("moru");
        cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
        Some(Self {
            site: Site::new(),
            root,
            cx: cx.clone(),
        })
    }

    /// For the next moru that is opened. Nobody has a token for him, so his starts are soon over.
    fn sign_in(&self) {
        let somebody = json!([{ "uuid": "0123", "name": "Somebody", "skin": null }]);
        fs::create_dir_all(&self.root).unwrap();
        fs::write(self.root.join("accounts.json"), somebody.to_string()).unwrap();
    }

    /// moru, opened with the packs there are.
    fn open(&self) -> Entity<Engine> {
        let launcher = Launcher::new(Config {
            sites: Some(self.site.address.clone()),
            ..Config::new(&self.root, "moru-gg/moru-app/test (moru.gg)")
        });
        let (launcher, kept) = (launcher.unwrap(), Kept::read(&self.root));
        let engine = self
            .cx
            .update(|cx| cx.new(|cx| Engine::new(launcher, kept, cx)));
        self.until("the packs are known", || {
            engine.read_with(&self.cx, |engine, _| engine.knows_packs())
        });
        engine
    }

    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            let asked = self.site.asked.lock().unwrap();
            panic!("it never came to it that {what}: {asked:#?}");
        }
    }

    /// Lets half a minute go by.
    fn wait(&self) {
        (0..60).for_each(|_| apart::go_on(&self.cx));
    }

    /// Makes a pack, and waits until it can be played.
    fn make(&self, engine: &Entity<Engine>, name: &str) -> String {
        engine.update(&mut self.cx.clone(), |engine, cx| {
            engine.make(name.to_owned(), Version::vanilla(GAME), cx)
        });
        let made = || {
            engine.read_with(&self.cx, |engine, _| {
                let mut packs = engine.packs().iter();
                let pack = packs.find(|pack| pack.record.name == name && !pack.is_new())?;
                Some(pack.record.id.clone())
            })
        };
        self.until("there is a pack that can be played", || made().is_some());
        made().unwrap()
    }

    fn has(&self, (_, bytes): (&str, &str)) -> bool {
        let store = moru_launcher::store::Store::new(self.root.join("store"));
        store.asset(&sha1(bytes)).is_file()
    }

    fn until_all_is_here(&self) {
        self.until("everything is here that the game's list names", || {
            [SOUND, MUSIC, RECORD, WORDS].map(|file| self.has(file)) == [true; 4]
        });
    }

    fn until_asked(&self, times: usize) {
        self.until(&format!("the record is asked for {times} times"), || {
            self.site.times(RECORD) == times
        });
    }

    fn play(&self, engine: &Entity<Engine>, pack: &str) {
        engine.update(&mut self.cx.clone(), |engine, cx| {
            engine.play(pack, Door::Title, cx)
        });
    }

    fn until_nothing_starts(&self, engine: &Entity<Engine>) {
        self.until("the start is over", || !self.is_on(engine));
    }

    fn is_on(&self, engine: &Entity<Engine>) -> bool {
        let is_on = |engine: &Engine| engine.packs().iter().any(|pack| pack.phase.is_on());
        engine.read_with(&self.cx, |engine, _| is_on(engine))
    }

    /// Something that looks like the pack's game to everybody else: a program called java, at work in its folder. Everything in
    /// it is loaded.
    #[cfg(target_os = "linux")]
    fn open_game(&self, pack: &str) -> std::process::Child {
        let java = self.root.join("java");
        std::os::unix::fs::symlink("/bin/sleep", &java).unwrap();
        let game = self.root.join("i").join(pack).join("game");
        let logs = game.join("logs");
        fs::create_dir_all(&logs).unwrap();
        let mut sleeps = std::process::Command::new(java);
        let sleeps = sleeps.arg("60").current_dir(game).spawn().unwrap();
        let loaded = "[10:00:00] [Render thread/INFO]: Sound engine started\n";
        fs::write(logs.join("latest.log"), loaded).unwrap();
        sleeps
    }
}

fn start(test: &str) {
    let folder = tempfile::tempdir().unwrap();
    apart::start(test, folder.path(), NOWHERE);
}

#[test]
fn a_game_that_was_installed_gets_everything_its_list_names() {
    start("an_installation");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn an_installation(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    let engine = trial.open();
    trial.make(&engine, "My pack");
    trial.until_all_is_here();
}

#[test]
fn it_makes_way_and_goes_on_from_there() {
    start("a_download_and_a_start");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_download_and_a_start(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    trial.site.hold(RECORD);
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    trial.until_asked(1);
    trial.until("the music is here", || trial.has(MUSIC));

    // Somebody wants something else, which would come after it otherwise.
    let other = engine.update(cx, |engine, cx| {
        let nothing = Job::new("", "another", async |_| Ok(()));
        engine.begin(nothing.download(), cx)
    });
    let is_through = |engine: &Engine| engine.job(other).is_some_and(Job::is_done);
    trial.until("the other one is through", || {
        engine.read_with(&trial.cx, |engine, _| is_through(engine))
    });
    trial.until_asked(2);
    trial.play(&engine, &pack);
    trial.until_nothing_starts(&engine);
    trial.until_asked(3);

    // Nothing can be deleted while something still writes into the folder.
    let unused = trial.root.join("store/files/ab/ab12");
    fs::create_dir_all(unused.parent().unwrap()).unwrap();
    fs::write(&unused, "nobody needs it").unwrap();
    let downloads = cx.update(|cx| moru_engine::downloads(&engine, cx));
    downloads.update(cx, |desk, cx| {
        desk.act(cx, |downloads| downloads.act(Act::EmptyCache))
    });
    trial.until("what nobody needs is gone", || !unused.exists());
    trial.until_asked(4);

    // moru is closed in the middle of it, and opened again.
    drop((downloads, engine));
    let _engine = trial.open();
    trial.until_asked(5);
    trial.site.let_go();
    trial.until_all_is_here();
    assert_eq!(trial.site.times(MUSIC), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn it_stands_by_while_somebody_plays() {
    start("a_game_that_is_open");
}

#[cfg(target_os = "linux")]
#[gpui::test]
#[ignore = "started by the test above"]
fn a_game_that_is_open(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    trial.site.hold(RECORD);
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    trial.until_asked(1);
    let mut game = trial.open_game(&pack);
    trial.until("somebody can play", || {
        engine.read_with(&trial.cx, |engine, _| {
            engine.pack(&pack).unwrap().plays_since().is_some()
        })
    });
    trial.wait();
    trial.site.let_go();
    trial.wait();
    assert!(!trial.has(RECORD));
    assert_eq!(trial.site.times(RECORD), 1);

    game.kill().unwrap();
    game.wait().unwrap();
    trial.until_all_is_here();
}

#[test]
fn whoever_plays_in_the_official_launcher_gets_nothing_twice() {
    start("a_moru_where_nobody_signed_in");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_moru_where_nobody_signed_in(cx: &mut TestAppContext) {
    let Some(trial) = Trial::with_nobody(cx) else {
        return;
    };
    let engine = trial.open();
    trial.make(&engine, "My pack");
    trial.wait();
    drop(engine);
    let engine = trial.open();
    trial.wait();
    let times = [MUSIC, RECORD, WORDS].map(|file| trial.site.times(file));
    assert_eq!(times, [0; 3]);
    drop(engine);

    // From now on it is moru that starts the game.
    trial.sign_in();
    let _engine = trial.open();
    trial.until_all_is_here();
}

#[test]
fn whoever_has_stopped_it_gets_it_with_the_next_start() {
    start("a_download_that_was_stopped");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_download_that_was_stopped(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    trial.site.hold(RECORD);
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    trial.until_asked(1);
    engine.update(cx, |engine, cx| {
        let is_music = |job: &&Job| job.is_download && job.is_active();
        let music = engine.jobs().find(is_music).map(|job| job.id);
        engine.give_up(music.expect("it is among the downloads"), cx);
    });
    trial.wait();
    let is_there = engine.read_with(cx, |engine, _| engine.jobs().any(|job| job.is_download));
    assert!(!is_there);
    drop(engine);

    // Neither by itself nor because moru is opened again.
    let engine = trial.open();
    trial.wait();
    assert_eq!(trial.site.times(RECORD), 1);
    trial.play(&engine, &pack);
    trial.until_asked(2);
    trial.site.let_go();
    trial.until_all_is_here();
}

#[test]
fn a_game_that_has_everything_is_left_alone() {
    start("another_pack_for_the_same_game");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn another_pack_for_the_same_game(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    let engine = trial.open();
    trial.make(&engine, "My pack");
    trial.until_all_is_here();
    let pack = trial.make(&engine, "Another");
    trial.play(&engine, &pack);
    trial.until_nothing_starts(&engine);
    trial.wait();
    let downloads = |engine: &Engine| engine.jobs().filter(|job| job.is_download).count();
    assert_eq!(engine.read_with(cx, |engine, _| downloads(engine)), 0);
    drop(engine);
    let _engine = trial.open();
    trial.wait();
    let times = [SOUND, MUSIC, RECORD, WORDS].map(|file| trial.site.times(file));
    assert_eq!(times, [1; 4]);
}
