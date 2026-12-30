//! What this screen says.

use gpui::{App, SharedString};
use moru_frame::{Both, Word};

use crate::data::{Format, Trouble};

pub const TITLE: Word = Word("모드팩 내보내기", "Export modpack");

pub const WITH_TRANSLATION: Word = Word("번역도 함께 넣기", "Include translation");
pub const FOLDERS: Word = Word("함께 넣을 폴더", "Folders to include");
pub const HAS_WORLDS: Word = Word(
    "월드에는 플레이 기록도 들어 있어요",
    "Worlds include your game progress",
);
pub const LOOSE: Word = Word("받을 주소가 없는 파일", "Files without download links");
pub const ONLY_OWN: Word = Word(
    "직접 만든 파일만 골라 주세요",
    "Only select files you created",
);
pub const LOOKING: Word = Word(
    "파일을 받을 주소를 찾고 있어요",
    "Looking for download links",
);

pub const OUTCOME: Word = Word("내보낼 파일", "Output file");
pub const ON: Word = Word("켜짐", "On");
pub const OFF: Word = Word("꺼짐", "Off");
pub const EXPORT: Word = Word("내보내기", "Export");
pub const OTHER_PLACE: Word = Word("다른 폴더 고르기", "Choose another folder");

pub fn format(format: Format) -> &'static str {
    match format {
        Format::Modrinth => "Modrinth (.mrpack)",
        Format::Prism => "Prism / MultiMC (.zip)",
    }
}

pub fn about_format(format: Format) -> Word {
    match format {
        Format::Modrinth => Word(
            "받는 사람이 파일을 열면 모드를 받아요",
            "Mods download when the recipient opens this file",
        ),
        Format::Prism => Word(
            "모드 파일까지 ZIP에 넣어요",
            "Include the mod files in the ZIP",
        ),
    }
}

/// What the file's name ends in.
pub fn ending(format: Format) -> &'static str {
    match format {
        Format::Modrinth => "mrpack",
        Format::Prism => "zip",
    }
}

/// Most folders are known by the name they have on the disk.
pub fn folder(id: &SharedString, cx: &App) -> SharedString {
    let word = match id.as_ref() {
        "resourcepacks" => Word("리소스팩", "Resource packs"),
        "shaderpacks" => Word("셰이더", "Shaders"),
        "saves" => Word("월드", "Worlds"),
        _ => return id.clone(),
    };
    word.say(cx)
}

/// 「2,410KB」
pub fn size(kilobytes: u64, cx: &App) -> SharedString {
    let count = moru_ui::grouped(kilobytes);
    let both = Both {
        ko: format!("{count}KB").into(),
        en: format!("{count} KB").into(),
    };
    both.say(cx)
}

/// 「내보내는 중 72%」
pub fn exporting(percent: u8, cx: &App) -> SharedString {
    let both = Both {
        ko: format!("내보내는 중 {percent}%").into(),
        en: format!("Exporting {percent}%").into(),
    };
    both.say(cx)
}

pub fn trouble(trouble: Trouble) -> Word {
    match trouble {
        Trouble::Forbidden => Word(
            "이 폴더에는 파일을 저장할 수 없어요",
            "We can’t save files in this folder",
        ),
        Trouble::NoRoom => Word("저장 공간이 모자라요", "There isn’t enough disk space"),
        Trouble::Broken => Word(
            "모드팩 안의 파일 하나를 읽지 못했어요",
            "We couldn’t read a file in the modpack",
        ),
    }
}
