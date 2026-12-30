//! A game that moru starts gets everything its own list names, also what its first start doesn't wait for, and nobody has to
//! wait for that.

mod apart;

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_accounts::data::{Accounts, Act as OnAccounts, Source};
use moru_downloads::data::Act;
use moru_engine::{Engine, Job, Kept, Phase};
use moru_frame::{Desk, Language};
use moru_launcher::{
    AccountError, Config, Door, Launcher, MemoryBackend, Version, download::Checksum,
};
use moru_pack::data::{Act as OnPack, Game};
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

/// What nobody else may ever see: what Microsoft gives, what Xbox makes of it, and what the game gets for it.
const SECRETS: [&str; 5] = [
    "secret-of-ms",
    "secret-refresh",
    "secret-user",
    "secret-xsts",
    "secret-game",
];
const UUID: &str = "0123456789abcdef0123456789abcdef";
/// Where Mojang says what somebody has bought.
const LICENSE: &str = "/minecraft/entitlements/license";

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
    // It says how it was started, as Java does when something is wrong with it.
    let java = put("/java/program", "#!/bin/sh\necho \"$*\"\n".to_owned());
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
        "arguments": { "game": ["--accessToken", "${auth_access_token}"], "jvm": [] },
    });
    let mut game = put("/game.json", game.to_string());
    game["id"] = json!(GAME);
    game["type"] = json!("release");
    game["releaseTime"] = json!("2024-08-08T12:24:45+00:00");
    let latest = json!({ "release": GAME, "snapshot": GAME });
    let games = json!({ "latest": latest, "versions": [game] });
    put("/games.json", games.to_string());

    let [ms, refresh, user, xsts, game] = SECRETS;
    let claims = json!({ "xui": [{ "uhs": "hash" }] });
    let answers = [
        (
            "/microsoft/token",
            json!({ "access_token": ms, "refresh_token": refresh }),
        ),
        ("/xbox", json!({ "Token": user, "DisplayClaims": claims })),
        ("/xsts", json!({ "Token": xsts, "DisplayClaims": claims })),
        (
            "/minecraft/authentication/login_with_xbox",
            json!({ "access_token": game, "expires_in": 86_400 }),
        ),
        (
            LICENSE,
            json!({ "items": [{ "name": "product_minecraft" }] }),
        ),
        (
            "/minecraft/minecraft/profile",
            json!({ "id": UUID, "name": "Somebody" }),
        ),
    ];
    for (place, answer) in answers {
        put(place, answer.to_string());
    }
    shelf
}

/// Has all of that, and nothing else.
struct Site {
    address: String,
    shelf: Arc<Mutex<BTreeMap<String, String>>>,
    asked: Arc<Mutex<Vec<String>>>,
    /// Of these nothing comes for the time being.
    held: Arc<Mutex<HashSet<String>>>,
}

impl Site {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let shelf = Arc::new(Mutex::new(game(&address)));
        let site = Self {
            address,
            shelf: shelf.clone(),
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

    /// Has this at a place from now on, and gives back what was there.
    fn put(&self, place: &str, bytes: String) -> String {
        let mut shelf = self.shelf.lock().unwrap();
        shelf.insert(place.to_owned(), bytes).unwrap()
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
    shelf: &Mutex<BTreeMap<String, String>>,
    asked: &Mutex<Vec<String>>,
    held: &Mutex<HashSet<String>>,
) {
    let mut asks = BufReader::new(&stream);
    let mut lines = asks.by_ref().lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    let head = lines.take_while(|line| !line.is_empty());
    let length = head.filter_map(|line| {
        let (name, value) = line.split_once(": ")?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.parse().ok())?
    });
    let length = length.last().unwrap_or(0);
    io::copy(&mut asks.take(length), &mut io::sink()).ok();
    let place = question.split([' ', '?']).nth(1).unwrap_or_default();
    asked.lock().unwrap().push(place.to_owned());
    while held.lock().unwrap().contains(place) {
        thread::sleep(Duration::from_millis(5));
    }
    let found = shelf.lock().unwrap().get(place).cloned();
    let (status, bytes) = match found {
        Some(bytes) => ("200 OK", bytes),
        None => ("404 Not Found", String::new()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all((head + &bytes).as_bytes()).ok();
}

struct Trial {
    site: Site,
    root: PathBuf,
    secrets: MemoryBackend,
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
            secrets: MemoryBackend::new(),
            cx: cx.clone(),
        })
    }

    /// For the next moru that is opened. Nobody has a token for him, so his starts are soon over.
    fn sign_in(&self) {
        let somebody = json!([{ "uuid": UUID, "name": "Somebody", "skin": null }]);
        fs::create_dir_all(&self.root).unwrap();
        fs::write(self.root.join("accounts.json"), somebody.to_string()).unwrap();
    }

    /// moru, opened with the packs there are.
    fn open(&self) -> Entity<Engine> {
        let launcher = Launcher::new(Config {
            sites: Some(self.site.address.clone()),
            secrets: Arc::new(self.secrets.clone()),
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

type OnesAccounts = Entity<Desk<dyn Source>>;
type OnesPacks = Entity<Desk<dyn moru_pack::data::Source>>;

impl Trial {
    fn accounts(&self, desk: &OnesAccounts) -> Arc<Accounts> {
        desk.read_with(&self.cx, |desk, _| desk.accounts())
    }

    fn act(&self, desk: &OnesAccounts, act: OnAccounts) {
        desk.update(&mut self.cx.clone(), |desk, cx| {
            desk.act(cx, |source| source.act(act))
        });
    }

    /// The page the browser was told to open last.
    fn opened(&self) -> Option<String> {
        self.cx.platform().opened_url()
    }

    /// Presses what signs somebody in for this pack, on its page.
    fn sign_in_for(&self, page: &OnesPacks, pack: &str) {
        // It isn't what the browser was told to open before.
        self.cx.update(|cx| cx.open_url(NOWHERE));
        self.act_on(page, pack, OnPack::SignIn);
        self.until("Microsoft's page is open", || {
            self.opened().is_some_and(|page| page != NOWHERE)
        });
    }

    fn act_on(&self, page: &OnesPacks, pack: &str, act: OnPack) {
        page.update(&mut self.cx.clone(), |desk, cx| {
            desk.act(cx, |source| source.act(pack, act))
        });
    }

    fn say_yes(&self, desk: &OnesAccounts, times: usize) {
        self.answer_at_microsoft();
        self.until("he is signed in", || self.accounts(desk).signed_in == times);
    }

    /// Whoever sits at the browser says yes on the page that opens there.
    fn answer_at_microsoft(&self) {
        let is_open = || {
            self.opened()
                .is_some_and(|page| page.contains("/authorize?"))
        };
        self.until("Microsoft's page is open", is_open);
        let page = url::Url::parse(&self.opened().unwrap()).unwrap();
        let of = |name: &str| {
            let found = page.query_pairs().find(|(of, _)| of == name);
            found.unwrap().1.into_owned()
        };
        let (back, state) = (of("redirect_uri"), of("state"));
        let door = back.replace("http://localhost", "127.0.0.1");
        let mut door = TcpStream::connect(door).unwrap();
        write!(door, "GET /?code=yes&state={state} HTTP/1.1\r\n\r\n").unwrap();
    }

    fn phase(&self, engine: &Entity<Engine>, pack: &str) -> Phase {
        engine.read_with(&self.cx, |engine, _| {
            engine.pack(pack).unwrap().phase.clone()
        })
    }

    /// Plays it, and says what the game has said once it is over. None when there was no game.
    fn plays_here(&self, engine: &Entity<Engine>, pack: &str) -> Option<String> {
        let log = self.root.join("i").join(pack).join("log.txt");
        fs::remove_file(&log).ok();
        self.play(engine, pack);
        self.until_nothing_starts(engine);
        fs::read_to_string(log).ok()
    }

    /// The files that have a secret in them, from `folder` on.
    fn leaks(&self, folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                self.leaks(&path, found);
            } else if let Ok(bytes) = fs::read(&path) {
                let text = String::from_utf8_lossy(&bytes);
                if SECRETS.iter().any(|secret| text.contains(secret)) {
                    found.push(path);
                }
            }
        }
    }
}

const HEARD: &str = "somebody listens";

#[test]
fn whoever_signs_in_plays_here_and_tells_nobody_how() {
    let folder = tempfile::tempdir().unwrap();
    let mut game = apart::command("a_sign_in_and_a_game", folder.path(), NOWHERE);
    // All that moru ever says of itself, and what others in it say when something is wrong.
    let ended = game.env("RUST_LOG", "warn,moru=trace").output().unwrap();
    let said = [ended.stdout, ended.stderr].map(|said| String::from_utf8(said).unwrap());
    let said = said.concat();
    assert!(ended.status.success(), "{said}");
    assert!(said.contains(HEARD), "{said}");
    assert!(
        !SECRETS.iter().any(|secret| said.contains(secret)),
        "{said}"
    );
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_sign_in_and_a_game(cx: &mut TestAppContext) {
    let Some(trial) = Trial::with_nobody(cx) else {
        return;
    };
    log::trace!(target: "moru", "{HEARD}");
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    let desk = cx.update(|cx| moru_engine::accounts(&engine, cx));
    trial.until("nobody is there", || trial.accounts(&desk).officially);
    assert_eq!(trial.plays_here(&engine, &pack), None);
    assert!(matches!(trial.phase(&engine, &pack), Phase::Nobody { .. }));

    trial.act(&desk, OnAccounts::SignIn(None));
    trial.say_yes(&desk, 1);
    let said = trial.plays_here(&engine, &pack).expect("a game");
    assert!(said.contains("--accessToken *"), "{said}");
    let player = trial.accounts(&desk).players[0].clone();
    assert_eq!((&*player.name, player.in_use), ("Somebody", true));
    assert_eq!(trial.secrets.names(), [format!("minecraft:{UUID}")]);

    // moru is opened again, and he is still there.
    drop((desk, engine));
    let engine = trial.open();
    let desk = cx.update(|cx| moru_engine::accounts(&engine, cx));
    trial.until("he is there", || !trial.accounts(&desk).players.is_empty());
    assert!(trial.plays_here(&engine, &pack).is_some());

    // The official launcher plays for as long as somebody wants that.
    trial.act(&desk, OnAccounts::PlayOfficially);
    trial.until("it plays", || trial.accounts(&desk).officially);
    assert_eq!(trial.plays_here(&engine, &pack), None);
    assert!(matches!(trial.phase(&engine, &pack), Phase::NoLauncher));
    trial.act(&desk, OnAccounts::Use(UUID.into()));
    trial.until("he plays", || !trial.accounts(&desk).officially);
    assert!(trial.plays_here(&engine, &pack).is_some());

    // He signs out while a game of his is on its way.
    let log = trial.root.join("i").join(&pack).join("log.txt");
    fs::remove_file(&log).unwrap();
    trial.play(&engine, &pack);
    trial.act(&desk, OnAccounts::SignOut(UUID.into()));
    trial.until("he has gone", || trial.accounts(&desk).players.is_empty());
    trial.until_nothing_starts(&engine);
    assert!(!log.exists());
    assert!(trial.accounts(&desk).officially);
    assert!(trial.secrets.names().is_empty());
    let mut leaks = Vec::new();
    trial.leaks(trial.root.parent().unwrap(), &mut leaks);
    assert!(leaks.is_empty(), "{leaks:?}");
}

#[test]
fn whoever_has_neither_an_account_nor_the_launcher_signs_in_and_plays() {
    start("a_first_sign_in");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_first_sign_in(cx: &mut TestAppContext) {
    let Some(trial) = Trial::with_nobody(cx) else {
        return;
    };
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    let desk = cx.update(|cx| moru_engine::accounts(&engine, cx));
    let page = cx.update(|cx| moru_engine::pack(&engine, cx));
    trial.act_on(&page, &pack, OnPack::Open);
    let goes_onto_a_server = || {
        engine.update(&mut trial.cx.clone(), |engine, cx| {
            engine.play(&pack, Door::Server("play.example.net".to_owned()), cx)
        });
        trial.until_nothing_starts(&engine);
    };
    let game = || page.read_with(&trial.cx, |desk, _| desk.pack(&pack).game.clone());
    // How the last try to sign in went is what the page says beside it.
    let asks = |after: Option<&str>| {
        let is_so = || {
            matches!(game(), Game::Nobody { why, .. }
                if why.as_ref().map(|why| &*why.ko) == after)
        };
        trial.until(&format!("it asks for a sign-in after {after:?}"), is_so);
    };
    let comes_to_the_page = || {
        trial.act_on(&page, &pack, OnPack::Open);
        apart::go_on(&trial.cx);
    };
    let is_taken_back = |times| {
        let is_so = || trial.accounts(&desk).turned_back == times;
        trial.until(&format!("he is taken back {times} times"), is_so);
        comes_to_the_page();
    };
    let some_time_goes_by = || thread::sleep(Duration::from_millis(2_100));

    // Nothing opens in the browser that he hasn't asked for.
    goes_onto_a_server();
    asks(None);
    assert_eq!(trial.opened(), None);
    trial.act_on(&page, &pack, OnPack::PlayOfficially);
    trial.until("the official launcher's page is open", || {
        matches!(trial.phase(&engine, &pack), Phase::NoLauncher) && trial.opened().is_some()
    });

    // He would rather sign in after all, and gives up.
    trial.sign_in_for(&page, &pack);
    trial.act(&desk, OnAccounts::CancelSignIn);
    is_taken_back(1);
    asks(None);
    // Another time he may come for something else.
    some_time_goes_by();
    comes_to_the_page();
    assert_eq!(game(), Game::Off);

    // It is an account without the game.
    goes_onto_a_server();
    let nothing = json!({ "items": [] }).to_string();
    let owns = trial.site.put(LICENSE, nothing);
    trial.sign_in_for(&page, &pack);
    trial.answer_at_microsoft();
    is_taken_back(2);
    asks(Some("이 계정에는 마인크래프트 자바 에디션이 없어요"));

    // With another one the game begins by itself, where he wanted to go, though he hasn't waited beside the browser.
    trial.site.put(LICENSE, owns);
    trial.sign_in_for(&page, &pack);
    some_time_goes_by();
    comes_to_the_page();
    asks(None);
    trial.say_yes(&desk, 1);
    let log = trial.root.join("i").join(&pack).join("log.txt");
    trial.until("the game has begun by itself", || log.exists());
    trial.until_nothing_starts(&engine);
    let said = fs::read_to_string(log).unwrap();
    assert!(said.contains("--server play.example.net"), "{said}");
}

/// Whoever has the official launcher is sent there as long as he doesn't want to sign in, whatever comes of a try.
#[cfg(target_os = "linux")]
#[test]
fn whoever_has_the_official_launcher_plays_there() {
    use std::os::unix::fs::PermissionsExt as _;

    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let programs = folder.join("programs");
    let program = programs.join("minecraft-launcher");
    let list = folder.join(".minecraft/launcher_profiles.json");
    let nothing = "{\"profiles\":{}}";
    for (file, bytes) in [(&program, "#!/bin/sh\nsleep 3\n"), (&list, nothing)] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let mut game = apart::command("a_pack_for_the_official_launcher", folder, NOWHERE);
    let path = format!("{}:/usr/bin:/bin", programs.display());
    assert!(game.env("PATH", path).status().unwrap().success());
    let list = fs::read_to_string(list).unwrap();
    assert!(list.contains("My pack"), "{list}");
}

#[cfg(target_os = "linux")]
#[gpui::test]
#[ignore = "started by the test above"]
fn a_pack_for_the_official_launcher(cx: &mut TestAppContext) {
    let Some(trial) = Trial::with_nobody(cx) else {
        return;
    };
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    let desk = cx.update(|cx| moru_engine::accounts(&engine, cx));
    let page = cx.update(|cx| moru_engine::pack(&engine, cx));
    trial.act_on(&page, &pack, OnPack::Open);
    trial.act_on(&page, &pack, OnPack::Play);
    let is_there = || matches!(trial.phase(&engine, &pack), Phase::HandedOver);
    trial.until("the official launcher has it", is_there);
    assert_eq!(trial.opened(), None);

    trial.sign_in_for(&page, &pack);
    trial.act(&desk, OnAccounts::CancelSignIn);
    trial.wait();
    assert!(is_there());
    assert_eq!(trial.accounts(&desk).turned_back, 0);
}

#[test]
fn a_pack_that_needs_a_sign_in_starts_after_it() {
    start("a_sign_in_that_ran_out");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_sign_in_that_ran_out(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    let engine = trial.open();
    let pack = trial.make(&engine, "My pack");
    let desk = cx.update(|cx| moru_engine::accounts(&engine, cx));
    let page = cx.update(|cx| moru_engine::pack(&engine, cx));
    assert_eq!(trial.plays_here(&engine, &pack), None);
    let phase = trial.phase(&engine, &pack);
    assert!(matches!(phase, Phase::NoPlayer(AccountError::SignInAgain)));
    let signed_out = || trial.accounts(&desk).players[0].signed_out.is_some();
    trial.until("the accounts say so as well", signed_out);

    page.update(cx, |desk, cx| {
        desk.act(cx, |source| source.act(&pack, OnPack::SignIn))
    });
    trial.say_yes(&desk, 1);
    let log = trial.root.join("i").join(&pack).join("log.txt");
    trial.until("the game has begun by itself", || log.exists());
    trial.until_nothing_starts(&engine);
    assert!(!signed_out());
}
