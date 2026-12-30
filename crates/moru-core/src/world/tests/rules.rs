//! Rules of a resource pack that go by what a thing is called.

use super::resources::members;
use super::*;
use crate::world::patch::{Patch, apply};

const CIT: &str = "assets/minecraft/optifine/cit";
const RANDOM: &str = "assets/minecraft/optifine/random/entity";

/// A chest of papers with these names, and a mob from a function.
fn named(names: &[&str], mob: &str) -> World {
    let paper = |name: &&str| {
        let name = name.replace('\'', r"\'");
        format!(
            r#"{{id:"minecraft:paper",Count:1b,tag:{{display:{{Name:'{{"text":"{name}"}}'}}}}}}"#
        )
    };
    let papers: Vec<String> = names.iter().map(paper).collect();
    let chest = format!(
        r#"{{id:"minecraft:chest",x:1,y:1,z:1,Items:[{}]}}"#,
        papers.join(",")
    );
    let mob = format!(r#"summon ghast ~ ~ ~ {{CustomName:'{{"text":"{mob}"}}'}}"#);
    small(3465, "1.20.1", &chest, &mob)
}

fn put(world: &World, files: &[(&str, &str)]) {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    world.file("resources.zip", zipped(&files));
}

fn pack(copy: &Copied) -> BTreeMap<String, String> {
    let pack = std::fs::read(copy.path.join("resources.zip")).unwrap();
    let files = members(pack).into_iter();
    files
        .map(|(name, bytes)| (name, String::from_utf8(bytes).unwrap()))
        .collect()
}

fn names(scan: &ScanResult) -> Vec<String> {
    let rows = rows(scan).into_iter();
    let names = rows.filter(|(row, _)| row.starts_with("names#"));
    names.map(|(_, name)| name).collect()
}

fn translated(_: &str, text: &str) -> Option<String> {
    let text = match text {
        "Royal Pass" => "왕실 출입증",
        "Drake's Wing" => "용의 날개",
        "Bumblord" => "범블로드",
        "Golden Key" => "황금 열쇠 (1)",
        "Old Key" => "낡은 열쇠",
        _ => return None,
    };
    Some(text.to_owned())
}

#[test]
fn a_thing_keeps_its_look_as_the_rules_know_both_of_its_names() {
    let world = named(&["Royal Pass", "Drake's Wing", "Plain Paper"], "Bumblord");
    let pass = |name: &str| {
        format!("# Royal Pass\r\ntype=item\r\nnbt.display.Name={name}\r\ntexture=pass\r\n")
    };
    let wing = r#"nbt.display.Name = ipattern:*"Drake's Wing"*"#;
    let ghast = "skins.1=2\nname.1=iregex:(Bumblord|.*hal)\nskins.2=3\nname.2=Some one\\\n   else";
    put(
        &world,
        &[
            (
                &format!("{CIT}/pass.properties"),
                &pass("ipattern:*royal pass*"),
            ),
            (&format!("{CIT}/other.properties"), &pass("Red Pass")),
            (&format!("{CIT}/wing.properties"), wing),
            (&format!("{RANDOM}/ghast.properties"), ghast),
        ],
    );
    let found = scan(&world.root);
    assert_eq!(
        names(&found),
        ["Bumblord", "Drake's Wing", "Plain Paper", "Royal Pass"]
    );
    let map = found.map.unwrap();
    assert_eq!(map.left, []);
    let looks = ["Bumblord", "Drake's Wing", "Royal Pass"];
    assert_eq!(map.looks, looks.map(str::to_owned).into());

    let copy = copy_to(&world.root, &world.out, "copy", translated);
    let after = pack(&copy);
    // One that CIT Resewn, Entity Texture Features and OptiFine read alike.
    let name = r"regex:(?iu)(?:.*royal pass.*|\uc655\uc2e4 \ucd9c\uc785\uc99d)";
    assert_eq!(after[&format!("{CIT}/pass.properties")], pass(name));
    assert_eq!(after[&format!("{CIT}/other.properties")], pass("Red Pass"));
    assert_eq!(
        after[&format!("{CIT}/wing.properties")],
        r#"nbt.display.Name = regex:(?iu)(?:.*"Drake's Wing".*|\uc6a9\uc758 \ub0a0\uac1c)"#
    );
    assert_eq!(
        after[&format!("{RANDOM}/ghast.properties")],
        ghast.replace(
            "iregex:(Bumblord|.*hal)",
            r"regex:(?iu)(?:(Bumblord|.*hal)|\ubc94\ube14\ub85c\ub4dc)"
        )
    );
    // The names are in the map as the rules have them.
    let terrain = chunk_text(&std::fs::read(copy.path.join(TERRAIN)).unwrap(), 0);
    assert!(terrain.contains("왕실 출입증") && !terrain.contains("Royal Pass"));

    // A second translation finds nothing to add.
    let again = copy_to(&world.root, &world.out, "again", |_, _| None);
    assert_eq!(pack(&again)[&format!("{CIT}/wing.properties")], wing);
}

#[test]
fn a_line_of_lore_a_rule_goes_by_is_known_in_both_languages() {
    let chest = r#"{id:"minecraft:chest",x:1,y:1,z:1,Items:[{id:"minecraft:paper",Count:1b,tag:{display:{Lore:['{"text":"Seal of the Crown"}']}}}]}"#;
    let world = small(3465, "1.20.1", chest, "");
    let seal = format!("{CIT}/seal.properties");
    put(&world, &[(&seal, "nbt.display.Lore.*=pattern:Seal of*")]);
    let copy = copy_to(&world.root, &world.out, "copy", |_, text| {
        (text == "Seal of the Crown").then(|| "왕관의 인장".to_owned())
    });
    assert_eq!(
        pack(&copy)[&seal],
        r"nbt.display.Lore.*=regex:(?:Seal of.*|\uc655\uad00\uc758 \uc778\uc7a5)"
    );
}

#[test]
fn a_name_stays_where_a_rule_cant_take_another() {
    for rule in [
        "!ipattern:royal*",
        r#"raw:{"text":"Royal Pass"}"#,
        "regex:(?!Old ).*(?<=Royal Pass)",
    ] {
        let world = named(&["Royal Pass"], "Bumblord");
        let pass = format!("{CIT}/pass.properties");
        let text = format!("nbt.display.Name={rule}");
        put(&world, &[(&pass, &text)]);
        assert_eq!(
            left(&world),
            [("Royal Pass".to_owned(), Reason::Texture)],
            "{rule}"
        );
        let copy = copy_to(&world.root, &world.out, "copy", translated);
        assert_eq!(pack(&copy)[&pass], text);
    }
}

#[test]
fn a_name_that_only_tells_a_picture_is_no_work() {
    let world = named(&["castle_comms", "wingSmall", "Royal Pass"], "Bumblord");
    let rule = |name: &str| format!("nbt.display.Name={name}");
    put(
        &world,
        &[
            (&format!("{CIT}/a.properties"), &rule("castle_comms")),
            (&format!("{CIT}/b.properties"), &rule("ipattern:wingsmall")),
            (&format!("{CIT}/c.properties"), &rule("Royal Pass")),
        ],
    );
    assert_eq!(names(&scan(&world.root)), ["Bumblord", "Royal Pass"]);
    assert_eq!(left(&world), []);
}

#[test]
fn an_item_definition_gets_a_case_for_both_names() {
    let paper = |name: &str| {
        format!(r#"{{id:"minecraft:paper",count:1,components:{{"minecraft:custom_name":{name}}}}}"#)
    };
    let chest = format!(
        r#"{{id:"minecraft:chest",x:1,y:1,z:1,Items:[{},{}]}}"#,
        paper(r#""Golden Key""#),
        paper(r#"{text:"Old Key",color:"gray"}"#)
    );
    let world = small(4325, "1.21.5", &chest, "");
    let model = |golden: &str, old: &str| {
        format!(
            r#"{{"model":{{"type":"range_dispatch","entries":[{{"model":{{"type":"select","property":"component","component":"custom_name","cases":[
  {{"when":{golden},"model":{{"type":"model","model":"castle:golden"}}}},
  {{"when":[{old},"Spare Key"],"model":{{"type":"model","model":"castle:old"}}}}]}}}}]}}}}"#
        )
    };
    let old = r#"{"text":"Old Key","color":"gray"}"#;
    let key = "assets/castle/items/key.json";
    put(&world, &[(key, &model(r#""Golden Key""#, old))]);
    let copy = copy_to(&world.root, &world.out, "copy", translated);
    assert_eq!(
        pack(&copy)[key],
        model(
            r#"["Golden Key", "황금 열쇠 (1)"]"#,
            &format!(r#"{old}, {{"text":"낡은 열쇠","color":"gray"}}"#)
        )
    );
}

#[test]
fn a_patch_leaves_a_name_whose_look_hangs_on_a_pack_that_isnt_there() {
    let world = named(&["Royal Pass", "Plain Paper"], "Bumblord");
    let pass = format!("{CIT}/pass.properties");
    let rule = "nbt.display.Name=Royal Pass";
    put(&world, &[(&pass, rule)]);
    let found = scan(&world.root);
    let files = outputs(&found, |_, text| match text {
        "Plain Paper" => Some("흰 종이".to_owned()),
        _ => translated("", text),
    });
    let map = found.map.unwrap();
    let patch = Patch::new(
        &map.name,
        None,
        &map.fingerprint,
        ("en_us", "ko_kr"),
        None,
        &files,
    )
    .unwrap()
    .with_looks(&map.looks);
    let patch = Patch::read(&patch.write().unwrap()).unwrap();

    let applied = apply(&world.root, &patch, &world.out.join("whole")).unwrap();
    assert_eq!((applied.written, applied.looks), (3, 0));
    assert_eq!(
        pack(&applied.copied)[&pass],
        r"nbt.display.Name=regex:(?:Royal Pass|\uc655\uc2e4 \ucd9c\uc785\uc99d)"
    );

    std::fs::remove_file(world.root.join("resources.zip")).unwrap();
    let applied = apply(&world.root, &patch, &world.out.join("bare")).unwrap();
    assert_eq!((applied.written, applied.looks), (2, 1));
    let terrain = std::fs::read(applied.copied.path.join(TERRAIN)).unwrap();
    let terrain = chunk_text(&terrain, 0);
    assert!(terrain.contains("Royal Pass") && terrain.contains("흰 종이"));
}

#[test]
fn a_line_that_only_moves_others_is_no_row() {
    let world = small(3465, "1.20.1", "", "");
    let lines = "{\"space.1\":\"\u{f801}\",\"offset.2\":\"%s\u{f802}%s\",\"key.f1\":\"\u{c30}\",\"door\":\"Door\",\"switch\":\"on/off\"}";
    put(&world, &[("assets/space/lang/en_us.json", lines)]);
    let found = scan(&world.root);
    let texts: Vec<String> = rows(&found).into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["Door", "on/off"]);
    assert_eq!(found.map.unwrap().pack_rows, 2);
}
