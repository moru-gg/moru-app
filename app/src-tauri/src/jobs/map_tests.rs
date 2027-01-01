//! A map through the app: chosen, checked, translated by an ordinary job,
//! saved in each of the ways and shared without a word of the map.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use moru_core::archive::{Archive, NewMember, write_zip};
use moru_core::world::{IfChanged, MapUndo, Originals};
use moru_runtime::MapPlaces;
use moru_runtime::pictures::FontShelf;
use serde_json::{Value, json};
use url::Url;

use super::fixtures::{
    Answer, ModelServer, Refusal, Site, Told, go_on, now, open, open_told, run, unpriced,
};
use super::privacy_tests::{listener, serve};
use super::*;
use crate::{Environment, IntoWorld, SaveTo, Shell, ToolPickKind};

/// A `level.dat` that says 1.20.1 and nothing else.
pub(crate) const LEVEL: &[u8] =
    b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\xe3\x62\x60\xe0\x62\x60\x71\x49\
    \x2c\x49\x64\x66\xe0\x06\x51\x61\xa9\x45\xc5\x99\xf9\x79\x0c\x0c\xbc\x9d\
    \xcc\x0c\xec\x65\x30\x9e\xd7\x5e\x2e\x06\x76\xa8\x1c\x07\x03\x8b\x5f\x62\
    \x6e\x2a\x03\x9b\xa1\x9e\x91\x81\x9e\x21\x03\x03\x03\x00\x2e\xd9\x74\x85\
    \x46\x00\x00\x00";
const FUNCTION: &str = "datapacks/story/data/story/functions/intro.mcfunction";
const INTRO: &str = "\
# plays once
execute as @a run tellraw @s {\"text\":\"Open the map\"}
title @a title {\"text\":\"Trail Compass\"}
";

/// The same, of a world its maker called `§6The Old Castle§r v1.2`.
const CASTLE: &[u8] =
    b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\xe3\x62\x60\xe0\x62\x60\x71\x49\x2c\x49\
    \x64\x66\xe0\x06\x51\x61\xa9\x45\xc5\x99\xf9\x79\x0c\x0c\xbc\x9d\xcc\x0c\xec\x65\
    \x30\x9e\xd7\x5e\x0e\x06\x4e\x9f\xd4\xb2\xd4\x1c\xbf\xc4\xdc\x54\x06\xc9\x43\xcb\
    \xcd\x42\x32\x52\x15\xfc\x73\x52\x14\x9c\x13\x8b\x4b\x72\x52\x0f\x2d\x2f\x52\x28\
    \x33\xd4\x33\xe2\x62\x60\x87\x1a\xc1\xc1\xc0\x02\x56\xcb\x06\x14\x35\xd0\x33\x64\
    \x60\x60\x00\x00\x13\xd0\xf3\xa7\x6d\x00\x00\x00";

/// A world whose one function says `text`.
fn write_map(map: &Path, text: &str) {
    write_world(map, LEVEL, text);
}

fn write_world(map: &Path, level: &[u8], text: &str) {
    fs::create_dir_all(map.join(FUNCTION).parent().unwrap()).unwrap();
    fs::write(map.join("level.dat"), level).unwrap();
    fs::write(map.join(FUNCTION), text).unwrap();
}

struct MapShell {
    map: PathBuf,
    pack: PathBuf,
    exports: PathBuf,
    opened: Mutex<Vec<PathBuf>>,
}

impl Shell for MapShell {
    fn pick_folder(&self, purpose: FolderPurpose, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(Some(match purpose {
            FolderPurpose::Map | FolderPurpose::Modpack => self.map.clone(),
            FolderPurpose::ResourcePack => self.pack.clone(),
            FolderPurpose::MapCopy | FolderPurpose::MapPack => self.exports.clone(),
            _ => panic!("no other folder is asked for"),
        }))
    }

    fn pick_tool_path(&self, _: ToolPickKind, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(Some(self.map.join("datapacks/readme.zip")))
    }

    fn confirm(&self, _: &str, _: &str) -> Result<bool, String> {
        panic!("a local model that publishes nothing asks nothing")
    }

    fn open_browser(&self, _: &Url) -> Result<(), String> {
        unreachable!()
    }

    fn open_directory(&self, path: &Path) -> Result<(), String> {
        lock(&self.opened).push(path.to_owned());
        Ok(())
    }

    /// The version is beside the game.
    fn fits(&self, game: &Path, pack: &Path) -> Option<bool> {
        let version = fs::read_to_string(game.with_extension("version")).ok()?;
        Some(moru_core::mcmeta::surely_fits(pack, &version))
    }
}

fn reply(_: &str, body: &[u8]) -> String {
    let request: Value = serde_json::from_slice(body).unwrap();
    let content = super::fixtures::reply_to(&request, |row| match row.text.as_str() {
        "Open the map" => "지도 열기".into(),
        "Trail Compass" => "탐험 나침반".into(),
        other => panic!("{other} is no text of the map"),
    });
    format!(
        "{}\n",
        json!({"model": "fixture", "message": {"role": "assistant", "content": content}, "done": true, "done_reason": "stop"})
    )
}

#[test]
fn a_translation_goes_into_a_world_only_where_it_may() {
    let goes = |into: IntoWorld, way: MapWay| {
        [None, Some(true), Some(false)].map(|wanted| into.goes_in(way, wanted))
    };
    for way in [MapWay::Overwrite, MapWay::Both] {
        assert_eq!(goes(IntoWorld::Usual, way), [true, true, false]);
        assert_eq!(goes(IntoWorld::Wanted, way), [false, true, false]);
        assert_eq!(goes(IntoWorld::Never, way), [false; 3]);
    }
    // A resource pack changes no world.
    for into in [IntoWorld::Usual, IntoWorld::Wanted, IntoWorld::Never] {
        assert_eq!(goes(into, MapWay::Pack), [true, true, false]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_is_translated_like_a_pack_and_saved_as_a_copy() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let map = root.join("Old Castle");
    write_map(&map, INTRO);
    fs::write(map.join("datapacks/readme.zip"), "no zip at all").unwrap();
    let exports = root.join("data/exports");
    fs::create_dir_all(&exports).unwrap();
    let shell = Arc::new(MapShell {
        map: map.clone(),
        pack: map.join("story-pack"),
        exports: exports.clone(),
        opened: Mutex::default(),
    });
    let (model, model_origin) = listener().await;
    let (web, web_origin) = listener().await;
    let wb = Workbench::new(
        root.join("data"),
        Environment::Portable {
            fixture: map.clone(),
            model_origin: Some(model_origin),
            web_origin: Some(web_origin),
        },
        shell.clone(),
    )
    .unwrap();
    let calls = Mutex::new(Vec::new());
    let web = serve(web, "403 Forbidden", "application/json", |first, _| {
        lock(&calls).push(first.to_owned());
        "{}".into()
    });
    let scenario = async {
        let refused = wb.choose_map(true).await.unwrap_err();
        assert!(refused.starts_with("pack-unknown:"), "{refused}");
        assert!(wb.selected_instance().await.unwrap().is_none());
        assert_eq!(wb.choose_map(false).await.unwrap(), Some(path_text(&map)));
        let chosen = wb.selected_instance().await.unwrap().unwrap();
        assert!(chosen.map);
        assert_eq!(chosen.name.as_deref(), Some("Old Castle"));
        assert_eq!(chosen.minecraft_version.as_deref(), Some("1.20.1"));

        let scan = wb
            .scan_selected("en_us".into(), "ko_kr".into(), |_| {})
            .await
            .unwrap();
        assert_eq!((scan.entries, scan.pending), (2, 2));
        assert_eq!(scan.map.unwrap().sources["functions"], 2);
        wb.save_settings(Settings {
            translate_model: "ollama/fixture".into(),
            review: Some(moru_translate::ReviewDepth::Off),
            ..Settings::default()
        })
        .await
        .unwrap();
        let done = run(
            &wb,
            Order {
                share: Some(false),
                in_place: Some(false),
                ..Order::default()
            },
        )
        .await;
        assert_eq!(done.state, JobState::Completed);
        assert!(done.is_map && !done.in_place && !done.auto_publish);
        let id = done.id;

        let translated = INTRO
            .replace("Open the map", "지도 열기")
            .replace("Trail Compass", "탐험 나침반");
        // The copy is beside the map by itself, and nothing else is made.
        wb.finish_due(now_ms()).await;
        let after = json!(now(&wb, &id).after);
        let beside = dunce::simplified(&root).join("Old Castle 한글패치");
        assert_eq!(after["place"]["state"], "done");
        assert_eq!(
            after["made"],
            json!([{"what": "map", "directory": path_text(&beside), "path": path_text(&beside),
                "zip": false, "place": "new", "behind": false, "backup": null}])
        );
        assert_eq!(
            (&after["pictures"], &after["left"]),
            (&json!(0), &json!([]))
        );
        // moru 2 wrote one thing for a map and kept it under another name.
        let kept = wb.open_job(&id).unwrap().dir.join("after.json");
        let mut old: Value = serde_json::from_slice(&fs::read(&kept).unwrap()).unwrap();
        old["copy"] = old["made"][0].take();
        old["copy"]["way"] = json!("copy");
        old.as_object_mut().unwrap().remove("made");
        fs::write(&kept, old.to_string()).unwrap();
        assert_eq!(json!(now(&wb, &id).after)["made"], after["made"]);
        assert_eq!(
            (&after["files"]["state"], &after["share"]["state"]),
            (&json!("off"), &json!("off"))
        );
        assert_eq!(
            fs::read_to_string(beside.join(FUNCTION)).unwrap(),
            translated
        );
        assert!(lock(&shell.opened).is_empty(), "nothing opens by itself");
        wb.open_export_folder(id.clone()).await.unwrap();
        // Windows spells one folder in two ways.
        let opened = |folder: &Path| {
            let path = lock(&shell.opened).pop().unwrap();
            assert_eq!(dunce::simplified(&path), dunce::simplified(folder));
        };
        opened(&beside);
        for (zip, name) in [
            (false, "Old Castle 한글패치"),
            (true, "Old Castle 한글패치.zip"),
            (false, "Old Castle 한글패치 (2)"),
        ] {
            let to = if zip { SaveTo::Zip } else { SaveTo::Folder };
            let saved = wb.save_map(id.clone(), MapWay::Overwrite, to).await;
            let saved = json!(saved.unwrap().unwrap());
            let path = exports.join(name);
            assert_eq!(saved["made"].as_array().unwrap().len(), 1);
            assert_eq!(
                saved["made"][0]["path"],
                path_text(dunce::simplified(&path))
            );
            assert_eq!(saved["translated"], 2);
            assert_eq!(
                (&saved["left"], &saved["open_error"]),
                (&json!([]), &Value::Null)
            );
            assert_eq!(saved["withheld"], json!({"rows": [], "files": []}));
            opened(if zip { &exports } else { &path });
            if !zip {
                assert_eq!(fs::read_to_string(path.join(FUNCTION)).unwrap(), translated);
            }
        }
        wb.open_export_folder(id.clone()).await.unwrap();
        opened(&exports.join("Old Castle 한글패치 (2)"));
        assert_eq!(fs::read_to_string(map.join(FUNCTION)).unwrap(), INTRO);

        // Nobody gave this world a name, and its folder's is the person's.
        let error = wb.publish_job(id.clone()).await.err().unwrap();
        assert!(error.starts_with("share-unnamed: "), "{error}");
        let state = json!(wb.apply_state(id.clone()).await.unwrap());
        assert_eq!(state["blocked"], "map");
        assert!(wb.apply_to_instance(id.clone(), true, false).await.is_err());
        // Reading moru.gg's public terms names the languages and nothing else.
        assert_eq!(
            *lock(&calls),
            ["GET /api/glossary/manifest?lang=ko_kr&source=en_us HTTP/1.1"]
        );
    };
    tokio::select! {
        () = serve(model, "200 OK", "application/x-ndjson", reply) => unreachable!(),
        () = web => unreachable!(),
        result = tokio::time::timeout(Duration::from_secs(60), scenario) => result.unwrap(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_is_parted_waits_out_a_limit_and_takes_a_fix_made_by_hand() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    // The game takes 32 characters for a book's title, and 31 are used.
    let story = "\
tellraw @a {\"text\":\"Open the map\"}
give @p written_book{title:\"The Long Road to the Old Castle\",author:\"Mira\",pages:['{\"text\":\"Turn back\"}']}
";
    write_map(&root.join("pack"), story);
    let server = ModelServer::start().await;
    let wb = open(&root, &server, "custom/fixture").await;
    let scenario = async {
        let scan = wb
            .scan_selected("en_us".into(), "ko_kr".into(), |_| {})
            .await
            .unwrap();
        let lists: Vec<&str> = scan.units.iter().map(|unit| unit.root.as_str()).collect();
        let [title, pages] = ["level.dat!/names", "level.dat!/books"];
        assert_eq!(lists, [title, pages, "level.dat!/functions/"]);

        // The book stays out. The limit stops the rest, which goes on by
        // itself under the one approval.
        server.answers(Answer::Refuse(Refusal {
            status: 429,
            body: r#"{"error":{"message":"The usage limit has been reached","type":"usage_limit_reached"}}"#,
        }));
        let scope = Scope {
            files: BTreeSet::from([title, pages].map(str::to_owned)),
            ..Scope::default()
        };
        let paused = run(
            &wb,
            Order {
                scope: Some(scope),
                in_place: Some(false),
                ..unpriced()
            },
        )
        .await;
        let Now::Waiting { at_ms, .. } = paused.now else {
            panic!("{:?}", paused.now)
        };
        let id = paused.id;
        server.answers(Answer::Echo);
        assert!(wb.run_due(at_ms).await);
        let job = now(&wb, &id);
        // Its title, who wrote it and its page.
        assert_eq!((job.state, job.left_out.lines), (JobState::Completed, 3));
        assert_eq!(
            server.take_lines(),
            BTreeSet::from(["Open the map".to_owned()])
        );

        let whole = Order {
            scope: Some(Scope::default()),
            ..unpriced()
        };
        let done = go_on(&wb, &id, whole).await;
        assert_eq!(done.state, JobState::Completed);
        assert!(!server.take_lines().contains("Open the map"));
        let job = wb.open_job(&id).unwrap();
        let save = |name: &str| {
            let places = MapPlaces {
                map: Some(root.join(name)),
                pack: None,
                added: None,
                in_place: false,
            };
            moru_runtime::save_map(&job, FontShelf::of(&root), &places, &|_| ()).unwrap()
        };
        let copy = save("before");
        assert_eq!(copy.withheld.rows.len(), 1);
        assert_eq!(
            copy.withheld.rows[0].reasons[0],
            "text is too long here (34, at most 32); shorten it"
        );

        // Shortened by hand, it goes in.
        let edit = ManualEdit {
            id: copy.withheld.rows[0].id.clone(),
            text: "짧게".into(),
        };
        let rows = vec![edit.id.clone()];
        wb.finish_due(now_ms()).await;
        let behind = |id: &str| json!(now(&wb, id).after)["made"][0]["behind"].clone();
        assert_eq!(behind(&id), false);
        let preview = wb.review_edit(id.clone(), vec![edit]).await.unwrap();
        wb.review_commit(id.clone(), preview, rows).await.unwrap();
        assert_eq!(behind(&id), true);
        let placed = wb.take_step(id.clone(), FinishStep::Place, false).await;
        assert_eq!(json!(placed.unwrap().after)["made"][0]["behind"], false);
        // A font that is to stay as the map has it changes the copy too.
        for on in [true, false] {
            let font = "minecraft:runes".to_owned();
            wb.keep_map_font(id.clone(), font, on).await.unwrap();
            assert_eq!(behind(&id), on);
        }
        let copy = save("after");
        assert!(copy.withheld.is_empty(), "{:?}", copy.withheld);
        assert_eq!(
            fs::read_to_string(copy.map.unwrap().path.join(FUNCTION)).unwrap(),
            story
                .replace("Open the map", "번역 Open the map")
                .replace("The Long Road to the Old Castle", "짧게")
                .replace("Mira", "번역 Mira")
                .replace("Turn back", "번역 Turn back")
        );
        assert_eq!(
            fs::read_to_string(root.join("pack").join(FUNCTION)).unwrap(),
            story
        );
    };
    tokio::time::timeout(Duration::from_secs(60), scenario)
        .await
        .unwrap();
}

/// Of a map's texts one stands in it and the other in its own language file.
#[tokio::test(flavor = "multi_thread")]
async fn a_maps_own_lines_are_saved_as_a_resource_pack() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let map = root.join("Old Castle");
    write_map(&map, "tellraw @a {\"text\":\"Open the map\"}\n");
    let pack = write_zip(&[NewMember {
        name: "assets/story/lang/en_us.json",
        data: br#"{"story.compass":"Trail Compass"}"#,
        deflate: true,
    }]);
    fs::write(map.join("resources.zip"), pack.unwrap()).unwrap();
    let exports = root.join("data/exports");
    fs::create_dir_all(&exports).unwrap();
    let shell = Arc::new(MapShell {
        map: map.clone(),
        pack: map.join("story-pack"),
        exports: exports.clone(),
        opened: Mutex::default(),
    });
    let (model, model_origin) = listener().await;
    let environment = Environment::Portable {
        fixture: map.clone(),
        model_origin: Some(model_origin),
        web_origin: None,
    };
    let wb = Workbench::new(root.join("data"), environment, shell.clone()).unwrap();
    let scenario = async {
        wb.choose_map(false).await.unwrap();
        let scan = wb
            .scan_selected("en_us".into(), "ko_kr".into(), |_| {})
            .await
            .unwrap();
        assert_eq!((scan.entries, scan.map.unwrap().pack_rows), (2, 1));
        wb.save_settings(Settings {
            translate_model: "ollama/fixture".into(),
            review: Some(moru_translate::ReviewDepth::Off),
            ..Settings::default()
        })
        .await
        .unwrap();
        let order = Order {
            share: Some(false),
            ..Order::default()
        };
        let id = run(&wb, order).await.id;
        for name in [
            "Old Castle 한글패치 리소스팩.zip",
            "Old Castle 한글패치 리소스팩 (2).zip",
        ] {
            let saved = wb.save_map(id.clone(), MapWay::Pack, SaveTo::Folder).await;
            let path = exports.join(name);
            assert_eq!(
                json!(saved.unwrap().unwrap()),
                json!({"made": [{"what": "added", "directory": path_text(dunce::simplified(&exports)),
                        "path": path_text(dunce::simplified(&path)), "zip": true, "place": "new",
                        "behind": false, "backup": null}],
                    "translated": 1, "pictures": 0, "withheld": {"rows": [], "files": []}, "left": [],
                    "open_error": null})
            );
            let opened = lock(&shell.opened).pop().unwrap();
            assert_eq!(dunce::simplified(&opened), dunce::simplified(&exports));
            let files = Archive::open(&path).unwrap().files().unwrap();
            let names: Vec<&str> = files.iter().map(|(name, ..)| name.as_str()).collect();
            let lines = "assets/story/lang/ko_kr.json";
            assert_eq!(names, [lines, "pack.mcmeta", "pack.png"]);
            assert!(String::from_utf8_lossy(&files[0].2).contains("탐험 나침반"));
        }
    };
    tokio::select! {
        () = serve(model, "200 OK", "application/x-ndjson", reply) => unreachable!(),
        result = tokio::time::timeout(Duration::from_secs(60), scenario) => result.unwrap(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_goes_the_way_a_person_chose_and_the_other_one_later() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let map = root.join("Old Castle");
    write_map(
        &map,
        "tellraw @a {\"text\":\"Open the map\"}\ntellraw @a {\"translate\":\"story.compass\"}\n",
    );
    // What a person downloads apart from the map.
    let pack = root.join("story-pack");
    let lines = pack.join("assets/story/lang/en_us.json");
    fs::create_dir_all(lines.parent().unwrap()).unwrap();
    fs::write(&lines, r#"{"story.compass":"Trail Compass"}"#).unwrap();
    let about = r#"{"pack":{"pack_format":15,"description":""}}"#;
    fs::write(pack.join("pack.mcmeta"), about).unwrap();
    let shell = Arc::new(MapShell {
        map: map.clone(),
        pack: pack.clone(),
        exports: root.join("data/exports"),
        opened: Mutex::default(),
    });
    let (model, model_origin) = listener().await;
    let environment = Environment::Portable {
        fixture: root.clone(),
        model_origin: Some(model_origin),
        web_origin: None,
    };
    let wb = Workbench::new(root.join("data"), environment, shell).unwrap();
    let asked = Mutex::new(String::new());
    let answer = |path: &str, body: &[u8]| {
        lock(&asked).push_str(&String::from_utf8_lossy(body));
        reply(path, body)
    };
    let scan = async || {
        let scan = wb.scan_selected("en_us".into(), "ko_kr".into(), |_| {});
        json!(scan.await.unwrap())
    };
    let way = |way| Scope {
        way,
        ..Scope::default()
    };
    let scenario = async {
        wb.choose_map(false).await.unwrap();
        let alone = scan().await;
        let said = |scan: &Value| {
            let ways = scan["ways"].as_array().unwrap().iter();
            let said = ways.map(|way| {
                (
                    way["way"].as_str().unwrap().to_owned(),
                    way["lines"].as_u64().unwrap(),
                    way["blocked"].as_str().map(str::to_owned),
                )
            });
            said.collect::<Vec<_>>()
        };
        let way_of = |way: &str, lines, blocked: Option<&str>| {
            (way.to_owned(), lines, blocked.map(str::to_owned))
        };
        let empty = Some("pack-empty");
        assert_eq!(
            said(&alone),
            [
                way_of("overwrite", 1, None),
                way_of("pack", 0, empty),
                way_of("both", 1, empty)
            ]
        );
        assert_eq!(
            (&alone["pack"], &alone["ways"][1]["stays"]),
            (
                &Value::Null,
                &json!([{"list": "functions", "why": "in_map", "count": 1}])
            )
        );
        // It lies beside the map and has the one line the map asks for.
        let offered = &alone["offered"];
        assert_eq!(offered["path"], path_text(&pack));
        assert_eq!((&offered["has"], &offered["of"]), (&json!(1), &json!(1)));
        let locales = || ("en_us".to_owned(), "ko_kr".to_owned());
        let preview = async |scope| {
            let (source, target) = locales();
            wb.scope_preview(source, target, scope, None, None).await
        };
        for refused in [MapWay::Pack, MapWay::Both] {
            let refused = preview(way(refused)).await.err().unwrap();
            assert!(refused.starts_with("pack-empty: "), "{refused}");
        }
        let order = |scope| Order {
            share: Some(false),
            apply: Some(true),
            scope: Some(scope),
            in_place: Some(false),
            ..Order::default()
        };
        let (source, target) = locales();
        let refused = wb.start_job(source, target, order(way(MapWay::Pack))).await;
        assert!(refused.err().unwrap().starts_with("pack-empty: "));

        let chosen = json!(wb.choose_map_pack(false).await.unwrap());
        assert_eq!(
            (&chosen["name"], &chosen["chosen"], &chosen["fits"]),
            (&json!("story-pack"), &json!(true), &json!(true))
        );
        let found = scan().await;
        assert_eq!(found["map"]["pack"], chosen);
        let told = json!({"name": "story-pack", "path": path_text(&pack), "from": "given",
            "bytes": chosen["bytes"], "fits": true});
        assert_eq!((&found["pack"], &found["offered"]), (&told, &Value::Null));
        assert_eq!(found["scope"], json!({}));
        assert_eq!(
            said(&found),
            [
                way_of("overwrite", 2, None),
                way_of("pack", 1, None),
                way_of("both", 2, None)
            ]
        );
        let less = json!(preview(way(MapWay::Pack)).await.unwrap());
        assert_eq!(less["pending"], 1);
        assert_eq!(less["left_out"], json!({"files": 1, "lines": 1}));
        assert_eq!(
            json!(preview(way(MapWay::Both)).await.unwrap())["pending"],
            2
        );

        wb.save_settings(Settings {
            translate_model: "ollama/fixture".into(),
            review: Some(moru_translate::ReviewDepth::Off),
            ..Settings::default()
        })
        .await
        .unwrap();
        let id = run(&wb, order(way(MapWay::Pack))).await.id;
        assert!(
            !lock(&asked).contains("Open the map"),
            "a line that stays was sent"
        );
        wb.finish_due(now_ms()).await;
        let after = json!(now(&wb, &id).after);
        let small = root.join("Old Castle 한글패치 리소스팩.zip");
        assert_eq!(after["place"]["state"], "done", "{after}");
        let made = |after: &Value| {
            let made = after["made"].as_array().unwrap().iter();
            let made = made.map(|made| [&made["what"], &made["path"]].map(|of| of.clone()));
            made.collect::<Vec<_>>()
        };
        let at = |path: &Path| json!(path_text(dunce::simplified(path)));
        assert_eq!(made(&after), [[json!("added"), at(&small)]]);
        let has_line = |pack: &Path| {
            let files = Archive::open(pack).unwrap().files().unwrap();
            files.iter().any(|(name, _, text)| {
                name.ends_with("ko_kr.json")
                    && String::from_utf8_lossy(text).contains("탐험 나침반")
            })
        };
        assert!(has_line(&small));
        let copy = root.join("Old Castle 한글패치");
        assert!(!copy.exists());
        let left = json!(wb.map_ways_left(id.clone()).await.unwrap());
        let left = left.as_array().unwrap().iter();
        let left: Vec<_> = left.map(|left| (&left["way"], &left["lines"])).collect();
        let lines = |way: &str, lines| (json!(way), json!(lines));
        let own = [lines("overwrite", 1), lines("pack", 0), lines("both", 1)];
        assert_eq!(left, own.each_ref().map(|(way, lines)| (way, lines)));

        // The map as well needs what nobody translated yet, and only that is
        // sent.
        let refused = wb.save_map(id.clone(), MapWay::Both, SaveTo::Folder).await;
        assert_eq!(refused.err().as_deref(), Some(scope::NEEDS_RUN));
        lock(&asked).clear();
        let more = Order {
            apply: Some(true),
            ..order(way(MapWay::Both))
        };
        go_on(&wb, &id, more).await;
        let sent = lock(&asked).clone();
        let asks = |line: &str| (1..=2).any(|row| sent.contains(&format!(r#"{row} \"{line}\""#)));
        // The other one stands beside it with the translation it has.
        assert!(asks("Open the map") && !asks("Trail Compass"), "{sent}");
        wb.finish_due(now_ms()).await;
        let after = json!(now(&wb, &id).after);
        let small = root.join("Old Castle 한글패치 리소스팩 (2).zip");
        let corrected = root.join("story-pack 한글패치.zip");
        assert_eq!(
            made(&after),
            [
                [json!("map"), at(&copy)],
                [json!("pack"), at(&corrected)],
                [json!("added"), at(&small)]
            ],
            "{after}"
        );
        let function = fs::read_to_string(copy.join(FUNCTION)).unwrap();
        assert!(function.contains("지도 열기"), "{function}");
        assert!(has_line(&small) && has_line(&corrected));
        assert!(!copy.join("resources.zip").exists());

        // Now that all of it is translated, it comes out in every way.
        let exports = root.join("data/exports");
        fs::create_dir_all(&exports).unwrap();
        for (way, files) in [(MapWay::Overwrite, 2), (MapWay::Pack, 1), (MapWay::Both, 3)] {
            let saved = wb.save_map(id.clone(), way, SaveTo::Zip).await;
            assert_eq!(saved.unwrap().unwrap().made.len(), files);
        }

        // The job goes on with the pack it was made with, or says it is gone.
        wb.clear_map_pack().await.unwrap();
        assert_eq!(scan().await["map"]["pack"], Value::Null);
        let again = async || {
            let saved = wb.save_map(id.clone(), MapWay::Pack, SaveTo::Folder).await;
            saved.map(drop)
        };
        again().await.unwrap();
        fs::rename(&pack, root.join("elsewhere")).unwrap();
        let gone = again().await.err().unwrap();
        assert!(gone.starts_with("map-pack-gone: "), "{gone}");
        assert!(wb.choose_map_pack(false).await.is_err());
        fs::rename(root.join("elsewhere"), &pack).unwrap();

        // Let go over the window: the pack is for the open map, a map is not.
        let last = Arc::new(Mutex::new(None));
        let heard = last.clone();
        wb.watch_drops(move |event| {
            if let crate::DropEvent::Dropped { token } = event {
                *lock(&heard) = Some(token);
            }
        });
        for (dropped, taken) in [(&pack, true), (&map, false)] {
            wb.dropped(vec![dropped.clone()]);
            let token = lock(&last).take().unwrap();
            let pack = wb.choose_dropped_map_pack(token).await.unwrap();
            assert_eq!(pack.is_some(), taken);
            assert_eq!(wb.last_dropped(token).is_none(), taken);
        }
        // A job whose pack moved asks for that, not for the map.
        let mut job = wb.open_job(&id).unwrap();
        job.record.options.map_pack = Some(path_text(&root.join("elsewhere")));
        job.save().unwrap();
        let found = wb.relocate_job(id.clone()).await.unwrap();
        assert!(found.is_some());
        let job = wb.open_job(&id).unwrap().record;
        assert_eq!(job.options.map_pack.as_deref(), pack.to_str());
        assert_eq!(job.modpack, path_text(&map));
    };
    tokio::select! {
        () = serve(model, "200 OK", "application/x-ndjson", answer) => unreachable!(),
        result = tokio::time::timeout(Duration::from_secs(120), scenario) => result.unwrap(),
    }
}

/// A computer with a world of the old castle that says `text`, and moru.gg.
async fn castle(text: &str, site: &Site) -> (tempfile::TempDir, ModelServer, Workbench) {
    let temp = tempfile::tempdir().unwrap();
    write_world(&temp.path().join("pack"), CASTLE, text);
    let server = ModelServer::start().await;
    let told = Told::default();
    let wb = open_told(temp.path(), &server, "ollama/fixture", told, Some(site)).await;
    (temp, server, wb)
}

async fn shared(wb: &Workbench) -> Option<crate::SharedMap> {
    let offered = wb.shared_map("en_us".into(), "ko_kr".into()).await;
    offered.unwrap()
}

fn said_in(map: &Path) -> String {
    fs::read_to_string(map.join(FUNCTION)).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_map_goes_to_the_site_and_the_next_person_takes_it() {
    let site = Site::start().await;
    let (_mine, _server, wb) = castle(INTRO, &site).await;
    assert_eq!(shared(&wb).await, None);
    let job = run(&wb, Order::default()).await;
    assert!(job.is_map && job.auto_publish);
    wb.finish_due(now_ms()).await;
    let after = json!(now(&wb, &job.id).after);
    assert_eq!(after["share"]["state"], "done", "{after}");
    let [(listed, patch)] = &*site.maps() else {
        panic!("one map went up");
    };
    assert_eq!(listed["map_name"], "The Old Castle");
    assert_eq!(listed["version"], "1.2");
    assert_eq!(listed["minecraft_version"], "1.20.1");
    assert_eq!(listed["rows"], 3);
    let patch = moru_core::world::patch::Patch::read(patch).unwrap();
    assert_eq!(patch.map, "The Old Castle", "not the folder's name");
    // Which server of this computer translated it is nobody else's business.
    assert_eq!(patch.model.as_deref(), Some("open/local"));
    assert_eq!(listed["model"], "open/local");
    let texts: Vec<_> = patch.rows.iter().map(|row| row.text.as_deref()).collect();
    assert_eq!(
        texts,
        [
            Some("번역 Open the map"),
            Some("번역 Trail Compass"),
            Some("번역 §6The Old Castle§r v1.2")
        ]
    );
    // Where its rows show is the job's own to say.
    let files: Vec<String> = vec!["level.dat!/functions/story/story".into()];
    let places = json!(wb.review_places(job.id.clone(), files).await.unwrap());
    assert_eq!(places["files"], json!([{"name": null, "kind": "world"}]));
    let shown = &places["scenes"][0]["shown"][0];
    assert_eq!(shown["holder"], "functions", "{places}");
    assert_eq!(places["scenes"][0]["about"], "");
    // It is up as it is: another press sends nothing.
    let receipt = wb.publish_job(job.id.clone()).await.unwrap();
    assert!(!receipt.changed);
    assert_eq!(site.maps().len(), 1);
    // 2.0 would not know what to make of a map's receipt.
    let dir = wb.open_job(&job.id).unwrap().dir;
    assert!(!dir.join("publication.json").exists());

    // The very same map: all of it, without a model.
    let (theirs, server, wb) = castle(INTRO, &site).await;
    let offer = shared(&wb).await.expect("the site has it");
    assert_eq!((offer.exact, offer.lines, offer.of), (true, 3, 3));
    assert_eq!(
        (offer.name.as_str(), offer.downloads),
        ("The Old Castle", 7)
    );
    let page = offer.url.clone();
    let taken = wb
        .take_map(offer.id, offer.url, "en_us".into(), "ko_kr".into())
        .await
        .unwrap();
    assert_eq!((taken.state, taken.is_map), (JobState::Completed, true));
    assert_eq!(taken.taken.unwrap().url, page);
    let own = said_in(&theirs.path().join("pack"));
    assert!(own.contains("번역 Open the map") && own.contains("번역 Trail Compass"));
    assert_eq!(server.requests(), 0);
    let error = wb.publish_job(taken.id).await.err().unwrap();
    assert!(error.starts_with("taken: "), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_is_read_once_for_all_that_is_looked_at_in_it() {
    let site = Site::start().await;
    let (_mine, _server, wb) = castle(INTRO, &site).await;
    let id = run(&wb, Order::default()).await.id;
    let told = Arc::new(Mutex::new(Vec::new()));
    let open = |is_left: bool| {
        let told = told.clone();
        wb.open_map(
            id.clone(),
            move || is_left,
            move |far| lock(&told).push(far),
        )
    };
    // Whoever has left the page doesn't wait for it any more.
    open(true).await.unwrap_err();
    assert!(lock(&wb.0.looks).is_none());
    lock(&told).clear();
    open(false).await.unwrap();
    assert_eq!(std::mem::take(&mut *lock(&told)).last(), Some(&99));
    open(false).await.unwrap();
    assert!(lock(&told).is_empty(), "it is there");

    // Those who wait for a look before theirs leave the job to other work.
    let row = wb.review_rows(id.clone(), Default::default());
    let row = row.await.unwrap().remove(0).id;
    let (has_turn, turn) = std::sync::mpsc::channel();
    let (goes_on, waits) = std::sync::mpsc::channel::<()>();
    let before = std::thread::spawn({
        let wb = wb.clone();
        move || {
            let _turn = lock(&wb.0.looks);
            has_turn.send(()).unwrap();
            waits.recv().unwrap();
        }
    });
    turn.recv().unwrap();
    let looks = [(); 3].map(|()| {
        let (wb, id, row) = (wb.clone(), id.clone(), row.clone());
        tokio::spawn(async move { wb.map_look(id, row.file, row.key, Vec::new(), None).await })
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(wb.lease(&id, None).expect("nobody has the job"));
    goes_on.send(()).unwrap();
    before.join().unwrap();
    for look in looks {
        assert!(!look.await.unwrap().unwrap().places.is_empty());
    }

    wb.close_map("another".into()).await.unwrap();
    assert!(lock(&wb.0.looks).is_some());
    wb.close_map(id).await.unwrap();
    assert!(lock(&wb.0.looks).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn another_release_of_a_shared_map_costs_only_its_new_lines() {
    let site = Site::start().await;
    let (_mine, _server, wb) = castle(INTRO, &site).await;
    run(&wb, Order::default()).await;
    wb.finish_due(now_ms()).await;

    let more = format!("{INTRO}tellraw @a {{\"text\":\"Turn back\"}}\n");
    let (theirs, server, wb) = castle(&more, &site).await;
    let offer = shared(&wb).await.expect("an earlier release is there");
    assert_eq!((offer.exact, offer.lines, offer.of), (false, 3, 4));
    let numbers = |shared: Option<String>| {
        wb.scope_preview(
            "en_us".into(),
            "ko_kr".into(),
            Scope::default(),
            shared,
            None,
        )
    };
    let kept = json!(numbers(Some(offer.id.clone())).await.unwrap());
    assert_eq!(kept["previous"]["reused"], 3);
    assert_eq!(kept["offers"][0]["quote"]["lines"], 1);
    // Translating it anew counts everything again.
    let anew = json!(numbers(None).await.unwrap());
    assert_eq!(anew["previous"], Value::Null);
    assert_eq!(anew["offers"][0]["quote"]["lines"], 4);

    let order = Order {
        keep: Some(offer.id),
        ..Order::default()
    };
    let job = run(&wb, order).await;
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(
        server.take_lines(),
        BTreeSet::from(["Turn back".to_owned()])
    );
    wb.finish_due(now_ms()).await;
    let own = said_in(&theirs.path().join("pack"));
    assert!(own.contains("번역 Open the map") && own.contains("번역 Turn back"));
    // The whole of it is the next one's.
    assert_eq!(site.maps().last().unwrap().0["rows"], 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_nobody_named_is_shared_once_the_person_names_it() {
    let site = Site::start().await;
    let temp = tempfile::tempdir().unwrap();
    write_map(&temp.path().join("pack"), INTRO);
    let server = ModelServer::start().await;
    let told = Told::default();
    let wb = open_told(temp.path(), &server, "ollama/fixture", told, Some(&site)).await;
    let id = run(&wb, Order::default()).await.id;
    wb.finish_due(now_ms()).await;
    let share = |id: &str| json!(now(&wb, id).after)["share"].clone();
    assert_eq!(share(&id)["hold"], "name");
    assert!(site.maps().is_empty());
    wb.rename_job(id.clone(), "Castle of Mira".into())
        .await
        .unwrap();
    wb.finish_due(now_ms()).await;
    assert_eq!(share(&id)["state"], "done");
    assert_eq!(site.maps()[0].0["map_name"], "Castle of Mira");
}

fn files_below(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => files.extend(files_below(&path)),
            false => drop(files.insert(path.clone(), fs::read(&path).unwrap())),
        }
    }
    files
}

/// A map where it is played, with the pack it came with among the game's.
#[tokio::test(flavor = "multi_thread")]
async fn a_map_in_a_game_is_translated_where_it_is_and_put_back() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let game = root.join("old/i/trail-ab12/game");
    let map = game.join("saves/Old Castle");
    let intro =
        "tellraw @a {\"text\":\"Open the map\"}\ntellraw @a {\"translate\":\"story.compass\"}\n";
    write_map(&map, intro);
    let about = br#"{"pack":{"pack_format":15,"description":""}}"#;
    let zip = |files: &[(&str, &[u8])]| {
        let files = files.iter().map(|(name, data)| NewMember {
            name,
            data,
            deflate: true,
        });
        write_zip(&files.collect::<Vec<_>>()).unwrap()
    };
    let packs = game.join("resourcepacks");
    fs::create_dir_all(&packs).unwrap();
    let own = packs.join("Castle.zip");
    let lines = (
        "assets/story/lang/en_us.json",
        br#"{"story.compass":"Trail Compass"}"#.as_slice(),
    );
    fs::write(&own, zip(&[("pack.mcmeta", about), lines])).unwrap();
    // One the player has for other reasons.
    let texture = ("assets/minecraft/textures/block/stone.png", b"".as_slice());
    fs::write(
        packs.join("Stones.zip"),
        zip(&[("pack.mcmeta", about), texture]),
    )
    .unwrap();
    let options = "version:3465\nresourcePacks:[\"vanilla\",\"file/Stones.zip\"]\nlang:en_us\n";
    fs::write(game.join("options.txt"), options).unwrap();
    let before = files_below(&game);

    let shell = Arc::new(MapShell {
        map: map.clone(),
        pack: own.clone(),
        exports: root.join("data/exports"),
        opened: Mutex::default(),
    });
    let (model, model_origin) = listener().await;
    let environment = Environment::Portable {
        fixture: root.clone(),
        model_origin: Some(model_origin),
        web_origin: None,
    };
    let wb = Workbench::new(root.join("data"), environment, shell).unwrap();
    let scan = async || {
        let scan = wb.scan_selected("en_us".into(), "ko_kr".into(), |_| {});
        json!(scan.await.unwrap())
    };
    let scenario = async {
        wb.save_settings(Settings {
            translate_model: "ollama/fixture".into(),
            review: Some(moru_translate::ReviewDepth::Off),
            ..Settings::default()
        })
        .await
        .unwrap();
        wb.choose_map(false).await.unwrap();
        let found = scan().await;
        // Nobody named the pack: it has what the map asks for.
        assert_eq!(
            found["pack"],
            json!({"name": "Castle.zip", "path": path_text(&own), "from": "instance",
                "bytes": before[&own].len(), "fits": true})
        );
        assert_eq!(
            (&found["offered"], &found["open"]),
            (&Value::Null, &json!(false))
        );
        assert_eq!(found["pending"], 2);
        let ways = &found["ways"];
        assert_eq!(
            ways[2]["makes"],
            json!([{"what": "map", "place": "in_place"}, {"what": "pack", "place": "in_place"},
                {"what": "added", "place": "new"}])
        );
        assert_eq!(ways[1]["makes"], json!([{"what": "added", "place": "new"}]));
        assert_eq!(ways[1]["room"], Value::Null);
        let room = |of: &str| ways[0]["room"][of].as_u64().unwrap();
        assert!(room("needs") > 0 && room("needs") < room("free"));

        let order = Order {
            share: Some(false),
            apply: Some(true),
            scope: Some(Scope {
                way: MapWay::Both,
                ..Scope::default()
            }),
            ..Order::default()
        };
        let id = run(&wb, order).await.id;
        wb.finish_due(now_ms()).await;
        let job = now(&wb, &id);
        assert!(job.in_place && job.applied);
        // One line is the map's, and one its resource pack's.
        let quality = job.quality.unwrap();
        assert_eq!((quality.rows, quality.in_pack), (2, 1));
        let after = json!(job.after);
        assert_eq!(after["place"]["state"], "done", "{after}");
        let added = packs.join("Old Castle 한글패치 리소스팩.zip");
        let made = |what: &str, path: &Path, place: &str, files: usize| {
            let backup = &after["made"].as_array().unwrap().iter();
            let own = backup.clone().find(|made| made["what"] == what).unwrap();
            assert_eq!(own["path"], path_text(dunce::simplified(path)));
            assert_eq!(
                (&own["place"], &own["backup"]["files"]),
                (&json!(place), &json!(files))
            );
        };
        made("map", &map, "in_place", 1);
        made("pack", &own, "in_place", 1);
        made("added", &added, "new", 1);
        assert!(said_in(&map).contains("지도 열기"));
        let has_line = |pack: &Path| {
            let files = Archive::open(pack).unwrap().files().unwrap();
            files
                .iter()
                .any(|(_, _, text)| String::from_utf8_lossy(text).contains("탐험 나침반"))
        };
        assert!(has_line(&own) && has_line(&added));
        let options = fs::read_to_string(game.join("options.txt")).unwrap();
        let on = r#"["vanilla","file/Stones.zip","file/Old Castle 한글패치 리소스팩.zip"]"#;
        assert!(options.contains(on), "{options}");

        // It is still the map it was: its text is what it was made from.
        let again = scan().await;
        assert_eq!(
            (&again["pack"]["path"], &again["pending"]),
            (&found["pack"]["path"], &json!(2))
        );

        // The game goes elsewhere with all others. The job has its map there.
        let (old, new) = (root.join("old"), root.join("new"));
        fs::rename(&old, &new).unwrap();
        wb.follow_packs(new.join("i")).await.unwrap();
        let there = |path: &Path| new.join(path.strip_prefix(&old).unwrap());
        let (game, map) = (there(&game), there(&map));
        let before = before.into_iter().map(|(path, file)| (there(&path), file));
        let before: BTreeMap<_, _> = before.collect();
        let job = now(&wb, &id);
        assert!(job.applied && job.modpack == path_text(&map));
        for made in job.after.unwrap().made {
            assert!(Path::new(&made.path).starts_with(dunce::simplified(&game)));
        }
        // Only the job can put it back.
        let kept = json!(wb.delete_jobs(vec![id.clone()]).await.unwrap());
        assert_eq!(kept["refused"][0]["reason"], "applied", "{kept}");

        let undone = wb.undo_map(id.clone(), IfChanged::Ask).await.unwrap();
        assert_eq!(undone, MapUndo::Undone { kept: 0 });
        assert!(files_below(&game) == before);
        let job = now(&wb, &id);
        let after = json!(job.after);
        assert_eq!(
            (&after["place"]["state"], &after["made"]),
            (&json!("off"), &json!([]))
        );
        assert!(!job.applied);

        // Moru was stopped when all of it was out, before it had noted that.
        wb.take_step(id.clone(), FinishStep::Place, false)
            .await
            .unwrap();
        let originals = Originals::of(&wb.jobs_dir().join(&id));
        originals.undo(IfChanged::Ask).unwrap();
        let undone = wb.undo_map(id.clone(), IfChanged::Ask).await.unwrap();
        assert_eq!(undone, MapUndo::Undone { kept: 0 });
        assert!(files_below(&game) == before);
        assert_eq!(json!(now(&wb, &id).after)["made"], json!([]));

        // It goes in again when the person says so. What somebody changed in it
        // since stays in it when it goes out.
        wb.take_step(id.clone(), FinishStep::Place, false)
            .await
            .unwrap();
        let said = said_in(&map);
        fs::write(map.join(FUNCTION), format!("{said}say Bye\n")).unwrap();
        let asked = wb.undo_map(id.clone(), IfChanged::Ask).await.unwrap();
        let MapUndo::Changed { files } = asked else {
            panic!("{asked:?}")
        };
        assert_eq!((files.len(), &*files[0].path), (1, FUNCTION));
        let undone = wb.undo_map(id.clone(), IfChanged::Keep).await.unwrap();
        assert_eq!(undone, MapUndo::Undone { kept: 1 });
        assert_eq!(said_in(&map), format!("{intro}say Bye\n"));

        // Moru was stopped on the way into the map, and somebody played there
        // before it went on. All of it is in the map then.
        fs::write(map.join(FUNCTION), intro).unwrap();
        wb.take_step(id.clone(), FinishStep::Place, false)
            .await
            .unwrap();
        let receipt = wb.jobs_dir().join(&id).join("applied/receipt.json");
        let mut stopped: Value = serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
        stopped["writing"] = true.into();
        fs::write(&receipt, stopped.to_string()).unwrap();
        let said = format!("{}say Bye\n", said_in(&map));
        fs::write(map.join(FUNCTION), &said).unwrap();
        wb.take_step(id.clone(), FinishStep::Place, false)
            .await
            .unwrap();
        assert_eq!(said_in(&map), said);
        let undone = wb.undo_map(id.clone(), IfChanged::Keep).await.unwrap();
        assert_eq!(undone, MapUndo::Undone { kept: 1 });
        assert_eq!(said_in(&map), format!("{intro}say Bye\n"));

        // Who doesn't wait for the game gets a copy, and the world stays.
        fs::write(map.join(FUNCTION), intro).unwrap();
        let world = files_below(&map);
        let gate = wb.apply_gate().unwrap();
        let job = wb.take_step(id.clone(), FinishStep::Place, false).await;
        assert_eq!(json!(job.unwrap().after)["place"]["state"], "waiting");
        let job = wb.put_beside(id.clone()).await.unwrap();
        drop(gate);
        let after = json!(job.after);
        assert_eq!(after["place"]["state"], "done", "{after}");
        assert_eq!(after["made"][0]["place"], "new", "{after}");
        let copy = PathBuf::from(after["made"][0]["path"].as_str().unwrap());
        assert!(copy != map && said_in(&copy).contains("지도 열기"));
        assert!(!job.in_place && files_below(&map) == world);
    };
    tokio::select! {
        () = serve(model, "200 OK", "application/x-ndjson", reply) => unreachable!(),
        result = tokio::time::timeout(Duration::from_secs(120), scenario) => result.unwrap(),
    }
}

/// A map's pack from elsewhere goes among the game's. The game leaves one of
/// its own version out of its next start when it is marked for another one, and
/// throws out one for another that isn't, whatever version the map is from.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_maps_pack_for_another_version_is_marked_as_one() {
    let (model, model_origin) = listener().await;
    let scenario = async {
        // The map itself is from 1.20.1.
        for (game_version, format, is_marked) in [
            (Some("1.20.1"), 15, false),
            (Some("1.20.1"), 34, true),
            (Some("1.21.1"), 34, false),
            (Some("1.21.1"), 15, true),
            (None, 15, true),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().canonicalize().unwrap();
            let game = root.join("game");
            let map = game.join("saves/Old Castle");
            write_map(&map, "tellraw @a {\"translate\":\"story.compass\"}\n");
            fs::create_dir_all(game.join("resourcepacks")).unwrap();
            if let Some(version) = game_version {
                fs::write(game.with_extension("version"), version).unwrap();
            }
            let options = "version:3465\nresourcePacks:[\"vanilla\"]\nlang:en_us\n";
            fs::write(game.join("options.txt"), options).unwrap();
            let metadata = moru_core::mcmeta::pack_metadata(format, "");
            let files = [
                ("pack.mcmeta", metadata.as_bytes()),
                (
                    "assets/story/lang/en_us.json",
                    br#"{"story.compass":"Trail Compass"}"#.as_slice(),
                ),
            ];
            let files = files.map(|(name, data)| NewMember {
                name,
                data,
                deflate: true,
            });
            let pack = root.join("Castle.zip");
            fs::write(&pack, write_zip(&files).unwrap()).unwrap();
            let shell = Arc::new(MapShell {
                map,
                pack,
                exports: root.join("data/exports"),
                opened: Mutex::default(),
            });
            let environment = Environment::Portable {
                fixture: root.clone(),
                model_origin: Some(model_origin.clone()),
                web_origin: None,
            };
            let wb = Workbench::new(root.join("data"), environment, shell).unwrap();
            wb.save_settings(Settings {
                translate_model: "ollama/fixture".into(),
                review: Some(moru_translate::ReviewDepth::Off),
                ..Settings::default()
            })
            .await
            .unwrap();
            wb.choose_map(false).await.unwrap();
            wb.choose_map_pack(false).await.unwrap();
            wb.scan_selected("en_us".into(), "ko_kr".into(), |_| {})
                .await
                .unwrap();
            let order = Order {
                share: Some(false),
                apply: Some(true),
                scope: Some(Scope {
                    way: MapWay::Overwrite,
                    ..Scope::default()
                }),
                ..Order::default()
            };
            run(&wb, order).await;
            wb.finish_due(now_ms()).await;
            let options = fs::read_to_string(game.join("options.txt")).unwrap();
            assert!(
                options.contains("resourcePacks:[\"vanilla\",\"file/Castle"),
                "{options}"
            );
            let marked = options.contains("incompatibleResourcePacks:[\"file/Castle");
            assert_eq!(marked, is_marked, "{options}");
        }
    };
    tokio::select! {
        () = serve(model, "200 OK", "application/x-ndjson", reply) => unreachable!(),
        result = tokio::time::timeout(Duration::from_secs(60), scenario) => result.unwrap(),
    }
}
