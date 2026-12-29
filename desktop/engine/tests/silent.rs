//! A translation that waits says for what: for the network, or for an AI that is the only one not to answer.

mod apart;

use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use moru_engine::{Engine, Kept};
use moru_frame::{Desk, Language};
use moru_launcher::{Config, Instance, Launcher, Version};
use moru_pack::data::{Act, Source};
use moru_translate::{
    JobDir, JobOptions, JobRecord, JobState, Pause, PauseReason, UsageTotals, job::now_ms,
};
use moru_ui::Tone;
use serde_json::json;
use tokio::runtime::Runtime;

/// Nobody answers there.
const NOWHERE: &str = "http://127.0.0.1:9";
const CHATGPT: &str = "openai-codex/gpt-6-luna";

/// moru with a pack whose translation got no answer the last few times.
struct Trial {
    engine: Entity<Engine>,
    page: Entity<Desk<dyn Source>>,
    pack: Instance,
    cx: TestAppContext,
}

impl Trial {
    /// `sites`: where the launcher finds all of them. None when the test wasn't started with a folder of its own.
    fn new(cx: &TestAppContext, sites: &str, model: &str) -> Option<Self> {
        let root = apart::folder(cx)?.join("moru");
        let config = Config {
            sites: Some(sites.to_owned()),
            ..Config::new(&root, "test")
        };
        let launcher = Launcher::new(config).unwrap();
        let pack = Instance::new("Tales", &Version::vanilla("1.21.1")).unwrap();
        let threads = Runtime::new().unwrap();
        threads.block_on(launcher.save(&pack)).unwrap();
        let folder = launcher.game_folder(&pack);
        fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let now = now_ms();
        let record = JobRecord {
            id: String::new(),
            modpack: folder.to_str().unwrap().to_owned(),
            source: "en_us".to_owned(),
            target: "ko_kr".to_owned(),
            model: model.to_owned(),
            options: JobOptions::default(),
            state: JobState::Paused,
            pause: Some(Pause {
                reason: PauseReason::Unreachable,
                resume_at_ms: None,
                detail: String::new(),
            }),
            usage: UsageTotals::default(),
            created_ms: now,
            updated_ms: now,
        };
        let job = JobDir::create(&root.join("translations/jobs"), record).unwrap();
        let approved = json!({ "at_ms": now, "cap_usd": null, "unpriced": false, "scope": {} });
        fs::write(job.dir.join("approved.json"), approved.to_string()).unwrap();
        // The next try is a few minutes away.
        let tried = json!({ "failed": 4, "last_ms": now });
        fs::write(job.dir.join("auto.json"), tried.to_string()).unwrap();

        let (engine, page) = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let engine = cx.new(|cx| Engine::new(launcher, Kept::read(&root), cx));
            let page = moru_engine::pack(&engine, cx);
            (engine, page)
        });
        let trial = Self {
            engine,
            page,
            pack,
            cx: cx.clone(),
        };
        let knows = |engine: &Engine, _: &_| engine.knows_packs();
        apart::until(cx, || trial.engine.read_with(cx, knows)).expect("the packs are read");
        trial.page.update(&mut cx.clone(), |page, cx| {
            page.act(cx, |page| page.act(&trial.pack.id, Act::Open))
        });
        Some(trial)
    }

    /// What the page says about its translation.
    fn says(&self) -> String {
        self.page.read_with(&self.cx, |page, cx| {
            let pack = page.pack(&self.pack.id);
            let translating = pack.translating.as_ref();
            translating.map_or_else(String::new, |translating| translating.say(cx).to_string())
        })
    }

    fn until(&self, start: &str) {
        if apart::until(&self.cx, || self.says().starts_with(start)).is_err() {
            panic!("it says 「{}」", self.says());
        }
    }

    fn wait(&self) {
        (0..50).for_each(|_| apart::go_on(&self.cx));
    }
}

/// Stands in for all sites, and has nothing. The other is whether somebody has searched there.
fn others() -> (String, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let is_asked = Arc::<AtomicBool>::default();
    let hears = is_asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            hears.fetch_or(is_search(stream), Ordering::Relaxed);
        }
    });
    (address, is_asked)
}

fn is_search(mut stream: TcpStream) -> bool {
    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
    let question = lines.next().unwrap_or_default();
    lines.find(String::is_empty);
    let nothing = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    stream.write_all(nothing.as_bytes()).ok();
    question.contains("/search?")
}

fn start(test: &str) {
    let folder = tempfile::tempdir().unwrap();
    apart::start(test, folder.path(), NOWHERE);
}

#[test]
fn an_ai_that_is_silent_while_others_answer_is_named() {
    start("a_silent_ai");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn a_silent_ai(cx: &mut TestAppContext) {
    let (address, is_asked) = others();
    let Some(trial) = Trial::new(cx, &address, CHATGPT) else {
        return;
    };
    trial.until("ChatGPT가 답하지 않아");
    // Nor is it another thing once somebody else has answered.
    apart::until(cx, || is_asked.load(Ordering::Relaxed)).expect("somebody else is asked");
    trial.wait();
    trial.until("ChatGPT가 답하지 않아");
}

#[test]
fn without_a_network_no_ai_is_to_blame() {
    start("no_network");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn no_network(cx: &mut TestAppContext) {
    if let Some(trial) = Trial::new(cx, NOWHERE, CHATGPT) {
        trial.until("인터넷에 다시 연결되면");
    }
}

#[test]
fn an_ai_on_this_computer_needs_no_network() {
    start("no_network_for_an_ai_here");
}

#[gpui::test]
#[ignore = "started by the test above"]
fn no_network_for_an_ai_here(cx: &mut TestAppContext) {
    let Some(trial) = Trial::new(cx, NOWHERE, "ollama/gemma3") else {
        return;
    };
    let is_offline = || trial.engine.read_with(cx, |engine, _| engine.is_offline());
    apart::until(cx, is_offline).expect("there is no network");
    trial.wait();
    trial.until("Ollama가 답하지 않아");
}
