//! What it says about what can be set.

use gpui::{App, SharedString};
use moru_frame::{Word, words::toward};

use super::either;
use crate::data::{Behind, Languages, Leaves};

pub const LOADER: Word = Word("모드 로더", "Mod loader");
pub const LOADER_FOR: Word = Word(
    "모드가 지원하는 로더와 버전을 골라 주세요",
    "Choose a loader and version supported by your mods",
);
pub const LOADER_VERSION: Word = Word("모드 로더 버전", "Loader version");
pub const NO_LOADER: Word = Word("없음", "None");
pub const LOST_WITH_LOADER: Word = Word(
    "이 월드를 열면 켜지지 않는 모드의 블록과 아이템이 사라져요",
    "Opening a listed world will remove blocks and items from mods that don’t load",
);
pub const SWITCH: Word = Word("바꾸기", "Switch");
pub const BACK_UP_AND_SWITCH: Word = Word("백업하고 바꾸기", "Back up and switch");

/// 「모드 로더를 Fabric에서 Forge로 바꿀까요?」
pub fn other_loader(from: &str, to: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("모드 로더를 {from}에서 {to}{} 바꿀까요?", toward(to)),
        || format!("Switch the mod loader from {from} to {to}?"),
    )
}

/// 「지금 쓰는 모드는 대부분 Forge에서 켜지지 않아요」
pub fn leaves(leaves: Leaves, to: &str, cx: &App) -> SharedString {
    let count = leaves.mods;
    match count * 2 > leaves.of {
        true => either(
            cx,
            || format!("지금 쓰는 모드는 대부분 {to}에서 켜지지 않아요"),
            || format!("Most of your current mods won’t load on {to}"),
        ),
        false => either(
            cx,
            || format!("지금 쓰는 모드 {count}개가 {to}에서 켜지지 않아요"),
            || format!("{count} of your current mods won’t load on {to}"),
        ),
    }
}

pub fn recommended(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} (추천)"),
        || format!("{version} (recommended)"),
    )
}

pub const GROUP: Word = Word("묶음", "Group");
pub const GROUP_FOR: Word = Word(
    "내 모드팩에서 함께 볼 묶음을 골라요",
    "Choose which group to show this modpack in",
);
pub const NO_GROUP: Word = Word("묶음에 넣지 않기", "No group");
pub const NEW_GROUP: Word = Word("새 묶음 만들기", "Create a group");

pub const ACCOUNT: Word = Word("이 모드팩을 켤 계정", "Account for this modpack");
pub const ACCOUNT_FOR: Word = Word(
    "마인크래프트를 켤 때 쓸 계정을 골라요",
    "Choose how to sign in to Minecraft",
);

pub const SHORTCUT: Word = Word("바탕화면에 바로가기 만들기", "Create desktop shortcut");
pub const SHORTCUT_FOR: Word = Word(
    "바탕화면에서 이 모드팩을 바로 켤 수 있어요",
    "Launch this modpack from your desktop",
);
pub const MAKE: Word = Word("만들기", "Create");

pub const PICTURE: Word = Word("배경 그림", "Background");
pub const PICTURE_FOR: Word = Word(
    "고른 그림이 모드팩 맨 위에 보여요",
    "The picture at the top of this modpack",
);
pub const OWN_FILE: Word = Word("파일 고르기", "Choose file");
pub const MINE: Word = Word("내 그림", "My picture");

pub fn behind(what: &Behind) -> Word {
    match what {
        Behind::Auto => Word("처음 그림", "Original"),
        Behind::Menu => Word("메뉴 화면", "Menu screen"),
        Behind::Screenshot => Word("최근 스크린샷", "Latest screenshot"),
        Behind::Own(_) => MINE,
    }
}

pub const MANGCHI: Word = Word("망치 모드", "Mangchi mod");
pub const MANGCHI_NEXT: Word = Word(
    "다음에 켤 때부터 망치 모드를 써요",
    "Mangchi will be used the next time you launch",
);
pub const MANGCHI_GONE: Word = Word("망치 모드를 넣지 않아요", "Mangchi won’t be added");

/// 「번역 파일로는 바꿀 수 없는 글도 게임 안에서 한국어로 보여 줘요」
pub fn mangchi_for(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("번역 파일로는 바꿀 수 없는 글도 게임 안에서 {to}로 보여 줘요"),
        || format!("Shows text in {to} even when a translation file can’t change it"),
    )
}

pub const ON: Word = Word("켜짐", "On");
pub const OFF: Word = Word("꺼짐", "Off");

pub const FOR_EXPERTS: Word = Word("전문가용", "Advanced");
pub const FOR_EXPERTS_IS: Word = Word(
    "자바, JVM 인자, 실행 명령과 환경 변수를 바꿔요",
    "Change Java, JVM arguments, launch commands and environment variables",
);
pub const JAVA: Word = Word("자바", "Java");
pub const JAVA_FOR: Word = Word(
    "모루가 게임 버전에 맞는 자바를 골라 둬요",
    "moru picks the right one for the game’s version",
);

/// 「기본값대로 (Java 21)」
pub fn as_usual(java: &str, cx: &App) -> SharedString {
    let usual = moru_frame::words::AS_USUAL.say(cx);
    format!("{usual} ({java})").into()
}

pub const REMOVE_PACK: Word = Word("모드팩 지우기", "Delete modpack");
