//! What the panel says.

use gpui::{App, SharedString};
use moru_ui::grouped;

use crate::{Word, is_korean};

pub const MEMORY: Word = Word("게임에 쓸 램", "Game memory");
/// What a screen reader calls the number.
pub const NUMBER: Word = Word("직접 입력", "Custom");
pub const BY_ITSELF: Word = Word("자동", "Auto");
pub const BY_HAND: Word = Word("직접", "Manual");
pub const BY_MODS: Word = Word(
    "모드 수에 맞춰 게임을 켤 때마다 정해요",
    "Memory is set at launch based on the number of mods",
);
pub const FOR_ALL: Word = Word(
    "따로 바꾸지 않은 모드팩에 쓰는 설정이에요",
    "Defaults for modpacks without their own settings",
);
pub const SWITCHES: Word = Word(
    "눈금이나 숫자를 바꾸면 직접 정한 값으로 저장해요",
    "Changing the scale or number saves a manual setting",
);
pub const WHY: Word = Word(
    "모드가 많은 게임이 도중에 멈추면 램을 늘려 보세요",
    "If a large modpack freezes, try giving the game more memory",
);
pub const MUCH: Word = Word(
    "다른 프로그램이 느려질 수 있어요",
    "Other apps may slow down",
);

/// `ko` or `en`, whichever is spoken.
fn either(ko: String, en: String, cx: &App) -> SharedString {
    if is_korean(cx) { ko } else { en }.into()
}

pub fn from_to(least: u32, most: u32, cx: &App) -> SharedString {
    either(
        format!("모드 수에 맞춰 {least}~{most}GB"),
        format!("{least}–{most}GB based on mod count"),
        cx,
    )
}

pub fn of_mods(mods: usize, gigabytes: u32, cx: &App) -> SharedString {
    let mods = grouped(mods as u64);
    either(
        format!("모드 {mods}개에 맞춰 자동으로 {gigabytes}GB를 써요"),
        format!("Auto uses {gigabytes}GB for {mods} mods"),
        cx,
    )
}

pub fn advice(mods: usize, gigabytes: u32, cx: &App) -> SharedString {
    let mods = grouped(mods as u64);
    either(
        format!("모드 {mods}개에는 {gigabytes}GB를 추천해요"),
        format!("We recommend {gigabytes}GB for {mods} mods"),
        cx,
    )
}

pub fn enough(gigabytes: u32, cx: &App) -> SharedString {
    either(
        format!("{gigabytes}GB까지 넉넉해요"),
        format!("Up to {gigabytes}GB leaves room for other apps"),
        cx,
    )
}

pub fn whole(gigabytes: u32, cx: &App) -> SharedString {
    either(
        format!("이 컴퓨터 {gigabytes}GB"),
        format!("This computer: {gigabytes}GB"),
        cx,
    )
}

/// What a screen reader says of a mark on the bar.
pub fn mark(gigabytes: u32, cx: &App) -> SharedString {
    either(
        format!("{gigabytes}GB로 바꾸기"),
        format!("Use {gigabytes}GB"),
        cx,
    )
}

pub fn kept(pack: Option<&SharedString>, gigabytes: u32, cx: &App) -> SharedString {
    match pack {
        Some(pack) => either(
            format!("{pack}에 쓸 램을 {gigabytes}GB로 저장했어요"),
            format!("Saved {gigabytes}GB for {pack}."),
            cx,
        ),
        None => either(
            format!("게임에 쓸 램을 {gigabytes}GB로 저장했어요"),
            format!("Saved {gigabytes}GB for the game."),
            cx,
        ),
    }
}

pub fn bounds(whole: u32, cx: &App) -> SharedString {
    either(
        format!("1GB부터 {whole}GB까지 정수로 입력해 주세요"),
        format!("Enter a whole number from 1GB to {whole}GB"),
        cx,
    )
}
