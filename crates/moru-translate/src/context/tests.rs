use moru_core::batching::Entries;
use moru_core::jar::{CodeMod, LineValue};

use super::*;

fn file(path: &str, handler: Handler, rows: &[(&str, &str)]) -> LaneFile {
    let rows = rows
        .iter()
        .map(|(key, text)| ((*key).to_owned(), (*text).to_owned()));
    LaneFile {
        path: path.into(),
        handler: handler.name().into(),
        namespace: String::new(),
        source: rows.collect::<Entries>(),
        existing: Entries::new(),
    }
}

fn shown(file: LaneFile) -> Vec<String> {
    in_order(&[file], &QuestOrder::default())
}

/// `heading: [note] key, …` of every scene.
fn in_order(files: &[LaneFile], order: &QuestOrder) -> Vec<String> {
    scenes(files, &[], order)
        .into_iter()
        .map(|scene| {
            let rows = scene.rows.iter().enumerate().map(|(at, row)| {
                let note = scene.notes.get(at).map_or("", String::as_str);
                format!("[{note}] {}", row.key)
            });
            format!("{}: {}", scene.about, rows.collect::<Vec<_>>().join(", "))
        })
        .collect()
}

#[test]
fn a_line_tells_what_the_code_of_its_mod_puts_in() {
    let code = |id: &str, values: &[(&str, &[LineValue])]| CodeMod {
        id: id.to_owned(),
        version: None,
        jar: format!("mods/{id}.jar"),
        texts: Vec::new(),
        reads: Vec::new(),
        given: Vec::new(),
        values: values
            .iter()
            .map(|(key, values)| ((*key).to_owned(), values.to_vec()))
            .collect(),
    };
    let values = Values::of(&[
        code(
            "mill",
            &[
                ("message.mill.left", &[LineValue::Player]),
                ("message.mill.sold", &[LineValue::Item, LineValue::Number]),
                ("message.mill.any", &[LineValue::Item]),
            ],
        ),
        code("lamp", &[("message.mill.any", &[LineValue::Number])]),
    ]);
    let files = [file(
        "mods/mill.jar!/assets/mill/lang/en_us.json",
        Handler::Language,
        &[
            ("message.mill.left", "%s left"),
            ("message.mill.sold", "%2$s of %1$s sold"),
            ("message.mill.any", "%s is gone"),
        ],
    )];
    let mut scenes = scenes(&files, &[], &QuestOrder::default());
    let before = scenes[0].notes.clone();
    values.tell(&mut scenes, &files);
    let added: Vec<&str> = scenes[0]
        .notes
        .iter()
        .zip(&before)
        .map(|(note, before)| note.strip_prefix(before.as_str()).unwrap())
        .collect();
    assert_eq!(
        added,
        [
            ", {{ARG}} is a player's name",
            ", {{ARG1}} is a number, {{ARG2}} is an item's name",
            // Two mods disagree.
            "",
        ]
    );
}

#[test]
fn a_mods_rows_stand_with_what_they_are_about() {
    let found = shown(file(
        "mods/mill.jar!/assets/mill/lang/en_us.json",
        Handler::Language,
        &[
            ("item.mill.hammer.tooltip", "Hits hard and then some more."),
            ("item.mill.hammer", "Frost Hammer"),
            ("item.mill.lamp", "Frost Lamp"),
            ("attribute.name.mill.grit", "Grit"),
            ("attribute.name.mill.heft", "Heft"),
            (
                "attribute.name.mill.grit.desc",
                "How much dust you can take",
            ),
            ("attribute.name.mill.heft.desc", "How much you can carry"),
            ("death.attack.mill:cold", "%s froze"),
            ("subtitles.entity.mill.ghoul.hurt", "Ghoul hurts"),
            ("dialogue.mill.miller.1", "Who goes there?"),
            ("dialogue.mill.miller.2", "Oh, you again"),
            ("guard.dialogue.night/1", "Halt!"),
            ("guard.farewell/1", "Off with you."),
            ("welcome/1", "Good morning."),
        ],
    ));
    assert_eq!(
        found,
        [
            "Things of the mod mill, each with the lines that explain it: [name] item.mill.hammer, [] item.mill.hammer.tooltip",
            "Names of the mod mill, all of the kind item: [] item.mill.lamp",
            "Things of the mod mill, each with the lines that explain it: [name] attribute.name.mill.grit, [] attribute.name.mill.grit.desc, [name] attribute.name.mill.heft, [] attribute.name.mill.heft.desc",
            "Interface and messages of the mod mill: [death.attack.cold] death.attack.mill:cold, [sound, entity.ghoul.hurt] subtitles.entity.mill.ghoul.hurt",
            "Dialogue `dialogue.mill.miller` of the mod mill, one of these lines at a time: [said by miller] dialogue.mill.miller.1, [said by miller] dialogue.mill.miller.2",
            "Dialogue `guard.dialogue.night` of the mod mill, one of these lines at a time: [said by guard] guard.dialogue.night/1",
            "Dialogue `guard.farewell` of the mod mill, one of these lines at a time: [said by guard] guard.farewell/1",
            "Dialogue `welcome` of the mod mill, one of these lines at a time: [said by somebody] welcome/1",
        ]
    );
}

/// A guide in a language file has its titles in one part of it and its texts
/// in another.
#[test]
fn titles_stand_with_the_text_they_are_of() {
    let topics = ["mill", "dam", "weir"];
    let rows: Vec<(String, &str)> = [
        ("guide.entry.", "", "Grain"),
        ("guide.entry.", ".description", "What it is made of"),
        ("guide.page.headline.", "", "Grain"),
        ("guide.page.text.", ".1", "Water turns the wheel."),
        ("gui.confirm.", "", "Done"),
    ]
    .into_iter()
    .flat_map(|(part, field, text)| {
        topics.map(|topic| (format!("mill.{part}{topic}{field}"), text))
    })
    .collect();
    let mut rows: Vec<(&str, &str)> = rows
        .iter()
        .map(|(key, text)| (key.as_str(), *text))
        .collect();
    rows.push(("mill.gui.other.mill", "Mill"));
    let found = shown(file(
        "mods/mill.jar!/assets/mill/lang/en_us.json",
        Handler::Language,
        &rows,
    ));
    let keys: Vec<&str> = found[0]
        .split("] ")
        .skip(1)
        .map(|row| row.split(',').next().unwrap_or(row))
        .collect();
    assert_eq!(
        keys[..5],
        [
            "mill.guide.entry.mill",
            "mill.guide.entry.mill.description",
            "mill.guide.page.headline.mill",
            "mill.guide.page.text.mill.1",
            "mill.gui.confirm.mill",
        ]
    );
    assert_eq!(keys.last(), Some(&"mill.gui.other.mill"));
}

#[test]
fn a_quest_comes_with_what_its_book_shows_beside_it() {
    let path = "config/ftbquests/quests/chapters/mill.snbt";
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(path).parent().unwrap()).unwrap();
    let chapter = r#"{ id: "C1", quests: [
        {
            icon: { id: "minecraft:iron_pickaxe", Count: 1 }
            id: "A1"
            tasks: [
                { id: "T1", type: "item", item: "mill:frost_hammer" }
                { id: "T2", type: "item", item: { id: "itemfilters:or" } }
                { id: "T3", type: "kill", entity: "minecraft:zombie" }
            ]
        }
        { icon: "ftbquests:book", id: "A2", tasks: [{ id: "T4", type: "checkmark" }] }
    ] }"#;
    std::fs::write(dir.path().join(path), chapter).unwrap();
    let rows = [
        ("quests[0].title", "Breaking the Ice"),
        ("quests[0].description[0]", "Go north."),
        ("quests[1].title", "Rest"),
    ];
    let files = [file(path, Handler::FtbQuests, &rows)];
    assert_eq!(
        in_order(&files, &QuestOrder::read(dir.path(), &files)),
        [
            "Quests of the chapter \"mill\": [title; its icon: iron pickaxe; \
             asks for: frost hammer, zombie] quests[0].title, [] quests[0].description[0], \
             [title] quests[1].title"
        ]
    );
}

#[test]
fn a_quest_is_its_title_its_text_in_order_and_its_tasks() {
    let found = shown(file(
        "config/ftbquests/quests/chapters/old_mill.snbt",
        Handler::FtbQuests,
        &[
            ("quests[0].description[10]", "Good luck."),
            ("quests[0].description[2]", "Take a lamp."),
            ("quests[0].tasks[0].title", "Enter the mill"),
            ("quests[0].title", "Rats!"),
            ("title", "The Old Mill"),
        ],
    ));
    assert_eq!(
        found,
        [
            "Quests of the chapter \"The Old Mill\": [title] title, [title] quests[0].title, [] quests[0].description[2], [] quests[0].description[10], [task] quests[0].tasks[0].title"
        ]
    );
}

/// From Minecraft 1.21 on a book's texts stand apart from its quests, sorted
/// by IDs.
#[test]
fn texts_apart_from_their_quests_are_read_in_the_order_of_the_book() {
    let texts = file(
        "config/ftbquests/quests/lang/en_us.snbt",
        Handler::FtbQuests,
        &[
            ("chapter.00000000000000C1.title", "The Old Mill"),
            ("chapter.00000000000000C2.title", "The Harbour"),
            ("file.0000000000000001.title", "Lantern Bay"),
            ("quest.0A.title", "Never in a chapter"),
            ("quest.1111111111111111.quest_desc[0]", "All aboard!"),
            ("quest.2222222222222222.quest_desc[10]", "Good luck."),
            ("quest.2222222222222222.quest_desc[2]", "Take a lamp."),
            ("quest.2222222222222222.title", "Rats!"),
            ("quest.33333333333333AB.title", "Flour"),
            ("reward.6666666666666666.title", "Cheese"),
            ("task.44444444444444AF.title", "Find the ladder"),
            ("task.5555555555555555.title", "Go down"),
        ],
    );
    let dir = tempfile::tempdir().unwrap();
    let chapters = dir.path().join("config/ftbquests/quests/chapters");
    std::fs::create_dir_all(&chapters).unwrap();
    let mill = r#"{
        id: "00000000000000C1"
        images: [{ click: "", icon: { id: "minecraft:bread" } }]
        quests: [
            { id: "33333333333333AB", tasks: [{ id: "77", item: { id: "2222222222222222" } }] }
            {
                dependencies: ["33333333333333AB"]
                id: "2222222222222222"
                rewards: [{ id: "6666666666666666" }]
                tasks: [{ id: "5555555555555555" } { id: "44444444444444AF" }]
            }
        ]
    }"#;
    std::fs::write(chapters.join("a_mill.snbt"), mill).unwrap();
    let harbour = r#"{ id: "00000000000000C2", quests: [{ id: "1111111111111111" }] }"#;
    std::fs::write(chapters.join("b_harbour.snbt"), harbour).unwrap();
    std::fs::write(chapters.join("broken.snbt"), "{ id: ").unwrap();
    let files = [texts];
    assert_eq!(
        in_order(&files, &QuestOrder::read(dir.path(), &files)),
        [
            "Quests of the chapter \"The Old Mill\": [title] chapter.00000000000000C1.title, \
             [title] quest.33333333333333AB.title, [title] quest.2222222222222222.title, \
             [] quest.2222222222222222.quest_desc[2], [] quest.2222222222222222.quest_desc[10], \
             [task] task.5555555555555555.title, [task] task.44444444444444AF.title, \
             [reward] reward.6666666666666666.title",
            "Quests of the chapter \"The Harbour\": [title] chapter.00000000000000C2.title, \
             [] quest.1111111111111111.quest_desc[0]",
            "Quests: [title] file.0000000000000001.title, [title] quest.0A.title",
        ]
    );
    // Without the pack at least the rows of a quest stay together.
    let apart = in_order(&files, &QuestOrder::default());
    assert_eq!(apart.len(), 1);
    let quest = "[title] quest.2222222222222222.title, [] quest.2222222222222222.quest_desc[2], \
                 [] quest.2222222222222222.quest_desc[10]";
    assert!(
        apart[0].starts_with("Quests: ") && apart[0].contains(quest),
        "{apart:?}"
    );
}

#[test]
fn a_piece_of_a_line_says_which_it_is() {
    let rows = [
        ("quests[0].title", "The Mill"),
        ("quests[0].description[0]::jsonseg[0]", "Read the "),
        ("quests[0].description[0]::jsonseg[1]", "guide"),
        ("quests[0].description[1]", "Then come back."),
    ];
    assert_eq!(
        shown(file(
            "config/ftbquests/quests/mill.snbt",
            Handler::FtbQuests,
            &rows
        )),
        ["Quests of the chapter \"mill\": [title] quests[0].title, \
          [piece 1 of 2] quests[0].description[0]::jsonseg[0], \
          [piece 2 of 2] quests[0].description[0]::jsonseg[1], [] quests[0].description[1]"]
    );
}

/// Keys of numbers, and files of which each has a line or two.
#[test]
fn what_has_no_words_in_its_key_is_told_by_its_file() {
    let told =
        |path: &str, handler: Handler, rows: &[(&str, &str)]| shown(file(path, handler, rows));
    assert_eq!(
        told(
            "mods/mill.jar!/data/mill/structure/village/old_mill.nbt",
            Handler::Datapack,
            &[
                ("container.3.0.lore.0.0001", "It glows."),
                ("container.3.0.name.0001", "Old Lamp"),
                ("entities.0.custom_name.0001", "Miller"),
                ("lectern.40.pages.0.0001", "The wheel turns."),
                ("lectern.40.pages.10.0001", "And turns."),
                ("lectern.40.pages.2.0001", "It "),
                ("lectern.40.pages.2.0003", "creaks."),
                ("lectern.40.title.0001", "Millbook"),
                ("sign.7.back.0.0001", "Closed"),
                ("sign.7.front.0.0001", "Open"),
            ],
        ),
        [
            "Names over the mobs of the building \"village/old mill\" of the mod mill: \
             [] entities.0.custom_name.0001",
            "Items of the building \"village/old mill\" of the mod mill, each with the lines \
             under its name: [name] container.3.0.name.0001, [] container.3.0.lore.0.0001",
            "The book \"Millbook\" of the building \"village/old mill\" of the mod mill: \
             [title] lectern.40.title.0001, [page 1] lectern.40.pages.0.0001, \
             [page 3, piece 1 of 2] lectern.40.pages.2.0001, \
             [page 3, piece 2 of 2] lectern.40.pages.2.0003, \
             [page 11] lectern.40.pages.10.0001",
            "Signs of the building \"village/old mill\" of the mod mill. A sign has 4 lines of \
             about 15 Latin, 11 Korean or 10 full-width characters: [] sign.7.front.0.0001, \
             [back of the sign] sign.7.back.0.0001",
        ]
    );
    assert_eq!(
        told(
            "global_packs/required_data/Pack/data/custom/loot_tables/chests/dock.json",
            Handler::Datapack,
            &[
                ("pools.10.entries.0.functions.0.name.0001", "Net"),
                ("pools.2.entries.0.functions.1.lore.0.0001", "Heavy."),
                ("pools.2.entries.0.functions.2.name.0001", "Anchor"),
            ],
        ),
        [
            "Items of the loot of the modpack, each with the lines under its name: \
          [name] pools.2.entries.0.functions.2.name.0001, \
          [] pools.2.entries.0.functions.1.lore.0.0001, \
          [name] pools.10.entries.0.functions.0.name.0001"
        ]
    );
    assert_eq!(
        told(
            "datapacks/story/data/story/function/intro.mcfunction",
            Handler::Datapack,
            &[
                ("line.12.0001", "Go on."),
                ("line.4.0002", "Welcome!"),
                ("line.7.CustomName.0001", "Guide"),
            ],
        ),
        [
            "Names over the mobs of the commands \"intro\" of the modpack: \
             [] line.7.CustomName.0001",
            "What the commands \"intro\" of the modpack say in the chat or on the screen: \
             [] line.4.0002, [] line.12.0001",
        ]
    );
    assert_eq!(
        told(
            "datapacks/story/data/story/advancement/oaks.json",
            Handler::Datapack,
            &[
                ("criteria.Obtain Dirt Acorn", "Obtain Dirt Acorn"),
                ("display.title.0001", "Old Oaks"),
            ],
        ),
        [
            "Advancements of the modpack: a title, then what to do for it: \
             [title] display.title.0001, \
             [one thing to do for it] criteria.Obtain Dirt Acorn",
        ]
    );
    assert_eq!(
        told(
            "config/triumph/script/bookshelf/oaks.txt",
            Handler::Other,
            &[
                ("setTitle.1", "Old Oaks"),
                ("addCriteria.1", "Obtain Dirt Acorn"),
            ],
        ),
        [
            "Advancements of the file config/triumph/script/bookshelf/oaks.txt: \
             a title, then what to do for it: \
             [title] setTitle.1, [one thing to do for it] addCriteria.1",
        ]
    );
    assert_eq!(
        told(
            "datapacks/story/data/story/dialog/help.json",
            Handler::Datapack,
            &[
                ("actions.0.label.0001", "Report"),
                ("body.0.contents.0001", "Something is wrong?"),
                ("external_title.0001", "Get Support"),
                ("inputs.0.label.0001", "Where"),
                ("title.0001", "Support"),
            ],
        ),
        [
            "What stands in the window \"help\" of the modpack, and on its buttons: \
             [button that opens the window] external_title.0001, \
             [title of the window] title.0001, \
             [] body.0.contents.0001, \
             [what to fill in] inputs.0.label.0001, \
             [button] actions.0.label.0001",
        ]
    );
    assert_eq!(
        told(
            "datapacks/story/data/story/function/ask.mcfunction",
            Handler::Datapack,
            &[
                ("line.2.dialog.actions.0.label.0001", "Red"),
                ("line.2.dialog.title.0001", "Pick a side"),
            ],
        ),
        [
            "What stands in a window the commands \"ask\" of the modpack open, and on its \
             buttons: [title of the window] line.2.dialog.title.0001, \
             [button] line.2.dialog.actions.0.label.0001",
        ]
    );
    assert_eq!(
        told(
            "config/keyflow/pack-profile.json",
            Handler::Datapack,
            &[("displayNameOverrides.key.mill.grind.0001", "Grind it")],
        ),
        ["Names of keys, in the wheel a player picks one from: \
          [key.mill.grind] displayNameOverrides.key.mill.grind.0001"]
    );
    assert_eq!(
        told(
            "config/roughlyenoughitems/collapsible.json5",
            Handler::Datapack,
            &[
                ("customGroups.10.name.0001", "Lamps"),
                ("customGroups.9.name.0001", "Mills")
            ],
        ),
        ["Names of groups of items, in the list of all items: \
          [] customGroups.9.name.0001, [] customGroups.10.name.0001"]
    );
    assert_eq!(
        told(
            "kubejs/client_scripts/mill.js",
            Handler::KubeJsDisplayName,
            &[
                ("ponder.0001", "The Mill"),
                ("chat.0001", "Hello!"),
                ("ponder.0002", "Turn it.")
            ],
        ),
        [
            "What the chat says, from the script kubejs/client_scripts/mill.js: [] chat.0001",
            "Ponder scenes, which show step by step how something is built: a title, then what \
             each step says, from the script kubejs/client_scripts/mill.js: [] ponder.0001, \
             [] ponder.0002",
        ]
    );
    assert_eq!(
        told(
            "config/fancymenu/customization/com.example.gui.skill_tree_layout.txt",
            Handler::Menu,
            &[
                ("element[1].description", "Grind it."),
                ("element[1].description.part[2]", "It takes a while."),
                ("element[1].label", "Grind"),
                ("element[2].source", "Mills"),
            ],
        ),
        ["The screen \"skill tree\", which the modpack made: \
          [button] element[1].label, [tooltip] element[1].description, \
          [tooltip] element[1].description.part[2], [] element[2].source"]
    );
    let tips = "mods/mill.jar!/assets/mill/tips/wheel.json";
    let about = |path: &str, key: &str| told(path, Handler::Menu, &[(key, "Turn it.")]).concat();
    assert!(about(tips, "tip.text").starts_with("Tips to read while the game loads"));
    let splashes = "resourcepacks/a/assets/minecraft/texts/splashes.txt";
    assert!(about(splashes, "splash.0a").starts_with("The yellow lines on the title screen"));
}

#[test]
fn a_language_file_outside_of_the_assets_is_of_its_mod_too() {
    for (path, space) in [
        (
            "mods/book.jar!/assets/book/books/mill/.assets/mill/lang/en_us.json",
            "mill",
        ),
        ("mods/mill.jar!/data/mill/lang/en_us.json", "mill"),
        ("config/mill/lang/en_us.json", "mill"),
        ("resources/mill/mill/data/chat/en_us.lang", "mill"),
        ("config/ftbquests/quests/chapters/mill.snbt", ""),
    ] {
        assert_eq!(super::space(path), space, "{path}");
    }
}

#[test]
fn a_button_is_one_by_its_key_and_what_explains_it_is_not() {
    for (note, is_one) in [
        ("button, in the line \"Press …\", in MillScreen", true),
        ("button.confirm", true),
        ("mill.startButton", true),
        ("options.close_button", true),
        ("button.confirm.tooltip", false),
        ("tooltip, in the line \"Press this button …\"", false),
        ("in MillButton", false),
        ("gui.confirm", false),
        ("", false),
    ] {
        assert_eq!(is_button(note), is_one, "{note}");
    }
}

#[test]
fn a_file_only_its_mod_knows_is_what_its_folder_says() {
    let quest = shown(file(
        "config/openloader/data/more/data/lamps/quests/first.json",
        Handler::Other,
        &[
            ("start.title.text", "A Light"),
            (
                "start.description.text",
                "Bring me a lamp before it is night.",
            ),
            ("complete.description.text", "Now I can see you."),
        ],
    ));
    assert_eq!(
        quest,
        [
            "Quests of the chapter \"first\": [] start.title.text, [] start.description.text, [] complete.description.text"
        ]
    );
    let page = shown(file(
        "mods/lamps.jar!/data/lamps/infos/red_lamp.md",
        Handler::Other,
        &[
            ("heading.1", "Red Lamp"),
            ("text.1", "It is warm."),
            ("text.2", "Don't touch it."),
        ],
    ));
    assert_eq!(
        page,
        ["Guide book of the mod lamps, red lamp: [] heading.1, [] text.1, [] text.2"]
    );
    let shop = shown(file(
        "config/lamps/shop.json",
        Handler::Other,
        &[
            ("[0].title", "Old Lamp"),
            ("[1].title", "New Lamp"),
            ("[0].description", "Give it another night."),
        ],
    ));
    assert_eq!(
        shop,
        [
            "Interface and messages of the file config/lamps/shop.json: [[0].title] [0].title, [[0].description] [0].description, [[1].title] [1].title"
        ]
    );
}
