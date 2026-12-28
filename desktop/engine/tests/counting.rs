//! A cover says how much of its pack speaks Korean. It goes by what is in the pack now, without anybody opening it for that.

mod apart;

use std::{
    cell::RefCell,
    fs::{self, File},
    path::PathBuf,
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use moru_core::archive::{NewMember, write_zip};
use moru_engine::{Engine, Kept, Tally};
use moru_frame::{Desk, Language, Said, Undo};
use moru_launcher::{Config, Instance, Launcher, LoaderKind, LoaderVersion, Mangchi, Version};
use moru_pack::data::{Act, Kind, Source};
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

const MOD: &str = "mods/tales.jar";

/// A mod with two things, one of which has a Korean name, and a book that only Mangchi can show in Korean.
fn tales() -> Vec<u8> {
    let files = [
        ("fabric.mod.json", r#"{"id": "tales", "version": "1"}"#),
        (
            "assets/tales/lang/en_us.json",
            r#"{"item.tales.quill": "Quill", "item.tales.ink": "Ink bottle"}"#,
        ),
        (
            "assets/tales/lang/ko_kr.json",
            r#"{"item.tales.quill": "깃펜"}"#,
        ),
        (
            "data/tales/patchouli_books/tales/en_us/entries/first.json",
            r#"{"name": "First page", "pages": [{"type": "patchouli:text", "text": "Once upon a time"}]}"#,
        ),
    ];
    let members = files.map(|(name, text)| NewMember {
        name,
        data: text.as_bytes(),
        deflate: true,
    });
    write_zip(&members).unwrap()
}

/// moru with two packs that have the same mod.
struct Trial {
    engine: Entity<Engine>,
    page: Entity<Desk<dyn Source>>,
    packs: [Instance; 2],
    undo: Rc<RefCell<Option<Undo>>>,
    cx: TestAppContext,
}

impl Trial {
    /// Both have been counted. None when the test wasn't started with a folder of its own.
    fn new(cx: &TestAppContext) -> Option<Self> {
        let folder = apart::folder(cx)?;
        cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
        let root = folder.join("moru");
        let mangchi = Mangchi {
            jar: folder.join("mangchi.jar"),
            files: None,
            fonts: None,
        };
        let config = Config {
            mangchi: Some(mangchi),
            sites: Some(NOWHERE.to_owned()),
            ..Config::new(&root, "test")
        };
        let launcher = Launcher::new(config).unwrap();
        // In this game Mangchi runs with Fabric, and not with Quilt.
        let version = Version {
            game: "1.19.2".to_owned(),
            loader: Some(LoaderVersion {
                kind: LoaderKind::Fabric,
                version: "0.16.9".to_owned(),
            }),
        };
        let packs = ["Tales", "More tales"].map(|name| Instance::new(name, &version).unwrap());
        let threads = Runtime::new().unwrap();
        for pack in &packs {
            threads.block_on(launcher.save(pack)).unwrap();
            let jar = launcher.game_folder(pack).join(MOD);
            fs::create_dir_all(jar.parent().unwrap()).unwrap();
            fs::write(jar, tales()).unwrap();
        }

        let undo = Rc::<RefCell<Option<Undo>>>::default();
        let hears = undo.clone();
        let hear = move |_, said: &Said, _: &mut App| {
            if said.undo.is_some() {
                hears.replace(said.undo.clone());
            }
        };
        let (engine, page) = cx.update(|cx| {
            let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
            cx.subscribe(&engine, hear).detach();
            let page = moru_engine::pack(&engine, cx);
            (engine, page)
        });
        let trial = Self {
            engine,
            page,
            packs,
            undo,
            cx: cx.clone(),
        };
        trial.until("both are counted", || {
            trial.packs.iter().all(|pack| trial.tally(pack).is_some())
        });
        Some(trial)
    }

    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            panic!("it never came to it that {what}");
        }
    }

    /// Lets more time go by than moru waits for before it counts.
    fn wait(&self) {
        (0..75).for_each(|_| apart::go_on(&self.cx));
    }

    fn tally(&self, pack: &Instance) -> Option<Tally> {
        self.engine
            .read_with(&self.cx, |engine, _| engine.tally(&pack.id))
    }

    fn act(&self, pack: &Instance, act: Act) {
        self.page.update(&mut self.cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&pack.id, act))
        });
    }

    /// Somebody comes to its page, and sees what is in it.
    fn open(&self, pack: &Instance) {
        self.act(pack, Act::Open);
        self.until("its mod is on the page", || {
            self.page
                .read_with(&self.cx, |page, _| !page.pack(&pack.id).mods.is_empty())
        });
    }

    /// Takes back what was done last.
    fn undo(&self) {
        let undo = self.undo.take().expect("it can be taken back");
        let mut window = self.cx.clone().add_empty_window();
        window.update(|window, cx| undo(window, cx));
    }

    /// The folder moru has for it.
    fn home(&self, pack: &Instance) -> PathBuf {
        self.engine
            .read_with(&self.cx, |engine, _| engine.launcher().home(&pack.id))
            .unwrap()
    }

    /// Its mod, as long as it is switched on.
    fn jar(&self, pack: &Instance) -> PathBuf {
        self.engine.read_with(&self.cx, |engine, _| {
            engine.launcher().game_folder(pack).join(MOD)
        })
    }
}

fn start(test: &str) {
    let folder = tempfile::tempdir().unwrap();
    apart::start(test, folder.path(), NOWHERE);
}

#[test]
fn a_pack_counts_as_before_once_its_loader_is_back_and_no_other_is_counted_again() {
    start("a_loader_there_and_back");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_loader_there_and_back(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    let [pack, other] = &trial.packs;
    let [before, of_other] = [pack, other].map(|pack| trial.tally(pack).unwrap());
    trial.open(pack);
    trial.act(pack, Act::ChangeLoader("Quilt".into(), "0.26.4".into()));
    trial.until("nobody waits for its book any more", || {
        trial.tally(pack).is_some_and(|now| now.all < before.all)
    });

    // Somebody throws a mod out of the other one behind moru's back: that shows whether it is counted.
    fs::remove_file(trial.jar(other)).unwrap();
    trial.undo();
    trial.until("the book counts again", || {
        trial.tally(pack) == Some(before)
    });
    trial.wait();
    assert_eq!(trial.tally(other), Some(of_other));
    trial.act(other, Act::Open);
    trial.until("the other one is counted when somebody opens it", || {
        trial.tally(other) != Some(of_other)
    });
}

#[test]
fn a_mod_counts_again_as_soon_as_it_is_back() {
    start("a_mod_that_goes_and_comes_back");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_mod_that_goes_and_comes_back(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx) else { return };
    let pack = &trial.packs[0];
    let before = trial.tally(pack);
    trial.open(pack);
    let switch = |on| {
        let mods = vec![MOD.into()];
        trial.act(pack, Act::Enable(Kind::Mods, mods, on));
    };
    let is_without = || trial.tally(pack).is_some_and(|now| now.all == 0);
    let is_as_before = || trial.tally(pack) == before;
    switch(false);
    trial.until("it doesn't count any more", is_without);
    trial.undo();
    trial.until("it counts again", is_as_before);
    switch(false);
    trial.until("it doesn't count any more", is_without);

    // Another moru has the folder for itself, and for longer than it takes to count.
    let lock = File::open(trial.home(pack).join("lock")).unwrap();
    lock.lock().unwrap();
    switch(true);
    trial.wait();
    assert!(!trial.jar(pack).exists());
    lock.unlock().unwrap();
    trial.until("it counts again", is_as_before);
}
