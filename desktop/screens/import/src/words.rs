//! What this screen says.

use gpui::{App, SharedString};
use moru_frame::{Both, Word};

use crate::data::{Pack, Refusal, Way};

pub const TITLE: Word = Word("모드팩 가져오기", "Import modpacks");

pub const DROP: Word = Word(
    "모드팩 폴더나 .mrpack, ZIP 파일을 놓으세요",
    "Drop a modpack folder, .mrpack or ZIP file",
);
pub const PICK_FOLDER: Word = Word("모드팩 폴더 고르기", "Choose a modpack folder");
pub const PICK_FILES: Word = Word("파일 고르기", "Choose files");

pub const OUTCOME: Word = Word("가져올 내용", "Import summary");
pub const CHOSEN: Word = Word("고른 모드팩", "Selected modpacks");
pub const WAY: Word = Word("가져오는 방법", "Import method");

pub fn way(way: Way) -> Word {
    match way {
        Way::InPlace => Word("원래 자리에서 쓰기", "Use in place"),
        Way::Copy => Word("모루 폴더로 복사하기", "Copy to the moru folder"),
    }
}

pub fn about_way(way: Way) -> Word {
    match way {
        Way::InPlace => Word(
            "모루에서 바꾸면 원래 모드팩도 바뀌어요",
            "Edits here change the original modpack too",
        ),
        Way::Copy => Word(
            "다른 런처의 원본은 그대로 있어요",
            "Leave the copy in the other launcher untouched",
        ),
    }
}

/// 「1.21.1 / Fabric」
pub fn about(pack: &Pack) -> SharedString {
    match pack.loader.is_empty() {
        true => pack.minecraft.clone(),
        false => format!("{} / {}", pack.minecraft, pack.loader).into(),
    }
}

/// 「3개 가져오기」
pub fn import(count: usize, cx: &App) -> SharedString {
    let both = Both {
        ko: format!("{count}개 가져오기").into(),
        en: format!("Import {count}").into(),
    };
    both.say(cx)
}

pub fn refusal(why: Refusal) -> Word {
    match why {
        Refusal::CurseForgeArchive => Word(
            "CurseForge ZIP은 바로 열 수 없어요. CurseForge 앱에서 받은 모드팩 폴더를 골라 주세요.",
            "Can’t open CurseForge ZIPs directly. Choose the modpack folder from the CurseForge app.",
        ),
        Refusal::NotAPack => Word("모드팩을 찾지 못했어요", "We couldn’t find a modpack here"),
        Refusal::Broken => Word(
            "모드팩을 가져오지 못했어요",
            "We couldn’t import the modpack",
        ),
    }
}
