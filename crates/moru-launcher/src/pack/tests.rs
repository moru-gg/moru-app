use std::sync::atomic::AtomicUsize;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::Config;
use crate::fake::zipped;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::platform::Platform;
use crate::sites::Sites;

struct Place {
    launcher: Launcher,
    folder: tempfile::TempDir,
}

fn place() -> Place {
    let folder = tempfile::tempdir().unwrap();
    let config = Config::new(folder.path().join("moru"), "test");
    // Nobody answers there, and nobody has to.
    let sites = Sites::at("http://127.0.0.1:9");
    let launcher = Launcher::with(config, Platform::here(), sites).unwrap();
    Place { launcher, folder }
}

async fn open(place: &Place, members: &[(&str, &[u8])]) -> Result<Pack, Error> {
    let path = place.folder.path().join("pack.zip");
    std::fs::write(&path, zipped(members)).unwrap();
    let opened = place
        .launcher
        .open_file(&path, &CancellationToken::new())
        .await;
    std::fs::remove_file(path).unwrap();
    opened
}

fn listed(path: &str, url: &str, client: &str) -> serde_json::Value {
    json!({
        "path": path, "downloads": [url], "fileSize": 3,
        "hashes": {"sha1": "A".repeat(40), "sha512": "b".repeat(128)},
        "env": {"client": client, "server": "required"},
    })
}

fn index(files: &[serde_json::Value]) -> Vec<u8> {
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "4.3.0", "name": "Pack",
        "files": files, "dependencies": {"minecraft": "1.20.1", "fabric-loader": "0.16.10"},
    });
    index.to_string().into_bytes()
}

#[tokio::test]
async fn a_pack_of_modrinths_has_its_list_and_what_goes_over_it() {
    let place = place();
    let cdn = "http://127.0.0.1:9/data/AANobbMI/versions/4GyXKCLd/sodium.jar";
    let index = index(&[
        listed("mods/sodium.jar", cdn, "required"),
        listed("mods/server.jar", cdn, "unsupported"),
        listed("config/a.toml", cdn, "optional"),
    ]);
    let pack = open(
        &place,
        &[
            ("modrinth.index.json", &index),
            ("overrides/config/a.toml", b"a = 1"),
            ("overrides/config/b.toml", b"b = 1"),
            ("client-overrides/config/b.toml", b"b = 2"),
            ("server-overrides/config/c.toml", b"c = 1"),
            ("overrides/../../evil", b"x"),
        ],
    )
    .await
    .unwrap();
    let names: Vec<_> = pack.pieces.keys().map(String::as_str).collect();
    assert_eq!(names, ["config/a.toml", "config/b.toml", "mods/sodium.jar"]);
    let sodium = &pack.pieces["mods/sodium.jar"];
    assert_eq!(sodium.sha1, "a".repeat(40));
    let item = sodium.item.as_ref().unwrap();
    assert_eq!(
        (item.site, item.project.as_str()),
        (Site::Modrinth, "AANobbMI")
    );
    assert_eq!(
        pack.pieces["config/b.toml"].sha1,
        Checksum::sha1_of(b"b = 2").to_string()
    );
    assert_eq!(
        (pack.mods(), pack.source.version_name.as_str()),
        (1, "4.3.0")
    );
    let loader = LoaderVersion {
        kind: LoaderKind::Fabric,
        version: "0.16.10".to_owned(),
    };
    assert_eq!(pack.version.loader, Some(loader));

    // The person's file is gone, moru's copy is not.
    let kept = pack.archive.clone().unwrap();
    let cancel = CancellationToken::new();
    let again = place.launcher.open_kept(&kept, &cancel).await.unwrap();
    assert_eq!(again.pieces, pack.pieces);
    assert_eq!(pack.fetches(&place.launcher).unwrap().len(), 1);
}

#[tokio::test]
async fn a_pack_is_read_while_something_else_goes_through_thousands_of_files() {
    let place = place();
    let (files, done) = (rayon::current_num_threads() * 50, Arc::default());
    let counted: Arc<AtomicUsize> = Arc::clone(&done);
    let others = tokio::task::spawn_blocking(move || {
        let files = (0..files).into_par_iter().with_max_len(1);
        files.for_each(|_| {
            std::thread::sleep(Duration::from_millis(20));
            counted.fetch_add(1, Relaxed);
        });
    });
    while done.load(Relaxed) == 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let index = index(&[]);
    // A single file would be read without any help.
    let members: [(&str, &[u8]); 3] = [
        ("modrinth.index.json", &index),
        ("overrides/a", b"a"),
        ("overrides/b", b"b"),
    ];
    assert_eq!(open(&place, &members).await.unwrap().pieces.len(), 2);
    let done = done.load(Relaxed);
    assert!(done < files / 2, "it waited for {done} of {files}");
    others.await.unwrap();
}

/// As when a virus scanner goes through a file that has just come.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn whoever_waits_for_a_file_that_does_not_open_can_leave() {
    let place = place();
    let sha1 = "a".repeat(40);
    let file = place.launcher.store().file(&sha1);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // Nobody can open it for reading before somebody writes to it.
    let made = std::process::Command::new("mkfifo").arg(&file).status();
    assert!(made.unwrap().success());
    let cancel = CancellationToken::new();
    let leave = async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    };
    let open = place.launcher.open_kept(&sha1, &cancel);
    let left = futures_util::future::join(open, leave);
    let left = tokio::time::timeout(Duration::from_secs(5), left).await;
    // Its thread would keep the test from ending.
    drop(std::fs::OpenOptions::new().write(true).open(&file).unwrap());
    assert!(matches!(left.expect("he can").0, Err(Error::Cancelled)));
}

#[tokio::test]
async fn a_list_that_names_other_places_is_not_taken() {
    let place = place();
    for (path, url) in [
        ("mods/a.jar", "https://evil.example/a.jar"),
        ("../a.jar", "http://127.0.0.1:9/a.jar"),
        ("C:/a.jar", "http://127.0.0.1:9/a.jar"),
    ] {
        let index = index(&[listed(path, url, "required")]);
        let error = open(&place, &[("modrinth.index.json", &index)]).await;
        assert_eq!(error.unwrap_err().code(), "unreadable", "{path}");
    }
    let error = open(&place, &[("readme.txt", b"")]).await.unwrap_err();
    assert_eq!(error.code(), "unreadable");
}

#[tokio::test]
async fn a_pack_of_prisms_is_its_folder() {
    let place = place();
    let parts = json!({"formatVersion": 1, "components": [
        {"uid": "org.lwjgl3", "version": "3.3.1"},
        {"uid": "net.minecraft", "version": "1.20.1", "important": true},
        {"uid": "net.minecraftforge", "version": "47.4.0"},
    ]});
    let settings = "[General]\nname=\\xc6b0\\xb9ac \\x41 \"팩\"\nOverrideMemory=true\nMaxMemAlloc=6144\n\
                    OverrideJavaArgs=true\nJvmArgs=\"-Xmx4G -Dkey=\\\"a\\\" -XX:+UseZGC\"\nExportVersion=1.2\n";
    let pack = open(
        &place,
        &[
            ("My Pack/mmc-pack.json", parts.to_string().as_bytes()),
            ("My Pack/instance.cfg", settings.as_bytes()),
            ("My Pack/minecraft/config/a.txt", b"old"),
            ("My Pack/.minecraft/config/a.txt", b"new"),
            ("My Pack/.minecraft/mods/a.jar", b"jar"),
            ("My Pack/patches/x.json", b"{}"),
        ],
    )
    .await
    .unwrap();
    assert_eq!(pack.source.name, "우리 A \"팩\"");
    assert_eq!(pack.source.version_name, "1.2");
    assert_eq!(pack.advised_memory_mb, Some(6144));
    assert_eq!(pack.java_args, ["-Dkey=\"a\"", "-XX:+UseZGC"]);
    let names: Vec<_> = pack.pieces.keys().map(String::as_str).collect();
    assert_eq!(names, ["config/a.txt", "mods/a.jar"]);
    assert_eq!(pack.pieces["config/a.txt"].size, 3);
    let member = pack.pieces["config/a.txt"].member.as_deref();
    assert_eq!(member, Some("My Pack/.minecraft/config/a.txt"));
    assert_eq!(pack.version.loader.unwrap().version, "47.4.0");
}

#[tokio::test]
async fn a_pack_of_curseforges_needs_curseforge() {
    let place = place();
    let manifest = json!({
        "manifestType": "minecraftModpack", "manifestVersion": 1, "name": "Craft", "version": "2",
        "minecraft": {"version": "1.20.1", "recommendedRam": 8192,
            "modLoaders": [{"id": "forge-47.4.0", "primary": true}]},
        "files": [{"projectID": 238222, "fileID": 6600311, "required": true}],
        "overrides": "overrides",
    });
    let members = [("manifest.json", manifest.to_string().into_bytes())];
    let members = [(members[0].0, members[0].1.as_slice())];
    let error = open(&place, &members).await.unwrap_err();
    assert_eq!(error.code(), "no-access");
}

/// Whoever made the pack may write there what he likes, and all of it would
/// become part of paths.
#[tokio::test]
async fn a_pack_for_no_version_of_the_game_or_its_loader_is_not_read() {
    let place = place();
    for (game, version, is_one) in [
        ("1.20.1", "0.16.10", true),
        ("1.14 Pre-Release 1", "0.16.10+build.1-beta", true),
        ("1.20.1", "0.16.10/../../a", false),
        ("1.20.1", "..\\..\\a", false),
        ("1.20.1", "..", false),
        ("#/../../../a", "0.16.10", false),
        ("..\\..\\a", "0.16.10", false),
    ] {
        let mut modrinth: serde_json::Value = serde_json::from_slice(&index(&[])).unwrap();
        modrinth["dependencies"] = json!({"minecraft": game, "fabric-loader": version});
        let curseforge = json!({"name": "Pack", "version": "1", "files": [], "overrides": "overrides",
            "minecraft": {"version": game, "modLoaders": [{"id": format!("fabric-{version}"), "primary": true}]}});
        let prism = json!({"components": [{"uid": "net.minecraft", "version": game},
            {"uid": "net.fabricmc.fabric-loader", "version": version}]});
        for (name, list) in [
            ("modrinth.index.json", modrinth),
            ("manifest.json", curseforge),
            ("mmc-pack.json", prism),
        ] {
            let pack = open(&place, &[(name, list.to_string().as_bytes())]).await;
            match pack {
                Ok(pack) => {
                    assert!(is_one, "{game}, {version} in {name}");
                    assert_eq!(pack.version.game, game);
                    assert_eq!(pack.version.loader.unwrap().version, version);
                }
                Err(error) => {
                    assert!(!is_one, "{game}, {version} in {name}: {error}");
                    assert_eq!(error.code(), "unreadable");
                }
            }
        }
    }
}

#[test]
fn a_loader_is_known_by_its_number_alone() {
    let read = |id| curseforge::loader(id, "1.20.1").map(|loader| (loader.kind, loader.version));
    let is = |kind, version: &str| Some((kind, version.to_owned()));
    assert_eq!(read("forge-47.4.0"), is(LoaderKind::Forge, "47.4.0"));
    assert_eq!(
        read("neoforge-1.20.1-47.1.106"),
        is(LoaderKind::NeoForge, "47.1.106")
    );
    assert_eq!(
        read("fabric-0.16.10-1.20.1"),
        is(LoaderKind::Fabric, "0.16.10")
    );
    assert_eq!(read("rift-1"), None);
}

#[test]
fn a_mod_is_a_jar_among_the_mods() {
    assert!(is_mod("mods/a.jar") && is_mod("mods/a.jar.disabled") && is_mod("mods/1.12.2/a.jar"));
    assert!(!is_mod("mods/a.txt") && !is_mod("mods/.index/a.pw.toml") && !is_mod("config/a.jar"));
}

#[test]
fn a_name_without_its_version_is_what_stays() {
    for (one, other) in [
        ("FreshAnimations_v1.9.2.zip", "FreshAnimations_v1.10.zip"),
        (
            "ComplementaryUnbound_r5.3.zip",
            "ComplementaryUnbound_r5.6.1.zip",
        ),
        ("Better Leaves 9.4.zip", "Better-Leaves-9.5.zip"),
        ("Look_v1.zip", "Look v2 (1.21).zip"),
    ] {
        assert_eq!(stem(one), stem(other), "{one}");
    }
    assert_ne!(stem("Faithful 32x.zip"), stem("Fresh 32x.zip"));
    assert_ne!(
        stem("ComplementaryUnbound_r5.3.zip"),
        stem("ComplementaryReimagined_r5.3.zip")
    );
    assert_ne!(stem("3D Swords.zip"), stem("3D Ladders.zip"));
}
