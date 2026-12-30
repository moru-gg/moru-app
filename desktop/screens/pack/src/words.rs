//! What a pack's page says, but for the list of its mods.

mod game;
mod settings;
mod translation;

use gpui::{App, SharedString};
use moru_frame::{Word, is_korean};

pub use self::{game::*, settings::*, translation::*};
use crate::data::{Languages, Played};

/// One of two, by the language that is on.
fn either(
    cx: &App,
    korean: impl FnOnce() -> String,
    english: impl FnOnce() -> String,
) -> SharedString {
    if is_korean(cx) { korean() } else { english() }.into()
}

pub const GAME_FOLDER: Word = Word("게임 폴더 열기", "Open the game folder");
pub const MORE: Word = Word("더 보기", "More");
pub const BACK: Word = Word("뒤로", "Back");
pub const CHECK: Word = Word("AI 화면 검수", "AI screen check");
pub const TRANSLATION: Word = Word("번역", "Translate");
pub const WORLDS: Word = Word("월드와 서버", "Worlds and servers");
pub const SCREENSHOTS: Word = Word("스크린샷", "Screenshots");
pub const SETTINGS: Word = Word("설정", "Settings");
pub const OTHER_VERSIONS: Word = Word("버전", "Versions");
pub const READS_IT: Word = Word(
    "모드와 번역할 글을 읽고 있어요",
    "Reading mods and translatable text",
);
pub const SEE_PACKS: Word = Word("내 모드팩 보기", "View my modpacks");

/// 「한국어 98%」
pub fn translated(percent: u8, languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("{to} {percent}%"),
        || format!("{percent}% {to}"),
    )
}

pub fn ago(played: Played, cx: &App) -> SharedString {
    match played {
        Played::Now => Word("실행 중", "Running").say(cx),
        Played::Ago(minutes) => moru_frame::ago(minutes, cx),
    }
}

pub const UNREAD: Word = Word("폴더를 읽지 못했어요", "We couldn’t read the folder");
