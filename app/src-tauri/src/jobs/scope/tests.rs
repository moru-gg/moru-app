use std::collections::BTreeSet;

use moru_translate::TextKind;
use moru_translate::prompt::SpeechLevel;

use super::*;
use crate::jobs::fixtures::{ModelServer, go_on, now, open, run, write_pack};

const LOCAL: &str = "ollama/fixture";

fn leaving_out(mods: &[&str]) -> Scope {
    Scope {
        mods: mods.iter().map(|id| (*id).to_owned()).collect(),
        ..Scope::default()
    }
}

fn lines(expected: &[&str]) -> BTreeSet<String> {
    expected.iter().map(|line| (*line).to_owned()).collect()
}

async fn scan(wb: &Workbench) -> ScanSummary {
    wb.scan_selected("en_us".into(), "ko_kr".into(), |_| {})
        .await
        .unwrap()
}

async fn preview(wb: &Workbench, scope: Scope) -> ScopePreview {
    wb.scope_preview("en_us".into(), "ko_kr".into(), scope, None, None)
        .await
        .unwrap()
}

fn leaving(scope: Scope) -> Order {
    Order {
        scope: Some(scope),
        ..Order::default()
    }
}

/// The translated lines, those left out and how much of the pack is done.
async fn figures(wb: &Workbench, id: &str) -> (usize, usize) {
    let rows = wb.review_rows(id.into(), ReviewFilter::All).await.unwrap();
    let translated = rows.iter().filter(|row| {
        row.translated_text
            .as_deref()
            .is_some_and(|text| text.starts_with("번역"))
    });
    (translated.count(), now(wb, id).left_out.lines)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_page_follows_the_settings_then_the_persons_choice_for_the_pack() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;

    // The settings leave out a tooltip mod this pack has, and nothing else.
    let first = scan(&wb).await;
    assert_eq!(first.scope, leaving_out(&["jade"]));
    assert_eq!((first.pending, first.existing), (4, 1));
    assert_eq!((first.left_out.files, first.left_out.lines), (1, 1));
    let jade = first
        .units
        .iter()
        .find(|unit| unit.ids == ["jade"])
        .unwrap();
    assert_eq!(jade.name.as_deref(), Some("Jade"));

    // The person puts it back and leaves the forest and the quests out.
    let choice = Scope {
        kinds: BTreeSet::from([TextKind::Quests]),
        ..leaving_out(&["Twilight Forest"])
    };
    let shown = preview(&wb, choice.clone()).await;
    assert_eq!(shown.scope.mods, leaving_out(&["twilightforest"]).mods);
    assert_eq!((shown.pending, shown.existing), (3, 0));
    assert_eq!((shown.left_out.files, shown.left_out.lines), (2, 2));

    let done = run(&wb, leaving(choice.clone())).await;
    assert_eq!(done.state, JobState::Completed);
    assert_eq!(
        server.take_lines(),
        lines(&["Turn the gear", "Place the shaft", "Show the tooltip"])
    );
    assert_eq!(figures(&wb, &done.id).await, (3, 2));

    // The next scan of the pack starts from that choice, not the settings'.
    let next = scan(&wb).await;
    assert_eq!(Some(next.scope), done.scope);
    assert_eq!(next.pending, 3);

    // The page still shows the pack once a run took its scan's place.
    run(&wb, leaving(choice)).await;
    assert_eq!(preview(&wb, Scope::default()).await.pending, 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_price_changes_nothing_for_the_start_page() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    let first = scan(&wb).await;

    let part = leaving_out(&["jade", "Twilight Forest"]);
    let (source, target) = ("en_us".into(), "ko_kr".into());
    let price = wb.scope_price(source, target, part.clone()).await.unwrap();
    assert_eq!(price.scope, part.clone().normalized());
    assert!(price.pending < first.pending, "{} lines", price.pending);

    let counts = {
        let kept = crate::lock(&wb.0.scanned);
        let kept = kept.as_ref().unwrap();
        assert_eq!(kept.scope, first.scope);
        kept.scan.counts()
    };
    let shown = (first.files, first.entries, first.existing, first.pending);
    assert_eq!(counts, shown);
    // The same choice made there comes to the same.
    assert_eq!(preview(&wb, part).await.pending, price.pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tone_for_one_translation_is_counted_with_and_is_no_setting() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    run(&wb, leaving(Scope::default())).await;

    let remembered = async |tone: Tone| {
        let (source, target) = ("en_us".into(), "ko_kr".into());
        let keep = Keep::Usual;
        let shown = wb.scope_preview_in(source, target, Scope::default(), tone, keep, None);
        shown.await.unwrap().offers[0].quote.remembered
    };
    let casual = Tone {
        speech: Some(SpeechLevel::Banmal),
        ..Tone::default()
    };
    // What the memory has is in the usual tone.
    assert!(remembered(Tone::default()).await > 0);
    assert_eq!(remembered(casual).await, 0);

    let order = Order {
        tone: casual,
        ..leaving(Scope::default())
    };
    let done = run(&wb, order).await;
    let options = wb.open_job(&done.id).unwrap().record.options;
    assert_eq!(options.speech_level, SpeechLevel::Banmal);
    assert_eq!(wb.settings().translation.speech_level, SpeechLevel::Auto);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_ai_is_priced_for_the_lines_the_start_page_counts() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    // Whose model that is has to have been asked once.
    wb.ai_connections().await.unwrap();
    let shown = preview(&wb, leaving_out(&["create"])).await;
    let others = ["custom", "nobody"].map(str::to_owned).to_vec();
    let priced = wb.offers_of("en_us".into(), "ko_kr".into(), others);
    let priced = priced.await.unwrap();
    let who: Vec<_> = priced.iter().map(|other| &*other.provider).collect();
    assert_eq!(who, ["custom"]);
    assert_eq!(priced[0].offers[0].crew.translate, "custom/fixture");
    assert_eq!(priced[0].offers[0].quote.lines, shown.pending);
    // The one in use is still the one that was chosen.
    assert_eq!(wb.settings().translate_model, LOCAL);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_without_a_choice_leaves_out_what_the_start_page_would() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    let done = run(&wb, Order::default()).await;
    assert!(!server.take_lines().contains("Show the tooltip"));
    assert_eq!(done.scope, Some(leaving_out(&["jade"])));

    // An empty list in the settings leaves nothing out of another pack.
    let mut settings = wb.settings();
    settings.translation.skip_mods.clear();
    wb.save_settings(settings).await.unwrap();
    wb.delete_jobs(vec![done.id]).await.unwrap();
    assert_eq!(scan(&wb).await.scope, Scope::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_job_widened_after_a_restart_sends_only_what_was_added() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    let done = run(&wb, leaving(leaving_out(&["create", "jade"]))).await;
    assert_eq!(server.take_lines(), lines(&["Many Heads", "Punch a tree"]));
    let id = done.id;
    drop(wb);

    let wb = open(temp.path(), &server, LOCAL).await;
    let shown = wb.job_scope(id.clone()).await.unwrap();
    assert_eq!(shown.scope, leaving_out(&["create", "jade"]));
    assert_eq!((shown.pending, shown.left_out.lines), (0, 3));
    assert_eq!(shown.units.len(), 4);

    // More to translate is a run of its own: the job stays as it is until
    // the person starts that.
    let wider = leaving_out(&["jade"]);
    let refused = wb.set_job_scope(id.clone(), wider.clone()).await;
    assert_eq!(refused.err().as_deref(), Some(NEEDS_RUN));
    let job = now(&wb, &id);
    assert_eq!((job.state, job.left_out.lines), (JobState::Completed, 3));
    let quote = wb
        .job_quote(id.clone(), Some(wider.clone()), false)
        .await
        .unwrap();
    assert_eq!(quote.lines, 2);

    let done = go_on(&wb, &id, leaving(wider)).await;
    assert_eq!(done.state, JobState::Completed);
    assert_eq!(
        server.take_lines(),
        lines(&["Turn the gear", "Place the shaft"])
    );
    assert_eq!(figures(&wb, &id).await, (4, 1));

    // Narrowed, nothing is sent and the job stays finished.
    let job = wb
        .set_job_scope(id.clone(), leaving_out(&["create", "jade"]))
        .await
        .unwrap();
    assert_eq!((job.state, job.left_out.lines), (JobState::Completed, 3));
    assert!(server.take_lines().is_empty());

    // And so it does when what was translated before is put back.
    let job = wb
        .set_job_scope(id.clone(), leaving_out(&["jade"]))
        .await
        .unwrap();
    assert_eq!((job.state, job.left_out.lines), (JobState::Completed, 1));
    assert!(server.take_lines().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_everything_out_starts_nothing() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    let everything = Scope {
        files: BTreeSet::from(["mods/twilightforest-1.0.jar!/".to_owned()]),
        kinds: BTreeSet::from([TextKind::Quests, TextKind::Language]),
        ..Scope::default()
    };
    let job = run(&wb, leaving(everything.clone())).await;
    let Now::Needs { error, .. } = job.now else {
        panic!("{:?}", job.now)
    };
    assert!(error.unwrap().contains("left out"));
    assert_eq!(server.requests(), 0);
    wb.cancel_job(&job.id).unwrap();

    let done = run(&wb, leaving(Scope::default())).await;
    let error = wb
        .set_job_scope(done.id.clone(), everything)
        .await
        .err()
        .unwrap();
    assert!(error.contains("left out"), "{error}");
    assert_eq!(now(&wb, &done.id).scope, Some(Scope::default()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_is_of_the_mod_by_its_own_name_also_in_a_job_from_before() {
    let temp = tempfile::tempdir().unwrap();
    write_pack(&temp.path().join("pack"));
    let server = ModelServer::start().await;
    let wb = open(temp.path(), &server, LOCAL).await;
    let id = run(&wb, Order::default()).await.id;
    let files = [
        "mods/twilightforest-1.0.jar!/assets/twilightforest/lang/en_us.json",
        "config/ftbquests/quests/chapters/one.snbt",
    ];
    let expected = serde_json::json!([
        {"name": "The Twilight Forest", "kind": "language"}, {"name": null, "kind": "quests"},
    ]);
    let dir = wb.open_job(&id).unwrap().dir;
    for kept in [true, false] {
        if !kept {
            fs::remove_file(dir.join("places.json")).unwrap();
        }
        let places = wb.review_places(id.clone(), files.map(str::to_owned).into());
        let places = serde_json::to_value(places.await.unwrap()).unwrap();
        assert_eq!(places["files"], expected);
        assert!(dir.join("places.json").is_file());
    }
}
