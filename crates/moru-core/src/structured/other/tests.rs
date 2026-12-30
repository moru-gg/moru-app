use std::collections::BTreeMap;

use super::{accepts, texts};
use crate::handlers::Handler;
use crate::jar::code_text::{CodeMod, ReadKey, ReadText, Reads};
use crate::parsers::Entries;
use crate::structured::{apply, refused};

/// What the code of the mod `lamps` shows of its files.
fn shown(path: Option<&str>, key: ReadKey) -> ReadText {
    ReadText {
        path: path.map(str::to_owned),
        key,
        is_shown: true,
        is_component: false,
        place: None,
        class: String::new(),
        method: String::new(),
        drawn: None,
    }
}

fn field(names: &[&str]) -> ReadKey {
    ReadKey::Field(names.iter().map(|&name| name.to_owned()).collect())
}

fn call(on: Option<&str>, name: &str, arg: usize) -> ReadKey {
    ReadKey::Call {
        on: on.map(str::to_owned),
        name: name.to_owned(),
        arg,
    }
}

fn found(path: &str, source: &str, reads: Vec<ReadText>) -> Vec<(String, String)> {
    let mods = [CodeMod {
        id: "lamps".to_owned(),
        version: None,
        jar: String::new(),
        texts: Vec::new(),
        reads,
        given: Vec::new(),
        values: BTreeMap::new(),
    }];
    let reads = Reads::of(&mods);
    let found = texts(path, source.as_bytes(), &reads.in_file(path));
    found.into_iter().collect()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |&(key, text): &(&str, &str)| (key.to_owned(), text.to_owned());
    pairs.iter().map(owned).collect()
}

#[test]
fn only_what_the_code_shows_is_a_row() {
    let source = r#"[
        // The first one.
        {"id": "warm light", "title": "Warm Light", "steps": ["Dig a hole", "Fill it"]},
        {"id": "cold_light", "title": "Cold Light", "steps": []},
    ]"#;
    let reads = vec![
        shown(Some("config/lamps/rewards.json"), field(&["title"])),
        shown(Some("config/lamps/rewards.json"), field(&["steps"])),
        ReadText {
            is_shown: false,
            ..shown(Some("config/lamps/rewards.json"), field(&["id"]))
        },
    ];
    assert_eq!(
        found("config/lamps/rewards.json", source, reads.clone()),
        pairs(&[
            ("[0].title", "Warm Light"),
            ("[0].steps[0]", "Dig a hole"),
            ("[0].steps[1]", "Fill it"),
            ("[1].title", "Cold Light"),
        ])
    );
    // Another file with the same names in it is nobody's.
    assert_eq!(found("config/chairs/rewards.json", source, reads), []);
}

#[test]
fn a_component_in_a_string_has_its_texts() {
    let name = ReadText {
        is_component: true,
        ..shown(None, field(&["name"]))
    };
    assert_eq!(
        found(
            "mods/a.jar!/data/lamps/kinds/red.json",
            r#"{"name": "{\"text\": \"Red Lamp\", \"color\": \"red\"}", "form": "round one"}"#,
            vec![name.clone()]
        ),
        pairs(&[("name.text", "Red Lamp")])
    );
    // The key of a line says nothing itself.
    assert_eq!(
        found(
            "mods/a.jar!/data/lamps/kinds/blue.json",
            r#"{"name": {"translate": "lamp.blue_one", "fallback": "Blue Lamp"}}"#,
            vec![name]
        ),
        pairs(&[("name.fallback", "Blue Lamp")])
    );
}

#[test]
fn settings_have_the_names_of_their_groups() {
    let hints = || {
        vec![
            shown(None, field(&["hints"])),
            shown(None, field(&["welcome"])),
        ]
    };
    let toml = "[client]\n# What the lamp says.\nhints = [\"Light a lamp\", \"Feed the lamp\"]\nwelcome = \"Hello there\"\ncolor = \"dark blue\"\n";
    assert_eq!(
        found("config/lamps-client.toml", toml, hints()),
        pairs(&[
            ("client.hints[0]", "Light a lamp"),
            ("client.hints[1]", "Feed the lamp"),
            ("client.welcome", "Hello there"),
        ])
    );
    let cfg = "# Settings\n\"the client\" {\n    # What it says.\n    S:hints <\n        Light a lamp\n        Feed the lamp = more light\n     >\n    B:loud=true\n    S:\"welcome\"=Hello there\n    S:color=dark blue\n}\n";
    assert_eq!(
        found("config/lamps.cfg", cfg, hints()),
        pairs(&[
            ("the client.hints[0]", "Light a lamp"),
            ("the client.hints[1]", "Feed the lamp = more light"),
            ("the client.welcome", "Hello there"),
        ])
    );
    let properties = "# welcome=Not this\nwelcome = Hello there\ncolor: dark blue\n";
    assert_eq!(
        found("config/lamps.properties", properties, hints()),
        pairs(&[("welcome", "Hello there")])
    );
    // What an item is called the game itself shows.
    let snbt = "{\n\ttabs: [\n\t\t{ id: \"a b\", welcome: \"Hello there\" }\n\t]\n\titem: {tag: {display: {Name: '{\"text\": \"Old Lamp\"}'}}}\n}\n";
    assert_eq!(
        found("config/lamps/shop.snbt", snbt, hints()),
        pairs(&[
            ("tabs[0].welcome", "Hello there"),
            ("item.tag.display.Name.text", "Old Lamp"),
        ])
    );
}

#[test]
fn a_script_says_its_texts_to_calls() {
    let source = r#"#priority 10
import mods.lamps.Book;
import mods.other.Book as Other;

// setTitle("Not this one");
setTitle("The First Lamp");
setIcon("lamps:red lamp");
/* setTitle("Nor this"); */
Book.addPage("red", "It\'s \"warm\".\nTouch it.");
Other.addPage("red", "Somebody else's");
Book.addPage("blue", format.red("Cold to touch"));
Book.addPage("green", "Made of " + parts);
lamp.displayName = "Old Lamp";
lamp.addTooltip(["Hangs well", "Burns long"]);
"#;
    let reads = vec![
        shown(
            Some("config/lamps/script/**.txt"),
            call(None, "setTitle", 0),
        ),
        shown(None, call(Some("mods.lamps.Book"), "addPage", 1)),
        shown(None, call(None, "displayName=", 0)),
        shown(None, call(None, "addTooltip", 0)),
    ];
    assert_eq!(
        found("config/lamps/script/first/root.txt", source, reads),
        pairs(&[
            ("setTitle.1", "The First Lamp"),
            ("addPage.2", "It's \"warm\".\nTouch it."),
            ("red.1", "Cold to touch"),
            ("displayName.1", "Old Lamp"),
            ("addTooltip.1", "Hangs well"),
            ("addTooltip.2", "Burns long"),
        ])
    );
}

/// The code of the mod with the scripts only keeps these names. Another one
/// lists them.
#[test]
fn what_a_script_leaves_to_do_is_a_row() {
    let source = r#"setTitle("Old Oaks")
criteria = addCriteria("Obtain Dirt Acorn", "minecraft:inventory_changed")
criteria.addItem(<oaks:acorn>)
addCriteria("hasRock", "minecraft:inventory_changed")
addCriteria("has_TagKey[minecraft:item / c:Acorns]", "Not This")
"#;
    let title = shown(None, call(None, "setTitle", 0));
    assert_eq!(
        found("config/triumph/script/acorn.txt", source, vec![title]),
        pairs(&[
            ("setTitle.1", "Old Oaks"),
            ("addCriteria.1", "Obtain Dirt Acorn"),
        ])
    );
}

#[test]
fn a_file_that_is_all_text_has_a_row_for_each_line() {
    let reads = || vec![shown(Some("data/*/wiki/**"), ReadKey::Text)];
    assert_eq!(
        found(
            "mods/a.jar!/data/lamps/wiki/start.txt",
            "Getting Started\n\nFind a lamp.\n",
            reads()
        ),
        pairs(&[
            ("text.1.0", "Getting Started"),
            ("text.2.0", "Find a lamp.")
        ])
    );
    assert_eq!(
        found(
            "mods/a.jar!/data/lamps/wiki/start.md",
            "# Getting Started\n\nA lamp is **warm**, see [the list](list.md).\n",
            reads()
        ),
        pairs(&[
            ("heading.1", "Getting Started"),
            ("text.1", "A lamp is warm, see the list."),
        ])
    );
}

const TASKS: &str = "config/lamps/tasks.txt";

/// The rows of a list of things to do, which the code of the mod names.
fn tasks(source: &str) -> Vec<(String, String)> {
    found(TASKS, source, vec![shown(Some(TASKS), ReadKey::Text)])
}

#[test]
fn a_page_the_code_names_takes_its_translation_and_keeps_the_rest() {
    let source = "\u{feff}===\r\n#§6Getting Started\r\n\r\nLight a lamp\r\n  §7Feed [the fire](https://lamps.example/fire) twice \r\n#§1====\r\n===\r\nFly\r\n- Hang it up";
    let fire = "§7Feed <md-link to=\"(https://lamps.example/fire)\">the fire</md-link> twice";
    let sources = pairs(&[
        ("page.1.0", "§6Getting Started"),
        ("page.2.0", "Light a lamp"),
        ("page.3.0", fire),
        ("page.4.0", "Fly"),
        ("page.5.0", "- Hang it up"),
    ]);
    assert_eq!(tasks(source), sources);

    let translated = pairs(&[
        ("page.1.0", "§6시작하기"),
        ("page.2.0", "등불 켜기"),
        (
            "page.3.0",
            "§7<md-link to=\"(https://lamps.example/fire)\">불</md-link>을 두 번 지피기",
        ),
        ("page.4.0", "날기"),
        ("page.5.0", "- 걸어 두기"),
    ]);
    let (sources, translated): (Entries, Entries) = (
        sources.into_iter().collect(),
        translated.into_iter().collect(),
    );
    let written = apply(
        Handler::Other,
        TASKS,
        source.as_bytes(),
        &translated,
        &sources,
    )
    .unwrap();
    assert_eq!((written.taken, written.refused), (5, Vec::new()));
    assert_eq!(
        String::from_utf8(written.contents).unwrap(),
        "\u{feff}===\r\n#§6시작하기\r\n\r\n등불 켜기\r\n  §7[불](https://lamps.example/fire)을 두 번 지피기 \r\n#§1====\r\n===\r\n날기\r\n- 걸어 두기"
    );
}

#[test]
fn a_line_stays_what_the_mod_takes_it_for() {
    let rows = |rows: &[(&str, &str)]| -> Entries { pairs(rows).into_iter().collect() };
    let sources = rows(&[
        ("page.1.0", "Fly"),
        ("page.2.0", "- [ ] Hang it up"),
        ("page.3.0", "+5 hearts"),
        ("page.4.0", "[Optional] Sleep"),
        ("page.5.0", "Find §c==§0Red§c== lamps"),
    ]);
    let refused = |translated: &[(&str, &str)]| -> Vec<String> {
        let found = refused(Handler::Other, TASKS, &rows(translated), &sources);
        found.into_iter().map(|(key, _)| key).collect()
    };
    let right = [
        ("page.1.0", "날기"),
        ("page.2.0", "- [ ] 걸어 두기"),
        ("page.3.0", "하트 +5"),
        ("page.4.0", "[선택] 자기"),
        ("page.5.0", "§c==§0빨간§c== 등불 찾기"),
    ];
    assert!(refused(&right).is_empty());
    let wrong = [
        ("page.1.0", "# 날기"),
        ("page.2.0", "- 걸어 두기"),
        ("page.3.0", " "),
        ("page.4.0", "=== 자기"),
        ("page.5.0", "#1 빨간 등불 찾기"),
    ];
    assert_eq!(refused(&wrong).len(), 5);
}

/// Korean has the verb behind what ended the line in English.
#[test]
fn a_colour_ends_where_it_did() {
    let lines = [
        (
            "Find §e==§0red§e==",
            "§e==§0빨강§e==을 찾기",
            "§e==§0빨강§e==§r을 찾기",
        ),
        (
            "Light a lamp with §3§lF7",
            "§3§lF7을 눌러 등불 켜기",
            "§3§lF7§r을 눌러 등불 켜기",
        ),
        (
            "Find §e==§0blue§e==",
            "찾기: §e==§0파랑§e==",
            "찾기: §e==§0파랑§e==",
        ),
        (
            "§1--==§0Age of Lamps§1==--",
            "§1--==§0등불의 시대§1==--",
            "§1--==§0등불의 시대§1==--",
        ),
        (
            "Ask §9the keeper§r",
            "§9등불지기§r에게 묻기",
            "§9등불지기§r에게 묻기",
        ),
        // Where the last words of a colour are nobody can tell once they are others.
        (
            "Stay §5far from the gate",
            "§5문에서 멀리 있기",
            "§5문에서 멀리 있기",
        ),
    ];
    let page = lines.map(|(source, ..)| source).join("\n");
    let sources: Entries = tasks(&page).into_iter().collect();
    let translated = lines.iter().map(|&(source, translated, _)| {
        let row = sources.iter().find(|(_, text)| *text == source);
        (
            row.expect("a line of the page").0.clone(),
            translated.to_owned(),
        )
    });
    let translated: Entries = translated.collect();
    let written = apply(
        Handler::Other,
        TASKS,
        page.as_bytes(),
        &translated,
        &sources,
    )
    .unwrap();
    assert_eq!(written.refused, []);
    let wanted = lines.map(|(.., wanted)| wanted).join("\n");
    assert_eq!(String::from_utf8(written.contents).unwrap(), wanted);
}

#[test]
fn settings_and_what_is_for_makers_are_no_pages() {
    let page = "Light a lamp\nFeed the fire\nHang it up\n";
    for path in [
        "config/lamps/README.txt",
        "config/lamps/Lamp - License.txt",
        "config/lamps/CHANGELOG.md",
        "config/lamps/credits.txt",
    ] {
        let reads = vec![shown(Some(path), ReadKey::Text)];
        assert_eq!(found(path, page, reads), [], "{path}");
    }
    for settings in [
        "#What the lamp does\n\nwarm:true\ncolour:dark blue\nscale = 2\n",
        "module;id=lamps:lamp;x=-9;y=14;centered=false;\n",
        "lamps:red_lamp\nlamps:blue_lamp\n",
        "{\n  \"title\": \"Warm Light\",\n  \"is_warm\": true\n}\n",
        "Ash\nBirch\nCherry\nElm\nFir\n",
    ] {
        assert_eq!(tasks(settings), [], "{settings}");
    }
}

/// Nobody writes where there may be something else in the file, or only knows
/// of files like it.
#[test]
fn a_page_nobody_is_sure_of_is_left_as_it_is() {
    let page = "Light a lamp\n".repeat(12);
    let is_written = |path: &str, pattern: &str, source: &str| {
        let rows = found(path, source, vec![shown(Some(pattern), ReadKey::Text)]);
        assert_eq!(rows.len(), 12, "{path}");
        let written = rows.iter().filter(|(key, _)| key.starts_with("page."));
        written.count() > 0
    };
    assert!(is_written(TASKS, TASKS, &page));
    assert!(is_written(TASKS, "config/lamps/**.txt", &page));
    assert!(!is_written(TASKS, "config/**.txt", &page));
    assert!(!is_written(TASKS, TASKS, &format!("{page}warm:true\n")));
    let in_jar = "mods/a.jar!/data/lamps/pages/a.txt";
    assert!(!is_written(in_jar, "data/lamps/pages/a.txt", &page));
}

#[test]
fn what_nobody_reads_is_no_row() {
    let read = |text: &str| {
        let source = serde_json::json!({ "lamp": text }).to_string();
        let reads = vec![shown(Some("config/lamps/*.json"), field(&["*"]))];
        !found("config/lamps/a.json", &source, reads).is_empty()
    };
    for text in [
        "Warm Light",
        "Hello.",
        "§aHello",
        "<gray>Your<aqua>lamp",
        "Shift+Click",
        "Updated to v1.2(beta)",
        "Read <a href=\"lamps\">more</a>",
        "1 + 1 = 2 lamps",
        "{player} is lost",
        "등불",
    ] {
        assert!(read(text), "{text}");
    }
    for text in [
        "item.lamps.red_lamp",
        "lamps:red_lamp",
        "red-lamp",
        "idle",
        "#ffaabb",
        "{player}",
        "v.age / v.life",
        "2 * math.sin(v.age)",
        "q.look('head', 4)",
        "lamps(red, idle)",
        "Fox level=5",
        "fox snowy",
    ] {
        assert!(!read(text), "{text}");
    }
}

#[test]
fn what_is_run_or_said_to_makers_is_no_row() {
    let source = r#"{
        "_comment": "One for each lamp.",
        "onUseCommand": "/say The lamp is lit",
        "title": "Old Lamp",
        "text": "red lamp",
        "hints": ["look around"]
    }"#;
    let reads = vec![shown(Some("config/lamps/*.json"), field(&["*"]))];
    assert_eq!(
        found("config/lamps/a.json", source, reads),
        pairs(&[
            ("title", "Old Lamp"),
            ("text", "red lamp"),
            ("hints[0]", "look around"),
        ])
    );
}

#[test]
fn names_to_pick_one_from_stay_as_they_are() {
    let reads = || vec![shown(Some("data/*/lamps/**.json"), field(&["*"]))];
    let source = r#"{"name": "Old Lamp", "surnames": ["Ash", "Birch"], "hints": ["Look up"]}"#;
    assert_eq!(
        found("data/lamps/lamps/a.json", source, reads()),
        pairs(&[("name", "Old Lamp"), ("hints[0]", "Look up")])
    );
    let names = found(
        "data/lamps/lamps/names.json",
        r#"["Ash", "Birch"]"#,
        reads(),
    );
    assert!(names.is_empty());
    assert!(!accepts("assets/lamps/musics.json"));
    assert!(accepts("data/songsoflamps/people/smith.json"));
}

#[test]
fn a_settings_file_is_no_page_even_for_a_mod_that_reads_it_whole() {
    let reads = vec![
        shown(Some("config/lamps.toml"), ReadKey::Text),
        shown(Some("config/lamps.toml"), field(&["title"])),
    ];
    let source = "# How warm it is\nheat = \"very warm\"\ntitle = \"Old Lamp\"\n";
    assert_eq!(
        found("config/lamps.toml", source, reads),
        pairs(&[("title", "Old Lamp")])
    );
}
