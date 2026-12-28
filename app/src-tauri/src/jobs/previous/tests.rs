use std::fs;
use std::path::{Path, PathBuf};

use moru_translate::TextKind;
use moru_translate::job::now_ms;

use super::{Kind, Previous, Scope, Workbench, closest_older, same_name};
use crate::jobs::Order;
use crate::jobs::fixtures::{ModelServer, open, run, write_pack};

fn found(versions: &[&str]) -> impl Iterator<Item = (PathBuf, String)> {
    versions
        .iter()
        .map(|version| {
            (
                PathBuf::from(format!("/instances/{version}")),
                (*version).to_owned(),
            )
        })
        .collect::<Vec<_>>()
        .into_iter()
}

#[test]
fn the_newest_older_folder_is_compared() {
    let chosen = closest_older(found(&["1.2.0", "1.9.1", "2.1.0", "1.10.0"]), "2.0.0");
    assert_eq!(
        chosen.map(|(_, version)| version).as_deref(),
        Some("1.10.0")
    );
    // Only newer folders: nothing to update from.
    assert_eq!(closest_older(found(&["2.1.0"]), "2.0.0"), None);
    // Versions without numbers cannot be ordered: the first one found.
    let chosen = closest_older(found(&["beta", "alpha"]), "release-b");
    assert_eq!(chosen.map(|(_, version)| version).as_deref(), Some("beta"));
}

/// A pack that says its version, of which nothing but the quests, one line of
/// five, is translated.
async fn with_quests_done(root: &Path) -> Workbench {
    let pack = root.join("pack");
    write_pack(&pack);
    let named = r#"{"manifestType":"minecraftModpack","name":"Fixture","version":"1.2.0"}"#;
    fs::write(pack.join("manifest.json"), named).unwrap();
    let server = ModelServer::start().await;
    let wb = open(root, &server, "ollama/fixture").await;
    translate_all_but(&wb, &only_quests()).await;
    wb
}

/// To the end: what it has made is in the pack. Returns the job's id.
async fn translate_all_but(wb: &Workbench, scope: &Scope) -> String {
    let order = Order {
        scope: Some(scope.clone()),
        ..Order::default()
    };
    let job = run(wb, order).await;
    wb.finish_due(now_ms()).await;
    job.id
}

fn only_quests() -> Scope {
    Scope {
        kinds: [TextKind::Language].into(),
        ..Scope::default()
    }
}

/// Lines the start page keeps, and those still to translate, when `scope` is
/// left out.
async fn kept(wb: &Workbench, scope: &Scope) -> Option<(usize, usize)> {
    let pair = || ("en_us".to_owned(), "ko_kr".to_owned());
    let (source, target) = pair();
    wb.scope_preview(source, target, scope.clone(), None, None)
        .await
        .unwrap();
    let (source, target) = pair();
    let kept = wb
        .translated_here(source, target)
        .await
        .unwrap()?
        .previous?;
    // Its mods and places say the same together as the page does.
    let files = kept.units.iter().flat_map(|unit| &unit.files);
    let lines = files
        .flat_map(|file| &file.purposes)
        .map(|(_, lines)| lines);
    assert_eq!(lines.sum::<usize>(), kept.translate);
    Some((kept.reused, kept.translate))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_page_counts_no_line_that_a_part_of_the_pack_has() {
    let temp = tempfile::tempdir().unwrap();
    let wb = with_quests_done(temp.path()).await;
    assert_eq!(kept(&wb, &Scope::default()).await, Some((1, 4)));
    // The quests once more are a new translation, and so is all of it.
    assert_eq!(kept(&wb, &only_quests()).await, None);
    translate_all_but(&wb, &Scope::default()).await;
    assert_eq!(kept(&wb, &Scope::default()).await, None);
}

/// What the next job makes takes the place of what the last one made.
#[tokio::test(flavor = "multi_thread")]
async fn the_next_job_has_the_part_that_was_done_before() {
    let temp = tempfile::tempdir().unwrap();
    let wb = with_quests_done(temp.path()).await;
    let next = translate_all_but(&wb, &Scope::default()).await;
    let job = wb.open_job(&next).unwrap();
    let kept = Previous::load(&job.dir).unwrap().unwrap();
    assert_eq!(kept.reused(), 1);
    // The others were left out then, and have not come since.
    assert_eq!(kept.sources[0].kind, Kind::Part);
}

#[test]
fn pack_names_match_however_they_are_cased() {
    assert!(same_name("All the Mods 9", " all the mods 9 "));
    assert!(!same_name("All the Mods 9", "All the Mods 10"));
    assert!(!same_name(" ", " "));
}
