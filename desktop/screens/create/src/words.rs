//! What this screen says.

use gpui::{App, SharedString};
use moru_frame::{Word, is_korean, words::object};

use crate::data::Trouble;

pub const TITLE: Word = Word("새 모드팩의 이름을 정해 주세요", "Name your new modpack");
pub const NAME: Word = Word("모드팩 이름", "Modpack name");
pub const VERSION: Word = Word("마인크래프트 버전", "Minecraft version");
pub const LOADER: Word = Word("모드 로더", "Mod loader");
pub const NO_MODS: Word = Word("모드 없이", "No mods");
pub const CREATE: Word = Word("만들기", "Create");

/// 「주말 모험을 내 모드팩에 추가했어요」
pub fn made(name: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{name}{} 내 모드팩에 추가했어요", object(name)),
        false => format!("Added {name} to your modpacks"),
    }
    .into()
}

pub fn trouble(trouble: Trouble) -> Word {
    match trouble {
        Trouble::Offline => Word("인터넷에 연결되지 않았어요", "You’re offline"),
        Trouble::NoRoom => Word("저장 공간이 모자라요", "Not enough disk space"),
        Trouble::Broken => Word("모드팩을 만들지 못했어요", "We couldn’t create the modpack"),
    }
}
