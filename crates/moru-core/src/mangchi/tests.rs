use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::*;
use crate::archive::{self, NewMember, Overlay};
use crate::glossary::LangPair;
use crate::jar::code_text;
use crate::lock::{Origin, hash};
use crate::order;
use crate::output::tests::{config, entries, file, jar, write};
use crate::output::{FileOutput, Route};

/// Packs with a translation, and what of it is shown there. The mod has the
/// same file, and its own tests go through it as well.
const FOUND: &str = include_str!("../../tests/fixtures/mangchi/found.json");

#[derive(Deserialize)]
struct Found {
    language: String,
    version: String,
    phrases: HashMap<String, bool>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    version: Option<String>,
    /// Files by path. An object is an archive.
    pack: BTreeMap<String, Value>,
    /// What the rule for the order of values makes of a line, which the mod
    /// has from here.
    #[serde(default)]
    order: BTreeMap<String, BTreeMap<String, Option<String>>>,
    file: Translation,
    #[serde(default)]
    lines: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pages: BTreeMap<String, String>,
    #[serde(default)]
    shown: BTreeMap<String, String>,
    #[serde(default)]
    left: BTreeMap<String, usize>,
}

fn pack(value: &Value) -> Vec<u8> {
    let Value::Object(members) = value else {
        return value.as_str().unwrap().as_bytes().to_vec();
    };
    let members: Vec<(&String, Vec<u8>)> = members
        .iter()
        .map(|(name, value)| (name, pack(value)))
        .collect();
    let members: Vec<NewMember<'_>> = members
        .iter()
        .map(|(name, data)| NewMember {
            name,
            data,
            deflate: true,
        })
        .collect();
    archive::write_zip(&members).unwrap()
}

#[test]
fn the_mod_and_the_app_find_the_same() {
    let found: Found = serde_json::from_str(FOUND).unwrap();
    for (text, is_one) in &found.phrases {
        assert_eq!(super::text::is_phrase(text), *is_one, "{text}");
    }
    for case in found.cases {
        let name = &case.name;
        let game = tempfile::tempdir().unwrap();
        for (path, value) in &case.pack {
            let path = game.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, pack(value)).unwrap();
        }
        let pair = LangPair::new("en_us", &found.language);
        for (english, lines) in &case.order {
            for (line, right) in lines {
                let set = order::set_right(&pair, english, line);
                assert_eq!(set.as_deref(), right.as_deref(), "{name}: {line}");
            }
        }
        let version = case.version.as_ref().unwrap_or(&found.version);
        let installed = Installed::read(game.path(), None, Some(version), &found.language);
        let mut joined = installed.join(&[&case.file]);
        for (namespace, renamed) in std::mem::take(&mut joined.renamed) {
            joined.lang.entry(namespace).or_default().extend(renamed);
        }
        joined.lang.retain(|_, lines| !lines.is_empty());
        assert_eq!(joined.lang, case.lines, "{name}");
        assert_eq!(joined.pages, case.pages, "{name}");
        let shown = joined.shown.iter();
        let shown: BTreeMap<String, String> = shown
            .map(|(hash, text)| (format!("{hash:016x}"), text.clone()))
            .collect();
        assert_eq!(shown, case.shown, "{name}");
        let lines = case.file.mods.iter().flat_map(|(namespace, texts)| {
            let left = joined.left.get(namespace);
            let is_there = installed.namespaces.contains(namespace);
            let keys = texts.lang.keys().filter(move |_| is_there);
            keys.filter_map(move |key| left?.get(key))
        });
        let mut left: BTreeMap<String, usize> = BTreeMap::new();
        for why in lines {
            let why = match why {
                Left::Missing => "missing",
                Left::Changed => "changed",
                Left::Own => "own",
                Left::Values => "values",
                // Nobody is told of those.
                Left::Wordless => continue,
            };
            *left.entry(why.to_owned()).or_default() += 1;
        }
        assert_eq!(left, case.left, "{name}");
    }
}

#[test]
fn the_mod_runs_only_under_the_loaders_it_is_released_for() {
    assert!(runs_under("1.16.5", "Forge") && !runs_under("1.16.5", "Fabric"));
    assert!(runs_in("1.12.2") && !runs_in("1.12") && !runs_in("1.7.10"));
    assert!(may_run("1.16.5", None) && !may_run("1.16.5", Some("vanilla")));
}

fn row(text: &str, source: Option<&str>) -> Row {
    Row {
        text: text.to_owned(),
        source: source.map(|source| hash(source.as_bytes())),
        corrects: false,
    }
}

/// A file with rows of (key, original, translation).
fn rows(path: &str, namespace: &str, rows: &[(&str, &str, &str)]) -> FileOutput {
    let said: Vec<(&str, &str)> = rows.iter().map(|row| (row.0, row.2)).collect();
    let source: Vec<(&str, &str)> = rows.iter().map(|row| (row.0, row.1)).collect();
    FileOutput {
        source: entries(&source),
        ..file(path, &said, &said, namespace)
    }
}

fn shown(translation: &Translation, text: &str) -> Option<String> {
    translation.shown.get(&hash(text.as_bytes())).cloned()
}

#[test]
fn each_kind_of_row_has_an_entry() {
    let code = code_text::key("m", "Quit");
    for (path, key, kind, route) in [
        (
            "mods/m.jar!/assets/m/lang/en_us.json",
            "a",
            Some(Kind::Language),
            Some(Route::ResourcePack),
        ),
        (
            "kubejs/assets/m/lang/en_us.json",
            "a",
            Some(Kind::Language),
            Some(Route::Override),
        ),
        // Whoever packed it forgot the folder around it.
        (
            "mods/m.jar!/m/lang/en_us.json",
            "a",
            Some(Kind::Language),
            Some(Route::ResourcePack),
        ),
        (
            "mods/m.jar!/assets/m/journal_lang/en_us.json",
            "a",
            Some(Kind::Messages),
            Some(Route::ResourcePack),
        ),
        (
            "mods/m.jar!/data/m/lang/en_us.json",
            "a",
            Some(Kind::Messages),
            None,
        ),
        (
            "mods/m.jar!/assets/m/lang/en_us.json",
            &code,
            Some(Kind::Code),
            None,
        ),
        (
            "mods/m.jar!/assets/m/patchouli_books/b/en_us/entries/a.json",
            "name",
            Some(Kind::Pages),
            Some(Route::ResourcePack),
        ),
        (
            "mods/m.jar!/data/m/patchouli_books/b/en_us/entries/a.json",
            "name",
            Some(Kind::Pages),
            None,
        ),
        (
            "mods/m.jar!/assets/m/manual/en_us/a.txt",
            "text.1.0",
            Some(Kind::Pages),
            Some(Route::ResourcePack),
        ),
        // Its mod reads it out of its own jar.
        (
            "mods/m.jar!/assets/m/text/a_en_us.txt",
            "jar:text.1.0",
            Some(Kind::Pages),
            None,
        ),
        (
            "mods/m.jar!/data/m/wiki/a.md",
            "text.1",
            Some(Kind::Other),
            None,
        ),
        (
            "mods/m.jar!/assets/oracle_index/books/m/content/a.mdx",
            "0",
            Some(Kind::Pages),
            Some(Route::ResourcePack),
        ),
        (
            "config/ftbquests/quests/chapters/a.snbt",
            "title",
            Some(Kind::Quests),
            Some(Route::Override),
        ),
        (
            "config/fancymenu/customization/title.txt",
            "0",
            Some(Kind::Menus),
            Some(Route::Override),
        ),
        (
            "config/openloader/resources/p/assets/minecraft/texts/splashes.txt",
            "0",
            Some(Kind::Tips),
            Some(Route::ResourcePack),
        ),
        (
            "kubejs/client_scripts/a.js",
            "0",
            Some(Kind::Scripts),
            Some(Route::Override),
        ),
        (
            "kubejs/data/m/advancements/a.json",
            "display.title.0001",
            Some(Kind::Data),
            Some(Route::Override),
        ),
        (
            "kubejs/data/m/advancements/a.json",
            "criteria.Obtain Dirt Acorn",
            Some(Kind::Data),
            None,
        ),
        (
            "config/chatplus/chatplus-v2.7.0.json",
            "a",
            Some(Kind::Names),
            None,
        ),
        (
            "config/flan/lang/en_us.json",
            "a",
            Some(Kind::Messages),
            Some(Route::Override),
        ),
        ("config/triumph/script/a.txt", "0", Some(Kind::Other), None),
        (
            "config/lamps/pages/a.txt",
            "text.1.0",
            Some(Kind::Other),
            None,
        ),
        (
            "config/lamps/pages/a.txt",
            "page.1.0",
            Some(Kind::Other),
            Some(Route::Override),
        ),
        (
            "kubejs/assets/m/textures/a.png",
            "1f.0_text",
            Some(Kind::Pictures),
            Some(Route::Override),
        ),
        (crate::world::PICTURES, "1f.0_text", None, None),
    ] {
        assert_eq!(Kind::of(path, key), kind, "{path}");
        assert_eq!(without(path, key), route, "{path}");
    }
    for kind in Kind::ALL {
        assert_eq!(kind.since(), "0.1.0");
    }
}

#[test]
fn lines_have_the_hash_of_their_own_original() {
    let tmp = tempfile::tempdir().unwrap();
    let mut lang = rows(
        "mods/m.jar!/assets/m/lang/en_us.json",
        "m",
        &[
            ("a", "Alpha", "알파"),
            ("b", "Beta", "베타"),
            ("tip.1", "Turns the shaft into", "축을 통나무로"),
            ("tip.2", "a log.", "바꿔요."),
        ],
    );
    lang.origins.insert("b".to_owned(), (Origin::Review, None));
    let mut files = vec![lang];
    // The modpack calls it something else, and one of its own is not known.
    files.push(rows(
        "kubejs/assets/m/lang/en_us.json",
        "m",
        &[("a", "Omega", "오메가")],
    ));
    let code = code_text::key("m", "Quit");
    files.push(rows(
        "mods/n.jar!/assets/m/lang/en_us.json",
        "m",
        &[(&code, "Quit", "끝내기"), ("a", "Alpha", "알퐈")],
    ));
    let made = Translation::of(&config(tmp.path()), &files);
    let lines = &made.mods["m"].lang;
    assert_eq!(
        lines["a"],
        [row("오메가", Some("Omega")), row("알파", Some("Alpha"))]
    );
    assert_eq!(
        lines["b"],
        [Row {
            corrects: true,
            ..row("베타", Some("Beta"))
        }]
    );
    assert_eq!(
        lines["tip.1"],
        [
            row(
                "축을 통나무로\n바꿔요.",
                Some("Turns the shaft into\na log.")
            ),
            row("축을 통나무로", None)
        ]
    );
    assert_eq!(lines["tip.2"], [row("바꿔요.", None)]);
    assert_eq!(lines[&code], [row("끝내기", None)]);
}

#[test]
fn a_line_break_is_written_as_the_file_has_it() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "old.jar",
        &[
            ("assets/a/lang/en_us.lang", "tip=One\n"),
            ("assets/b/lang/en_us.lang", "#PARSE_ESCAPES\ntip=One\n"),
        ],
    );
    let tip = |namespace: &str| {
        rows(
            &format!("mods/old.jar!/assets/{namespace}/lang/en_us.lang"),
            namespace,
            &[("tip", "One", "하나\n둘")],
        )
    };
    let made = Translation::of(&config(tmp.path()), &[tip("a"), tip("b")]);
    let said = |namespace: &str| made.mods[namespace].lang["tip"][0].text.as_str();
    assert_eq!((said("a"), said("b")), ("하나\\n둘", "하나\n둘"));
}

#[test]
fn a_coloured_line_goes_in_text_by_text() {
    let tmp = tempfile::tempdir().unwrap();
    let english = r#"{"m.saved": ["", {"text": "Saved ", "hoverEvent": {"action": "show_text", "contents": "Where to"}}, "here"]}"#;
    jar(
        tmp.path(),
        "m.jar",
        &[("assets/m/lang/en_us.json", english)],
    );
    let path = "mods/m.jar!/assets/m/lang/en_us.json";
    let files = [rows(
        path,
        "m",
        &[
            ("m.saved[1].text", "Saved ", "저장함 "),
            ("m.saved[1].hoverEvent.contents", "Where to", "어디로"),
            ("m.saved[2]", "here", "여기"),
        ],
    )];
    let config = config(tmp.path());
    let made = Translation::of(&config, &files);
    let keys: Vec<&String> = made.mods["m"].lang.keys().collect();
    assert_eq!(keys, ["m.saved[1].text", "m.saved[2]"]);
    let installed = Installed::read(Path::new(&config.modpack_root), None, None, "ko_kr");
    let unused = installed.unused(&config, &files, &made);
    let unused: Vec<(&str, Why)> = unused
        .iter()
        .map(|row| (row.key.as_str(), row.why))
        .collect();
    assert_eq!(unused, [("m.saved[1].hoverEvent.contents", Why::NoPlace)]);
}

#[test]
fn a_page_goes_in_whole_wherever_the_book_lies() {
    let tmp = tempfile::tempdir().unwrap();
    let english = r#"{"name": "Start", "icon": "m:a", "pages": ["Turn it."]}"#;
    jar(
        tmp.path(),
        "m.jar",
        &[
            ("assets/m/patchouli_books/b/en_us/entries/a.json", english),
            ("data/m/patchouli_books/old/en_us/entries/a.json", english),
            ("assets/m/guide/start.md", "# Start\n"),
        ],
    );
    let own = "patchouli_books/pack/en_us/entries/a.json";
    write(&tmp.path().join("modpack").join(own), english);
    let page = |path: &str| {
        rows(
            path,
            "m",
            &[
                ("name", "Start", "시작"),
                ("pages[0]", "Turn it.", "돌려요."),
            ],
        )
    };
    let files = [
        page("mods/m.jar!/assets/m/patchouli_books/b/en_us/entries/a.json"),
        page("mods/m.jar!/data/m/patchouli_books/old/en_us/entries/a.json"),
        page(own),
        page("mods/m.jar!/assets/m/patchouli_books/gone/en_us/entries/a.json"),
    ];
    let config = config(tmp.path());
    let made = Translation::of(&config, &files);
    let korean = r#"{"name":"시작","icon":"m:a","pages":["돌려요."]}"#;
    let pages = |namespace: &str| -> Vec<(&str, &str)> {
        let pages = made.mods[namespace].pages.iter();
        pages
            .map(|(path, page)| (path.as_str(), page.as_str()))
            .collect()
    };
    assert_eq!(
        pages("m"),
        [
            ("patchouli_books/b/ko_kr/entries/a.json", korean),
            ("patchouli_books/old/ko_kr/entries/a.json", korean),
        ]
    );
    assert_eq!(
        pages("patchouli"),
        [("patchouli_books/pack/ko_kr/entries/a.json", korean)]
    );
    // Nobody has it who has just Patchouli.
    let of_pack = BTreeSet::from(["patchouli_books/pack/ko_kr/entries/a.json".to_owned()]);
    assert_eq!(
        made.own,
        BTreeMap::from([("patchouli".to_owned(), of_pack)])
    );
}

/// Nobody asks the game for the page, so there is only what it says to go by.
#[test]
fn a_page_its_mod_reads_itself_goes_by_its_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let path = "assets/m/text/night_en_us.txt";
    jar(tmp.path(), "m.jar", &[(path, "The First Night\n")]);
    let files = [rows(
        &format!("mods/m.jar!/{path}"),
        "m",
        &[("jar:text.1.0", "The First Night", "첫째 밤")],
    )];
    let made = Translation::of(&config(tmp.path()), &files);
    assert_eq!(shown(&made, "The First Night").as_deref(), Some("첫째 밤"));
    assert!(made.mods.values().all(|texts| texts.pages.is_empty()));
}

/// The file has the same line, see [`crate::structured::ended`].
#[test]
fn a_colour_of_a_page_ends_where_it_did() {
    let tmp = tempfile::tempdir().unwrap();
    let source = "Find §e==§0red§e==";
    let task = ("page.1.0", source, "§e==§0빨강§e==을 찾기");
    let files = [rows("config/lamps/pages/a.txt", "", &[task])];
    let made = Translation::of(&config(tmp.path()), &files);
    let coloured = shown(&made, source);
    assert_eq!(coloured.as_deref(), Some("§e==§0빨강§e==§r을 찾기"));
    let bare = shown(&made, "Find ==red==");
    assert_eq!(bare.as_deref(), Some("==빨강==을 찾기"));
}

/// The overrides have a language file as a whole and the resource pack only
/// what is new in it.
#[test]
fn a_file_of_a_modpack_keeps_what_was_there() {
    let tmp = tempfile::tempdir().unwrap();
    let full = [("a", "톱니"), ("b", "축"), ("c", "Bolt")];
    let files = ["kubejs/assets/m", "mods/n.jar!/assets/n"].map(|folder| FileOutput {
        source: entries(&[("a", "Gear"), ("b", "Shaft"), ("c", "Bolt")]),
        ..file(&format!("{folder}/lang/en_us.json"), &full[..1], &full, "")
    });
    let made = Translation::of(&config(tmp.path()), &files);
    let new = ("a".to_owned(), vec![row("톱니", Some("Gear"))]);
    let kept = ("b".to_owned(), vec![row("축", None)]);
    assert_eq!(made.mods["m"].lang, Rows::from([new.clone(), kept]));
    assert_eq!(made.mods["n"].lang, Rows::from([new]));
}

const CHAPTER: &str = r#"{
	id: "0A1B2C3D4E5F6071"
	title: "First Steps"
	quests: [{
		id: "0A1B2C3D4E5F6072"
		title: "- SteamVR"
		description: ["Punch a tree to", "get some wood.", "", "- SteamVR", "Bye"]
		tasks: [{ id: "0A1B2C3D4E5F6073", title: "&6Get a log", item: { id: "a:b", tag: { display: { Name: "[\"\",{\"text\":\"The Log\"}]" } } } }]
	}, { id: "0A1B2C3D4E5F6074", title: "2-in-1" }]
}"#;

#[test]
fn quests_have_the_names_of_the_book_and_the_rest_of_it_what_it_says() {
    let tmp = tempfile::tempdir().unwrap();
    let path = "config/ftbquests/quests/chapters/start.snbt";
    write(&tmp.path().join("modpack").join(path), CHAPTER);
    let files = [rows(
        path,
        "",
        &[
            ("title", "First Steps", "첫걸음"),
            ("quests[0].description[0]", "Punch a tree to", "나무를 때려"),
            (
                "quests[0].description[1]",
                "get some wood.",
                "목재를 구해요.",
            ),
            (
                "quests[0].tasks[0].title",
                "&6Get a log",
                "&6통나무를 구해요 \\\\& 놀아요",
            ),
            (
                "quests[0].tasks[0].item.tag.display.Name::jsonseg[1]",
                "The Log",
                "그 통나무",
            ),
            ("quests[1].title", "2-in-1", "2 in 1"),
        ],
    )];
    let config = config(tmp.path());
    let made = Translation::of(&config, &files);
    let quests: Vec<(&str, &[Row])> = made
        .quests
        .iter()
        .map(|(key, rows)| (key.as_str(), rows.as_slice()))
        .collect();
    let whole = row(
        "나무를 때려\n목재를 구해요.",
        Some("Punch a tree to\nget some wood."),
    );
    assert_eq!(
        quests,
        [
            (
                "chapter.0A1B2C3D4E5F6071.title",
                &[row("첫걸음", Some("First Steps"))][..]
            ),
            (
                "quest.0A1B2C3D4E5F6072.quest_desc.0",
                &[whole, row("나무를 때려", None)]
            ),
            (
                "quest.0A1B2C3D4E5F6072.quest_desc.1",
                &[row("목재를 구해요.", None)]
            ),
            // With a line of a list missing, the mod takes it for another one.
            (
                "quest.0A1B2C3D4E5F6072.quest_desc.3",
                &[row("- SteamVR", None)]
            ),
            ("quest.0A1B2C3D4E5F6072.quest_desc.4", &[row("Bye", None)]),
            (
                "quest.0A1B2C3D4E5F6074.title",
                &[row("2 in 1", Some("2-in-1"))]
            ),
            (
                "task.0A1B2C3D4E5F6073.title",
                &[row("&6통나무를 구해요 \\& 놀아요", Some("&6Get a log"))]
            ),
        ]
    );
    assert_eq!(shown(&made, "The Log").as_deref(), Some("그 통나무"));
    let installed = Installed::read(Path::new(&config.modpack_root), None, None, "ko_kr");
    assert_eq!(installed.unused(&config, &files, &made), []);
}

/// The name of a mod is an answer, too. Who counts the lines finds it where a
/// translation would be, and the screen stays as it is.
#[test]
fn an_answer_may_be_the_text_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let quests = "config/ftbquests/quests/chapters/start.snbt";
    write(&tmp.path().join("modpack").join(quests), CHAPTER);
    let code = |text: &str| code_text::key("m", text);
    let [name, changed, sentence] = ["Curse Forge", "2-in-1 mode", "Nobody asked for this"];
    let scripts = "kubejs/client_scripts/a.js";
    let mut files = [
        rows(quests, "", &[("title", "First Steps", "First Steps")]),
        rows(
            "mods/m.jar!/assets/m/lang/en_us.json",
            "m",
            &[
                ("a", "Jade", "Jade"),
                ("b", sentence, sentence),
                (&code(name), name, name),
                (&code(changed), changed, "2 in 1 mode"),
                (&code(sentence), sentence, sentence),
            ],
        ),
        rows(
            scripts,
            "",
            &[
                ("0", "Iron Chests", "Iron Chests"),
                ("1", "Silent Gear", "Silent Gear"),
                ("2", sentence, sentence),
                ("3", "Not Asked", "Not Asked"),
            ],
        ),
        // Whoever has other words for one goes first.
        rows(
            "kubejs/client_scripts/b.js",
            "",
            &[("0", "Silent Gear", "조용한 장비")],
        ),
    ];
    // Nobody has answered this one. It only stands in the file.
    files[2].fresh.shift_remove("3");
    let made = Translation::of(&config(tmp.path()), &files);
    let lines: BTreeMap<&str, &str> = made.mods["m"]
        .lang
        .iter()
        .map(|(key, rows)| (key.as_str(), rows[0].text.as_str()))
        .collect();
    let expected = [
        ("a", "Jade"),
        (&code(name), name),
        (&code(changed), changed),
    ];
    assert_eq!(lines, BTreeMap::from(expected));
    assert_eq!(made.quests, Rows::new());
    for (text, there) in [
        ("First Steps", Some("First Steps")),
        ("Iron Chests", Some("Iron Chests")),
        ("Silent Gear", Some("조용한 장비")),
        (sentence, None),
        ("Not Asked", None),
    ] {
        assert_eq!(shown(&made, text).as_deref(), there, "{text}");
    }
}

#[test]
fn a_word_by_itself_says_where_it_is_from() {
    let tmp = tempfile::tempdir().unwrap();
    let files = [
        rows(
            "kubejs/data/p/advancements/a.json",
            "",
            &[
                ("display.title.0001", "&6Oath", "&6맹세"),
                ("display.description.0001", "Swear the oath", "맹세해요"),
            ],
        ),
        rows(
            "kubejs/data/p/functions/a.mcfunction",
            "",
            &[
                ("line.1.0001", "Run!", "뛰어!"),
                ("line.2.custom_name.0001", "Durendal", "뒤랑달"),
                ("line.3.CustomName.0001", "Bob", "밥"),
                ("line.4.dialog.yes.label.0001", "Yes", "네"),
            ],
        ),
        rows(
            "config/flan/lang/en_us.json",
            "",
            &[
                ("tip[0]", "Needs a power of up to", "전력이 최대"),
                ("tip[1]", "about 8 RF.", "8 RF."),
                ("other", "Up to 8 RF", "8 RF"),
            ],
        ),
        rows(
            "mods/m.jar!/data/m/lang/en_us.json",
            "m",
            &[("a", "Home", "집"), ("b", "Welcome home", "어서 와요")],
        ),
        rows("kubejs/client_scripts/a.js", "", &[("0", "Oath", "오스")]),
        rows(
            "datapacks/p/data/p/dialog/a.json",
            "",
            &[
                ("actions.0.label.0001", "Cancel ", "취소"),
                (
                    "body.0.item.components.item_name.0001",
                    "Excalibur",
                    "엑스칼리버",
                ),
            ],
        ),
    ];
    let config = config(tmp.path());
    let made = Translation::of(&config, &files);
    // A script's own word goes before the one heard somewhere, and a coloured
    // text is there without its colours as well.
    assert_eq!(shown(&made, "Oath").as_deref(), Some("오스"));
    assert_eq!(shown(&made, "&6Oath").as_deref(), Some("&6맹세"));
    assert_eq!(shown(&made, "Home").as_deref(), Some("집"));
    // A line of a sentence is part of it, with a letter of the language or
    // without.
    assert_eq!(shown(&made, "about 8 RF.").as_deref(), Some("8 RF."));
    // By itself such an answer is none that the mod could tell from the game's
    // own words. The text stays, and nobody has to translate it any more.
    let text = "Up to 8 RF";
    assert_eq!(shown(&made, text).as_deref(), Some(text));
    let words = |texts: &[&str]| -> BTreeSet<u64> {
        texts.iter().map(|text| hash(text.as_bytes())).collect()
    };
    assert_eq!(
        made.words,
        BTreeMap::from([
            (WordPlace::Advancement, words(&["&6Oath", "Oath"])),
            (WordPlace::Item, words(&["Durendal", "Excalibur"])),
            (WordPlace::Said, words(&["Run!", "Yes", "Cancel "])),
        ])
    );
    // What a mod says from its server is the same in every pack.
    let key = code_text::key("m", "Welcome home");
    assert_eq!(made.mods["m"].lang[&key], [row("어서 와요", None)]);

    let installed = Installed::read(Path::new(&config.modpack_root), None, None, "ko_kr");
    let unused = installed.unused(&config, &files, &made);
    // Anybody can be called Bob.
    let one_word = [(1, "line.3.CustomName.0001"), (3, "a")];
    let one_word = one_word.map(|(file, key)| Unused {
        source_path: files[file].source_path.clone(),
        key: key.to_owned(),
        why: Why::OneWord,
    });
    assert_eq!(unused, one_word);
    // "Welcome home" and nothing of what the overrides have as well.
    assert_eq!(
        only_here(&files, &unused),
        BTreeMap::from([(Kind::Messages, 1)])
    );
}

#[test]
fn the_check_says_why_a_row_is_not_shown() {
    let tmp = tempfile::tempdir().unwrap();
    jar(
        tmp.path(),
        "m.jar",
        &[
            (
                "assets/m/lang/en_us.json",
                r#"{"a": "Alpha", "b": "Beta", "c": "%s left", "same": "TNT"}"#,
            ),
            ("assets/m/lang/ko_kr.json", r#"{"b": "베에타"}"#),
        ],
    );
    let own = "kubejs/assets/m/lang/en_us.json";
    let own = write(&tmp.path().join("modpack").join(own), r#"{"a": "Omega"}"#);
    let path = "mods/m.jar!/assets/m/lang/en_us.json";
    let files = [rows(
        path,
        "m",
        &[
            ("a", "Alpha", "알파"),
            ("b", "Beta", "베타"),
            ("c", "%s left", "남았어요"),
            ("gone", "Gone", "없음"),
            ("same", "TNT", "TNT"),
        ],
    )];
    let config = config(tmp.path());
    let made = Translation::of(&config, &files);
    let why = |overlay: Option<&Overlay>| -> Vec<(String, Why)> {
        let game = Path::new(&config.modpack_root);
        let installed = Installed::read(game, overlay, None, "ko_kr");
        let unused = installed.unused(&config, &files, &made).into_iter();
        unused.map(|row| (row.key, row.why)).collect()
    };
    let left = |rows: &[(&str, Why)]| -> Vec<(String, Why)> {
        rows.iter()
            .map(|(key, why)| ((*key).to_owned(), *why))
            .collect()
    };
    let others = [("b", Why::Own), ("c", Why::Values), ("gone", Why::Missing)];
    let mut all = vec![("a", Why::Changed)];
    all.extend(others);
    assert_eq!(why(None), left(&all));
    // The app has put that file there, and it goes again.
    let mut overlay = Overlay::default();
    let own = Path::new(&own).strip_prefix(&config.modpack_root).unwrap();
    overlay.insert(own.to_string_lossy().into_owned(), None);
    assert_eq!(why(Some(&overlay)), left(&others));
}

fn recipe(of: &str) -> Value {
    json!({
        "of": of.repeat(64), "coarse": false,
        "pieces": [{
            "was": "xxxx", "text": "나가기", "box": [100.0, 200.5, 900.0, 800.0],
            "angle": 0.0, "align": "left", "role": "words", "face": "sans",
            "weight": "regular", "color": "#ffffff", "outline": null, "depth": null,
        }],
    })
}

#[test]
fn a_picture_goes_by_the_name_the_game_has_for_it() {
    let mut made = Translation::default();
    let menu = "config/fancymenu/assets/Exit.png";
    let own = "kubejs/assets/m/textures/a.png";
    assert!(made.add_picture(own, &recipe("a")));
    assert!(made.add_picture("mods/m.jar!/assets/m/textures/a.png", &recipe("b")));
    assert!(made.add_picture(own, &recipe("a")));
    assert!(made.add_picture(menu, &recipe("c")));
    for path in [
        "mods/m.jar!/assets/m/textures/two words.png",
        "mods/m.jar!/assets/M/textures/a.png",
        "mods/m.jar!/logo.png",
        "config/a:b.png",
    ] {
        assert!(!made.add_picture(path, &recipe("a")), "{path}");
    }
    assert!(!made.add_picture(own, &json!({"of": "a", "pieces": []})));
    let file: Value = serde_json::to_value(&made).unwrap();
    let pieces = json!([{
        "was": "xxxx", "text": "나가기", "box": [100, 200.5, 900, 800],
        "angle": 0, "align": "left", "role": "words", "face": "sans",
        "weight": "regular", "color": "#ffffff",
    }]);
    let recipe = |of: &str| json!({"of": of.repeat(64), "pieces": pieces});
    assert_eq!(
        file["mods"]["m"]["pictures"],
        json!({"textures/a.png": [recipe("a"), recipe("b")]})
    );
    assert_eq!(
        file["pictures"],
        json!({"config/fancymenu/assets/exit.png": [recipe("c")]})
    );
}

fn some() -> Translation {
    let mut made = Translation {
        game: Some("1.20.1".to_owned()),
        ..Translation::default()
    };
    let lang = Rows::from([(
        "a".to_owned(),
        vec![
            Row {
                corrects: true,
                ..row("알파", Some("Alpha"))
            },
            row("가", None),
        ],
    )]);
    let texts = Texts {
        lang,
        pages: BTreeMap::from([("guide/_ko_kr/a.md".to_owned(), "# 시작".to_owned())]),
        ..Texts::default()
    };
    made.mods.insert("m".to_owned(), texts);
    made.shown.insert(hash(b"Oath"), "맹세".to_owned());
    made.words
        .insert(WordPlace::Item, BTreeSet::from([hash(b"Oath")]));
    made.quests
        .insert("quest.6ac67b94.title".to_owned(), vec![row("나무", None)]);
    assert!(made.add_picture("kubejs/assets/m/textures/a.png", &recipe("a")));
    made
}

#[test]
fn what_is_written_is_read_again_and_always_the_same_bytes() {
    let made = some();
    let bytes = made.write();
    assert_eq!(Translation::read(&bytes).as_ref(), Ok(&made));
    assert_eq!(made.clone().write(), bytes);
    // No time and no system in its head.
    assert_eq!(bytes[..10], [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255]);
    let mut json = String::new();
    GzDecoder::new(&bytes[..])
        .read_to_string(&mut json)
        .unwrap();
    let text = concat!(
        r#"{"game":"1.20.1","mods":{"m":{"lang":{"a":[["알파","HASH",1],["가"]]},"#,
        r##""pages":{"guide/_ko_kr/a.md":"# 시작"},"pictures":{"##,
    );
    let text = text.replace("HASH", &format!("{:016x}", hash(b"Alpha")));
    assert!(json.starts_with(&text), "{json}");
    let words = format!(r#""words":{{"item":["{:016x}"]}}}}"#, hash(b"Oath"));
    assert!(json.ends_with(&words), "{json}");
}

#[test]
fn a_word_on_a_sign_is_known_by_the_line_beside_it() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config(tmp.path());
    let files = [rows(
        "mods/m.jar!/data/m/structure/a.nbt",
        "m",
        &[
            ("sign.1.front.0.0001", "Keep", "들어오지"),
            ("sign.1.front.2.0001", "out", "마세요"),
            ("sign.1.back.0.0001", "Kitchen", "부엌"),
            ("sign.2.Text1.0001", "What are you doing", "여기서"),
            ("sign.2.Text2.0001", "here?", "뭐 해요?"),
            ("sign.3.Text1.0001", "Exit", "출구"),
        ],
    )];
    let made = Translation::of(&config, &files);
    let pairs = ["Keep\nout", "What are you doing\nhere?"];
    let pairs = pairs.map(|pair| hash(pair.as_bytes()));
    assert_eq!(
        made.words,
        BTreeMap::from([(WordPlace::Sign, pairs.into())])
    );
    assert_eq!(shown(&made, "here?").as_deref(), Some("뭐 해요?"));

    let installed = Installed::read(Path::new(&config.modpack_root), None, None, "ko_kr");
    let unused = installed.unused(&config, &files, &made).into_iter();
    let unused: Vec<(String, Why)> = unused.map(|row| (row.key, row.why)).collect();
    let alone = ["sign.1.back.0.0001", "sign.3.Text1.0001"];
    assert_eq!(unused, alone.map(|key| (key.to_owned(), Why::OneWord)));
}

#[test]
fn a_language_file_the_mod_reads_itself_is_a_page() {
    let tmp = tempfile::tempdir().unwrap();
    let english = r#"{"title":"Moonstone","text":"It glows at night."}"#;
    let journal = "assets/m/m/journal_lang/en_us.json";
    jar(tmp.path(), "m.jar", &[(journal, english)]);
    let config = config(tmp.path());
    let files = [rows(
        &format!("mods/m.jar!/{journal}"),
        "m",
        &[
            ("title", "Moonstone", "월장석"),
            ("text", "It glows at night.", "밤에 빛나요."),
        ],
    )];
    let made = Translation::of(&config, &files);
    assert_eq!(
        made.mods["m"].pages["m/journal_lang/ko_kr.json"],
        r#"{"title":"월장석","text":"밤에 빛나요."}"#
    );
    // Whoever takes it out of the jar shows what it says all the same.
    assert_eq!(
        shown(&made, "It glows at night.").as_deref(),
        Some("밤에 빛나요.")
    );
    let installed = Installed::read(Path::new(&config.modpack_root), None, None, "ko_kr");
    assert_eq!(installed.unused(&config, &files, &made), []);
}

#[test]
fn a_file_of_moru_gg_is_read_and_what_is_wrong_in_it_left_out() {
    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    let json = r#"{
        "mods": {
            "m": {"lang": {"a": [["알파", null], ["베타", "0123456789abcdef", 1], ["감마", "no hash"]]}},
            "Not One": {"lang": {}}
        },
        "quests": {}, "shown": {"0123456789abcdef": "가", "short": "나"},
        "words": {"item": ["0123456789abcdef"], "hat": ["0123456789abcdef"]},
        "pictures": {"a.png": [{"of": "short", "pieces": [{}]}]},
        "later": [1, 2]
    }"#;
    io::Write::write_all(&mut packed, json.as_bytes()).unwrap();
    let bytes = packed.finish().unwrap();
    let read = Translation::read(&bytes).unwrap();
    let hash = 0x0123_4567_89ab_cdef;
    let sources: Vec<Option<u64>> = read.mods["m"].lang["a"]
        .iter()
        .map(|row| row.source)
        .collect();
    assert_eq!(sources, [None, Some(hash), None]);
    assert_eq!(read.mods.len(), 1);
    assert_eq!(read.shown, BTreeMap::from([(hash, "가".to_owned())]));
    assert_eq!(read.words.keys().collect::<Vec<_>>(), [&WordPlace::Item]);
    assert_eq!(read.pictures["a.png"], []);
    assert!(Translation::read(json.as_bytes()).is_err());
    assert!(Texts::read(&bytes[..20]).is_err());
}

#[test]
fn what_has_no_room_goes_in_the_order_of_what_it_is_worth() {
    let full = {
        let mut made = some();
        let more = made.mods["m"].clone();
        made.mods.insert("n".to_owned(), more);
        made.files.insert(
            "config/a.json".to_owned(),
            BTreeMap::from([("a".to_owned(), "가".to_owned())]),
        );
        made.own.insert(
            "n".to_owned(),
            BTreeSet::from(["guide/_ko_kr/a.md".to_owned()]),
        );
        made
    };
    let fits = |most: usize| {
        let mut made = full.clone();
        let is_one = made.fit_into(most);
        assert!(!is_one || size(&made) <= most);
        is_one.then_some(made)
    };
    let all = size(&full);
    assert_eq!(fits(all), Some(full.clone()));
    let mut made = full.clone();
    made.mods
        .values_mut()
        .for_each(|texts| texts.pictures.clear());
    assert_eq!(fits(all - 1), Some(made.clone()));
    made.files.clear();
    assert_eq!(fits(size(&made)), Some(made.clone()));
    let least = size(&made) - 1;
    made.mods.remove("n");
    made.own.clear();
    assert_eq!(fits(least), Some(made.clone()));
    made.mods.clear();
    assert_eq!(fits(size(&made)), Some(made.clone()));
    assert_eq!(fits(size(&made) - 1), None);
}
