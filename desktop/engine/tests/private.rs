//! What moru.gg hears of the packs on this computer without anybody having asked it for something, and what of its answers is
//! offered.

mod apart;

use std::{
    env, fs,
    fs::OpenOptions,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language};
use moru_home::data::Source as Home;
use moru_launcher::{Config, Instance, Launcher, Site, Source, Version};
use moru_pack::data::{Act, ByName, Gift, Source as Pages};
use moru_settings::data::{Act as Turn, Source as Settings};
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// A pack somebody has put together himself, by the name he gave it.
const OWN: &str = "Secretville";
/// One that is on CurseForge, by its number there.
const NUMBER: &str = "925200";
/// What they are called here.
const PACKS: [&str; 2] = ["own", "known"];

/// What was asked, a line each.
const ASKED: &str = "asked.txt";
/// Where moru.gg would say what is in the translation, which nobody can read here.
const IN_IT: &str = "/api/packs/1/lock";
/// As long as this lies there it doesn't even answer that.
const HELD: &str = "held";

/// Somebody who stands in for every site, and writes down what he is asked. All he has is a translation of the pack with the
/// number.
fn stand_in(folder: &Path) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = folder.join(ASKED);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            answer(stream, &asked);
        }
    });
    address
}

fn answer(mut stream: TcpStream, asked: &Path) {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let held = asked.with_file_name(HELD);
    let asked = OpenOptions::new().create(true).append(true).open(asked);
    writeln!(asked.unwrap(), "{question}").unwrap();
    while question.contains(IN_IT) && held.exists() {
        thread::sleep(Duration::from_millis(10));
    }
    let found = match question.contains(&by_number()) {
        true => {
            r#"{"pack_id":"1","modpack_version":"7.0","url":"","download_url":"","has_lock":true}"#
        }
        false => "",
    };
    let found = format!(r#"{{"candidates":[{found}]}}"#);
    let answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{found}",
        found.len()
    );
    stream.write_all(answer.as_bytes()).ok();
}

fn by_number() -> String {
    format!("curseforge_id={NUMBER}")
}

#[test]
fn nobody_hears_of_a_pack_somebody_has_made_himself() {
    let folder = tempfile::tempdir().unwrap();
    let site = stand_in(folder.path());
    apart::start("a_start_with_two_packs", folder.path(), &site);
}

#[test]
fn nobody_is_asked_by_itself_once_somebody_has_turned_that_off() {
    let folder = tempfile::tempdir().unwrap();
    let site = stand_in(folder.path());
    apart::start("a_start_where_it_is_turned_off", folder.path(), &site);
    fs::remove_file(folder.path().join(ASKED)).unwrap();
    apart::start("a_start_where_it_is_off", folder.path(), &site);
}

#[test]
fn a_pack_with_mangchi_is_offered_nothing_before_it_is_known_what_that_brings() {
    let folder = tempfile::tempdir().unwrap();
    let site = stand_in(folder.path());
    fs::write(folder.path().join(HELD), "").unwrap();
    apart::start("a_start_with_mangchi", folder.path(), &site);
}

/// moru with both packs.
struct Trial {
    folder: PathBuf,
    engine: Entity<Engine>,
    home: Entity<Desk<dyn Home>>,
    page: Entity<Desk<dyn Pages>>,
    settings: Entity<Desk<dyn Settings>>,
    cx: TestAppContext,
}

impl Trial {
    /// `mangchi`: the file of it in the one with the number. None when the test wasn't started with a folder of its own.
    fn new(cx: &TestAppContext, mangchi: Option<&str>) -> Option<Self> {
        let folder = apart::folder(cx)?;
        let (root, site) = (folder.join("moru"), env::var("MORU_SITE").unwrap());
        let launcher = Launcher::new(Config {
            curseforge_key: Some("trial".to_owned()),
            curseforge: Some(site.clone()),
            words: Some(site),
            ..Config::new(root.clone(), "moru-gg/moru-app/test (moru.gg)")
        });
        let launcher = launcher.unwrap();
        let mut own = Instance::new(OWN, &Version::vanilla("1.21.1")).unwrap();
        // As a file from who knows where, which has a name in it as well.
        own.source = Some(Source {
            site: Site::File,
            project: None,
            version: None,
            name: OWN.to_owned(),
            version_name: "1.0".to_owned(),
        });
        let mut known = Instance::new("All the Mods 10", &Version::vanilla("1.21.1")).unwrap();
        known.mangchi = mangchi.map(str::to_owned);
        known.source = Some(Source {
            site: Site::CurseForge,
            project: Some(NUMBER.to_owned()),
            version: None,
            name: "All the Mods 10".to_owned(),
            version_name: "7.0".to_owned(),
        });
        let threads = Runtime::new().unwrap();
        for (mut pack, id) in [own, known].into_iter().zip(PACKS) {
            pack.id = id.to_owned();
            threads.block_on(launcher.save(&pack)).unwrap();
        }

        Some(cx.clone().update(|app| {
            moru_frame::init(Tone::Dark, Language::Korean, app).unwrap();
            let engine = app.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
            Self {
                folder,
                home: moru_engine::home(&engine, app),
                page: moru_engine::pack(&engine, app),
                settings: moru_engine::settings(&engine, app),
                engine,
                cx: cx.clone(),
            }
        }))
    }

    fn act(&self, act: Act) {
        self.page.update(&mut self.cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(PACKS[0], act))
        });
    }

    /// Opens the pages of both and gives it time.
    fn look_around(&self) {
        let knows = |engine: &Engine, _: &_| engine.knows_packs();
        self.until("the packs are read", || {
            self.engine.read_with(&self.cx, knows)
        });
        for id in PACKS {
            self.page.update(&mut self.cx.clone(), |page, cx| {
                page.act(cx, |page| page.act(id, Act::Open))
            });
        }
        (0..100).for_each(|_| apart::go_on(&self.cx));
    }

    fn turn(&self, finds: bool) {
        self.settings.update(&mut self.cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(Turn::LookFirst(finds)))
        });
    }

    /// None as long as the settings aren't here.
    fn finds(&self) -> Option<bool> {
        let finds = |page: &Desk<dyn Settings>, _: &_| {
            Some(page.settings().translating.as_ref()?.looks_first)
        };
        self.settings.read_with(&self.cx, finds)
    }

    /// Whether the translation there is of the one with the number is offered: in the list, and on its page.
    fn offered(&self) -> [bool; 2] {
        let in_the_list = |home: &Desk<dyn Home>, _: &_| {
            let library = home.library();
            let mut packs = library.packs.iter();
            packs.any(|pack| pack.id == PACKS[1] && pack.offer.is_some())
        };
        let gift = |page: &Desk<dyn Pages>, _: &_| page.pack(PACKS[1]).gift.clone();
        let gift = self.page.read_with(&self.cx, gift);
        [
            self.home.read_with(&self.cx, in_the_list),
            matches!(gift, Some(Gift::Offered(_))),
        ]
    }

    fn asked(&self) -> String {
        fs::read_to_string(self.folder.join(ASKED)).unwrap_or_default()
    }

    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            panic!("it never came to it that {what}: {}", self.asked());
        }
    }

    fn until_asked_for(&self, what: &str) {
        self.until(&format!("{what} is asked"), || self.asked().contains(what));
    }

    fn find_by_name(&self) {
        self.act(Act::FindByName);
        self.until_asked_for(&format!("modpack_name={OWN}"));
        let by_name = |page: &Desk<dyn Pages>, _: &_| page.pack(PACKS[0]).by_name;
        self.until("the answer is on the page", || {
            self.page.read_with(&self.cx, by_name) == Some(ByName::Nothing)
        });
    }
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_with_two_packs(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx, None) else {
        return;
    };
    // The start, and the cards.
    trial.until_asked_for(&by_number());
    trial.look_around();
    assert!(!trial.asked().contains(OWN), "{}", trial.asked());

    // Now he says so.
    trial.find_by_name();
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_where_it_is_turned_off(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx, None) else {
        return;
    };
    trial.until_asked_for(&by_number());
    trial.look_around();
    let kept = trial.folder.join("moru/offers.json");
    trial.until("one is offered", || {
        trial.offered() == [true; 2] && kept.exists()
    });
    trial.turn(false);
    trial.until("it goes", || {
        trial.offered() == [false; 2] && !kept.exists()
    });
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_where_it_is_off(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx, None) else {
        return;
    };
    trial.until("it is still off", || trial.finds() == Some(false));
    trial.look_around();
    let asked = trial.asked();
    assert!(!asked.contains("/translations/"), "{asked}");
    assert_eq!(trial.offered(), [false; 2]);

    // Whoever presses for it is answered.
    trial.find_by_name();
    assert!(!trial.asked().contains(&by_number()), "{}", trial.asked());

    trial.turn(true);
    trial.until_asked_for(&by_number());
    trial.until("it is offered again", || trial.offered() == [true; 2]);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_with_mangchi(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx, Some("mangchi.jar")) else {
        return;
    };
    let is_offered = || trial.offered()[0];
    let is_counted = |engine: &Engine, _: &_| engine.tally(PACKS[1]).is_some();
    trial.until_asked_for(IN_IT);
    trial.until("it is counted", || {
        trial.engine.read_with(&trial.cx, is_counted)
    });
    assert!(!is_offered());

    // Nobody can tell, and somebody may want it.
    fs::remove_file(trial.folder.join(HELD)).unwrap();
    trial.until("it is offered", is_offered);
}
