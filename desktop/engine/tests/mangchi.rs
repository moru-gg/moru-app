//! Whoever starts his games from another launcher's list only ever opens moru after an update, and nobody gets a mod he wasn't
//! asked about.
// What stands in for a game is found by its name, as on Linux.
#![cfg(target_os = "linux")]

mod apart;

use std::{cell::RefCell, fs, os::unix::fs::symlink, path::Path, process::Command, rc::Rc, slice};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_accounts::data::Act as OnAccounts;
use moru_engine::{Engine, HandsOver, Kept, StartOf, Unanswered};
use moru_frame::{Answer, Language};
use moru_launcher::{
    Config, Door, Instance, Launcher, LoaderKind, LoaderVersion, Mangchi, Version,
};
use moru_settings::data::Act as OnSettings;
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// Two builds, with the same name and equally long.
const OLD: &str = "an old build";
const NEW: &str = "the new one!";

const JAR: &str = "mangchi-0.1.0.jar";

/// The one whose packs lie in `folder`, with the Mangchi that is there.
fn launcher(folder: &Path) -> Launcher {
    let mangchi = Mangchi {
        jar: folder.join(JAR),
        files: None,
        fonts: None,
    };
    let config = Config {
        mangchi: Some(mangchi),
        curseforge: Some(NOWHERE.to_owned()),
        sites: Some(NOWHERE.to_owned()),
        words: Some(NOWHERE.to_owned()),
        ..Config::new(folder.join("moru"), "test")
    };
    Launcher::new(config).unwrap()
}

fn open(folder: &Path, cx: &mut TestAppContext) -> Entity<Engine> {
    let kept = Kept::read(&folder.join("moru"));
    cx.update(|cx| cx.new(|cx| Engine::new(launcher(folder), kept, cx)))
}

fn fabric() -> Version {
    Version {
        game: "1.20.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.16.9".to_owned(),
        }),
    }
}

/// What lies among the mods of a pack under Mangchi's name.
fn inside(launcher: &Launcher, pack: &Instance) -> Option<String> {
    let there = launcher.game_folder(pack).join("mods").join(JAR);
    fs::read_to_string(there).ok()
}

#[test]
fn a_newer_moru_that_is_only_opened_brings_its_mangchi_into_the_packs() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_start_after_an_update", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_after_an_update(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let jar = folder.join(JAR);
    fs::write(&jar, OLD).unwrap();
    let before = launcher(&folder);
    let packs = ["Pack", "Played"].map(|name| Instance::new(name, &fabric()).unwrap());
    Runtime::new().unwrap().block_on(async {
        for pack in &packs {
            before.save(pack).await.unwrap();
            let answer = before.answer_mangchi(slice::from_ref(&pack.id), true);
            answer.await.unwrap();
        }
    });
    let has = |pack: &Instance, build: &str| inside(&before, pack).as_deref() == Some(build);
    assert!(packs.iter().all(|pack| has(pack, OLD)));

    // The official launcher has started one of them before moru was updated.
    let [pack, played] = &packs;
    let java = folder.join("java");
    symlink("/bin/sleep", &java).unwrap();
    let mut game = Command::new(java);
    let game = game.arg("60").current_dir(before.game_folder(played));
    let mut game = game.spawn().unwrap();

    fs::write(&jar, NEW).unwrap();
    let engine = open(&folder, cx);
    apart::until(cx, || has(pack, NEW)).expect("it comes into the pack");
    let runs = |engine: &Engine| {
        engine
            .pack(&played.id)
            .is_some_and(|pack| pack.phase.is_on())
    };
    let is_seen = || engine.read_with(cx, |engine, _| runs(engine));
    apart::until(cx, is_seen).expect("the game is seen");
    assert!(has(played, OLD));
    game.kill().unwrap();
    game.wait().unwrap();
    apart::until(cx, || has(played, NEW)).expect("it comes when the game has ended");
}

#[test]
fn a_pack_starts_once_somebody_has_said_whether_it_gets_mangchi() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("the_first_start_of_a_pack", folder.path(), NOWHERE);
}

/// Whoever starts packs here, where nobody has an account: every start that begins goes to the official launcher.
struct Starts {
    engine: Entity<Engine>,
    begun: Rc<RefCell<Vec<String>>>,
    cx: TestAppContext,
}

impl Starts {
    fn new(engine: Entity<Engine>, cx: &mut TestAppContext) -> Self {
        let begun = Rc::<RefCell<Vec<String>>>::default();
        let hears = begun.clone();
        let hear = move |_, HandsOver(pack): &HandsOver, _: &mut gpui::App| {
            hears.borrow_mut().push(pack.to_string());
        };
        cx.update(|cx| cx.subscribe(&engine, hear).detach());
        let starts = Self {
            engine,
            begun,
            cx: cx.clone(),
        };
        starts.until("the packs are known", |engine| engine.knows_packs());
        starts
    }

    fn until(&self, what: &str, is_so: impl Fn(&Engine) -> bool) {
        let is_so = || self.engine.read_with(&self.cx, |engine, _| is_so(engine));
        apart::until(&self.cx, is_so).unwrap_or_else(|()| panic!("it isn't so that {what}"));
    }

    fn play(&mut self, pack: &Instance) {
        self.engine.update(&mut self.cx, |engine, cx| {
            engine.play(&pack.id, Door::Title, cx)
        });
    }

    fn question(&mut self) -> Option<Unanswered> {
        self.engine
            .update(&mut self.cx, |engine, _| engine.unanswered())
    }

    /// Plays it and is asked, before anything has begun.
    fn asked(&mut self, pack: &Instance) -> Unanswered {
        self.play(pack);
        self.is_asked()
    }

    fn is_asked(&mut self) -> Unanswered {
        for _ in 0..1000 {
            if let Some(start) = self.question() {
                assert!(self.begun.borrow().is_empty());
                let jobs = |engine: &Engine, _: &gpui::App| engine.jobs().count();
                assert_eq!(self.engine.read_with(&self.cx, jobs), 0);
                return start;
            }
            apart::go_on(&self.cx);
        }
        panic!("nobody asks");
    }

    fn answer(&mut self, start: Unanswered, put: bool, always: bool) {
        self.engine.update(&mut self.cx, |engine, cx| {
            engine.go_on_starting(start, Answer { put, always }, cx)
        });
    }

    /// Is there until these starts have begun, one after the other, and all are over.
    fn have_begun(&mut self, packs: &[&Instance]) {
        let ids: Vec<_> = packs.iter().map(|pack| pack.id.clone()).collect();
        let begun = self.begun.clone();
        self.until("they have begun, and are over", |engine| {
            let mut all = engine.packs().iter();
            *begun.borrow() == ids && !all.any(|pack| pack.phase.is_on())
        });
        assert!(self.question().is_none(), "it asks about one that starts");
        self.begun.borrow_mut().clear();
    }
}

#[gpui::test]
#[ignore = "started by the test above"]
fn the_first_start_of_a_pack(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    fs::write(folder.join(JAR), NEW).unwrap();
    let disk = launcher(&folder);
    let named = |name, version: &Version| Instance::new(name, version).unwrap();
    let plain = named("Without a loader", &Version::vanilla("1.20.1"));
    let packs = ["Yes", "No", "Always", "Unasked"].map(|name| named(name, &fabric()));
    Runtime::new().unwrap().block_on(async {
        for pack in packs.iter().chain([&plain]) {
            disk.save(pack).await.unwrap();
        }
    });
    let engine = open(&folder, cx);
    let mut starts = Starts::new(engine, cx);
    let [yes, no, always, unasked] = &packs;

    // Mangchi doesn't run in there.
    starts.play(&plain);
    starts.have_begun(&[&plain]);

    // Whoever closes the question hasn't answered it.
    drop(starts.asked(yes));
    let start = starts.asked(yes);
    starts.answer(start, true, false);
    starts.have_begun(&[yes]);
    assert_eq!(inside(&disk, yes).as_deref(), Some(NEW));
    starts.play(yes);
    starts.have_begun(&[yes]);

    let start = starts.asked(no);
    starts.answer(start, false, false);
    starts.have_begun(&[no]);
    starts.play(no);
    starts.have_begun(&[no]);
    assert_eq!(inside(&disk, no), None);

    let start = starts.asked(always);
    starts.answer(start, true, true);
    starts.have_begun(&[always]);
    starts.play(unasked);
    starts.have_begun(&[unasked]);
    let both = [always, unasked].map(|pack| inside(&disk, pack));
    assert_eq!(both, [Some(NEW.to_owned()), Some(NEW.to_owned())]);
}

#[test]
fn whoever_gets_it_unasked_can_have_himself_asked_again() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("a_change_of_mind", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_change_of_mind(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    fs::write(folder.join(JAR), NEW).unwrap();
    let (disk, runtime) = (launcher(&folder), Runtime::new().unwrap());
    let packs = ["Before", "After"].map(|name| Instance::new(name, &fabric()).unwrap());
    runtime.block_on(async {
        for pack in &packs {
            disk.save(pack).await.unwrap();
        }
        disk.put_mangchi_unasked(true).await.unwrap();
    });
    let engine = open(&folder, cx);
    let settings = cx.update(|cx| moru_engine::settings(&engine, cx));
    let mut starts = Starts::new(engine, cx);
    let (seen, there) = (settings.clone(), cx.clone());
    let until = |unasked: Option<bool>| {
        let shown = || seen.read_with(&there, |desk, _| desk.settings().game.puts_mangchi);
        let is_so = || {
            shown() == unasked
                && runtime.block_on(disk.puts_mangchi_unasked()) == unasked.unwrap_or(false)
        };
        apart::until(&there, is_so).unwrap_or_else(|()| panic!("it isn't {unasked:?}"));
    };
    let mut set = |act| settings.update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    let [before, after] = &packs;

    until(Some(true));
    starts.play(before);
    starts.have_begun(&[before]);
    set(OnSettings::PutMangchi(false));
    until(Some(false));
    drop(starts.asked(after));
    // Whoever has it already keeps it, and isn't asked.
    starts.play(before);
    starts.have_begun(&[before]);
    assert_eq!(inside(&disk, before).as_deref(), Some(NEW));
    assert_eq!(inside(&disk, after), None);

    // In English nobody is asked, so there is nothing to choose. What was said in Korean can be taken back.
    set(OnSettings::SetLanguage(Language::English));
    until(None);
    set(OnSettings::PutMangchi(true));
    until(Some(true));
}

#[test]
fn all_packs_go_to_the_official_launcher_after_one_question() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("the_way_of_all_packs", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn the_way_of_all_packs(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    fs::write(folder.join(JAR), NEW).unwrap();
    let official = folder.join(".minecraft");
    fs::create_dir(&official).unwrap();
    fs::write(official.join("launcher_profiles.json"), "{}").unwrap();
    let disk = launcher(&folder);
    let named = |name, version: &Version| Instance::new(name, version).unwrap();
    let plain = named("Without a loader", &Version::vanilla("1.20.1"));
    let [one, other, without] = ["One", "Other", "Without it"].map(|name| named(name, &fabric()));
    Runtime::new().unwrap().block_on(async {
        for pack in [&one, &other, &without, &plain] {
            disk.save(pack).await.unwrap();
        }
        let answer = disk.answer_mangchi(slice::from_ref(&without.id), false);
        answer.await.unwrap();
    });
    let engine = open(&folder, cx);
    let accounts = cx.update(|cx| moru_engine::accounts(&engine, cx));
    let mut starts = Starts::new(engine, cx);
    let mut play = || {
        accounts.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(OnAccounts::PlayOfficially))
        })
    };

    play();
    drop(starts.is_asked());
    play();
    let start = starts.is_asked();
    let StartOf::Official { packs } = &start.of else {
        panic!("it is about the start of one");
    };
    let mut asked: Vec<_> = packs.iter().collect();
    let mut open = [&one.id, &other.id];
    asked.sort();
    open.sort();
    assert_eq!(asked, open);
    starts.answer(start, true, false);
    let has = |pack| inside(&disk, pack).as_deref() == Some(NEW);
    starts.until("both have it", |_| has(&one) && has(&other));
    assert_eq!(inside(&disk, &without), None);
}
