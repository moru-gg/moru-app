use std::collections::BTreeMap;
use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::Value;
use tokio::runtime::Handle;

use super::super::fixtures::{
    Heard, InGame, ModelServer, Refusal, Site, Told, go_on, jar, listen, mod_jar, now, open_in,
    open_told, react, run, unpriced, write_pack,
};
use super::super::lock::JobLock;
use super::super::order::Order;
use super::*;
use crate::locations::Notes;

const MODEL: &str = "ollama/fixture";
const DOWN: Refusal = Refusal {
    status: 503,
    body: r#"{"error":"down"}"#,
};
const LIMITED: Refusal = Refusal {
    status: 429,
    body: r#"{"error":"limit"}"#,
};
const OPTIONS: &str = "version:3955\nresourcePacks:[\"vanilla\"]\nlang:en_us\n";

/// A translation that just finished, of a pack that has been played, with
/// moru.gg there. Nothing that follows it was done yet.
struct Finished {
    root: tempfile::TempDir,
    pack: PathBuf,
    server: ModelServer,
    site: Site,
    told: Told,
    wb: Workbench,
    id: String,
}

impl Finished {
    /// Nothing is left out of it: a part doesn't go up by itself.
    async fn new() -> Self {
        Self::with(Order {
            scope: Some(Scope::default()),
            ..Order::default()
        })
        .await
    }

    async fn with(order: Order) -> Self {
        Self::of(order, |_| {}).await
    }

    /// `change`s the pack before anybody looks at it.
    async fn of(order: Order, change: impl FnOnce(&Path)) -> Self {
        let root = tempfile::tempdir().unwrap();
        let pack = root.path().canonicalize().unwrap().join("pack");
        write_pack(&pack);
        fs::write(
            pack.join("manifest.json"),
            r#"{"manifestType":"minecraftModpack","projectID":7,"name":"Trail","version":"1.2","minecraft":{"version":"1.20.1"}}"#,
        )
        .unwrap();
        fs::write(pack.join("options.txt"), OPTIONS).unwrap();
        fs::create_dir_all(pack.join("logs")).unwrap();
        fs::write(pack.join("logs/latest.log"), "[main/INFO]: Stopping!\n").unwrap();
        change(&pack);
        let (server, site) = (ModelServer::start().await, Site::start().await);
        let told = Told::default();
        let wb = open_told(root.path(), &server, MODEL, told.clone(), Some(&site)).await;
        let id = run(&wb, order).await.id;
        Self {
            root,
            pack,
            server,
            site,
            told,
            wb,
            id,
        }
    }

    /// The app is closed and opened again.
    async fn restart(&mut self) {
        let (root, told) = (self.root.path(), self.told.clone());
        self.wb = open_told(root, &self.server, MODEL, told, Some(&self.site)).await;
    }

    /// `(state, hold)` of putting it into the game and of sharing it.
    fn stand(&self) -> [(&'static str, Option<Hold>); 2] {
        let after = now(&self.wb, &self.id).after.unwrap();
        [after.place, after.share].map(|step| (step.state, step.hold))
    }

    fn quests(&self) -> String {
        fs::read_to_string(self.pack.join("config/ftbquests/quests/chapters/one.snbt")).unwrap()
    }

    fn told(&self) -> usize {
        lock(&self.told).len()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_goes_into_the_game_once_that_is_closed_and_to_the_site_at_once() {
    let done = Finished::new().await;
    let playing = File::open(done.pack.join("logs/latest.log")).unwrap();
    let start = now_ms();
    done.wb.finish_due(start).await;
    assert_eq!(
        done.stand(),
        [("waiting", Some(Hold::Game)), ("done", None)]
    );
    assert_eq!(done.site.registered().len(), 1);
    assert_eq!(done.site.registered()[0]["modpack_name"], "Trail");
    assert!(!done.quests().contains("번역"));
    assert_eq!(done.told(), 1);
    assert_eq!(done.wb.at_work().as_ref(), Some(&done.id));

    done.wb.finish_due(start + LOOK.as_millis() as u64).await;
    assert_eq!(done.stand()[0], ("waiting", Some(Hold::Game)));
    drop(playing);
    done.wb
        .finish_due(start + 2 * LOOK.as_millis() as u64)
        .await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
    assert_eq!(done.wb.at_work(), None);
    assert!(done.quests().contains("번역 Punch a tree"));
    let options = fs::read_to_string(done.pack.join("options.txt")).unwrap();
    assert!(options.contains("lang:ko_kr"), "{options}");
    // Told once, not again when the rest came after.
    assert_eq!(done.told(), 1);
    assert_eq!(done.site.registered().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_file_is_told_as_it_lands_and_the_rows_can_be_read_meanwhile() {
    let done = Finished::new().await;
    let (wb, id, here) = (done.wb.clone(), done.id.clone(), Handle::current());
    let landed = Arc::new(Mutex::new(Vec::new()));
    let seen = landed.clone();
    react(&done.wb, move |event| {
        if event["event"] == "placed" {
            let rows = here.block_on(wb.review_rows(id.clone(), ReviewFilter::All));
            let file = event["file"].as_str().unwrap().to_owned();
            lock(&seen).push((file, rows.unwrap().len()));
        }
    });
    done.wb.finish_due(now_ms()).await;
    let landed = lock(&landed);
    let files: Vec<&str> = landed.iter().map(|(file, _)| file.as_str()).collect();
    assert!(
        files.contains(&"options.txt")
            && files.contains(&"config/ftbquests/quests/chapters/one.snbt"),
        "{files:?}"
    );
    assert!(landed.iter().all(|(_, rows)| *rows > 0), "{landed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_takes_out_of_the_game_stays_out() {
    let mut done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[0], ("done", None));
    let undone = done.wb.undo_apply(done.id.clone(), false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert_eq!(done.stand()[0], ("off", None));
    assert_eq!(
        fs::read_to_string(done.pack.join("options.txt")).unwrap(),
        OPTIONS
    );
    done.restart().await;
    done.wb.finish_due(now_ms() + 60 * MINUTE_MS).await;
    assert_eq!(done.stand()[0], ("off", None));
    assert!(!done.quests().contains("번역"));
    // Asked for by hand it goes in again.
    let job = done
        .wb
        .take_step(done.id.clone(), FinishStep::Place, false)
        .await
        .unwrap();
    assert!(job.applied);
    assert!(done.quests().contains("번역 Punch a tree"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_is_down_or_full_is_tried_again_also_after_a_restart() {
    let mut done = Finished::new().await;
    let start = now_ms();
    done.site.refuses(Some(DOWN));
    done.wb.finish_due(start).await;
    assert_eq!(done.stand()[1], ("waiting", Some(Hold::Site)));
    assert_eq!(done.told(), 1);
    // It refuses for a while more, for another reason.
    done.site.refuses(Some(LIMITED));
    done.wb.finish_due(start + MINUTE_MS).await;
    assert_eq!(done.stand()[1], ("waiting", Some(Hold::Site)));

    done.site.refuses(None);
    done.restart().await;
    done.wb.finish_due(start + 2 * MINUTE_MS).await;
    assert!(done.site.registered().is_empty(), "too early");
    done.wb.finish_due(start + 40 * MINUTE_MS).await;
    assert_eq!(done.stand()[1], ("done", None));
    assert_eq!(done.site.registered().len(), 1);
    assert_eq!(done.told(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_the_site_took_down_is_not_sent_again() {
    let done = Finished::new().await;
    done.site.refuses(Some(Refusal {
        status: 403,
        body: r#"{"error":"taken down"}"#,
    }));
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[1], ("failed", None));
    done.site.refuses(None);
    done.wb.finish_due(now_ms() + 48 * 60 * MINUTE_MS).await;
    assert!(done.site.registered().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_is_away_keeps_it_waiting() {
    let done = Finished::new().await;
    let away = done.pack.with_extension("away");
    fs::rename(&done.pack, &away).unwrap();
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[0], ("waiting", Some(Hold::Folder)));
    fs::rename(&away, &done.pack).unwrap();
    done.wb.finish_due(now_ms() + 60 * MINUTE_MS).await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
}

/// How often a step was begun since the last call, and what it waited for then.
fn begun(heard: &Heard, step: &str) -> Vec<Value> {
    std::mem::take(&mut *lock(heard))
        .into_iter()
        .map(|mut event| event["job"]["after"][step].take())
        .filter(|step| step["state"] == "doing")
        .map(|mut step| step["hold"].take())
        .collect()
}

const LOOK_MS: u64 = LOOK.as_millis() as u64;

#[tokio::test(flavor = "multi_thread")]
async fn files_that_wait_for_the_folder_begin_nothing_at_every_look() {
    let done = Finished::new().await;
    fs::rename(&done.pack, done.pack.with_extension("away")).unwrap();
    let job = done.wb.open_job(&done.id).unwrap();
    // The page of such a job once said for ever that it was going in.
    let after = serde_json::json!({
        "files": { "state": "todo", "hold": "folder", "tries": 1 },
        "place": { "state": "failed", "error": "Choose a modpack folder first." },
        "told": true,
    });
    write_json(&job.dir.join(AFTER_FILE), &after).unwrap();
    let (heard, start) = (listen(&done.wb), now_ms());
    for look in 0..4 {
        done.wb.finish_due(start + look * LOOK_MS).await;
    }
    assert_eq!(begun(&heard, "files"), Vec::<Value>::new());
    let after = now(&done.wb, &done.id).after.unwrap();
    let files = (after.files.state, after.files.hold);
    assert_eq!(files, ("waiting", Some(Hold::Folder)));
    assert_eq!(after.place.state, "failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_only_the_step_itself_misses_is_tried_less_and_less_until_it_is_shown() {
    let done = Finished::new().await;
    let job = done.wb.open_job(&done.id).unwrap();
    // Which folder it is cannot be told any more, and none is chosen.
    Notes::new(&done.wb, &job).unwrap().remove().unwrap();
    *lock(&done.wb.0.selected) = None;
    let (heard, start) = (listen(&done.wb), now_ms());
    done.wb.finish_due(start).await;
    assert_eq!(done.stand()[0], ("waiting", Some(Hold::Folder)));
    assert_eq!(begun(&heard, "place"), [Value::Null]);
    done.wb.finish_due(start + LOOK_MS).await;
    assert_eq!(begun(&heard, "place"), Vec::<Value>::new());
    // Tried again by itself, it still says what it waits for.
    done.wb.finish_due(start + MINUTE_MS).await;
    assert_eq!(begun(&heard, "place"), ["folder"]);
    done.wb.finish_due(start + 2 * MINUTE_MS).await;
    assert_eq!(begun(&heard, "place"), Vec::<Value>::new());

    let found = done.wb.relocate_job(done.id.clone()).await.unwrap();
    assert_eq!(found.unwrap().after.unwrap().place.hold, None);
    done.wb.finish_due(start + 2 * MINUTE_MS).await;
    assert_eq!(done.stand()[0], ("done", None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_another_window_has_says_so_once_and_goes_in_after_that() {
    let done = Finished::new().await;
    let other = JobLock::try_take(&done.wb.jobs_dir(), &done.id).unwrap();
    let heard = listen(&done.wb);
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("waiting", Some(Hold::Busy)); 2]);
    assert_eq!((lock(&heard).len(), done.told()), (1, 0));
    drop(other);
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None); 2]);
    assert_eq!(done.told(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_translation_takes_the_place_of_the_one_in_the_game() {
    let done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    let newer = run(&done.wb, unpriced()).await;
    assert_ne!(newer.id, done.id);
    done.wb.finish_due(now_ms()).await;
    assert!(now(&done.wb, &newer.id).applied);
    assert!(!now(&done.wb, &done.id).applied);
    assert_eq!(done.stand()[0], ("off", None));
    // What the game had before the first one comes back.
    let undone = done.wb.undo_apply(newer.id, false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert!(!done.quests().contains("번역"));
}

#[tokio::test(flavor = "multi_thread")]
async fn of_those_that_wait_for_the_game_the_last_one_stays() {
    let done = Finished::new().await;
    let playing = File::open(done.pack.join("logs/latest.log")).unwrap();
    let mut all = vec![done.id.clone()];
    // By their names another one would come last.
    while all.last() == all.iter().max() {
        all.push(run(&done.wb, unpriced()).await.id);
    }
    done.wb.finish_due(now_ms()).await;
    drop(playing);
    done.wb.finish_due(now_ms()).await;
    let last = all.pop().unwrap();
    assert!(now(&done.wb, &last).applied);
    for id in &all {
        assert!(!now(&done.wb, id).applied);
    }
}

/// Somebody translates a pack before he plays it for the first time. The game
/// then begins with the translation, not in English.
#[tokio::test(flavor = "multi_thread")]
async fn it_is_turned_on_in_a_game_that_never_ran() {
    let shown = Shown::new(false).await;
    fs::remove_file(shown.done.pack.join("options.txt")).unwrap();
    *lock(&shown.game.options) = Some("version:3955\n");
    shown.finish().await;
    let options = shown.options();
    assert!(
        options.contains("lang:ko_kr") && options.contains(".zip"),
        "{options}"
    );
}

/// What the job translated cannot be read any more, so nothing goes in.
fn spoil(wb: &Workbench, id: &str) {
    fs::write(wb.open_job(id).unwrap().dir.join("result.json"), "{").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_translation_that_does_not_go_in_leaves_the_game_the_one_it_had() {
    let done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    let newer = run(&done.wb, unpriced()).await;
    spoil(&done.wb, &newer.id);
    done.wb.finish_due(now_ms()).await;
    let place = now(&done.wb, &newer.id).after.unwrap().place;
    assert_eq!(place.state, "failed", "{place:?}");
    assert!(!now(&done.wb, &newer.id).applied);
    assert!(now(&done.wb, &done.id).applied);
    assert_eq!(done.stand()[0], ("done", None));
    assert!(done.quests().contains("번역 Punch a tree"));
    let options = fs::read_to_string(done.pack.join("options.txt")).unwrap();
    assert!(options.contains("lang:ko_kr"), "{options}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_that_can_not_be_written_again_stays_in_the_game() {
    let done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    spoil(&done.wb, &done.id);
    let again = done.wb.take_step(done.id.clone(), FinishStep::Place, false);
    assert_eq!(again.await.unwrap().after.unwrap().place.state, "failed");
    assert!(done.quests().contains("번역 Punch a tree"));
    // It can still be taken out.
    let undone = done.wb.undo_apply(done.id.clone(), false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert!(!done.quests().contains("번역"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_review_brings_up_to_date_what_is_in_the_game_and_shares_nothing_kept_private() {
    let done = Finished::with(Order {
        apply: Some(false),
        share: Some(false),
        ..Order::default()
    })
    .await;
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("off", None), ("off", None)]);
    let place = done.wb.take_step(done.id.clone(), FinishStep::Place, false);
    assert!(place.await.unwrap().applied);

    done.server.corrects("Punch a tree", "나무를 주먹으로 쳐요");
    let review = done.wb.review_job(done.id.clone(), Order::default());
    review.await.unwrap();
    assert!(done.wb.run_due(now_ms()).await);
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("off", None)]);
    assert!(done.quests().contains("나무를 주먹으로 쳐요"));
    assert!(done.site.registered().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_and_its_undo_are_told_to_the_windows() {
    let done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    let changed = Arc::new(Mutex::new(Vec::new()));
    let seen = changed.clone();
    react(&done.wb, move |event| {
        if event["event"] == "job" {
            lock(&seen).push(event["job"]["publication"]["changed"] == true);
        }
    });
    let id = || done.id.clone();
    let every = moru_translate::review::ReviewFilter::All;
    let rows = done.wb.review_rows(id(), every).await.unwrap();
    let row = serde_json::to_value(&rows[0]).unwrap();
    let edits = serde_json::from_value(serde_json::json!([{ "id": row["id"], "text": "고친 줄" }]));
    let preview = done.wb.review_edit(id(), edits.unwrap()).await.unwrap();
    let rows = vec![serde_json::from_value(row["id"].clone()).unwrap()];
    let batch = done.wb.review_commit(id(), preview, rows).await.unwrap();
    assert_eq!(*lock(&changed), [true]);
    done.wb.review_undo(id(), batch.id).await.unwrap();
    assert_eq!(lock(&changed).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_put_in_by_hand_is_told_as_in_the_game() {
    let done = Finished::with(Order {
        apply: Some(false),
        ..Order::default()
    })
    .await;
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[0], ("off", None));
    let told = Arc::new(Mutex::new(Vec::new()));
    let seen = told.clone();
    react(&done.wb, move |event| {
        if event["event"] == "job" {
            let job = &event["job"];
            lock(&seen).push((
                job["applied"].clone(),
                job["after"]["place"]["state"].clone(),
            ));
        }
    });
    let id = done.id.clone();
    let applied = done.wb.apply_to_instance(id.clone(), false, false).await;
    assert!(matches!(applied, Ok(ApplyOutcome::Applied { .. })));
    let undone = done.wb.undo_apply(id, false).await;
    assert!(matches!(undone, Ok(UndoOutcome::Undone { .. })));
    let (yes, no) = (
        serde_json::json!((true, "done")),
        serde_json::json!((false, "off")),
    );
    assert_eq!(
        serde_json::json!(*lock(&told)),
        serde_json::json!([yes, no])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_that_reads_the_rows_stands_in_the_way_of_nothing() {
    let done = Finished::new().await;
    let path = done.wb.open_job(&done.id).unwrap().dir.join("review.lock");
    // Windows locks a file only through a handle that may read it.
    let options = || File::options().read(true).write(true).open(&path);
    let reading = options().unwrap();
    reading.lock_shared().unwrap();
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
    drop(reading);

    // Someone who changes it is waited for, however long that takes.
    let place = || done.wb.take_step(done.id.clone(), FinishStep::Place, false);
    let changing = options().unwrap();
    changing.lock().unwrap();
    let waits = place().await.unwrap().after.unwrap().place;
    assert_eq!(
        (waits.state, waits.hold),
        ("waiting", Some(Hold::Busy)),
        "{waits:?}"
    );
    drop(changing);
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[0], ("done", None));
}

/// Somebody has the job for a moment, as reading its rows does.
fn hold(wb: &Workbench, id: &str) -> std::thread::JoinHandle<()> {
    let lease = wb.lease(id, None).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(lease);
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn whatever_a_person_does_waits_for_who_reads_the_job_right_then() {
    let done = Finished::new().await;
    let (wb, id) = (&done.wb, || done.id.clone());
    let reads = || hold(wb, &done.id);
    let mut readers = vec![reads()];
    // Not left for the next look, which is a while away.
    wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
    readers.push(reads());
    wb.take_step(id(), FinishStep::Place, false).await.unwrap();
    assert_eq!(done.stand()[0], ("done", None));
    readers.push(reads());
    let undone = wb.undo_apply(id(), false).await;
    assert!(matches!(undone, Ok(UndoOutcome::Undone { .. })));
    readers.push(reads());
    let again = wb.review_job(id(), Order::default()).await;
    assert!(again.is_ok(), "{:?}", again.err());
    for reader in readers {
        reader.join().unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_pack_got_since_costs_and_sends_its_own_lines_alone() {
    let done = Finished::new().await;
    done.wb.finish_due(now_ms()).await;
    let quote = || done.wb.job_quote(done.id.clone(), None, false);
    assert_eq!(quote().await.unwrap().lines, 0);
    let lang = done.pack.join("kubejs/assets/trail/lang");
    fs::create_dir_all(&lang).unwrap();
    fs::write(
        lang.join("en_us.json"),
        r#"{"trail.fork":"The path forks"}"#,
    )
    .unwrap();
    assert_eq!(quote().await.unwrap().lines, 1);
    let rest = done.wb.rest_offers(done.id.clone(), None).await.unwrap();
    assert_eq!(rest.lines, 1);
    let offered: Vec<_> = rest.offers.iter().map(|offer| offer.quote.lines).collect();
    assert!(!offered.is_empty() && offered.iter().all(|lines| *lines == 1));

    done.server.take_lines();
    let more = go_on(&done.wb, &done.id, Order::default()).await;
    assert_eq!(more.state, JobState::Completed);
    let sent = done.server.take_lines();
    assert_eq!(sent, BTreeSet::from(["The path forks".to_owned()]));
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
    assert!(done.quests().contains("번역 Punch a tree"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_job_that_translated_more_since_is_delivered_again() {
    let without = |mods: &[&str]| Scope {
        mods: mods.iter().map(|id| (*id).to_owned()).collect(),
        ..Scope::default()
    };
    let done = Finished::with(Order {
        scope: Some(without(&["create"])),
        ..Order::default()
    })
    .await;
    done.wb.finish_due(now_ms()).await;
    let translated = || {
        let packs = fs::read_dir(done.pack.join("resourcepacks")).unwrap();
        packs
            .map(|pack| fs::read(pack.unwrap().path()).unwrap())
            .any(|bytes| {
                let zip = moru_core::archive::Archive::from_bytes(bytes).unwrap();
                zip.names()
                    .iter()
                    .any(|name| name.contains("assets/create/"))
            })
    };
    assert!(!translated());
    // Nobody finds three lines of five on the site who hasn't put them there.
    assert_eq!(done.stand()[1], ("off", None));
    assert!(now(&done.wb, &done.id).after.unwrap().asks_first);
    assert!(done.site.registered().is_empty());
    let share = done.wb.take_step(done.id.clone(), FinishStep::Share, false);
    share.await.unwrap();
    let applied = |job: &Job| (job.applied, job.publication.as_ref().unwrap().changed);
    assert_eq!(applied(&now(&done.wb, &done.id)), (true, false));

    go_on(
        &done.wb,
        &done.id,
        Order {
            scope: Some(without(&[])),
            ..Order::default()
        },
    )
    .await;
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("done", None)]);
    assert!(translated());
    assert_eq!(applied(&now(&done.wb, &done.id)), (true, false));
    assert_eq!(done.site.registered().len(), 2);

    // Leaving something out again changes what it delivers, without a run.
    let less = done
        .wb
        .set_job_scope(done.id.clone(), without(&["create"]))
        .await
        .unwrap();
    assert_eq!(less.state, JobState::Completed);
    assert_eq!(applied(&less), (true, true));
    let state = done.wb.apply_state(done.id.clone()).await.unwrap();
    let state = serde_json::to_value(state).unwrap();
    assert_eq!(state["applied"]["behind"], true);
}

/// Two of the lines are in the game only because of somebody else's resource
/// pack, and this one goes without them.
#[tokio::test(flavor = "multi_thread")]
async fn beside_another_translation_it_goes_up_only_once_somebody_said_so() {
    let gears = r#"{"gui.create.gear":"톱니를 돌려요","gui.create.shaft":"축을 놓아요"}"#;
    let whole = Order {
        scope: Some(Scope::default()),
        ..Order::default()
    };
    let done = Finished::of(whole, |pack| {
        let theirs = pack.join("resourcepacks/Theirs.zip");
        jar(&theirs, &[("assets/create/lang/ko_kr.json", gears)]);
        let on = OPTIONS.replace("\"vanilla\"", "\"vanilla\",\"file/Theirs.zip\"");
        fs::write(pack.join("options.txt"), on).unwrap();
    })
    .await;
    assert!(!done.server.take_lines().contains("Turn the gear"));
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand(), [("done", None), ("off", None)]);
    assert!(done.site.registered().is_empty());
    let after = now(&done.wb, &done.id).after.unwrap();
    assert!(after.asks_first);
    let missing = Lines { all: 2, on_site: 0 };
    assert_eq!(after.elsewhere, missing);

    let share = done.wb.take_step(done.id.clone(), FinishStep::Share, false);
    share.await.unwrap();
    let told = &done.site.registered()[0]["stats"];
    assert_eq!(told["coverage_percent"], 60.0, "{told}");
    assert_eq!(told["elsewhere_entries"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_the_site_has_is_taken_with_one_action_and_never_shared_back() {
    let made = Finished::new().await;
    made.wb.finish_due(now_ms()).await;
    let job = made.wb.open_job(&made.id).unwrap();
    let record = made.wb.auto_folder(&job).unwrap().join("moru.lock");

    // Another computer with the same pack, where nothing waits.
    let other = Finished::with(Order {
        apply: Some(false),
        share: Some(false),
        ..Order::default()
    })
    .await;
    let mut settings = other.wb.settings();
    settings.auto_apply = true;
    other.wb.save_settings(settings).await.unwrap();
    other.site.offers(fs::read(record).unwrap());
    let requests = other.server.requests();
    let job = other
        .wb
        .take_existing(
            "fixture-pack".into(),
            "en_us".into(),
            "ko_kr".into(),
            |_| {},
        )
        .await
        .unwrap();
    assert_eq!((job.state, job.applied), (JobState::Completed, true));
    assert!(other.quests().contains("번역 Punch a tree"));
    assert_eq!(other.server.requests(), requests, "no model was asked");
    assert_eq!(job.taken.as_ref().unwrap().pack_id, "fixture-pack");
    assert!(other.site.registered().is_empty());
    for refused in [
        other.wb.publish_job(job.id.clone()).await.err(),
        other
            .wb
            .review_job(job.id.clone(), Order::default())
            .await
            .err(),
    ] {
        assert!(refused.unwrap().contains("came from moru.gg"));
    }
    let undone = other.wb.undo_apply(job.id, false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert!(!other.quests().contains("번역"));

    // One that is gone, or for another pack, takes nothing.
    let gone = other
        .wb
        .take_existing("other".into(), "en_us".into(), "ko_kr".into(), |_| {})
        .await;
    assert!(gone.err().unwrap().starts_with("taken-gone: "));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_the_person_points_at_is_the_jobs_from_then_on() {
    let done = Finished::new().await;
    let folder = now(&done.wb, &done.id).modpack;
    let found = done.wb.relocate_job(done.id.clone()).await.unwrap();
    assert_eq!(found.unwrap().modpack, folder);
    done.wb.finish_due(now_ms()).await;
    assert_eq!(done.stand()[0], ("done", None));
    let more = Order {
        scope: Some(Scope::default()),
        ..Order::default()
    };
    let more = go_on(&done.wb, &done.id, more).await;
    assert_eq!(more.state, JobState::Completed);
}

/// A pack whose game may have the mod that shows translations.
struct Shown {
    done: Finished,
    game: Arc<InGame>,
    quest: PathBuf,
    /// The quest as the pack has it.
    original: String,
}

const QUEST: &str = "Punch a tree";

impl Shown {
    /// A translation that just finished. Nothing that follows it was done yet.
    async fn new(has_mod: bool) -> Self {
        let game = Arc::new(InGame::default());
        game.put_mod(has_mod);
        let mut done = Finished::with(Order {
            share: Some(false),
            ..Order::default()
        })
        .await;
        let (root, told) = (done.root.path(), done.told.clone());
        done.wb = open_in(root, &done.server, MODEL, told, None, game.clone()).await;
        let quest = done.pack.join("config/ftbquests/quests/chapters/one.snbt");
        let original = fs::read_to_string(&quest).unwrap();
        Self {
            done,
            game,
            quest,
            original,
        }
    }

    /// `(the mod says it, the game's own files do)`: never both.
    fn ways(&self) -> (bool, bool) {
        let files = fs::read_to_string(&self.quest).unwrap();
        let ways = (self.game.says(QUEST), files.contains("번역"));
        assert_ne!(ways, (true, true), "the translation is in the game twice");
        ways
    }

    fn options(&self) -> String {
        fs::read_to_string(self.done.pack.join("options.txt")).unwrap()
    }

    /// The game runs until this is dropped.
    fn plays(&self) -> File {
        File::open(self.done.pack.join("logs/latest.log")).unwrap()
    }

    /// Somebody puts the mod in, or takes it out.
    async fn put_mod(&self, there: bool) {
        self.game.put_mod(there);
        let settled = self.done.wb.settle(self.done.pack.clone());
        settled.await.unwrap();
    }

    async fn finish(&self) {
        self.done.wb.finish_due(now_ms()).await;
    }

    fn place(&self) -> (&'static str, Option<Hold>) {
        self.done.stand()[0]
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mod_shows_it_while_the_game_runs_and_no_file_changes() {
    let shown = Shown::new(true).await;
    let playing = shown.plays();
    shown.finish().await;
    assert_eq!(shown.place(), ("done", None));
    assert_eq!(shown.ways(), (true, false));
    assert_eq!(fs::read_to_string(&shown.quest).unwrap(), shown.original);
    assert_eq!(shown.options(), OPTIONS);
    let (wb, id) = (&shown.done.wb, &shown.done.id);
    let applied = wb.apply_state(id.clone()).await.unwrap().applied.unwrap();
    assert!(applied.by_mod && !applied.behind, "{applied:?}");
    assert!(now(wb, id).applied);

    // What a reviewer corrects later comes the same way.
    shown.done.server.corrects(QUEST, "나무를 주먹으로 쳐요");
    let review = wb.review_job(id.clone(), Order::default());
    review.await.unwrap();
    assert!(wb.run_due(now_ms()).await);
    shown.finish().await;
    assert!(shown.game.shows("나무를 주먹으로 쳐요"));
    assert_eq!(fs::read_to_string(&shown.quest).unwrap(), shown.original);

    // It goes the same way, and stays out.
    let undone = wb.undo_apply(id.clone(), false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert_eq!(shown.ways(), (false, false));
    shown.put_mod(true).await;
    shown.finish().await;
    assert_eq!(
        (shown.ways(), shown.place()),
        ((false, false), ("off", None))
    );
    drop(playing);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mod_takes_over_from_the_files_once_the_game_is_closed() {
    let shown = Shown::new(false).await;
    shown.finish().await;
    assert_eq!(shown.ways(), (false, true));
    let playing = shown.plays();
    shown.put_mod(true).await;
    // The game has the files open: nothing of it changes, and nothing is there twice.
    assert_eq!(shown.place(), ("waiting", Some(Hold::Game)));
    assert_eq!(shown.ways(), (false, true));
    drop(playing);
    shown.put_mod(true).await;
    assert_eq!(
        (shown.ways(), shown.place()),
        ((true, false), ("done", None))
    );
    assert_eq!(fs::read_to_string(&shown.quest).unwrap(), shown.original);
    assert_eq!(shown.options(), OPTIONS);
    let packs = fs::read_dir(shown.done.pack.join("resourcepacks"));
    assert_eq!(packs.map_or(0, Iterator::count), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_mod_the_files_go_in_and_back_again_as_often_as_it_comes() {
    let shown = Shown::new(true).await;
    shown.finish().await;
    let (game, both) = (shown.game.clone(), Arc::new(Mutex::new(Vec::new())));
    let seen = both.clone();
    react(&shown.done.wb, move |event| {
        // Not for a moment is it in there twice.
        if event["event"] == "placed" {
            lock(&seen).push(!lock(&game.first).is_empty());
        }
    });
    for _ in 0..2 {
        shown.put_mod(false).await;
        assert_eq!(
            (shown.ways(), shown.place()),
            ((false, true), ("done", None))
        );
        assert!(lock(&shown.game.first).is_empty());
        assert!(shown.options().contains("lang:ko_kr"));
        shown.put_mod(true).await;
        assert_eq!(
            (shown.ways(), shown.place()),
            ((true, false), ("done", None))
        );
        assert_eq!(fs::read_to_string(&shown.quest).unwrap(), shown.original);
        assert_eq!(shown.options(), OPTIONS);
    }
    let both = lock(&both).clone();
    assert!(!both.is_empty() && !both.contains(&true), "{both:?}");
    // Nothing has changed, so nothing is done.
    let before = fs::read(&lock(&shown.game.first)[0]).unwrap();
    shown.put_mod(true).await;
    assert_eq!(lock(&shown.game.first).len(), 1);
    assert_eq!(fs::read(&lock(&shown.game.first)[0]).unwrap(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_somebody_changed_in_between_stays_his_whichever_way_it_goes() {
    let shown = Shown::new(false).await;
    shown.finish().await;
    let his = "{\n\ttitle: \"Punch a tree\"\n\ticon: \"minecraft:oak_log\"\n}\n";
    fs::write(&shown.quest, his).unwrap();
    shown.put_mod(true).await;
    assert_eq!(fs::read_to_string(&shown.quest).unwrap(), his);
    assert_eq!(shown.ways(), (true, false));
    // His file is what the translation goes into, and what comes back.
    shown.put_mod(false).await;
    let there = fs::read_to_string(&shown.quest).unwrap();
    assert!(
        there.contains("번역") && there.contains("oak_log"),
        "{there}"
    );
    assert_eq!(shown.ways(), (false, true));
    let undone = shown.done.wb.undo_apply(shown.done.id.clone(), false).await;
    assert!(matches!(undone, Ok(UndoOutcome::Undone { kept: 0 })));
    assert_eq!(fs::read_to_string(&shown.quest).unwrap(), his);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_translation_is_shown_in_place_of_the_one_before() {
    let shown = Shown::new(true).await;
    shown.finish().await;
    let playing = shown.plays();
    let newer = run(&shown.done.wb, unpriced()).await;
    shown.finish().await;
    assert!(now(&shown.done.wb, &newer.id).applied);
    assert!(!now(&shown.done.wb, &shown.done.id).applied);
    let first = lock(&shown.game.first).clone();
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].starts_with(shown.done.wb.open_job(&newer.id).unwrap().dir));
    drop(playing);
}

/// As with files: what the game was in before comes back, and what somebody
/// has chosen himself since stays.
#[tokio::test(flavor = "multi_thread")]
async fn taken_out_the_game_is_in_its_own_language_again() {
    let shown = Shown::new(true).await;
    let (wb, options) = (&shown.done.wb, shown.done.pack.join("options.txt"));
    let played_in = |lang: &str| fs::write(&options, OPTIONS.replace("en_us", lang)).unwrap();
    let said = || lock(&shown.game.language).clone();
    shown.finish().await;
    played_in("ko_kr");
    // The one that takes its place knows of it too.
    let newer = run(wb, unpriced()).await.id;
    shown.finish().await;
    assert_eq!(said().as_deref(), Some("ko_kr"));
    wb.undo_apply(newer.clone(), false).await.unwrap();
    assert_eq!(shown.options(), OPTIONS);
    assert_eq!(said().as_deref(), Some("en_us"));

    // By the files' way in between it is no other.
    let again = || wb.take_step(newer.clone(), FinishStep::Place, false);
    again().await.unwrap();
    played_in("ko_kr");
    shown.put_mod(false).await;
    assert!(shown.options().contains("lang:ko_kr"));
    wb.undo_apply(newer.clone(), false).await.unwrap();
    assert_eq!(shown.options(), OPTIONS);

    shown.game.put_mod(true);
    again().await.unwrap();
    played_in("ja_jp");
    wb.undo_apply(newer.clone(), false).await.unwrap();
    assert!(shown.options().contains("lang:ja_jp"));
    assert_eq!(said().as_deref(), Some("ko_kr"));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_that_is_shown_can_be_taken_out_whatever_failed_since() {
    let shown = Shown::new(true).await;
    shown.finish().await;
    let (wb, id) = (&shown.done.wb, &shown.done.id);
    shown.game.is_away.store(true, Ordering::SeqCst);
    let again = wb.take_step(id.clone(), FinishStep::Place, false);
    assert_eq!(again.await.unwrap().after.unwrap().place.state, "failed");
    assert_eq!(shown.ways(), (true, false));
    assert!(now(wb, id).applied);
    let undone = wb.undo_apply(id.clone(), false).await.unwrap();
    assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
    assert_eq!(shown.ways(), (false, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_shows_of_a_job_that_was_stopped_goes_with_it() {
    let shown = Shown::new(true).await;
    shown.finish().await;
    let (wb, id) = (&shown.done.wb, &shown.done.id);
    // One that is through is taken out of the game before, as ever.
    let kept = wb.delete_jobs(vec![id.clone()]).await.unwrap();
    assert!(kept.deleted.is_empty());
    assert_eq!(shown.ways(), (true, false));
    let mut job = wb.open_job(id).unwrap();
    job.record.state = JobState::Cancelled;
    job.save().unwrap();
    let gone = wb.delete_jobs(vec![id.clone()]).await.unwrap();
    assert_eq!(gone.deleted, std::slice::from_ref(id));
    assert_eq!(shown.ways(), (false, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_through_shows_before_the_run_is() {
    assert!(shows_before_the_end(true, "ftbquests", "Punch a stone").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_shows_too_when_the_mod_comes_while_the_run_goes_on() {
    assert!(shows_before_the_end(false, "ftbquests", "Punch a stone").await);
}

/// The names and messages of all mods are one kind, and the longest one.
#[tokio::test(flavor = "multi_thread")]
async fn lines_show_before_their_kind_is_through() {
    assert!(!shows_before_the_end(true, "bricks", "Brick number").await);
}

/// The run has the first lines of `file`, `source` among them, and the game
/// shows them before it goes on. Whether that was the whole file.
async fn shows_before_the_end(has_mod: bool, file: &'static str, source: &'static str) -> bool {
    let mut shown = Shown::new(has_mod).await;
    // The first translation leaves the game, so that only the next one can say it.
    if file == "ftbquests" {
        fs::write(&shown.quest, "{\n\ttitle: \"Punch a stone\"\n}\n").unwrap();
    } else {
        // Quests that are through would take the lines along that are there by then.
        fs::remove_file(&shown.quest).unwrap();
    }
    let bricks: BTreeMap<_, _> = (0..600)
        .map(|n| (format!("block.bricks.{n}"), format!("Brick number {n}")))
        .collect();
    let bricks = serde_json::to_string(&bricks).unwrap();
    mod_jar(&shown.done.pack, "bricks", "Bricks", &bricks, None);
    let game = shown.game.clone();
    let seen = Arc::new(Mutex::new(None));
    let told = seen.clone();
    let (root, server) = (shown.done.root.path(), &shown.done.server);
    let wb = open_in(root, server, MODEL, Told::default(), None, game.clone()).await;
    shown.done.wb = wb;
    react(&shown.done.wb, move |event| {
        let said = &event["message"];
        if said["event"] != "progress" {
            return;
        }
        game.put_mod(true);
        if said["done"] == 0 || !said["file"].as_str().unwrap().contains(file) {
            return;
        }
        // The run stands still here until what it has is shown, or five seconds have gone.
        for _ in 0..100 {
            if game.says(source) {
                lock(&told).get_or_insert(said["done"] == said["total"]);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let job = run(&shown.done.wb, unpriced()).await;
    let was_whole = lock(&seen).expect("nothing was shown before the end");
    assert_eq!(job.state, JobState::Completed);
    // The first one's turn came late. It goes in before, and gives way.
    shown.finish().await;
    assert!(shown.game.says(source));
    assert_eq!(lock(&shown.game.first).len(), 1);
    was_whole
}
