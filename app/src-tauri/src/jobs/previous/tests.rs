use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use moru_core::archive::{Archive, NewMember, write_zip};
use moru_translate::elsewhere::Lines;
use moru_translate::job::now_ms;
use moru_translate::review::{ManualEdit, ReviewFilter};
use moru_translate::{JobState, TextKind};
use tempfile::TempDir;

use super::{Kind, Previous, Scope, ScopePreview, Workbench, closest_older, same_name};
use crate::jobs::fixtures::{
    InGame, ModelServer, Refusal, Site, Told, go_on, mod_jar, now, open, open_at, open_in, run,
    unpriced, write_pack,
};
use crate::jobs::{FinishStep, Job, Keep, Need, Now, Order, Tone};
use crate::{ApplyOutcome, Shown, UndoOutcome, lock, path_text};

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
    let chosen = closest_older(found(&["1.7.42", "1.8.1-CF", "1.9-CF"]), "1.8.2-CF");
    assert_eq!(
        chosen.map(|(_, version)| version).as_deref(),
        Some("1.8.1-CF")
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
    let page = wb.translated_here(source, target).await.unwrap()?;
    // Its mods and places say the same together as the page does.
    let lines = in_units(&page);
    let kept = page.previous?;
    assert_eq!(lines, kept.translate);
    Some((kept.reused, kept.translate))
}

/// Lines to translate in the mods and places of a page that has some already.
fn in_units(page: &ScopePreview) -> usize {
    let files = page.units.iter().flat_map(|unit| &unit.files);
    let purposes = files.flat_map(|file| &file.purposes);
    purposes.map(|(_, lines)| lines).sum()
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

/// All that is in `was` is in `now` since, as after a way to another disk: that
/// is another folder.
fn carry(was: &Path, now: &Path) {
    fs::create_dir_all(now).unwrap();
    for entry in fs::read_dir(was).unwrap() {
        let entry = entry.unwrap();
        fs::rename(entry.path(), now.join(entry.file_name())).unwrap();
    }
    fs::remove_dir(was).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pack_that_goes_elsewhere_with_all_others_keeps_its_translation() {
    const QUESTS: &str = "config/ftbquests/quests/chapters/one.snbt";
    const MINE: &str = "나무를 때려요";
    for has_mod in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("pack");
        let game_of = |packs: &Path| packs.join("trail-ab12/game");
        let (old, new) = (root.join("old/i"), root.join("new/i"));
        write_pack(&game_of(&old));
        fs::create_dir(game_of(&old).join("logs")).unwrap();
        let ended = "[main/INFO]: Stopping!\n";
        fs::write(game_of(&old).join("logs/latest.log"), ended).unwrap();
        let (server, game) = (ModelServer::start().await, Arc::new(InGame::default()));
        game.put_mod(has_mod);
        let open = async |folder: PathBuf| {
            let (told, game) = (Told::default(), game.clone());
            let model = "ollama/fixture";
            open_at(temp.path(), folder, &server, model, told, None, game).await
        };

        // Its quests are translated, and the one line is corrected by hand.
        let wb = open(game_of(&old)).await;
        let order = Order {
            scope: Some(only_quests()),
            ..Order::default()
        };
        let first = run(&wb, order).await.id;
        let rows = wb.review_rows(first.clone(), ReviewFilter::All).await;
        let quest = rows.unwrap().remove(0).id;
        let edit = ManualEdit {
            id: quest.clone(),
            text: MINE.into(),
        };
        let edited = wb.review_edit(first.clone(), vec![edit]).await.unwrap();
        let edited = wb.review_commit(first.clone(), edited, vec![quest]);
        edited.await.unwrap();
        wb.finish_due(now_ms()).await;
        drop(wb);

        carry(&game_of(&old), &game_of(&new));
        let wb = open(game_of(&new)).await;
        wb.follow_packs(new.clone()).await.unwrap();
        let says = |text: &str| match has_mod {
            true => game.shows(text),
            false => {
                let quests = fs::read_to_string(game_of(&new).join(QUESTS));
                quests.unwrap().contains(text)
            }
        };
        assert_eq!(now(&wb, &first).modpack, path_text(&game_of(&new)));
        let applied = wb.apply_state(first.clone()).await.unwrap().applied;
        assert!(!applied.unwrap().behind && says(MINE));

        // It comes out of the game there, and goes in again.
        let undone = wb.undo_apply(first.clone(), false).await.unwrap();
        assert!(matches!(undone, UndoOutcome::Undone { kept: 0 }));
        assert!(!says(MINE));
        let applied = wb.apply_to_instance(first.clone(), false, true).await;
        assert!(matches!(applied.unwrap(), ApplyOutcome::Applied { .. }));
        assert!(says(MINE));

        // The rest is all that is left to do, and nothing of it is lost.
        assert_eq!(kept(&wb, &Scope::default()).await, Some((1, 4)));
        let rest = translate_all_but(&wb, &Scope::default()).await;
        assert!(says(MINE) && now(&wb, &rest).applied);
        assert!(!now(&wb, &first).applied);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pack_is_translated_for_the_version_that_only_its_launcher_knows() {
    for (version, source, made, format) in [
        (Some("1.21.1"), "en_us.json", "ko_kr.json", 34),
        (Some("1.16.5"), "en_us.json", "ko_kr.json", 6),
        (Some("1.12.2"), "en_us.lang", "ko_kr.lang", 3),
        (Some("1.10.2"), "en_US.lang", "ko_KR.lang", 2),
        // The launcher doesn't know either.
        (None, "en_us.json", "ko_kr.json", 15),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().canonicalize().unwrap().join("pack");
        let words: &[u8] = match source.ends_with(".json") {
            true => br#"{"item.gem.name":"Shiny Gem"}"#,
            false => b"item.gem.name=Shiny Gem\n",
        };
        let jar = write_zip(&[NewMember {
            name: &format!("assets/gems/lang/{source}"),
            data: words,
            deflate: true,
        }]);
        for (name, bytes) in [
            ("mods/gems.jar", jar.unwrap().as_slice()),
            ("logs/latest.log", b"[main/INFO]: Stopping!\n"),
            ("options.txt", b"lang:en_us\nresourcePacks:[]\n"),
        ] {
            let file = pack.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        let (server, game) = (ModelServer::start().await, Arc::new(InGame::default()));
        *lock(&game.runs) = version.map(|version| (version.into(), "forge".into()));
        let (told, model) = (Told::default(), "ollama/fixture");
        let wb = open_at(temp.path(), pack.clone(), &server, model, told, None, game).await;

        let id = translate_all_but(&wb, &Scope::default()).await;
        let job = wb.open_job(&id).unwrap();
        let options = &job.record.options;
        assert_eq!(options.minecraft_version.as_deref(), version);
        assert_eq!(options.loader.as_deref(), version.map(|_| "forge"));
        let is_made_for_it = || {
            let mut packs = fs::read_dir(pack.join("resourcepacks")).unwrap();
            let mut made_pack = Archive::open(&packs.next().unwrap().unwrap().path()).unwrap();
            let about = made_pack.read("pack.mcmeta").unwrap().unwrap();
            let about: serde_json::Value = serde_json::from_slice(&about).unwrap();
            assert_eq!(about["pack"]["pack_format"], format);
            let names = made_pack.names();
            let words = format!("assets/gems/lang/{made}");
            assert!(names.contains(&words), "{version:?}: {names:?}");
        };
        is_made_for_it();

        // It is still the same version when it goes in again.
        let undone = wb.undo_apply(id.clone(), false).await.unwrap();
        assert!(matches!(undone, UndoOutcome::Undone { .. }));
        let applied = wb.apply_to_instance(id, false, true).await.unwrap();
        assert!(matches!(applied, ApplyOutcome::Applied { .. }));
        is_made_for_it();
    }
}

/// A computer with this version of a pack that moru.gg knows by its number.
struct Trail {
    root: TempDir,
    server: ModelServer,
    told: Told,
    game: Arc<InGame>,
    wb: Workbench,
}

/// A line of the mod `id` as 망치 has it from moru.gg.
fn from_site(id: &str, key: &str, source: &str, words: Option<&str>) -> Shown {
    Shown {
        file: format!("mods/{id}-1.0.jar!/assets/{id}/lang/en_us.json"),
        key: key.to_owned(),
        source: moru_core::lock::hash(source.as_bytes()),
        words: words.map(str::to_owned),
    }
}

impl Trail {
    async fn new(version: &str, site: &Site) -> Self {
        Self::with(version, site, Arc::default()).await
    }

    /// The same with 망치 in the pack, which has two of its lines from the site.
    async fn with_mod(version: &str, site: &Site) -> Self {
        let forest = "twilightforest";
        let game = InGame::default();
        game.put_mod(true);
        *lock(&game.from_site) = vec![
            from_site(forest, "boss.hydra", "Many Heads", Some("여러 머리")),
            from_site("create", "gui.create.gear", "Turn the gear", None),
            // The forest has its own word for that, and the shaft another text by now.
            from_site(forest, "boss.naga", "Forest Snake", Some("숲의 뱀")),
            from_site("create", "gui.create.shaft", "Place a shaft", Some("축")),
        ];
        Self::with(version, site, Arc::new(game)).await
    }

    async fn with(version: &str, site: &Site, game: Arc<InGame>) -> Self {
        let root = tempfile::tempdir().unwrap();
        let pack = root.path().join("pack");
        write_pack(&pack);
        let manifest = serde_json::json!({"manifestType": "minecraftModpack", "projectID": 7,
            "name": "Trail", "version": version});
        fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
        let server = ModelServer::start().await;
        let (told, model) = (Told::default(), "ollama/fixture");
        let site = Some(site);
        let wb = open_in(
            root.path(),
            &server,
            model,
            told.clone(),
            site,
            game.clone(),
        );
        Self {
            wb: wb.await,
            root,
            server,
            told,
            game,
        }
    }

    /// The start page, once it knows what is there already.
    async fn page(&self) -> Option<ScopePreview> {
        self.counted(Keep::Usual).await;
        let folder = path_text(&self.wb.selection().unwrap().path);
        let page = self
            .wb
            .previous_translation(folder, "en_us".into(), "ko_kr".into());
        page.await.unwrap()
    }

    async fn counted(&self, keep: Keep) -> ScopePreview {
        let (source, target) = ("en_us".into(), "ko_kr".into());
        let (scope, tone) = (Scope::default(), Tone::default());
        let counted = self
            .wb
            .scope_preview_in(source, target, scope, tone, keep, None);
        counted.await.unwrap()
    }

    /// The record of a job, as it goes up with it.
    fn record(&self, id: &str) -> Vec<u8> {
        let job = self.wb.open_job(id).unwrap();
        fs::read(self.wb.auto_folder(&job).unwrap().join("moru.lock")).unwrap()
    }

    fn kept_by(&self, id: &str) -> Previous {
        let job = self.wb.open_job(id).unwrap();
        Previous::load(&job.dir).unwrap().unwrap()
    }
}

/// moru.gg with what somebody has translated of version 1.2, without what
/// `scope` leaves out.
async fn site_with(scope: &Scope) -> Site {
    let site = Site::start().await;
    let elsewhere = Trail::new("1.2", &site).await;
    let mut settings = elsewhere.wb.settings();
    settings.auto_upload = false;
    elsewhere.wb.save_settings(settings).await.unwrap();
    let job = translate_all_but(&elsewhere.wb, scope).await;
    site.offers(elsewhere.record(&job));
    site
}

fn all_of_it() -> Order {
    Order {
        scope: Some(Scope::default()),
        ..Order::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_starts_from_what_somebody_has_shared_of_the_same_version() {
    let site = site_with(&only_quests()).await;
    let trail = Trail::new("1.2.0", &site).await;
    let page = trail.page().await.unwrap();
    let kept = page.previous.unwrap();
    assert_eq!((kept.reused, kept.translate), (1, 4));
    assert_eq!(kept.sources[0].kind, Kind::Shared);
    // The price is for the others alone, unless somebody wants all of it anew.
    assert_eq!(page.offers[0].quote.lines, 4);
    let anew = trail.counted(Keep::Nothing).await;
    assert!(anew.previous.is_none());
    assert_eq!(anew.offers[0].quote.lines, 5);
    let again = trail.counted(Keep::Usual).await;
    assert_eq!(again.offers[0].quote.lines, 4);
    assert_eq!(again.previous.unwrap().reused, 1);

    // What was counted is what is translated, though the site is away by now.
    site.refuses(Some(Refusal {
        status: 503,
        body: "{}",
    }));
    let job = run(&trail.wb, all_of_it()).await;
    assert_eq!(job.state, JobState::Completed);
    let sent = trail.server.take_lines();
    assert!(
        sent.len() == 4 && !sent.contains("Punch a tree"),
        "{sent:?}"
    );
    assert_eq!(trail.kept_by(&job.id).reused(), 1);
    trail.wb.finish_due(now_ms()).await;
    site.refuses(None);

    // Whoever has done all of it and begins again wants a new one, and there
    // the shared one is no more help than his own.
    assert!(trail.page().await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn none_of_a_shared_translation_is_kept_where_all_is_wanted_anew() {
    let site = site_with(&only_quests()).await;
    let trail = Trail::new("1.2", &site).await;
    assert!(trail.page().await.is_some());
    let order = Order {
        anew: true,
        ..all_of_it()
    };
    let job = run(&trail.wb, order).await;
    let sent = trail.server.take_lines();
    assert!(sent.len() == 5 && sent.contains("Punch a tree"), "{sent:?}");
    // Nor by a run that only goes on.
    let job = trail.wb.open_job(&job.id).unwrap();
    assert!(!job.record.options.reuse_previous);
    assert_eq!(Previous::load(&job.dir).unwrap(), None);
}

/// Somebody goes to the settings and back, and what the page says is what he
/// pays for.
#[tokio::test(flavor = "multi_thread")]
async fn turned_off_in_the_settings_nothing_is_kept_on_an_open_page_either() {
    let site = site_with(&only_quests()).await;
    let trail = Trail::new("1.2", &site).await;
    let reuses = async |on: bool| {
        let patch = serde_json::json!({"translation": {"reuse_previous": on}});
        let patch = patch.as_object().unwrap().clone();
        trail.wb.patch_settings(patch).await.unwrap();
    };
    let kept_and_paid = |page: ScopePreview| {
        let kept = page.previous.map_or(0, |kept| kept.reused);
        (kept, page.offers[0].quote.lines)
    };
    assert_eq!(kept_and_paid(trail.page().await.unwrap()), (1, 4));
    reuses(false).await;
    assert_eq!(kept_and_paid(trail.counted(Keep::Usual).await), (0, 5));
    reuses(true).await;
    assert_eq!(kept_and_paid(trail.counted(Keep::Usual).await), (1, 4));
    assert_eq!(kept_and_paid(trail.page().await.unwrap()), (1, 4));

    reuses(false).await;
    assert_eq!(kept_and_paid(trail.counted(Keep::Usual).await), (0, 5));
    run(&trail.wb, all_of_it()).await;
    let sent = trail.server.take_lines();
    assert!(sent.len() == 5 && sent.contains("Punch a tree"), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pack_starts_from_a_version_whose_name_has_letters() {
    let site = site_with(&only_quests()).await;
    for (version, kind) in [("1.2.1-CF", Kind::Site), ("1.1e", Kind::Shared)] {
        let trail = Trail::new(version, &site).await;
        let kept = trail.page().await.unwrap().previous.unwrap();
        assert_eq!((kept.reused, kept.sources[0].kind), (1, kind), "{version}");
        // Without a look at the page the job finds the same.
        let job = run(&trail.wb, all_of_it()).await;
        assert_eq!(trail.kept_by(&job.id).reused(), 1, "{version}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_asked_for_lines_that_are_all_there() {
    let site = site_with(&Scope::default()).await;
    let trail = Trail::new("1.3", &site).await;
    let page = trail.page().await.unwrap();
    assert_eq!(page.previous.unwrap().translate, 0);
    assert_eq!(page.offers[0].quote.lines, 0);
    let job = run(&trail.wb, all_of_it()).await;
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(trail.server.requests(), 0);
    trail.wb.finish_due(now_ms()).await;
    let quests = "pack/config/ftbquests/quests/chapters/one.snbt";
    let quests = fs::read_to_string(trail.root.path().join(quests)).unwrap();
    assert!(quests.contains("번역 Punch a tree"), "{quests}");
}

/// Whatever a page says of lines is without them, nobody pays for them, and the
/// translation says that they are somewhere else.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_mod_has_from_the_site_is_no_work() {
    let site = site_with(&only_quests()).await;
    let trail = Trail::with_mod("1.2", &site).await;
    // Kept, shown by the mod, left to translate, and paid for.
    let seen = |page: &ScopePreview| {
        let kept = page.previous.as_ref().map_or(0, |kept| kept.reused);
        assert_eq!(page.existing, 1 + page.shown);
        let left = page.pending - kept;
        if kept + page.shown > 0 {
            assert_eq!(in_units(page), left);
        }
        (kept, page.shown, left, page.offers[0].quote.lines)
    };
    let usual = async || seen(&trail.counted(Keep::Usual).await);
    assert_eq!(usual().await, (0, 2, 3, 3));
    assert_eq!(seen(&trail.page().await.unwrap()), (1, 2, 2, 2));
    assert_eq!(seen(&trail.counted(Keep::Nothing).await), (0, 0, 5, 5));
    // The settings are only about earlier translations.
    let reuses = async |on: bool| {
        let patch = serde_json::json!({"translation": {"reuse_previous": on}});
        let patch = patch.as_object().unwrap().clone();
        trail.wb.patch_settings(patch).await.unwrap();
    };
    reuses(false).await;
    assert_eq!(usual().await, (0, 2, 3, 3));
    reuses(true).await;
    assert_eq!(usual().await, (1, 2, 2, 2));

    let id = run(&trail.wb, all_of_it()).await.id;
    let sent = ["Place the shaft", "Show the tooltip"].map(str::to_owned);
    assert_eq!(trail.server.take_lines(), sent.into());
    trail.wb.finish_due(now_ms()).await;
    let after = trail.wb.view_of(id.clone()).await.unwrap().after.unwrap();
    assert!(after.asks_first && site.registered().is_empty());
    assert_eq!(after.elsewhere, Lines::on_site(2));
    trail.wb.publish_job(id.clone()).await.unwrap();
    let told = &site.registered()[0]["stats"];
    assert_eq!(told["coverage_percent"], 60.0, "{told}");
    assert_eq!(told["elsewhere_entries"], 2, "{told}");
    assert_eq!(told["failed_entries"], 0, "{told}");
    let record = String::from_utf8(trail.record(&id)).unwrap();
    assert!(
        record.contains("gui.create.shaft") && !record.contains("boss.hydra"),
        "{record}"
    );
}

/// Nobody has looked at a page before, and whoever wants all of it anew gets
/// that.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_finds_by_itself_what_the_mod_has() {
    let site = Site::start().await;
    for (reuses, anew) in [(true, false), (false, false), (true, true)] {
        let trail = Trail::with_mod("1.2", &site).await;
        let mut settings = trail.wb.settings();
        settings.translation.reuse_previous = reuses;
        trail.wb.save_settings(settings).await.unwrap();
        let order = Order {
            anew,
            ..all_of_it()
        };
        run(&trail.wb, order).await;
        let sent = trail.server.take_lines();
        let is_there = ["Many Heads", "Turn the gear"].map(|text| sent.contains(text));
        assert_eq!(is_there, [anew; 2], "{reuses}: {sent:?}");
        assert_eq!(sent.len(), if anew { 5 } else { 3 }, "{reuses}: {sent:?}");
    }
}

/// A pack gets new lines, and mods come and go, after its translation is
/// through. What the mod shows by then is no more work than it was before.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_goes_by_what_the_mod_shows_now() {
    let site = Site::start().await;
    let trail = Trail::with_mod("1.2", &site).await;
    let id = run(&trail.wb, all_of_it()).await.id;
    assert_eq!(trail.server.take_lines().len(), 3);
    let left = async || {
        let rest = trail.wb.rest_offers(id.clone(), None).await.unwrap();
        assert!(
            rest.offers
                .iter()
                .all(|offer| offer.quote.lines == rest.lines)
        );
        rest.lines
    };
    let go_on = async || {
        go_on(&trail.wb, &id, Order::default()).await;
        trail.server.take_lines().into_iter().collect::<Vec<_>>()
    };
    assert_eq!(left().await, 0);

    // The site has one of two new lines, and by now one that was translated here.
    let words = r#"{"gui.create.gear":"Turn the gear","gui.create.shaft":"Place the shaft",
        "gui.create.belt":"Lay a belt","gui.create.crank":"Turn the crank"}"#;
    mod_jar(
        &trail.root.path().join("pack"),
        "create",
        "Create",
        words,
        None,
    );
    let more = [
        ("gui.create.belt", "Lay a belt", "벨트를 깔아요"),
        ("gui.create.shaft", "Place the shaft", "축을 놓아요"),
    ];
    let more = more.map(|(key, source, words)| from_site("create", key, source, Some(words)));
    lock(&trail.game.from_site).extend(more);
    assert_eq!(left().await, 1);
    assert_eq!(go_on().await, ["Turn the crank"]);
    let rows = trail.wb.review_rows(id.clone(), ReviewFilter::All);
    let rows = rows.await.unwrap();
    let text = |source: &str| {
        let row = rows.iter().find(|row| row.source_text == source);
        row.unwrap().translated_text.clone()
    };
    assert_eq!(
        text("Place the shaft").as_deref(),
        Some("번역 Place the shaft")
    );
    assert_eq!(text("Lay a belt"), None);

    // Without the mod nobody sees any of the site's.
    trail.game.put_mod(false);
    assert_eq!(left().await, 3);
    assert_eq!(go_on().await, ["Lay a belt", "Many Heads", "Turn the gear"]);
    assert_eq!(left().await, 0);
}

/// Taking moru.gg's translation makes nobody its translator: what it lacks is
/// all that a new one is for.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_taken_ready_made_is_kept_too() {
    let site = site_with(&only_quests()).await;
    let trail = Trail::new("1.2", &site).await;
    let mut settings = trail.wb.settings();
    settings.auto_apply = false;
    trail.wb.save_settings(settings).await.unwrap();
    let taken = trail.wb.take_existing(
        "fixture-pack".into(),
        "en_us".into(),
        "ko_kr".into(),
        |_| {},
    );
    taken.await.unwrap();
    let kept = trail.page().await.unwrap().previous.unwrap();
    assert_eq!((kept.reused, kept.translate), (1, 4));
    let from = &kept.sources[0];
    assert_eq!(
        (from.kind, from.pack.as_deref()),
        (Kind::Part, Some("fixture-pack"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn its_page_can_name_the_translation_it_starts_from() {
    const NOTE: &str =
        "바탕 번역: ann · https://moru.gg/ko/pack/e1d6975c-d251-4b22-b294-e3f4028eb8ec";
    let site = site_with(&only_quests()).await;
    let trail = Trail::new("1.2", &site).await;
    trail.page().await.unwrap();
    let id = run(&trail.wb, all_of_it()).await.id;
    // The others go up by themselves here. Of this one nobody has read yet
    // whom it names, and nobody is to think that it is there.
    trail.wb.finish_due(now_ms()).await;
    assert!(trail.wb.settings().auto_upload && site.registered().is_empty());
    let (_, told) = lock(&trail.told).pop().unwrap();
    assert!(told.ends_with("moru.gg에는 아직 올리지 않았어요"), "{told}");
    let asks = async || {
        let job = trail.wb.view_of(id.clone()).await.unwrap();
        job.after.unwrap().asks_first
    };
    assert!(asks().await);
    let no = trail.wb.leave_step(id.clone(), FinishStep::Share);
    no.await.unwrap();
    assert!(!asks().await);
    let basis = trail.wb.basis_of(id.clone()).await.unwrap().unwrap();
    assert_eq!(basis.by.as_deref(), Some("ann"));
    assert_eq!(basis.url, format!("{}ko/pack/fixture-pack", site.origin));
    assert!(basis.is_named_by(Some("ben")) && !basis.is_named_by(Some("ann")));

    let said = |at: usize| site.registered()[at].get("description").cloned();
    let share = async || trail.wb.publish_job(id.clone()).await.unwrap();
    let note = trail.wb.note_page(id.clone(), format!(" {NOTE} "));
    note.await.unwrap();
    share().await;
    assert_eq!(said(0), Some(NOTE.into()));

    // The next time its page has what somebody has made of it since. And once
    // no line of the other one is left, there is nobody to name.
    let rows = trail.wb.review_rows(id.clone(), ReviewFilter::All);
    let rows = rows.await.unwrap();
    let quest = rows.iter().find(|row| row.source_text == "Punch a tree");
    let quest = quest.unwrap();
    let edit = ManualEdit {
        id: quest.id.clone(),
        text: "나무를 때려요".into(),
    };
    let edited = trail.wb.review_edit(id.clone(), vec![edit]).await.unwrap();
    let edits = trail
        .wb
        .review_commit(id.clone(), edited, vec![quest.id.clone()]);
    edits.await.unwrap();
    share().await;
    assert_eq!(said(1), None);
    assert_eq!(trail.wb.basis_of(id.clone()).await.unwrap(), None);
}

#[test]
fn pack_names_match_however_they_are_cased() {
    assert!(same_name("All the Mods 9", " all the mods 9 "));
    assert!(!same_name("All the Mods 9", "All the Mods 10"));
    assert!(!same_name(" ", " "));
}

const GEAR: &str = "Turn the gear";
const TREE: &str = "Punch a tree";
const MINE: &str = "제가 고친 말";

/// Puts that line of `id` into somebody's own words, and those into the game.
/// The files it was exported to are from before, and nothing makes them again.
async fn correct(wb: &Workbench, id: &str, line: &str) {
    let rows = wb.review_rows(id.to_owned(), ReviewFilter::All).await;
    let row = rows
        .unwrap()
        .into_iter()
        .find(|row| row.source_text == line);
    let row = row.unwrap().id;
    let edit = ManualEdit {
        id: row.clone(),
        text: MINE.into(),
    };
    let edited = wb.review_edit(id.to_owned(), vec![edit]).await.unwrap();
    let edited = wb.review_commit(id.to_owned(), edited, vec![row]);
    edited.await.unwrap();
    let placed = wb.take_step(id.to_owned(), FinishStep::Place, false);
    placed.await.unwrap();
}

/// What the desk has for that line of `id`, if the game has the same.
async fn shown(wb: &Workbench, id: &str, line: &str) -> Option<String> {
    let rows = wb.review_rows(id.to_owned(), ReviewFilter::All).await;
    let row = rows
        .unwrap()
        .into_iter()
        .find(|row| row.source_text == line);
    let words = row?.translated_text?;
    let pack = PathBuf::from(&now(wb, id).modpack);
    let quests = pack.join("config/ftbquests/quests/chapters/one.snbt");
    let in_quests = fs::read_to_string(quests).unwrap().contains(&words);
    let mut packs = fs::read_dir(pack.join("resourcepacks"))
        .into_iter()
        .flatten();
    let in_pack = packs.any(|made| {
        let mut made = Archive::open(&made.unwrap().path()).unwrap();
        let of_mod = made.read("assets/create/lang/ko_kr.json").unwrap();
        of_mod.is_some_and(|of_mod| {
            let of_mod: serde_json::Value = serde_json::from_slice(&of_mod).unwrap();
            of_mod["gui.create.gear"] == *words
        })
    });
    (now(wb, id).applied && (in_quests || in_pack)).then_some(words)
}

fn says_version(pack: &Path, version: Option<&str>) {
    let manifest = serde_json::json!({"manifestType": "minecraftModpack", "name": "Fixture",
        "version": version});
    fs::write(pack.join("manifest.json"), manifest.to_string()).unwrap();
}

/// A pack translated without what `left_out` names, with one line corrected
/// since.
async fn corrected(root: &Path, version: Option<&str>, left_out: &Scope) -> (Workbench, String) {
    let pack = root.join("pack");
    write_pack(&pack);
    says_version(&pack, version);
    let server = ModelServer::start().await;
    let wb = open(root, &server, "ollama/fixture").await;
    let first = translate_all_but(&wb, left_out).await;
    correct(&wb, &first, GEAR).await;
    assert_eq!(shown(&wb, &first, GEAR).await.as_deref(), Some(MINE));
    (wb, first)
}

/// The mod comes in another file, which has one line more.
fn is_updated(pack: &Path) {
    says_version(pack, Some("1.3.0"));
    let words = r#"{"gui.create.gear":"Turn the gear","gui.create.shaft":"Place the shaft",
        "gui.create.belt":"Lay a belt"}"#;
    mod_jar(pack, "create", "Create", words, None);
    let mods = pack.join("mods");
    fs::rename(mods.join("create-1.0.jar"), mods.join("create-2.0.jar")).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_stays_in_an_updated_pack() {
    let temp = tempfile::tempdir().unwrap();
    let (wb, _) = corrected(temp.path(), Some("1.2.0"), &Scope::default()).await;
    is_updated(&temp.path().join("pack"));
    let next = translate_all_but(&wb, &Scope::default()).await;
    assert_eq!(shown(&wb, &next, GEAR).await.as_deref(), Some(MINE));
    // And in the one after that, though nobody corrected it there.
    says_version(&temp.path().join("pack"), Some("1.4.0"));
    let last = translate_all_but(&wb, &Scope::default()).await;
    assert_eq!(shown(&wb, &last, GEAR).await.as_deref(), Some(MINE));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_stays_in_a_pack_without_a_version() {
    let temp = tempfile::tempdir().unwrap();
    let (wb, _) = corrected(temp.path(), None, &Scope::default()).await;
    let flower = r#"{"item.petal":"Pick a flower"}"#;
    let pack = temp.path().join("pack");
    mod_jar(&pack, "botania", "Botania", flower, None);
    let next = translate_all_but(&wb, &Scope::default()).await;
    assert_eq!(shown(&wb, &next, GEAR).await.as_deref(), Some(MINE));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_stays_when_the_rest_is_translated() {
    let temp = tempfile::tempdir().unwrap();
    let no_quests = Scope {
        kinds: [TextKind::Quests].into(),
        ..Scope::default()
    };
    let (wb, _) = corrected(temp.path(), Some("1.2.0"), &no_quests).await;
    let next = translate_all_but(&wb, &Scope::default()).await;
    assert_eq!(shown(&wb, &next, GEAR).await.as_deref(), Some(MINE));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_of_a_shared_translation_stays() {
    let site = site_with(&only_quests()).await;
    for is_taken in [true, false] {
        let trail = Trail::new("1.2", &site).await;
        // Somebody takes it ready-made, or lets his own begin with it.
        let first = match is_taken {
            true => {
                let (source, target) = ("en_us".into(), "ko_kr".into());
                let taken = trail
                    .wb
                    .take_existing("fixture-pack".into(), source, target, |_| {});
                taken.await.unwrap().id
            }
            false => translate_all_but(&trail.wb, &Scope::default()).await,
        };
        correct(&trail.wb, &first, TREE).await;
        assert_eq!(
            shown(&trail.wb, &first, TREE).await.as_deref(),
            Some(MINE),
            "{is_taken}"
        );
        if !is_taken {
            let manifest = trail.root.path().join("pack/manifest.json");
            let newer = fs::read_to_string(&manifest).unwrap();
            fs::write(&manifest, newer.replace("\"1.2\"", "\"1.3\"")).unwrap();
        }
        let next = translate_all_but(&trail.wb, &Scope::default()).await;
        assert_ne!(next, first);
        assert_eq!(
            shown(&trail.wb, &next, TREE).await.as_deref(),
            Some(MINE),
            "{is_taken}"
        );
    }
}

/// An export needs the pack as it was and a folder to write to. The line needs
/// neither.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_stays_where_nothing_can_be_exported_again() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let (wb, first) = corrected(temp.path(), Some("1.2.0"), &Scope::default()).await;
    let pack = temp.path().join("pack");
    is_updated(&pack);
    fs::remove_file(pack.join("mods/jade-1.0.jar")).unwrap();
    let job = wb.open_job(&first).unwrap();
    let exports = job.dir.join("exports");
    let allow = |mode| fs::set_permissions(&exports, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    assert!(wb.refresh_auto_export(&job).is_err());
    let next = translate_all_but(&wb, &Scope::default()).await;
    allow(0o755);
    assert_eq!(shown(&wb, &next, GEAR).await.as_deref(), Some(MINE));
}

/// Old words are better than no translation, and without those it is all new.
/// The log says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_pack_is_translated_though_nobody_can_read_what_was_corrected() {
    for is_exported in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let (wb, first) = corrected(temp.path(), Some("1.2.0"), &Scope::default()).await;
        is_updated(&temp.path().join("pack"));
        let job = wb.open_job(&first).unwrap();
        fs::write(job.dir.join("review.json"), "{").unwrap();
        if !is_exported {
            let folder = wb.auto_folder(&job).unwrap();
            fs::write(folder.join("moru.lock"), "{").unwrap();
        }
        let next = translate_all_but(&wb, &Scope::default()).await;
        let words = shown(&wb, &next, GEAR).await;
        assert_eq!(words, Some(format!("번역 {GEAR}")));
        let kept = Previous::load(&wb.open_job(&next).unwrap().dir).unwrap();
        let reused = kept.map_or(0, |kept| kept.reused());
        assert_eq!(reused > 0, is_exported, "{reused}");
        let log = fs::read_to_string(temp.path().join("data/logs/moru.log")).unwrap();
        let why = format!("job {first}: what was corrected in it can't be read");
        assert!(log.contains(&why), "{log}");
    }
}

/// A pack with a corrected line that got a mod more, and the order that gives
/// what is new to an AI the person uses since.
async fn with_another_ai(root: &Path) -> (Workbench, String, Order) {
    let (wb, id) = corrected(root, None, &Scope::default()).await;
    let flower = r#"{"gui.create.petal":"Pick a flower"}"#;
    mod_jar(&root.join("pack"), "botania", "Botania", flower, None);
    let mut settings = wb.settings();
    settings.translate_model = "custom/fixture".into();
    wb.save_settings(settings).await.unwrap();
    let order = Order {
        ai: Some("custom".into()),
        ..unpriced()
    };
    (wb, id, order)
}

/// That job is through with the other AI, and has both lines.
async fn has_both(wb: &Workbench, job: Job) {
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(job.crew.translate, "custom/fixture");
    wb.finish_due(now_ms()).await;
    assert_eq!(shown(wb, &job.id, GEAR).await.as_deref(), Some(MINE));
    let rows = wb.review_rows(job.id, ReviewFilter::All).await.unwrap();
    let petal = rows.iter().find(|row| row.source_text == "Pick a flower");
    let petal = petal.and_then(|row| row.translated_text.as_deref());
    assert_eq!(petal, Some("번역 Pick a flower"));
}

/// It is the same translation with all that was corrected in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_stays_when_another_ai_translates_the_rest() {
    let temp = tempfile::tempdir().unwrap();
    let (wb, id, order) = with_another_ai(temp.path()).await;
    let job = go_on(&wb, &id, order).await;
    has_both(&wb, job).await;
}

/// Until 3.0.0-beta.1 no run with another AI could read the corrections, and
/// after a few tries the job waited for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_stopped_over_another_ai_opens_and_goes_on() {
    const HOURS: u64 = 3_600_000;
    for is_given_up in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let (wb, id, order) = with_another_ai(temp.path()).await;
        let corrections = wb.open_job(&id).unwrap().dir.join("review.json");
        let with_the_first_model = fs::read_to_string(&corrections).unwrap();
        assert!(with_the_first_model.contains("ollama/fixture"));
        fs::write(&corrections, "{").unwrap();
        wb.resume_job(id.clone(), order).await.unwrap();
        for tried in 0..6 {
            assert!(wb.run_due(now_ms() + tried * 5 * HOURS).await);
        }
        let stuck = now(&wb, &id);
        assert_eq!(stuck.state, JobState::Paused);
        assert_eq!(stuck.crew.translate, "custom/fixture");
        let needs = |job: &Job| {
            matches!(
                job.now,
                Now::Needs {
                    what: Need::Trouble,
                    ..
                }
            )
        };
        assert!(needs(&stuck), "{:?}", stuck.now);
        fs::write(&corrections, with_the_first_model).unwrap();
        if is_given_up {
            wb.cancel_job(&id).unwrap();
        }

        // Nothing goes on by itself, but all of it can be read.
        assert!(!wb.run_due(now_ms() + 48 * HOURS).await);
        assert_eq!(needs(&now(&wb, &id)), !is_given_up);
        let rows = wb.review_rows(id.clone(), ReviewFilter::All).await.unwrap();
        let gear = rows.iter().find(|row| row.source_text == GEAR).unwrap();
        assert_eq!(gear.translated_text.as_deref(), Some(MINE));
        let job = go_on(&wb, &id, Order::default()).await;
        has_both(&wb, job).await;
    }
}
