use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use url::Url;

use super::*;
use crate::{Environment, FolderPurpose, Shell, ToolPickKind};

struct NoShell;

impl Shell for NoShell {
    fn pick_folder(&self, _: FolderPurpose, _: &str) -> Result<Option<PathBuf>, String> {
        unreachable!()
    }
    fn pick_tool_path(&self, _: ToolPickKind, _: &str) -> Result<Option<PathBuf>, String> {
        unreachable!()
    }
    fn confirm(&self, _: &str, _: &str) -> Result<bool, String> {
        unreachable!()
    }
    fn open_browser(&self, _: &Url) -> Result<(), String> {
        unreachable!()
    }
}

const LINE: [(&str, &str); 1] = [("gui.fixture.ward", "Charge the Aether Ward")];

fn en_ko() -> LangPair {
    LangPair::new("en_us", "ko_kr")
}

/// With what moru.gg calls two things.
fn workbench(root: &Path) -> Workbench {
    let environment = Environment::Native {
        example: root.join("example"),
        site: Default::default(),
    };
    let wb = Workbench::new(root.join("data"), environment, Arc::new(NoShell)).unwrap();
    synced(&wb, "에테르 결계");
    wb
}

/// What a sync leaves behind.
fn synced(wb: &Workbench, ward: &str) {
    let term = |source: &str, target: &str| TermRule::new(source, target, TermOrigin::Community);
    let rows = vec![term("Aether Ward", ward), term("Rune Kiln", "룬 가마")];
    wb.glossary().replace_server_rows(&en_ko(), rows).unwrap();
}

/// What a person calls the ward.
fn ward(target: &str, pack: Option<&str>) -> OwnTerm {
    OwnTerm {
        source: "Aether Ward".into(),
        target: target.into(),
        scope: Vec::new(),
        pack: pack.map(str::to_owned),
        found: false,
        shared: Some("에테르 결계".into()),
    }
}

async fn set(wb: &Workbench, term: OwnTerm, was: Option<OwnTerm>) -> Vec<OwnTerm> {
    let pair = en_ko();
    let set = wb.set_term(pair.source, pair.target, term, was);
    set.await.unwrap()
}

async fn drop_it(wb: &Workbench, term: OwnTerm) -> Vec<OwnTerm> {
    let pair = en_ko();
    let dropped = wb.drop_term(pair.source, pair.target, term);
    dropped.await.unwrap()
}

/// What a run for `pack` would call the ward.
fn called(wb: &Workbench, pack: Option<&str>) -> Vec<String> {
    let run = wb.glossary();
    let run = run.run_with_resolved(&en_ko(), pack, None, &|| false);
    let terms = run.unwrap().terms_for(&en_ko(), LINE);
    terms.into_iter().map(|term| term.target).collect()
}

#[tokio::test]
async fn ones_own_word_goes_before_the_shared_one_which_comes_back_without_it() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    assert_eq!(called(&wb, None), ["에테르 결계"]);

    let first = ward("에테르 수호막", None);
    assert_eq!(
        set(&wb, first.clone(), None).await,
        std::slice::from_ref(&first)
    );
    // Said again, in whatever letters, it is still one.
    let second = ward("에테르 장막", None);
    let again = OwnTerm {
        source: " aether ward ".into(),
        ..second.clone()
    };
    let now = OwnTerm {
        source: "aether ward".into(),
        ..second
    };
    assert_eq!(
        set(&wb, again, Some(first)).await,
        std::slice::from_ref(&now)
    );
    assert_eq!(called(&wb, None), ["에테르 장막"]);

    assert_eq!(drop_it(&wb, now).await, []);
    assert_eq!(called(&wb, None), ["에테르 결계"]);
    // There is none of one's own to drop, and theirs stays.
    let kiln = OwnTerm {
        source: "Rune Kiln".into(),
        ..ward("룬 가마", None)
    };
    assert_eq!(drop_it(&wb, kiln).await, []);
    assert_eq!(wb.glossary().load(&en_ko()).len(), 2);
}

#[tokio::test]
async fn a_word_that_is_there_in_two_ways_of_writing_is_changed_as_one() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let mut rows = wb.glossary().load(&en_ko());
    for (source, target) in [
        ("aether ward", "에테르 병동"),
        ("Aether Ward", "에테르 수호막"),
    ] {
        rows.push(TermRule::new(source, target, TermOrigin::Manual));
    }
    wb.glossary().save(&en_ko(), &rows).unwrap();

    let pair = en_ko();
    let terms = wb.own_terms(pair.source, pair.target).await.unwrap();
    let said = ward("에테르 수호막", None);
    assert_eq!(terms, std::slice::from_ref(&said));
    // The other one doesn't go on beside the new name.
    let now = ward("에테르 장막", None);
    assert_eq!(set(&wb, now.clone(), Some(said)).await, [now]);
    assert_eq!(called(&wb, None), ["에테르 장막"]);
}

#[tokio::test]
async fn a_word_for_one_pack_goes_for_that_one_only() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let everywhere = ward("에테르 장막", None);
    let here = ward("에테르 수호막", Some("Prominence II"));
    set(&wb, everywhere.clone(), None).await;
    assert_eq!(
        set(&wb, here.clone(), None).await,
        [here.clone(), everywhere.clone()]
    );
    assert_eq!(called(&wb, Some("Prominence II")), ["에테르 수호막"]);
    assert_eq!(called(&wb, Some("Create")), ["에테르 장막"]);

    // Meant for another pack after all, it is gone from the first.
    let there = ward("에테르 수호막", Some("Create"));
    assert_eq!(
        set(&wb, there.clone(), Some(here)).await,
        [there.clone(), everywhere.clone()]
    );
    assert_eq!(called(&wb, Some("Prominence II")), ["에테르 장막"]);
    // And for all of them it takes the place of the one that was.
    let moved = ward("에테르 수호막", None);
    assert_eq!(set(&wb, moved.clone(), Some(there)).await, [moved]);
    assert_eq!(called(&wb, Some("Create")), ["에테르 수호막"]);
}

#[tokio::test]
async fn a_word_that_was_only_found_comes_back_as_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let found = [("Clockwork Golem", "태엽 골렘")];
    wb.glossary().settle_extracted(&en_ko(), found).unwrap();
    let pair = en_ko();
    let terms = wb.own_terms(pair.source, pair.target).await.unwrap();
    let [golem] = &terms[..] else {
        panic!("there is one: {terms:?}")
    };
    assert!(golem.found && golem.shared.is_none());
    assert_eq!(drop_it(&wb, golem.clone()).await, []);
    assert_eq!(set(&wb, golem.clone(), None).await, terms);
    // Once somebody says so it is his own word.
    let mine = OwnTerm {
        found: false,
        ..golem.clone()
    };
    assert_eq!(set(&wb, mine.clone(), Some(golem.clone())).await, [mine]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_word_said_during_a_sync_is_there_after_it() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let syncing = tool_data_scope(&wb, &wb.0.data).unwrap();
    let read = wb.glossary().load(&en_ko());

    let said = tokio::spawn({
        let wb = wb.clone();
        async move { set(&wb, ward("에테르 수호막", None), None).await }
    });
    tokio::time::sleep(SOON * 3).await;
    assert_eq!(wb.glossary().load(&en_ko()), read);
    synced(&wb, "에테르 방벽");
    drop(syncing);

    let said = said.await.unwrap();
    assert_eq!(said[0].shared.as_deref(), Some("에테르 방벽"));
    assert_eq!(called(&wb, None), ["에테르 수호막"]);
}

#[tokio::test]
async fn a_glossary_that_cannot_be_read_stays_as_it_is() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let everywhere = wb.glossary().path(&en_ko()).unwrap();
    let packs = everywhere.parent().unwrap().join("packs/en_us_ko_kr.json");
    fs::create_dir_all(packs.parent().unwrap()).unwrap();
    for (path, pack) in [(everywhere, None), (packs, Some("Create"))] {
        let before = fs::read(&path).ok();
        fs::write(&path, "{ \"terms\": [").unwrap();
        let pair = en_ko();
        let said = wb.set_term(pair.source, pair.target, ward("에테르 장막", pack), None);
        said.await.unwrap_err();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ \"terms\": [");
        match before {
            Some(before) => fs::write(&path, before).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
    }
}

#[tokio::test]
async fn a_pack_is_known_by_the_name_its_maker_gave_it() {
    let temp = tempfile::tempdir().unwrap();
    let wb = workbench(temp.path());
    let home = temp.path().canonicalize().unwrap().join("i/p1");
    let game = home.join("game");
    fs::create_dir_all(&game).unwrap();
    let record = r#"{"name": "내 프로미넌스", "game": "1.20.1", "loader": null, "source":
        {"site": "modrinth", "project": "p", "version": "v", "name": "Prominence II", "versionName": "3.1.3"}}"#;
    fs::write(home.join("instance.json"), record).unwrap();
    let gone = home.join("gone/game");
    let called = wb.packs_called(vec![game, gone]).await.unwrap();
    assert_eq!(called[0].as_deref(), Some("Prominence II"));
}
