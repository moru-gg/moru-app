//! What there is to say about the settings of the whole program.

use std::io::ErrorKind;

use gpui::{App, SharedString};
use moru_frame::{
    Both, Word, is_korean,
    words::{object, toward},
};
use moru_launcher::Error;

use crate::Waits;

/// Why the folder with the packs can't go anywhere now.
pub fn moves_after(waits: Waits, cx: &App) -> SharedString {
    match waits {
        Waits::Game => Word(
            "게임을 끄면 폴더를 옮길 수 있어요",
            "Close the game to move the folder",
        ),
        Waits::Work => Word(
            "받기가 끝나면 폴더를 옮길 수 있어요",
            "The folder can move once the downloads are through",
        ),
        Waits::Translating => Word(
            "번역이 끝나면 폴더를 옮길 수 있어요",
            "The folder can move once the translation is through",
        ),
        Waits::WorkAndTranslating => Word(
            "받기와 번역이 끝나면 폴더를 옮길 수 있어요",
            "The folder can move once the downloads and the translation are through",
        ),
        Waits::All => Word(
            "게임을 끄고 작업이 끝나면 폴더를 옮길 수 있어요",
            "Close the game and let your jobs finish to move the folder",
        ),
    }
    .say(cx)
}

/// 「D:\Games\moru로 모드팩과 월드를 옮겼어요」
pub fn has_moved(folder: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{folder}{} 모드팩과 월드를 옮겼어요", toward(folder)),
        false => format!("Moved modpacks and worlds to {folder}"),
    }
    .into()
}

/// 「COBBLEVERSE를 되돌렸어요」
pub fn is_back(name: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{name}{} 되돌렸어요", object(name)),
        false => format!("Restored {name}"),
    }
    .into()
}

pub const EXPIRED: Word = Word(
    "보관 기간이 지나서 되돌릴 수 없어요",
    "The restore period has ended",
);
pub const EMPTIED: Word = Word(
    "최근 지운 항목을 모두 지웠어요",
    "Permanently deleted all items",
);

pub fn found_javas(count: usize, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("자바 {count}개를 찾았어요"),
        false if count == 1 => "Found 1 Java installation".to_owned(),
        false => format!("Found {count} Java installations"),
    }
    .into()
}

/// 「12.3GB」
fn gigabytes(bytes: u64) -> String {
    format!("{:.1}GB", bytes as f64 / (1u64 << 30) as f64)
}

/// Why it is still where it was.
pub fn not_moved(error: &Error) -> Both {
    let both = |ko: String, en: String| Both {
        ko: ko.into(),
        en: en.into(),
    };
    match error {
        Error::DiskFull {
            need: Some(need),
            free,
            ..
        } => both(
            format!(
                "그 디스크에는 {}만 남았어요. {}가 들어갈 곳을 골라 주세요.",
                gigabytes(*free),
                gigabytes(*need)
            ),
            format!(
                "That disk has {} left. Pick a place for {}.",
                gigabytes(*free),
                gigabytes(*need)
            ),
        ),
        Error::DiskFull { .. } => Word(
            "그 디스크에는 자리가 모자라요",
            "That disk doesn’t have enough room",
        )
        .into(),
        Error::Open { program } => both(
            format!("{program}를 닫으면 옮길 수 있어요"),
            format!("Close {program} to move the folder"),
        ),
        Error::Running { .. } => Word(
            "게임을 끄면 폴더를 옮길 수 있어요",
            "Close the game to move the folder",
        )
        .into(),
        Error::Coming => Word(
            "하던 일이 끝나면 폴더를 옮길 수 있어요",
            "The folder can move once moru is done with its work",
        )
        .into(),
        Error::File { error, .. } => match error.kind() {
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Word(
                "거기에는 쓸 수 없어요. 다른 폴더를 골라 주세요.",
                "moru can’t write there. Pick another folder.",
            ),
            ErrorKind::DirectoryNotEmpty => Word(
                "거기에 다른 파일이 있어요. 빈 폴더를 골라 주세요.",
                "There are other files in it. Pick an empty folder.",
            ),
            ErrorKind::InvalidInput => Word(
                "지금 폴더의 안쪽으로는 옮길 수 없어요",
                "The folder can’t move into itself",
            ),
            _ => Word(
                "다른 프로그램이 파일을 쓰고 있어요. 닫고 다시 옮겨 주세요.",
                "Another program uses a file in it. Close that and try again.",
            ),
        }
        .into(),
        error => both(
            format!("옮기지 못했어요: {error}"),
            format!("It couldn't be moved: {error}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_said_with_its_numbers() {
        let full = Error::DiskFull {
            folder: "/mnt/small".into(),
            need: Some(13_207_024_436),
            free: 4_402_341_478,
        };
        let words = not_moved(&full);
        assert_eq!(
            words.ko,
            "그 디스크에는 4.1GB만 남았어요. 12.3GB가 들어갈 곳을 골라 주세요."
        );
    }
}
