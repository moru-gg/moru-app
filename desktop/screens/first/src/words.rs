//! What the first questions say.

use gpui::{App, SharedString};
use moru_frame::{Both, Word};
use moru_ui::grouped;

pub const TITLE: Word = Word("무엇을 하러 오셨나요?", "What would you like to do?");
pub const PLAY: Word = Word("게임하기", "Play");
const PLAY_IN: Word = Word("모드팩을 {to}로 플레이해요", "Play modpacks in {to}");
const PLAY_ANY: Word = Word("모드팩을 플레이해요", "Play modpacks");
const FOUND: Word = Word(
    "이 컴퓨터에서 모드팩 {n}개를 찾았어요",
    "Found {n} modpacks on this computer",
);
/// Korean counts one like any other number.
const FOUND_ONE: Word = Word(FOUND.0, "Found 1 modpack on this computer");
pub const TRANSLATE: Word = Word("번역하기", "Translate");
const TRANSLATE_INTO: Word = Word(
    "모드팩과 맵을 {to}로 번역해요",
    "Translate modpacks and maps into {to}",
);
const TRANSLATE_ANY: Word = Word("모드팩과 맵을 번역해요", "Translate modpacks and maps");
pub const BEFORE: Word = Word(
    "이전 버전에서 번역한 기록이 있어요",
    "You translated with an earlier version of moru",
);
pub const LATER: Word = Word("나중에 할게요", "Maybe later");

/// The same words of the game before they are translated and after.
pub const EXAMPLE: [[&str; 3]; 2] = [
    ["Aether Ward", "Charge the Aether Ward", "+12 Magic Shield"],
    [
        "에테르 수호막",
        "에테르 수호막을 충전하세요",
        "+12 마법 보호막",
    ],
];

pub const LOOKING: Word = Word(
    "이 컴퓨터에서 모드팩을 찾고 있어요",
    "Looking for modpacks on this computer",
);
pub const WHICH: Word = Word(
    "어떤 모드팩을 켤까요?",
    "Which modpack would you like to play?",
);
pub const STAY: Word = Word(
    "찾은 모드팩은 모두 원래 폴더에서 써요",
    "All the modpacks we found stay in their original folders",
);
/// As long as nobody has signed in to play, and the official launcher is there for that.
pub const STAY_OFFICIAL: Word = Word(
    "찾은 모드팩은 모두 원래 폴더에서 써요. 플레이를 누르면 공식 런처가 열려요.",
    "All the modpacks we found stay in their original folders. Play opens the official launcher.",
);
/// Whose the packs are that no other launcher has.
pub const OURS: Word = Word("모루", "moru");
const LEAF: Word = Word("{total}개 중 {first}~{to}번째", "{first}–{to} of {total}");
pub const PREVIOUS: Word = Word("이전", "Previous");
pub const NEXT: Word = Word("다음", "Next");
const READ: Word = Word("{to} {n}%", "{n}% {to}");
pub const OFFERED: Word = Word(
    "다른 사람이 올린 무료 번역이 있어요",
    "Another player uploaded a free translation",
);
pub const PICK_FOLDER: Word = Word("모드팩 폴더 고르기", "Choose a modpack folder");
const SEE_ALL: Word = Word(
    "내 모드팩에서 {n}개 모두 보기",
    "See all {n} in My modpacks",
);
const SEE_ONE: Word = Word("내 모드팩에서 보기", "See it in My modpacks");

pub const NONE: Word = Word(
    "이 컴퓨터에서 모드팩을 찾지 못했어요",
    "No modpacks found on this computer",
);
const POPULAR_IN: Word = Word(
    "{to}로 할 수 있는 인기 모드팩",
    "Popular modpacks with {to} translations",
);
pub const POPULAR: Word = Word("인기 모드팩", "Popular modpacks");
pub const SHARED: Word = Word(
    "다른 사람이 moru.gg에 올린 무료 번역",
    "Free translation uploaded to moru.gg",
);
pub const GET: Word = Word("받기", "Download");

/// `words` with a language in them. 「로」 goes behind every one the game has.
fn of(words: Word, language: &Both, cx: &App) -> SharedString {
    words.say(cx).replace("{to}", &language.say(cx)).into()
}

pub fn play(language: Option<&Both>, cx: &App) -> SharedString {
    language.map_or_else(|| PLAY_ANY.say(cx), |to| of(PLAY_IN, to, cx))
}

pub fn translate(language: Option<&Both>, cx: &App) -> SharedString {
    let into = |to: &Both| of(TRANSLATE_INTO, to, cx);
    language.map_or_else(|| TRANSLATE_ANY.say(cx), into)
}

pub fn popular_in(language: &Both, cx: &App) -> SharedString {
    of(POPULAR_IN, language, cx)
}

/// How many of something there are; `one` is for a single one.
fn counted(words: Word, one: Word, count: usize, cx: &App) -> SharedString {
    let words = if count == 1 { one } else { words };
    let count = grouped(count as u64);
    words.say(cx).replace("{n}", &count).into()
}

pub fn found(count: usize, cx: &App) -> SharedString {
    counted(FOUND, FOUND_ONE, count, cx)
}

pub fn see_all(count: usize, cx: &App) -> SharedString {
    counted(SEE_ALL, SEE_ONE, count, cx)
}

/// 「27개 중 1~5번째」
pub fn leaf(first: usize, to: usize, total: usize, cx: &App) -> SharedString {
    let words = LEAF.say(cx).replace("{total}", &grouped(total as u64));
    let words = words.replace("{first}", &grouped(first as u64));
    words.replace("{to}", &grouped(to as u64)).into()
}

/// 「한국어 44%」
pub fn read(language: &Both, percent: u8, cx: &App) -> SharedString {
    of(READ, language, cx)
        .replace("{n}", &percent.to_string())
        .into()
}
