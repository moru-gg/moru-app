use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use moru_core::archive::Archive;
use serde_json::{Value, json};

use super::*;
use crate::fake::game::{JAVA, Shelf, World, open, put, put_json, sha1, world_with};
use crate::fake::zipped;
use crate::loader::LoaderKind;
use crate::nbt::{self, Compound, Tag};
use crate::pack::OFF;
use crate::sites::Site;
use crate::{Course, Kin};

const GAME_VERSION: &str = "1.21.1";

/// A mod that says who it is.
fn jar(id: &str, version: &str) -> Vec<u8> {
    let about = json!({"id": id, "name": format!("The {id}"), "version": version,
        "depends": {"minecraft": GAME_VERSION}});
    zipped(&[("fabric.mod.json", about.to_string().as_bytes())])
}

/// Puts a pack on the shelf: `listed` are files it only has the addresses of,
/// `brought` those it brings along.
fn pack(
    shelf: &mut Shelf,
    version: &str,
    game: &str,
    listed: &[(String, Vec<u8>)],
    brought: &[(&str, &[u8])],
) {
    let mut files = Vec::new();
    for (path, bytes) in listed {
        let id = path.trim_start_matches("mods/").split('-').next().unwrap();
        let at = format!("/data/P-{id}/versions/V/{}", sha1(bytes));
        let file = put(shelf, &at, bytes.clone());
        files.push(json!({
            "path": path, "downloads": [file["url"]], "fileSize": file["size"],
            "hashes": {"sha1": file["sha1"]},
        }));
        let number = path.trim_end_matches(".jar").rsplit('-').next().unwrap();
        known(shelf, id, number, bytes, &[GAME_VERSION]);
    }
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": version, "name": "Pack",
        "files": files, "dependencies": {"minecraft": game},
    });
    put_json(
        shelf,
        &format!("/packs/{version}/modrinth.index.json"),
        &index,
    );
    for (path, bytes) in brought {
        shelf.insert(format!("/packs/{version}/overrides/{path}"), bytes.to_vec());
    }
}

/// Has Modrinth know a file.
fn known(shelf: &mut Shelf, id: &str, number: &str, bytes: &[u8], games: &[&str]) {
    let mut add = |path: &str, change: &dyn Fn(&mut Value)| {
        let text = shelf.get(path).cloned();
        let mut all = text.map_or(Value::Null, |text| serde_json::from_slice(&text).unwrap());
        change(&mut all);
        shelf.insert(path.to_owned(), all.to_string().into_bytes());
    };
    let project = format!("P-{id}");
    add("/modrinth/version_files", &|all| {
        all[sha1(bytes)] = json!({
            "id": format!("V-{number}"), "project_id": project, "version_number": number,
            "version_type": "release", "game_versions": games, "loaders": ["fabric"],
            "date_published": "2026-01-01T00:00:00Z", "files": [],
        });
    });
    add("/modrinth/projects", &|all| {
        let titled = json!({"id": project, "title": format!("The {id}"), "icon_url": null});
        match all.as_array_mut() {
            Some(all) => all.push(titled),
            None => *all = json!([titled]),
        }
    });
}

/// The pack as somebody downloads it by hand.
async fn opened(world: &World, version: &str) -> Pack {
    let folder = format!("/packs/{version}/");
    let members: Vec<(String, Vec<u8>)> = {
        let shelf = world.shelf.lock().unwrap();
        let all = shelf.iter().filter_map(|(path, bytes)| {
            let name = path.strip_prefix(&folder)?;
            Some((name.to_owned(), bytes.clone()))
        });
        all.collect()
    };
    let members: Vec<_> = members
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let path = world.folder.path().join(format!("{version}.mrpack"));
    fs::write(&path, zipped(&members)).unwrap();
    let cancel = CancellationToken::new();
    world.launcher.open_file(&path, &cancel).await.unwrap()
}

struct Played {
    world: World,
    id: String,
    game: PathBuf,
}

/// The clock that files get their times from is a little behind.
async fn a_moment() {
    tokio::time::sleep(Duration::from_millis(20)).await;
}

async fn installed(shelf: Shelf, version: &str) -> Played {
    let world = open(shelf).await;
    let pack = opened(&world, version).await;
    let cancel = CancellationToken::new();
    let instance = world
        .launcher
        .bring("My Pack", &pack, Some("ko_kr"), &|_| {}, &cancel)
        .await
        .unwrap();
    let game = world.launcher.game_folder(&instance);
    a_moment().await;
    Played {
        world,
        id: instance.id,
        game,
    }
}

impl Played {
    fn write(&self, name: &str, bytes: &[u8]) {
        files::write(&self.game.join(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> String {
        let bytes = fs::read(self.game.join(name));
        String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
    }

    fn mods(&self) -> Vec<String> {
        files::all_in(&self.game.join("mods"))
    }

    fn sums(&self) -> BTreeMap<String, String> {
        sums(&self.game)
    }

    async fn preview(&self, pack: &Pack) -> Preview {
        let cancel = CancellationToken::new();
        let launcher = &self.world.launcher;
        let preview = launcher.preview(&self.id, pack, &|_| {}, &cancel);
        preview.await.unwrap()
    }

    async fn change(&self, pack: &Pack, worlds: Worlds) {
        let cancel = CancellationToken::new();
        let change = self
            .world
            .launcher
            .change(&self.id, pack, worlds, &|_| {}, &cancel);
        change.await.unwrap();
    }

    async fn undo(&self, worlds: Worlds) {
        let cancel = CancellationToken::new();
        let undo = self
            .world
            .launcher
            .undo_change(&self.id, worlds, &|_| {}, &cancel);
        undo.await.unwrap();
    }
}

fn sums(folder: &Path) -> BTreeMap<String, String> {
    let sum = |name: String| {
        let sum = crate::pack::sha1_of(&folder.join(&name)).unwrap();
        (name, sum)
    };
    files::all_in(folder).into_iter().map(sum).collect()
}

fn names(all: &[Named]) -> Vec<&str> {
    all.iter().map(|one| one.name.as_str()).collect()
}

/// Two versions of a pack with something of everything.
fn two_versions(shelf: &mut Shelf) {
    let one = |id: &str, version: &str| (format!("mods/{id}-{version}.jar"), jar(id, version));
    let old = [
        one("kept", "1"),
        one("newer", "1.9"),
        one("off", "1"),
        one("deleted", "1"),
        one("ahead", "1.0"),
        one("dropped", "1"),
        one("same", "1"),
    ];
    let new = [
        one("kept", "1"),
        one("newer", "1.10"),
        one("off", "2"),
        one("deleted", "2"),
        one("ahead", "1.1"),
        one("fresh", "1"),
        one("same", "1"),
        one("both", "3"),
    ];
    // The person's own one is known as well.
    known(shelf, "both", "2", &jar("both", "2"), &[GAME_VERSION]);
    pack(
        shelf,
        "1.0",
        GAME_VERSION,
        &old,
        &[
            ("config/plain.toml", b"a = 1\n"),
            ("config/mixed.toml", b"mine = 1\ntheirs = 1\nboth = 1\n"),
            ("config/gone.toml", b"a = 1\n"),
            ("config/script.js", b"old()\n"),
            ("config/quiet.json", b"{\"a\": 1}"),
            ("resourcepacks/Look_v1.zip", b"look 1"),
            (
                "options.txt",
                b"lang:en_us\nresourcePacks:[\"file/Look_v1.zip\"]\n",
            ),
            ("saves/Intro/level.dat", b"intro"),
        ],
    );
    pack(
        shelf,
        "2.0",
        GAME_VERSION,
        &new,
        &[
            ("config/plain.toml", b"a = 2\n"),
            ("config/mixed.toml", b"mine = 1\ntheirs = 2\nboth = 2\n"),
            ("config/script.js", b"new()\n"),
            ("config/quiet.json", b"{\"a\": 2}"),
            ("config/made.toml", b"speed = 9\n"),
            ("resourcepacks/Look_v2.zip", b"look 2"),
            (
                "options.txt",
                b"lang:en_us\nresourcePacks:[\"file/Look_v2.zip\"]\nkey_key.map:key.keyboard.m\n",
            ),
            ("saves/Intro/level.dat", b"intro 2"),
        ],
    );
}

#[tokio::test]
async fn a_new_pack_is_there_when_all_of_it_is() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let launcher = &played.world.launcher;
    assert_eq!(played.mods().len(), 7);
    assert_eq!(
        played.read("options.txt"),
        "lang:ko_kr\nresourcePacks:[\"file/Look_v1.zip\"]\n"
    );
    let instance = launcher.instance(&played.id).await.unwrap();
    let source = instance.source.unwrap();
    assert_eq!(
        (source.site, source.version_name.as_str()),
        (Site::File, "1.0")
    );
    assert_eq!(launcher.coming(&played.id).await.unwrap(), None);
    // Nothing is left of how it came, and there is no way back to before.
    let home = launcher.home(&played.id).unwrap();
    assert!(!home.join(swap::NEXT).exists());
    assert_eq!(launcher.last_change(&played.id).await.unwrap(), None);

    // Its files are kept for as long as it needs them.
    launcher.free_up().await.unwrap();
    let base = Base::read(&home).unwrap();
    assert!(
        base.needs()
            .all(|sha1| launcher.store().file(sha1).is_file())
    );
}

#[tokio::test]
async fn whatever_the_person_did_stays_his_and_undoing_brings_every_byte_back() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    // Two of his own, one of which the next version has as well, and one of
    // the pack's that he brought to a newer version than the pack will.
    played.write("mods/mine.jar", &jar("mine", "5"));
    played.write("mods/both-2.jar", &jar("both", "2"));
    fs::remove_file(played.game.join("mods/ahead-1.0.jar")).unwrap();
    played.write("mods/ahead-1.2.jar", &jar("ahead", "1.2"));
    let off = |name: &str| {
        let from = played.game.join(name);
        fs::rename(&from, played.game.join(format!("{name}{OFF}"))).unwrap();
    };
    off("mods/off-1.jar");
    off("mods/same-1.jar");
    fs::remove_file(played.game.join("mods/deleted-1.jar")).unwrap();
    played.write(
        "config/mixed.toml",
        b"#hm\nmine = 7\ntheirs = 1\nboth = 7\nextra = 1\n",
    );
    played.write("config/script.js", b"mine()\n");
    // Written anew by its mod, and says the same.
    played.write("config/quiet.json", b"{\n  \"b\": 3,\n  \"a\": 1.0\n}");
    played.write("config/made.toml", b"speed = 1\nsize = 2\n");
    played.write(
        "options.txt",
        b"lang:ko_kr\nkey_key.jump:key.keyboard.j\nresourcePacks:[\"file/Look_v1.zip\",\"file/Mine.zip\"]\n",
    );
    played.write("saves/Intro/level.dat", b"played");
    played.write("saves/World/level.dat", b"world");
    played.write("journeymap/data/a.png", b"a map");
    let before = played.sums();

    let pack = opened(&played.world, "2.0").await;
    let preview = played.preview(&pack).await;
    assert_eq!(names(&preview.adds), ["The fresh"]);
    assert_eq!(names(&preview.drops), ["The dropped"]);
    let updates: Vec<_> = preview
        .updates
        .iter()
        .map(|one| (one.name.as_str(), one.from.as_str(), one.to.as_str()))
        .collect();
    assert_eq!(
        updates,
        [("The newer", "1.9", "1.10"), ("The off", "1", "2")]
    );
    let mine: Vec<_> = preview
        .mine
        .iter()
        .map(|one| (one.name.as_str(), one.version.as_str(), &one.fate))
        .collect();
    let newer = Fate::Newer {
        than: "1.1".to_owned(),
    };
    assert_eq!(
        mine,
        [
            ("The ahead", "1.2", &newer),
            ("The both", "2", &Fate::InThePack),
            ("The mine", "5", &Fate::Stays),
        ]
    );
    assert_eq!(names(&preview.off), ["The deleted", "The off", "The same"]);
    assert_eq!(preview.files, 6);
    let worlds: Vec<_> = preview
        .worlds
        .iter()
        .map(|world| world.name.as_str())
        .collect();
    assert_eq!(worlds, ["Intro", "World"]);
    assert_eq!(played.sums(), before, "looking changes nothing");

    played.change(&pack, Worlds::AsTheyAre).await;
    assert_eq!(
        played.mods(),
        [
            "ahead-1.2.jar",
            "both-3.jar",
            "fresh-1.jar",
            "kept-1.jar",
            "mine.jar",
            "newer-1.10.jar",
            "off-2.jar.disabled",
            "same-1.jar.disabled",
        ]
    );
    let values = |name: &str| played.read(name).parse::<toml::Table>().unwrap();
    assert_eq!(values("config/plain.toml"), "a = 2".parse().unwrap());
    let mixed = "mine = 7\ntheirs = 2\nboth = 7\nextra = 1".parse().unwrap();
    assert_eq!(values("config/mixed.toml"), mixed);
    assert!(!played.game.join("config/gone.toml").exists());
    assert_eq!(played.read("config/script.js"), "new()\n");
    assert_eq!(played.read("config/script.js.mine"), "mine()\n");
    let quiet: serde_json::Value = serde_json::from_str(&played.read("config/quiet.json")).unwrap();
    assert_eq!(quiet, json!({"b": 3, "a": 2}));
    assert_eq!(
        values("config/made.toml"),
        "speed = 9\nsize = 2".parse().unwrap()
    );
    assert_eq!(
        played.read("options.txt"),
        "lang:ko_kr\nkey_key.jump:key.keyboard.j\n\
         resourcePacks:[\"file/Look_v2.zip\",\"file/Mine.zip\"]\nkey_key.map:key.keyboard.m\n"
    );
    assert_eq!(played.read("resourcepacks/Look_v2.zip"), "look 2");
    assert!(!played.game.join("resourcepacks/Look_v1.zip").exists());
    assert_eq!(played.read("saves/Intro/level.dat"), "played");
    assert_eq!(played.read("journeymap/data/a.png"), "a map");
    let settings: Vec<_> = preview
        .settings
        .iter()
        .map(|one| (one.path.as_str(), one.kept, one.beside.is_some()))
        .collect();
    assert_eq!(
        settings,
        [
            ("config/made.toml", 0, true),
            ("config/mixed.toml", 2, false),
            ("config/script.js", 0, true),
        ]
    );

    // The game ran with the new version and wrote where it wanted.
    played.write("config/plain.toml", b"a = 2\nmore = 1\n");
    played.write("config/new-mod.toml", b"b = 1\n");
    played.write("options.txt", b"lang:en_us\n");
    played.undo(Worlds::AsTheyAre).await;
    let after = played.sums();
    for (name, sum) in &before {
        assert_eq!(after.get(name), Some(sum), "{name}");
    }
    let since: Vec<_> = after
        .keys()
        .filter(|name| !before.contains_key(*name))
        .collect();
    assert!(
        since
            .iter()
            .all(|name| name.starts_with("backups/") || *name == "config/new-mod.toml"),
        "{since:?}"
    );
    let launcher = &played.world.launcher;
    let source = launcher.instance(&played.id).await.unwrap().source;
    assert_eq!(source.unwrap().version_name, "1.0");
}

#[tokio::test]
async fn nothing_comes_twice_when_it_goes_up_and_down_again() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let first = played.sums();
    let (old, new) = (
        opened(&played.world, "1.0").await,
        opened(&played.world, "2.0").await,
    );
    let launcher = &played.world.launcher;
    for _ in 0..2 {
        played.change(&new, Worlds::AsTheyAre).await;
        let change = launcher.last_change(&played.id).await.unwrap().unwrap();
        assert_eq!(change.to.unwrap().version_name, "2.0");
        played.change(&old, Worlds::AsTheyAre).await;
        let mut now = played.sums();
        now.retain(|name, _| !name.starts_with("backups/"));
        // What the pack once added to the keys stays; they are the person's.
        now.remove("options.txt");
        let mut first = first.clone();
        first.remove("options.txt");
        assert_eq!(now, first);
    }
}

#[tokio::test]
async fn becoming_what_it_is_leaves_the_way_back() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let before = played.sums();
    let pack = opened(&played.world, "2.0").await;
    played.change(&pack, Worlds::AsTheyAre).await;
    played.change(&pack, Worlds::AsTheyAre).await;
    let launcher = &played.world.launcher;
    assert_eq!(launcher.coming(&played.id).await.unwrap(), None);
    played.undo(Worlds::AsTheyAre).await;
    let mut after = played.sums();
    after.retain(|name, _| !name.starts_with("backups/"));
    assert_eq!(after, before);
}

#[tokio::test]
async fn an_installation_is_remembered_before_anything_of_it_is_here() {
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "own name",
        "files": [], "dependencies": {"minecraft": GAME_VERSION},
    });
    let archive = zipped(&[
        ("modrinth.index.json", index.to_string().as_bytes()),
        ("overrides/config/a.toml", b"a = 1"),
    ]);
    let shelf = world_with(JAVA, |shelf, _| {
        let file = put(shelf, "/pack.mrpack", archive.clone());
        let release = json!({
            "id": "V", "project_id": "PROJ", "version_number": "2.0", "version_type": "release",
            "game_versions": ["1.20.1", GAME_VERSION], "loaders": [], "downloads": 7,
            "date_published": "2026-12-01T10:00:00Z", "dependencies": [],
            "files": [{"url": file["url"], "filename": "pack.mrpack", "primary": true,
                "size": file["size"], "hashes": {"sha1": file["sha1"]}}],
        });
        put_json(shelf, "/modrinth/project/PROJ/version", &json!([release]));
        put_json(shelf, "/modrinth/version/V", &release);
        let project = json!({
            "id": "PROJ", "slug": "pack", "project_type": "modpack", "title": "The Pack",
            "description": "", "downloads": 1, "game_versions": [GAME_VERSION], "loaders": [],
            "icon_url": null, "updated": "2026-12-20T00:00:00Z",
        });
        put_json(shelf, "/modrinth/project/PROJ", &project);
    });
    let world = open(shelf).await;
    let (launcher, cancel) = (&world.launcher, CancellationToken::new());
    let releases = launcher.releases(Site::Modrinth, "PROJ", &cancel).await;
    let release = &releases.unwrap()[0];
    let begun = launcher.begin_release("The Pack", release, Some("ko_kr"), None);
    let id = begun.await.unwrap().id;
    let coming = launcher.coming(&id).await.unwrap().unwrap();
    assert_eq!((&*coming.to.version_name, coming.is_new), ("2.0", true));
    assert_eq!(coming.version.game, GAME_VERSION);
    // The site has trouble, and moru is closed and opened again.
    let archive = world.shelf.lock().unwrap().remove("/pack.mrpack").unwrap();
    assert!(launcher.go_on(&id, &|_| {}, &cancel).await.is_err());
    world
        .shelf
        .lock()
        .unwrap()
        .insert("/pack.mrpack".to_owned(), archive);
    let again = world.again();
    assert!(again.coming(&id).await.unwrap().unwrap().is_new);
    let stages = std::sync::Mutex::new(Vec::new());
    let tell = |stage| stages.lock().unwrap().push(stage);
    again.go_on(&id, &tell, &cancel).await.unwrap();
    assert!(stages.lock().unwrap().contains(&Stage::Opening));
    assert_eq!(again.coming(&id).await.unwrap(), None);
    let instance = again.instance(&id).await.unwrap();
    assert_eq!(
        instance.source.as_ref().unwrap().version.as_deref(),
        Some("V")
    );
    let setting = again.game_folder(&instance).join("config/a.toml");
    assert_eq!(files::read(&setting).unwrap(), b"a = 1");

    // One that somebody makes himself.
    let own = Instance::new("Mine", &Version::vanilla(GAME_VERSION)).unwrap();
    again.begin_made(&own).await.unwrap();
    assert_eq!(
        again.coming(&own.id).await.unwrap().unwrap().to.name,
        "Mine"
    );
    again.go_on(&own.id, &|_| {}, &cancel).await.unwrap();
    assert_eq!(again.coming(&own.id).await.unwrap(), None);
}

/// Bytes that do not repeat, and enough of them to go on in the middle.
fn noise(mut state: u32) -> Vec<u8> {
    let next = |_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    };
    (0..900_000).map(next).collect()
}

#[tokio::test]
async fn a_new_pack_goes_on_wherever_it_was_cut_off() {
    let java = format!("{JAVA}# {}", "a large program ".repeat(60_000));
    let listed = [
        ("mods/one-1.jar".to_owned(), noise(1)),
        ("mods/two-1.jar".to_owned(), noise(2)),
        ("mods/small-1.jar".to_owned(), jar("small", "1")),
    ];
    let shelf = world_with(&java, |shelf, game| {
        game["downloads"]["client"] = put(shelf, "/client", noise(3));
        let brought: [(&str, &[u8]); 1] = [("config/a.toml", b"a = 1")];
        pack(shelf, "1.0", GAME_VERSION, &listed, &brought);
    });
    let world = open(shelf).await;
    let pack = opened(&world, "1.0").await;
    let begun = world.launcher.begin_new("Cut Off", &pack, None).await;
    let (id, cancel) = (begun.unwrap().id, CancellationToken::new());
    let mut left = Vec::new();
    let launcher = loop {
        let launcher = world.again();
        world.line.lock().unwrap().holds = Some(700_000);
        let went = launcher.go_on(&id, &|_| {}, &cancel).await;
        if went.is_ok() {
            break launcher;
        }
        assert_eq!(went.unwrap_err().code(), "offline");
        // Whoever opens moru now is told how much is left, network or not.
        let still = world.again().so_far(&id, &cancel).await.unwrap();
        let still = still.map(|far| far.left());
        let last = left.last().copied().flatten();
        assert!(last.is_none_or(|last| still.unwrap() < last), "{left:?}");
        left.push(still);
    };
    assert!(left.iter().flatten().count() >= 3, "{left:?}");
    assert_eq!(launcher.coming(&id).await.unwrap(), None);
    let game = launcher.game_folder(&launcher.instance(&id).await.unwrap());
    for (name, bytes) in &listed {
        assert!(fs::read(game.join(name)).unwrap() == *bytes, "{name}");
    }
    // Of nothing did a byte come twice.
    let (sent, shelf) = (world.line.lock().unwrap(), world.shelf.lock().unwrap());
    for (path, sent) in sent.sent.iter().filter(|(_, sent)| **sent > 100_000) {
        assert_eq!(*sent, shelf[path].len(), "{path}");
    }
}

/// A version of a pack at Modrinth. Its own file is too large to be got only
/// to look what is in it.
fn published(world: &World, listed: &[(String, Vec<u8>)], forge: Option<&str>) -> Release {
    let origin = &world.site.origin;
    let mut shelf = world.shelf.lock().unwrap();
    let files = listed.iter().map(|(path, bytes)| {
        let at = format!("/data/{}", sha1(bytes));
        shelf.insert(at.clone(), bytes.clone());
        json!({"path": path, "downloads": [format!("{origin}{at}")], "fileSize": bytes.len(),
            "hashes": {"sha1": sha1(bytes)}})
    });
    let mut index = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "Pack",
        "files": files.collect::<Vec<_>>(), "dependencies": {"minecraft": GAME_VERSION}});
    if let Some(forge) = forge {
        index["dependencies"]["forge"] = json!(forge);
    }
    let archive = zipped(&[
        (
            "overrides/music.ogg",
            &[noise(7), noise(8), noise(9)].concat(),
        ),
        ("overrides/mods/own-1.jar", &jar("own", "1")),
        ("modrinth.index.json", index.to_string().as_bytes()),
    ]);
    let release = json!({
        "id": "V", "project_id": "PROJ", "version_number": "1", "version_type": "release",
        "game_versions": [GAME_VERSION], "loaders": [], "date_published": "2026-12-01T10:00:00Z",
        "files": [{"url": format!("{origin}/pack.mrpack"), "filename": "pack.mrpack",
            "size": archive.len(), "hashes": {"sha1": sha1(&archive)}}],
    });
    let project = json!({
        "id": "PROJ", "slug": "pack", "project_type": "modpack", "title": "The Pack",
        "description": "", "downloads": 1, "game_versions": [GAME_VERSION], "loaders": [],
        "icon_url": null, "updated": "2026-12-20T00:00:00Z",
    });
    let file = crate::catalog::File {
        name: "pack.mrpack".to_owned(),
        url: Some(format!("{origin}/pack.mrpack")),
        sha1: sha1(&archive),
        sha512: None,
        other: None,
        size: archive.len() as u64,
    };
    shelf.insert("/pack.mrpack".to_owned(), archive);
    put_json(&mut shelf, "/modrinth/version/V", &release);
    put_json(&mut shelf, "/modrinth/project/PROJ", &project);
    Release {
        item: Item {
            site: Site::Modrinth,
            project: "PROJ".to_owned(),
            version: Some("V".to_owned()),
        },
        name: "1".to_owned(),
        games: vec![GAME_VERSION.to_owned()],
        loaders: Vec::new(),
        loader_version: None,
        channel: crate::Channel::Release,
        published: 0,
        downloads: 0,
        bytes: file.size,
        file: Some(file),
        needs: Vec::new(),
    }
}

#[tokio::test]
async fn one_number_counts_all_of_it_from_the_first_byte_to_the_last() {
    let listed = [
        ("mods/one-1.jar".to_owned(), noise(1)),
        ("mods/small-1.jar".to_owned(), jar("small", "1")),
        ("resourcepacks/look.zip".to_owned(), noise(2)),
    ];
    // Somebody looked at the pack first, or installs it right away.
    for is_looked_at in [true, false] {
        let world = open(world_with(JAVA, |shelf, game| {
            game["downloads"]["client"] = put(shelf, "/client", noise(3));
        }))
        .await;
        let release = published(&world, &listed, None);
        let (launcher, cancel) = (world.again(), CancellationToken::new());
        let languages = ["ko_kr".to_owned()];
        let inside = launcher.look_into(&release.item, &cancel).await.unwrap();
        let version = inside.version.clone().unwrap();
        let besides = launcher.besides(&version, &languages, &cancel);
        let lots = inside.lots + besides.await.unwrap().lots;
        assert_eq!((lots.mods.count, inside.mods), (3, 3));
        let known = is_looked_at.then_some(lots);
        let begun = launcher.begin_release("Pack", &release, Some("ko_kr"), known);
        let id = begun.await.unwrap().id;

        let mut had = 0;
        loop {
            let launcher = world.again();
            let so_far = launcher.so_far(&id, &cancel).await.unwrap();
            if let Some(far) = &so_far {
                assert_eq!(far.of, lots);
                // Only what is too small to be kept by halves comes again.
                assert!(far.have.bytes() + 1000 >= had, "{far:?}");
            }
            // It may break off before anybody could find out how much it is.
            assert!(so_far.is_some() || !is_looked_at);
            world.line.lock().unwrap().holds = Some(1_100_000);
            let told = Mutex::new(Vec::new());
            let tell = |stage| {
                if let Stage::Getting(getting) = stage {
                    told.lock().unwrap().push(getting);
                }
            };
            let went = launcher.go_on(&id, &tell, &cancel).await;
            let told = told.into_inner().unwrap();
            let known: Vec<_> = told.iter().filter(|told| !told.is_open).collect();
            if is_looked_at {
                assert_eq!(known.len(), told.len());
            }
            assert!(known.iter().all(|told| told.of == lots), "{known:?}");
            assert!(told.is_sorted_by_key(|told| told.have.bytes()));
            if let (Some(far), Some(first)) = (&so_far, known.first()) {
                assert_eq!(first.have, far.have);
            }
            let last = told.last().map_or(0, |told| told.have.bytes());
            assert!(last > had, "nothing has come since {had}");
            had = last;
            if went.is_ok() {
                break;
            }
            assert_eq!(went.unwrap_err().code(), "offline");
        }
        assert_eq!(had, lots.bytes());
        assert_eq!(world.again().coming(&id).await.unwrap(), None);
    }
}

/// Forge's site has been seen to think for 40 seconds before it sent a byte.
/// Here it does so for one, and nobody else is waited for so long.
#[tokio::test]
async fn a_loader_whose_site_thinks_for_long_is_asked_for_once() {
    let folder = "/forge/net/minecraftforge/forge";
    let installer = format!("{folder}/1.21.1-52.0.1/forge-1.21.1-52.0.1-installer.jar");
    let own = json!({"name": "net.minecraftforge:forge:1.21.1-52.0.1",
        "url": "http://files.minecraftforge.net/maven/"});
    let profile = json!({
        "install": {"path": own["name"], "filePath": "forge.jar", "minecraft": GAME_VERSION},
        "versionInfo": {"id": "1.21.1-forge", "mainClass": "Launch", "libraries": [own],
            "minecraftArguments": "--username ${auth_player_name}"},
    });
    let bytes = zipped(&[
        ("install_profile.json", profile.to_string().as_bytes()),
        ("forge.jar", b"forge itself"),
    ]);
    let shelf = world_with(JAVA, |shelf, _| {
        let list = "<versions><version>1.21.1-52.0.1</version></versions>";
        shelf.insert(format!("{folder}/maven-metadata.xml"), list.into());
        shelf.insert(format!("{installer}.sha1"), sha1(&bytes).into_bytes());
        shelf.insert(installer.clone(), bytes);
    });
    let world = open(shelf).await;
    let long = Duration::from_secs(1);
    world.line.lock().unwrap().thinks = Some((installer.clone(), long));
    let listed = [("mods/one-1.jar".to_owned(), jar("one", "1"))];
    let release = published(&world, &listed, Some("52.0.1"));
    let mut launcher = world.again();
    let inner = Arc::get_mut(&mut launcher.0).unwrap();
    inner.downloads.hurry(long / 4, long * 60);
    let begun = launcher.begin_release("Pack", &release, None, None);
    let id = begun.await.unwrap().id;
    let asked = || {
        let asked = world.site.asked();
        asked.iter().filter(|asked| asked.path == installer).count()
    };

    // The person sees whom it waits for, stops it, and need not wait for that.
    let course = Mutex::new(Course::default());
    let tell = |stage| course.lock().unwrap().hear(stage, Instant::now());
    let cancel = CancellationToken::new();
    let stop = async {
        while asked() == 0 {
            a_moment().await;
        }
        let course = course.lock().unwrap();
        assert!(!course.is_opening());
        assert_eq!(course.listing().unwrap().0, LoaderKind::Forge);
        cancel.cancel();
        Instant::now()
    };
    let went = futures_util::future::join(launcher.go_on(&id, &tell, &cancel), stop);
    let (went, stopped) = went.await;
    assert!(matches!(went, Err(Error::Cancelled)));
    assert!(stopped.elapsed() < long / 2);

    // It goes on, and nobody hangs up and asks again.
    let cancel = CancellationToken::new();
    launcher.go_on(&id, &tell, &cancel).await.unwrap();
    assert_eq!(asked(), 2);
    assert_eq!(launcher.coming(&id).await.unwrap(), None);
    let instance = launcher.instance(&id).await.unwrap();
    assert_eq!(instance.loader.as_ref().unwrap().version, "52.0.1");
    let there = launcher.game_folder(&instance).join("mods/one-1.jar");
    assert!(there.is_file() && launcher.is_installed(&instance.version()).await);
}

#[tokio::test]
async fn all_else_comes_while_the_person_gets_what_nobody_gives_us() {
    let closed = noise(2);
    let shelf = world_with(JAVA, |shelf, _| {
        let listed = [
            ("mods/open-1.jar".to_owned(), noise(1)),
            ("mods/closed-1.jar".to_owned(), closed.clone()),
        ];
        pack(shelf, "1.0", GAME_VERSION, &listed, &[]);
    });
    let world = open(shelf).await;
    let mut listed = opened(&world, "1.0").await;
    // One without an address.
    let piece = listed.pieces.get_mut("mods/closed-1.jar").unwrap();
    piece.urls.clear();
    piece.page = Some("https://www.curseforge.com/p/1/download/2".to_owned());
    let (launcher, cancel) = (&world.launcher, CancellationToken::new());
    let begun = launcher.begin_new("Pack", &listed, None);
    let id = begun.await.unwrap().id;

    let told = Mutex::new(Vec::new());
    let tell = |stage| told.lock().unwrap().push(stage);
    let last = || {
        let told = told.lock().unwrap();
        let mut getting = told.iter().rev().filter_map(|stage| match stage {
            Stage::Getting(getting) => Some((**getting).clone()),
            _ => None,
        });
        getting.next()
    };
    let give = async {
        while last().is_none_or(|getting| getting.left() != closed.len() as u64) {
            a_moment().await;
        }
        let missing = || {
            let told = told.lock().unwrap();
            told.iter().find_map(|stage| match stage {
                Stage::ByHand(files) => Some(files.iter().map(|one| one.file.clone()).collect()),
                _ => None,
            })
        };
        let wanted = loop {
            match missing() {
                Some(wanted) => break wanted,
                None => a_moment().await,
            }
        };
        let (other, own) = ("1.0.mrpack", "closed-1 (1).jar");
        let [other, own] = [other, own].map(|name| world.folder.path().join(name));
        files::write(&own, &closed).unwrap();
        let taken = launcher.take_by_hand(wanted, vec![other, own]).await;
        assert_eq!(taken.unwrap(), 1);
    };
    let went = futures_util::future::join(launcher.go_on(&id, &tell, &cancel), give);
    let went = tokio::time::timeout(Duration::from_secs(30), went).await;
    went.unwrap().0.unwrap();
    let getting = last().unwrap();
    assert_eq!((getting.have, getting.have.mods.count), (getting.of, 2));
    let instance = launcher.instance(&id).await.unwrap();
    let there = launcher.game_folder(&instance).join("mods/closed-1.jar");
    assert_eq!(files::read(&there).unwrap(), closed);
}

#[tokio::test]
async fn what_came_later_and_does_not_go_with_the_old_version_is_off() {
    let shelf = world_with(JAVA, |shelf, _| {
        two_versions(shelf);
        let kept = [("mods/kept-1.jar".to_owned(), jar("kept", "1"))];
        pack(shelf, "3.0", "1.21.2", &kept, &[]);
    });
    let played = installed(shelf, "1.0").await;
    played.write("mods/mine.jar", &jar("mine", "1"));
    let pack = opened(&played.world, "3.0").await;
    played.change(&pack, Worlds::AsTheyAre).await;
    let of = |id: &str, game: &str| {
        let about = json!({"id": id, "name": id, "version": "9", "depends": {"minecraft": game}});
        zipped(&[("fabric.mod.json", about.to_string().as_bytes())])
    };
    // One for the new version, one for both, and one the old pack has.
    played.write("mods/next.jar", &of("next", "1.21.2"));
    played.write("mods/any.jar", &of("any", ">=1.21"));
    played.write("mods/dropped-9.jar", &of("dropped", ">=1.21"));
    let before = played.mods();
    let cancel = CancellationToken::new();
    let launcher = &played.world.launcher;
    let undo = || launcher.undo_change(&played.id, Worlds::AsTheyAre, &|_| {}, &cancel);
    assert_eq!(names(&undo().await.unwrap()), ["dropped", "next"]);
    let mods = played.mods();
    for name in [
        "any.jar",
        "dropped-1.jar",
        "dropped-9.jar.disabled",
        "next.jar.disabled",
    ] {
        assert!(mods.iter().any(|there| there == name), "{name}");
    }
    assert!(
        mods.iter()
            .any(|name| !name.ends_with(OFF) && name.starts_with("mine"))
    );

    // Forth again, they are on as they were.
    assert_eq!(undo().await.unwrap(), []);
    assert_eq!(played.mods(), before);
}

#[tokio::test]
async fn a_mod_moru_switched_off_comes_on_again_and_one_he_switched_does_not() {
    let shelf = world_with(JAVA, |shelf, _| {
        two_versions(shelf);
        pack(shelf, "3.0", "1.21.2", &[], &[]);
    });
    let played = installed(shelf, "1.0").await;
    let silent = br#"{"id": "silent", "name": "The silent", "version": "1"}"#;
    played.write("mods/mine.jar", &jar("mine", "1"));
    played.write("mods/both-2.jar", &jar("both", "2"));
    played.write("mods/silent.jar", &zipped(&[("fabric.mod.json", silent)]));
    played.write("mods/switched.jar", &jar("switched", "1"));
    played.write("mods/unwanted.jar.disabled", &jar("unwanted", "1"));
    let mut before = played.mods();
    let first = opened(&played.world, "1.0").await;
    let other_game = opened(&played.world, "3.0").await;
    played.change(&other_game, Worlds::AsTheyAre).await;
    assert!(played.mods().iter().all(|name| name.ends_with(OFF)));

    // What he does himself counts for more than what moru did before.
    let launcher = &played.world.launcher;
    let instance = launcher.instance(&played.id).await.unwrap();
    let cancel = CancellationToken::new();
    let switched = ["mods/switched.jar".to_owned()];
    for on in [true, false] {
        let switch = launcher.switch(&instance, Kind::Mod, &switched, on, &|_| {}, &cancel);
        switch.await.unwrap();
    }
    let preview = played.preview(&first).await;
    let fates: Vec<_> = preview
        .mine
        .iter()
        .map(|one| (one.name.as_str(), &one.fate))
        .collect();
    assert_eq!(
        fates,
        [
            ("The both", &Fate::OnAgain),
            ("The mine", &Fate::OnAgain),
            ("The silent", &Fate::OnAgain),
            ("The switched", &Fate::Stays),
            ("The unwanted", &Fate::Stays),
        ]
    );
    played.change(&first, Worlds::AsTheyAre).await;
    let switched = before.iter_mut().find(|name| *name == "switched.jar");
    switched.unwrap().push_str(OFF);
    assert_eq!(played.mods(), before);

    // One that comes with the pack by now is on as well.
    played.change(&other_game, Worlds::AsTheyAre).await;
    let second = opened(&played.world, "2.0").await;
    played.change(&second, Worlds::AsTheyAre).await;
    let mods = played.mods();
    let both: Vec<_> = mods
        .iter()
        .filter(|name| name.starts_with("both"))
        .collect();
    assert_eq!(both, ["both-3.jar"]);
}

#[tokio::test]
async fn an_older_version_is_made_beside_the_one_there_is() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    played.write("mods/mine.jar", &jar("mine", "1"));
    played.write("saves/World/level.dat", b"old world");
    let new = opened(&played.world, "2.0").await;
    played.change(&new, Worlds::AsTheyAre).await;
    a_moment().await;
    played.write("saves/World/level.dat", b"opened by the new one");
    played.write("saves/Later/level.dat", b"made in the new one");
    let before = played.sums();

    let old = opened(&played.world, "1.0").await;
    let launcher = &played.world.launcher;
    let cancel = CancellationToken::new();
    let beside = launcher.begin_beside(&played.id, "My Pack 1.0", &old, &|_| {}, &cancel);
    let beside = beside.await.unwrap();
    // Until all of it is done there is nothing to play.
    assert!(launcher.coming(&beside.id).await.unwrap().unwrap().is_new);
    launcher.go_on(&beside.id, &|_| {}, &cancel).await.unwrap();
    let beside = launcher.instance(&beside.id).await.unwrap();
    assert_eq!(beside.name, "My Pack 1.0");
    assert_eq!(beside.source.as_ref().unwrap().version_name, "1.0");
    let game = launcher.game_folder(&beside);
    let mods = files::all_in(&game.join("mods"));
    assert!(mods.contains(&"mine.jar".to_owned()) && mods.contains(&"newer-1.9.jar".to_owned()));
    assert!(!mods.contains(&"fresh-1.jar".to_owned()));
    let worlds = files::all_in(&game.join("saves"));
    assert_eq!(worlds, ["Intro/level.dat", "World/level.dat"]);
    assert_eq!(
        fs::read(game.join("saves/World/level.dat")).unwrap(),
        b"old world"
    );
    // It never was the version that it stands beside.
    assert_eq!(launcher.last_change(&beside.id).await.unwrap(), None);
    assert!(!game.join("backups").exists());
    assert_eq!(played.sums(), before);
}

#[tokio::test]
async fn nothing_is_left_of_a_version_beside_that_somebody_stopped() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let old = opened(&played.world, "1.0").await;
    let launcher = &played.world.launcher;
    let home = launcher.home(&played.id).unwrap();
    // Before its first file is copied, or as the last one is.
    for is_late in [false, true] {
        let cancel = CancellationToken::new();
        if !is_late {
            cancel.cancel();
        }
        let told = Mutex::new(Vec::new());
        let tell = |stage| {
            told.lock().unwrap().push(stage);
            cancel.cancel();
        };
        let beside = launcher.begin_beside(&played.id, "Pack 1.0", &old, &tell, &cancel);
        assert!(matches!(beside.await, Err(Error::Cancelled)));
        let told = told.into_inner().unwrap();
        let is_all = |stage: &Stage| matches!(stage, Stage::Placing { done, of } if done == of);
        assert_eq!(told.iter().any(is_all), is_late);
        let packs: Vec<_> = fs::read_dir(home.parent().unwrap()).unwrap().collect();
        assert_eq!(packs.len(), 1, "{packs:?}");
    }
}

#[tokio::test]
async fn a_newer_version_beside_another_launchers_pack_leaves_that_as_it_is() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let app = played.world.folder.path().join("app");
    let theirs = app.join("Instances/Pack");
    files::copy_folder(&played.game, &theirs, &|_| true).unwrap();
    let addon = |name: &String| {
        let sha1 = crate::pack::sha1_of(&theirs.join("mods").join(name)).unwrap();
        json!({"addonID": 1, "installedFile": {"id": 1, "fileName": name,
            "hashes": [{"type": 1, "value": sha1}]}})
    };
    let addons: Vec<_> = played.mods().iter().map(addon).collect();
    let record = json!({"name": "Pack", "gameVersion": GAME_VERSION, "installedAddons": addons});
    let write = |name: &str, bytes: &[u8]| files::write(&theirs.join(name), bytes).unwrap();
    write("minecraftinstance.json", record.to_string().as_bytes());
    write("mods/mine.jar", &jar("mine", "1"));
    write("saves/World/level.dat", b"played there");
    let before = sums(&theirs);

    let launcher = &played.world.launcher;
    let found = launcher
        .look_for_theirs(vec![app], Vec::new())
        .await
        .unwrap();
    let linked = launcher.link(&found.packs[0]).await.unwrap();
    let new = opened(&played.world, "2.0").await;
    let cancel = CancellationToken::new();
    let preview = launcher.preview(&linked.id, &new, &|_| {}, &cancel);
    assert!(names(&preview.await.unwrap().adds).contains(&"The fresh"));
    let beside = launcher.begin_beside(&linked.id, "Pack 2.0", &new, &|_| {}, &cancel);
    let beside = beside.await.unwrap();
    launcher.go_on(&beside.id, &|_| {}, &cancel).await.unwrap();

    let beside = launcher.instance(&beside.id).await.unwrap();
    assert_eq!(beside.place, None);
    let game = launcher.game_folder(&beside);
    let mods = files::all_in(&game.join("mods"));
    assert!(mods.contains(&"mine.jar".to_owned()) && mods.contains(&"newer-1.10.jar".to_owned()));
    assert!(!mods.contains(&"newer-1.9.jar".to_owned()));
    assert!(!game.join("saves/World").exists() && !game.join("minecraftinstance.json").exists());
    assert_eq!(sums(&theirs), before);
}

#[tokio::test]
async fn only_a_pack_that_was_updated_has_a_version_to_go_back_to() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let launcher = &played.world.launcher;
    // As new packs noted it once.
    let source = launcher.instance(&played.id).await.unwrap().source;
    let puts: Vec<_> = files::all_in(&played.game)
        .into_iter()
        .map(|name| (name.clone(), format!("next/{name}")))
        .collect();
    let note =
        json!({"at": 1, "from": source, "to": source, "backups": [], "takes": [], "puts": puts});
    let home = launcher.home(&played.id).unwrap();
    files::write_json(&home.join("before/change.json"), &note).unwrap();
    assert_eq!(launcher.last_change(&played.id).await.unwrap(), None);
    let mods = played.mods();
    let cancel = CancellationToken::new();
    let undo = launcher.undo_change(&played.id, Worlds::AsTheyAre, &|_| {}, &cancel);
    undo.await.unwrap_err();
    assert_eq!(played.mods(), mods);

    let new = opened(&played.world, "2.0").await;
    played.change(&new, Worlds::AsTheyAre).await;
    let last = launcher.last_change(&played.id).await.unwrap().unwrap();
    let versions = [last.from, last.to].map(|source| source.unwrap().version_name);
    assert_eq!(versions, ["1.0", "2.0"]);
    played.undo(Worlds::AsTheyAre).await;
    assert_eq!(played.mods(), mods);
}

#[tokio::test]
async fn only_worlds_that_the_game_was_in_may_break_in_an_older_version() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "2.0").await;
    let level = |at: u64| {
        let at = Tag::Plain(4, at.to_be_bytes().to_vec());
        let data = Compound::default().with("LastPlayed", at);
        nbt::write(&Compound::default().with("Data", Tag::Compound(data)))
    };
    let now = now();
    played.write("saves/Brought/level.dat", &level(now - 3_600_000));
    played.write("saves/Played/level.dat", &level(now));
    let old = opened(&played.world, "1.0").await;
    let worlds = played.preview(&old).await.worlds;
    let folders: Vec<_> = worlds.iter().map(|world| world.folder.as_str()).collect();
    // Nor in the one that came with the pack.
    assert_eq!(folders, ["Played"]);
}

#[tokio::test]
async fn a_file_is_known_as_another_version_of_the_pack() {
    let shelf = world_with(JAVA, |shelf, _| {
        two_versions(shelf);
        let others: Vec<_> = (0..12)
            .map(|count| {
                (
                    format!("mods/m{count}x-1.jar"),
                    jar(&format!("m{count}x"), "1"),
                )
            })
            .collect();
        pack(shelf, "other", GAME_VERSION, &others, &[]);
    });
    let played = installed(shelf, "1.0").await;
    let launcher = &played.world.launcher;
    let instance = launcher.instance(&played.id).await.unwrap();
    let cancel = CancellationToken::new();
    for (version, kin) in [("1.0", Kin::Same), ("2.0", Kin::Version)] {
        let mut pack = opened(&played.world, version).await;
        assert_eq!(
            launcher.kin(&instance, &mut pack, &cancel).await.unwrap(),
            kin
        );
    }
    let mut other = opened(&played.world, "other").await;
    other.source.name = "Something else".to_owned();
    assert_eq!(
        launcher.kin(&instance, &mut other, &cancel).await.unwrap(),
        Kin::Other
    );
}

#[tokio::test]
async fn worlds_go_back_with_the_pack_when_somebody_wants_that() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    played.write("saves/World/level.dat", b"old world");
    let new = opened(&played.world, "2.0").await;
    played.change(&new, Worlds::AsTheyAre).await;
    a_moment().await;
    played.write("saves/World/level.dat", b"opened by the new one");
    played.write("saves/Later/level.dat", b"made in the new one");
    let old = opened(&played.world, "1.0").await;
    let worlds = played.preview(&old).await.worlds;
    let copied: Vec<_> = worlds
        .iter()
        .map(|world| (world.folder.as_str(), world.backed_up.is_some()))
        .collect();
    assert_eq!(copied, [("Later", false), ("World", true)]);
    played.change(&old, Worlds::AsBefore).await;
    assert_eq!(played.read("saves/World/level.dat"), "old world");
    assert_eq!(played.read("saves/Later/level.dat"), "made in the new one");

    played.undo(Worlds::AsTheyAre).await;
    assert_eq!(
        played.read("saves/World/level.dat"),
        "opened by the new one"
    );
    // And only the worlds, by the copies made before the last change.
    played.undo(Worlds::AsBefore).await;
    assert_eq!(played.read("saves/World/level.dat"), "old world");
}

#[tokio::test]
async fn a_world_played_since_is_backed_up_before_the_version_before_has_it() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    played.write("saves/World/level.dat", b"old world");
    let new = opened(&played.world, "2.0").await;
    played.change(&new, Worlds::AsTheyAre).await;
    let copies = || {
        let folder = played.game.join("backups");
        let names = files::all_in(&folder).into_iter();
        let ours = names.filter(|name| {
            let world = crate::worlds::of_backup(&folder.join(name));
            world.as_deref() == Some("World")
        });
        let mut all: Vec<_> = ours
            .map(|name| {
                let mut copy = Archive::open(&folder.join(name)).unwrap();
                let level = copy.read("World/level.dat").unwrap().unwrap();
                String::from_utf8(level).unwrap()
            })
            .collect();
        all.sort();
        all
    };
    assert_eq!(copies(), ["old world"]);
    let launcher = &played.world.launcher;
    let last = launcher.last_change(&played.id).await.unwrap().unwrap();
    let worlds: Vec<_> = last.worlds.iter().map(|(world, _)| world).collect();
    // Nobody has opened the one that came with the pack. Whoever does so from now on may want it back, too.
    assert_eq!(worlds, ["Intro", "World"]);
    a_moment().await;
    played.write("saves/World/level.dat", b"opened by the new one");
    played.undo(Worlds::AsTheyAre).await;
    assert_eq!(copies(), ["old world", "opened by the new one"]);
    assert_eq!(
        played.read("saves/World/level.dat"),
        "opened by the new one"
    );
    // One that nobody has played since isn't copied again.
    played.undo(Worlds::AsTheyAre).await;
    assert_eq!(copies().len(), 2);

    // Whoever stops it stays where he was.
    a_moment().await;
    played.write("saves/World/level.dat", b"much later");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let undo = launcher.undo_change(&played.id, Worlds::AsBefore, &|_| {}, &cancel);
    assert_eq!(undo.await.unwrap_err().code(), "cancelled");
    assert_eq!(copies().len(), 2);
    assert_eq!(played.read("saves/World/level.dat"), "much later");
    let version = launcher.instance(&played.id).await.unwrap().source;
    assert_eq!(version.unwrap().version_name, "2.0");
}

#[tokio::test]
async fn for_another_version_of_the_game_his_mods_are_changed_or_switched_off() {
    let shelf = world_with(JAVA, |shelf, _| {
        two_versions(shelf);
        pack(shelf, "3.0", "1.21.2", &[], &[]);
        known(shelf, "found", "1", &jar("found", "1"), &[GAME_VERSION]);
        known(
            shelf,
            "wide",
            "1",
            &jar("wide", "1"),
            &[GAME_VERSION, "1.21.2"],
        );
        known(shelf, "none", "1", &jar("none", "1"), &[GAME_VERSION]);
        let next = jar("found", "2");
        let mut file = put(shelf, "/found-2.jar", next.clone());
        file["filename"] = json!("found-2.jar");
        file["hashes"] = json!({"sha1": file["sha1"]});
        let release = json!([{
            "id": "V-2", "project_id": "P-found", "version_number": "2", "version_type": "release",
            "game_versions": ["1.21.2"], "loaders": ["fabric"],
            "date_published": "2026-02-01T00:00:00Z", "files": [file],
        }]);
        shelf.insert(
            "/modrinth/project/P-found/version".to_owned(),
            release.to_string().into_bytes(),
        );
        shelf.insert(
            "/modrinth/project/P-none/version".to_owned(),
            b"[]".to_vec(),
        );
    });
    let played = installed(shelf, "1.0").await;
    for id in ["found", "wide", "none", "nobodys"] {
        played.write(&format!("mods/{id}.jar"), &jar(id, "1"));
    }
    let pack = opened(&played.world, "3.0").await;
    let preview = played.preview(&pack).await;
    let fates: Vec<_> = preview
        .mine
        .iter()
        .map(|one| (one.name.as_str(), &one.fate))
        .collect();
    let updated = Fate::Updated { to: "2".to_owned() };
    assert_eq!(
        fates,
        [
            ("The found", &updated),
            ("The nobodys", &Fate::Off),
            ("The none", &Fate::Off),
            ("The wide", &Fate::Stays),
        ]
    );
    played.change(&pack, Worlds::AsTheyAre).await;
    assert_eq!(
        played.mods(),
        [
            "found-2.jar",
            "nobodys.jar.disabled",
            "none.jar.disabled",
            "wide.jar"
        ]
    );
    let instance = played.world.launcher.instance(&played.id).await.unwrap();
    assert_eq!(instance.game, "1.21.2");
}

#[tokio::test]
async fn what_was_stopped_goes_on_and_until_then_nothing_has_changed() {
    let played = installed(world_with(JAVA, |shelf, _| two_versions(shelf)), "1.0").await;
    let before = played.sums();
    let new = opened(&played.world, "2.0").await;
    let launcher = &played.world.launcher;
    // One of the files cannot be had.
    let missing = new.pieces["mods/newer-1.10.jar"].urls[0].clone();
    let path = missing
        .trim_start_matches(&played.world.site.origin)
        .to_owned();
    let file = played.world.shelf.lock().unwrap().remove(&path).unwrap();
    launcher
        .begin_change(&played.id, &new, Worlds::AsTheyAre)
        .await
        .unwrap();
    let cancel = CancellationToken::new();
    let error = launcher.go_on(&played.id, &|_| {}, &cancel).await;
    assert_eq!(error.unwrap_err().code(), "refused");
    assert_eq!(played.sums(), before);
    // Whoever opens moru again finds it still waiting, and the old version
    // ready to be played.
    let coming = launcher.coming(&played.id).await.unwrap().unwrap();
    assert_eq!(
        (coming.to.version_name.as_str(), coming.is_new),
        ("2.0", false)
    );

    let stopped = CancellationToken::new();
    stopped.cancel();
    let error = launcher.go_on(&played.id, &|_| {}, &stopped).await;
    assert_eq!(error.unwrap_err().code(), "cancelled");
    assert_eq!(played.sums(), before);

    played.world.shelf.lock().unwrap().insert(path, file);
    launcher.go_on(&played.id, &|_| {}, &cancel).await.unwrap();
    assert!(played.mods().contains(&"newer-1.10.jar".to_owned()));
    assert_eq!(launcher.coming(&played.id).await.unwrap(), None);

    // Given up, it is as if nobody had asked.
    let old = opened(&played.world, "1.0").await;
    let begun = launcher.begin_change(&played.id, &old, Worlds::AsTheyAre);
    begun.await.unwrap();
    assert!(!launcher.give_up(&played.id).await.unwrap());
    assert_eq!(launcher.coming(&played.id).await.unwrap(), None);
    let instance = launcher.begin_new("Another", &old, None).await.unwrap();
    assert!(launcher.give_up(&instance.id).await.unwrap());
    assert!(launcher.instance(&instance.id).await.is_err());
    // Nobody has made anything in it, so nobody is offered it either.
    assert!(launcher.thrown().await.unwrap().is_empty());
}
