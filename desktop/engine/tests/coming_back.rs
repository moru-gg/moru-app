//! What is on a pack's page the moment somebody comes to it: the first time all that moru has read by then, and later the page
//! as he left it, put right without a word where it is another by now.

mod apart;

use std::{
    cell::RefCell,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::Path,
    rc::Rc,
    sync::Arc,
    thread,
};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use moru_core::archive::{NewMember, write_zip};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language};
use moru_launcher::{CancellationToken, Config, Instance, Launcher, Site, Source as From, Version};
use moru_pack::data::{Act, Kind, Pack, Reading, Source, State};
use moru_ui::Tone;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";
/// As many as somebody may look at in between and still find the page of the first one as it was.
const OTHERS: usize = 11;

/// The file by which the game knows a world.
fn level(name: &str) -> Vec<u8> {
    let length = |words: &str| (words.len() as u16).to_be_bytes().to_vec();
    let tag = |kind: u8, name: &str| [vec![kind], length(name), name.into()].concat();
    let ends = vec![0, 0];
    let name = [tag(8, "LevelName"), length(name), name.into()].concat();
    [tag(10, ""), tag(10, "Data"), name, ends].concat()
}

fn put(game: &Path, file: &str, bytes: &[u8]) {
    let file = game.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}

fn put_mod(game: &Path, id: &str) {
    let about = format!(r#"{{"schemaVersion":1,"id":"{id}","name":"{id}","version":"1"}}"#);
    let member = NewMember {
        name: "fabric.mod.json",
        data: about.as_bytes(),
        deflate: true,
    };
    let jar = write_zip(&[member]).unwrap();
    put(game, &format!("mods/{id}.jar"), &jar);
}

fn launcher(root: &Path, sites: &str) -> Launcher {
    let config = Config {
        sites: Some(sites.to_owned()),
        ..Config::new(root, "test")
    };
    Launcher::new(config).unwrap()
}

struct Trial {
    engine: Entity<Engine>,
    page: Entity<Desk<dyn Source>>,
    cx: TestAppContext,
}

impl Trial {
    fn new(launcher: Launcher, cx: &TestAppContext) -> Self {
        let root = launcher.root().to_owned();
        let (engine, page) = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
            let page = moru_engine::pack(&engine, cx);
            (engine, page)
        });
        let trial = Self {
            engine,
            page,
            cx: cx.clone(),
        };
        let engine = &trial.engine;
        trial.until("the packs are read", || {
            engine.read_with(cx, |engine, _| engine.knows_packs())
        });
        trial
    }

    fn now(&self, id: &str) -> Arc<Pack> {
        self.page.read_with(&self.cx, |page, _| page.pack(id))
    }

    fn act(&self, id: &str, act: Act) {
        self.page.update(&mut self.cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(id, act))
        });
    }

    fn come_to(&self, id: &str) {
        self.act(id, Act::Open);
    }

    /// Whether it was so each time that the page has shown something else, from now on.
    fn watch(&self, id: &str, is_so: fn(&Pack) -> bool) -> impl Fn() -> bool + use<> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (notes, id) = (seen.clone(), id.to_owned());
        self.cx.clone().update(|cx| {
            let note = move |page: Entity<Desk<dyn Source>>, cx: &mut App| {
                notes.borrow_mut().push(is_so(&page.read(cx).pack(&id)));
            };
            cx.observe(&self.page, note).detach();
        });
        move || seen.borrow().iter().all(|was_so| *was_so)
    }

    #[track_caller]
    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            panic!("it never came to it that {what}");
        }
    }
}

fn is_all_known(reading: &Reading) -> bool {
    let mut all = reading.contents.iter();
    let places = [reading.worlds, reading.screenshots, reading.settings];
    all.all(|state| *state == State::Here) && places == [State::Here; 3]
}

#[test]
fn a_page_is_there_at_once() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("somebody_comes_and_goes", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn somebody_comes_and_goes(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let launcher = launcher(&folder.join("moru"), NOWHERE);
    let threads = Runtime::new().unwrap();
    let make = |name: &str| {
        let pack = Instance::new(name, &Version::vanilla("1.21.1")).unwrap();
        threads.block_on(launcher.save(&pack)).unwrap();
        pack
    };
    let others: Vec<_> = (0..OTHERS)
        .map(|one| make(&format!("Other {one}")))
        .collect();
    let tales = make("Tales");
    let game = launcher.game_folder(&tales);
    put(&game, "saves/First/level.dat", &level("First"));
    put(&game, "screenshots/2026-12-31_10.00.00.png", b"-");
    put_mod(&game, "first");

    let trial = Trial::new(launcher, cx);
    let tales = tales.id;
    let worlds = || {
        let pack = trial.now(&tales);
        let names = pack.worlds.iter().map(|world| world.name.to_string());
        names.collect::<Vec<_>>()
    };
    let mods = || trial.now(&tales).content(Kind::Mods).len();

    // Nobody has been on the page yet.
    trial.until("moru has looked where he has played", || {
        trial.now(&tales).reading.worlds == State::Here
    });
    let pack = trial.now(&tales);
    assert_eq!(worlds(), ["First"]);
    assert_eq!(pack.reading.screenshots, State::Here);
    assert_eq!(pack.screenshots.len(), 1);
    // How many mods there are their names have told, and nobody has listed them.
    assert_eq!(pack.state(Kind::Mods), State::Looking);
    assert_eq!(pack.total(Kind::Mods), Some(1));

    trial.come_to(&tales);
    trial.until("all of it is read", || {
        is_all_known(&trial.now(&tales).reading)
    });
    assert_eq!(mods(), 1);

    // He looks at others. Meanwhile another program changes the first one.
    for other in &others {
        trial.come_to(&other.id);
        trial.until("another one is read", || {
            is_all_known(&trial.now(&other.id).reading)
        });
    }
    put(&game, "saves/Second/level.dat", &level("Second"));
    put(&game, "screenshots/2026-12-31_11.00.00.png", b"-");
    put_mod(&game, "second");

    // What he left is there when he comes back, and nothing of it goes while it is read again.
    assert_eq!((worlds().len(), mods()), (1, 1));
    let was_whole = trial.watch(&tales, |pack| {
        is_all_known(&pack.reading) && !pack.worlds.is_empty()
    });
    trial.come_to(&tales);
    trial.until("what is new in it is there", || {
        let shots = trial.now(&tales).screenshots.len();
        (worlds().len(), shots, mods()) == (2, 2, 2)
    });
    assert!(was_whole());
}

#[test]
fn a_pack_that_has_just_come_isnt_empty() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("somebody_waits_for_a_pack", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn somebody_waits_for_a_pack(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let launcher = launcher(&folder.join("moru"), NOWHERE);
    let missing = json!({
        "path": "mods/more.jar", "hashes": { "sha1": "0".repeat(40) }, "fileSize": 7,
        "downloads": [format!("{NOWHERE}/more.jar")],
    });
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "1.0", "name": "Tales",
        "files": [missing], "dependencies": { "minecraft": "1.21.1" },
    });
    let index = index.to_string();
    let member = NewMember {
        name: "modrinth.index.json",
        data: index.as_bytes(),
        deflate: true,
    };
    let file = folder.join("Tales.mrpack");
    fs::write(&file, write_zip(&[member]).unwrap()).unwrap();
    let tales = Runtime::new().unwrap().block_on(async {
        let pack = launcher.open_file(&file, &CancellationToken::new()).await;
        launcher.begin_new("Tales", &pack.unwrap(), None).await
    });
    let tales = tales.unwrap();
    let note = launcher.home(&tales.id).unwrap().join("coming.json");
    let game = launcher.game_folder(&tales);

    let trial = Trial::new(launcher, cx);
    trial.come_to(&tales.id);
    (0..20).for_each(|_| apart::go_on(cx));
    assert!(trial.now(&tales.id).coming.is_some());

    // Now all of it is there.
    let was_never_empty = trial.watch(&tales.id, |pack| {
        pack.coming.is_some() || !pack.has_nothing()
    });
    put_mod(&game, "first");
    fs::remove_file(note).unwrap();
    let engine = &trial.engine;
    engine.update(&mut cx.clone(), |engine, cx| engine.look_at(&tales.id, cx));
    trial.until("its mods are there", || {
        trial.now(&tales.id).content(Kind::Mods).len() == 1
    });
    assert!(was_never_empty());
}

/// Stands in for Modrinth, with two versions of one pack.
fn modrinth() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            answer(stream);
        }
    });
    address
}

fn answer(mut stream: TcpStream) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let version = |id: &str, number: &str, day: u32| {
        json!({
            "id": id, "project_id": "PROJ", "version_number": number, "version_type": "release",
            "date_published": format!("2026-12-{day:02}T09:00:00Z"), "game_versions": ["1.21.1"],
            "loaders": ["fabric"], "dependencies": [], "files": [{
                "hashes": { "sha1": "0".repeat(40) }, "url": format!("{NOWHERE}/{id}.mrpack"),
                "filename": format!("Tales-{number}.mrpack"), "primary": true, "size": 7,
            }],
        })
    };
    let (status, answer) = match question.contains("/modrinth/project/PROJ/version?") {
        true => (
            "200 OK",
            json!([version("new", "3.2.0", 20), version("old", "3.1.0", 10)]),
        ),
        false => ("404 Not Found", Value::Null),
    };
    let answer = answer.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.len()
    );
    stream.write_all((head + &answer).as_bytes()).ok();
}

#[test]
fn a_version_is_known_by_the_name_of_its_site() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_version_with_another_name", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_version_with_another_name(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let launcher = launcher(&folder.join("moru"), &modrinth());
    let mut tales = Instance::new("Tales", &Version::vanilla("1.21.1")).unwrap();
    tales.source = Some(From {
        site: Site::Modrinth,
        project: Some("PROJ".to_owned()),
        version: Some("old".to_owned()),
        name: "Tales".to_owned(),
        version_name: "v3.1.0".to_owned(),
    });
    let threads = Runtime::new().unwrap();
    threads.block_on(launcher.save(&tales)).unwrap();
    let trial = Trial::new(launcher, cx);
    let id = &*tales.id;
    let versions = || trial.page.read_with(cx, |page, _| page.versions(id));

    trial.come_to(id);
    trial.act(id, Act::FindVersions);
    trial.until("the site has answered", || !versions().list.is_empty());
    // The list has the one that is here, and there is a newer one than that.
    let pack = trial.now(id);
    assert!(versions().version(&pack.version).is_some());
    let newer = versions().newer_than(&pack.version).cloned();
    assert_eq!(newer.unwrap().name, "3.2.0");
    // Whoever reads its page meanwhile reads the same word as before, until the next time.
    assert_eq!(pack.version_read.as_deref(), Some("v3.1.0"));
    trial.come_to(id);
    trial.until("it has the name of its site", || {
        trial.now(id).version_read.is_none()
    });
}
