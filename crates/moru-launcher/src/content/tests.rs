use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::fake::game::{JAVA, Shelf, World, open, put, put_json, sha1, world_with};
use crate::fake::zipped;
use crate::loader::LoaderVersion;
use crate::pack::{Piece, Pieces};
use crate::setup::Version;
use crate::sites::{Site, Sites};
use crate::{Config, Launcher};

/// A mod that says who it is and what it needs.
fn jar(id: &str, version: &str, needs: &[&str]) -> Vec<u8> {
    let needs: serde_json::Map<_, _> = needs.iter().map(|id| ((*id).into(), json!("*"))).collect();
    let about =
        json!({"id": id, "name": format!("The {id}"), "version": version, "depends": needs});
    zipped(&[("fabric.mod.json", about.to_string().as_bytes())])
}

/// A release on the site: `needs` are other projects.
fn release(
    shelf: &mut Shelf,
    id: &str,
    version: &str,
    day: u32,
    needs: &[&str],
    jar: &[u8],
) -> Value {
    let name = format!("{id}-{version}.jar");
    let file = put(shelf, &format!("/cdn/{name}"), jar);
    let needs = needs
        .iter()
        .map(|id| json!({"project_id": format!("P-{id}"), "version_id": null, "dependency_type": "required"}));
    let release = json!({
        "id": format!("V-{id}-{version}"), "project_id": format!("P-{id}"), "version_number": version,
        "version_type": "release", "game_versions": ["1.21.1"], "loaders": ["fabric"],
        "date_published": format!("2026-12-{day:02}T00:00:00Z"), "dependencies": needs.collect::<Vec<_>>(),
        "files": [{"url": file["url"], "filename": name, "primary": true, "size": file["size"],
            "hashes": {"sha1": file["sha1"]}}],
    });
    put_json(
        shelf,
        &format!("/modrinth/project/P-{id}/version"),
        &json!([release]),
    );
    release
}

struct Modded {
    world: World,
    instance: Instance,
    game: PathBuf,
}

fn on(kind: LoaderKind, version: &str, game: &str) -> Version {
    Version {
        game: game.to_owned(),
        loader: Some(LoaderVersion {
            kind,
            version: version.to_owned(),
        }),
    }
}

/// A pack of which `pieces` came from its maker; all files are there.
async fn modded(shelf: Shelf, pieces: &[(&str, &[u8])], own: &[(&str, &[u8])]) -> Modded {
    let version = on(LoaderKind::Fabric, "0.16.10", "1.21.1");
    modded_on(version, shelf, pieces, own).await
}

async fn modded_on(
    version: Version,
    shelf: Shelf,
    pieces: &[(&str, &[u8])],
    own: &[(&str, &[u8])],
) -> Modded {
    let world = open(shelf).await;
    let instance = Instance::new("Pack", &version).unwrap();
    world.launcher.save(&instance).await.unwrap();
    let game = world.launcher.game_folder(&instance);
    let mut base = Pieces::new();
    for (name, bytes) in pieces.iter().chain(own) {
        files::write(&game.join(name), bytes).unwrap();
    }
    for (name, bytes) in pieces {
        let piece = Piece {
            sha1: sha1(bytes),
            size: bytes.len() as u64,
            ..Piece::default()
        };
        files::write(&world.launcher.store().file(&piece.sha1), bytes).unwrap();
        base.insert((*name).to_owned(), piece);
    }
    let base = Base::new(None, base, Pieces::new());
    base.write(&world.launcher.home(&instance.id).unwrap())
        .unwrap();
    Modded {
        world,
        instance,
        game,
    }
}

impl Modded {
    async fn list(&self, kind: Kind) -> Vec<Content> {
        let all = self.world.launcher.contents(&self.instance, kind);
        all.await.unwrap()
    }

    fn files(&self) -> Vec<String> {
        files::all_in(&self.game)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.game.join(name)).unwrap()
    }
}

#[tokio::test]
async fn a_list_says_who_needs_whom_and_what_is_wrong() {
    let forge = zipped(&[("META-INF/mods.toml", b"[[mods]]\nmodId = \"other\"\n")]);
    let modded = modded(
        Shelf::new(),
        &[("mods/lib.jar", &jar("lib", "1", &["minecraft", "java"]))],
        &[
            ("mods/user.jar", &jar("user", "2", &["lib", "nowhere"])),
            ("mods/off.jar.disabled", &jar("off", "1", &["lib"])),
            ("mods/other.jar", &forge),
            ("mods/broken.jar", b"not a jar"),
            ("mods/readme.txt", b""),
        ],
    )
    .await;
    let all = modded.list(Kind::Mod).await;
    let of = |path: &str| all.iter().find(|one| one.path == path).unwrap();
    // Their names alone say as much.
    let launcher = &modded.world.launcher;
    assert_eq!(launcher.count_mods(&modded.instance).await.unwrap(), 5);
    assert_eq!(all.len(), 5);
    let lib = of("mods/lib.jar");
    assert_eq!((lib.name.as_str(), &lib.origin), ("The lib", &Origin::Pack));
    // Nobody who is off needs anything.
    assert_eq!(lib.needed_by, ["The user"]);
    assert_eq!(lib.problem, None);
    let user = of("mods/user.jar");
    assert_eq!(user.origin, Origin::Mine);
    let missing = Need {
        id: "nowhere".to_owned(),
        range: String::new(),
    };
    assert_eq!(user.problem, Some(Problem::Missing(vec![missing])));
    assert!(!of("mods/off.jar").is_on);
    assert_eq!(of("mods/other.jar").problem, Some(Problem::OtherLoader));
    assert_eq!(of("mods/broken.jar").problem, Some(Problem::Broken));

    let paths = ["mods/off.jar".to_owned()];
    let cancel = CancellationToken::new();
    launcher
        .switch(&modded.instance, Kind::Mod, &paths, true, &|_| {}, &cancel)
        .await
        .unwrap();
    assert!(modded.files().contains(&paths[0]));
    let removed = launcher
        .remove_contents(&modded.instance, &paths, &|_| {}, &cancel)
        .await
        .unwrap();
    assert!(!modded.files().contains(&paths[0]));
    launcher.bring_back(&removed[0]).await.unwrap();
    assert!(modded.files().contains(&paths[0]));
}

/// What is wrong with the person's mods in a pack without others.
async fn wrong(version: Version, own: &[(&str, &[u8])]) -> Vec<(String, Problem)> {
    let modded = modded_on(version, Shelf::new(), &[], own).await;
    let all = modded.list(Kind::Mod).await.into_iter();
    all.filter_map(|one| Some((one.name, one.problem?)))
        .collect()
}

fn forge_mod(id: &str, needs: &[&str]) -> String {
    let mut about = format!("[[mods]]\nmodId = \"{id}\"\ndisplayName = \"The {id}\"\n");
    for need in needs {
        about += &format!("[[dependencies.{id}]]\nmodId = \"{need}\"\nmandatory = true\n");
    }
    about
}

#[tokio::test]
async fn only_what_will_not_run_is_wrong() {
    let forge = || on(LoaderKind::Forge, "47.4.0", "1.20.1");
    let for_fabric = json!({"id": "both", "name": "${name}", "depends": {"fabric-api": "*"}});
    let for_fabric = for_fabric.to_string();
    let for_forge = forge_mod("both", &["forge", "minecraft", "mixinextras", "inside"]);
    let inside = zipped(&[("META-INF/mods.toml", forge_mod("inside", &[]).as_bytes())]);
    let jars = br#"{"jars": [{"path": "META-INF/jarjar/inside.jar"}]}"#;
    let both = zipped(&[
        ("fabric.mod.json", for_fabric.as_bytes()),
        ("META-INF/mods.toml", for_forge.as_bytes()),
        ("META-INF/jarjar/metadata.json", jars),
        ("META-INF/jarjar/inside.jar", &inside),
    ]);
    let hook = br#"{"id": "hook", "name": "Hook", "depends": {"fabricloader": "*"}}"#;
    let locator = "META-INF/services/net.minecraftforge.forgespi.locating.IModLocator";
    let hook = zipped(&[("fabric.mod.json", hook), (locator, b"hook.Locator")]);
    let user = zipped(&[("META-INF/mods.toml", forge_mod("user", &["lib"]).as_bytes())]);
    let mut own: Vec<(&str, &[u8])> = vec![
        ("mods/both.jar", &both),
        ("mods/hook.jar", &hook),
        ("mods/user.jar", &user),
    ];
    let lib = jar("lib", "1", &["fabric-api"]);
    own.push(("mods/lib.jar", &lib));
    let lib = Need {
        id: "lib".to_owned(),
        range: String::new(),
    };
    // What this loader does not load is no help to anybody either.
    assert_eq!(
        wrong(forge(), &own).await,
        [
            ("The lib".to_owned(), Problem::OtherLoader),
            ("The user".to_owned(), Problem::Missing(vec![lib])),
        ]
    );
    // This one loads what is for Fabric.
    let connector = forge_mod("connectormod", &[]);
    let connector = zipped(&[("META-INF/mods.toml", connector.as_bytes())]);
    own.push(("mods/connector.jar", &connector));
    assert_eq!(wrong(forge(), &own).await, []);
}

#[tokio::test]
async fn a_pack_has_fabric_leave_out_what_a_mod_needs() {
    let without = br#"{"version": 1, "overrides": {"user": {"-depends": {"lib": "*"}}}}"#;
    let fabric = on(LoaderKind::Fabric, "0.16.10", "1.21.1");
    let user = jar("user", "1", &["lib"]);
    let own: [(&str, &[u8]); 2] = [
        ("mods/user.jar", &user),
        ("config/fabric_loader_dependencies.json", without),
    ];
    assert_eq!(wrong(fabric.clone(), &own[..1]).await.len(), 1);
    assert_eq!(wrong(fabric, &own).await, []);
}

/// A class that Forge finds a mod by: `@Mod(modid = id)`.
fn with_mod(id: &str) -> Vec<u8> {
    let mut class = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52, 0, 9];
    for text in [
        "Main",
        "java/lang/Object",
        "RuntimeVisibleAnnotations",
        "Lnet/minecraftforge/fml/common/Mod;",
        "modid",
        id,
    ] {
        class.push(1);
        class.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
        class.extend(text.bytes());
    }
    // The classes `Main` and `Object`, of which one is the other's parent and
    // has nothing but the annotation.
    class.extend([7, 0, 1, 7, 0, 2, 0, 0x21, 0, 7, 0, 8, 0, 0, 0, 0, 0, 0]);
    class.extend([0, 1, 0, 3, 0, 0, 0, 11, 0, 1, 0, 4, 0, 1, 0, 5, b's', 0, 6]);
    class
}

#[tokio::test]
async fn a_mod_in_two_files_is_wrong_where_no_loader_chooses() {
    let twice = |names: &[&str]| -> Vec<(String, Problem)> {
        names
            .iter()
            .map(|name| ((*name).to_owned(), Problem::Twice))
            .collect()
    };
    let (one, two) = (jar("one", "1", &[]), jar("one", "2", &[]));
    let own: [(&str, &[u8]); 2] = [("mods/one-1.jar", &one), ("mods/one-2.jar", &two)];
    for (version, found) in [
        (on(LoaderKind::Fabric, "0.16.10", "1.21.1"), &[][..]),
        (on(LoaderKind::Fabric, "0.11.7", "1.16.5"), &["The one"; 2]),
        (on(LoaderKind::Quilt, "0.27.1", "1.21.1"), &["The one"; 2]),
    ] {
        assert_eq!(wrong(version, &own).await, twice(found));
    }

    // Both have the same words beside the code, and one is another mod.
    let about = br#"[{"modid": "plane", "name": "Plane"}]"#;
    let old = |id: &str| zipped(&[("mcmod.info", about), ("Main.class", &with_mod(id))]);
    let (plane, dragon) = (old("plane"), old("dragon"));
    let forge = || on(LoaderKind::Forge, "14.23.5.2860", "1.12.2");
    let own: [(&str, &[u8]); 2] = [("mods/Plane.jar", &plane), ("mods/Dragon.jar", &dragon)];
    let modded = modded_on(forge(), Shelf::new(), &[], &own).await;
    let all = modded.list(Kind::Mod).await;
    let said: Vec<_> = all
        .iter()
        .map(|one| (one.name.as_str(), one.ids.join(" "), &one.problem))
        .collect();
    assert_eq!(
        said,
        [
            ("Dragon", "dragon".to_owned(), &None),
            ("Plane", "plane".to_owned(), &None)
        ]
    );
    let own: [(&str, &[u8]); 2] = [("mods/Plane.jar", &plane), ("mods/Plane-2.jar", &plane)];
    assert_eq!(wrong(forge(), &own).await, twice(&["Plane"; 2]));
}

/// A mod with a block.
fn with_block(id: &str) -> Vec<u8> {
    let about = json!({"id": id, "name": format!("The {id}"), "version": "1"}).to_string();
    let block = format!("assets/{id}/blockstates/shaft.json");
    zipped(&[
        ("fabric.mod.json", about.as_bytes()),
        (block.as_str(), b"{}"),
    ])
}

const LEVEL: &str = "saves/World/level.dat";

/// A pack with a mod that worlds miss and one that they don't, and a world.
async fn with_world() -> Modded {
    let modded = modded(
        Shelf::new(),
        &[("mods/blocks.jar", &with_block("blocks"))],
        &[
            ("mods/look.jar", &jar("look", "1", &[])),
            (LEVEL, b"played"),
        ],
    )
    .await;
    a_moment().await;
    modded
}

/// The clock that files get their times from is a little behind.
async fn a_moment() {
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
}

fn paths(names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|name| format!("mods/{name}.jar"))
        .collect()
}

impl Modded {
    async fn turn(&self, names: &[&str], on: bool) {
        let (launcher, cancel) = (&self.world.launcher, CancellationToken::new());
        let paths = paths(names);
        let turn = launcher.switch(&self.instance, Kind::Mod, &paths, on, &|_| {}, &cancel);
        turn.await.unwrap();
    }

    async fn play(&self) {
        let level = fs::read(self.game.join(LEVEL)).unwrap();
        files::write(&self.game.join(LEVEL), &[&level[..], b" on"].concat()).unwrap();
        a_moment().await;
    }

    /// What there is in the folder with the backups.
    fn backups(&self) -> Vec<String> {
        files::all_in(&self.game.join("backups"))
    }
}

#[tokio::test]
async fn worlds_are_backed_up_before_a_mod_with_blocks_is_switched_off() {
    let modded = with_world().await;
    // Without this one no world misses anything.
    modded.turn(&["look"], false).await;
    assert_eq!(modded.backups().len(), 0);

    modded.turn(&["blocks"], false).await;
    assert_eq!(modded.backups().len(), 1);
    // Nobody has played since, so that one will do.
    modded.turn(&["blocks"], true).await;
    modded.turn(&["blocks"], false).await;
    assert_eq!(modded.backups().len(), 1);

    modded.turn(&["blocks"], true).await;
    modded.play().await;
    modded.turn(&["blocks", "look"], false).await;
    assert_eq!(modded.backups().len(), 2);
    // One that is off already takes nothing from them.
    modded.play().await;
    modded.turn(&["blocks", "look"], false).await;
    assert_eq!(modded.backups().len(), 2);

    // The same for one that a game has ended with.
    modded.turn(&["blocks"], true).await;
    let (launcher, cancel) = (&modded.world.launcher, CancellationToken::new());
    let trouble = crate::Trouble::Mod {
        id: "blocks".to_owned(),
    };
    let mended = launcher.mend(&modded.instance.id, &trouble, &|_| {}, &cancel);
    assert!(mended.await.unwrap());
    assert_eq!(modded.backups().len(), 3);
    assert!(!modded.files().contains(&"mods/blocks.jar".to_owned()));
}

#[tokio::test]
async fn mods_are_deleted_together_after_every_world_is_backed_up_and_come_back() {
    let modded = with_world().await;
    let more = modded.game.join("saves/Other/level.dat");
    files::write(&more, b"another").unwrap();
    a_moment().await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    let (before, cancel) = (modded.files(), CancellationToken::new());

    // All of them or none.
    let gone = paths(&["blocks", "nowhere"]);
    let removed = launcher.remove_contents(instance, &gone, &|_| {}, &cancel);
    assert_eq!(removed.await.unwrap_err().code(), "file");
    assert!(before.iter().all(|name| modded.files().contains(name)));
    let kept = modded.backups();
    assert_eq!(kept.len(), 2);

    let told = std::sync::Mutex::new(Vec::new());
    let tell = |stage| told.lock().unwrap().push(stage);
    let both = paths(&["blocks", "look"]);
    let removed = launcher.remove_contents(instance, &both, &tell, &cancel);
    let removed = removed.await.unwrap();
    assert_eq!(modded.list(Kind::Mod).await, []);
    // Both worlds were backed up a moment ago.
    assert_eq!((modded.backups(), told.lock().unwrap().len()), (kept, 0));
    for one in &removed {
        launcher.bring_back(one).await.unwrap();
    }
    assert!(before.iter().all(|name| modded.files().contains(name)));
}

/// A world that is said to have so many bytes and takes no room.
#[cfg(unix)]
fn stretch(modded: &Modded, bytes: u64) {
    let region = modded.game.join("saves/World/region/r.0.0.mca");
    files::write(&region, b"").unwrap();
    let file = fs::OpenOptions::new().write(true).open(&region).unwrap();
    file.set_len(bytes).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn mods_stay_when_there_is_no_room_for_the_worlds_or_somebody_stops_it() {
    use crate::Stage;

    let modded = with_world().await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    let (gone, cancel) = (paths(&["blocks", "look"]), CancellationToken::new());
    // More than any disk has.
    stretch(&modded, 1 << 43);
    let off = launcher.switch(instance, Kind::Mod, &gone, false, &|_| {}, &cancel);
    assert_eq!(off.await.unwrap_err().code(), "disk-full");
    let removed = launcher.remove_contents(instance, &gone, &|_| {}, &cancel);
    assert_eq!(removed.await.unwrap_err().code(), "disk-full");

    stretch(&modded, 1 << 30);
    let stop = |stage| {
        assert!(matches!(stage, Stage::BackingUp { .. }));
        cancel.cancel();
    };
    let removed = launcher.remove_contents(instance, &gone, &stop, &cancel);
    assert_eq!(removed.await.unwrap_err().code(), "cancelled");
    // Nothing is left of it, and nothing has changed.
    assert_eq!(modded.backups().len(), 0);
    assert!(gone.iter().all(|path| modded.files().contains(path)));
}

#[tokio::test]
async fn another_loader_leaves_mods_behind_that_worlds_would_miss() {
    let modded = with_world().await;
    let (launcher, id) = (&modded.world.launcher, &modded.instance.id);
    let cancel = CancellationToken::new();
    let change = async |kind, version: &str| {
        let version = version.to_owned();
        let loader = LoaderVersion { kind, version };
        let change = launcher.change_loader(id, loader, &|_| {}, &cancel);
        let are_kept = change.await.unwrap();
        assert_eq!(are_kept, kind == LoaderKind::Forge);
        let now = launcher.instance(id).await.unwrap();
        assert_eq!(now.loader.unwrap().kind, kind);
        modded.backups().len()
    };
    assert_eq!(change(LoaderKind::Fabric, "0.17.0").await, 0);
    // It runs Fabric's mods too.
    assert_eq!(change(LoaderKind::Quilt, "0.26.0").await, 0);
    assert_eq!(change(LoaderKind::Forge, "47.4.0").await, 1);
    let mods = modded.list(Kind::Mod).await;
    let left = |from, to| super::left_behind(&mods, "1.21.1", from, to).count();
    assert_eq!(left(LoaderKind::Fabric, LoaderKind::NeoForge), 2);
    assert_eq!(left(LoaderKind::Fabric, LoaderKind::Quilt), 0);
    // None of them runs now, so the way back takes nothing from anybody.
    modded.play().await;
    assert_eq!(change(LoaderKind::Fabric, "0.16.10").await, 1);
    assert!(mods.iter().all(|one| one.is_on));
}

#[tokio::test]
async fn what_a_mod_needs_is_there_by_the_number_of_either_site() {
    let mut shelf = world_with(JAVA, |_, _| {});
    let lib = jar("lib", "5", &[]);
    let known = release(&mut shelf, "lib", "5", 9, &[], &lib);
    let known = json!({sha1(&lib): known});
    put_json(&mut shelf, "/modrinth/version_files", &known);
    let new = json!({"id": 70, "modId": 7, "fileName": "new.jar", "fileLength": 9,
        "fileDate": "2026-12-01T00:00:00Z", "gameVersions": ["1.21.1", "Fabric"],
        "dependencies": [{"modId": 5, "relationType": 3}]});
    let new = json!({"data": [new], "pagination": {"totalCount": 1}});
    put_json(&mut shelf, "/curseforge/mods/7/files", &new);
    let modded = modded(shelf, &[("mods/lib.jar", &lib)], &[]).await;
    let (world, instance) = (&modded.world, &modded.instance);
    let config = Config {
        curseforge_key: Some("key".to_owned()),
        ..Config::new(world.folder.path().join("moru"), "test")
    };
    let platform = world.launcher.0.platform.clone();
    let launcher = Launcher::with(config, platform, Sites::at(&world.site.origin)).unwrap();
    let of = |project: &str| Item {
        site: Site::CurseForge,
        project: project.to_owned(),
        version: None,
    };
    let home = launcher.home(&instance.id).unwrap();
    let mut base = Base::read(&home).unwrap();
    base.pieces.get_mut("mods/lib.jar").unwrap().item = Some(of("5"));
    base.write(&home).unwrap();
    let cancel = CancellationToken::new();
    let offer = launcher.offer(instance, Kind::Mod, &of("7"), &cancel).await;
    // Modrinth calls it something else, and CurseForge isn't asked for it.
    assert!(offer.unwrap().unwrap().needs.is_empty());
}

#[tokio::test]
async fn an_added_mod_brings_what_it_needs_and_all_of_it_goes_back() {
    let mut shelf = world_with(JAVA, |_, _| {});
    release(
        &mut shelf,
        "new",
        "2",
        9,
        &["lib", "there"],
        &jar("new", "2", &["lib", "there"]),
    );
    release(
        &mut shelf,
        "lib",
        "5",
        9,
        &["base"],
        &jar("lib", "5", &["base"]),
    );
    release(&mut shelf, "base", "1", 9, &[], &jar("base", "1", &[]));
    // On the site it is somebody else's, in the file it is the same.
    release(&mut shelf, "there", "7", 9, &[], &jar("there", "7", &[]));
    put_json(&mut shelf, "/modrinth/version_files", &json!({}));
    let own: [(&str, &[u8]); 2] = [
        ("mods/new-1.jar", &jar("new", "1", &[])),
        ("mods/there.jar", &jar("there", "6", &[])),
    ];
    let modded = modded(shelf, &[], &own).await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    let before = modded.files();
    let cancel = CancellationToken::new();
    let project = Item {
        site: Site::Modrinth,
        project: "P-new".to_owned(),
        version: None,
    };
    let offer = launcher
        .offer(instance, Kind::Mod, &project, &cancel)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(offer.release.name, "2");
    let puts = launcher
        .add(instance, &offer, None, &|_| {}, &cancel)
        .await
        .unwrap();
    assert_eq!(
        modded.files(),
        [
            "mods/base-1.jar",
            "mods/lib-5.jar",
            "mods/new-2.jar",
            "mods/there.jar"
        ]
    );
    let names: Vec<_> = puts
        .iter()
        .map(|put| (put.name.as_str(), put.is_needed))
        .collect();
    assert_eq!(
        names,
        [("The new", false), ("The lib", true), ("The base", true)]
    );
    assert_eq!(puts[0].instead.as_ref().unwrap().version, "1");
    let all = modded.list(Kind::Mod).await;
    let new = all.iter().find(|one| one.path == "mods/new-2.jar").unwrap();
    assert_eq!(
        new.item.as_ref().unwrap().version.as_deref(),
        Some("V-new-2")
    );
    assert!(all.iter().all(|one| one.problem.is_none()));

    launcher.take_out(instance, &puts).await.unwrap();
    assert_eq!(modded.files(), before);
    assert_eq!(
        fs::read(modded.game.join("mods/new-1.jar")).unwrap(),
        own[0].1
    );
}

#[tokio::test]
async fn a_mod_of_the_packs_is_updated_alone_and_goes_back_to_the_packs() {
    let mut shelf = world_with(JAVA, |_, _| {});
    let (first, mine) = (jar("a", "1", &[]), jar("mine", "1", &[]));
    let same = jar("same", "1", &[]);
    let old = release(&mut shelf, "a", "1", 1, &[], &first);
    let new = release(&mut shelf, "a", "2", 5, &[], &jar("a", "2", &[]));
    let listed = release(&mut shelf, "same", "1", 1, &[], &same);
    put_json(
        &mut shelf,
        "/modrinth/version_files",
        &json!({sha1(&first): old, sha1(&same): listed}),
    );
    put_json(
        &mut shelf,
        "/modrinth/version_files/update",
        &json!({sha1(&first): new, sha1(&same): listed}),
    );
    let pieces: [(&str, &[u8]); 2] = [("mods/a-1.jar", &first), ("mods/same.jar", &same)];
    let modded = modded(shelf, &pieces, &[("mods/mine.jar", &mine)]).await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    let off = ["mods/a-1.jar".to_owned()];
    let cancel = CancellationToken::new();
    launcher
        .switch(instance, Kind::Mod, &off, false, &|_| {}, &cancel)
        .await
        .unwrap();
    let mut all = modded.list(Kind::Mod).await;
    launcher.look_up(instance, &mut all, &cancel).await.unwrap();
    let newer: Vec<_> = all
        .iter()
        .filter_map(|one| Some((one.path.as_str(), one.update.as_ref()?.name.as_str())))
        .collect();
    assert_eq!(newer, [("mods/a-1.jar", "2")]);

    launcher
        .update(instance, &all, &|_| {}, &cancel)
        .await
        .unwrap();
    // It was off, and stays so.
    assert_eq!(
        modded.files(),
        ["mods/a-2.jar.disabled", "mods/mine.jar", "mods/same.jar"]
    );
    let all = modded.list(Kind::Mod).await;
    let origins: Vec<_> = all.iter().map(|one| one.origin.clone()).collect();
    let changed = Origin::Changed {
        pack: "1".to_owned(),
    };
    assert_eq!(origins, [changed, Origin::Mine, Origin::Pack]);

    let back = launcher
        .back_to_pack(instance, &all[0], &|_| {}, &cancel)
        .await
        .unwrap();
    assert_eq!(back.path, "mods/a-1.jar");
    assert_eq!(modded.list(Kind::Mod).await[0].origin, Origin::Pack);
    let base = Base::read(&launcher.home(&instance.id).unwrap()).unwrap();
    assert!(base.added.is_empty());
}

#[tokio::test]
async fn what_a_mod_misses_is_found_and_what_is_only_called_so_is_not_taken() {
    let mut shelf = world_with(JAVA, |_, _| {});
    let user = jar("user", "1", &["real", "fake"]);
    // Its page says what it needs; the other one only goes by the name.
    let listed = release(&mut shelf, "user", "1", 1, &["real-thing"], &user);
    release(
        &mut shelf,
        "real-thing",
        "3",
        1,
        &[],
        &jar("real", "3", &[]),
    );
    let fake = release(&mut shelf, "f", "3", 1, &[], &jar("something", "3", &[]));
    put_json(&mut shelf, "/modrinth/project/fake/version", &json!([fake]));
    put_json(
        &mut shelf,
        "/modrinth/version_files",
        &json!({sha1(&user): listed}),
    );
    let modded = modded(shelf, &[], &[("mods/user.jar", &user)]).await;
    let cancel = CancellationToken::new();
    let puts = modded
        .world
        .launcher
        .add_missing(&modded.instance, &|_| {}, &cancel);
    let puts = puts.await.unwrap();
    assert_eq!(puts.len(), 1);
    assert_eq!(modded.files(), ["mods/real-thing-3.jar", "mods/user.jar"]);
}

#[tokio::test]
async fn what_the_pack_has_itself_is_put_back_before_anything_newer_comes() {
    let mut shelf = world_with(JAVA, |_, _| {});
    // Newer ones are to be had, and this pack was not made with them.
    for id in ["gone", "off"] {
        release(&mut shelf, id, "9", 1, &[], &jar(id, "9", &[]));
    }
    put_json(&mut shelf, "/modrinth/version_files", &json!({}));
    let (gone, off) = (jar("gone", "1", &[]), jar("off", "1", &[]));
    // Two mods are in it, and it is called like neither.
    let bag = json!({"id": "bag", "name": "The bag", "version": "1", "provides": ["gone", "in"]});
    let bag = zipped(&[("fabric.mod.json", bag.to_string().as_bytes())]);
    let pieces: &[(&str, &[u8])] = &[
        ("mods/bag-1.jar", &bag),
        ("mods/gone-1.jar", &gone),
        ("mods/off-1.jar", &off),
    ];
    let user = jar("user", "1", &["gone", "off", "in", "never"]);
    let modded = modded(shelf, pieces, &[("mods/user.jar", &user)]).await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    for name in ["mods/bag-1.jar", "mods/gone-1.jar"] {
        fs::remove_file(modded.game.join(name)).unwrap();
    }
    let (off, cancel) = (["mods/off-1.jar".to_owned()], CancellationToken::new());
    launcher
        .switch(instance, Kind::Mod, &off, false, &|_| {}, &cancel)
        .await
        .unwrap();
    let missing = |id: &str| crate::MissingMod {
        id: id.to_owned(),
        name: None,
        needed_by: vec!["user".to_owned()],
        range: "*".to_owned(),
        has: None,
    };
    let mut all = ["never", "off", "gone", "in"].map(missing);
    launcher.name_missing(instance, &mut all).await;
    let called = all.each_ref().map(crate::MissingMod::called);
    assert_eq!(called, ["never", "The off", "The gone", "in"]);

    let trouble = crate::Trouble::MissingMods(all.to_vec());
    let mended = launcher.mend(&instance.id, &trouble, &|_| {}, &cancel);
    assert!(mended.await.unwrap());
    let there = [
        "mods/bag-1.jar",
        "mods/gone-1.jar",
        "mods/off-1.jar",
        "mods/user.jar",
    ];
    assert_eq!(modded.files(), there);
    let base = Base::read(&launcher.home(&instance.id).unwrap()).unwrap();
    assert!(base.added.is_empty());
}

#[tokio::test]
async fn packs_are_told_apart_and_switched_in_the_games_own_lists() {
    let about =
        br#"{"pack": {"pack_format": 34, "description": ["\u00a7aNice ", {"text": "look"}]}}"#;
    let look: &[(&str, &[u8])] = &[("pack.mcmeta", about), ("assets/a.png", b"")];
    let data: &[(&str, &[u8])] = &[("pack.mcmeta", about), ("data/a.json", b"")];
    let options = b"resourcePacks:[\"vanilla\",\"file/Old.zip\"]\n";
    let modded = modded(
        Shelf::new(),
        &[],
        &[
            ("options.txt", options),
            ("resourcepacks/Old.zip", &zipped(look)),
            ("resourcepacks/Folder/pack.mcmeta", about),
            ("resourcepacks/notes/a.txt", b""),
            ("saves/World/level.dat", b""),
        ],
    )
    .await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    // Dropped where mods go, all at once.
    let folder = modded.world.folder.path();
    let drop = |name: &str, bytes: Vec<u8>| {
        files::write(&folder.join(name), &bytes).unwrap();
        folder.join(name)
    };
    let dropped = [
        drop("New.zip", zipped(look)),
        drop("Light.zip", zipped(&[("shaders/a.vsh", b"")])),
        drop("Recipes.zip", zipped(data)),
        drop("mod.jar", jar("mod", "1", &[])),
    ];
    let puts = launcher
        .add_files(instance, Kind::Mod, &dropped, Some("World"))
        .await
        .unwrap();
    let paths: Vec<_> = puts.iter().map(|put| put.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "resourcepacks/New.zip",
            "shaderpacks/Light.zip",
            "saves/World/datapacks/Recipes.zip",
            "mods/mod.jar"
        ]
    );
    let text = drop("notes.txt", Vec::new());
    assert!(
        launcher
            .add_files(instance, Kind::Mod, &[text], None)
            .await
            .is_err()
    );
    assert_eq!(modded.list(Kind::DataPack).await[0].name, "Recipes");

    let cancel = CancellationToken::new();
    launcher
        .switch(
            instance,
            Kind::ResourcePack,
            &["resourcepacks/New.zip".to_owned()],
            true,
            &|_| {},
            &cancel,
        )
        .await
        .unwrap();
    let packs = |all: Vec<Content>| -> Vec<(String, bool)> {
        all.into_iter().map(|one| (one.name, one.is_on)).collect()
    };
    let pack = |name: &str, is_on| (name.to_owned(), is_on);
    assert_eq!(
        packs(modded.list(Kind::ResourcePack).await),
        [pack("New", true), pack("Old", true), pack("Folder", false)]
    );
    assert_eq!(modded.list(Kind::ResourcePack).await[0].about, "Nice look");
    launcher
        .move_pack(instance, "resourcepacks/New.zip", false)
        .await
        .unwrap();
    assert!(
        modded
            .read("options.txt")
            .contains(r#"["vanilla","file/New.zip","file/Old.zip"]"#)
    );
    // One that was switched off goes back to its place.
    let [new, old] = ["resourcepacks/New.zip", "resourcepacks/Old.zip"];
    for (path, under) in [(new, None), (old, Some(new))] {
        let off = [path.to_owned()];
        let off = launcher.switch(instance, Kind::ResourcePack, &off, false, &|_| {}, &cancel);
        off.await.unwrap();
        assert!(
            !modded
                .read("options.txt")
                .contains(path.rsplit('/').next().unwrap())
        );
        launcher.lay_over(instance, path, under).await.unwrap();
        assert!(
            modded
                .read("options.txt")
                .contains(r#"["vanilla","file/New.zip","file/Old.zip"]"#)
        );
    }

    let light = ["shaderpacks/Light.zip".to_owned()];
    launcher
        .switch(instance, Kind::Shader, &light, true, &|_| {}, &cancel)
        .await
        .unwrap();
    assert!(modded.list(Kind::Shader).await[0].is_on);
    assert!(
        modded
            .read("config/iris.properties")
            .contains("shaderPack=Light.zip")
    );
    launcher
        .switch(instance, Kind::Shader, &light, false, &|_| {}, &cancel)
        .await
        .unwrap();
    assert!(!modded.list(Kind::Shader).await[0].is_on);
}

#[tokio::test]
async fn a_broken_file_is_got_once_more() {
    let mut shelf = world_with(JAVA, |_, _| {});
    let jar = jar("a", "1", &[]);
    release(&mut shelf, "a", "1", 1, &[], &jar);
    put_json(&mut shelf, "/modrinth/version_files", &json!({}));
    let modded = modded(shelf, &[], &[]).await;
    let (launcher, instance) = (&modded.world.launcher, &modded.instance);
    let cancel = CancellationToken::new();
    let project = Item {
        site: Site::Modrinth,
        project: "P-a".to_owned(),
        version: None,
    };
    let offer = launcher
        .offer(instance, Kind::Mod, &project, &cancel)
        .await
        .unwrap()
        .unwrap();
    launcher
        .add(instance, &offer, None, &|_| {}, &cancel)
        .await
        .unwrap();
    // Broken where it is, and where it came from.
    let path = modded.game.join("mods/a-1.jar");
    files::write(&path, b"broken").unwrap();
    files::write(&launcher.store().file(&sha1(&jar)), b"broken").unwrap();
    let trouble = crate::Trouble::BrokenFile { path: path.clone() };
    let remedy = launcher.remedy(instance, &trouble).await;
    assert_eq!(remedy, Some(crate::Remedy::GetAgain { path: path.clone() }));
    assert!(
        launcher
            .mend(&instance.id, &trouble, &|_| {}, &cancel)
            .await
            .unwrap()
    );
    assert_eq!(fs::read(&path).unwrap(), jar);
    // One the person put there himself is his to get.
    files::write(&modded.game.join("mods/own.jar"), b"broken").unwrap();
    let trouble = crate::Trouble::BrokenFile {
        path: modded.game.join("mods/own.jar"),
    };
    assert_eq!(launcher.remedy(instance, &trouble).await, None);
}
