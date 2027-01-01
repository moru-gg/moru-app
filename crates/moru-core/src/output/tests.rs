use std::fs;
use std::path::Path;

use serde_json::Value;

use super::*;
use crate::archive::{Archive, NewMember};
use crate::mangchi::Translation;
use crate::scanner::Scanner;

pub(crate) fn write(path: &Path, text: &str) -> String {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    path.to_string_lossy().into_owned()
}

/// A jar at `modpack/mods/<name>` holding `members`.
pub(crate) fn jar(tmp: &Path, name: &str, members: &[(&str, &str)]) {
    let members: Vec<NewMember<'_>> = members
        .iter()
        .map(|(name, data)| NewMember {
            name,
            data: data.as_bytes(),
            deflate: true,
        })
        .collect();
    let path = tmp.join("modpack/mods").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, archive::write_zip(&members).unwrap()).unwrap();
}

pub(crate) fn entries(pairs: &[(&str, &str)]) -> Entries {
    pairs
        .iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

pub(crate) fn file(
    source: &str,
    fresh: &[(&str, &str)],
    full: &[(&str, &str)],
    namespace: &str,
) -> FileOutput {
    FileOutput {
        source_path: source.to_owned(),
        fresh: entries(fresh),
        full: entries(full),
        namespace: namespace.to_owned(),
        ..FileOutput::default()
    }
}

pub(crate) fn config(tmp: &Path) -> OutputConfig {
    OutputConfig::new(
        &tmp.join("modpack").to_string_lossy(),
        &tmp.join("out").to_string_lossy(),
    )
}

fn read_json(path: &str) -> Entries {
    Format::Json.parse(Path::new(path)).unwrap()
}

#[test]
fn routes_by_where_the_file_lives() {
    for (path, expected) in [
        ("kubejs/assets/test/lang/en_us.json", Route::Override),
        (
            "config/ftbquests/quests/chapters/intro.snbt",
            Route::Override,
        ),
        ("patchouli_books/book/en_us/entries/a.json", Route::Override),
        ("mods/m.jar!/assets/m/lang/en_us.json", Route::ResourcePack),
        (
            "mods/kubejs.jar!/assets/kubejs/lang/en_us.json",
            Route::ResourcePack,
        ),
        (
            "mods/a.jar!/META-INF/jarjar/b.jar!/assets/fzzy_config/lang/en_us.lang",
            Route::ResourcePack,
        ),
        (
            "config/m.zip!/assets/m/lang/en_us.json",
            Route::SkipExtracted,
        ),
        (
            "resourcepacks/pack/assets/m/lang/en_us.json",
            Route::ResourcePack,
        ),
        (
            "resourcepacks/pack.zip!/assets/m/lang/en_us.json",
            Route::ResourcePack,
        ),
        (
            "config/openloader/resources/pack.zip!/assets/m/lang/en_us.json",
            Route::ResourcePack,
        ),
        (
            "mods/m.jar!/data/m/patchouli_books/b/en_us/x.json",
            Route::SkipJarData,
        ),
        (
            "mods/m.jar!/config/something/en_us.json",
            Route::SkipExtracted,
        ),
        (
            "mods/m.jar!/assets/m/patchouli_books/b/en_us/x.json",
            Route::ResourcePack,
        ),
        ("config/extracted/en_us.json", Route::Override),
    ] {
        assert_eq!(route_for(path), expected, "{path}");
    }
    assert_eq!(jar_name_for("mods/m.jar!/data/x.json"), "m.jar");
    assert_eq!(jar_name_for("config/x.json"), "");
}

#[test]
fn of_two_language_files_only_the_one_the_game_reads_is_translated() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[
            (
                "assets/m/lang/en_us.json",
                r#"{"item.m.wand": "Brass Wand"}"#,
            ),
            ("assets/m/lang/en_US.lang", "item.wand.name=Copper Wand\n"),
            ("assets/alone/lang/en_us.lang", "name=Something Else\n"),
        ],
    );
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let scan = scanner.scan(&tmp.path().join("modpack")).unwrap();
    let paths = |version: Option<&str>| -> Vec<String> {
        let found = installable(&scan, version, &|| false).unwrap().pairs;
        let paths = found.iter().map(|pair| pair.source_path.as_str());
        let mut paths: Vec<String> = paths
            .map(|path| path.trim_start_matches("mods/m.jar!/assets/").to_owned())
            .collect();
        paths.sort_unstable();
        paths
    };
    let (alone, lines, json) = (
        "alone/lang/en_us.lang",
        "m/lang/en_US.lang",
        "m/lang/en_us.json",
    );
    assert_eq!(paths(Some("1.21.1")), [alone, json]);
    assert_eq!(paths(Some("1.12.2")), [alone, lines]);
    assert_eq!(paths(None), [alone, lines, json]);
}

/// Nobody here writes into such a file.
#[test]
fn what_only_a_mod_reads_is_the_game_mods_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let path = "data/m/villager_trade/lamp.json";
    let trade = r#"{"gives": {"components": {"minecraft:item_name": "Old Lamp"}}}"#;
    jar(tmp.path(), "m.jar", &[(path, trade)]);
    let scanner = Scanner::new("en_us", "ko_kr", &[]);
    let scan = scanner.scan(&tmp.path().join("modpack")).unwrap();
    let found = installable(&scan, Some("26.3"), &|| false).unwrap();
    assert!(found.pairs.is_empty());
    let only: Vec<&str> = found
        .only_mod
        .iter()
        .map(|pair| &*pair.source_path)
        .collect();
    assert_eq!(only, [format!("mods/m.jar!/{path}")]);
}

/// The game keeps what a player has done by the names of the criteria.
#[test]
fn what_is_left_to_do_is_for_the_game_mod_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let (goal, done) = ("Obtain Dirt Acorn", "흙 도토리 얻기");
    let criteria = format!(r#""criteria": {{"{goal}": {{"trigger": "minecraft:impossible"}}}}"#);
    let bare = "kubejs/data/oaks/advancement/bare.json";
    write(&modpack.join(bare), &format!("{{{criteria}}}"));
    let titled = "kubejs/data/oaks/advancement/titled.json";
    let title = r#""display": {"title": "Old Oaks", "description": {"translate": "oaks.old"}}"#;
    write(&modpack.join(titled), &format!("{{{title}, {criteria}}}"));
    let script = "config/triumph/script/oaks.txt";
    write(&modpack.join(script), &format!("addCriteria(\"{goal}\")\n"));

    let scan = Scanner::new("en_us", "ko_kr", &[]).scan(&modpack).unwrap();
    let found = installable(&scan, Some("1.21.1"), &|| false).unwrap();
    let paths = |pairs: &[&LanguageFilePair]| -> Vec<String> {
        let paths = pairs.iter().map(|pair| pair.source_path.clone());
        paths.collect()
    };
    assert_eq!(paths(&found.pairs), [titled]);
    assert_eq!(paths(&found.only_mod), [bare, script]);

    let korean = |path: &str| {
        let pair = scan
            .all_translation_pairs()
            .find(|pair| pair.source_path == path)
            .unwrap();
        let source = scan.source_entries(pair).unwrap();
        let translated = |(key, text): (&String, &String)| {
            let text = if text == goal {
                done
            } else {
                "오래된 참나무"
            };
            (key.clone(), text.to_owned())
        };
        let full: Entries = source.iter().map(translated).collect();
        FileOutput {
            source_path: path.to_owned(),
            fresh: full.clone(),
            full,
            source,
            ..FileOutput::default()
        }
    };
    let files = [bare, titled, script].map(korean);
    let config = config(tmp.path());
    let result = generate(&config, &files).unwrap();
    assert_eq!(result.override_files.len(), 1);
    let written = fs::read_to_string(&result.override_files[0]).unwrap();
    assert!(written.contains("오래된 참나무") && written.contains(goal));
    assert!(!written.contains(done));
    for file in &files {
        let made = Translation::of(&config, std::slice::from_ref(file));
        assert!(made.shown.values().any(|text| text == done));
        assert!(made.mods.is_empty());
    }
}

#[test]
fn tips_that_a_screen_shows_are_written_and_known_to_the_game_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let modpack = tmp.path().join("modpack");
    let tips = "config/fancymenu/assets/tips.txt";
    write(
        &modpack.join("config/fancymenu/customization/loading.txt"),
        &format!(
            "type = fancymenu_layout\nelement {{\n  source = {{\"placeholder\":\"randomtext\",\"values\":{{\"path\":\"{tips}\"}}}}\n  element_type = text_v2\n}}\n"
        ),
    );
    write(
        &modpack.join(tips),
        "Lamps burn oil.\r\n\r\nKeep them fed.\r\n",
    );
    // Nobody shows this one.
    write(
        &modpack.join("config/fancymenu/assets/notes.txt"),
        "Lamps are not done yet.\n",
    );
    let scan = Scanner::new("en_us", "ko_kr", &[]).scan(&modpack).unwrap();
    let found = installable(&scan, Some("1.20.1"), &|| false).unwrap();
    // The layout itself has no words.
    let has_rows = |pair: &&&LanguageFilePair| {
        let rows = scan.source_entries(pair);
        rows.is_some_and(|rows| !rows.is_empty())
    };
    let [pair] = found.pairs.iter().filter(has_rows).collect::<Vec<_>>()[..] else {
        panic!("one file with lines: {:?}", found.pairs);
    };
    assert_eq!(pair.source_path, tips);
    assert!(found.only_mod.is_empty());

    let mut lines = file(
        tips,
        &[
            ("page.1.0", "등불은 기름을 먹어요."),
            ("page.2.0", "꺼지지 않게 채워 주세요."),
        ],
        &[
            ("page.1.0", "등불은 기름을 먹어요."),
            ("page.2.0", "꺼지지 않게 채워 주세요."),
        ],
        "",
    );
    lines.source = scan.source_entries(pair).unwrap();
    let config = config(tmp.path());
    let result = generate(&config, std::slice::from_ref(&lines)).unwrap();
    assert_eq!(result.override_files.len(), 1);
    assert_eq!(
        fs::read_to_string(&result.override_files[0]).unwrap(),
        "등불은 기름을 먹어요.\r\n\r\n꺼지지 않게 채워 주세요.\r\n"
    );
    let lock = result.lock.unwrap();
    assert!(lock.files().contains_key(&format!("overrides/{tips}")));
    let made = Translation::of(&config, &[lines]);
    assert!(
        made.shown
            .values()
            .any(|text| text == "등불은 기름을 먹어요.")
    );
}

/// Cobblemon makes the id of a pokémon out of the `name` in its file: with a
/// translated one the pokémon would be gone.
#[test]
fn a_file_with_names_its_mod_makes_ids_of_is_written_nowhere() {
    let tmp = tempfile::tempdir().unwrap();
    let species = "data/cobblemon/species/generation1/bulbasaur.json";
    let of_mod = r#"{"name": "Bulbasaur", "primaryType": "grass", "forms": [{"name": "Mega"}]}"#;
    let lines = r#"{"cobblemon.species.bulbasaur.name": "Bulbasaur"}"#;
    let lang = "assets/cobblemon/lang/en_us.json";
    jar(
        tmp.path(),
        "cobblemon.jar",
        &[(lang, lines), (species, of_mod)],
    );
    let modpack = tmp.path().join("modpack");
    for folder in ["kubejs", "datapacks/more", "config/openloader/data/more"] {
        write(&modpack.join(folder).join(species), of_mod);
    }

    let scan = Scanner::new("en_us", "ko_kr", &[]).scan(&modpack).unwrap();
    let korean = |pair: &LanguageFilePair| {
        let source = scan.source_entries(pair).unwrap();
        let lines = source.keys().map(|key| (key.as_str(), "이상해씨"));
        let lines: Vec<_> = lines.collect();
        file(&pair.source_path, &lines, &lines, &pair.namespace)
    };
    let found = installable(&scan, None, &|| false).unwrap().pairs;
    let mut files: Vec<FileOutput> = found.into_iter().map(korean).collect();
    // As if their names had been found: those are for the game mod alone.
    let name = [("name", "이상해씨")];
    for folder in ["mods/cobblemon.jar!", "kubejs"] {
        let path = format!("{folder}/{species}");
        assert_eq!(route_for(&path), Route::GameMod);
        files.push(file(&path, &name, &name, "cobblemon"));
    }
    let config = config(tmp.path());
    generate(&config, &files).unwrap();

    let mut written = Vec::new();
    let mut folders = vec![tmp.path().join("out")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                written.push(path.to_string_lossy().into_owned());
            }
        }
    }
    let is_in = |name: &str| written.iter().any(|path| path.contains(name));
    assert!(is_in("ko_kr.json"), "{written:?}");
    assert!(!is_in("species"), "{written:?}");
}

#[test]
fn pack_formats_follow_the_release_table() {
    for (version, expected) in [
        ("1.8.9", 1),
        ("1.10.2", 2),
        ("1.12.2", 3),
        ("1.16.1", 5),
        ("1.16.2", 6),
        ("1.19.3", 12),
        ("1.20.1", 15),
        ("1.20.4", 22),
        ("1.21.1", 34),
        ("1.21.8", 64),
        ("1.21.9", 69),
        ("1.21.10", 69),
        ("1.21.11", 75),
        ("26.1", 84),
        ("26.1.2", 84),
        ("26.2", 88),
        ("26.3", 97),
        ("26.4", 104),
        ("Minecraft 1.11.2 Forge", 3),
        ("v1.20.1", 15),
        ("27.1", 104),
        ("1.5.2", 15),
        ("not-a-version", 15),
        ("", 15),
    ] {
        assert_eq!(
            pack_format_for_minecraft_version(Some(version), DEFAULT_PACK_FORMAT),
            expected,
            "{version}"
        );
    }
    assert_eq!(pack_format_for_minecraft_version(None, 22), 22);
    assert_eq!(pack_format_for_minecraft_version(Some("garbage"), 22), 22);
    assert_eq!(pack_format_for_minecraft_version(Some("1.12.2"), 22), 3);
}

#[test]
fn locale_replacement_keeps_case_style() {
    assert_eq!(
        replace_locale_in_path("assets/foo/lang/en_us.json", "en_us", "ko_kr", true),
        "assets/foo/lang/ko_kr.json"
    );
    assert_eq!(
        replace_locale_in_path("assets/foo/lang/en_US.lang", "en_us", "ko_kr", true),
        "assets/foo/lang/ko_KR.lang"
    );
    assert_eq!(
        replace_locale_in_path("assets/foo/lang/en_US.lang", "en_us", "ko_kr", false),
        "assets/foo/lang/ko_kr.lang"
    );
    assert_eq!(
        replace_locale_in_path("a/xen_us/en_usx/EN_US", "en_us", "ko_kr", true),
        "a/xen_us/en_usx/KO_KR"
    );
    assert_eq!(
        replace_locale_in_path("en_usen_us/en_us", "en_us", "ko_kr", true),
        "en_usen_us/ko_kr"
    );
}

#[test]
fn resourcepack_lang_is_fresh_only_with_mcmeta() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[(
            "assets/m/lang/en_us.json",
            r#"{"a": "Alpha", "b": "Beta", "c": "Gamma"}"#,
        )],
    );
    let config = config(tmp.path());
    let result = generate(
        &config,
        &[file(
            "mods/m.jar!/assets/m/lang/en_us.json",
            &[("a", "알파"), ("c", "감마")],
            &[("a", "알파"), ("b", "베타"), ("c", "감마")],
            "m",
        )],
    )
    .unwrap();
    let out = join(&config.output_dir, "resourcepack/assets/m/lang/ko_kr.json");
    assert!(
        result
            .resourcepack_files
            .iter()
            .map(Path::new)
            .eq([Path::new(&out)])
    );
    assert_eq!(read_json(&out), entries(&[("a", "알파"), ("c", "감마")]));
    let mcmeta = fs::read_to_string(result.pack_mcmeta.unwrap()).unwrap();
    assert!(mcmeta.contains("\"pack_format\": 15") && mcmeta.contains("moru.gg"));
    assert_eq!(fs::read(result.pack_icon.unwrap()).unwrap(), PACK_ICON);
}

#[test]
fn mcmeta_switches_to_min_max_format_at_65() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config(tmp.path());
    config.pack_format = 69;
    let path = write_pack_mcmeta(&config).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("\"min_format\": 69") && text.contains("\"max_format\": 69"));
    assert!(!text.contains("pack_format"));
}

#[test]
fn same_namespace_sources_merge_into_one_lang_file() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", r#"{"a": "Alpha"}"#)],
    );
    write(
        &tmp.path()
            .join("modpack/resourcepacks/pack/assets/m/lang/en_us.json"),
        r#"{"b": "Beta"}"#,
    );
    let result = generate(
        &config(tmp.path()),
        &[
            file(
                "mods/m.jar!/assets/m/lang/en_us.json",
                &[("a", "알파")],
                &[("a", "알파")],
                "m",
            ),
            file(
                "resourcepacks/pack/assets/m/lang/en_us.json",
                &[("b", "베타")],
                &[("b", "베타")],
                "m",
            ),
        ],
    )
    .unwrap();
    assert_eq!(result.resourcepack_files.len(), 1);
    assert_eq!(
        read_json(&result.resourcepack_files[0]),
        entries(&[("a", "알파"), ("b", "베타")])
    );
}

/// One file the game can't read, and it passes over every other one of that
/// name, the resource pack's too.
#[test]
fn lines_the_game_would_pass_over_have_another_name_too() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config(tmp.path());
    config.passed_over = ["gears".to_owned()].into();
    let all = [("cog", "톱니바퀴"), ("shaft", "축")];
    let files = [
        file(
            "mods/gears.jar!/assets/gears/lang/en_us.json",
            &all[..1],
            &all,
            "",
        ),
        // Its own translation has nothing wrong with it, but is lost as well.
        file(
            "mods/nuts.jar!/assets/gears/lang/en_us.json",
            &[],
            &[("nut", "너트")],
            "",
        ),
        file(
            "mods/other.jar!/assets/other/lang/en_us.json",
            &all,
            &all,
            "",
        ),
    ];
    generate(&config, &files).unwrap();
    let assets = Path::new(&config.resourcepack_dir()).join("assets");
    let read = |name: &str| read_json(&assets.join(name).to_string_lossy());
    assert_eq!(read("gears/lang/ko_kr.json"), entries(&all[..1]));
    assert_eq!(
        read("moru.gears/lang/ko_kr.json"),
        entries(&[all[0], ("nut", "너트"), all[1]])
    );
    let mut names: Vec<_> = fs::read_dir(assets)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["gears", "moru.gears", "other"]);

    // What the mods say by themselves makes no pack.
    let made = generate(&config, &files[1..2]).unwrap();
    assert!(made.resourcepack_files.is_empty());
}

/// owo-lib reads such a line as a text component; one of its texts under a
/// key of its own is nothing the game asks for.
#[test]
fn a_component_among_the_lines_is_written_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config(tmp.path());
    let source = r##"{"a.name": "Name", "b.toggle": ["", {"text": "[", "color": "gray"}, {"text": "On", "color": "#28FFBF"}, " Shown"],
        "c.hint": {"text": "Hint", "color": "gray"}, "c.hint.text": "A line of its own", "d.old": [{"text": "Same", "color": "aqua"}]}"##;
    jar(tmp.path(), "m.jar", &[("assets/m/lang/en_us.json", source)]);
    let fresh = [
        ("a.name", "이름"),
        ("b.toggle[3]", " 보임"),
        // From a job that took every string for a text.
        ("b.toggle[1].color", "회색"),
        ("c.hint.color", "회색"),
        ("c.hint.text", "따로 있는 줄"),
        ("d.old[0].color", "아쿠아"),
    ];
    let mut full = fresh.to_vec();
    full.push(("b.toggle[2].text", "켜짐"));
    let result = generate(
        &config,
        &[file(
            "mods/m.jar!/assets/m/lang/en_us.json",
            &fresh,
            &full,
            "m",
        )],
    )
    .unwrap();
    assert!(result.left_out.is_empty());
    let written = fs::read_to_string(&result.resourcepack_files[0]).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&written).unwrap(),
        serde_json::json!({
            "a.name": "이름",
            "b.toggle": ["", {"text": "[", "color": "gray"}, {"text": "켜짐", "color": "#28FFBF"}, " 보임"],
            "c.hint.text": "따로 있는 줄",
        })
    );
}

#[test]
fn format_three_lang_file_is_lowercase_and_loadable() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_US.lang", "a=Alpha\n")],
    );
    let mut config = config(tmp.path());
    config.pack_format = 3;
    let result = generate(
        &config,
        &[file(
            "mods/m.jar!/assets/m/lang/en_US.lang",
            &[("a", "알파")],
            &[("a", "알파")],
            "m",
        )],
    )
    .unwrap();
    let out = join(&config.output_dir, "resourcepack/assets/m/lang/ko_kr.lang");
    assert!(
        result
            .resourcepack_files
            .iter()
            .map(Path::new)
            .eq([Path::new(&out)])
    );
    assert_eq!(fs::read_to_string(out).unwrap(), "a=알파");
}

#[test]
fn jar_lang_keeps_its_escape_directive() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.lang", "#PARSE_ESCAPES\na=A\\nB\n")],
    );
    let config = config(tmp.path());
    let result = generate(
        &config,
        &[file(
            "mods/m.jar!/assets/m/lang/en_us.lang",
            &[("a", "가\n나")],
            &[("a", "가\n나")],
            "m",
        )],
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(&result.resourcepack_files[0]).unwrap(),
        "#PARSE_ESCAPES\n\na=가\\n나"
    );
}

#[test]
fn skips_pretranslated_and_jar_data_files() {
    let tmp = tempfile::tempdir().unwrap();
    let result = generate(
        &config(tmp.path()),
        &[
            file(
                "mods/m.jar!/assets/m/lang/en_us.json",
                &[],
                &[("a", "알파")],
                "m",
            ),
            file(
                "mods/m.jar!/data/m/lang/en_us.json",
                &[("q", "퀘스트")],
                &[("q", "퀘스트")],
                "",
            ),
        ],
    )
    .unwrap();
    assert_eq!(result.skipped_existing, 1);
    assert_eq!(result.jar_data_losses.len(), 1);
    assert_eq!(result.jar_data_losses[0].r#mod, "m.jar");
    assert!(result.resourcepack_files.is_empty() && result.pack_mcmeta.is_none());
}

#[test]
fn override_carries_full_merged_state() {
    let tmp = tempfile::tempdir().unwrap();
    let source = write(
        &tmp.path()
            .join("modpack/kubejs/assets/test/lang/en_us.json"),
        r#"{"a": "Alpha", "b": "Beta"}"#,
    );
    let config = config(tmp.path());
    for source in [source.as_str(), "kubejs/assets/test/lang/en_us.json"] {
        let result = generate(
            &config,
            &[file(
                source,
                &[("a", "알파")],
                &[("a", "알파"), ("b", "베타")],
                "",
            )],
        )
        .unwrap();
        let out = join(
            &config.output_dir,
            "overrides/kubejs/assets/test/lang/ko_kr.json",
        );
        assert!(
            result
                .override_files
                .iter()
                .map(Path::new)
                .eq([Path::new(&out)])
        );
        assert_eq!(read_json(&out), entries(&[("a", "알파"), ("b", "베타")]));
        assert!(result.pack_mcmeta.is_none());
    }
}

#[test]
fn loose_locale_overrides_keep_target_only_entries_and_leave_the_instance_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config(tmp.path());
    let root = Path::new(&config.modpack_root);
    let json_target = r#"{"heading":"기존 제목","retained":"그대로","section":{"existing":"사람 번역","only":"한국어 전용","list":["가","추가"]}}"#;
    let lang_target = "#PARSE_ESCAPES\nheading=Heading\nexisting=사람 번역\nretained=그대로\nonly=한국어\\n전용\n";
    write(
        &root.join("kubejs/assets/test/lang/en_us.json"),
        r#"{"heading":"Heading","retained":"Retained","section":{"existing":"Existing","list":["A"]}}"#,
    );
    write(
        &root.join("kubejs/assets/test/lang/ko_kr.json"),
        json_target,
    );
    write(
        &root.join("config/demo/lang/en_us.lang"),
        "heading=Heading\nexisting=Existing\nretained=Retained\n",
    );
    write(&root.join("config/demo/lang/ko_kr.lang"), lang_target);
    let before = crate::golden::tree_bytes(root).unwrap();

    let result = generate(
        &config,
        &[
            file(
                "kubejs/assets/test/lang/en_us.json",
                &[("heading", "새 제목")],
                &[
                    ("heading", "새 제목"),
                    ("section.existing", "사람 번역"),
                    ("section.list[0]", "가"),
                ],
                "test",
            ),
            file(
                "config/demo/lang/en_us.lang",
                &[("heading", "새 제목")],
                &[("heading", "새 제목"), ("existing", "사람 번역")],
                "config",
            ),
        ],
    )
    .unwrap();
    assert!(result.left_out.is_empty());
    assert_eq!(result.override_files.len(), 2);
    let json = read_json(&result.override_files[0]);
    assert_eq!(json["heading"], "새 제목");
    assert_eq!(json["retained"], "그대로");
    assert_eq!(json["section.existing"], "사람 번역");
    assert_eq!(json["section.only"], "한국어 전용");
    assert_eq!(json["section.list[1]"], "추가");
    let legacy = Format::Lang
        .parse(Path::new(&result.override_files[1]))
        .unwrap();
    assert_eq!(legacy["heading"], "새 제목");
    assert_eq!(legacy["existing"], "사람 번역");
    assert_eq!(legacy["retained"], "그대로");
    assert_eq!(legacy["only"], "한국어\n전용");
    assert_eq!(crate::golden::tree_bytes(root).unwrap(), before);
}

#[test]
fn stale_output_trees_are_wiped() {
    let tmp = tempfile::tempdir().unwrap();
    let stale = tmp
        .path()
        .join("out/resourcepack/assets/old/lang/ko_kr.json");
    write(&stale, "{}");
    write(&tmp.path().join("out/overrides/config/old.snbt"), "{}");
    let result = generate(&config(tmp.path()), &[]).unwrap();
    assert!(!stale.exists());
    assert!(!tmp.path().join("out/overrides/config/old.snbt").exists());
    assert_eq!(result, GenerationResult::default());
}

const MOON: &str = r#"{"name":"The Moon","pages":[{"type":"patchouli:spotlight","text":"A dusty rock."},{"title":"The environment","text":"There is $(item)no oxygen$() here."},{"title":"Returning home","text":"Press $(k:jump) in a lander."}]}"#;
const BOOK: &str = "assets/ad_astra/patchouli_books/astrodux/en_us/entries";

/// Everything one export can meet at once: a row that changed its macros, a
/// page moru can't parse, a jar that is gone and one that isn't an archive.
#[test]
fn one_export_delivers_the_rest_and_lists_every_bad_row_and_file() {
    let tmp = tempfile::tempdir().unwrap();
    let moon = format!("{BOOK}/the_moon.json");
    let broken = format!("{BOOK}/broken.json");
    jar(
        tmp.path(),
        "ad_astra.jar",
        &[(moon.as_str(), MOON), (broken.as_str(), "{\"pages\": }")],
    );
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    write(&tmp.path().join("modpack/mods/damaged.jar"), "not a zip");
    let page = |path: &str, rows: &[(&str, &str)], texts: &[(&str, &str)]| {
        locked_file(path, rows, texts, "ad_astra")
    };
    let moon = format!("mods/ad_astra.jar!/{moon}");
    let broken = format!("mods/ad_astra.jar!/{broken}");
    let gone = format!("mods/gone.jar!/{BOOK}/a.json");
    let damaged = format!("mods/damaged.jar!/{BOOK}/a.json");
    let files = [
        page(
            &moon,
            &[
                ("name", "달"),
                ("pages[0].text", "먼지투성이 바위예요."),
                ("pages[1].text", "착륙선에서 $(k:jump) 키를 누르세요."),
            ],
            &[
                ("name", "The Moon"),
                ("pages[0].text", "A dusty rock."),
                ("pages[1].text", "There is $(item)no oxygen$() here."),
            ],
        ),
        page(&broken, &[("name", "책")], &[("name", "Book")]),
        page(&gone, &[("name", "책")], &[("name", "Book")]),
        page(&damaged, &[("name", "책")], &[("name", "Book")]),
        locked_file(
            "mods/m.jar!/assets/m/lang/en_us.json",
            &[("a", "알파")],
            &[("a", "Alpha")],
            "m",
        ),
    ];
    let config = config(tmp.path());
    let result = generate(&config, &files).unwrap();

    assert_eq!(result.resourcepack_files.len(), 2);
    let written: Value =
        serde_json::from_str(&fs::read_to_string(&result.resourcepack_files[0]).unwrap()).unwrap();
    assert_eq!(written["name"], "달");
    assert_eq!(written["pages"][0]["text"], "먼지투성이 바위예요.");
    assert_eq!(
        written["pages"][1]["text"],
        "There is $(item)no oxygen$() here."
    );

    let [refused] = result.refused.as_slice() else {
        panic!("{:?}", result.refused);
    };
    assert_eq!(
        (refused.source_path.as_str(), refused.key.as_str()),
        (moon.as_str(), "pages[1].text")
    );
    assert_eq!(refused.reasons.len(), 3);
    let left_out: Vec<_> = result
        .left_out
        .iter()
        .map(|file| (file.source_path.as_str(), file.reason.as_str()))
        .collect();
    assert_eq!(left_out.len(), 3);
    assert_eq!(left_out[0].0, broken);
    assert!(left_out[0].1.starts_with("invalid JSON: "), "{left_out:?}");
    assert_eq!(left_out[1], (gone.as_str(), "not found"));
    assert_eq!(left_out[2].0, damaged);

    // The lock claims only what the pack holds.
    let lock = result.lock.unwrap();
    assert_eq!(lock.entry_count(), 3);
    let moon_lock = &lock.files()[&file_id(&config, &moon, "ad_astra").unwrap()];
    assert!(!moon_lock.entries().contains_key("pages[1].text"));
}

#[test]
fn a_file_with_only_refused_rows_never_covers_the_games_own_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let moon = format!("{BOOK}/the_moon.json");
    jar(tmp.path(), "ad_astra.jar", &[(moon.as_str(), MOON)]);
    let result = generate(
        &config(tmp.path()),
        &[file(
            &format!("mods/ad_astra.jar!/{moon}"),
            &[("pages[1].text", "산소가 없어요.")],
            &[("pages[1].text", "산소가 없어요.")],
            "ad_astra",
        )],
    )
    .unwrap();
    assert_eq!(result.refused.len(), 1);
    assert!(result.resourcepack_files.is_empty() && result.pack_mcmeta.is_none());
}

/// Two mods can ship the same lang path; a name no disk takes leaves out
/// both of them and nothing else.
#[test]
fn a_file_the_disk_refuses_is_left_out_with_its_cause() {
    let tmp = tempfile::tempdir().unwrap();
    let long = format!("assets/{}/lang/en_us.json", "a".repeat(300));
    for name in ["a.jar", "b.jar"] {
        jar(tmp.path(), name, &[(long.as_str(), JAR_LANG)]);
    }
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    let rows = [("a", "알파")];
    let texts = [("a", "Alpha")];
    let result = generate(
        &config(tmp.path()),
        &[
            locked_file(&format!("mods/a.jar!/{long}"), &rows, &texts, "a"),
            locked_file(&format!("mods/b.jar!/{long}"), &rows, &texts, "a"),
            locked_file("mods/m.jar!/assets/m/lang/en_us.json", &rows, &texts, "m"),
        ],
    )
    .unwrap();
    assert_eq!(result.resourcepack_files.len(), 1);
    let causes: Vec<_> = result
        .left_out
        .iter()
        .map(|file| (&file.source_path[..10], file.reason.as_str()))
        .collect();
    assert_eq!(
        causes,
        [
            ("mods/a.jar", "name too long or not allowed"),
            ("mods/b.jar", "name too long or not allowed"),
        ]
    );
    assert_eq!(result.lock.unwrap().entry_count(), 1);
}

#[cfg(unix)]
#[test]
fn an_output_folder_that_takes_no_files_is_an_error_naming_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    let config = config(tmp.path());
    let pack = Path::new(&config.output_dir).to_owned();
    fs::create_dir_all(&pack).unwrap();
    fs::set_permissions(&pack, fs::Permissions::from_mode(0o500)).unwrap();
    // Root writes anywhere, so there is nothing to see.
    let blocked = fs::write(pack.join("probe"), "").is_err();
    let result = generate(
        &config,
        &[locked_file(
            "mods/m.jar!/assets/m/lang/en_us.json",
            &[("a", "알파")],
            &[("a", "Alpha")],
            "m",
        )],
    );
    fs::set_permissions(&pack, fs::Permissions::from_mode(0o700)).unwrap();
    if blocked {
        let error = result.unwrap_err().to_string();
        assert!(
            error.ends_with("moru.lock: access denied") && error.contains("out"),
            "{error}"
        );
    }
}

#[test]
fn zips_hold_the_tree_sorted_by_components() {
    let tmp = tempfile::tempdir().unwrap();
    let tree = tmp.path().join("tree");
    write(&tree.join("a-b"), "1");
    write(&tree.join("a/b"), "2");
    fs::create_dir_all(tree.join("empty")).unwrap();
    let path = tmp.path().join("out.zip");
    create_zip_from_directory(&tree, &path).unwrap();
    let mut zip = Archive::open(&path).unwrap();
    assert_eq!(zip.names(), ["a/b", "a-b"]);
    assert_eq!(zip.read("a-b").unwrap().unwrap(), b"1");
}

#[test]
fn file_ids_name_where_the_file_lands() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config(tmp.path());
    let id = |config: &OutputConfig, path: &str, namespace: &str| file_id(config, path, namespace);
    assert_eq!(
        id(
            &config,
            "mods/create-6.0.4.jar!/assets/create/lang/en_us.json",
            "create"
        )
        .as_deref(),
        Some("resourcepack/assets/create/lang/ko_kr.json")
    );
    assert_eq!(
        id(&config, "kubejs/assets/test/lang/en_us.json", "test").as_deref(),
        Some("overrides/kubejs/assets/test/lang/ko_kr.json")
    );
    assert_eq!(
        id(&config, "config/demo/en_us.json", "").as_deref(),
        Some("overrides/config/demo/ko_kr.json")
    );
    assert_eq!(id(&config, "mods/x.jar!/data/x/lang/en_us.json", "x"), None);
    // Whatever the format of such a file is.
    assert_eq!(
        id(&config, "mods/x-1.0.jar!/data/x/wiki/a.md", "x").as_deref(),
        Some("mod/data/x/wiki/a.md")
    );
    assert_eq!(
        id(&config, "config/x/rewards.json", "x").as_deref(),
        Some("overrides/config/x/rewards.json")
    );
    // Old packs keep the locale's case in the file name, and so does the id.
    config.pack_format = 1;
    assert_eq!(
        id(&config, "mods/old.jar!/assets/old/lang/en_US.lang", "old").as_deref(),
        Some("resourcepack/assets/old/lang/ko_KR.lang")
    );
}

const JAR_LANG: &str = r#"{"a": "Alpha", "b": "Beta", "c": "Gamma"}"#;

fn locked_file(
    source: &str,
    fresh: &[(&str, &str)],
    texts: &[(&str, &str)],
    namespace: &str,
) -> FileOutput {
    FileOutput {
        source: entries(texts),
        ..file(source, fresh, fresh, namespace)
    }
}

#[test]
fn export_with_source_text_writes_a_lock() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    let override_text = r#"{"x": "Ex"}"#;
    write(
        &tmp.path().join("modpack/config/m/en_us.json"),
        override_text,
    );
    let mut config = config(tmp.path());
    config.model = Some("codex/gpt-5.6".to_owned());
    config.glossary = Some("3".to_owned());
    config.modpack = Some(Modpack {
        curseforge: Some(42),
        version: Some("2.0".to_owned()),
        name: Some("Demo".to_owned()),
    });
    let mut jar_file = locked_file(
        "mods/m.jar!/assets/m/lang/en_us.json",
        &[("a", "알파"), ("b", "베타"), ("c", "감마")],
        // `c` has no source text: translated, but left out of the lock.
        &[("a", "Alpha"), ("b", "Beta")],
        "m",
    );
    jar_file
        .origins
        .insert("b".to_owned(), (Origin::Review, None));
    let files = [
        jar_file,
        locked_file("config/m/en_us.json", &[("x", "엑스")], &[("x", "Ex")], ""),
    ];
    let result = generate(&config, &files).unwrap();

    let path = result.lock_path.unwrap();
    // Beside the trees: a lock inside the pack would ship in every archive.
    assert_eq!(path, join(&config.output_dir, "moru.lock"));
    assert!(
        !Path::new(&config.resourcepack_dir())
            .join("moru.lock")
            .exists()
    );
    let lock = Lock::parse(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(result.lock.as_ref(), Some(&lock));
    assert_eq!(
        (lock.files().len(), lock.entry_count(), result.lock_skipped),
        (2, 3, 1)
    );
    assert_eq!(
        (lock.source.as_str(), lock.target.as_str()),
        ("en_us", "ko_kr")
    );
    assert_eq!(lock.modpack, config.modpack);
    assert_eq!(lock.glossary.as_deref(), Some("3"));

    let jar_lock = &lock.files()["resourcepack/assets/m/lang/ko_kr.json"];
    // The member's own bytes, as the scan hashes them, not the jar's.
    assert_eq!(jar_lock.source_hash(), lock::hash(JAR_LANG.as_bytes()));
    let a = &jar_lock.entries()["a"];
    assert_eq!(
        (a.translation(), a.origin(), a.model()),
        ("알파", Origin::Model, Some("openai/gpt-5.6"))
    );
    assert_eq!(a.source_hash(), lock::hash(b"Alpha"));
    let b = &jar_lock.entries()["b"];
    assert_eq!((b.origin(), b.model()), (Origin::Review, None));
    assert!(!jar_lock.entries().contains_key("c"));

    let override_lock = &lock.files()["overrides/config/m/ko_kr.json"];
    assert_eq!(
        override_lock.source_hash(),
        lock::hash(override_text.as_bytes())
    );
}

/// The words of a picture are in the picture: nothing makes a file of their
/// rows, and the lock has them with the rest.
#[test]
fn pictures_go_where_the_game_looks_for_them() {
    let tmp = tempfile::tempdir().unwrap();
    let screen = "mods/m.jar!/assets/m/textures/gui/en_us/title.png";
    let button = "config/fancymenu/assets/exit_en_us.png";
    let own = "kubejs/assets/m/textures/gui/logo.png";
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/textures/gui/en_us/title.png", "old")],
    );
    write(&tmp.path().join("modpack").join(button), "old");
    write(&tmp.path().join("modpack").join(own), "old");
    let mut config = config(tmp.path());
    let new = |path: &str| (path.to_owned(), format!("new {path}").into_bytes());
    config.pictures = vec![new(screen), new(button), new(own)];
    let files = [
        locked_file(
            screen,
            &[("1f.0_text", "설정")],
            &[("1f.0_text", "OPTIONS")],
            "",
        ),
        locked_file(
            button,
            &[("2e.0_text", "나가기")],
            &[("2e.0_text", "EXIT")],
            "",
        ),
    ];
    let result = generate(&config, &files).unwrap();
    assert!(result.left_out.is_empty() && result.refused.is_empty());
    let written = [
        (
            screen,
            config.resourcepack_dir(),
            "assets/m/textures/gui/en_us/title.png",
        ),
        (button, config.overrides_dir(), button),
        (own, config.overrides_dir(), own),
    ];
    for (path, tree, relative) in written {
        let found = fs::read_to_string(Path::new(&tree).join(relative)).unwrap();
        assert_eq!(found, format!("new {path}"));
    }
    assert_eq!(
        (result.resourcepack_files.len(), result.override_files.len()),
        (1, 2)
    );
    let lock = result.lock.unwrap();
    let locked = &lock.files()["overrides/config/fancymenu/assets/exit_en_us.png"];
    assert_eq!(locked.entries()["2e.0_text"].translation(), "나가기");
}

#[test]
fn a_file_for_the_top_makes_a_pack_by_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config(tmp.path());
    config.at_top = vec![("moru.pictures.json", b"{}".to_vec())];
    let result = generate(&config, &[]).unwrap();
    assert_eq!(result.resourcepack_files.len(), 1);
    let pack = PathBuf::from(config.resourcepack_dir());
    for file in ["moru.pictures.json", "pack.mcmeta", "pack.png"] {
        assert!(pack.join(file).is_file(), "{file}");
    }
}

#[test]
fn export_without_source_text_writes_no_lock() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    let config = config(tmp.path());
    // An earlier export's lock no longer describes the regenerated trees.
    let stale = write(&Path::new(&config.output_dir).join("moru.lock"), "{}");
    let result = generate(
        &config,
        &[file(
            "mods/m.jar!/assets/m/lang/en_us.json",
            &[("a", "알파")],
            &[("a", "알파")],
            "m",
        )],
    )
    .unwrap();
    assert_eq!((result.lock, result.lock_path), (None, None));
    assert!(!Path::new(&stale).exists());
    assert!(
        !Path::new(&config.resourcepack_dir())
            .join("moru.lock")
            .exists()
    );
}

#[test]
fn overrides_only_export_writes_the_lock_without_a_pack() {
    let tmp = tempfile::tempdir().unwrap();
    write(
        &tmp.path().join("modpack/config/m/en_us.json"),
        r#"{"x": "Ex"}"#,
    );
    let config = config(tmp.path());
    let result = generate(
        &config,
        &[locked_file(
            "config/m/en_us.json",
            &[("x", "엑스")],
            &[("x", "Ex")],
            "",
        )],
    )
    .unwrap();
    assert!(result.resourcepack_files.is_empty());
    let lock = result.lock.unwrap();
    assert_eq!(lock.files().len(), 1);
    assert!(lock.files().contains_key("overrides/config/m/ko_kr.json"));
    // No pack exists only to carry the lock, and the overrides don't take it
    // into the player's modpack either.
    assert_eq!(
        result.lock_path,
        Some(join(&config.output_dir, "moru.lock"))
    );
    assert_eq!((result.pack_mcmeta, result.pack_icon), (None, None));
    assert!(!Path::new(&config.resourcepack_dir()).exists());
    assert!(
        !Path::new(&config.overrides_dir())
            .join("moru.lock")
            .exists()
    );
}

/// The file also says where this player's chat window is.
#[test]
fn names_beside_the_settings_of_a_player_are_only_in_the_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let path = "config/chatplus/chatplus-v2.7.0.json";
    write(&tmp.path().join("modpack").join(path), "{}");
    let key = "chatWindows.0.tabSettings.tabs.0.name.0001";
    let result = generate(
        &config(tmp.path()),
        &[locked_file(path, &[(key, "전리품")], &[(key, "Loot")], "")],
    )
    .unwrap();
    assert!(result.override_files.is_empty() && result.left_out.is_empty());
    let lock = result.lock.unwrap();
    assert!(lock.files().contains_key(&format!("overrides/{path}")));
}

/// A mod without a language file has one here once its code has a text.
#[test]
fn text_in_the_code_of_a_mod_without_a_lang_file_is_in_the_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let key = code_text::key("sample", "Quit");
    let mut translated = file(
        "mods/sample.jar!/assets/sample/lang/en_us.json",
        &[(&key, "끝내기")],
        &[(&key, "끝내기")],
        "sample",
    );
    translated.source = entries(&[(&key, "Quit")]);
    let result = generate(&config(tmp.path()), &[translated]).unwrap();
    let lock = result.lock.unwrap();
    assert_eq!((lock.entry_count(), result.lock_skipped), (1, 0));
    let written = read_json(&result.resourcepack_files[0]);
    assert_eq!(written.get(&key).map(String::as_str), Some("끝내기"));
}

#[test]
fn a_lang_path_shared_by_two_sources_locks_the_lines_of_both() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", JAR_LANG)],
    );
    jar(
        tmp.path(),
        "n.jar",
        &[("assets/m/lang/en_us.json", r#"{"z": "Zeta"}"#)],
    );
    let result = generate(
        &config(tmp.path()),
        &[
            locked_file(
                "mods/m.jar!/assets/m/lang/en_us.json",
                &[("a", "알파")],
                &[("a", "Alpha")],
                "m",
            ),
            locked_file(
                "mods/n.jar!/assets/m/lang/en_us.json",
                &[("z", "제타")],
                &[("z", "Zeta")],
                "m",
            ),
        ],
    )
    .unwrap();
    let lock = result.lock.unwrap();
    assert_eq!(
        (lock.files().len(), lock.entry_count(), result.lock_skipped),
        (1, 2, 0)
    );
    let only = &lock.files()["resourcepack/assets/m/lang/ko_kr.json"];
    assert_eq!(only.source_hash(), lock::hash(JAR_LANG.as_bytes()));
    assert_eq!(only.entries()["z"].source_hash(), lock::hash(b"Zeta"));
}

#[test]
fn description_defaults_to_the_target_language() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config(tmp.path());
    config.target_locale = "de_de".to_owned();
    config.modpack = Some(Modpack {
        version: Some("1.4".to_owned()),
        ..Modpack::default()
    });
    let mcmeta = fs::read_to_string(write_pack_mcmeta(&config).unwrap()).unwrap();
    let description: Value = serde_json::from_str(&mcmeta).unwrap();
    assert_eq!(
        description["pack"]["description"],
        "§fDeutsch §7· §f1.4\n§7Neueste Version auf §amoru.gg"
    );
    config.description = Some("custom §amoru.gg".to_owned());
    assert_eq!(config.description(), "custom §amoru.gg");
}

#[test]
fn guide_pages_land_in_the_guides_language_folder() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "ae2.jar",
        &[(
            "assets/ae2/ae2guide/config/channels.md",
            "# Channels\n\nCables carry channels.\n",
        )],
    );
    jar(
        tmp.path(),
        "oritech.jar",
        &[(
            "assets/oracle_index/books/oritech/docs/_meta.json",
            r#"{"reactor": {"name": "Reactors", "icon": null}}"#,
        )],
    );
    let config = config(tmp.path());
    let page = "mods/ae2.jar!/assets/ae2/ae2guide/config/channels.md";
    let meta = "mods/oritech.jar!/assets/oracle_index/books/oritech/docs/_meta.json";
    // A page folder named like an override marker is still an asset.
    assert_eq!(route_for(page), Route::ResourcePack);
    let page_id = file_id(&config, page, "ae2").unwrap();
    let meta_id = file_id(&config, meta, "oracle_index").unwrap();
    assert_eq!(
        page_id,
        "resourcepack/assets/ae2/ae2guide/_ko_kr/config/channels.md"
    );
    assert_eq!(
        meta_id,
        "resourcepack/assets/oracle_index/books/oritech/translated/ko_kr/docs/_meta.json"
    );
    generate(
        &config,
        &[
            file(
                page,
                &[("heading.1", "채널")],
                &[("heading.1", "채널"), ("text.1", "Cables carry channels.")],
                "ae2",
            ),
            file(
                meta,
                &[("reactor/name", "원자로")],
                &[("reactor/name", "원자로")],
                "oracle_index",
            ),
        ],
    )
    .unwrap();
    let out = tmp.path().join("out");
    assert_eq!(
        fs::read_to_string(out.join(page_id)).unwrap(),
        "# 채널\n\nCables carry channels.\n"
    );
    assert_eq!(
        fs::read_to_string(out.join(meta_id)).unwrap(),
        "{\n  \"reactor\": {\n    \"name\": \"원자로\",\n    \"icon\": null\n  }\n}\n"
    );
}

/// How Windows publishes a folder while a virus scanner reads a file in it.
#[test]
fn staged_files_move_one_by_one_and_never_into_a_folder_that_is_there() {
    let tmp = tempfile::tempdir().unwrap();
    let stage = tmp.path().join("stage");
    let target = tmp.path().join("target");
    write(&stage.join("pack.zip"), "zip");
    write(&stage.join("nested/moru.lock"), "lock");
    move_files(&stage, &target).unwrap();
    assert_eq!(fs::read_to_string(target.join("pack.zip")).unwrap(), "zip");
    assert_eq!(
        fs::read_to_string(target.join("nested/moru.lock")).unwrap(),
        "lock"
    );
    assert!(!stage.exists());

    write(&stage.join("pack.zip"), "newer");
    let taken = move_files(&stage, &target).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(target.join("pack.zip")).unwrap(), "zip");
    assert!(stage.join("pack.zip").exists());
}
