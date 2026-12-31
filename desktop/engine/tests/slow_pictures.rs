//! Whoever scrolls through thousands of packs asks for many more pictures than come at once. All else goes on meanwhile.

mod apart;

use std::{
    cell::Cell,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    thread,
};

use gpui::{AppContext as _, TestAppContext};
use moru_core::archive::{NewMember, write_zip};
use moru_engine::{Engine, Kept};
use moru_frame::Language;
use moru_launcher::{CancellationToken, Config, Launcher};
use moru_ui::Tone;
use serde_json::json;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";
/// More than there may be threads that wait.
const PICTURES: usize = 600;

/// A site that sends no picture before somebody lets it.
#[derive(Clone, Default)]
struct Slow {
    sends: Arc<(Mutex<bool>, Condvar)>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Slow {
    fn open(&self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let site = self.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let site = site.clone();
                thread::spawn(move || site.answer(stream));
            }
        });
        address
    }

    fn answer(&self, mut stream: TcpStream) {
        let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
        self.asked.lock().unwrap().extend(lines.next());
        lines.find(String::is_empty);
        let (sends, changed) = &*self.sends;
        let waits = changed.wait_while(sends.lock().unwrap(), |sends| !*sends);
        drop(waits.unwrap());
        let picture = "HTTP/1.1 200 OK\r\ncontent-length: 1\r\nconnection: close\r\n\r\nP";
        stream.write_all(picture.as_bytes()).ok();
    }

    fn send(&self) {
        *self.sends.0.lock().unwrap() = true;
        self.sends.1.notify_all();
    }

    /// The how manyth it was asked for this picture.
    fn place(&self, picture: usize) -> Option<usize> {
        let asked = self.asked.lock().unwrap();
        let of = format!(" /{picture}.png ");
        asked.iter().position(|question| question.contains(&of))
    }
}

#[test]
fn a_pack_opens_while_hundreds_of_pictures_are_awaited() {
    let folder = tempfile::tempdir().unwrap();
    apart::start("pictures_that_take_long", folder.path(), NOWHERE);
}

#[gpui::test]
#[ignore = "started by the test above"]
fn pictures_that_take_long(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let root = folder.join("moru");
    let launcher = Launcher::new(Config {
        curseforge: Some(NOWHERE.to_owned()),
        sites: Some(NOWHERE.to_owned()),
        words: Some(NOWHERE.to_owned()),
        ..Config::new(&root, "test")
    });
    let launcher = launcher.unwrap();
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "Tales",
        "files": [], "dependencies": { "minecraft": "1.21.1" },
    });
    let index = index.to_string();
    let members = [
        ("modrinth.index.json", index.as_str()),
        ("overrides/a", "a"),
    ];
    let members = members.map(|(name, text)| NewMember {
        name,
        data: text.as_bytes(),
        deflate: true,
    });
    let file = folder.join("Tales.mrpack");
    fs::write(&file, write_zip(&members).unwrap()).unwrap();

    let engine = cx.update(|cx| cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx)));
    let site = Slow::default();
    let address = site.open();
    engine.read_with(cx, |engine, _| {
        for picture in 0..PICTURES {
            assert_eq!(engine.picture(&format!("{address}/{picture}.png")), None);
        }
    });
    cx.run_until_parked();

    let is_open = Rc::new(Cell::new(false));
    let opened = is_open.clone();
    cx.update(|cx| {
        engine.update(cx, |engine, cx| {
            let launcher = engine.launcher().clone();
            let open = async move || launcher.open_file(&file, &CancellationToken::new()).await;
            engine.work(open, cx, move |_, pack, _| opened.set(pack.is_ok()));
        });
    });
    apart::until(cx, || is_open.get()).expect("the pack is opened");

    site.send();
    let here = || engine.read_with(cx, |engine, _| engine.gallery().count());
    apart::until(cx, || here() == PICTURES).expect("all pictures come");
    // Those he has come to by now go before what he has scrolled past.
    assert!(site.place(PICTURES - 1) < site.place(PICTURES / 2));
}
