use super::{MODERN_FUNCTION, accepts, extract, round_trip, work_only_with_text};

const PATH: &str = "datapacks/trail/data/trail/dialog/guide.json";

#[test]
fn a_dialog_is_read_from_its_title_to_its_last_button() {
    let source = r#"{
  "type": "minecraft:multi_action",
  "title": {"text": "Trail Guide", "color": "gold"},
  "external_title": "Get Help",
  "body": [
    {"type": "minecraft:plain_message", "contents": ["Pick a ", {"text": "path", "bold": true}]},
    {"type": "minecraft:item", "item": {"id": "minecraft:paper", "components": {"minecraft:item_name": "Old Map"}}, "description": {"contents": "Take this"}},
    {"type": "item", "item": {"id": "stick"}, "description": "And this"}
  ],
  "inputs": [
    {"type": "minecraft:text", "key": "name", "label": "Your name", "initial": "Ada"},
    {"type": "single_option", "key": "way", "label": {"translate": "trail.way"}, "options": ["north", {"id": "south", "display": "To the south"}]}
  ],
  "actions": [
    {"label": "Go", "tooltip": "You can't come back", "action": {"type": "minecraft:dynamic/run_command", "template": "say $(name)"}},
    {"label": "Rules", "action": {"type": "show_dialog", "dialog": {"type": "notice", "title": "Rules", "body": {"type": "plain_message", "contents": "Be kind."}, "action": {"label": "Fine"}}}},
    {"label": "Forum", "action": {"type": "open_url", "url": "https://example.com"}}
  ],
  "exit_action": {"label": "Close "}
}"#;
    let pairs = [
        ("Trail Guide", "길 안내"),
        ("Get Help", "도움 받기"),
        ("Pick a ", "골라요: "),
        ("path", "길"),
        ("Old Map", "낡은 지도"),
        ("Take this", "이걸 가져가요"),
        ("And this", "이것도요"),
        ("Your name", "이름"),
        ("To the south", "남쪽으로"),
        ("Go", "가기"),
        ("You can't come back", "돌아올 수 없어요"),
        ("Rules", "규칙"),
        ("Rules", "규칙"),
        ("Be kind.", "친절하게 대해요."),
        ("Fine", "좋아요"),
        ("Forum", "게시판"),
        ("Close ", "닫기 "),
    ];
    let mut expected = String::new();
    let mut rest = source;
    for (text, translated) in pairs {
        let at = rest.find(&format!("\"{text}\"")).unwrap() + 1;
        expected.push_str(&rest[..at]);
        expected.push_str(translated);
        rest = &rest[at + text.len()..];
    }
    expected.push_str(rest);
    round_trip(PATH, source, &expected, &pairs);
    let entries = extract(PATH, source.as_bytes()).unwrap();
    assert_eq!(
        entries.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "title.0001",
            "external_title.0001",
            "body.0.contents.0001",
            "body.0.contents.0002",
            "body.1.item.components.item_name.0001",
            "body.1.description.0001",
            "body.2.description.0001",
            "inputs.0.label.0001",
            "inputs.1.options.1.display.0001",
            "actions.0.label.0001",
            "actions.0.tooltip.0001",
            "actions.1.label.0001",
            "actions.1.dialog.title.0001",
            "actions.1.dialog.body.0.contents.0001",
            "actions.1.dialog.action.label.0001",
            "actions.2.label.0001",
            "exit_action.label.0001",
        ]
    );
}

#[test]
fn a_list_of_dialogs_has_those_written_in_it() {
    let source = r#"{"type": "dialog_list", "title": "Help", "dialogs": ["trail:guide", {"type": "notice", "title": "News", "external_title": "What is new"}]}"#;
    let entries = extract(PATH, source.as_bytes()).unwrap();
    assert_eq!(
        entries.values().map(String::as_str).collect::<Vec<_>>(),
        ["Help", "News", "What is new"]
    );
    let source = r##"{"type": "dialog_list", "title": {"translate": "menu.quick_actions"}, "dialogs": "#trail:all"}"##;
    assert!(extract(PATH, source.as_bytes()).unwrap().is_empty());
}

#[test]
fn a_function_can_have_a_dialog_in_its_line() {
    let source = r#"dialog show @s trail:guide
execute as @a run dialog show @s {type:"notice",title:"Welcome",body:{type:"plain_message",contents:'Pick a side'},action:{label:{text:"Red"},action:{type:"run_command",command:"team join red"}}}
dialog clear @s
"#;
    let expected = source
        .replace("Welcome", "어서 와요")
        .replace("Pick a side", "편을 골라요")
        .replace("Red", "빨강");
    let pairs = [
        ("Welcome", "어서 와요"),
        ("Pick a side", "편을 골라요"),
        ("Red", "빨강"),
    ];
    round_trip(MODERN_FUNCTION, source, &expected, &pairs);
    let entries = extract(MODERN_FUNCTION, source.as_bytes()).unwrap();
    assert_eq!(
        entries.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "line.2.dialog.title.0001",
            "line.2.dialog.body.0.contents.0001",
            "line.2.dialog.action.label.0001",
        ]
    );
}

#[test]
fn only_the_games_own_dialogs_are_read() {
    assert!(accepts(PATH) && work_only_with_text(PATH));
    assert!(!accepts("data/minecraft/tags/dialog/quick_actions.json"));
    assert!(!accepts("data/trail/dialogs/guide.json"));
    // A mod may keep what its people say in a folder of that name.
    let source = r#"{"title": "Miller", "body": [{"contents": "Hello"}]}"#;
    assert!(extract(PATH, source.as_bytes()).unwrap().is_empty());
}
