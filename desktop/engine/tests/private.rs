//! What moru.gg hears of the packs on this computer without anybody having asked it for something.

mod apart;

use std::{
    env, fs,
    fs::OpenOptions,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
};

use gpui::{AppContext as _, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language};
use moru_launcher::{Config, Instance, Launcher, Site, Source, Version};
use moru_pack::data::{Act, ByName, Source as Pages};
use moru_ui::Tone;
use tokio::runtime::Runtime;

/// A pack somebody has put together himself, by the name he gave it.
const OWN: &str = "Secretville";
/// One that is on CurseForge, by its number there.
const NUMBER: &str = "925200";

/// What was asked, a line each.
const ASKED: &str = "asked.txt";

/// Somebody who stands in for every site, has nothing, and writes down what he is asked.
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
    let asked = OpenOptions::new().create(true).append(true).open(asked);
    writeln!(asked.unwrap(), "{question}").unwrap();
    let nothing = r#"{"candidates":[]}"#;
    let answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{nothing}",
        nothing.len()
    );
    stream.write_all(answer.as_bytes()).ok();
}

#[test]
fn nobody_hears_of_a_pack_somebody_has_made_himself() {
    let folder = tempfile::tempdir().unwrap();
    let site = stand_in(folder.path());
    apart::start("a_start_with_two_packs", folder.path(), &site);
}

struct Trial {
    folder: PathBuf,
    cx: TestAppContext,
}

impl Trial {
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
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_start_with_two_packs(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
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
    known.source = Some(Source {
        site: Site::CurseForge,
        project: Some(NUMBER.to_owned()),
        version: None,
        name: "All the Mods 10".to_owned(),
        version_name: "7.0".to_owned(),
    });
    let threads = Runtime::new().unwrap();
    for pack in [&own, &known] {
        threads.block_on(launcher.save(pack)).unwrap();
    }

    let engine = cx.update(|cx| {
        moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
        cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx))
    });
    let trial = Trial {
        folder,
        cx: cx.clone(),
    };
    // The start, and the cards.
    trial.until_asked_for(&format!("curseforge_id={NUMBER}"));

    // Its page.
    let page = cx.update(|cx| moru_engine::pack(&engine, cx));
    page.update(cx, |page, cx| {
        page.act(cx, |page| page.act(&own.id, Act::Open))
    });
    for _ in 0..100 {
        apart::go_on(&trial.cx);
    }
    assert!(!trial.asked().contains(OWN), "{}", trial.asked());

    // Now he says so.
    page.update(cx, |page, cx| {
        page.act(cx, |page| page.act(&own.id, Act::FindByName))
    });
    trial.until_asked_for(&format!("modpack_name={OWN}"));
    let has_none = |page: &Desk<dyn Pages>| page.pack(&own.id).by_name == Some(ByName::Nothing);
    trial.until("the answer is on the page", || {
        page.read_with(cx, |page, _| has_none(page))
    });
}
