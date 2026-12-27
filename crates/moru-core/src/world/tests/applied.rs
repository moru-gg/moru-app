//! A translation in the world folder itself, and out of it again.

use std::path::PathBuf;

use super::*;
use crate::world::{
    IfChanged, InPlace, MadeKind, MapSource, MapUndo, Originals, add_pack, overwrite,
};

const LOCK: &str = "session.lock";
const UNDONE: MapUndo = MapUndo::Undone { kept: 0 };

type Files = BTreeMap<String, Vec<u8>>;

fn files_below(root: &Path) -> Files {
    super::files_below(root).into_iter().collect()
}

fn job(world: &World) -> PathBuf {
    let job = world.out.join("job");
    std::fs::create_dir_all(&job).unwrap();
    job
}

fn in_place(job: &Path) -> InPlace<'_> {
    InPlace {
        job,
        pack: None,
        added: None,
        now_ms: 1,
    }
}

/// The world as it was before the translation of its job.
fn rows_before(world: &World) -> ScanResult {
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let scanner = scanner.with_map_job(Some(&job(world)));
    scanner.scan(&world.root).unwrap()
}

fn put_in(
    world: &World,
    translation: impl Fn(&str, &str) -> Option<String>,
) -> Result<Copied, String> {
    let files = outputs(&rows_before(world), translation);
    let job = job(world);
    let source = MapSource::from(&world.root);
    overwrite(source, changes(&files, &[]), in_place(&job), &|_| ())
}

fn undo(world: &World, changed: IfChanged) -> MapUndo {
    Originals::of(&job(world)).undo(changed).unwrap()
}

/// What of `now` is other than in `was`.
fn other(was: &Files, now: &Files) -> Vec<String> {
    let paths: BTreeMap<&String, ()> = was
        .keys()
        .chain(now.keys())
        .map(|path| (path, ()))
        .collect();
    let other = paths
        .into_keys()
        .filter(|path| was.get(*path) != now.get(*path));
    other.cloned().collect()
}

#[test]
fn a_translation_goes_into_a_world_and_out_of_it_byte_for_byte() {
    for world in [castle(), vault()] {
        let before = files_below(&world.root);
        let changed = |path: &str| std::fs::metadata(world.root.join(path)).unwrap().modified();
        let terrain = changed(TERRAIN).unwrap();
        let copy = copy_to(&world.root, &world.out, "copy", |_, text| Some(loud(text)));
        let put = put_in(&world, |_, text| Some(loud(text))).unwrap();
        assert_eq!(put.path, world.root.canonicalize().unwrap());
        assert_eq!(
            (put.changed, put.translated, &put.refused),
            (copy.changed, copy.translated, &copy.refused)
        );
        let now = files_below(&world.root);
        assert!(now == files_below(&copy.path), "as in a copy");
        assert_eq!(other(&before, &now).len(), put.changed);

        // Nothing of the way there is left beside the world.
        let beside = std::fs::read_dir(world.root.parent().unwrap()).unwrap();
        for entry in beside {
            let name = entry.unwrap().file_name();
            assert!(!name.to_string_lossy().starts_with(".moru"), "{name:?}");
        }
        let receipt = Originals::of(&job(&world)).receipt().unwrap().unwrap();
        assert_eq!(receipt.path(MadeKind::Map), Some(put.path));
        let (files, _) = receipt.backup(MadeKind::Map).unwrap();
        assert_eq!(files, put.changed);

        assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
        assert!(files_below(&world.root) == before);
        assert_eq!(changed(TERRAIN).unwrap(), terrain, "and as old as it was");
        assert!(!job(&world).join("applied").exists());
        // Once more there is nothing to take out.
        assert_eq!(undo(&world, IfChanged::Lose), UNDONE);
        assert!(files_below(&world.root) == before);
    }
}

#[test]
fn whoever_asks_with_the_job_reads_the_world_without_its_translation() {
    let world = castle();
    let before = rows(&scan(&world.root));
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    let found = rows_before(&world);
    assert_eq!(rows(&found), before);
    assert_ne!(rows(&scan(&world.root)), before);
    let jobs = world.out.canonicalize().unwrap();
    let find = |source| Originals::find(&jobs, &world.root, source);
    assert_eq!(find("en_us"), Some(jobs.join("job")));
    // For a translation from another language what is there is the text.
    assert_eq!(find("ko_kr"), None);

    // A copy has the translation and nothing of an earlier one.
    let files = outputs(&found, |_, text| Some(format!("{text}!")));
    let copy = world.out.join("copy");
    let source = MapSource {
        job: Some(&job(&world)),
        ..(&world.root).into()
    };
    let copy = translate(source, changes(&files, &[]), &copy, &|_| ()).unwrap();
    undo(&world, IfChanged::Ask);
    let direct = copy_to(&world.root, &world.out, "direct", |_, text| {
        Some(format!("{text}!"))
    });
    assert!(files_below(&copy.path) == files_below(&direct.path));
}

#[test]
fn a_later_translation_takes_the_place_of_the_first_one() {
    let world = castle();
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    // It leaves alone what the first one changed.
    let fewer = |path: &str, text: &str| path.contains("signs").then(|| format!("{text}."));
    let put = put_in(&world, fewer).unwrap();
    let direct = {
        let scan = rows_before(&world);
        let copy = world.out.join("direct");
        let source = MapSource {
            job: Some(&job(&world)),
            ..(&world.root).into()
        };
        let files = outputs(&scan, fewer);
        translate(source, changes(&files, &[]), &copy, &|_| ()).unwrap()
    };
    assert_eq!(put.changed, direct.changed);
    assert!(files_below(&world.root) == files_below(&direct.path));
    assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
    assert!(files_below(&world.root) == before);
}

const SCORES: &str = "data/scoreboard.dat";
const PLAYER: &str = "playerdata/7125ba8b-1c86-4508-b92b-b5c042ccfe2b.dat";

/// `bytes` with `new` where it has `old` once.
fn edited(bytes: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let at = bytes.windows(old.len()).position(|window| window == old);
    let (before, rest) = bytes.split_at(at.unwrap());
    [before, new, &rest[old.len()..]].concat()
}

fn gunzipped(path: &Path) -> Vec<u8> {
    let mut nbt = Vec::new();
    let file = std::fs::File::open(path).unwrap();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(file), &mut nbt).unwrap();
    nbt
}

fn score(world: &World, was: u8, now: u8) {
    let scores = gunzipped(&world.root.join(SCORES));
    let of = |score| [b"\x05Score\0\0\0".as_slice(), &[score]].concat();
    let scores = edited(&scores, &of(was), &of(now));
    world.file(SCORES, sample::gzip(&scores));
}

/// Somebody scores in the world and takes a key along, by the name it has
/// there, and a pig finds its way into the nether.
fn play(world: &World, key: &str) {
    score(world, 3, 9);
    let key = format!(
        r#"{{Inventory:[{{Slot:0b,id:"minecraft:tripwire_hook",Count:1b,tag:{{display:{{Name:'{{"text":"{key}","color":"gold"}}'}}}}}}]}}"#
    );
    world.data(PLAYER, &key);
    let region = std::fs::read(world.root.join(NETHER)).unwrap();
    let slots = crate::world::region::slots(&region);
    let mut chunk = Vec::new();
    let nbt = slots[0]
        .record(&region)
        .and_then(|record| record.nbt(&mut chunk));
    let pig = b"\x08Entities\x0a\0\0\0\x01\x08\0\x02id\0\x0dminecraft:pig\0";
    let chunk = edited(nbt.unwrap(), b"\x08Entities\0\0\0\0\0", pig);
    world.file(NETHER, sample::anvil(&[(slots[0].index, 3, chunk)]));
}

/// What is in the files somebody played in.
fn played_in(root: &Path) -> (Vec<u8>, Vec<u8>, String) {
    let region = std::fs::read(root.join(NETHER)).unwrap();
    let [scores, player] = [SCORES, PLAYER].map(|path| gunzipped(&root.join(path)));
    (scores, player, sample::chunk_text(&region, 31))
}

#[test]
fn what_was_played_since_is_told_and_goes_only_when_the_person_says_so() {
    let never_translated = castle();
    play(&never_translated, "Golden Key");
    for changed in [IfChanged::Keep, IfChanged::Lose] {
        let world = castle();
        let before = files_below(&world.root);
        put_in(&world, |_, text| Some(loud(text))).unwrap();
        play(&world, &loud("Golden Key"));
        // The translation has no part in this one.
        let steps = "advancements/mira.json";
        world.file(steps, "{}");
        let now = files_below(&world.root);

        let MapUndo::Changed { files } = undo(&world, IfChanged::Ask) else {
            panic!("nothing was asked");
        };
        let files: Vec<_> = files
            .iter()
            .map(|file| (file.what, file.path.as_str(), file.at_ms > 1))
            .collect();
        let played = [NETHER, SCORES].map(|path| (MadeKind::Map, path, true));
        assert_eq!(files, played);
        assert!(files_below(&world.root) == now, "asking writes nothing");

        let keeps = changed == IfChanged::Keep;
        // Those, and what the player carries.
        let kept = if keeps { 3 } else { 0 };
        assert_eq!(undo(&world, changed), MapUndo::Undone { kept });
        let left = other(&before, &files_below(&world.root));
        let own = played_in(&world.root);
        let expected = played_in(&never_translated.root);
        if keeps {
            assert_eq!(left, [NETHER, steps, SCORES, PLAYER]);
            assert_eq!(own, expected, "in the language the map was in");
        } else {
            assert_eq!(left, [steps, PLAYER]);
            assert_eq!(own.1, expected.1, "a key the map knows");
        }
    }
}

#[test]
fn a_played_world_is_translated_again_from_its_own_language() {
    let never_translated = castle();
    play(&never_translated, "Golden Key");
    let world = castle();
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    play(&world, &loud("Golden Key"));
    let own = rows(&scan(&never_translated.root));
    assert_eq!(rows(&rows_before(&world)), own);

    let again = |_: &str, text: &str| Some(format!("{text}!"));
    put_in(&world, again).unwrap();
    let direct = copy_to(&never_translated.root, &world.out, "direct", again);
    assert_eq!(played_in(&world.root), played_in(&direct.path));
    let played = [NETHER, SCORES, PLAYER];
    let others = other(&files_below(&direct.path), &files_below(&world.root));
    let is_played = |path: &String| played.contains(&path.as_str());
    assert!(others.iter().all(is_played), "{others:?}");
    // Played on after that, it is still known what it says.
    score(&world, 9, 10);
    assert_eq!(rows(&rows_before(&world)), own);

    let MapUndo::Changed { files } = undo(&world, IfChanged::Ask) else {
        panic!("nothing was asked");
    };
    assert_eq!(files.len(), played.len());
    assert_eq!(undo(&world, IfChanged::Lose), UNDONE);
    let mut now = files_below(&world.root);
    assert!(now.remove(PLAYER).is_some());
    assert!(now == before);
}

/// Two texts with one translation, and one that was in that language before.
#[test]
fn a_place_tells_apart_what_is_called_the_same_by_now() {
    let sign = |x: i32, text: &str| {
        format!(
            r#"{{id:"minecraft:sign",x:{x},y:64,z:1,front_text:{{messages:['{{"text":"{text}"}}','""','""','""']}}}}"#
        )
    };
    let chunk = |x: i32, [one, other]: [&str; 2]| {
        let signs = [sign(x, one), sign(x + 1, other)].join(",");
        format!("{{DataVersion:3465,block_entities:[{signs}]}}")
    };
    let world = small(3465, "1.20.1", "", "say hi\n");
    let chunks = [
        chunk(1, ["Door", "To the cellar"]),
        chunk(240, ["문", "To the garden"]),
        chunk(496, ["Gate", "To the tower"]),
    ];
    let slots = [0, 15, 31];
    let chunks: Vec<_> = slots
        .iter()
        .zip(&chunks)
        .map(|(slot, chunk)| (*slot, 2, chunk.as_str()))
        .collect();
    world.region(TERRAIN, &chunks);
    let before = rows(&scan(&world.root));
    let korean = |_: &str, text: &str| match text {
        "Door" | "Gate" => Some("문".to_owned()),
        "문" => None,
        text => Some(loud(text)),
    };
    put_in(&world, korean).unwrap();
    // The game puts the file together anew.
    let region = std::fs::read(world.root.join(TERRAIN)).unwrap();
    world.file(TERRAIN, [region.as_slice(), &[0; 4096]].concat());
    assert_eq!(rows(&rows_before(&world)), before);
}

/// The chunks a region file has no room for go with it, whoever changed it.
#[test]
fn a_region_file_and_its_loose_chunks_go_together() {
    let world = castle();
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(&text.repeat(2)))).unwrap();
    let store = job(&world).join("applied/receipt.json");
    // As it is when a chunk outgrew the file: one is new.
    let loose = "region/c.3.4.mcc";
    world.file(loose, "chunk");
    let mut receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
    let digest = "a77dc4a7f7bd0a25a1bb0c5f07bd20cd0e4ba14e2d7b0f1f5ea3b8e1a4e1a2fd";
    let entry = serde_json::json!({
        "path": loose, "before": null, "after": [digest], "stamp": stamp_of(&world.root.join(loose)),
    });
    receipt["parts"][0]["files"]
        .as_array_mut()
        .unwrap()
        .push(entry);
    std::fs::write(&store, receipt.to_string()).unwrap();
    let region = std::fs::read(world.root.join(TERRAIN)).unwrap();
    world.file(TERRAIN, [region.as_slice(), &[0; 4096]].concat());

    let MapUndo::Changed { files } = undo(&world, IfChanged::Ask) else {
        panic!("nothing was asked");
    };
    assert_eq!(files.len(), 1);
    assert_eq!(undo(&world, IfChanged::Keep), MapUndo::Undone { kept: 2 });
    let mut now = files_below(&world.root);
    assert_eq!(now.remove(loose).as_deref(), Some(b"chunk".as_slice()));
    assert_eq!(other(&before, &now), [TERRAIN]);
}

fn stamp_of(path: &Path) -> serde_json::Value {
    let meta = std::fs::metadata(path).unwrap();
    serde_json::json!({"bytes": meta.len(), "modified": meta.modified().unwrap()})
}

/// What a crash leaves: some files are new, some are not, and the receipt says
/// that it was on the way.
#[test]
fn a_world_moru_was_stopped_in_is_set_right() {
    let world = castle();
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    let after = files_below(&world.root);
    let store = job(&world).join("applied");
    let changed = other(&before, &after);
    let stopped = |world: &World| {
        // Every other file had not moved yet.
        for path in changed.iter().step_by(2) {
            world.file(path, &before[path]);
        }
        let path = store.join("receipt.json");
        let mut receipt: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        receipt["writing"] = true.into();
        std::fs::write(&path, receipt.to_string()).unwrap();
        let waits = world.out.join(".moru-world-stopped");
        std::fs::create_dir_all(waits.join("new")).unwrap();
        let stages = serde_json::json!([waits]);
        std::fs::write(store.join("stages.json"), stages.to_string()).unwrap();
        waits
    };
    let waits = stopped(&world);
    assert_eq!(rows(&rows_before(&world)), rows(&scan_of(&world, &before)));
    assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
    assert!(files_below(&world.root) == before);
    assert!(!waits.exists());

    // Or it goes in again, and all of it is there.
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    stopped(&world);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    assert!(files_below(&world.root) == after);
    assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
    assert!(files_below(&world.root) == before);
}

fn scan_of(world: &World, files: &Files) -> ScanResult {
    let folder = world
        .out
        .join("again")
        .join(world.root.file_name().unwrap());
    for (path, bytes) in files {
        let file = folder.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    scan(&folder)
}

#[cfg(unix)]
#[test]
fn one_file_that_cannot_be_replaced_leaves_all_of_them() {
    use std::os::unix::fs::PermissionsExt;
    let world = castle();
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    let first = files_below(&world.root);
    let store = files_below(&job(&world).join("applied"));
    let folder = world.root.join("datapacks/quest/data/quest/functions");
    let open_to_all = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    open_to_all(0o555);
    let error = put_in(&world, |_, text| Some(format!("{text}!"))).unwrap_err();
    open_to_all(0o755);
    assert!(error.starts_with("world-destination: "), "{error}");
    assert!(error.contains("access denied"), "{error}");
    assert!(
        files_below(&world.root) == first,
        "as the first one left it"
    );
    let now = files_below(&job(&world).join("applied"));
    let kept = |path: &str| path == "receipt.json" || path.starts_with("files/");
    let changed = other(&store, &now).into_iter().find(|path| kept(path));
    assert_eq!(changed, None);

    // And a world nothing was in is as it was, with nothing to undo.
    let world = castle();
    let before = files_below(&world.root);
    let folder = world.root.join("datapacks/quest/data/quest/functions");
    let mode = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let error = put_in(&world, |_, text| Some(loud(text)));
    mode(0o755);
    assert!(error.is_err());
    assert!(files_below(&world.root) == before);
    assert!(!job(&world).join("applied").exists());
}

#[test]
fn a_pack_of_the_game_changes_where_it_is_and_another_comes_beside_it() {
    let lines: &[u8] = br#"{"castle.gate":"The gate is open"}"#;
    let pack = zipped(&[
        ("pack.mcmeta", br#"{"pack":{"pack_format":46}}"#),
        ("assets/castle/lang/en_us.json", lines),
        ("assets/castle/textures/key.png", b"\x89PNG"),
    ]);
    for folder in [false, true] {
        let world = small(4189, "1.21.4", "", "say Welcome\n");
        let before = files_below(&world.root);
        let packs = world.out.join("resourcepacks");
        let own = packs.join(if folder { "Castle" } else { "Castle.zip" });
        std::fs::create_dir_all(&packs).unwrap();
        match folder {
            true => {
                let files = crate::archive::Archive::from_bytes(pack.clone());
                for (name, _, bytes) in files.unwrap().files().unwrap() {
                    let file = own.join(name);
                    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                    std::fs::write(file, bytes).unwrap();
                }
            }
            false => std::fs::write(&own, &pack).unwrap(),
        }
        let packs_before = files_below(&packs);
        let job = job(&world);
        let source = MapSource {
            pack: Some(&own),
            ..(&world.root).into()
        };
        let scanner = Scanner::new("en_us", "ko_kr", &[]).with_map_pack(Some(&own));
        let files = outputs(&scanner.scan(&world.root).unwrap(), |_, text| {
            Some(loud(text))
        });
        let added = packs.join("Castle 한글패치 리소스팩.zip");
        let to = InPlace {
            pack: Some(&own),
            added: Some((&added, b"a pack")),
            ..in_place(&job)
        };
        let put = overwrite(source, changes(&files, &[]), to, &|_| ()).unwrap();
        assert_eq!((put.changed, put.translated), (1, 2));
        assert_eq!(put.pack.as_deref(), Some(&*own));
        // The map itself needs no pack for it.
        assert!(!world.root.join("resources.zip").exists());
        let translated = "assets/castle/lang/ko_kr.json";
        let lines = match folder {
            true => std::fs::read(own.join(translated)).unwrap(),
            false => {
                let files = crate::archive::Archive::open(&own).and_then(|mut zip| zip.files());
                let mut files = files.unwrap().into_iter();
                files.find(|(name, ..)| name == translated).unwrap().2
            }
        };
        assert!(
            String::from_utf8(lines)
                .unwrap()
                .contains("THE GATE IS OPEN")
        );
        assert_eq!(std::fs::read(&added).unwrap(), b"a pack");
        let receipt = Originals::of(&job).receipt().unwrap().unwrap();
        let path = |what| receipt.path(what).unwrap();
        assert_eq!(path(MadeKind::Pack), own.canonicalize().unwrap());
        assert_eq!(path(MadeKind::Added), added.canonicalize().unwrap());

        // Read with the job, the pack is what it was too.
        let scanner = scanner.with_map_job(Some(&job));
        let again = scanner.scan(&world.root).unwrap();
        assert!(
            rows(&again)
                .iter()
                .any(|(_, text)| text == "The gate is open")
        );
        // One that only has the other pack takes the rest out again.
        let only = InPlace {
            added: Some((&added, b"another one")),
            ..in_place(&job)
        };
        add_pack("en_us", only).unwrap();
        assert!(files_below(&world.root) == before);
        let mut packs_now = files_below(&packs);
        let added = packs_now.remove("Castle 한글패치 리소스팩.zip");
        assert_eq!(added.as_deref(), Some(b"another one".as_slice()));
        assert_eq!(packs_now, packs_before);
        assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
        assert_eq!(files_below(&packs), packs_before);
    }
}

/// A map that came with its pack beside it gets one of its own, in a folder
/// there was none of.
#[test]
fn folders_that_were_made_for_it_go_too() {
    let world = small(5023, "26.3", "", "say Welcome\n");
    let lines: &[u8] = br#"{"castle.gate":"The gate is open"}"#;
    world.file(
        "Castle Pack.zip",
        zipped(&[
            (
                "pack.mcmeta",
                br#"{"pack":{"min_format":84,"max_format":110}}"#,
            ),
            ("assets/castle/lang/en_us.json", lines),
        ]),
    );
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    assert!(world.root.join("resourcepacks/resources.zip").is_file());
    assert_eq!(undo(&world, IfChanged::Ask), UNDONE);
    assert!(files_below(&world.root) == before);
    assert!(!world.root.join("resourcepacks").exists());
}

/// A map as it is shared often has no lock, and a zip never changes.
#[test]
fn the_lock_that_keeps_the_game_out_is_gone_with_it() {
    let world = castle();
    std::fs::remove_file(world.root.join(LOCK)).unwrap();
    let before = files_below(&world.root);
    put_in(&world, |_, text| Some(loud(text))).unwrap();
    assert!(!world.root.join(LOCK).exists());
    undo(&world, IfChanged::Ask);
    assert!(files_below(&world.root) == before);

    let zip = shared(&world, "", "Castle.zip");
    let job = job(&world);
    let error = overwrite((&zip).into(), changes(&[], &[]), in_place(&job), &|_| ());
    let error = error.unwrap_err();
    assert!(error.starts_with("world-destination: "), "{error}");
}
