use serde_json::{Value, json};

use super::*;
use crate::fake::{Reply, Site as Shop, zipped};
use crate::files;
use crate::platform::Platform;
use crate::sites::Sites;
use crate::{Config, download::Checksum};

struct World {
    launcher: Launcher,
    shop: Shop,
    /// CurseForge has an address of its own: the key goes nowhere else.
    curse: Shop,
    _folder: tempfile::TempDir,
}

async fn world(
    answer: impl Fn(&str, &str) -> Option<Value> + Send + Sync + 'static,
    curse: impl Fn(&str) -> Option<Value> + Send + Sync + 'static,
    pack: Vec<u8>,
) -> World {
    let shop = Shop::new(move |request| {
        if request.path == "/pack.mrpack" {
            return Reply::file(request, &pack);
        }
        let origin = format!("http://{}", request.header("host").unwrap());
        match answer(&request.path, &origin) {
            Some(value) => Reply::ok(value.to_string()),
            None => Reply::new(404, ""),
        }
    })
    .await;
    let curse = Shop::new(move |request| match curse(&request.path) {
        Some(value) if request.header("x-api-key") == Some("secret") => {
            Reply::ok(value.to_string())
        }
        Some(_) => Reply::new(403, ""),
        None => Reply::new(404, ""),
    })
    .await;
    let folder = tempfile::tempdir().unwrap();
    let config = Config {
        curseforge_key: Some("secret".to_owned()),
        ..Config::new(folder.path(), "test")
    };
    let sites = Sites {
        curseforge: curse.origin.clone(),
        ..Sites::at(&shop.origin)
    };
    World {
        launcher: Launcher::with(config, Platform::here(), sites).unwrap(),
        shop,
        curse,
        _folder: folder,
    }
}

fn sha1(bytes: &[u8]) -> String {
    Checksum::sha1_of(bytes).to_string()
}

fn version(id: &str, number: &str, kind: &str, day: u32, file: Value) -> Value {
    json!({
        "id": id, "project_id": "PROJ", "version_number": number, "version_type": kind,
        "game_versions": ["1.20.1", "1.21.1"], "loaders": ["fabric"], "downloads": 7,
        "date_published": format!("2026-12-{day:02}T10:00:00.123456Z"), "files": [file],
        "dependencies": [
            {"project_id": "NEED", "version_id": null, "dependency_type": "required"},
            {"project_id": "MAY", "version_id": null, "dependency_type": "optional"},
        ],
        "changelog": "- better",
    })
}

fn pack() -> Vec<u8> {
    let index = json!({
        "formatVersion": 1, "game": "minecraft", "versionId": "own words", "name": "own name",
        "files": [], "dependencies": {"minecraft": "1.21.1", "fabric-loader": "0.16.10"},
    });
    zipped(&[
        ("modrinth.index.json", index.to_string().as_bytes()),
        ("overrides/config/a.toml", b"a = 1"),
    ])
}

async fn modrinth() -> World {
    let pack = pack();
    let (sum, size) = (sha1(&pack), pack.len());
    let answer = move |path: &str, origin: &str| {
        let file = json!({
            "url": format!("{origin}/pack.mrpack"), "filename": "pack.mrpack", "primary": true,
            "size": size, "hashes": {"sha1": sum},
        });
        let project = json!({
            "id": "PROJ", "slug": "pack", "project_type": "modpack", "title": "The Pack",
            "description": "About it", "downloads": 100, "game_versions": ["1.9", "1.21.1", "1.20.1"],
            "loaders": ["fabric"], "icon_url": "https://a/icon.png", "updated": "2026-12-20T00:00:00Z",
            "gallery": [{"url": "https://a/1.png"}, {"url": "https://a/2_350.webp", "raw_url": "https://a/2.png", "featured": true}],
        });
        let path = path.split('?').next().unwrap();
        Some(match path {
            "/modrinth/search" => json!({"total_hits": 41, "hits": [{
                "project_id": "PROJ", "slug": "pack", "project_type": "modpack", "title": "The Pack",
                "author": "maker", "description": "About it", "downloads": 100,
                "versions": ["1.20.1", "1.21.1"], "categories": ["adventure", "fabric"],
                "icon_url": "", "date_modified": "2026-12-20T00:00:00Z", "latest_version": "mid",
            }]}),
            "/modrinth/versions" => json!([version("mid", "2.0", "release", 5, file)]),
            "/modrinth/project/PROJ" => project,
            "/modrinth/project/PROJ/members" => json!([
                {"user": {"username": "helper"}, "role": "Member"},
                {"user": {"username": "maker"}, "role": "Owner"},
            ]),
            "/modrinth/project/PROJ/version" => json!([
                version("old", "1.0", "release", 1, file.clone()),
                version("new", "3.0-beta", "beta", 9, file.clone()),
                version("mid", "2.0", "release", 5, file),
            ]),
            "/modrinth/version/mid" => version("mid", "2.0", "release", 5, file),
            "/modrinth/version_files" => {
                json!({sum.clone(): version("mid", "2.0", "release", 5, file)})
            }
            _ => return None,
        })
    };
    world(answer, |_| None, pack).await
}

#[tokio::test]
async fn modrinth_is_searched_and_a_release_opened() {
    let World { launcher, shop, .. } = &modrinth().await;
    let cancel = CancellationToken::new();
    let query = Query {
        words: "모험 & rpg".to_owned(),
        game: Some("1.21.1".to_owned()),
        loader: Some(LoaderKind::Quilt),
        limit: 20,
        ..Query::default()
    };
    let found = launcher.search(Site::Modrinth, &query, &cancel).await;
    let found = found.unwrap();
    assert_eq!((found.total, found.projects.len()), (41, 1));
    let project = &found.projects[0];
    assert_eq!(
        (project.icon.as_ref(), project.games[0].as_str()),
        (None, "1.21.1")
    );
    assert_eq!(project.loaders, [LoaderKind::Fabric]);
    let asked = shop.asked()[0].path.clone();
    assert!(
        asked.contains("query=%EB%AA%A8%ED%97%98%20%26%20rpg"),
        "{asked}"
    );
    // Quilt runs what is made for Fabric.
    let loaders = r#"["categories:quilt","categories:fabric"]"#;
    assert!(asked.contains(&escaped(loaders)), "{asked}");

    let project = launcher.project(Site::Modrinth, "PROJ", &cancel).await;
    let project = project.unwrap();
    assert_eq!(project.author, "maker");
    assert_eq!(project.cover.as_deref(), Some("https://a/2.png"));
    let releases = launcher.releases(Site::Modrinth, "PROJ", &cancel).await;
    let releases = releases.unwrap();
    let names: Vec<_> = releases
        .iter()
        .map(|release| release.name.as_str())
        .collect();
    assert_eq!(names, ["3.0-beta", "2.0", "1.0"]);
    assert_eq!(releases[0].channel, Channel::Beta);
    assert_eq!(releases[1].needs.len(), 1);
    let item = &releases[1].item;
    assert_eq!(launcher.changes(item, &cancel).await.unwrap(), "- better");

    let pack = launcher.open_release(item, &|_| {}, &cancel).await.unwrap();
    // The site's words, not those in the file.
    assert_eq!(pack.source.name, "The Pack");
    assert_eq!(pack.source.version_name, "2.0");
    assert!(pack.pieces.contains_key("config/a.toml"));

    let project = &item.clone();
    let best = launcher.best(
        project,
        Kind::Mod,
        "1.21.1",
        Some(LoaderKind::Fabric),
        &cancel,
    );
    assert_eq!(best.await.unwrap().unwrap().name, "2.0");
    // One question tells the newest version of all that were found.
    let found = launcher
        .search(Site::Modrinth, &query, &cancel)
        .await
        .unwrap();
    shop.asked().clear();
    let newest = launcher.newest(&found.projects, &cancel).await.unwrap();
    assert_eq!(newest["PROJ"].name, "2.0");
    let asked: Vec<_> = shop
        .asked()
        .iter()
        .map(|asked| asked.path.clone())
        .collect();
    assert_eq!(
        asked,
        ["/modrinth/versions?ids=%5B%22mid%22%5D&include_changelog=false"]
    );
}

#[tokio::test]
async fn a_file_from_the_computer_is_known_by_what_it_is() {
    let World {
        launcher, _folder, ..
    } = &modrinth().await;
    let path = _folder.path().join("downloaded.mrpack");
    std::fs::write(&path, pack()).unwrap();
    let cancel = CancellationToken::new();
    let mut opened = launcher.open_file(&path, &cancel).await.unwrap();
    assert_eq!(opened.source.site, Site::File);
    launcher.recognize(&mut opened, &cancel).await;
    assert_eq!(opened.source.site, Site::Modrinth);
    assert_eq!(opened.source.version.as_deref(), Some("mid"));
}

#[tokio::test]
async fn ftb_has_a_list_of_every_file() {
    let targets = json!([
        {"name": "minecraft", "version": "1.21.1", "type": "game"},
        {"name": "neoforge", "version": "21.1.268", "type": "modloader"},
        {"name": "java", "version": "21", "type": "runtime"},
    ]);
    let answer = move |path: &str, _: &str| {
        let whole = |id: u32, name: &str| {
            json!({
                "id": id, "name": name, "slug": "x", "synopsis": "Stone", "installs": 5, "updated": 1_000,
                "art": [{"url": "https://a/s.png", "type": "square"}], "authors": [{"name": "FTB Team"}],
                "versions": [{"id": 9, "name": "1.0", "type": "archived", "updated": 1, "targets": targets},
                    {"id": 10, "name": "1.1", "type": "Beta", "updated": 2, "targets": targets}],
            })
        };
        Some(match path {
            "/ftb/public/modpack/popular/installs/500" => json!({"packs": [100, 35]}),
            "/ftb/public/modpack/100" => whole(100, "FTB One"),
            "/ftb/public/modpack/35" => whole(35, "FTB StoneBlock"),
            "/ftb/public/modpack/35/10" => json!({
                "name": "1.1", "targets": targets, "specs": {"minimum": 6144, "recommended": 8192},
                "files": [
                    {"path": "./mods", "name": "a.jar", "url": "https://f/a.jar", "mirrors": ["https://m/a"],
                     "sha1": "A".repeat(40), "size": 3, "curseforge": {"project": "1", "file": 2}},
                    {"path": "./", "name": "options.txt", "url": "https://f/o", "sha1": "b".repeat(40), "size": 1},
                    {"path": "./mods", "name": "s.jar", "url": "https://f/s", "sha1": "c".repeat(40), "size": 1,
                     "serveronly": true},
                    {"path": "./mods/", "name": "o.jar", "url": "", "sha1": "d".repeat(40), "size": 1,
                     "optional": true},
                ],
            }),
            _ => return None,
        })
    };
    let World { launcher, .. } = &world(answer, |_| None, Vec::new()).await;
    let cancel = CancellationToken::new();
    let query = Query {
        words: "stone".to_owned(),
        limit: 1,
        ..Query::default()
    };
    let found = launcher.search(Site::Ftb, &query, &cancel).await.unwrap();
    assert_eq!(found.total, 2);
    assert_eq!(found.projects[0].name, "FTB StoneBlock");
    let releases = launcher.releases(Site::Ftb, "35", &cancel).await.unwrap();
    assert_eq!(
        (releases[0].name.as_str(), releases[0].channel),
        ("1.1", Channel::Beta)
    );
    assert_eq!(releases[0].loader_version.as_deref(), Some("21.1.268"));
    let pack = launcher
        .open_release(&releases[0].item, &|_| {}, &cancel)
        .await
        .unwrap();
    let names: Vec<_> = pack.pieces.keys().map(String::as_str).collect();
    assert_eq!(names, ["mods/a.jar", "mods/o.jar", "options.txt"]);
    assert_eq!(pack.pieces["mods/a.jar"].urls.len(), 2);
    assert!(pack.pieces["mods/o.jar"].is_off);
    assert_eq!(pack.advised_memory_mb, Some(8192));
    // Only o.jar has nowhere to come from.
    assert_eq!(pack.blocked(launcher).len(), 1);
}

#[tokio::test]
async fn what_curseforge_may_not_hand_out_comes_from_modrinth_or_a_person() {
    let manifest = json!({
        "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.4.0", "primary": true}]},
        "name": "Craft", "version": "2", "overrides": "overrides",
        "files": [{"projectID": 1, "fileID": 11, "required": true}, {"projectID": 2, "fileID": 22, "required": true},
            {"projectID": 3, "fileID": 33, "required": false}],
    });
    let zip = zipped(&[
        ("manifest.json", manifest.to_string().as_bytes()),
        ("overrides/config/a.toml", b"a = 1"),
    ]);
    let hash = |digit: &str| digit.repeat(40);
    let file = move |id: u32, project: u32, name: &str, digit: &str, url: Value| {
        json!({"id": id, "modId": project, "fileName": name, "fileDate": "2026-01-01T00:00:00Z", "fileLength": 5,
            "hashes": [{"algo": 2, "value": "x"}, {"algo": 1, "value": hash(digit)}], "downloadUrl": url})
    };
    let curse = move |path: &str| {
        let project = |id: u32, class: u32| {
            json!({"id": id, "name": "P", "classId": class,
                "links": {"websiteUrl": format!("https://www.curseforge.com/p/{id}")}})
        };
        Some(match path {
            "/mods/files" => json!({"data": [
                file(11, 1, "open.jar", "1", json!("https://edge/open.jar")),
                file(22, 2, "closed.zip", "2", Value::Null),
                file(33, 3, "nowhere.jar", "3", Value::Null),
            ]}),
            "/mods" => json!({"data": [project(1, 6), project(2, 12), project(3, 6)]}),
            _ => return None,
        })
    };
    let shop = move |path: &str, _: &str| {
        (path == "/modrinth/version_files").then(|| {
            let sum = "2".repeat(40);
            let file = json!({"url": "https://cdn/closed.zip", "filename": "closed.zip", "size": 5,
                "hashes": {"sha1": sum}});
            json!({sum: version("v", "1", "release", 1, file)})
        })
    };
    let World {
        launcher,
        shop,
        curse,
        _folder: folder,
    } = &world(shop, curse, Vec::new()).await;
    let path = folder.path().join("Craft-2.zip");
    std::fs::write(&path, &zip).unwrap();
    let cancel = CancellationToken::new();
    let pack = launcher.open_file(&path, &cancel).await.unwrap();
    let names: Vec<_> = pack.pieces.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "config/a.toml",
            "mods/nowhere.jar",
            "mods/open.jar",
            "resourcepacks/closed.zip"
        ]
    );
    assert_eq!(
        pack.pieces["resourcepacks/closed.zip"].urls,
        ["https://cdn/closed.zip"]
    );
    assert!(pack.pieces["mods/nowhere.jar"].is_off);
    let blocked = pack.blocked(launcher);
    let pages: Vec<_> = blocked.iter().map(|one| one.page.as_str()).collect();
    assert_eq!(pages, ["https://www.curseforge.com/p/3/download/33"]);
    assert!(
        shop.asked()
            .iter()
            .all(|asked| asked.header("x-api-key").is_none())
    );
    assert_eq!(curse.asked().len(), 2);
}

#[tokio::test]
async fn curseforge_knows_a_jar_from_nowhere_by_a_sum_of_its_own() {
    let jar = b"moru!!!";
    // What moru-core's own test has for these bytes.
    let sum = 3_042_456_682_u32;
    let file = move |id: u32, project: u32, name: &str, sha1: String| {
        json!({"id": id, "modId": project, "displayName": name, "fileName": name,
            "fileDate": "2026-01-01T00:00:00Z", "fileLength": 7, "fileFingerprint": sum,
            "hashes": [{"algo": 1, "value": sha1}], "downloadUrl": "https://edge/a.jar",
            "gameVersions": ["1.21.1", "Fabric"]})
    };
    let curse = move |path: &str| {
        let latest = |file: u32, game: &str, kind: u32, loader: u32| json!({"fileId": file, "gameVersion": game, "releaseType": kind, "modLoader": loader});
        Some(match path {
            "/fingerprints/432" => json!({"data": {"exactMatches": [
                {"id": 1, "file": file(10, 1, "as short a sum", "0".repeat(40))},
                {"id": 2, "file": file(21, 2, "put up again", sha1(jar))},
                {"id": 2, "file": file(20, 2, "mine 1", sha1(jar))},
            ]}}),
            "/mods" => {
                json!({"data": [{"id": 2, "name": "Mine", "classId": 6, "latestFilesIndexes": [
                    latest(29, "1.21.1", 2, 4), latest(25, "1.21.1", 1, 4),
                    latest(28, "1.21.1", 1, 6), latest(30, "26.1", 1, 4),
                ]}]})
            }
            "/mods/files" => json!({"data": [file(25, 2, "mine 2", "1".repeat(40))]}),
            _ => return None,
        })
    };
    let shop = |path: &str, _: &str| {
        let is_asked = path.starts_with("/modrinth/version_files");
        is_asked.then(|| json!({}))
    };
    let World {
        launcher, curse, ..
    } = &world(shop, curse, Vec::new()).await;
    let version = crate::Version {
        game: "1.21.1".to_owned(),
        loader: Some(crate::LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.16.10".to_owned(),
        }),
    };
    let instance = crate::Instance::new("Mine", &version).unwrap();
    launcher.save(&instance).await.unwrap();
    let mods = launcher.game_folder(&instance).join("mods");
    files::write(&mods.join("mine.jar"), jar).unwrap();
    files::write(&mods.join("nobodys.jar"), b"another").unwrap();
    let cancel = CancellationToken::new();
    let look = async || {
        curse.asked().clear();
        let mut all = launcher.contents(&instance, Kind::Mod).await.unwrap();
        launcher
            .look_up(&instance, &mut all, &cancel)
            .await
            .unwrap();
        let of = |name: &str| {
            let one = all.iter().find(|one| one.path == name).unwrap();
            let item = one.item.clone().and_then(|item| item.version);
            (item, one.update.as_ref().map(|newer| newer.name.clone()))
        };
        assert_eq!(
            of("mods/mine.jar"),
            (Some("20".to_owned()), Some("mine 2".to_owned()))
        );
        assert_eq!(of("mods/nobodys.jar"), (None, None));
        let asked = curse.asked();
        let asked = asked.iter().map(|asked| asked.path.clone());
        asked.collect::<Vec<_>>()
    };
    assert_eq!(look().await, ["/fingerprints/432", "/mods", "/mods/files"]);
    // What they are is known from now on, also that nobody knows the other.
    assert!(!look().await.contains(&"/fingerprints/432".to_owned()));
}
