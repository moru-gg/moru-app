use std::fs;
use std::path::Path;
use std::sync::Mutex;

use serde_json::Value;

use super::*;
use crate::fake::game::{JAVA, World, open, put, sha1, world_with};
use crate::fake::{Reply, Site as Shop, zipped};
use crate::platform::Platform;
use crate::progress::Stage;
use crate::sites::Sites;
use crate::{CancellationToken, Config};

const KEY: &str = "a-secret";

/// CurseForge as it is: one site answers questions, one knows where a file is,
/// and that is a third.
struct Curse {
    /// The game, and Modrinth.
    world: World,
    api: Shop,
    door: Shop,
    cellar: Shop,
}

/// A file of a project with the same number.
#[derive(Clone)]
struct One {
    id: u32,
    name: &'static str,
    bytes: Vec<u8>,
    is_open: bool,
}

impl One {
    fn new(id: u32, name: &'static str) -> Self {
        Self {
            id,
            name,
            bytes: name.repeat(9).into_bytes(),
            is_open: false,
        }
    }

    /// Where it is, on whichever site.
    fn place(&self) -> String {
        numbered("/files", self.id, self.name)
    }

    fn listed(&self) -> Value {
        let at = format!("https://edge.forgecdn.net{}", self.place());
        json!({"id": self.id, "modId": self.id, "fileName": self.name, "displayName": self.name,
            "fileDate": "2026-01-01T00:00:00Z", "fileLength": self.bytes.len(), "releaseType": 1,
            "hashes": [{"algo": 1, "value": sha1(&self.bytes)}],
            "downloadUrl": self.is_open.then_some(at)})
    }

    fn project(&self) -> Value {
        let class = if self.name.ends_with(".zip") { 12 } else { 6 };
        json!({"id": self.id, "name": self.name, "classId": class,
            "links": {"websiteUrl": format!("https://www.curseforge.com/p/{}", self.id)}})
    }
}

impl Curse {
    /// `cellar` answers for the file at a place.
    async fn with(all: Vec<One>, cellar: impl Fn(&One) -> Reply + Send + Sync + 'static) -> Self {
        let world = open(world_with(JAVA, |shelf, _| {
            // What Modrinth has as well.
            let twin = One::new(30_003, "twin.jar");
            let file = put(shelf, "/data/twin", twin.bytes.clone());
            let known = json!({sha1(&twin.bytes): {"id": "V", "project_id": "P", "version_number": "1",
                "version_type": "release", "game_versions": [], "loaders": [],
                "date_published": "2026-01-01T00:00:00Z",
                "files": [{"url": file["url"], "filename": twin.name, "size": file["size"],
                    "hashes": {"sha1": file["sha1"]}}]}});
            put(shelf, "/modrinth/version_files", known.to_string());
        }))
        .await;
        let listed = all.clone();
        let api = Shop::new(move |request| {
            if request.header("x-api-key") != Some(KEY) {
                return Reply::new(403, "");
            }
            let all = |about: fn(&One) -> Value| {
                let all: Vec<_> = listed.iter().map(about).collect();
                Reply::ok(json!({"data": all}).to_string())
            };
            let asked: Value = serde_json::from_str(&request.body).unwrap_or_default();
            let of = |ids: &str, about: fn(&One) -> Value| {
                let ids = asked[ids].as_array().unwrap();
                let those = listed.iter().filter(|one| ids.contains(&json!(one.id)));
                Reply::ok(json!({"data": those.map(about).collect::<Vec<_>>()}).to_string())
            };
            match request.path.split('?').next().unwrap() {
                "/mods/files" => of("fileIds", One::listed),
                "/mods" => of("modIds", One::project),
                "/mods/search" => all(One::project),
                path if path.ends_with("/files") => all(One::listed),
                _ => Reply::new(404, ""),
            }
        })
        .await;
        let cellar = Shop::new(move |request| {
            let one = all.iter().find(|one| one.place() == request.path);
            one.map_or_else(|| Reply::new(404, ""), &cellar)
        })
        .await;
        let there = cellar.origin.clone();
        let door = Shop::new(move |request| {
            let place = format!("{there}{}", request.path);
            Reply::new(302, "").header("location", place)
        })
        .await;
        Self {
            world,
            api,
            door,
            cellar,
        }
    }

    fn root(&self) -> PathBuf {
        self.world.folder.path().join("moru")
    }

    fn launcher(&self, key: Option<&str>) -> Launcher {
        let config = Config {
            curseforge_key: key.map(str::to_owned),
            ..Config::new(self.root(), "test")
        };
        let sites = Sites {
            curseforge: self.api.origin.clone(),
            curseforge_files: self.door.url("/files"),
            ..Sites::at(&self.world.site.origin)
        };
        let platform = self.world.launcher.0.platform.clone();
        Launcher::with(config, platform, sites).unwrap()
    }

    /// The file somebody downloads there by hand.
    fn pack(&self, ids: &[u32]) -> PathBuf {
        let files: Vec<_> = ids
            .iter()
            .map(|id| json!({"projectID": id, "fileID": id, "required": *id != 30_003}))
            .collect();
        let manifest = json!({"minecraft": {"version": "1.21.1", "modLoaders": []}, "files": files,
            "name": "Craft", "version": "2", "overrides": "overrides"});
        let path = self.world.folder.path().join("Craft-2.zip");
        let zip = zipped(&[("manifest.json", manifest.to_string().as_bytes())]);
        fs::write(&path, zip).unwrap();
        path
    }
}

fn paths(site: &Shop) -> Vec<String> {
    let mut all: Vec<_> = site
        .asked()
        .iter()
        .map(|asked| asked.path.clone())
        .collect();
    all.sort();
    all
}

/// Whether anything in a folder has these words in it.
fn says(folder: &Path, words: &str) -> bool {
    files::all_in(folder).iter().any(|name| {
        let bytes = fs::read(folder.join(name)).unwrap();
        bytes
            .windows(words.len())
            .any(|some| some == words.as_bytes())
    })
}

#[tokio::test]
async fn what_curseforge_does_not_give_comes_from_modrinth_and_then_from_a_person() {
    let all = vec![
        One {
            is_open: true,
            ..One::new(10_001, "open.jar")
        },
        One::new(20_022, "made [by] number.zip"),
        One::new(30_003, "twin.jar"),
        One::new(40_004, "other.jar"),
    ];
    let mine = all[3].clone();
    let curse = Curse::with(all.clone(), |one| match one.id {
        30_003 => Reply::new(404, ""),
        // As long as the right one, and something else.
        40_004 => Reply::ok(vec![b'x'; one.bytes.len()]),
        _ => Reply::ok(one.bytes.clone()),
    })
    .await;
    let path = curse.pack(&[10_001, 20_022, 30_003, 40_004]);
    let (launcher, cancel) = (&curse.launcher(Some(KEY)), CancellationToken::new());
    let pack = launcher.open_file(&path, &cancel).await.unwrap();
    assert!(pack.blocked(launcher).is_empty());
    let id = launcher.begin_new("Craft", &pack, None).await.unwrap().id;
    let told = Mutex::new(Vec::new());
    let tell = |stage| told.lock().unwrap().push(stage);
    let by_hand = || {
        let told = told.lock().unwrap();
        told.iter().find_map(|stage| match stage {
            Stage::ByHand(files) => Some(files.clone()),
            _ => None,
        })
    };
    let give = async {
        let files = loop {
            match by_hand() {
                Some(files) => break files,
                None => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        };
        let wanted: Vec<_> = files.iter().map(|one| one.file.clone()).collect();
        assert_eq!(wanted.len(), 1);
        assert_eq!(
            wanted[0].page,
            "https://www.curseforge.com/p/40004/download/40004"
        );
        let own = curse.world.folder.path().join("other (1).jar");
        fs::write(&own, &mine.bytes).unwrap();
        assert_eq!(launcher.take_by_hand(wanted, vec![own]).await.unwrap(), 1);
    };
    let went = futures_util::future::join(launcher.go_on(&id, &tell, &cancel), give);
    let went = tokio::time::timeout(Duration::from_secs(30), went).await;
    went.unwrap().0.unwrap();

    let instance = launcher.instance(&id).await.unwrap();
    let game = launcher.game_folder(&instance);
    let places = [
        "mods/open.jar",
        "resourcepacks/made [by] number.zip",
        "mods/twin.jar.disabled",
        "mods/other.jar",
    ];
    for (one, place) in all.iter().zip(places) {
        assert!(fs::read(game.join(place)).unwrap() == one.bytes, "{place}");
    }
    let told = told.into_inner().unwrap();
    let last = told.iter().rev().find_map(|stage| match stage {
        Stage::Getting(getting) => Some(getting.clone()),
        _ => None,
    });
    let last = last.unwrap();
    assert_eq!((last.have, last.left()), (last.of, 0));

    // The wrong one is asked for twice.
    let mut places: Vec<_> = all.iter().map(One::place).collect();
    places.push(all[3].place());
    places.sort();
    assert_eq!(paths(&curse.door), places);
    // All of it in one question, and the same one never again.
    launcher.open_file(&path, &cancel).await.unwrap();
    assert_eq!(paths(&curse.api), ["/mods", "/mods/files"]);
    let has_key = |asked: &crate::fake::Request| asked.header("x-api-key") == Some(KEY);
    assert!(curse.door.asked().iter().all(has_key));
    let others = [&curse.cellar, &curse.world.site];
    assert!(!others.iter().any(|site| site.asked().iter().any(has_key)));
    assert!(!says(&curse.root(), KEY));
}

#[tokio::test]
async fn what_came_in_a_list_is_not_asked_about_once_more() {
    let curse = Curse::with(vec![One::new(10_001, "a.jar")], |_| Reply::new(404, "")).await;
    let (launcher, cancel) = (&curse.launcher(Some(KEY)), CancellationToken::new());
    let query = Query::default();
    // Somebody goes through the packs, looks at one, and goes on.
    for _ in 0..2 {
        let found = launcher.search(Site::CurseForge, &query, &cancel);
        let one = found.await.unwrap().projects.remove(0);
        let same = launcher.project(Site::CurseForge, &one.id, &cancel);
        assert_eq!(same.await.unwrap().name, one.name);
        let releases = launcher.releases(Site::CurseForge, &one.id, &cancel);
        let newest = releases.await.unwrap().remove(0);
        let same = launcher.curseforge_release(&newest.item, &cancel);
        assert_eq!(same.await.unwrap().bytes, newest.bytes);
    }
    assert_eq!(curse.api.asked().len(), 2);
}

#[tokio::test]
async fn a_broken_file_of_another_launchers_pack_comes_again_or_is_asked_for() {
    let one = One::new(10_001, "theirs.jar");
    let curse = Curse::with(vec![one.clone()], |one| Reply::ok(one.bytes.clone())).await;
    // As the CurseForge app writes it down: who has made the mod lets nobody
    // else hand it out, so it says no address.
    let record = json!({"name": "Craft", "gameVersion": "1.21.1", "installedAddons": [{
        "addonID": one.id, "fileNameOnDisk": one.name,
        "webSiteURL": "https://www.curseforge.com/minecraft/mc-mods/theirs",
        "installedFile": {"id": one.id, "fileName": one.name, "fileLength": one.bytes.len(),
            "downloadUrl": null, "hashes": [{"type": 1, "value": sha1(&one.bytes)}]}}]});
    let folder = curse.world.folder.path().join("app/Instances/Craft");
    let record = record.to_string();
    files::write(&folder.join("minecraftinstance.json"), record.as_bytes()).unwrap();
    files::write(&folder.join("mods/theirs.jar"), &one.bytes).unwrap();
    let (launcher, cancel) = (curse.launcher(Some(KEY)), CancellationToken::new());
    let roots = vec![curse.world.folder.path().join("app")];
    let found = launcher.look_for_theirs(roots, Vec::new()).await.unwrap();
    let copy = launcher.copy(&found.packs[0], &|_| {}, &cancel).await;
    let instance = copy.unwrap();
    let path = launcher.game_folder(&instance).join("mods/theirs.jar");
    let trouble = crate::Trouble::BrokenFile { path: path.clone() };
    fs::write(&path, "broken").unwrap();
    let mended = launcher.mend(&instance.id, &trouble, &|_| {}, &cancel);
    assert!(mended.await.unwrap());
    assert!(fs::read(&path).unwrap() == one.bytes);
    assert_eq!(paths(&curse.door), [one.place()]);

    // Somebody has deleted it: only its name says which one others miss.
    let kept = launcher.store().file(&sha1(&one.bytes));
    fs::remove_file(&path).unwrap();
    fs::remove_file(&kept).unwrap();
    let missing = crate::MissingMod {
        id: "theirs".to_owned(),
        name: None,
        needed_by: vec!["user".to_owned()],
        range: "*".to_owned(),
        has: None,
    };
    let missing = crate::Trouble::MissingMods(vec![missing]);
    let mended = launcher.mend(&instance.id, &missing, &|_| {}, &cancel);
    assert!(mended.await.unwrap());
    assert!(fs::read(&path).unwrap() == one.bytes);
    assert_eq!(curse.door.asked().len(), 2);

    // Without a key nobody is asked but the person.
    let launcher = curse.launcher(None);
    fs::remove_file(&kept).unwrap();
    fs::write(&path, "broken").unwrap();
    assert!(launcher.remedy(&instance, &trouble).await.is_some());
    let (told, waits) = tokio::sync::watch::channel(None);
    let tell = |stage| {
        if let Stage::ByHand(files) = stage {
            told.send_replace(Some(files));
        }
    };
    let give = async {
        let mut waits = waits;
        let files = waits.wait_for(Option::is_some).await.unwrap().clone();
        let wanted: Vec<_> = files.unwrap().iter().map(|one| one.file.clone()).collect();
        let page = "https://www.curseforge.com/minecraft/mc-mods/theirs/download/10001";
        assert_eq!(
            (wanted[0].name.as_str(), wanted[0].page.as_str()),
            (one.name, page)
        );
        let own = curse.world.folder.path().join("theirs (1).jar");
        fs::write(&own, &one.bytes).unwrap();
        assert_eq!(launcher.take_by_hand(wanted, vec![own]).await.unwrap(), 1);
    };
    let mended = launcher.mend(&instance.id, &trouble, &tell, &cancel);
    let mended = futures_util::future::join(mended, give);
    let mended = tokio::time::timeout(Duration::from_secs(30), mended).await;
    assert!(mended.unwrap().0.unwrap());
    assert!(fs::read(&path).unwrap() == one.bytes);
    assert_eq!(curse.door.asked().len(), 2);
}

#[tokio::test]
async fn without_a_key_curseforge_is_never_asked() {
    let one = One {
        is_open: true,
        ..One::new(10_001, "open.jar")
    };
    let curse = Curse::with(vec![one.clone()], |one| Reply::ok(one.bytes.clone())).await;
    let path = curse.pack(&[10_001]);
    let (launcher, cancel) = (&curse.launcher(None), CancellationToken::new());
    let query = Query::default();
    let no = launcher.open_file(&path, &cancel).await.unwrap_err();
    assert!(matches!(no, Error::NoAccess { .. }));
    let no = launcher.search(Site::CurseForge, &query, &cancel);
    assert!(matches!(no.await, Err(Error::NoAccess { .. })));

    // A pack of another launcher's has the address of a file, or its number.
    let path = "mods/open.jar.disabled";
    let address = format!("https://edge.forgecdn.net{}", one.place());
    for urls in [vec![address], Vec::new()] {
        let piece = Piece {
            sha1: sha1(&one.bytes),
            urls,
            item: Some(Item {
                site: Site::CurseForge,
                project: "10001".to_owned(),
                version: Some("10001".to_owned()),
            }),
            ..Piece::default()
        };
        assert!(launcher.addresses(path, &piece).is_empty());
        assert!(launcher.can_get(path, &piece));
        let by_hand = piece.blocked(path);
        assert_eq!(by_hand.name, "open.jar");
        let page = "https://www.curseforge.com/projects/10001";
        assert_eq!(by_hand.page, page);
        let there = curse.launcher(Some(KEY)).addresses(path, &piece);
        assert_eq!(there, [curse.door.url(&one.place())]);
    }
    assert!(curse.api.asked().is_empty() && curse.door.asked().is_empty());
}

#[tokio::test]
async fn a_key_that_is_no_good_any_more_closes_curseforge_and_nothing_else() {
    let curse = Curse::with(vec![One::new(10_001, "open.jar")], |_| Reply::new(404, "")).await;
    let path = curse.pack(&[10_001]);
    let (launcher, cancel) = (&curse.launcher(Some("old")), CancellationToken::new());
    let query = Query::default();
    assert!(launcher.is_open(Site::CurseForge) && !launcher.refuses_key());
    for _ in 0..2 {
        let no = launcher.open_file(&path, &cancel).await.unwrap_err();
        assert!(matches!(no, Error::KeyRefused { .. }), "{no}");
        let no = launcher.search(Site::CurseForge, &query, &cancel);
        assert!(matches!(no.await, Err(Error::KeyRefused { .. })));
    }
    // Both questions about the pack may have left at once.
    assert!(curse.api.asked().len() <= 2);
    assert!(!launcher.is_open(Site::CurseForge) && launcher.refuses_key());
    let twin = [sha1(&One::new(30_003, "twin.jar").bytes)];
    let known = launcher.known(&twin, &cancel).await;
    assert_eq!(known.unwrap().len(), 1);
}

#[test]
fn files_for_servers_are_no_versions_of_a_pack() {
    let is_version = |more: Value| {
        let mut file = One::new(10_001, "Craft-1.0.zip").listed();
        let more = more.as_object().unwrap().clone();
        file.as_object_mut().unwrap().extend(more);
        serde_json::from_value::<Listed>(file).unwrap().is_version()
    };
    for own in [
        json!({}),
        json!({"isServerPack": null, "parentProjectFileId": 0}),
    ] {
        assert!(is_version(own));
    }
    for other in [
        json!({"isServerPack": true}),
        json!({"parentProjectFileId": 10_002}),
        json!({"isAvailable": false}),
    ] {
        assert!(!is_version(other));
    }
}

#[tokio::test]
async fn a_pack_says_which_of_its_files_curseforge_has_no_more() {
    let curse = Curse::with(vec![One::new(10_001, "here.jar")], |one| {
        Reply::ok(one.bytes.clone())
    })
    .await;
    let launcher = curse.launcher(Some(KEY));
    let open = async |ids: &[u32]| {
        let path = curse.pack(ids);
        let opened = launcher.open_file(&path, &CancellationToken::new()).await;
        opened.map(|pack| pack.mods())
    };
    assert_eq!(open(&[10_001]).await.unwrap(), 1);
    let gone = open(&[10_001, 20_002, 40_004]).await.unwrap_err();
    // Nobody says what their projects are called.
    let Error::Gone { files: 2, names } = gone else {
        panic!("{gone}");
    };
    assert!(names.is_empty());
}

#[test]
fn a_file_nobody_can_vouch_for_is_left_to_the_person() {
    let file = |hashes: Value, own: Value| -> Listed {
        let mut file = One::new(10_001, "a.jar").listed();
        (file["hashes"], file["fileFingerprint"]) = (hashes, own);
        serde_json::from_value(file).unwrap()
    };
    let md5 = "0123456789abcdef0123456789abcdef";
    let of = |file: &Listed| file.release(FILES).file.unwrap();
    let told = of(&file(json!([{"algo": 2, "value": md5}]), json!(255)));
    assert_eq!(
        (told.other.as_deref(), told.url.is_some()),
        (Some(md5), true)
    );
    let counted = of(&file(json!([]), json!(255)));
    assert_eq!(
        (counted.other.as_deref(), counted.url.is_some()),
        (Some("000000ff"), true)
    );
    let unknown = of(&file(json!([]), Value::Null));
    assert_eq!((unknown.other.as_deref(), unknown.url), (Some(""), None));
    // It has a name of its own in the store all the same.
    assert_eq!(unknown.sha1.len(), 40);
}

#[tokio::test]
async fn a_jar_from_nowhere_is_known_by_a_sum_of_its_own() {
    let jar = b"moru!!!";
    // What moru-core's own test has for these bytes.
    let sum = 3_042_456_682_u32;
    let file = move |id: u32, project: u32, name: &str, sha1: String| {
        json!({"id": id, "modId": project, "displayName": name, "fileName": name,
            "fileDate": "2026-01-01T00:00:00Z", "fileLength": 7, "fileFingerprint": sum,
            "hashes": [{"algo": 1, "value": sha1}], "gameVersions": ["1.21.1", "Fabric"]})
    };
    let latest = |file: u32, game: &str, kind: u32, loader: u32| json!({"fileId": file, "gameVersion": game, "releaseType": kind, "modLoader": loader});
    let api = Shop::new(move |request| {
        let said = match request.path.as_str() {
            "/fingerprints/432" => json!({"exactMatches": [
                {"file": file(10, 1, "as short a sum", "0".repeat(40))},
                {"file": file(21, 2, "put up again", sha1(jar))},
                {"file": file(20, 2, "mine 1", sha1(jar))},
            ]}),
            "/mods" => json!([{"id": 2, "name": "Mine", "classId": 6, "latestFilesIndexes": [
                latest(29, "1.21.1", 2, 4), latest(25, "1.21.1", 1, 4),
                latest(28, "1.21.1", 1, 6), latest(30, "26.1", 1, 4),
            ]}]),
            "/mods/files" => json!([file(25, 2, "mine 2", "1".repeat(40))]),
            _ => return Reply::new(404, ""),
        };
        Reply::ok(json!({"data": said}).to_string())
    })
    .await;
    // Modrinth knows none of them.
    let rest = Shop::new(|request| {
        let is_it = request.path.starts_with("/modrinth/version_files");
        Reply::new(if is_it { 200 } else { 404 }, "{}")
    })
    .await;
    let folder = tempfile::tempdir().unwrap();
    let moru = || {
        let config = Config {
            curseforge_key: Some(KEY.to_owned()),
            ..Config::new(folder.path().join("moru"), "test")
        };
        let sites = Sites {
            curseforge: api.origin.clone(),
            ..Sites::at(&rest.origin)
        };
        Launcher::with(config, Platform::here(), sites).unwrap()
    };
    let version = crate::Version {
        game: "1.21.1".to_owned(),
        loader: Some(crate::LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.16.10".to_owned(),
        }),
    };
    let instance = crate::Instance::new("Mine", &version).unwrap();
    let launcher = moru();
    launcher.save(&instance).await.unwrap();
    let mods = launcher.game_folder(&instance).join("mods");
    files::write(&mods.join("mine.jar"), jar).unwrap();
    files::write(&mods.join("nobodys.jar"), b"another").unwrap();
    let cancel = CancellationToken::new();
    let look = async |launcher: &Launcher| {
        api.asked().clear();
        let mut all = launcher.contents(&instance, Kind::Mod).await.unwrap();
        let looked = launcher.look_up(&instance, &mut all, &cancel).await;
        looked.unwrap();
        let of = |name: &str| {
            let one = all.iter().find(|one| one.path == name).unwrap();
            let item = one.item.clone().and_then(|item| item.version);
            (item, one.update.as_ref().map(|newer| newer.name.clone()))
        };
        let mine = (Some("20".to_owned()), Some("mine 2".to_owned()));
        assert_eq!(of("mods/mine.jar"), mine);
        assert_eq!(of("mods/nobodys.jar"), (None, None));
        paths(&api)
    };
    let all = ["/fingerprints/432", "/mods", "/mods/files"];
    assert_eq!(look(&launcher).await, all);
    assert!(look(&launcher).await.is_empty());
    // What they are is known the next time too, also that nobody knows one.
    assert_eq!(look(&moru()).await, all[1..]);
}
