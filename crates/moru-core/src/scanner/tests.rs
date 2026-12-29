use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::*;
use crate::archive::{Archive, NewMember, write_zip};

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn zip(path: &Path, members: &[(&str, &str)]) {
    let members: Vec<NewMember<'_>> = members
        .iter()
        .map(|(name, data)| NewMember {
            name,
            data: data.as_bytes(),
            deflate: false,
        })
        .collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, write_zip(&members).unwrap()).unwrap();
}

fn scan(modpack: &Path, blacklist: &[&str]) -> ScanResult {
    let blacklist: Vec<String> = blacklist.iter().map(|s| (*s).to_owned()).collect();
    scan_modpack(modpack, "en_us", "ko_kr", &blacklist).unwrap()
}

fn namespaces(result: &ScanResult, mods_only: bool) -> BTreeSet<String> {
    result
        .translation_files
        .iter()
        .filter(|file| !mods_only || file.file_type == "mod")
        .filter_map(|file| {
            let parts: Vec<&str> = file.input_path.split('/').collect();
            let index = parts.iter().position(|&part| part == "assets")?;
            parts.get(index + 1).map(|&ns| ns.to_owned())
        })
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn name(path: &str) -> &str {
    handlers::file_name(path)
}

const LANG: &str = r#"{"smoke.key": "Hello"}"#;

#[test]
fn loose_packs_found_in_every_pack_root() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let mut expected = BTreeSet::new();
    for (rel_root, file_type) in PACK_ROOTS {
        if file_type != "resourcepacks" {
            continue;
        }
        let namespace = rel_root.replace('/', "_");
        write(
            &modpack
                .join(rel_root)
                .join(format!("Pack/assets/{namespace}/lang/en_us.json")),
            LANG,
        );
        expected.insert(namespace);
    }
    assert_eq!(namespaces(&scan(&modpack, &[]), false), expected);
}

#[test]
fn zipped_packs_are_read_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    zip(
        &modpack.join("openloader/resources/Pack.zip"),
        &[
            ("assets/fromopenloader/lang/en_us.json", LANG),
            (".hidden/assets/x/lang/en_us.json", LANG),
        ],
    );
    zip(
        &modpack.join("paxi/resourcepacks/Pack.zip"),
        &[("assets/frompaxi/lang/en_us.json", LANG)],
    );
    let result = scan(&modpack, &[]);
    let paths: Vec<&str> = result
        .translation_files
        .iter()
        .map(|f| f.input_path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "openloader/resources/Pack.zip!/assets/fromopenloader/lang/en_us.json",
            "paxi/resourcepacks/Pack.zip!/assets/frompaxi/lang/en_us.json",
        ]
    );
    for file in &result.translation_files {
        assert_eq!(file.file_type, "resourcepacks");
        assert_eq!(file.entries.as_ref().unwrap()["smoke.key"], "Hello");
    }
}

fn paths(result: &ScanResult) -> Vec<&str> {
    let files = result.translation_files.iter();
    files.map(|file| file.input_path.as_str()).collect()
}

/// Global Packs has its packs in the folders of its config, each of which may
/// be a pack itself. A zipped data pack is read like an unpacked one.
#[test]
fn packs_are_read_wherever_global_packs_looks_for_them() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    const POWER: &str = "data/trail/powers/swift.json";
    write(
        &modpack.join("config/global_packs.toml"),
        "[datapacks]\nrequired = [\"datapacks/\", \"own/\", \"../outside/\"]\noptional = [\"datapacks/extra/\"]\n",
    );
    for pack in ["own/One", "global_packs/required_data/Two", "own"] {
        write(
            &modpack.join(pack).join(POWER),
            r#"{"name": "Swift", "description": "Runs"}"#,
        );
    }
    for pack in [
        "datapacks/extra/Three.zip",
        "own/Four.zip",
        "unknown/Five.zip",
    ] {
        zip(
            &modpack.join(pack),
            &[
                (POWER, r#"{"name": "Swift"}"#),
                ("data/trail/recipe/a.json", "{}"),
                ("assets/trail/lang/en_us.json", LANG),
            ],
        );
    }
    let result = scan(modpack, &[]);
    assert_eq!(
        paths(&result).into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "global_packs/required_data/Two/data/trail/powers/swift.json",
            "own/data/trail/powers/swift.json",
            "own/One/data/trail/powers/swift.json",
            "own/Four.zip!/data/trail/powers/swift.json",
            "datapacks/extra/Three.zip!/data/trail/powers/swift.json",
        ])
    );
    assert_eq!(result.source_only_files.len(), 5);
}

/// `kubegroovy/assets` lies over the mods as `kubejs/assets` does.
#[test]
fn a_script_mods_own_language_files_count_for_every_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/lantern.jar"),
        &[(
            "assets/lantern/lang/en_us.json",
            r#"{"a": "Lamp", "b": "Oil"}"#,
        )],
    );
    write(
        &modpack.join("kubegroovy/assets/lantern/lang/ko_kr.json"),
        r#"{"a": "등불"}"#,
    );
    write(
        &modpack.join("kubegroovy/assets/pack/lang/en_us.json"),
        r#"{"pack.title": "The Pack"}"#,
    );
    let result = scan(modpack, &[]);
    let mods = pair_for(&result, "mods/lantern.jar!/assets/lantern/lang/en_us.json");
    assert_eq!(result.target_entries(mods)["a"], "등불");
    pair_for(&result, "kubegroovy/assets/pack/lang/en_us.json");
}

/// The mods a mod brings in its own jar.
#[test]
fn language_files_of_jars_in_a_jar_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let jar = |members: &[(&str, &str)]| {
        let path = tmp.path().join("nested.jar");
        zip(&path, members);
        std::fs::read(path).unwrap()
    };
    let wick = jar(&[
        (
            "assets/wick/lang/en_us.json",
            r#"{"item.wick.wick": "Wick"}"#,
        ),
        (
            "assets/wick/lang/ko_kr.json",
            r#"{"item.wick.wick": "심지"}"#,
        ),
        (
            "assets/wick/lang/de_de.json",
            r#"{"item.wick.wick": "Docht"}"#,
        ),
        ("data/wick/advancement/a.json", "{}"),
    ]);
    let tags = jar(&[(
        "assets/c/lang/en_us.json",
        r#"{"tag.item.c.ingots": "Ingots"}"#,
    )]);
    pack(
        &modpack.join("mods/lantern.jar"),
        &[
            ("assets/lantern/lang/en_us.json", LANG.as_bytes()),
            ("META-INF/jarjar/wick-1.2.jar", &wick),
            ("META-INF/jars/tags.jar", &tags),
        ],
    );
    let cache = tempfile::tempdir().unwrap();
    let options = ScanOptions {
        cache_dir: Some(cache.path().to_owned()),
    };
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let (first, _) = scanner.scan_with(modpack, &options).unwrap();
    let (result, timings) = scanner.scan_with(modpack, &options).unwrap();
    assert_eq!((timings.archives_cached, &result), (1, &first));

    let inside = "mods/lantern.jar!/META-INF/jarjar/wick-1.2.jar!/assets/wick/lang";
    assert_eq!(
        paths(&result),
        [
            "mods/lantern.jar!/assets/lantern/lang/en_us.json".to_owned(),
            format!("{inside}/en_us.json"),
            format!("{inside}/ko_kr.json"),
            // Recipe viewers say what a tag is called.
            "mods/lantern.jar!/META-INF/jars/tags.jar!/assets/c/lang/en_us.json".to_owned(),
        ]
    );
    let source = format!("{inside}/en_us.json");
    let pair = pair_for(&result, &source);
    assert_eq!(
        result
            .source_entries(pair)
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        [("item.wick.wick".to_owned(), "Wick".to_owned())]
    );
    assert_eq!(result.target_entries(pair)["item.wick.wick"], "심지");
    assert_eq!(result.source_file(pair).category, "Mod: Wick");
    let text = crate::archive::read_path(modpack, &source).unwrap();
    assert!(String::from_utf8(text).unwrap().contains("Wick"));
}

/// Of a pack that works, a player misses nothing in most of what can't be read.
#[test]
fn only_a_file_somebody_would_read_counts_as_unread() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let chest =
        |name: &str| format!(r#"{{"pools": [{{"entries": [{{"functions": [{name}]}}]}}]}}"#);
    let named = r#"{"function": "minecraft:set_name", "name": "Old
Sword"},,"#;
    zip(
        &modpack.join("mods/tower-1.0.jar"),
        &[
            (
                "fabric.mod.json",
                r#"{"schemaVersion": 1, "id": "tower", "version": "1.0", "name": "Old Tower"}"#,
            ),
            ("assets/tower/lang/en_us.json", r#"{"tower.name": "Tower"}"#),
            (
                "assets/tower/lang/pt_br.json",
                r#"{"tower.name": "Torre" "x": 1}"#,
            ),
            (
                "assets/tower/lang/ko_kr.json",
                r#"{"tower.name": "탑" "x": 1}"#,
            ),
            ("assets/empty/lang/en_us.json", " \n"),
            ("data/tower/origins/placeholder.txt", "Keeps the folder"),
            ("data/tower/loot_tables/chests/loose.json", &chest(named)),
            (
                "data/tower/loot_tables/chests/broken.json",
                r#"{"pools": [{"rolls" 1}]}"#,
            ),
        ],
    );
    write(
        &modpack.join("kubejs/assets/tconstruct/book/encyclopedia/sections/tools.json"),
        r#"[{"name": "pickaxe", "type": "mantle:text", "data": "tools/pickaxe.json"}]"#,
    );
    let result = scan(modpack, &[]);
    let unread: Vec<_> = result
        .unread()
        .map(|(file, _, name)| (file.input_path.as_str(), name))
        .collect();
    assert_eq!(
        unread,
        [(
            "mods/tower-1.0.jar!/data/tower/loot_tables/chests/broken.json",
            Some("Old Tower")
        )]
    );
    let loose = pair_for(
        &result,
        "mods/tower-1.0.jar!/data/tower/loot_tables/chests/loose.json",
    );
    let texts = result.source_entries(loose).unwrap();
    assert_eq!(texts.values().collect::<Vec<_>>(), ["Old\nSword"]);
}

/// The game takes the newest of several copies of a mod: the one the pack has
/// by itself, not what another mod brought along.
#[test]
fn a_mods_own_jar_owns_its_lines_and_not_the_copy_in_another() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let old = tmp.path().join("old.jar");
    zip(
        &old,
        &[
            (
                "assets/wick/lang/en_us.json",
                r#"{"a": "Wick", "old": "Gone"}"#,
            ),
            ("assets/wick/lang/ko_kr.json", r#"{"a": "옛 심지"}"#),
        ],
    );
    let old = fs::read(old).unwrap();
    for name in ["a-lantern.jar", "z-lantern.jar"] {
        pack(
            &modpack.join("mods").join(name),
            &[("META-INF/jars/wick.jar", &old)],
        );
    }
    zip(
        &modpack.join("mods/wick.jar"),
        &[
            (
                "assets/wick/lang/en_us.json",
                r#"{"a": "Wick", "b": "Oil"}"#,
            ),
            ("assets/wick/lang/ko_kr.json", r#"{"a": "심지"}"#),
        ],
    );
    let result = scan(modpack, &[]);
    let lines = |path: &str| {
        let pair = pair_for(&result, path);
        let source = result.source_entries(pair).unwrap();
        (
            source.into_keys().collect::<Vec<_>>(),
            result.target_entries(pair),
        )
    };
    let (own, target) = lines("mods/wick.jar!/assets/wick/lang/en_us.json");
    assert_eq!(own, ["a", "b"]);
    assert_eq!(target["a"], "심지");
    let copy = |jar: &str| {
        lines(&format!(
            "mods/{jar}!/META-INF/jars/wick.jar!/assets/wick/lang/en_us.json"
        ))
        .0
    };
    assert_eq!(copy("a-lantern.jar"), ["old"]);
    assert_eq!(copy("z-lantern.jar"), Vec::<String>::new());
}

/// Apotheosis has pages in a folder called like the one of a mod's recipes.
#[test]
fn a_books_pages_are_read_whatever_their_folder_is_called() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let page = "data/apotheosis/patchouli_books/chronicle/en_us/entries/recipes/a.json";
    zip(
        &modpack.join("mods/apotheosis.jar"),
        &[
            (page, r#"{"name": "Haste"}"#),
            (
                "data/apotheosis/recipes/patchouli_books/b.json",
                r#"{"name": "No page"}"#,
            ),
        ],
    );
    assert_eq!(
        paths(&scan(modpack, &[])),
        [format!("mods/apotheosis.jar!/{page}")]
    );
}

#[test]
fn roman_numeral_chapters_all_survive_pairing() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let names = ["act_0", "act_i", "act_ii", "act_iii", "act_iv", "act_v"];
    for chapter in names {
        write(
            &modpack.join(format!("config/ftbquests/quests/chapters/{chapter}.snbt")),
            &format!("{{\n\tfilename: \"{chapter}\"\n}}\n"),
        );
    }
    let result = scan(&modpack, &[]);
    let found: BTreeSet<String> = result
        .all_translation_pairs()
        .map(|pair| name(&pair.source_path).to_owned())
        .collect();
    assert_eq!(
        found,
        names
            .iter()
            .map(|chapter| format!("{chapter}.snbt"))
            .collect()
    );
}

#[test]
fn base_path_keeps_roman_numeral_files_distinct() {
    assert_ne!(
        base_path("config/ftbquests/quests/chapters/act_ii.snbt"),
        base_path("config/ftbquests/quests/chapters/act_iv.snbt")
    );
    assert_eq!(
        base_path("assets/mod/lang/en_us.json"),
        base_path("assets/mod/lang/ko_kr.json")
    );
    assert_eq!(
        base_path("patchouli_books/almanac/en_us/entries/apple.json"),
        base_path("patchouli_books/almanac/ko_kr/entries/apple.json")
    );
    assert_eq!(
        base_path("config/foo_en_us.json"),
        base_path("config/foo_ko_kr.json")
    );
}

#[test]
fn locale_classification_ignores_mid_word_chunks() {
    assert!(!path_has_locale("config/quests/tako_kraken.json", "ko_kr"));
    assert!(!path_has_locale("config/chapters/act_ii.snbt", "ct_ii"));
    assert!(path_has_locale("assets/mod/lang/ko_kr.json", "ko_kr"));
    assert!(path_has_locale("books/guide/ko_kr/page.json", "ko_kr"));
    assert!(path_has_locale("config/foo_ko_kr.json", "ko_kr"));
}

#[test]
fn lang_pairing_still_works_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let lang = modpack.join("kubejs/assets/testmod/lang");
    write(&lang.join("en_us.json"), r#"{"item.testmod.gem": "Gem"}"#);
    write(&lang.join("ko_kr.json"), r#"{"item.testmod.gem": "보석"}"#);
    let result = scan(&modpack, &[]);
    assert_eq!(result.total_paired, 1);
    let pair = &result.paired_files[0];
    assert_eq!(pair.source_path, "kubejs/assets/testmod/lang/en_us.json");
    assert_eq!(
        pair.target_path.as_deref(),
        Some("kubejs/assets/testmod/lang/ko_kr.json")
    );
    assert_eq!(
        (pair.namespace.as_str(), pair.mod_id.as_str()),
        ("testmod", "testmod")
    );
}

#[test]
fn language_slots_pair_regionless_and_script_locales_without_renaming_a_namespace() {
    let tmp = tempfile::tempdir().unwrap();
    let lang = tmp.path().join("kubejs/assets/bar/lang");
    for locale in ["bar", "be_latn", "tok", "en_us"] {
        write(&lang.join(format!("{locale}.json")), LANG);
    }
    let result = Scanner::new("bar", "be_latn", &[])
        .scan(tmp.path())
        .unwrap();
    assert_eq!(
        (
            result.total_source_files,
            result.total_target_files,
            result.total_paired
        ),
        (1, 1, 1)
    );
    let pair = &result.paired_files[0];
    assert_eq!(pair.source_path, "kubejs/assets/bar/lang/bar.json");
    let expected = "kubejs/assets/bar/lang/be_latn.json";
    assert_eq!(pair.target_path.as_deref(), Some(expected));
    assert_eq!(
        crate::output::replace_locale_in_path(&pair.source_path, "bar", "be_latn", true),
        expected
    );
}

#[test]
fn file_hashes_cover_the_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    write(&modpack.join("kubejs/assets/a/lang/en_us.json"), LANG);
    let result = scan(&modpack, &[]);
    assert_eq!(result.translation_files[0].hash, xxh3_64(LANG.as_bytes()));
}

fn mod_jar(path: &Path, mod_id: Option<&str>, metadata: &str, namespace: Option<&str>) {
    let namespace = namespace.or(mod_id).unwrap_or("anon");
    let lang = format!(r#"{{"item.{namespace}.thing": "Thing"}}"#);
    let lang_name = format!("assets/{namespace}/lang/en_us.json");
    let mut members = vec![(lang_name.as_str(), lang.as_str())];
    let meta;
    if let Some(id) = mod_id {
        meta = match metadata {
            "forge" => (
                "META-INF/mods.toml",
                format!("modLoader=\"javafml\"\n[[mods]]\nmodId=\"{id}\"\nversion=\"1.0\"\n"),
            ),
            "neoforge" => (
                "META-INF/neoforge.mods.toml",
                format!("[[mods]]\nmodId=\"{id}\"\n"),
            ),
            "flat_toml" => ("META-INF/mods.toml", format!("modId=\"{id}\"\n")),
            "fabric" => (
                "fabric.mod.json",
                format!(r#"{{"id": "{id}", "version": "1"}}"#),
            ),
            "quilt" => (
                "quilt.mod.json",
                format!(r#"{{"quilt_loader": {{"id": "{id}"}}}}"#),
            ),
            "legacy" => (
                "mcmod.info",
                format!(r#"[{{"modid": "{id}", "name": "{id}"}}]"#),
            ),
            other => panic!("unknown metadata flavour {other}"),
        };
        members.push((meta.0, meta.1.as_str()));
    }
    zip(path, &members);
}

/// A line break in a string, and the list of an old mod inside an object.
#[test]
fn a_mod_is_known_by_what_its_loader_reads() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("lantern.jar");
    for (file, about) in [
        (
            "fabric.mod.json",
            "{\"id\": \"lantern\", \"name\": \"Lantern\", \"description\": \"Lights\nthe way\"}",
        ),
        (
            "quilt.mod.json",
            "{\"quilt_loader\": {\"id\": \"lantern\", \"metadata\": {\"name\": \"Lantern\", \
             \"description\": \"Lights\nthe way\"}}}",
        ),
        (
            "mcmod.info",
            "{\"modListVersion\": 2, \"modList\": [{\"modid\": \"lantern\", \"name\": \"Lantern\", \
             \"description\": \"Lights\nthe way\"}]}",
        ),
    ] {
        zip(&path, &[(file, about)]);
        let mut jar = Archive::open(&path).unwrap();
        let named = BTreeMap::from([("lantern".to_owned(), Some("Lantern".to_owned()))]);
        assert_eq!(declared_mods(&mut jar), named, "{file}");
        let declared = code_text::declared_mod(&mut jar);
        assert_eq!(declared, Some(("lantern".to_owned(), None)), "{file}");
    }
}

#[test]
fn no_blacklist_scans_every_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    mod_jar(
        &modpack.join("mods/jade-1.20.1-forge.jar"),
        Some("jade"),
        "forge",
        None,
    );
    mod_jar(
        &modpack.join("mods/content-mod.jar"),
        Some("contentmod"),
        "forge",
        None,
    );
    let result = scan(&modpack, &[]);
    assert_eq!(namespaces(&result, true), set(&["jade", "contentmod"]));
    assert!(result.excluded_mods.is_empty());
    assert!(
        result
            .file("mods/content-mod.jar!/assets/contentmod/lang/en_us.json")
            .is_some()
    );
}

#[test]
fn blacklisted_mod_contributes_no_files() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    mod_jar(
        &modpack.join("mods/jade-1.20.1-forge-11.6.1.jar"),
        Some("jade"),
        "forge",
        None,
    );
    mod_jar(
        &modpack.join("mods/content-mod.jar"),
        Some("contentmod"),
        "forge",
        None,
    );
    let result = scan(&modpack, &["jade"]);
    assert_eq!(namespaces(&result, true), set(&["contentmod"]));
    assert_eq!(
        result.excluded_mods,
        [ExcludedMod {
            mod_id: "jade".to_owned(),
            jar_name: "jade-1.20.1-forge-11.6.1.jar".to_owned()
        }]
    );
}

#[test]
fn matching_follows_the_declared_id_not_the_file_name() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    mod_jar(
        &modpack.join("mods/Jade-1.20.1-forge-11.6.1.jar"),
        Some("jade"),
        "forge",
        Some("jade"),
    );
    mod_jar(
        &modpack.join("mods/jade_1.20.1.jar"),
        Some("jade"),
        "forge",
        Some("jade2"),
    );
    mod_jar(
        &modpack.join("mods/jade-addons-forge.jar"),
        Some("jadeaddons"),
        "forge",
        None,
    );
    let result = scan(&modpack, &["jade"]);
    let excluded: BTreeSet<String> = result
        .excluded_mods
        .iter()
        .map(|m| m.jar_name.clone())
        .collect();
    assert_eq!(
        excluded,
        set(&["Jade-1.20.1-forge-11.6.1.jar", "jade_1.20.1.jar"])
    );
    assert_eq!(namespaces(&result, true), set(&["jadeaddons"]));
}

#[test]
fn every_loader_metadata_flavour_is_read() {
    for metadata in [
        "forge",
        "neoforge",
        "flat_toml",
        "fabric",
        "quilt",
        "legacy",
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let modpack = tmp.path().join("modpack");
        mod_jar(
            &modpack.join("mods/opt.jar"),
            Some("modernfix"),
            metadata,
            None,
        );
        let result = scan(&modpack, &["modernfix"]);
        let ids: Vec<&str> = result
            .excluded_mods
            .iter()
            .map(|m| m.mod_id.as_str())
            .collect();
        assert_eq!(ids, ["modernfix"], "{metadata}");
    }
}

#[test]
fn metadata_less_jar_falls_back_to_asset_namespace_and_spelling_is_relaxed() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    mod_jar(
        &modpack.join("mods/bare.jar"),
        None,
        "forge",
        Some("clumps"),
    );
    mod_jar(
        &modpack.join("mods/ec.jar"),
        Some("entityculling"),
        "fabric",
        None,
    );
    mod_jar(
        &modpack.join("mods/sdl.jar"),
        Some("sodiumdynamiclights"),
        "fabric",
        None,
    );
    let result = scan(&modpack, &["clumps", "Entity Culling", "sodium"]);
    let ids: BTreeSet<String> = result
        .excluded_mods
        .iter()
        .map(|m| m.mod_id.clone())
        .collect();
    assert_eq!(ids, set(&["clumps", "entityculling"]));
    assert_eq!(namespaces(&result, true), set(&["sodiumdynamiclights"]));
}

/// It lies among the mods of every pack that it shows a translation in.
#[test]
fn the_mod_that_shows_the_translations_is_not_translated() {
    let dir = tempfile::tempdir().unwrap();
    let modpack = dir.path().join("pack");
    for id in ["mangchi", "create"] {
        let jar = modpack.join(format!("mods/{id}.jar"));
        mod_jar(&jar, Some(id), "fabric", None);
    }
    let result = scan(&modpack, &[]);
    assert_eq!(namespaces(&result, true), set(&["create"]));
    assert_eq!(result.mods.len(), 1);
}

#[test]
fn normalize_keeps_distinct_ids_distinct() {
    assert_eq!(
        normalize_mod_id("Entity Culling"),
        normalize_mod_id("entityculling")
    );
    assert_eq!(
        normalize_mod_id("Modern-Fix"),
        normalize_mod_id("modernfix")
    );
    assert_eq!(
        normalize_mod_id("archers_expansion"),
        normalize_mod_id("ArchersExpansion")
    );
    assert_ne!(
        normalize_mod_id("sodium"),
        normalize_mod_id("sodiumdynamiclights")
    );
}

#[test]
fn mod_names_drop_loader_and_version_tags() {
    assert_eq!(clean_mod_name("Jade-1.20.1-forge-11.6.1.jar"), "Jade");
    assert_eq!(clean_mod_name("jade_1.20.1.jar"), "jade");
    assert_eq!(
        clean_mod_name("archers-expansion-1.2.3-forge.jar"),
        "archers-expansion"
    );
    assert_eq!(clean_mod_name("x-QUILT.jar"), "x");
    assert_eq!(mod_category("my_cool-mod-1.0.jar"), "Mod: My Cool");
}

const KEY: &str = "item.archers_expansion.deadeye_spell_book";
const JAR: &str = "archers-expansion-1.2.3-forge.jar";
const JAR_LANG: &str =
    "mods/archers-expansion-1.2.3-forge.jar!/assets/archers_expansion/lang/en_us.json";

fn overrides_mod(modpack: &Path, extra: &str) {
    let lang = format!("{{\n  \"{KEY}\": \"Bounty List\"{extra}\n}}");
    zip(
        &modpack.join("mods").join(JAR),
        &[
            (
                "META-INF/mods.toml",
                "[[mods]]\nmodId=\"archers_expansion\"\n",
            ),
            ("assets/archers_expansion/lang/en_us.json", &lang),
        ],
    );
}

fn pack_zip(path: &Path, value: &str, namespace: &str) {
    let lang = format!(r#"{{"{KEY}": "{value}"}}"#);
    zip(
        path,
        &[
            ("pack.mcmeta", r#"{"pack": {"pack_format": 15}}"#),
            (&format!("assets/{namespace}/lang/en_us.json"), &lang),
        ],
    );
}

fn options(path: &Path, enabled: &[&str]) {
    let list = enabled
        .iter()
        .map(|pack| format!("\"{pack}\""))
        .collect::<Vec<_>>()
        .join(", ");
    write(
        path,
        &format!(
            "version:3465\nresourcePacks:[{list}]\nincompatibleResourcePacks:[{list}]\nlang:en_us\n"
        ),
    );
}

fn source_entries<'a>(result: &'a ScanResult, path: &str) -> &'a Entries {
    result.file(path).unwrap().entries.as_ref().unwrap()
}

fn pair_for<'a>(scan: &'a ScanResult, path: &str) -> &'a LanguageFilePair {
    scan.all_translation_pairs()
        .find(|pair| pair.source_path == path)
        .unwrap()
}

fn overrides_summary(result: &ScanResult) -> Vec<(&str, usize)> {
    result
        .source_overrides
        .iter()
        .map(|o| (o.pack.as_str(), o.keys))
        .collect()
}

#[test]
fn without_options_txt_the_source_text_is_the_mods_own() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    overrides_mod(&modpack, "");
    pack_zip(
        &modpack.join("resourcepacks/Renamer.zip"),
        "Alnilam's Sight",
        "archers_expansion",
    );
    let result = scan(&modpack, &[]);
    assert_eq!(source_entries(&result, JAR_LANG)[KEY], "Bounty List");
    assert!(result.source_overrides.is_empty());
}

#[test]
fn enabled_pack_replaces_the_source_string_and_later_packs_win() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    overrides_mod(
        &modpack,
        ",\n  \"item.archers_expansion.plain\": \"Plain Bow\"",
    );
    pack_zip(
        &modpack.join("resourcepacks/Low.zip"),
        "Overridden Once",
        "archers_expansion",
    );
    pack_zip(
        &modpack.join("resourcepacks/High.zip"),
        "Alnilam's Sight",
        "archers_expansion",
    );
    options(
        &modpack.join("options.txt"),
        &[
            "vanilla",
            "fabric",
            "file/Deleted.zip",
            "file/Low.zip",
            "file/High.zip",
        ],
    );
    let result = scan(&modpack, &[]);
    let source = source_entries(&result, JAR_LANG);
    assert_eq!(source[KEY], "Alnilam's Sight");
    assert_eq!(source["item.archers_expansion.plain"], "Plain Bow");
    assert_eq!(overrides_summary(&result), [("High.zip", 1)]);
}

#[test]
fn unpacked_pack_directory_and_shipped_defaults_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    overrides_mod(&modpack, "");
    write(
        &modpack.join("resourcepacks/Loose/assets/archers_expansion/lang/en_us.json"),
        &format!(r#"{{"{KEY}": "Alnilam's Sight"}}"#),
    );
    options(
        &modpack.join("configureddefaults/options.txt"),
        &["file/Loose"],
    );
    let result = scan(&modpack, &[]);
    assert_eq!(source_entries(&result, JAR_LANG)[KEY], "Alnilam's Sight");
    assert_eq!(overrides_summary(&result), [("Loose", 1)]);
}

#[test]
fn pack_entry_for_another_namespace_is_not_applied() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    overrides_mod(&modpack, "");
    pack_zip(
        &modpack.join("resourcepacks/Other.zip"),
        "Wrong Namespace",
        "someothermod",
    );
    options(&modpack.join("options.txt"), &["file/Other.zip"]);
    let result = scan(&modpack, &[]);
    assert_eq!(source_entries(&result, JAR_LANG)[KEY], "Bounty List");
    assert!(result.source_overrides.is_empty());
}

#[test]
fn legacy_lang_pack_overrides_a_legacy_lang_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    zip(
        &modpack.join("mods/legacy-mod.jar"),
        &[
            ("mcmod.info", r#"[{"modid": "legacymod"}]"#),
            (
                "assets/legacymod/lang/en_us.lang",
                "# a comment\nitem.legacymod.wand.name=Copper Wand\nitem.legacymod.rod.name=Rod\n",
            ),
        ],
    );
    zip(
        &modpack.join("resourcepacks/Legacy.zip"),
        &[(
            "assets/legacymod/lang/en_us.lang",
            "item.legacymod.wand.name=Brass Wand\n",
        )],
    );
    options(&modpack.join("options.txt"), &["file/Legacy.zip"]);
    let result = scan(&modpack, &[]);
    let source = source_entries(
        &result,
        "mods/legacy-mod.jar!/assets/legacymod/lang/en_us.lang",
    );
    assert_eq!(
        source.iter().collect::<Vec<_>>(),
        [
            (
                &"item.legacymod.wand.name".to_owned(),
                &"Brass Wand".to_owned()
            ),
            (&"item.legacymod.rod.name".to_owned(), &"Rod".to_owned()),
        ]
    );
    assert_eq!(overrides_summary(&result), [("Legacy.zip", 1)]);
}

#[test]
fn enabled_target_only_packs_override_jar_korean_per_key() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/demo.jar"),
        &[
            (
                "assets/demo/lang/en_us.json",
                r#"{"shipped":"Shipped","low":"Low","high":"High","copy":"Copy","blank":"Blank","missing":"Missing"}"#,
            ),
            (
                "assets/demo/lang/ko_kr.json",
                r#"{"shipped":"제작자 번역","high":"모드 번역","copy":"복사 아님","blank":"빈 값 아님"}"#,
            ),
        ],
    );
    zip(
        &modpack.join("resourcepacks/Z-low.zip"),
        &[
            (
                "assets/demo/lang/ko_kr.json",
                r#"{"low":"낮은 팩","high":"낮은 우선순위","blank":"낮은 팩 번역"}"#,
            ),
            (
                "assets/other/lang/ko_kr.json",
                r#"{"missing":"다른 네임스페이스"}"#,
            ),
        ],
    );
    write(
        &modpack.join("resourcepacks/A-high/assets/demo/lang/ko_kr.json"),
        r#"{"high":"높은 우선순위","copy":"Copy","blank":""}"#,
    );
    write(
        &modpack.join("resourcepacks/A-high/assets/demo/lang/ko_kr.lang"),
        "missing=다른 파일 형식\n",
    );
    write(
        &modpack.join("resourcepacks/Disabled/assets/demo/lang/ko_kr.json"),
        r#"{"high":"꺼진 팩","missing":"꺼진 팩 번역"}"#,
    );
    write(
        &modpack.join("resourcepacks/vanilla/assets/demo/lang/ko_kr.json"),
        r#"{"missing":"바닐라가 아닌 꺼진 팩"}"#,
    );
    write(
        &modpack.join("config/other/assets/demo/lang/ko_kr.json"),
        r#"{"missing":"임의 설정 파일"}"#,
    );
    options(
        &modpack.join("options.txt"),
        &["vanilla", "file/Z-low.zip", "file/A-high"],
    );

    let before = crate::golden::tree_bytes(modpack).unwrap();
    let result = scan(modpack, &[]);
    let pair = pair_for(&result, "mods/demo.jar!/assets/demo/lang/en_us.json");
    let existing = result.target_entries(pair);
    assert_eq!(existing["shipped"], "제작자 번역");
    assert_eq!(existing["low"], "낮은 팩");
    assert_eq!(existing["high"], "높은 우선순위");
    assert_eq!(existing["copy"], "Copy");
    assert_eq!(existing["blank"], "");
    assert!(!existing.contains_key("missing"));
    assert_eq!(
        source_entries(&result, "mods/demo.jar!/assets/demo/lang/ko_kr.json")["high"],
        "모드 번역"
    );
    assert_eq!(crate::golden::tree_bytes(modpack).unwrap(), before);
}

#[test]
fn active_layer_owns_duplicate_sources_and_optional_keys_cannot_shadow_it() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/demo.jar"),
        &[
            (
                "assets/demo/lang/en_us.json",
                r#"{"shared":"Jar name","jar":"Only jar"}"#,
            ),
            (
                "assets/demo/lang/ko_kr.json",
                r#"{"shared":"사람 번역","target_only":"한국어 전용"}"#,
            ),
        ],
    );
    write(
        &modpack.join("resourcepacks/Low/assets/demo/lang/en_us.json"),
        r#"{"shared":"Low name","low":"Only low"}"#,
    );
    write(
        &modpack.join("resourcepacks/High/assets/demo/lang/en_us.json"),
        r#"{"shared":"High name","high":"Only high"}"#,
    );
    write(
        &modpack.join("resourcepacks/Unused/assets/demo/lang/en_us.json"),
        r#"{"shared":"Unused name","target_only":"Potentially destructive","ambiguous":"A","optional":"Optional"}"#,
    );
    write(
        &modpack.join("resourcepacks/Unused/assets/demo/lang/ko_kr.json"),
        r#"{"shared":"꺼진 번역","optional":"따로 번역된 선택 키"}"#,
    );
    write(
        &modpack.join("resourcepacks/Another/assets/demo/lang/en_us.json"),
        r#"{"ambiguous":"B"}"#,
    );
    options(&modpack.join("options.txt"), &["file/Low", "file/High"]);

    let result = scan(modpack, &[]);
    let jar_path = "mods/demo.jar!/assets/demo/lang/en_us.json";
    assert_eq!(source_entries(&result, jar_path)["shared"], "High name");
    assert_eq!(overrides_summary(&result), [("High", 1)]);
    let jar_pair = pair_for(&result, jar_path);
    let low = pair_for(&result, "resourcepacks/Low/assets/demo/lang/en_us.json");
    let high = pair_for(&result, "resourcepacks/High/assets/demo/lang/en_us.json");
    let unused = pair_for(&result, "resourcepacks/Unused/assets/demo/lang/en_us.json");
    let another = pair_for(&result, "resourcepacks/Another/assets/demo/lang/en_us.json");
    for (pair, key) in [(jar_pair, "jar"), (low, "low"), (unused, "optional")] {
        let entries = result.source_entries(pair).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries.contains_key(key));
    }
    assert!(result.source_entries(another).unwrap().is_empty());
    assert_eq!(result.source_entries(high).unwrap()["shared"], "High name");
    assert!(
        !result.target_entries(high).contains_key("shared"),
        "that is the name it had in the jar"
    );
    let unused_korean = result.target_entries(unused);
    assert_eq!(unused_korean.len(), 1);
    assert_eq!(unused_korean["optional"], "따로 번역된 선택 키");
}

#[test]
fn legacy_lang_uses_a_target_only_pack_in_the_launcher_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/legacy.jar"),
        &[
            ("assets/legacy/lang/en_US.lang", "a=Apple\nb=Book\nc=Club\n"),
            ("assets/legacy/lang/ko_KR.lang", "a=사과\nb=책\n"),
        ],
    );
    zip(
        &modpack.join(".minecraft/resourcepacks/Enabled.zip"),
        &[("assets/legacy/lang/ko_KR.lang", "b=Book\nc=곤봉\n")],
    );
    zip(
        &modpack.join(".minecraft/resourcepacks/Disabled.zip"),
        &[("assets/legacy/lang/ko_KR.lang", "a=꺼진 번역\n")],
    );
    options(
        &modpack.join(".minecraft/options.txt"),
        &["file/Enabled.zip"],
    );
    let result = scan(modpack, &[]);
    let pair = pair_for(&result, "mods/legacy.jar!/assets/legacy/lang/en_US.lang");
    let old_korean = result.target_entries(pair);
    assert_eq!(old_korean["a"], "사과");
    assert_eq!(old_korean["b"], "Book");
    assert_eq!(old_korean["c"], "곤봉");
    assert!(
        result
            .file(".minecraft/resourcepacks/Disabled.zip!/assets/legacy/lang/ko_KR.lang")
            .is_none()
    );
}

#[test]
fn packs_of_a_loader_are_on_whatever_the_options_say_but_not_the_tables_of_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/demo.jar"),
        &[(
            "assets/demo/lang/en_us.json",
            r#"{"a":"Apple","b":"Book","c":"Club"}"#,
        )],
    );
    zip(
        &modpack.join("config/openloader/resources/Korean.zip"),
        &[("assets/demo/lang/ko_kr.json", r#"{"a":"사과","b":"책"}"#)],
    );
    let silent = "config/openloader/resources/Silent/assets/demo/lang";
    write(
        &modpack.join(silent).join("ko_kr.json"),
        r#"{"b":"공책","c":"곤봉"}"#,
    );
    write(
        &modpack.join(silent).join("en_us.json"),
        r#"{"a":"Orange"}"#,
    );
    write(
        &modpack.join("config/demo/lang/en_us.json"),
        r#"{"a":"Setting"}"#,
    );
    write(
        &modpack.join("config/demo/lang/ko_kr.json"),
        r#"{"a":"설정"}"#,
    );
    options(&modpack.join("options.txt"), &["resources/Korean.zip"]);

    let result = scan(modpack, &[]);
    let jar = pair_for(&result, "mods/demo.jar!/assets/demo/lang/en_us.json");
    let config = pair_for(&result, "config/demo/lang/en_us.json");
    assert_eq!(
        result
            .source_entries(jar)
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["b", "c"]
    );
    let jar_korean = result.target_entries(jar);
    assert_eq!(jar_korean["b"], "공책");
    assert_eq!(jar_korean["c"], "곤봉");
    let silent = pair_for(&result, &format!("{silent}/en_us.json"));
    assert_eq!(result.source_entries(silent).unwrap()["a"], "Orange");
    assert!(!result.target_entries(silent).contains_key("a"));
    assert_eq!(result.target_entries(config)["a"], "설정");
}

#[test]
fn a_mod_inside_a_mod_has_lines_of_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let jar = |members: &[(&str, &[u8])]| {
        let members: Vec<NewMember<'_>> = members
            .iter()
            .map(|(name, data)| NewMember {
                name,
                data,
                deflate: true,
            })
            .collect();
        write_zip(&members).unwrap()
    };
    let deepest = jar(&[("assets/deep/lang/en_us.json", br#"{"deep":"Too deep"}"#)]);
    let library = jar(&[
        (
            "assets/library/lang/en_us.json",
            br#"{"map":"World map","pin":"Pin"}"#,
        ),
        (
            "assets/library/lang/ko_kr.json",
            r#"{"map":"세계 지도"}"#.as_bytes(),
        ),
        ("META-INF/jars/deepest.jar", &deepest),
    ]);
    let outer = jar(&[
        ("assets/outer/lang/en_us.json", br#"{"outer":"Outer"}"#),
        ("META-INF/jarjar/library.jar", &library),
    ]);
    fs::create_dir(modpack.join("mods")).unwrap();
    fs::write(modpack.join("mods/outer.jar"), outer).unwrap();
    let result = scan(modpack, &[]);
    let path = "mods/outer.jar!/META-INF/jarjar/library.jar!/assets/library/lang/en_us.json";
    let pair = pair_for(&result, path);
    assert_eq!(result.source_entries(pair).unwrap().len(), 2);
    assert_eq!(result.target_entries(pair)["map"], "세계 지도");
    assert_eq!(result.all_translation_pairs().count(), 2);
    let read = archive::read_path(modpack, path).unwrap();
    assert!(read.starts_with(br#"{"map""#));
}

#[test]
fn a_pack_inside_a_mod_does_not_say_what_the_mod_calls_a_thing() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/coins.jar"),
        &[
            (
                "assets/coins/lang/en_us.json",
                r#"{"tab":"Coins","mint":"Mint"}"#,
            ),
            (
                "RupeePack/assets/coins/lang/en_us.json",
                r#"{"tab":"Rupees","green":"Green Rupee"}"#,
            ),
            (
                "assets/coins/old/assets/coins/lang/en_us.json",
                r#"{"tab":"Pennies"}"#,
            ),
        ],
    );
    let result = scan(modpack, &[]);
    let lines = |path: &str| {
        let lines = result.source_entries(pair_for(&result, path)).unwrap();
        lines.into_iter().collect::<Vec<_>>()
    };
    let line = |key: &str, text: &str| (key.to_owned(), text.to_owned());
    assert_eq!(
        lines("mods/coins.jar!/assets/coins/lang/en_us.json"),
        [line("tab", "Coins"), line("mint", "Mint")]
    );
    assert_eq!(
        lines("mods/coins.jar!/RupeePack/assets/coins/lang/en_us.json"),
        [line("green", "Green Rupee")]
    );
    // The mod opens this one itself, and no translation gets into it.
    let own = "mods/coins.jar!/assets/coins/old/assets/coins/lang/en_us.json";
    assert!(result.file(own).is_none());
}

fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/modpack")
}

#[test]
fn the_fixture_modpack_scans_as_expected() {
    let result = scan(&fixture(), &[]);
    let paths: Vec<&str> = result
        .translation_files
        .iter()
        .map(|f| f.input_path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "config/ftbquests/quests/chapters/welcome.snbt",
            "kubejs/assets/test/lang/en_us.json",
            "kubejs/assets/test/lang/ko_kr.json",
            "patchouli_books/testbook/en_us/entries/basics/intro.json",
            "mods/testmod-1.0.0.jar!/assets/testmod/lang/en_us.json",
        ]
    );
    assert_eq!(result.total_paired, 1);
}

#[test]
fn a_cached_scan_matches_a_cold_one() {
    let cache = tempfile::tempdir().unwrap();
    let options = ScanOptions {
        cache_dir: Some(cache.path().to_path_buf()),
    };
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let (cold, cold_timings) = scanner.scan_with(&fixture(), &options).unwrap();
    let (warm, warm_timings) = scanner.scan_with(&fixture(), &options).unwrap();
    assert_eq!(cold, warm);
    assert_eq!(cold_timings.archives_cached, 0);
    assert_eq!(warm_timings.archives_cached, 1);
    assert_eq!(warm_timings.members_read, 0);
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);

    // A blacklist the cache was not built with still applies.
    let blocked = Scanner::new("en_us", "ko_kr", &["testmod".to_owned()])
        .scan_with(&fixture(), &options)
        .unwrap()
        .0;
    assert_eq!(blocked.excluded_mods.len(), 1);
}

#[test]
fn a_changed_jar_is_read_again() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let options = ScanOptions {
        cache_dir: Some(cache.path().to_path_buf()),
    };
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    mod_jar(&modpack.join("mods/a.jar"), Some("a"), "fabric", None);
    scanner.scan_with(&modpack, &options).unwrap();
    zip(
        &modpack.join("mods/a.jar"),
        &[("assets/a/lang/en_us.json", r#"{"k": "changed text"}"#)],
    );
    let (result, timings) = scanner.scan_with(&modpack, &options).unwrap();
    assert_eq!(timings.archives_cached, 0);
    assert_eq!(
        source_entries(&result, "mods/a.jar!/assets/a/lang/en_us.json")["k"],
        "changed text"
    );
}

/// The game itself shows what a villager's goods are called.
#[test]
fn what_only_a_mod_reads_is_kept_until_a_jar_changes() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let options = ScanOptions {
        cache_dir: Some(cache.path().to_path_buf()),
    };
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let jar = root.path().join("mods/lamps.jar");
    let path = "data/lamps/villager_trade/lamp.json";
    let trade = |name: &str| {
        let item = r#"{"gives": {"components": {"minecraft:item_name": "NAME"}}}"#;
        zip(&jar, &[(path, &item.replace("NAME", name))]);
    };
    let read = || {
        let (found, _) = scanner.scan_with(root.path(), &options).unwrap();
        let mut texts = source_entries(&found, &format!("mods/lamps.jar!/{path}")).values();
        texts.next().unwrap().clone()
    };
    trade("Red Lamps");
    assert_eq!(read(), "Red Lamps");

    let scans = fs::read_dir(cache.path()).unwrap().next().unwrap().unwrap();
    let records = || fs::read_dir(scans.path()).unwrap().map(|of| of.unwrap());
    let all = records().find(|of| of.path().extension().is_some_and(|of| of == "json"));
    let all = all.unwrap().path();
    let kept = fs::read_to_string(&all).unwrap();
    fs::write(&all, kept.replace("Red", "Old")).unwrap();
    assert_eq!(read(), "Old Lamps");
    // One that was cut off is no record.
    fs::write(&all, &kept[..kept.len() / 2]).unwrap();
    assert_eq!(read(), "Red Lamps");

    trade("Red and Warm Lamps");
    assert_eq!(read(), "Red and Warm Lamps");
    assert_eq!(records().count(), 2);
}

#[test]
fn a_scan_leaves_the_modpack_byte_identical() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    overrides_mod(&modpack, "");
    pack_zip(
        &modpack.join("resourcepacks/High.zip"),
        "Alnilam's Sight",
        "archers_expansion",
    );
    options(&modpack.join("options.txt"), &["file/High.zip"]);
    write(&modpack.join("kubejs/assets/a/lang/en_us.json"), LANG);
    for root in [modpack.clone(), fixture()] {
        let before = crate::golden::tree_bytes(&root).unwrap();
        let cache = tempfile::tempdir().unwrap();
        Scanner::new("en_us", "ko_kr", &[])
            .scan_with(
                &root,
                &ScanOptions {
                    cache_dir: Some(cache.path().to_path_buf()),
                },
            )
            .unwrap();
        assert_eq!(crate::golden::tree_bytes(&root).unwrap(), before);
    }
}

/// Ad Astra 1.15.20: `en_us/entries/the_moon.json` has a page `ko_kr` lacks,
/// so the Korean "Returning home" sits where the English "The environment" is.
#[test]
fn a_books_own_pages_that_answer_to_other_pages_are_translated_anew() {
    let book = |locale: &str| {
        format!("assets/ad_astra/patchouli_books/astrodux/{locale}/entries/the_moon.json")
    };
    let english = r#"{"name":"The Moon","pages":[{"type":"patchouli:spotlight","text":"A dusty rock."},{"title":"The environment","text":"There is $(item)no oxygen$() here."},{"title":"Returning home","text":"Press $(k:jump) in a lander."}]}"#;
    let lane = |korean: &str| {
        let tmp = tempfile::tempdir().unwrap();
        zip(
            &tmp.path().join("mods/ad_astra.jar"),
            &[
                (book("en_us").as_str(), english),
                (book("ko_kr").as_str(), korean),
            ],
        );
        let result = scan(tmp.path(), &[]);
        let pair = result.all_translation_pairs().next().unwrap();
        let (source, existing) = result.lane_entries(pair, &|| false).unwrap().unwrap();
        assert_eq!(source.len(), 6);
        existing.into_keys().collect::<Vec<_>>()
    };
    assert_eq!(
        lane(
            r#"{"name":"달","pages":[{"type":"patchouli:spotlight","text":"먼지투성이 바위예요."},{"title":"집으로 돌아가기","text":"착륙선에서 $(k:jump) 키를 누르세요."}]}"#
        ),
        ["name", "pages[0].text"]
    );
    // As many pages as the source: only the line whose macro is gone.
    assert_eq!(
        lane(
            r#"{"name":"달","pages":[{"type":"patchouli:spotlight","text":"먼지투성이 바위예요."},{"title":"환경","text":"여기엔 산소가 없어요."},{"title":"집으로 돌아가기","text":"착륙선에서 $(k:jump) 키를 누르세요."}]}"#
        ),
        [
            "name",
            "pages[0].text",
            "pages[1].title",
            "pages[2].title",
            "pages[2].text"
        ]
    );
}

#[test]
fn controlled_scan_keeps_all_effective_rows_but_not_unrelated_language_payloads() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let jar = root.path().join("mods/lang.jar");
    zip(
        &jar,
        &[
            ("assets/mod/lang/en_us.json", r#"{"a":"One","b":"Two"}"#),
            ("assets/mod/lang/ko_kr.json", r#"{"a":"기본"}"#),
            ("assets/mod/lang/de_de.json", r#"{"a":"Eins"}"#),
        ],
    );
    zip(
        &root.path().join("resourcepacks/ko.zip"),
        &[("assets/mod/lang/ko_kr.json", r#"{"b":"덮어쓰기"}"#)],
    );
    options(&root.path().join("options.txt"), &["file/ko.zip"]);
    let full = scan(root.path(), &[]);
    let options = ScanOptions {
        cache_dir: Some(cache.path().into()),
    };
    let controlled = |source| {
        Scanner::new(source, "ko_kr", &[])
            .scan_controlled(root.path(), &options, &|| false, &|_| {})
            .unwrap()
    };
    let (cold, _) = controlled("en_us");
    let (warm, timing) = controlled("en_us");
    assert_eq!(timing.archives_cached, 2);
    assert_eq!(timing.members_read, 0);
    assert_eq!(cold, warm);
    let pair = cold.all_translation_pairs().next().unwrap();
    assert_eq!(full.paired_files, cold.paired_files);
    assert_eq!(full.source_only_files, cold.source_only_files);
    assert_eq!(
        cold.lane_entries(pair, &|| false).unwrap().unwrap(),
        (
            full.source_entries(pair).unwrap(),
            full.target_entries(pair)
        )
    );
    assert_eq!(cold.target_entries(pair)["b"], "덮어쓰기");
    let third = "mods/lang.jar!/assets/mod/lang/de_de.json";
    assert!(cold.file(third).unwrap().entries.is_none());
    assert!(full.file(third).unwrap().entries.is_some());
    let (german, timing) = controlled("de_de");
    assert_eq!(timing.archives_cached, 0);
    assert_eq!(
        german.file(third).unwrap().entries.as_ref().unwrap()["a"],
        "Eins"
    );
}

#[test]
fn controlled_cache_rejects_same_stamp_replacement_and_truncated_records() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let jar = root.path().join("mods/a.jar");
    let pack = |text| zip(&jar, &[("assets/a/lang/en_us.json", text)]);
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let options = ScanOptions {
        cache_dir: Some(cache.path().into()),
    };
    let scan = || {
        scanner
            .scan_controlled(root.path(), &options, &|| false, &|_| {})
            .unwrap()
    };
    pack(r#"{"k":"One"}"#);
    let modified = fs::metadata(&jar).unwrap().modified().unwrap();
    scan();
    let stamp = Stamp::of(&jar).unwrap();
    pack(r#"{"k":"Two"}"#);
    fs::OpenOptions::new()
        .write(true)
        .open(&jar)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(Stamp::of(&jar).unwrap(), stamp);
    let (changed, timing) = scan();
    assert_eq!(timing.archives_cached, 0);
    assert_eq!(
        changed
            .source_entries(changed.all_translation_pairs().next().unwrap())
            .unwrap()["k"],
        "Two"
    );
    assert_eq!(scan().1.archives_cached, 1);

    let record = cache_record(cache.path(), &ScanCache::key("mods/a.jar", stamp));
    let bytes = fs::read(&record).unwrap();
    let header_end = bytes.iter().position(|c| *c == b'\n').unwrap() + 1;
    fs::write(&record, &bytes[..header_end]).unwrap();
    let (recovered, timing) = scan();
    assert_eq!(timing.archives_cached, 0);
    assert_eq!(recovered, changed);
}

fn cache_record(root: &Path, key: &str) -> std::path::PathBuf {
    let pair = fs::read_dir(root).unwrap().next().unwrap().unwrap().path();
    let pack = fs::read_dir(pair).unwrap().next().unwrap().unwrap().path();
    pack.join(key)
}

#[test]
fn controlled_interruption_does_not_publish_partial_members_or_prune_old_records() {
    use std::sync::atomic::AtomicBool;
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let old = root.path().join("mods/old.jar");
    zip(&old, &[("assets/old/lang/en_us.json", LANG)]);
    let old_key = ScanCache::key("mods/old.jar", Stamp::of(&old).unwrap());
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let options = ScanOptions {
        cache_dir: Some(cache.path().into()),
    };
    scanner
        .scan_controlled(root.path(), &options, &|| false, &|_| {})
        .unwrap();
    let record = cache_record(cache.path(), &old_key);
    let records = || fs::read_dir(record.parent().unwrap()).unwrap().count();
    let before = records();
    fs::remove_file(old).unwrap();
    let names: Vec<_> = (0..512)
        .map(|i| format!("assets/m{i}/lang/en_us.json"))
        .collect();
    let mut members: Vec<_> = names.iter().map(|n| (n.as_str(), LANG)).collect();
    members.push(("fabric.mod.json", r#"{"id":"fixture"}"#));
    let jar = root.path().join("mods/large.jar");
    zip(&jar, &members);

    let reading = AtomicBool::new(false);
    let checks = AtomicUsize::new(0);
    let stopped = scanner.scan_controlled(
        root.path(),
        &options,
        &|| reading.load(Ordering::Relaxed) && checks.fetch_add(1, Ordering::Relaxed) >= 64,
        &|p| {
            if p.phase == ScanPhase::Read {
                reading.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(stopped, Err(ControlledScanError::Interrupted)));
    assert!(record.is_file());
    assert_eq!(records(), before);
    let (resumed, timing) = scanner
        .scan_controlled(root.path(), &options, &|| false, &|_| {})
        .unwrap();
    assert!(!record.exists());
    assert_eq!(timing.archives_cached, 0);
    assert_eq!(resumed.total_source_files, 512);
}

#[test]
fn walk_pair_and_overlay_can_stop_before_they_finish() {
    use std::sync::atomic::AtomicBool;
    let root = tempfile::tempdir().unwrap();
    let entries: Entries = (0..4096)
        .map(|n| (format!("key{n}"), format!("Value {n}")))
        .collect();
    let json = serde_json::to_string(&entries).unwrap();
    zip(
        &root.path().join("mods/data.jar"),
        &[("assets/mod/lang/en_us.json", &json)],
    );
    write(
        &root
            .path()
            .join("resourcepacks/ko/assets/mod/lang/ko_kr.json"),
        &json,
    );
    options(&root.path().join("options.txt"), &["file/ko"]);
    for phase in [ScanPhase::Walk, ScanPhase::Pair, ScanPhase::Overlay] {
        let active = AtomicBool::new(false);
        let checks = AtomicUsize::new(0);
        let interrupted = || {
            active.load(Ordering::Relaxed)
                && checks.fetch_add(1, Ordering::Relaxed)
                    >= if phase == ScanPhase::Overlay { 12 } else { 0 }
        };
        let progress = |p: ScanProgress| {
            if p.phase == phase
                && match phase {
                    ScanPhase::Overlay => p.total.is_some(),
                    _ => p.done > 0,
                }
            {
                active.store(true, Ordering::Relaxed);
            }
        };
        assert!(
            matches!(
                Scanner::new("en_us", "ko_kr", &[]).scan_controlled(
                    root.path(),
                    &ScanOptions::default(),
                    &interrupted,
                    &progress
                ),
                Err(ControlledScanError::Interrupted)
            ),
            "{phase:?}"
        );
    }
    let result = scan(root.path(), &[]);
    let pair = result.all_translation_pairs().next().unwrap();
    let checks = AtomicUsize::new(0);
    assert!(matches!(
        result.lane_entries(pair, &|| checks.fetch_add(1, Ordering::Relaxed) >= 4),
        Err(ControlledScanError::Interrupted)
    ));
}

#[test]
fn read_progress_is_coalesced_monotone_and_reports_the_exact_total() {
    let root = tempfile::tempdir().unwrap();
    for i in 0..231 {
        write(
            &root.path().join(format!("assets/m{i}/lang/en_us.json")),
            LANG,
        );
    }
    let counts = Mutex::new(Vec::new());
    Scanner::new("en_us", "ko_kr", &[])
        .scan_controlled(root.path(), &ScanOptions::default(), &|| false, &|p| {
            if p.phase == ScanPhase::Read {
                counts.lock().unwrap().push((p.done, p.total));
            }
        })
        .unwrap();
    let counts = counts.into_inner().unwrap();
    assert_eq!(counts.first(), Some(&(0, Some(231))));
    assert_eq!(counts.last(), Some(&(231, Some(231))));
    assert!(counts.len() <= 102);
    assert!(counts.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn control_is_distinct_from_invalid_input_or_an_unparseable_file() {
    let root = tempfile::tempdir().unwrap();
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let options = ScanOptions::default();
    let missing = root.path().join("missing");
    assert!(matches!(
        scanner.scan_controlled(&missing, &options, &|| false, &|_| {}),
        Err(ControlledScanError::Scan(_))
    ));
    assert!(matches!(
        scanner.scan_controlled(&missing, &options, &|| true, &|_| {}),
        Err(ControlledScanError::Interrupted)
    ));
    let path = "assets/a/lang/en_us.json";
    write(&root.path().join(path), "{");
    let (scan, _) = scanner
        .scan_controlled(root.path(), &options, &|| false, &|_| {})
        .unwrap();
    assert!(scan.file(path).unwrap().parse_error.is_some());
}

/// The sample mod whose code has text, by the name `id` and as `version`.
fn code_jar(path: &Path, id: &str, version: &str) {
    code_jar_with(path, id, version, |class| class);
}

/// The same with its class changed.
fn code_jar_with(path: &Path, id: &str, version: &str, change: impl Fn(Vec<u8>) -> Vec<u8>) {
    const SAMPLE: &[u8] = include_bytes!("../../tests/fixtures/code/sample.jar");
    let mut zip = Archive::from_bytes(SAMPLE.to_vec()).unwrap();
    let toml = format!("[[mods]]\nmodId=\"{id}\"\nversion=\"{version}\"\n");
    let mut files = vec![("META-INF/mods.toml".to_owned(), toml.into_bytes())];
    for name in [
        "assets/sample/lang/en_us.json",
        "META-INF/jarjar/inner.jar",
        "sample/Shown.class",
    ] {
        let data = zip.read(name).unwrap().unwrap();
        let is_class = name.ends_with(".class");
        files.push((name.to_owned(), if is_class { change(data) } else { data }));
    }
    let members: Vec<NewMember> = files
        .iter()
        .map(|(name, data)| NewMember {
            name,
            data,
            deflate: true,
        })
        .collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, write_zip(&members).unwrap()).unwrap();
}

/// Until 1.12 a mod can show what is in `resources` as a pack.
#[test]
fn a_modpack_with_a_resource_pack_in_it_is_no_map() {
    let root = tempfile::tempdir().unwrap();
    code_jar(&root.path().join("mods/sample.jar"), "sample", "1.0");
    let pack = root.path().join("resources");
    write(&pack.join("pack.mcmeta"), r#"{"pack":{"pack_format":3}}"#);
    let lines = r#"{"pack.goal":"Find the old lamp"}"#;
    write(&pack.join("assets/pack/lang/en_us.json"), lines);
    let found = scan(root.path(), &[]);
    assert!(found.map.is_none());
    let mut types = found.translation_files.iter().map(|file| file.file_type);
    assert!(types.any(|of| of == "mod"));
}

#[test]
fn text_in_code_is_in_the_language_file_a_mod_has_whatever_its_capitals() {
    let root = tempfile::tempdir().unwrap();
    code_jar(&root.path().join("mods/sample.jar"), "Sample", "2.0");
    let result = scan(root.path(), &[]);
    let of_the_mod =
        |file: &&TranslationFile| file.input_path.starts_with("mods/sample.jar!/assets");
    let tables: Vec<_> = result.translation_files.iter().filter(of_the_mod).collect();
    let [table] = tables[..] else {
        panic!("one language file, not {}", tables.len());
    };
    assert_eq!(
        table.input_path,
        "mods/sample.jar!/assets/sample/lang/en_us.json"
    );
    let mut keys = table.entries.as_ref().unwrap().keys();
    assert!(keys.any(|key| key.starts_with("moru.Sample.")));
}

#[test]
fn a_mod_with_capitals_in_its_name_has_a_folder_the_game_reads() {
    let root = tempfile::tempdir().unwrap();
    code_jar(&root.path().join("mods/old.jar"), "InfernalMobs", "1.7");
    let result = scan(root.path(), &[]);
    let table = result.file("mods/old.jar!/assets/infernalmobs/lang/en_us.json");
    let mut keys = table.unwrap().entries.as_ref().unwrap().keys();
    assert!(keys.all(|key| key.starts_with("moru.InfernalMobs.")));
    let of_code = |file: &&TranslationFile| {
        let mut keys = file.entries.iter().flat_map(|entries| entries.keys());
        keys.any(|key| key.starts_with("moru.InfernalMobs."))
    };
    assert_eq!(result.translation_files.iter().filter(of_code).count(), 1);
}

/// Some mods still have the file of an older game beside the one that is read.
#[test]
fn text_in_code_goes_to_the_file_that_the_game_reads() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("mods/sample.jar");
    code_jar(&path, "sample", "2.0");
    let mut jar = Archive::open(&path).unwrap();
    let read = "assets/sample/lang/en_us.json";
    let mut files = ["META-INF/mods.toml", read, "sample/Shown.class"]
        .map(|name| (name, jar.read(name).unwrap().unwrap()))
        .to_vec();
    drop(jar);
    files.push(("assets/sample/lang/en_us.lang", b"old.title=Old\n".to_vec()));
    let members: Vec<NewMember> = files
        .iter()
        .map(|(name, data)| NewMember {
            name,
            data,
            deflate: true,
        })
        .collect();
    fs::write(&path, write_zip(&members).unwrap()).unwrap();
    let result = scan(root.path(), &[]);
    let file = result.file(&format!("mods/sample.jar!/{read}")).unwrap();
    let mut keys = file.entries.as_ref().unwrap().keys();
    assert!(keys.any(|key| key.starts_with("moru.sample.")));
}

#[test]
fn text_in_code_is_looked_for_once_and_kept_with_the_jar_record() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let jar = root.path().join("mods/sample-2.0.jar");
    code_jar(&jar, "sample", "2.0");
    let options = ScanOptions {
        cache_dir: Some(cache.path().into()),
    };
    let scan = || {
        Scanner::new("en_us", "ko_kr", &[])
            .scan_controlled(root.path(), &options, &|| false, &|_| {})
            .unwrap()
    };
    let coupled = "Only Minecarts can be coupled";
    let has =
        |scan: &ScanResult, sought: &str| scan.code[0].texts.iter().any(|text| text.text == sought);

    let (found, _) = scan();
    let mods: Vec<_> = found
        .code
        .iter()
        .map(|found| (&*found.id, found.version.as_deref(), &*found.jar))
        .collect();
    assert_eq!(
        mods,
        [
            ("sample", Some("2.0"), "mods/sample-2.0.jar"),
            (
                "inner",
                Some("0.3"),
                "mods/sample-2.0.jar!/META-INF/jarjar/inner.jar"
            ),
        ]
    );
    assert!(has(&found, coupled));

    // What is known comes from the record, as it is written there.
    let record = cache_record(
        cache.path(),
        &ScanCache::key("mods/sample-2.0.jar", Stamp::of(&jar).unwrap()),
    );
    let stored = fs::read_to_string(&record).unwrap();
    assert!(stored.contains(coupled));
    fs::write(&record, stored.replace(coupled, "From the record")).unwrap();
    let (again, timing) = scan();
    assert_eq!(timing.archives_cached, 1);
    assert!(has(&again, "From the record"));

    // A new jar is looked through again.
    code_jar(&jar, "sample", "2.1");
    let (changed, timing) = scan();
    assert_eq!(timing.archives_cached, 0);
    assert_eq!(changed.code[0].version.as_deref(), Some("2.1"));
    assert!(has(&changed, coupled));
}

/// Some mods hide the whole script of a film. It is found, but nobody
/// translates it before somebody chooses it.
#[test]
fn a_text_longer_than_any_screen_is_a_row_only_for_who_asks() {
    const COUPLED: &str = "Only Minecarts can be coupled";
    let long = "The bee, of course, flies anyway. ".repeat(160);
    // A text in a class is its length and its letters behind a 1.
    let constant = |text: &str| {
        let length = (text.len() as u16).to_be_bytes();
        [&[1], &length[..], text.as_bytes()].concat()
    };
    let root = tempfile::tempdir().unwrap();
    code_jar_with(
        &root.path().join("mods/sample.jar"),
        "sample",
        "1.0",
        |class| {
            let before = constant(COUPLED);
            let at = class
                .windows(before.len())
                .position(|bytes| bytes == before);
            let (start, rest) = class.split_at(at.unwrap());
            [start, &constant(&long), &rest[before.len()..]].concat()
        },
    );
    let key = code_text::key("sample", &long);
    let scan = |chosen: Option<&String>| {
        Scanner::new("en_us", "ko_kr", &[])
            .with_long_texts(chosen.cloned())
            .scan(root.path())
            .unwrap()
    };
    let is_row = |scan: &ScanResult| {
        scan.all_translation_pairs().any(|pair| {
            let (rows, _) = scan.lane_entries(pair, &|| false).unwrap().unwrap();
            rows.contains_key(&key)
        })
    };
    let found = scan(None);
    let known: Vec<String> = found.long_texts().map(|(key, ..)| key).collect();
    assert_eq!(known, [key.as_str()]);
    assert!(!is_row(&found));
    assert!(
        !found
            .scenes
            .iter()
            .any(|scene| scene.rows.iter().any(|row| row.key == key))
    );
    assert!(is_row(&scan(Some(&key))));
}

/// They are lines of the mod like any other: beside its own, with the
/// translation a pack already has for them, and once for a mod that several
/// jars bring along.
#[test]
fn text_in_code_is_among_the_rows_of_its_mod() {
    let root = tempfile::tempdir().unwrap();
    code_jar(&root.path().join("mods/sample.jar"), "sample", "1.0");
    code_jar(&root.path().join("mods/also.jar"), "sample", "1.0");
    let key = |id, text| code_text::key(id, text);
    let coupled = key("sample", "Only Minecarts can be coupled");
    let translated = serde_json::json!({ coupled.clone(): "광산 수레끼리만 이을 수 있어요" });
    zip(
        &root.path().join("resourcepacks/korean.zip"),
        &[
            ("pack.mcmeta", "{}"),
            ("assets/sample/lang/ko_kr.json", &translated.to_string()),
        ],
    );
    write(
        &root.path().join("options.txt"),
        "resourcePacks:[\"vanilla\",\"file/korean.zip\"]\n",
    );
    let (scan, _) = Scanner::new("en_us", "ko_kr", &[])
        .scan_controlled(root.path(), &ScanOptions::default(), &|| false, &|_| {})
        .unwrap();
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let mut existing = Entries::new();
    for pair in scan.all_translation_pairs() {
        let (source, target) = scan.lane_entries(pair, &|| false).unwrap().unwrap();
        rows.extend(
            source
                .into_iter()
                .map(|(key, text)| (pair.source_path.clone(), key, text)),
        );
        existing.extend(target);
    }
    let of = |sought: &str| {
        let mut found = rows.iter().filter(|(_, key, _)| key == sought);
        let row = found.next().unwrap_or_else(|| panic!("{sought}"));
        assert!(found.next().is_none(), "{sought} twice");
        (row.0.as_str(), row.2.as_str())
    };
    // The mod has a file for it already; the one inside has none.
    assert!(
        of("sample.title")
            .0
            .ends_with(".jar!/assets/sample/lang/en_us.json")
    );
    assert_eq!(of(&coupled).0, of("sample.title").0);
    assert_eq!(of(&key("sample", "Speed: %s%% RPM")).1, "Speed: %s%% RPM");
    let (file, text) = of(&key("inner", "Said by the inner mod"));
    assert!(file.ends_with("!/META-INF/jarjar/inner.jar!/assets/inner/lang/en_us.json"));
    assert_eq!(text, "Said by the inner mod");
    assert_eq!(
        existing.get(&coupled).map(String::as_str),
        Some("광산 수레끼리만 이을 수 있어요")
    );
    // A setting's explanation is nobody's to pay for.
    assert!(!rows.iter().any(|(_, _, text)| text == "How fast trains go"));

    let scene = scan
        .scenes
        .iter()
        .find(|scene| scene.rows.iter().any(|row| row.key == coupled))
        .unwrap();
    assert_eq!(scene.about, "Text in the code of the mod sample");
    assert_eq!(scene.notes[0], "in Shown");
    assert_eq!(scene.rows.len(), scene.notes.len());
}

#[test]
fn looking_through_code_stops_with_the_scan() {
    let root = tempfile::tempdir().unwrap();
    code_jar(&root.path().join("mods/sample.jar"), "sample", "1.0");
    let reading = std::sync::atomic::AtomicBool::new(false);
    let stopped = Scanner::new("en_us", "ko_kr", &[]).scan_controlled(
        root.path(),
        &ScanOptions::default(),
        &|| reading.load(Ordering::Relaxed),
        &|p| {
            if p.phase == ScanPhase::Read {
                reading.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(stopped, Err(ControlledScanError::Interrupted)));
}

#[test]
fn each_mod_jar_with_text_comes_with_its_ids_and_name() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let text = ("assets/demo/lang/en_us.json", LANG);
    for (file, metadata) in [
        (
            "forge.jar",
            (
                "META-INF/mods.toml",
                "[[mods]]\nmodId=\"twilightforest\"\ndisplayName=\"The Twilight Forest\"\n",
            ),
        ),
        (
            "fabric.jar",
            ("fabric.mod.json", r#"{"id":"create","name":"${name}"}"#),
        ),
        ("bare.jar", ("notes.txt", "")),
    ] {
        zip(&modpack.join("mods").join(file), &[metadata, text]);
    }
    zip(
        &modpack.join("mods/library.jar"),
        &[("fabric.mod.json", r#"{"id":"library"}"#)],
    );
    let options = ScanOptions {
        cache_dir: Some(tmp.path().join("cache")),
    };
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    for _ in 0..2 {
        let (result, _) = scanner.scan_with(&modpack, &options).unwrap();
        let mods: Vec<(&str, &str, Option<&str>)> = result
            .mods
            .iter()
            .map(|jar| (jar.path.as_str(), jar.ids[0].as_str(), jar.name.as_deref()))
            .collect();
        assert_eq!(
            mods,
            [
                ("mods/bare.jar", "demo", None),
                ("mods/fabric.jar", "create", None),
                (
                    "mods/forge.jar",
                    "twilightforest",
                    Some("The Twilight Forest")
                ),
            ]
        );
    }
}

#[test]
fn a_mods_own_target_files_leave_only_the_lines_they_lack() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/forest-1.0.jar"),
        &[
            (
                "assets/forest/lang/en_us.json",
                r#"{"block.oak":"Oak","block.root":"Root"}"#,
            ),
            // Hand-edited: a comment and a link.
            (
                "assets/forest/lang/ko_kr.json",
                "{\n  // https://example.net/forest\n  \"block.oak\": \"참나무 // 숲\",\n  \"block.root\": \"뿌리\"\n}",
            ),
            (
                "assets/forest_extra/lang/en_us.json",
                r#"{"item.map":"Map","item.key":"Key"}"#,
            ),
            (
                "assets/forest_extra/lang/ko_kr.json",
                r#"{"item.map":"지도"}"#,
            ),
        ],
    );
    let result = scan(modpack, &[]);
    let complete = result.target_entries(pair_for(
        &result,
        "mods/forest-1.0.jar!/assets/forest/lang/en_us.json",
    ));
    assert_eq!(complete["block.oak"], "참나무 // 숲");
    assert_eq!(complete["block.root"], "뿌리");
    let partial = result.target_entries(pair_for(
        &result,
        "mods/forest-1.0.jar!/assets/forest_extra/lang/en_us.json",
    ));
    assert_eq!(partial["item.map"], "지도");
    assert!(!partial.contains_key("item.key"));
}

/// The game shows none of it, so the mod is still to translate. A mistake in
/// the English file is no reason to leave the mod out.
#[test]
fn a_file_of_the_target_language_the_game_refuses_translates_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = &tmp.path().join("pack");
    let page = |name: &str| {
        format!(r#"{{"name": "{name}", "icon": "a:b", "category": "a:c", "pages": []"#)
    };
    let lines = "assets/gears/lang";
    let book = "assets/gears/patchouli_books/guide";
    zip(
        &modpack.join("mods/gears.jar"),
        &[
            (
                &format!("{lines}/en_us.json"),
                r#"{"cog": "Cogwheel", "shaft": "Shaft",}"#,
            ),
            (
                &format!("{lines}/ko_kr.json"),
                r#"{"cog": "톱니바퀴", "shaft": "축",}"#,
            ),
            (
                &format!("{book}/en_us/entries/a.json"),
                &(page("First steps") + "}"),
            ),
            (
                &format!("{book}/ko_kr/entries/a.json"),
                &(page("첫걸음") + ",}"),
            ),
            (
                &format!("{book}/en_us/entries/b.json"),
                &(page("The mill") + "}"),
            ),
            (
                &format!("{book}/ko_kr/entries/b.json"),
                &(page("방앗간") + "}"),
            ),
        ],
    );
    // Nothing at all is no language file either, and a pack nobody has put on
    // takes nothing from the others.
    zip(
        &modpack.join("mods/empty.jar"),
        &[
            ("assets/empty/lang/en_us.json", r#"{"a": "One"}"#),
            ("assets/empty/lang/ko_kr.json", "\n"),
            ("assets/blank/lang/ja_jp.json", r#"{"a": "一",}"#),
        ],
    );
    zip(
        &modpack.join("resourcepacks/Off.zip"),
        &[("assets/off/lang/ko_kr.json", r#"{"a": "하나",}"#)],
    );
    // One comma too few, and every other line is as somebody wrote it.
    zip(
        &modpack.join("mods/belts.jar"),
        &[
            (
                "assets/belts/lang/en_us.json",
                r#"{"belt": "Belt", "chain": "Chain", "drive": "Drive", "list": "List"}"#,
            ),
            (
                "assets/belts/lang/ko_kr.json",
                "{\n  \"belt\": \"벨트\"\n  \"chain\": \"사슬\",\n  \"drive\": \"Drive\",\n  \"list\": [\"목록\"]\n}",
            ),
        ],
    );
    let options = ScanOptions {
        cache_dir: Some(tmp.path().join("cache")),
    };
    // The second time out of the cache.
    for _ in 0..2 {
        let scanner = Scanner::new("en_us", "ko_kr", &[]);
        let (result, _) = scanner.scan_with(modpack, &options).unwrap();
        assert_eq!(result.unread().count(), 0);
        assert!(result.passed_over.iter().eq(["belts", "empty", "gears"]));
        let belts = pair_for(&result, "mods/belts.jar!/assets/belts/lang/en_us.json");
        let there: Vec<_> = result.target_entries(belts).values().cloned().collect();
        assert_eq!(there, ["벨트", "사슬"]);
        let of = |path: &str| {
            let pair = pair_for(&result, &format!("mods/gears.jar!/{path}"));
            let source = result.source_entries(pair).unwrap();
            (source.len(), result.target_entries(pair).len())
        };
        assert_eq!(of(&format!("{lines}/en_us.json")), (2, 0));
        assert_eq!(of(&format!("{book}/en_us/entries/a.json")), (1, 0));
        assert_eq!(of(&format!("{book}/en_us/entries/b.json")), (1, 1));
    }
}

#[test]
fn target_lines_in_always_on_folders_count_for_the_mods_they_translate() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/demo.jar"),
        &[
            (
                "assets/demo/lang/en_us.json",
                r#"{"a":"Apple","b":"Bread","c":"Cake"}"#,
            ),
            (
                "assets/demo/lang/en_us.lang",
                "item.demo.wand.name=Wand\nitem.demo.rod.name=Rod\n",
            ),
        ],
    );
    write(
        &modpack.join("kubejs/assets/demo/lang/ko_kr.json"),
        r#"{"a":"사과","b":"빵"}"#,
    );
    write(
        &modpack.join("resources/demo/lang/ko_kr.lang"),
        "item.demo.wand.name=지팡이\n",
    );
    zip(
        &modpack.join("resourcepacks/Patch.zip"),
        &[("assets/demo/lang/ko_kr.json", r#"{"b":"식빵"}"#)],
    );
    options(&modpack.join("options.txt"), &["file/Patch.zip"]);
    let result = scan(modpack, &[]);
    let modern = result.target_entries(pair_for(
        &result,
        "mods/demo.jar!/assets/demo/lang/en_us.json",
    ));
    assert_eq!(modern["a"], "사과");
    assert_eq!(modern["b"], "식빵", "a selected pack is above KubeJS");
    assert!(!modern.contains_key("c"));
    let legacy = result.target_entries(pair_for(
        &result,
        "mods/demo.jar!/assets/demo/lang/en_us.lang",
    ));
    assert_eq!(legacy["item.demo.wand.name"], "지팡이");
    assert!(!legacy.contains_key("item.demo.rod.name"));
}

#[test]
fn a_thing_a_modpack_calls_otherwise_is_translated_by_its_new_name() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/demo.jar"),
        &[
            (
                "assets/demo/lang/en_us.json",
                r#"{"axe":"Fluix Axe","ore":"Quartz Ore","ram":"Mountain Ram"}"#,
            ),
            (
                "assets/demo/lang/ko_kr.json",
                r#"{"axe":"플루익스 도끼","ore":"석영 광석"}"#,
            ),
        ],
    );
    let pack = "kubejs/assets/demo/lang/en_us.json";
    write(
        &modpack.join(pack),
        r#"{"axe":"Shimmer Axe","ore":"Quartz Ore"}"#,
    );
    let result = scan(modpack, &[]);
    let lines = |path: &str| {
        let lane = result.lane_entries(pair_for(&result, path), &|| false);
        lane.unwrap().unwrap()
    };
    let (source, existing) = lines(pack);
    assert_eq!(source["axe"], "Shimmer Axe");
    assert!(!existing.contains_key("axe"), "that is the old name");
    assert_eq!(existing["ore"], "석영 광석");
    let (source, _) = lines("mods/demo.jar!/assets/demo/lang/en_us.json");
    assert_eq!(source.keys().collect::<Vec<_>>(), ["ram"]);
}

#[test]
fn the_games_own_lines_in_a_resource_pack_are_not_translated_again() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let mut lines = vanilla::lang_file("en_us").unwrap();
    lines.insert("menu.quit".to_owned(), "Back to the Desk".to_owned());
    zip(
        &modpack.join("resourcepacks/Menu.zip"),
        &[(
            "assets/minecraft/lang/en_us.json",
            &serde_json::to_string(&lines).unwrap(),
        )],
    );
    options(&modpack.join("options.txt"), &["file/Menu.zip"]);
    let result = scan(modpack, &[]);
    let kept = source_entries(
        &result,
        "resourcepacks/Menu.zip!/assets/minecraft/lang/en_us.json",
    );
    assert_eq!(kept.keys().collect::<Vec<_>>(), ["menu.quit"]);
}

#[test]
fn book_pages_in_a_selected_pack_are_the_mods_translation() {
    const PAGE: &str = "assets/botania/patchouli_books/lexicon/en_us/entries/basics/pool.json";
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    let page = |name: &str, text: &str| {
        format!(r#"{{"name":"{name}","pages":[{{"type":"patchouli:text","text":"{text}"}}]}}"#)
    };
    zip(
        &modpack.join("mods/botania.jar"),
        &[
            (PAGE, &page("Mana Pool", "It stores mana.")),
            (
                "assets/ae2/ae2guide/index.md",
                "# Start\n\nCables carry channels.\n",
            ),
        ],
    );
    let translated = PAGE.replace("en_us", "ko_kr");
    zip(
        &modpack.join("resourcepacks/Low.zip"),
        &[
            (&translated, &page("낮은 팩", "낮은 팩의 쪽이에요.")),
            (
                "assets/ae2/ae2guide/_ko_kr/index.md",
                "# 시작\n\n케이블이 채널을 옮겨요.\n",
            ),
        ],
    );
    write(
        &modpack.join("resourcepacks/High").join(&translated),
        &page("마나 연못", "마나를 저장해요."),
    );
    let source = format!("mods/botania.jar!/{PAGE}");
    let guide = "mods/botania.jar!/assets/ae2/ae2guide/index.md";
    let work = |result: &ScanResult| {
        result
            .all_translation_pairs()
            .map(|pair| pair.source_path.clone())
            .collect::<BTreeSet<_>>()
    };

    // Installed but not selected: the game shows none of it.
    let off = scan(modpack, &[]);
    assert!(off.target_entries(pair_for(&off, &source)).is_empty());
    assert!(work(&off).contains(guide));

    options(&modpack.join("options.txt"), &["file/Low.zip", "file/High"]);
    let on = scan(modpack, &[]);
    let pair = pair_for(&on, &source);
    assert_eq!(
        pair.target_path.as_deref(),
        Some(format!("resourcepacks/High/{translated}").as_str())
    );
    let existing = on.target_entries(pair);
    assert_eq!(existing["name"], "마나 연못");
    assert_eq!(existing["pages[0].text"], "마나를 저장해요.");
    assert!(!work(&on).contains(guide));
}

#[test]
fn guide_pages_already_in_the_target_language_are_not_work() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    zip(
        &modpack.join("mods/ae2.jar"),
        &[
            ("assets/ae2/ae2guide/index.md", "# Start\n\nHello world.\n"),
            (
                "assets/ae2/ae2guide/config/channels.md",
                "# Channels\n\nCables carry channels.\n",
            ),
            (
                "assets/ae2/ae2guide/_ko_kr/index.md",
                "# 시작\n\n안녕하세요.\n",
            ),
            (
                "assets/ae2/ae2guide/_de_de/config/channels.md",
                "# Kanäle\n",
            ),
            ("assets/ae2/ae2guide/assets/diagram.png", "png"),
        ],
    );
    zip(
        &modpack.join("mods/oritech.jar"),
        &[
            (
                "assets/oracle_index/books/oritech/content/_meta.json",
                r#"{"motor.mdx": "Motor"}"#,
            ),
            (
                "assets/oracle_index/books/oritech/content/motor.mdx",
                "---\ntitle: Motor\n---\n\nSpins.\n",
            ),
            (
                "assets/oracle_index/books/oritech/translated/ko_kr/content/motor.mdx",
                "---\ntitle: 모터\n---\n\n돌아요.\n",
            ),
        ],
    );
    zip(
        &modpack.join("mods/mi.jar"),
        &[
            (
                "assets/mi/mi_guidebook/index.md",
                "---\nnavigation:\n  title: Start\n---\n\nAll about steam.\n",
            ),
            ("assets/mi/sounds/sources.md", "Recorded at home.\n"),
        ],
    );
    let result = scan(&modpack, &[]);
    let work: BTreeSet<&str> = result
        .source_only_files
        .iter()
        .map(|pair| pair.source_path.as_str())
        .collect();
    assert_eq!(
        work,
        BTreeSet::from([
            "mods/ae2.jar!/assets/ae2/ae2guide/config/channels.md",
            "mods/mi.jar!/assets/mi/mi_guidebook/index.md",
            "mods/oritech.jar!/assets/oracle_index/books/oritech/content/_meta.json",
        ])
    );
    assert!(result.paired_files.is_empty());
    assert!(result.target_only_files.is_empty());
    let there = result.translated_pages();
    let there = there.map(|(page, theirs)| [&*page.input_path, &*theirs.input_path]);
    assert_eq!(
        there.collect::<Vec<_>>(),
        [
            [
                "mods/ae2.jar!/assets/ae2/ae2guide/index.md",
                "mods/ae2.jar!/assets/ae2/ae2guide/_ko_kr/index.md",
            ],
            [
                "mods/oritech.jar!/assets/oracle_index/books/oritech/content/motor.mdx",
                "mods/oritech.jar!/assets/oracle_index/books/oritech/translated/ko_kr/content/motor.mdx",
            ],
        ]
    );
}

/// The game opens the page on top, whichever the scan came to first.
#[test]
fn a_guide_page_the_pack_rewrote_is_the_one_to_translate() {
    const PAGE: &str = "assets/ae2/ae2guide/index.md";
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path();
    zip(
        &modpack.join("mods/ae2.jar"),
        &[
            (PAGE, "# Start\n\nHello world.\n"),
            ("assets/ae2/ae2guide/channels.md", "Cables.\n"),
        ],
    );
    zip(
        &modpack.join("resourcepacks/Off.zip"),
        &[(PAGE, "# Not selected\n")],
    );
    write(
        &modpack.join("kubejs").join(PAGE),
        "# Start here\n\nWelcome to the pack.\n",
    );
    let work = || {
        let result = scan(modpack, &[]);
        let pairs = result.source_only_files.into_iter();
        pairs.map(|pair| pair.source_path).collect::<BTreeSet<_>>()
    };
    let own = format!("kubejs/{PAGE}");
    let other = "mods/ae2.jar!/assets/ae2/ae2guide/channels.md".to_owned();
    assert_eq!(work(), BTreeSet::from([own, other.clone()]));

    options(&modpack.join("options.txt"), &["file/Off.zip"]);
    let selected = format!("resourcepacks/Off.zip!/{PAGE}");
    assert_eq!(work(), BTreeSet::from([selected, other]));
}

/// `lines` in letters of five by seven dots, each two pixels wide, on grey.
fn sign(lines: &[&str]) -> Vec<u8> {
    const LETTERS: [(char, [u8; 7]); 8] = [
        ('E', [31, 16, 16, 30, 16, 16, 31]),
        ('I', [14, 4, 4, 4, 4, 4, 14]),
        ('N', [17, 25, 21, 21, 19, 17, 17]),
        ('O', [14, 17, 17, 17, 17, 17, 14]),
        ('P', [30, 17, 17, 30, 16, 16, 16]),
        ('S', [15, 16, 16, 14, 1, 1, 30]),
        ('T', [31, 4, 4, 4, 4, 4, 4]),
        ('X', [17, 10, 4, 4, 4, 10, 17]),
    ];
    let (width, height) = (160u32, 24 * lines.len() as u32 + 16);
    let mut pixels = vec![[90, 90, 90, 255]; (width * height) as usize];
    for (line, words) in lines.iter().enumerate() {
        for (at, letter) in words.chars().enumerate() {
            let (_, rows) = LETTERS.iter().find(|(name, _)| *name == letter).unwrap();
            for (y, row) in (0..14).map(|y| (y, rows[y / 2])) {
                for x in (0..10).filter(|x| row >> (4 - x / 2) & 1 == 1) {
                    let (x, y) = (12 + at * 13 + x, 12 + line * 24 + y);
                    pixels[y * width as usize + x] = [250, 250, 250, 255];
                }
            }
        }
    }
    let picture = textures::Rgba {
        width,
        height,
        pixels,
    };
    picture.png()
}

/// Colour that runs from one side to the other.
fn scenery(width: u32, height: u32) -> Vec<u8> {
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let pixels = pixels.map(|(x, y)| [(x * 255 / width) as u8, (y * 255 / height) as u8, 60, 255]);
    let picture = textures::Rgba {
        width,
        height,
        pixels: pixels.collect(),
    };
    picture.png()
}

fn pack(path: &Path, members: &[(&str, &[u8])]) {
    let members: Vec<NewMember<'_>> = members
        .iter()
        .map(|&(name, data)| NewMember {
            name,
            data,
            deflate: false,
        })
        .collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, write_zip(&members).unwrap()).unwrap();
}

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn pictures(result: &ScanResult) -> Vec<&str> {
    let pictures = result.textures.iter();
    pictures.map(|picture| picture.path.as_str()).collect()
}

fn with_pictures() -> Scanner {
    Scanner::new("en_us", "ko_kr", &[]).with_pictures(true)
}

#[test]
fn pictures_a_player_reads_are_found_and_no_others() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let (words, plain) = (sign(&["OPTIONS", "EXIT"]), scenery(320, 64));
    let font = br#"{"providers": [{"type": "bitmap", "file": "a:gui/letters.png"}]}"#;
    pack(
        &modpack.join("mods/a.jar"),
        &[
            (
                "META-INF/mods.toml",
                b"[[mods]]\nmodId = \"a\"\ndisplayName = \"Anvil\"\n",
            ),
            ("assets/a/textures/gui/title.png", &words),
            ("assets/a/textures/gui/plain.png", &plain),
            ("assets/a/textures/gui/moving.png", &words),
            ("assets/a/textures/gui/moving.png.mcmeta", b"{}"),
            ("assets/a/textures/gui/letters.png", &words),
            ("assets/a/font/default.json", font),
            ("assets/a/textures/item/sword.png", &words),
            ("assets/a/textures/gui/broken.png", b"PNG"),
            ("assets/a/ae2guide/pic/screen.png", &words),
            ("assets/a/ae2guide/_es_es/pic/screen.png", &words),
        ],
    );
    // The pack's own are few and drawn in every style: somebody looks at all
    // that are no icons.
    put(&modpack.join("config/fancymenu/assets/exit.png"), &plain);
    put(
        &modpack.join("config/fancymenu/assets/dot.png"),
        &scenery(32, 32),
    );
    let options = ScanOptions {
        cache_dir: Some(tmp.path().join("cache")),
    };
    // Kept from the first scan, the second finds the same.
    for _ in 0..2 {
        let (result, _) = with_pictures().scan_with(&modpack, &options).unwrap();
        assert_eq!(
            pictures(&result),
            [
                "mods/a.jar!/assets/a/textures/gui/title.png",
                "mods/a.jar!/assets/a/ae2guide/pic/screen.png",
                "config/fancymenu/assets/exit.png",
            ]
        );
        let [title, _, exit] = &result.textures[..] else {
            unreachable!()
        };
        assert_eq!((title.width, title.height), (160, 64));
        assert!(title.coarse && !exit.coarse);
        assert_eq!(result.mods[0].name.as_deref(), Some("Anvil"));
    }
    assert!(scan(&modpack, &[]).textures.is_empty());
}

#[test]
fn a_picture_that_quests_or_menus_name_counts_wherever_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let plain = scenery(320, 64);
    pack(
        &modpack.join("mods/ours.jar"),
        &[
            ("fabric.mod.json", br#"{"id": "ours-of-them"}"#),
            ("assets/ours/textures/text/notice.png", &plain),
            ("assets/ours/textures/text/nobody_names_it.png", &plain),
            ("assets/ours/textures/text/small.png", &scenery(32, 32)),
            ("assets/ours/textures/text/moving.png", &plain),
            ("assets/ours/textures/text/moving.png.mcmeta", b"{}"),
            ("assets/ours/textures/item/coin.png", &plain),
        ],
    );
    write(
        &modpack.join("config/ftbquests/quests/chapters/start.snbt"),
        r#"{ id: "1", images: [
            { image: "ours:textures/text/notice.png" }
            { image: "ours:textures/text/small.png" }
            { image: "ours:textures/text/moving.png" }
            { image: "ours:textures/item/coin.png" }
        ] }"#,
    );
    write(
        &modpack.join("kubejs/assets/questtexts/lang/en_us.json"),
        r#"{"a.image0": "{image:ours:textures/pages/icons/map.png width:100}"}"#,
    );
    let map = "kubejs/assets/ours/textures/pages/icons/map.png";
    put(&modpack.join(map), &plain);
    write(
        &modpack.join("config/fancymenu/customization/title.txt"),
        "type = fancymenu_layout\nelement {\n  source = [source:local]/menu data/icons/Exit.png\n}\n",
    );
    put(&modpack.join("menu data/icons/Exit.png"), &plain);
    let options = ScanOptions {
        cache_dir: Some(tmp.path().join("cache")),
    };
    let expected = [
        map,
        "menu data/icons/Exit.png",
        "mods/ours.jar!/assets/ours/textures/text/notice.png",
    ];
    // Read, and then kept from before; and the same when somebody translates.
    for _ in 0..2 {
        let (result, _) = with_pictures().scan_with(&modpack, &options).unwrap();
        assert_eq!(pictures(&result), expected);
        let scan = with_pictures().scan_controlled(&modpack, &options, &|| false, &|_| {});
        assert_eq!(pictures(&scan.unwrap().0), expected);
    }
}

#[test]
fn of_one_picture_in_several_packs_the_one_the_game_shows_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let title = "assets/a/textures/gui/title.png";
    pack(&modpack.join("mods/a.jar"), &[(title, &sign(&["OPTIONS"]))]);
    pack(
        &modpack.join("resourcepacks/On.zip"),
        &[(title, &sign(&["EXIT", "OPTIONS"]))],
    );
    pack(
        &modpack.join("resourcepacks/Off.zip"),
        &[(title, &sign(&["EXIT"]))],
    );
    options(&modpack.join("options.txt"), &["file/On.zip"]);
    let result = with_pictures().scan(&modpack).unwrap();
    let on = format!("resourcepacks/On.zip!/{title}");
    assert_eq!(pictures(&result), [on.as_str()]);
}
