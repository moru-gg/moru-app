//! What the screen for a link says.

use gpui::{App, SharedString};
use moru_frame::{Far, Word, is_korean, size, words as common};

use crate::data::File;

pub const LOOKING: Word = Word("불러오는 중", "Loading");
pub const NO_NETWORK: Word = Word("인터넷에 연결되지 않았어요", "You’re offline");
pub const ASKING_AGAIN: Word = Word("다시 묻는 중", "Trying again");
pub const GONE: Word = Word(
    "이 번역을 찾을 수 없어요",
    "This translation can’t be found",
);
pub const NO_PACK: Word = Word("이 모드팩을 찾을 수 없어요", "This modpack can’t be found");
pub const LATER: Word = Word("더 새로운 모루가 필요해요", "This needs a newer moru");
pub const NEW_MORU: Word = Word("새 모루 받기", "Get the new moru");

pub const INSTALL: Word = Word("설치", "Install");
pub const INSTALL_AND_PLAY: Word = Word("설치하고 플레이", "Install and play");
pub const PLAY_AFTER: Word = Word("바로 플레이", "Play right after");
pub const PAUSE: Word = Word("멈추기", "Pause");
pub const RESUME: Word = Word("이어받기", "Resume");
pub const AGAIN_FILE: Word = Word("이 파일만 다시 받기", "Download this file again");
pub const OPEN_PACK: Word = Word("모드팩 열기", "Open modpack");
pub const STARTING: Word = Word("켜는 중…", "Launching…");
pub const WITH_APP: Word = Word("CurseForge 앱으로 받기", "Get it with the CurseForge app");
pub const GET_APP: Word = Word("CurseForge 앱 설치하기", "Install the CurseForge app");
pub const LINK: Word = Word("연결", "Link");
pub const LINK_AND_PLAY: Word = Word("연결하고 플레이", "Link and play");

pub const WHAT_INSTALLS: Word = Word("설치될 것", "What installs");
pub const NO_ROOM: Word = Word("저장 공간 부족", "Not enough space");
pub const WAITING_FOR_NETWORK: Word = Word("연결 기다리는 중", "Waiting for the network");
pub const BAD_FILE: Word = Word("파일 하나가 깨져서 받아졌어요", "A file arrived damaged");
pub const INSTALLED: Word = Word("설치됨", "Installed");
pub const FOR_THE_GAME: Word = Word("게임 창을 기다리는 중", "Waiting for the game’s window");
pub const RUNNING: Word = Word("실행 중", "Running");
pub const FOR_THE_APP: Word = Word("앱 설치 확인 중", "Waiting for the app");
pub const APP_GETS_IT: Word = Word("앱이 받는 중", "The app is getting it");

pub const WHAT_IT_NEEDS: Word = Word("모드팩 · 실행 환경", "Modpack · Environment");
pub const PACK: Word = Word("모드팩", "Modpack");
pub const GAME_AND_LOADER: Word = Word("게임과 로더", "Game and loader");
pub const DONE: Word = Word("완료", "Done");
pub const APP: Word = Word("CurseForge 앱", "CurseForge app");
pub const NO_APP: Word = Word("앱 없음", "No app");
pub const APP_HAS_IT: Word = Word("CurseForge 앱에 있음", "In the CurseForge app");

pub const TRANSLATION: Word = Word("moru.gg 번역", "Translation");
pub const BY_HAND: Word = Word("손번역", "By hand");
pub const BY_AI: Word = Word("AI", "AI");
pub const NOBODY: Word = Word("이름 없음", "Unnamed");
pub const BY_ITSELF: Word = Word("게임에 함께 넣어요", "Added for you");
/// Behind another download, or until the modpack is there.
pub const IN_LINE: Word = Word("기다리는 중", "Waiting");
pub const COMING: Word = Word("받는 중", "Downloading");
pub const IS_IN: Word = Word("게임에 넣었어요", "Added");
pub const NOT_IN: Word = Word("넣지 못했어요", "Couldn’t be added");

pub const MANGCHI: Word = Word("망치 모드", "Mangchi");
pub const PUT: Word = Word("넣음", "Added");
pub const LEFT_OUT: Word = Word("안 넣음", "Left out");
pub const CHANGE: Word = Word("바꾸기", "Change");

fn in_either(cx: &App, korean: String, english: String) -> SharedString {
    if is_korean(cx) { korean } else { english }.into()
}

pub fn file(file: File) -> Word {
    match file {
        File::ResourcePack => Word("리소스팩", "Resource pack"),
        File::Overrides => Word("덮어쓰기 파일", "Overrides"),
    }
}

/// 「모드 458개」
pub fn mods(count: u32, cx: &App) -> SharedString {
    in_either(cx, format!("모드 {count}개"), format!("{count} mods"))
}

/// 「자바 17」
pub fn java(version: u8, cx: &App) -> SharedString {
    in_either(cx, format!("자바 {version}"), format!("Java {version}"))
}

/// 「받는 중 64%」
pub fn getting(percent: u8, cx: &App) -> SharedString {
    format!("{} {percent}%", COMING.say(cx)).into()
}

/// 「멈춤 64%」
pub fn paused(percent: u8, cx: &App) -> SharedString {
    in_either(cx, format!("멈춤 {percent}%"), format!("Paused {percent}%"))
}

/// 「1,300 / 2,007MB 저장됨」
pub fn kept(far: &Far, cx: &App) -> SharedString {
    let amount = far.amount().unwrap_or_default();
    in_either(cx, format!("{amount} 저장됨"), format!("{amount} kept"))
}

/// 「2,007MB 필요」
pub fn needed(megabytes: u32, cx: &App) -> SharedString {
    let size = size(megabytes);
    in_either(cx, format!("{size} 필요"), format!("{size} needed"))
}

/// 「1,229MB 남음」
pub fn free(megabytes: u32, cx: &App) -> SharedString {
    let size = size(megabytes);
    in_either(cx, format!("{size} 남음"), format!("{size} free"))
}

/// 「쓰지 않는 파일 340MB 비우기」
pub fn free_up(megabytes: u32, cx: &App) -> SharedString {
    let size = size(megabytes);
    in_either(
        cx,
        format!("쓰지 않는 파일 {size} 비우기"),
        format!("Clear {size} of unused files"),
    )
}

/// 「작동 100%」
pub fn works(percent: u8, cx: &App) -> SharedString {
    in_either(cx, format!("작동 {percent}%"), format!("{percent}% works"))
}

/// 「(리뷰 3)」
pub fn reviews(count: u32, cx: &App) -> SharedString {
    in_either(cx, format!("(리뷰 {count})"), format!("({count} reviews)"))
}

/// 「v4.2.0용」
pub fn made_for(version: &str, cx: &App) -> SharedString {
    in_either(cx, format!("{version}용"), format!("for {version}"))
}

/// 「멈추기 (01:14)」
pub fn stop(time: &str, cx: &App) -> SharedString {
    format!("{} ({time})", common::STOP.say(cx)).into()
}
