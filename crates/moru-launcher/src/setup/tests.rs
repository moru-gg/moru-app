//! Whole installations of a game of a few bytes.

use std::sync::Mutex;

use serde_json::json;

use super::*;
use crate::Error;
#[cfg(unix)]
use crate::fake::game::Shelf;
use crate::fake::game::{JAVA, World, open, put, put_json, sha1, world_with};
use crate::fake::zipped;
use crate::loader::LoaderKind;
#[cfg(unix)]
use crate::{instance::Instance, loader::MADE};

const HOW: How<'static> = How {
    languages: &[],
    whole: false,
    fresh: KEPT,
    own: None,
};

async fn set_up(world: &World, version: &Version) -> Result<Setup, Error> {
    let cancel = CancellationToken::new();
    world.launcher.setup(version, HOW, &|_| {}, &cancel).await
}

fn asked(world: &World) -> Vec<String> {
    let mut paths: Vec<_> = world
        .site
        .asked()
        .iter()
        .map(|asked| asked.path.clone())
        .collect();
    world.site.asked().clear();
    paths.sort();
    paths
}

#[tokio::test]
async fn a_version_comes_once_and_what_can_wait_waits() {
    let world = open(world_with(JAVA, |_, _| {})).await;
    let version = Version::vanilla("1.21.1");
    let cancel = CancellationToken::new();
    let besides = || world.launcher.besides(&version, &[], &cancel);
    let before = besides().await.unwrap();
    assert_eq!(before.java, 21);
    let of = |count, all: &[&str]| Amount {
        count,
        bytes: all.iter().map(|one| one.len() as u64).sum(),
    };
    let lots = Lots {
        java: of(1, &[JAVA]),
        game: of(3, &["the game", "a library", "a sound"]),
        ..Lots::default()
    };
    assert_eq!(before.lots, lots);
    let lacks = || world.launcher.lacks(&version.game);
    // Its lists are here by now, and nothing that belongs to it.
    assert_eq!(lacks().await.unwrap(), None);
    let setup = set_up(&world, &version).await.unwrap();
    assert_eq!(besides().await.unwrap().lots, Lots::default());
    let store = world.launcher.store();
    let music = store.asset(&sha1(b"music"));
    assert!(!music.exists());
    assert_eq!(lacks().await.unwrap(), Some(of(1, &["music"])));
    // Two files more have come another day.
    let all = of(3, &["music", "words", "a disc"]);
    let told = Mutex::new(Vec::new());
    let tell = |stage| {
        if let Stage::Getting(getting) = stage {
            let now = (getting.have.game, getting.of.game);
            told.lock().unwrap().push(now);
        }
    };
    let complete = world.launcher.complete(&version.game, all, &tell, &cancel);
    complete.await.unwrap();
    assert!(music.is_file());
    assert_eq!(lacks().await.unwrap(), Some(Amount::default()));
    let told = told.into_inner().unwrap();
    assert_eq!(told.first(), Some(&(of(2, &["words", "a disc"]), all)));
    assert_eq!(told.last(), Some(&(all, all)));
    assert_eq!(
        setup.class_path,
        [
            store.libraries().join("a/b/1/b-1.jar"),
            store.version_jar("1.21.1")
        ]
    );
    assert_eq!(setup.java.major, 21);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = setup.java.program.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    asked(&world);
    // Without the network, and without the sites being asked for anything.
    let again = set_up(&world, &version).await.unwrap();
    assert_eq!(asked(&world), [""; 0]);
    assert_eq!(again.class_path, setup.class_path);

    fs::write(&setup.class_path[0], "cut off").unwrap();
    set_up(&world, &version).await.unwrap();
    assert_eq!(asked(&world), ["/libraries/a/b/1/b-1.jar"]);
}

#[tokio::test]
async fn a_file_that_only_looks_right_is_found_when_somebody_doubts_it() {
    let world = open(world_with(JAVA, |_, _| {})).await;
    let version = Version::vanilla("1.21.1");
    let setup = set_up(&world, &version).await.unwrap();
    asked(&world);
    fs::write(&setup.class_path[0], "a_library").unwrap();
    let cancel = CancellationToken::new();
    world
        .launcher
        .repair(&version, &[], &|_| {}, &cancel)
        .await
        .unwrap();
    assert!(asked(&world).contains(&"/libraries/a/b/1/b-1.jar".to_owned()));
    assert_eq!(files::read(&setup.class_path[0]).unwrap(), b"a library");
}

#[tokio::test]
async fn a_loader_goes_over_the_game_and_its_checksums_are_found_beside_it() {
    let shelf = world_with(JAVA, |shelf, _| {
        put(shelf, "/repo/a/b/2/b-2.jar", "a newer library");
        shelf.insert(
            "/repo/a/b/2/b-2.jar.sha1".to_owned(),
            sha1(b"a newer library").into_bytes(),
        );
        // Its own repository no longer has this one.
        put(shelf, "/mirror/c/d/1/d-1.jar", "the loader");
        shelf.insert(
            "/mirror/c/d/1/d-1.jar.sha1".to_owned(),
            sha1(b"the loader").into_bytes(),
        );
        put_json(
            shelf,
            "/fabric/loader/1.21.1/0.20.1/profile/json",
            &json!({
                "id": "fabric-loader-0.20.1-1.21.1", "inheritsFrom": "1.21.1", "mainClass": "Knot",
                "arguments": {"jvm": ["-DFabric= x "], "game": []},
                "libraries": [
                    {"name": "a:b:2", "url": "ORIGIN/repo/"},
                    {"name": "c:d:1", "url": "ORIGIN/repo/"},
                ],
            }),
        );
    });
    let world = open(shelf).await;
    let version = Version {
        game: "1.21.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.20.1".to_owned(),
        }),
    };
    let setup = set_up(&world, &version).await.unwrap();
    let store = world.launcher.store();
    assert_eq!(
        setup.class_path,
        [
            store.libraries().join("a/b/2/b-2.jar"),
            store.libraries().join("c/d/1/d-1.jar"),
            store.version_jar("fabric-loader-0.20.1-1.21.1"),
        ]
    );
    assert_eq!(files::read(&setup.class_path[2]).unwrap(), b"the game");
    asked(&world);
    set_up(&world, &version).await.unwrap();
    assert_eq!(asked(&world), [""; 0]);

    let missing = Version {
        loader: Some(LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "9".to_owned(),
        }),
        ..version
    };
    let error = set_up(&world, &missing).await.unwrap_err();
    assert_eq!(error.code(), "no-version");
}

#[cfg(unix)]
const UNIVERSAL: &str = "net/neoforged/neoforge/21.1.1/neoforge-21.1.1-universal.jar";

#[cfg(unix)]
/// An installer with a program that copies its input to its output, one that
/// only gets Mojang's names, a jar that no version file names, and one that
/// the game has as well, under an address where nobody answers.
fn installer(promised: &str) -> Vec<u8> {
    let program = zipped(&[("META-INF/MANIFEST.MF", b"Main-Class: tool.Main\r\n")]);
    let artifact = |path: &str, bytes: &[u8]| json!({"path": path, "url": "", "sha1": sha1(bytes), "size": bytes.len()});
    let profile = json!({
        "spec": 1, "json": "/version.json", "minecraft": "1.21.1",
        "data": {
            "MOJMAPS": {"client": "[net.minecraft:client:1.21.1:mappings@txt]"},
            "PATCHED": {"client": "[net.neoforged:neoforge:21.1.1:client]"},
            "PATCHED_SHA": {"client": format!("'{promised}'")},
            "BINPATCH": {"client": "/data/client.lzma"},
        },
        "processors": [
            {"sides": ["server"], "jar": "t:gone:1", "classpath": [], "args": []},
            {"jar": "t:tool:1", "classpath": [], "args":
                ["--task", "DOWNLOAD_MOJMAPS", "--version", "1.21.1", "--side", "{SIDE}", "--output", "{MOJMAPS}"]},
            {"jar": "t:tool:1", "classpath": [], "args":
                ["{MINECRAFT_JAR}", "{BINPATCH}", "{MOJMAPS}", "{PATCHED}"],
             "outputs": {"{PATCHED}": "{PATCHED_SHA}"}},
        ],
        "libraries": [
            {"name": "t:tool:1", "downloads": {"artifact": artifact("t/tool/1/tool-1.jar", &program)}},
            {"name": "net.neoforged:neoforge:21.1.1:universal", "downloads": {"artifact": artifact(UNIVERSAL, b"its mods")}},
            {"name": "a:b:1", "downloads": {"artifact": {
                "path": "a/b/1/b-1.jar", "url": "http://127.0.0.1:9/b-1.jar", "sha1": sha1(b"a library"), "size": 9,
            }}},
        ],
    });
    let version = json!({
        "id": "neoforge-21.1.1", "inheritsFrom": "1.21.1", "mainClass": "Neo", "logging": {},
        "arguments": {"game": ["--fml", "1"], "jvm": ["-p", "${library_directory}/x"]},
        "libraries": [],
    });
    zipped(&[
        ("install_profile.json", profile.to_string().as_bytes()),
        ("version.json", version.to_string().as_bytes()),
        ("data/client.lzma", b"+patch"),
        ("maven/t/tool/1/tool-1.jar", &program),
        (&format!("maven/{UNIVERSAL}"), b"its mods"),
    ])
}

#[cfg(unix)]
fn neoforge(java: &str, promised: &str) -> Shelf {
    let installer = installer(promised);
    world_with(java, |shelf, game| {
        game["downloads"]["client_mappings"] = put(shelf, "/names", "+names");
        let path = "/neoforge/releases/net/neoforged/neoforge/21.1.1/neoforge-21.1.1-installer.jar";
        shelf.insert(format!("{path}.sha1"), sha1(&installer).into_bytes());
        shelf.insert(path.to_owned(), installer);
    })
}

#[cfg(unix)]
const NEOFORGE: &str = "21.1.1";

#[cfg(unix)]
fn with_neoforge() -> Version {
    Version {
        game: "1.21.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::NeoForge,
            version: NEOFORGE.to_owned(),
        }),
    }
}

/// Called as `java -cp <jar> tool.Main <in> <patch> <names> <out>`.
#[cfg(unix)]
const PATCHES: &str = "#!/bin/sh\necho run >> \"$0.runs\"\ncat \"$4\" \"$5\" \"$6\" > \"$7\"\n";

#[cfg(unix)]
#[tokio::test]
async fn a_loader_with_steps_is_built_once() {
    let world = open(neoforge(PATCHES, &sha1(b"the game+patch+names"))).await;
    let stages = Mutex::new(Vec::new());
    let tell = |stage| {
        if let Stage::Building { .. } = stage {
            stages.lock().unwrap().push(stage);
        }
    };
    let cancel = CancellationToken::new();
    let version = with_neoforge();
    let setup = world
        .launcher
        .setup(&version, HOW, &tell, &cancel)
        .await
        .unwrap();
    let store = world.launcher.store();
    let made = store
        .libraries()
        .join("net/neoforged/neoforge/21.1.1/neoforge-21.1.1-client.jar");
    assert_eq!(files::read(&made).unwrap(), b"the game+patch+names");
    // One step only: the names came with the other files. It is known before
    // anything has come.
    let stage = |done| Stage::Building { done, of: 1 };
    assert_eq!(*stages.lock().unwrap(), [stage(0), stage(0), stage(1)]);
    let runs = setup.java.program.with_file_name("java.runs");
    let count = || fs::read_to_string(&runs).unwrap().lines().count();
    set_up(&world, &version).await.unwrap();
    assert_eq!(count(), 1);
    // The result is gone: only its making is repeated.
    fs::remove_file(&made).unwrap();
    asked(&world);
    set_up(&world, &version).await.unwrap();
    assert_eq!(count(), 2);
    assert!(made.is_file());
    assert_eq!(asked(&world), [""; 0]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_jar_that_only_the_loader_knows_of_stays_and_comes_back() {
    let world = open(neoforge(PATCHES, &sha1(b"the game+patch+names"))).await;
    let version = with_neoforge();
    set_up(&world, &version).await.unwrap();
    let pack = Instance::new("Pack", &version).unwrap();
    world.launcher.save(&pack).await.unwrap();
    let store = world.launcher.store();
    let jar = store.libraries().join(UNIVERSAL);
    let swept = world.launcher.free_up().await.unwrap();
    // The installer itself, and the names that only its programs read.
    assert_eq!(swept.files, 2);
    assert!(jar.is_file());

    fs::remove_file(&jar).unwrap();
    set_up(&world, &version).await.unwrap();
    assert!(jar.is_file());

    // One that was put together when nobody noted that jar.
    let kept = store.version_file("neoforge-21.1.1");
    let mut file: serde_json::Value = files::read_json(&kept).unwrap();
    file.as_object_mut().unwrap().remove(MADE);
    files::write_json(&kept, &file).unwrap();
    fs::remove_file(&jar).unwrap();
    set_up(&world, &version).await.unwrap();
    assert!(jar.is_file());
}

#[cfg(unix)]
#[tokio::test]
async fn a_step_that_fails_leaves_nothing_that_looks_whole() {
    let wrong = open(neoforge(PATCHES, &sha1(b"something else"))).await;
    let error = set_up(&wrong, &with_neoforge()).await.unwrap_err();
    assert_eq!(error.code(), "installer");
    let store = wrong.launcher.store();
    assert!(!store.version_file("neoforge-21.1.1").exists());

    let broken = "#!/bin/sh\necho no room; exit 3\n";
    let broken = open(neoforge(broken, &sha1(b"anything"))).await;
    match set_up(&broken, &with_neoforge()).await.unwrap_err() {
        Error::Installer { output, .. } => assert_eq!(output, "no room"),
        error => panic!("{error}"),
    }
}

#[tokio::test]
async fn an_old_installer_brings_the_loader_along() {
    let universal = b"forge itself";
    let profile = json!({
        "install": {
            "path": "net.minecraftforge:forge:1.21.1-10.13-x", "filePath": "forge-universal.jar",
            "minecraft": "1.21.1",
        },
        "versionInfo": {
            "id": "1.21.1-Forge10.13", "mainClass": "Launch",
            "minecraftArguments": "--username ${auth_player_name} --tweakClass Forge",
            "libraries": [
                {"name": "net.minecraftforge:forge:1.21.1-10.13-x", "url": "http://files.minecraftforge.net/maven/"},
                {"name": "s:only:1", "clientreq": false},
                {"name": "e:f:1", "url": "http://files.minecraftforge.net/maven/",
                 "checksums": [sha1(b"old"), sha1(b"packed")], "clientreq": true},
            ],
        },
    });
    let installer = zipped(&[
        ("install_profile.json", profile.to_string().as_bytes()),
        ("forge-universal.jar", universal),
    ]);
    let shelf = world_with(JAVA, |shelf, _| {
        put(shelf, "/forge/e/f/1/f-1.jar", "old");
        let folder = "/forge/net/minecraftforge/forge";
        let list = "<metadata><versions><version>1.21.1-10.13-x</version><version>1.21.1-10.130</version></versions></metadata>";
        shelf.insert(format!("{folder}/maven-metadata.xml"), list.into());
        let path = format!("{folder}/1.21.1-10.13-x/forge-1.21.1-10.13-x-installer.jar");
        shelf.insert(format!("{path}.sha1"), sha1(&installer).into_bytes());
        shelf.insert(path, installer);
    });
    let world = open(shelf).await;
    let cancel = CancellationToken::new();
    let known = world
        .launcher
        .loader(LoaderKind::Forge, "1.21.1", &cancel)
        .await
        .unwrap();
    assert_eq!(known.versions, ["10.130", "10.13"]);
    let version = Version {
        game: "1.21.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::Forge,
            version: "10.13".to_owned(),
        }),
    };
    let setup = set_up(&world, &version).await.unwrap();
    let names: Vec<_> = setup
        .class_path
        .iter()
        .map(|path| path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "forge-1.21.1-10.13-x.jar",
            "f-1.jar",
            "b-1.jar",
            "1.21.1-forge-10.13.jar"
        ]
    );
    assert_eq!(files::read(&setup.class_path[0]).unwrap(), universal);
    // Nobody else has it.
    let kept = Kept::read(&world.launcher.store().version_file(&setup.id)).unwrap();
    let made: Vec<_> = kept.made.iter().map(|made| &*made.path).collect();
    assert_eq!(
        made,
        ["net/minecraftforge/forge/1.21.1-10.13-x/forge-1.21.1-10.13-x.jar"]
    );
}
