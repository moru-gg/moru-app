use moru_core::jar::code_text;
use moru_translate::EntryStatus;

use super::*;

fn row(file: &str, key: &str, source: &str, text: Option<&str>) -> ReviewRow {
    ReviewRow {
        id: RowId {
            file: file.into(),
            key: key.into(),
            source_digest: String::new(),
        },
        source_text: source.into(),
        translated_text: text.map(str::to_owned),
        status: EntryStatus::Passed,
        errors: Vec::new(),
        revision: 0,
        reviewed: false,
        changed: false,
        corrected: None,
    }
}

#[test]
fn the_lines_it_shows_are_whole_and_of_different_kinds() {
    const QUESTS: &str = "config/ftbquests/quests/chapters/one.snbt";
    const LANG: &str = "mods/blades-1.0.jar!/assets/blades/lang/en_us.json";
    const HOLD: &str = "Hold %s in your hand and press the right button to wake it up.";
    const BRING: &str =
        "Bring the &6ember core&r to the forge and\\nwake the blade that sleeps there.";
    const NEAR: &str = "The storm is near, so look for shelter before night.";
    let rows = [
        row(
            QUESTS,
            "a",
            HOLD,
            Some("%s을(를) 손에 들고 오른쪽 버튼을 눌러 깨우세요."),
        ),
        row(
            QUESTS,
            "b",
            BRING,
            Some("&6잔불 핵&r을 대장간으로 가져가\\n잠든 검을 깨우세요."),
        ),
        row(QUESTS, "c", NEAR, None),
        row(
            QUESTS,
            "d",
            NEAR,
            Some("폭풍이 가까우니 밤이 오기 전에 피할 곳을 찾으세요."),
        ),
        row(
            LANG,
            "item.blades.watcher",
            "Watcher Claymore",
            Some("감시자의 클레이모어"),
        ),
        row(
            LANG,
            "item.blades.watcher.desc",
            "Sees what comes.",
            Some("다가오는 것을 봐요."),
        ),
        row(LANG, "gui.blades.ok", "OK", Some("OK")),
    ];
    let shown = samples(&rows);
    let keys: Vec<_> = shown.iter().map(|line| line.key.as_str()).collect();
    assert_eq!(keys, ["b", "d", "item.blades.watcher"]);
    assert_eq!(
        (shown[0].source.as_str(), shown[0].text.as_str()),
        (
            "Bring the ember core to the forge and wake the blade that sleeps there.",
            "잔불 핵을 대장간으로 가져가 잠든 검을 깨우세요.",
        )
    );
}

#[test]
fn a_line_from_code_says_so_beside_the_names_of_its_file() {
    const LANG: &str = "mods/blades-1.0.jar!/assets/blades/lang/en_us.json";
    const REST: &str = "Put the blade down before you go to sleep.";
    let rows = [
        row(
            LANG,
            "item.blades.watcher",
            "Watcher Claymore",
            Some("감시자의 클레이모어"),
        ),
        row(
            LANG,
            &code_text::key("blades", REST),
            REST,
            Some("자기 전에 검을 내려놓으세요."),
        ),
    ];
    let shown = samples(&rows);
    let kinds: Vec<_> = shown
        .iter()
        .map(|line| (line.key.as_str(), line.kind))
        .collect();
    assert_eq!(kinds.len(), 2);
    assert!(kinds.contains(&("item.blades.watcher", TextKind::Language)));
    assert!(kinds.contains(&(rows[1].id.key.as_str(), TextKind::Code)));
}
