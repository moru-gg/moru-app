//! Looking for packs and mods where there are two sites to choose from.

mod apart;

use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{Arc, Mutex},
    thread,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_browse::data::{self as browse, Found, Query, State};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language, NoCurseForge, Site};
use moru_launcher::{self as launcher, Config, Instance, Launcher, Source, Version};
use moru_pack::data::{self as pack, Kind, Offers};
use moru_ui::Tone;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// Stands in for both, each with one pack and one mod that are called after it.
#[derive(Clone, Default)]
struct Sites {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
    /// CurseForge doesn't know moru's key any more.
    refuses: Arc<Mutex<bool>>,
}

impl Sites {
    fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sites = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            ..Self::default()
        };
        let there = sites.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                there.answer(stream);
            }
        });
        sites
    }

    fn answer(&self, mut stream: TcpStream) {
        let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
        let question = lines.next().unwrap_or_default();
        lines.find(String::is_empty);
        let is_refused = question.contains("/curseforge/") && *self.refuses.lock().unwrap();
        let (status, answer) = match () {
            () if is_refused => ("403 Forbidden", Value::Null),
            () if question.contains("/modrinth/search?") => ("200 OK", modrinth(&question)),
            () if question.contains("/curseforge/mods/search?") => {
                ("200 OK", curseforge(&question))
            }
            () => ("404 Not Found", Value::Null),
        };
        self.asked.lock().unwrap().push(question);
        let answer = answer.to_string();
        let head = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            answer.len()
        );
        stream.write_all((head + &answer).as_bytes()).ok();
    }

    /// How often somebody has looked for something there.
    fn searches(&self, what: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|question| question.contains(what))
            .count()
    }
}

const MODRINTHS: &str = "/modrinth/search?query=&";
const CURSEFORGES: &str = "/curseforge/mods/search?";

fn modrinth(question: &str) -> Value {
    let kind = if question.contains("modpack") {
        "modpack"
    } else {
        "mod"
    };
    json!({
        "hits": [{
            "project_id": "AAAA",
            "project_type": kind,
            "title": format!("A {kind} of Modrinth"),
            "author": "somebody",
            "description": "",
            "downloads": 1,
            "versions": ["1.21.1"],
            "categories": ["fabric"],
            "date_modified": "2026-12-20T09:00:00Z",
        }],
        "total_hits": 1,
    })
}

fn curseforge(question: &str) -> Value {
    let is_mod = question.contains("classId=6&");
    let kind = if is_mod { "mod" } else { "modpack" };
    json!({
        "data": [{
            "id": 1,
            "name": format!("A {kind} of CurseForge"),
            "classId": if is_mod { 6 } else { 4471 },
            "latestFilesIndexes": [],
        }],
        "pagination": { "totalCount": 1 },
    })
}

struct Trial {
    engine: Entity<Engine>,
    launcher: Launcher,
    cx: TestAppContext,
}

impl Trial {
    fn new(cx: &TestAppContext, root: &Path, sites: &Sites, packs: &[Instance]) -> Self {
        let config = Config {
            sites: Some(sites.address.clone()),
            curseforge_key: Some("trial".to_owned()),
            ..Config::new(root, "test")
        };
        let launcher = Launcher::new(config).unwrap();
        let threads = Runtime::new().unwrap();
        for pack in packs {
            threads.block_on(launcher.save(pack)).unwrap();
        }
        let engine = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let (launcher, kept) = (launcher.clone(), Kept::read(root));
            cx.new(|cx| Engine::new(launcher, kept, cx))
        });
        let trial = Self {
            engine,
            launcher,
            cx: cx.clone(),
        };
        let knows = |engine: &Engine, _: &_| engine.knows_packs();
        trial.until("the packs are read", || trial.engine.read_with(cx, knows));
        trial
    }

    fn until(&self, what: &str, is_so: impl Fn() -> bool) {
        if apart::until(&self.cx, is_so).is_err() {
            panic!("it never came to it that {what}");
        }
    }
}

fn start(test: &str) {
    let folder = tempfile::tempdir().unwrap();
    apart::start(test, folder.path(), NOWHERE);
}

#[test]
fn packs_are_looked_for_on_the_site_that_is_chosen() {
    start("packs_on_both");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn packs_on_both(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let sites = Sites::open();
    let trial = Trial::new(cx, &folder.join("moru"), &sites, &[]);
    let screen = cx.update(|cx| moru_engine::browse(&trial.engine, cx));
    let look = |site: Site, words: &'static str| {
        let query = Query {
            site,
            words: words.into(),
            ..Query::default()
        };
        let act = browse::Act::Look(query);
        let look = |screen: &mut Desk<dyn browse::Source>, cx: &mut gpui::Context<_>| {
            screen.act(cx, |screen| screen.act(act))
        };
        screen.update(&mut cx.clone(), look);
        apart::go_on(cx);
    };
    let found = || -> Arc<Found> { screen.read_with(cx, |screen, _| screen.found()) };
    let is_first = |name: &str| {
        let found = found();
        found.packs.first().is_some_and(|pack| pack.name == name) && found.state == State::Here
    };
    let has_choice = || screen.read_with(cx, |screen, _| screen.has_choice());

    look(Site::Modrinth, "");
    trial.until("Modrinth's are there", || is_first("A modpack of Modrinth"));
    assert!(has_choice());
    assert_eq!(sites.searches("/curseforge/"), 0);

    look(Site::CurseForge, "");
    trial.until("CurseForge's are there", || {
        is_first("A modpack of CurseForge")
    });
    // Whoever goes back and forth asks nobody again.
    look(Site::Modrinth, "");
    assert!(is_first("A modpack of Modrinth"));
    look(Site::CurseForge, "");
    assert!(is_first("A modpack of CurseForge"));
    assert_eq!(
        (sites.searches(MODRINTHS), sites.searches(CURSEFORGES)),
        (1, 1)
    );

    // Once it takes the key no longer, there is still a way back.
    *sites.refuses.lock().unwrap() = true;
    look(Site::CurseForge, "sky");
    trial.until("it is closed", || {
        found().state == State::Failed && found().why == Some(NoCurseForge::Closed)
    });
    assert!(has_choice());
    look(Site::Modrinth, "");
    assert!(is_first("A modpack of Modrinth") && !has_choice());
}

#[test]
fn mods_are_looked_for_where_their_pack_is_from() {
    start("mods_on_both");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn mods_on_both(cx: &mut TestAppContext) {
    let Some(folder) = apart::folder(cx) else {
        return;
    };
    let of = |site: launcher::Site, name: &str| {
        let mut pack = Instance::new(name, &Version::vanilla("1.21.1")).unwrap();
        pack.source = Some(Source {
            site,
            project: Some("900".to_owned()),
            version: None,
            name: name.to_owned(),
            version_name: "1.0".to_owned(),
        });
        pack
    };
    let theirs = of(launcher::Site::CurseForge, "Theirs");
    let others = of(launcher::Site::Modrinth, "Others");
    let sites = Sites::open();
    let packs = [theirs.clone(), others.clone()];
    let trial = Trial::new(cx, &folder.join("moru"), &sites, &packs);
    assert!(trial.launcher.is_open(launcher::Site::CurseForge));
    let page = cx.update(|cx| moru_engine::pack(&trial.engine, cx));
    let act = |of: &Instance, act: pack::Act| {
        let act = |page: &mut Desk<dyn pack::Source>, cx: &mut gpui::Context<_>| {
            page.act(cx, |page| page.act(&of.id, act))
        };
        page.update(&mut cx.clone(), act);
        apart::go_on(cx);
    };
    let offers = |of: &Instance| -> Arc<Offers> {
        page.read_with(cx, |page, _| page.offers(&of.id, Kind::Mods))
    };
    let is_first = |of: &Instance, name: &str| {
        let offers = offers(of);
        offers.list.first().is_some_and(|offer| offer.name == name)
    };

    for (pack, site, name) in [
        (&theirs, Site::CurseForge, "A mod of CurseForge"),
        (&others, Site::Modrinth, "A mod of Modrinth"),
    ] {
        act(pack, pack::Act::Open);
        assert_eq!((offers(pack).site, offers(pack).has_choice), (site, true));
        act(pack, pack::Act::FindOffers(Kind::Mods, "".into()));
        trial.until("its site has something", || is_first(pack, name));
    }
    let find = pack::Act::FindOn(Site::Modrinth, Kind::Mods, "".into());
    act(&theirs, find);
    trial.until("the other one has too", || {
        is_first(&theirs, "A mod of Modrinth")
    });
    assert_eq!(offers(&theirs).site, Site::Modrinth);
}
