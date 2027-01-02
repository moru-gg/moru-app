use serde_json::json;

use super::*;
use crate::catalog::Kind;
use crate::loader::LoaderKind;
use crate::{CancellationToken, Config};

struct Computer {
    launcher: Launcher,
    folder: tempfile::TempDir,
}

fn computer() -> Computer {
    let folder = tempfile::tempdir().unwrap();
    let launcher = Launcher::new(Config::new(folder.path().join("moru"), "test")).unwrap();
    Computer { launcher, folder }
}

impl Computer {
    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        files::write(&self.folder.path().join(name), bytes.as_ref()).unwrap();
    }

    async fn find(&self, roots: &[&str]) -> Elsewhere {
        let roots = roots.iter().map(|root| self.folder.path().join(root));
        let found = self
            .launcher
            .look_for_theirs(roots.collect(), Vec::new())
            .await;
        found.unwrap()
    }

    /// moru's list has what each of them runs, and where.
    async fn link_all(&self, found: &Elsewhere) {
        for theirs in &found.packs {
            let pack = self.launcher.link(theirs).await.unwrap();
            assert_eq!(pack.game, theirs.version.game);
            assert_eq!(pack.loader, theirs.version.loader);
            assert_eq!(self.launcher.game_folder(&pack), theirs.place.game);
        }
    }
}

fn loader(kind: LoaderKind, version: &str) -> Option<LoaderVersion> {
    Some(LoaderVersion {
        kind,
        version: version.to_owned(),
    })
}

fn prism(computer: &Computer) {
    computer.write("prism/prismlauncher.cfg", "[General]\nInstanceDir=packs\n");
    let folder = "prism/packs/RPG";
    let parts = json!({"components": [{"uid": "net.minecraft", "version": "1.20.1"},
        {"uid": "net.fabricmc.fabric-loader", "version": "0.16.10"}]});
    computer.write(&format!("{folder}/mmc-pack.json"), parts.to_string());
    computer.write(
        &format!("{folder}/instance.cfg"),
        "[General]\nname=Prominence\niconKey=rpg\nOverrideMemory=true\nMaxMemAlloc=8192\ntotalTimePlayed=3600\n\
         lastLaunchTime=1798206763595\nManagedPack=true\nManagedPackType=modrinth\nManagedPackID=EGs3lC8D\n\
         ManagedPackVersionID=yeYyzK5M\nManagedPackName=Prominence II\nManagedPackVersionName=4.2.0\n",
    );
    computer.write("prism/icons/rpg.png", b"png");
    computer.write(
        "prism/packs/instgroups.json",
        json!({"groups": {"Fights": {"instances": ["RPG"]}}}).to_string(),
    );
    let index = json!({"formatVersion": 1, "game": "minecraft", "versionId": "4.2.0", "name": "P",
        "dependencies": {}, "files": [{"path": "mods/a.jar", "hashes": {"sha1": "AB"}, "fileSize": 1,
        "downloads": ["https://cdn.modrinth.com/data/P1/versions/V1/a.jar"]}]});
    computer.write(
        &format!("{folder}/mrpack/modrinth.index.json"),
        index.to_string(),
    );
    computer.write(&format!("{folder}/.minecraft/mods/a.jar"), b"a");
    computer.write(&format!("{folder}/.minecraft/saves/World/level.dat"), b"w");
    computer.write(&format!("{folder}/.minecraft/logs/latest.log"), b"log");
}

#[tokio::test]
async fn a_pack_of_prisms_is_read_played_there_and_copied() {
    let computer = computer();
    prism(&computer);
    computer.write("prism/packs/_LAUNCHER_TEMP/readme.txt", b"");
    let found = computer.find(&["prism"]).await;
    assert_eq!((found.packs.len(), found.broken.len()), (1, 0));
    let pack = &found.packs[0];
    assert_eq!(pack.name, "Prominence");
    assert_eq!(pack.place.launcher, Other::Prism);
    assert_eq!(pack.version.loader, loader(LoaderKind::Fabric, "0.16.10"));
    assert_eq!((pack.memory_mb, pack.played), (Some(8192), 3600));
    assert_eq!(pack.last_played, Some(1_798_206_763_595));
    assert_eq!(pack.group.as_deref(), Some("Fights"));
    assert!(pack.icon.as_ref().unwrap().ends_with("icons/rpg.png"));
    let source = pack.source.as_ref().unwrap();
    assert_eq!(
        (source.site, source.version_name.as_str()),
        (Site::Modrinth, "4.2.0")
    );
    assert_eq!(
        pack.pieces["mods/a.jar"].item.as_ref().unwrap().project,
        "P1"
    );

    let theirs = files::all_in(&computer.folder.path().join("prism"));
    let launcher = &computer.launcher;
    let weight = Weight { mods: 1, bytes: 5 };
    assert_eq!(launcher.weigh(pack).await, weight);
    let linked = launcher.link(pack).await.unwrap();
    assert_eq!(launcher.game_folder(&linked), pack.place.game);
    let again = computer.find(&["prism"]).await;
    assert_eq!(again.packs[0].linked, Some(linked.id.clone()));
    // Another version of it is for its own launcher to bring.
    let cancel = CancellationToken::new();
    let copy = launcher.copy(pack, &|_| {}, &cancel).await.unwrap();
    assert_eq!(copy.place, None);
    let game = launcher.game_folder(&copy);
    assert_eq!(
        files::all_in(&game),
        ["mods/a.jar", "saves/World/level.dat"]
    );
    assert_eq!(copy.played_before, 3600);
    assert_eq!(files::all_in(&computer.folder.path().join("prism")), theirs);
    let missing = Theirs {
        place: Place {
            game: "/nowhere".into(),
            ..pack.place.clone()
        },
        ..pack.clone()
    };
    let nothing = launcher.copy(&missing, &|_| {}, &cancel).await.unwrap();
    assert!(files::all_in(&launcher.game_folder(&nothing)).is_empty());

    // Prism updates it, and moru plays what is there then.
    let parts = json!({"components": [{"uid": "net.minecraft", "version": "1.21.1"}]});
    computer.write("prism/packs/RPG/mmc-pack.json", parts.to_string());
    let mut linked = launcher.instance(&linked.id).await.unwrap();
    launcher.look_again(&mut linked).await.unwrap();
    assert_eq!((linked.game.as_str(), &linked.loader), ("1.21.1", &None));
    let kept = launcher.instance(&linked.id).await.unwrap();
    assert_eq!(kept, linked);
}

/// The game throws a resource pack for another version off its list for good,
/// unless it is marked as one.
#[tokio::test]
async fn a_resource_pack_fits_as_long_as_their_launcher_says_the_same_version() {
    let computer = computer();
    prism(&computer);
    let found = computer.find(&["prism"]).await;
    let launcher = &computer.launcher;
    let linked = launcher.link(&found.packs[0]).await.unwrap();
    let game = launcher.game_folder(&linked);
    let pack = game.join("resourcepacks/Ours");
    let metadata = moru_core::mcmeta::pack_metadata(15, "");
    files::write(&pack.join("pack.mcmeta"), metadata.as_bytes()).unwrap();
    let is_marked = async || {
        let (path, cancel) = ("resourcepacks/Ours".to_owned(), CancellationToken::new());
        for on in [false, true] {
            let paths = std::slice::from_ref(&path);
            let switched =
                launcher.switch(&linked, Kind::ResourcePack, paths, on, &|_| {}, &cancel);
            switched.await.unwrap();
        }
        let options = fs::read_to_string(game.join("options.txt")).unwrap();
        options.contains("incompatibleResourcePacks:[\"file/Ours\"]")
    };
    assert!(surely_fits(&linked, &pack) && !is_marked().await);

    // Prism brings its pack to another version, and moru's record is the old one.
    let parts = |version| json!({"components": [{"uid": "net.minecraft", "version": version}]});
    let file = "prism/packs/RPG/mmc-pack.json";
    computer.write(file, parts("1.21.1").to_string());
    assert!(!surely_fits(&linked, &pack) && is_marked().await);
    // Where nobody can be asked any more it is as uncertain.
    fs::remove_file(computer.folder.path().join(file)).unwrap();
    assert!(!surely_fits(&linked, &pack) && is_marked().await);
    computer.write(file, parts("1.20.1").to_string());
    assert!(surely_fits(&linked, &pack) && !is_marked().await);
}

#[tokio::test]
async fn prism_has_the_list_of_a_curseforge_pack_in_two_halves() {
    let computer = computer();
    let folder = "prism/instances/Craft";
    let parts = json!({"components": [{"uid": "net.minecraft", "version": "1.20.1"}]});
    computer.write(&format!("{folder}/mmc-pack.json"), parts.to_string());
    computer.write(
        &format!("{folder}/instance.cfg"),
        "name=Craft\nManagedPack=true\nManagedPackType=flame\nManagedPackID=1155431\nManagedPackVersionID=77\n",
    );
    let list = json!({"files": [{"projectID": 1, "fileID": 11, "required": true},
        {"projectID": 2, "fileID": 22, "required": false}, {"projectID": 3, "fileID": 33}]});
    let list = list.to_string();
    computer.write(&format!("{folder}/flame/manifest.json"), list);
    // Two of the pack's, one of which is off, one that is gone, and one that
    // the person has added.
    for (file, name) in [
        (11, "a.jar"),
        (22, "b.jar"),
        (33, "gone.jar"),
        (44, "mine.jar"),
    ] {
        let note = format!(
            "filename = '{name}'\nname = 'A'\nside = 'both'\n[download]\nhash = 'ABCD'\nhash-format = 'sha1'\n\
             mode = 'metadata:curseforge'\nurl = ''\n[update.curseforge]\nfile-id = {file}\nproject-id = 1\n"
        );
        computer.write(
            &format!("{folder}/minecraft/mods/.index/{file}.pw.toml"),
            note,
        );
    }
    for name in ["a.jar", "b.jar.disabled", "mine.jar"] {
        computer.write(&format!("{folder}/minecraft/mods/{name}"), b"abc");
    }
    let found = computer.find(&["prism"]).await;
    let pieces = &found.packs[0].pieces;
    let names: Vec<_> = pieces.keys().collect();
    assert_eq!(names, ["mods/a.jar", "mods/b.jar"]);
    let piece = &pieces["mods/b.jar"];
    assert_eq!((piece.sha1.as_str(), piece.size), ("abcd", 3));
    assert_eq!(piece.item.as_ref().unwrap().version.as_deref(), Some("22"));
}

#[tokio::test]
async fn a_pack_of_the_curseforge_app_has_a_list_of_its_mods() {
    let computer = computer();
    let folder = "curseforge/minecraft/Instances/Craft";
    let addon = |project: u32, file: u32, name: &str| {
        json!({"addonID": project, "fileNameOnDisk": name, "webSiteURL": "https://www.curseforge.com/m/a",
            "installedFile": {"id": file, "fileName": name, "fileLength": 3,
            "hashes": [{"type": 1, "value": "ABCD"}, {"type": 2, "value": "x"}]}})
    };
    let record = json!({
        "name": "Craft to Exile 2", "gameVersion": "1.20.1", "isMemoryOverride": true, "allocatedMemory": 10240,
        "baseModLoader": {"name": "forge-47.4.0", "minecraftVersion": "1.20.1"},
        "lastPlayed": "0001-01-01T00:00:00", "installedModpack": {"addonID": 1155431, "installedFile": {"id": 77}},
        "manifest": {"name": "Craft to Exile 2", "version": "1.2", "files": [{"projectID": 1, "fileID": 11}]},
        "installedAddons": [addon(1, 11, "a.jar"), addon(2, 22, "mine.jar")],
    });
    computer.write(
        &format!("{folder}/minecraftinstance.json"),
        format!("\u{feff}{record}"),
    );
    computer.write(&format!("{folder}/mods/a.jar"), b"a");
    computer.write(&format!("{folder}/profileImage/logo.png"), b"png");
    computer.write(
        "curseforge/minecraft/Instances/Broken/minecraftinstance.json",
        "{",
    );
    let found = computer.find(&["curseforge/minecraft"]).await;
    assert_eq!((found.packs.len(), found.broken.len()), (1, 1));
    let pack = &found.packs[0];
    assert_eq!(pack.version.loader, loader(LoaderKind::Forge, "47.4.0"));
    assert_eq!((pack.memory_mb, pack.last_played), (Some(10240), None));
    let source = pack.source.as_ref().unwrap();
    assert_eq!(source.project.as_deref(), Some("1155431"));
    assert_eq!(
        (source.version.as_deref(), source.version_name.as_str()),
        (Some("77"), "1.2")
    );
    // The pack did not bring the other one.
    let names: Vec<_> = pack.pieces.keys().collect();
    assert_eq!(names, ["mods/a.jar"]);
    let piece = &pack.pieces["mods/a.jar"];
    assert_eq!(piece.sha1, "abcd");
    assert_eq!(
        piece.page.as_deref(),
        Some("https://www.curseforge.com/m/a/download/11")
    );
    assert!(pack.icon.is_some());
    // The app's own files stay behind.
    let cancel = CancellationToken::new();
    let copy = computer
        .launcher
        .copy(pack, &|_| {}, &cancel)
        .await
        .unwrap();
    let game = computer.launcher.game_folder(&copy);
    assert_eq!(files::all_in(&game), ["mods/a.jar"]);
}

/// It is many megabytes for a large pack, and looked at each time somebody
/// comes back to moru.
#[tokio::test]
async fn what_the_curseforge_app_wrote_is_read_again_once_it_has_changed() {
    let computer = computer();
    let name = "curseforge/minecraft/Instances/Craft/minecraftinstance.json";
    let write = |called: &str| {
        let record = json!({"name": called, "gameVersion": "1.20.1"});
        computer.write(name, record.to_string());
    };
    write("One");
    let file = computer.folder.path().join(name);
    let written = fs::metadata(&file).unwrap().modified().unwrap();
    let mut known = Vec::new();
    let mut called = async || {
        let roots = vec![computer.folder.path().join("curseforge/minecraft")];
        let known_until_now = std::mem::take(&mut known);
        let found = computer.launcher.look_for_theirs(roots, known_until_now);
        known = found
            .await
            .unwrap()
            .packs
            .into_iter()
            .map(Arc::new)
            .collect();
        known[0].name.clone()
    };
    assert_eq!(called().await, "One");
    // Nobody can tell that it is another when it says nothing of that.
    write("Two");
    let touch = fs::File::options().write(true).open(&file).unwrap();
    touch.set_modified(written).unwrap();
    assert_eq!(called().await, "One");
    touch
        .set_modified(written + std::time::Duration::from_secs(1))
        .unwrap();
    assert_eq!(called().await, "Two");
    write("Three");
    assert_eq!(called().await, "Three");
}

/// Somebody looks while the app is still filling a pack, and takes it in later.
#[tokio::test]
async fn what_the_curseforge_app_got_since_then_is_the_packs_as_well() {
    let computer = computer();
    let folder = "curseforge/minecraft/Instances/Craft";
    let addon = |number: u32, name: &str| json!({"addonID": number, "fileNameOnDisk": name, "installedFile": {"id": number, "fileName": name}});
    let record = json!({"name": "Craft", "gameVersion": "1.20.1",
        "installedAddons": [addon(1, "a.jar"), addon(2, "b.jar")]});
    let name = format!("{folder}/minecraftinstance.json");
    computer.write(&name, record.to_string());
    computer.write(&format!("{folder}/mods/a.jar"), b"a");
    let found = computer.find(&["curseforge/minecraft"]).await;
    computer.write(&format!("{folder}/mods/b.jar"), b"b");
    let theirs = Theirs {
        read: Instant::now().checked_sub(JUST_READ).unwrap(),
        ..found.packs[0].clone()
    };
    let (launcher, cancel) = (&computer.launcher, CancellationToken::new());
    let linked = launcher.link(&theirs).await.unwrap();
    let copied = launcher.copy(&theirs, &|_| {}, &cancel).await.unwrap();
    for pack in [linked, copied] {
        let base = Base::read(&launcher.home(&pack.id).unwrap()).unwrap();
        let names: Vec<_> = base.pieces.keys().collect();
        assert_eq!(names, ["mods/a.jar", "mods/b.jar"]);
    }
}

/// Whatever is odd in it: a pack is the same as if all of it were held.
#[test]
fn nothing_that_counts_is_left_out_of_what_the_curseforge_app_wrote() {
    fn places(value: &Value, above: &str, all: &mut Vec<String>) {
        all.push(above.to_owned());
        let below: Vec<(String, &Value)> = match value {
            Value::Object(fields) => fields
                .iter()
                .map(|(name, one)| (name.clone(), one))
                .collect(),
            Value::Array(list) => list
                .iter()
                .enumerate()
                .map(|(at, one)| (at.to_string(), one))
                .collect(),
            _ => Vec::new(),
        };
        for (name, one) in below {
            places(one, &format!("{above}/{name}"), all);
        }
    }

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("minecraftinstance.json");
    let record = json!({
        "name": "Craft", "gameVersion": "1.20.1", "profileImagePath": path, "customAuthor": null,
        "isMemoryOverride": true, "allocatedMemory": 8192, "javaArgsOverride": "-Xmx8G -XX:+UseG1GC",
        "lastPlayed": "2026-12-20T11:00:00Z", "timePlayed": 612, "projectID": 5, "fileID": 6,
        "baseModLoader": {"name": "forge-47.4.0", "minecraftVersion": "1.20.1", "type": 1},
        "installedModpack": {"addonID": 7, "name": "A Pack", "gameID": 432,
            "thumbnailUrl": "https://a/avatars/thumbnails/1/2/256/256/3.png",
            "installedFile": {"id": 8, "displayName": "A Pack 1.2"}},
        "manifest": {"name": "The Pack", "version": "1.2", "image": "https://a/4.png",
            "files": [{"projectID": 1, "fileID": 11}, {"projectID": 2, "fileID": 12}]},
        "installedAddons": [
            {"addonID": 1, "fileNameOnDisk": "a.jar", "webSiteURL": "https://www.curseforge.com/m/a",
                "installedFile": {"id": 11, "fileName": "A.jar", "fileLength": 3, "downloadUrl": "https://a/a.jar",
                    "hashes": [{"type": 2, "value": "x"}, {"type": 1, "value": "ABCD"}],
                    "modules": [{"name": "META-INF", "fingerprint": 1.5}]}},
            {"addonID": 2, "installedFile": {"id": 12, "fileNameOnDisk": "b.jar", "fileName": "B.jar",
                "hashes": [{"algo": 1, "value": "EF"}]}},
            {"addonID": 3, "installedFile": {"id": 13, "fileName": "mine.jar"}},
        ],
    });
    let read = Instant::now();
    let told = |record: Result<Value, Error>| {
        let pack = record.map(|record| records::curseforge(folder.path(), &record));
        let pack = pack.map(|pack| pack.map(|pack| Theirs { read, ..pack }));
        format!("{pack:?}")
    };
    let same = |text: &str| {
        fs::write(&path, text).unwrap();
        let partly = partly::read(&path, records::CURSEFORGES);
        assert_eq!(told(partly), told(files::read_json(&path)), "{text}");
    };

    let text = record.to_string();
    same(&text);
    same(&format!("\u{feff}{text}"));
    same(&text.replace("\"name\":", "\"name\":\"Before\",\"name\":"));
    same(&text.replace("META-INF", "\\ud800"));
    for end in (0..text.len()).step_by(7) {
        same(&text[..end]);
    }
    let mut all = Vec::new();
    places(&record, "", &mut all);
    for place in all {
        for odd in [
            json!(null),
            json!("12"),
            json!(12),
            json!(-1.5),
            json!([]),
            json!({}),
        ] {
            let mut record = record.clone();
            *record.pointer_mut(&place).unwrap() = odd;
            same(&record.to_string());
        }
    }
}

/// As the app itself has written it, without most of its mods.
#[tokio::test]
async fn curseforge_only_says_where_the_picture_of_a_pack_is() {
    let computer = computer();
    computer.write(
        "curseforge/minecraft/Instances/Fabulously Optimized (1)/minecraftinstance.json",
        include_str!("fixtures/minecraftinstance.json"),
    );
    let found = computer.find(&["curseforge/minecraft"]).await;
    let pack = &found.packs[0];
    let source = pack.source.as_ref().unwrap();
    assert_eq!(
        (source.project.as_deref(), source.name.as_str()),
        (Some("396246"), "Fabulously Optimized")
    );
    assert_eq!(pack.icon, None);
    assert_eq!(
        pack.pictures,
        [
            "https://media.forgecdn.net/avatars/286/772/637305737753885398.png",
            "https://media.forgecdn.net/avatars/thumbnails/286/772/256/256/637305737753885398.png",
        ]
    );
}

#[test]
fn a_picture_that_moves_is_only_there_in_small() {
    let small = |name: &str| format!("https://a/avatars/thumbnails/1330/290/256/256/{name}");
    assert_eq!(
        records::large_picture(&small("638.png")).as_deref(),
        Some("https://a/avatars/1330/290/638.png")
    );
    assert_eq!(records::large_picture(&small("638_animated.gif")), None);
    assert_eq!(
        records::large_picture("https://a/avatars/1330/290/638.png"),
        None
    );
    assert_eq!(
        records::large_picture("https://a/avatars/thumbnails/1330"),
        None
    );
}

#[tokio::test]
async fn packs_of_ftb_atlauncher_and_gdlauncher_are_told_apart() {
    let computer = computer();
    let ftb = json!({"uuid": "u", "id": 125, "versionId": 100_684, "name": "FTB Evolution", "version": "1.50.0",
        "mcVersion": "1.21.1", "memory": 8192, "modLoader": "neoforge-21.1.268", "jvmArgs": "-Xmx8G -Da=b",
        "totalPlayTime": 7_200_000, "lastPlayed": 1_798_206_763_u64, "packType": 0});
    computer.write("ftb/instances/evo/instance.json", ftb.to_string());
    let half = json!({"uuid": "h", "id": 127, "versionId": 1, "name": "Half", "version": "1", "mcVersion": "1.20.1",
        "modLoader": "", "installComplete": false});
    computer.write("ftb/instances/half/instance.json", half.to_string());
    let list = json!({"targets": [], "files": [{"path": "./mods", "name": "a.jar", "sha1": "AA", "size": 1,
        "url": "https://edge/a.jar", "mirrors": ["https://ftb/a.jar"], "curseforge": {"project": 5, "file": 6}}]});
    computer.write("ftb/instances/evo/.ftbapp/version.json", list.to_string());
    let at = json!({"id": "1.12.2", "launcher": {"name": "SevTech", "version": "3.2", "maximumMemory": 6144,
    "loaderVersion": {"type": "Forge", "version": "14.23.5.2860", "rawVersion": "1.12.2-14.23.5.2860"},
    "curseForgeProject": {"id": 1}, "curseForgeFile": {"id": 2}, "lastPlayed": "2026-12-25T13:52:43Z",
    "mods": [
        {"file": "b.jar", "disabled": false, "modrinthVersion": {"id": "V", "project_id": "P",
            "files": [{"filename": "b.jar", "size": 1, "url": "https://a/b.jar", "hashes": {"sha1": "bb"}}]}},
        {"file": "c.jar", "disabled": true, "curseForgeProjectId": 7, "curseForgeFile": {"id": 8, "fileLength": 1,
            "hashes": [{"value": "00", "algo": 2}, {"value": "CC", "algo": 1}]}},
        {"file": "mine.jar", "userAdded": true},
    ]}});
    computer.write("at/instances/SevTech/instance.json", at.to_string());
    for name in ["b.jar", "c.jar.disabled", "mine.jar"] {
        computer.write(&format!("at/instances/SevTech/mods/{name}"), b"-");
    }
    let gdl = json!({"_version": "1", "name": "Optimized", "seconds_played": 60, "last_played": null,
        "modpack": {"platform": "Modrinth", "project_id": "1KVo5zza", "version_id": "TB8JallB"},
        "game_configuration": {"version": {"release": "26.3", "modloaders": [{"type": "Fabric", "version": "0.19.5"}]},
            "memory": {"min_mb": 1024, "max_mb": 4096}}});
    computer.write("gdl/instances/opt/instance.json", gdl.to_string());
    computer.write("gdl/instances/opt/instance/options.txt", b"");
    let mut begun = gdl;
    begun["game_configuration"] = json!({"global_java_args": true});
    computer.write("gdl/instances/begun/instance.json", begun.to_string());
    computer.write("gdl/instances/begun/.setup/change-pack-version.json", b"{}");
    // moru's own have a file of that name too.
    computer.write(
        "moru/i/own/instance.json",
        r#"{"format": 1, "game": "1.21.1"}"#,
    );

    let found = computer
        .find(&["ftb", "at", "gdl/instances", "moru/i"])
        .await;
    assert!(found.broken.is_empty(), "{:?}", found.broken);
    let of = |launcher| {
        let mut packs = found.packs.iter();
        packs.find(|pack| pack.place.launcher == launcher).unwrap()
    };
    assert_eq!(found.packs.len(), 3);
    let ftb = of(Other::Ftb);
    assert_eq!(ftb.version.loader, loader(LoaderKind::NeoForge, "21.1.268"));
    assert_eq!(
        (ftb.played, ftb.java_args.as_slice()),
        (7200, &["-Da=b".to_owned()][..])
    );
    assert_eq!(ftb.source.as_ref().unwrap().site, Site::Ftb);
    let piece = &ftb.pieces["mods/a.jar"];
    assert_eq!(piece.item.as_ref().unwrap().project, "5");
    assert_eq!(piece.urls, ["https://edge/a.jar", "https://ftb/a.jar"]);
    let at = of(Other::AtLauncher);
    assert_eq!(at.version.loader, loader(LoaderKind::Forge, "14.23.5.2860"));
    assert_eq!(at.last_played, Some(1_798_206_763_000));
    let pieces: Vec<_> = at
        .pieces
        .iter()
        .map(|(name, piece)| (name.as_str(), piece.sha1.as_str()))
        .collect();
    assert_eq!(pieces, [("mods/b.jar", "bb"), ("mods/c.jar", "cc")]);
    let gdl = of(Other::GdLauncher);
    assert!(gdl.place.game.ends_with("opt/instance"));
    assert_eq!((gdl.memory_mb, gdl.played), (Some(4096), 60));
    let games = [ftb, at, gdl].map(|pack| pack.version.game.as_str());
    assert_eq!(games, ["1.21.1", "1.12.2", "26.3"]);
    computer.link_all(&found).await;
}

/// The Java and the picture that are taken of a pack of each launcher whose
/// record names these.
async fn taken(java: &str, icon: &str) -> Vec<(Other, Option<PathBuf>, Option<PathBuf>)> {
    let computer = computer();
    let write = |name: &str, record: Value| computer.write(name, record.to_string());
    let parts = json!({"components": [{"uid": "net.minecraft", "version": "1.21.1"}]});
    // On Windows, too, Qt writes `/`.
    let settings = format!(
        "[General]\nOverrideJavaLocation=true\nJavaPath={}\niconKey={icon}\n",
        java.replace('\\', "/")
    );
    for root in ["prism", "mmc"] {
        write(&format!("{root}/instances/P/mmc-pack.json"), parts.clone());
        computer.write(&format!("{root}/instances/P/instance.cfg"), &settings);
        computer.write(&format!("{root}/icons/pack.png"), b"png");
        computer.write(&format!("{root}/pack.png"), b"png");
    }
    computer.write("mmc/multimc.cfg", b"");
    let ftb = json!({"mcVersion": "1.21.1", "embeddedJre": false, "jrePath": java});
    write("ftb/instances/F/instance.json", ftb);
    let at = json!({"id": "1.21.1", "launcher": {"javaPath": java}});
    write("at/instances/A/instance.json", at);
    let gdl = json!({"icon": format!("{icon}.png"), "game_configuration": {
        "version": {"release": "1.21.1"}, "java_override": {"Path": java}}});
    write("gdl/instances/G/instance.json", gdl);
    computer.write("gdl/instances/G/pack.png", b"png");
    computer.write("gdl/instances/pack.png", b"png");
    let found = computer.find(&["prism", "mmc", "ftb", "at", "gdl"]).await;
    let packs = found.packs.into_iter();
    let taken = packs.map(|pack| (pack.place.launcher, pack.java, pack.icon));
    let mut taken: Vec<_> = taken.collect();
    taken.sort();
    taken
}

/// Somebody may have been given the pack, and he only looks at it.
#[tokio::test]
async fn a_record_names_a_file_by_its_whole_way_on_this_computer() {
    use Other::*;
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("jdk-21/bin/java");
    files::write(&file, b"").unwrap();
    let java = file.to_str().unwrap();
    let mut launchers = Vec::new();
    for (launcher, own, icon) in taken(java, "pack").await {
        assert_eq!(own.as_ref(), Some(&file), "{launcher:?}");
        let has_picture = matches!(launcher, Prism | MultiMc | GdLauncher);
        assert_eq!(icon.is_some(), has_picture, "{launcher:?}");
        launchers.push(launcher);
    }
    assert_eq!(launchers, [Prism, MultiMc, Ftb, AtLauncher, GdLauncher]);

    // Both are there: the one from where the program runs, and the other one
    // where a computer stands before a folder.
    let others = ["Cargo.toml", &format!("/{java}")];
    for other in others {
        assert!(Path::new(other).is_file() || cfg!(windows));
        for (launcher, own, icon) in taken(other, "../pack").await {
            assert_eq!((own, icon), (None, None), "{launcher:?}");
        }
    }
    for (named, is_taken) in [(java, true), (others[0], false), (others[1], false)] {
        let computer = computer();
        let record = json!({"gameVersion": "1.21.1", "profileImagePath": named});
        let place = "app/Instances/C/minecraftinstance.json";
        computer.write(place, record.to_string());
        let found = computer.find(&["app"]).await;
        assert_eq!(found.packs[0].icon.is_some(), is_taken, "{named}");
    }
}

#[tokio::test]
async fn modrinths_database_is_read_in_its_old_and_its_new_shape() {
    let computer = computer();
    let make = |root: &str, words: &str| {
        let root = computer.folder.path().join(root);
        fs::create_dir_all(root.join("profiles/Pack #1/mods")).unwrap();
        let database = rusqlite::Connection::open(root.join("app.db")).unwrap();
        let mode = database.query_row("PRAGMA journal_mode = wal", [], |_| Ok(()));
        mode.unwrap();
        database.execute_batch(words).unwrap();
        database
    };
    let old = "CREATE TABLE settings (custom_dir TEXT); INSERT INTO settings VALUES (NULL);
        CREATE TABLE profiles (path, name, icon_path, last_played, submitted_time_played, recent_time_played,
            game_version, mod_loader, mod_loader_version, linked_project_id, linked_version_id);
        INSERT INTO profiles VALUES ('Pack #1', 'Old', NULL, 1798206763, 50, 10, '1.21.1', 'neoforge', '21.1.1', 'P', 'V'),
            ('gone', 'Gone', NULL, NULL, 0, 0, '1.21.1', 'vanilla', NULL, NULL, NULL);";
    drop(make("old", old));
    let new =
        "CREATE TABLE instances (id, path, name, icon_path, applied_content_set_id, last_played,
            submitted_time_played, recent_time_played);
        CREATE TABLE instance_content_sets (id, game_version, loader, loader_version);
        CREATE TABLE instance_links (instance_id, modrinth_project_id, modrinth_version_id);
        INSERT INTO instances VALUES ('i', 'Pack #1', 'New', NULL, 'c', NULL, 0, 0);
        INSERT INTO instance_content_sets VALUES ('c', '26.4.1', 'vanilla', NULL);";
    // The app is open.
    let _open = make("new one", new);
    let before = files::all_in(computer.folder.path());
    let found = computer.find(&["old", "new one", "nowhere"]).await;
    assert!(found.broken.is_empty(), "{:?}", found.broken);
    let names: Vec<_> = found.packs.iter().map(|pack| pack.name.as_str()).collect();
    assert_eq!(names, ["Old", "New"]);
    let old = &found.packs[0];
    assert_eq!(old.version.loader, loader(LoaderKind::NeoForge, "21.1.1"));
    assert_eq!((old.played, old.last_played), (60, Some(1_798_206_763_000)));
    assert_eq!(old.source.as_ref().unwrap().project.as_deref(), Some("P"));
    assert_eq!(found.packs[1].version, Version::vanilla("26.4.1"));
    let inherited = computer.find(&["old/profiles", "new one/profiles"]).await;
    assert!(inherited.broken.is_empty(), "{:?}", inherited.broken);
    assert_eq!(
        inherited
            .packs
            .iter()
            .map(|pack| (&pack.name, &pack.place))
            .collect::<Vec<_>>(),
        found
            .packs
            .iter()
            .map(|pack| (&pack.name, &pack.place))
            .collect::<Vec<_>>(),
    );
    assert_eq!(files::all_in(computer.folder.path()), before);
    computer.link_all(&found).await;
}

/// Each of them hands on what the pack it has installed says.
#[tokio::test]
async fn a_pack_of_another_launcher_runs_on_a_version_of_the_game_and_its_loader() {
    for (game, version, is_one) in [
        ("1.20.1", "0.16.10", true),
        ("1.20.1", "0.16.10/../../a", false),
        ("#/../../../a", "0.16.10", false),
    ] {
        let computer = computer();
        let write = |name: &str, record: Value| computer.write(name, record.to_string());
        let parts = json!({"components": [{"uid": "net.minecraft", "version": game},
            {"uid": "net.fabricmc.fabric-loader", "version": version}]});
        write("prism/instances/A/mmc-pack.json", parts);
        let cf = json!({"gameVersion": game, "baseModLoader": {"name": format!("fabric-{version}-{game}")}});
        write("cf/Instances/A/minecraftinstance.json", cf);
        let ftb =
            json!({"mcVersion": game, "modLoader": format!("fabric-loader-{version}-{game}")});
        write("ftb/instances/A/instance.json", ftb);
        let at = json!({"id": game, "launcher": {"loaderVersion": {"type": "Fabric", "version": version}}});
        write("at/instances/A/instance.json", at);
        let gdl = json!({"game_configuration": {"version": {"release": game,
            "modloaders": [{"type": "Fabric", "version": version}]}}});
        write("gdl/instances/A/instance.json", gdl);
        let found = computer.find(&["prism", "cf", "ftb", "at", "gdl"]).await;
        let (packs, broken) = if is_one { (5, 0) } else { (0, 5) };
        assert_eq!((found.packs.len(), found.broken.len()), (packs, broken));
        for pack in found.packs {
            assert_eq!(pack.version.loader, loader(LoaderKind::Fabric, version));
        }
    }
}

#[test]
fn a_loader_is_read_out_of_the_name_of_a_version() {
    let read = |id| loader_of_id(id, "1.20.1");
    assert_eq!(
        read("1.20.1-forge-47.4.0"),
        loader(LoaderKind::Forge, "47.4.0")
    );
    assert_eq!(
        read("fabric-loader-0.16.10-1.20.1"),
        loader(LoaderKind::Fabric, "0.16.10")
    );
    assert_eq!(
        read("neoforge-47.1.106"),
        loader(LoaderKind::NeoForge, "47.1.106")
    );
    assert_eq!(read("1.20.1"), None);
}
