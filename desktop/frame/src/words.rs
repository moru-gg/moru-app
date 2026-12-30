//! What the program says, in the language it is set to. Words that several screens use are here, a screen's own are in
//! its `words.rs`.

use gpui::{App, Global, SharedString, Subscription};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Korean,
    English,
}

struct Speaking(Language);

impl Global for Speaking {}

pub fn init(language: Language, cx: &mut App) {
    cx.set_global(Speaking(language));
}

pub fn language(cx: &App) -> Language {
    cx.global::<Speaking>().0
}

/// Calls `then` whenever another one is chosen, for words that are kept somewhere.
pub fn follow(cx: &mut App, then: impl FnMut(&mut App) + 'static) -> Subscription {
    cx.observe_global::<Speaking>(then)
}

pub fn is_korean(cx: &App) -> bool {
    language(cx) == Language::Korean
}

/// A word in Korean and English.
#[derive(Clone, Copy, Debug)]
pub struct Word(pub &'static str, pub &'static str);

impl Word {
    pub fn say(&self, cx: &App) -> SharedString {
        SharedString::new_static(match language(cx) {
            Language::Korean => self.0,
            Language::English => self.1,
        })
    }
}

/// Something in the data that is said in both languages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Both {
    pub ko: SharedString,
    pub en: SharedString,
}

impl From<Word> for Both {
    fn from(Word(ko, en): Word) -> Self {
        Self {
            ko: ko.into(),
            en: en.into(),
        }
    }
}

impl Both {
    pub fn say(&self, cx: &App) -> SharedString {
        match language(cx) {
            Language::Korean => self.ko.clone(),
            Language::English => self.en.clone(),
        }
    }
}

pub const PACKS: Word = Word("내 모드팩", "My modpacks");
pub const BROWSE: Word = Word("둘러보기", "Browse");
pub const JOBS: Word = Word("작업", "Jobs");
pub const REVIEW: Word = Word("검수", "Review");
pub const TERMS: Word = Word("용어집", "Glossary");
pub const CHECK: Word = Word("화면 검수", "Screen check");
pub const DOWNLOADS: Word = Word("받는 중", "Downloads");
pub const OFFLINE: Word = Word("오프라인", "Offline");
pub const NO_NETWORK: Word = Word("인터넷 없음", "Offline");
pub const RENEWING: Word = Word("업데이트 중", "Updating");

/// 「3.0.1로 업데이트」
pub fn update_to(version: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{version}{} 업데이트", toward(version)),
        false => format!("Update to {version}"),
    }
    .into()
}

/// 「모루를 3.0.1로 업데이트하고 다시 켜요」
pub fn update_and_restart(version: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("모루를 {version}{} 업데이트하고 다시 켜요", toward(version)),
        false => format!("Update moru to {version} and restart"),
    }
    .into()
}

/// What the last syllable of a name ends with when it is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    Vowel,
    Rieul,
    Consonant,
}

/// Names in Latin letters are said as they mostly are in Korean: 팩 for `pack`, 스톤 for `stone`, 버스 for `verse`.
fn ending(name: &str) -> Ending {
    let mut letters = name.chars().rev().filter(|letter| letter.is_alphanumeric());
    let Some(last) = letters.next() else {
        return Ending::Vowel;
    };
    let mut before = || letters.next().map(|letter| letter.to_ascii_lowercase());
    let (before, earlier) = (before(), before());
    let is_short = |of: Option<char>| of.is_some_and(|letter| "aeiouck".contains(letter));
    let is_vowel = |of: Option<char>| of.is_some_and(|letter| "aeiou".contains(letter));
    match last.to_ascii_lowercase() {
        '가'..='힣' => match (last as u32 - '가' as u32) % 28 {
            0 => Ending::Vowel,
            8 => Ending::Rieul,
            _ => Ending::Consonant,
        },
        '1' | '7' | '8' | 'l' => Ending::Rieul,
        '0' | '3' | '6' | 'm' | 'n' => Ending::Consonant,
        'e' if before == Some('l') => Ending::Rieul,
        'e' if matches!(before, Some('m' | 'n')) => Ending::Consonant,
        'g' if before == Some('n') => Ending::Consonant,
        // 시크 for `seek` and 비트 for `beat`, but 북 for `book`.
        'k' | 't' if is_vowel(before) && is_vowel(earlier) && before != Some('o') => Ending::Vowel,
        'k' | 'p' | 't' | 'b' | 'c' | 'q' if is_short(before) => Ending::Consonant,
        _ => Ending::Vowel,
    }
}

/// 「이」 or 「가」, whichever goes behind this.
pub fn subject(name: &str) -> &'static str {
    match ending(name) {
        Ending::Vowel => "가",
        Ending::Rieul | Ending::Consonant => "이",
    }
}

/// 「을」 or 「를」, whichever goes behind this.
pub fn object(name: &str) -> &'static str {
    match ending(name) {
        Ending::Vowel => "를",
        Ending::Rieul | Ending::Consonant => "을",
    }
}

/// The same of 「로」 and 「으로」.
pub fn toward(name: &str) -> &'static str {
    match ending(name) {
        Ending::Vowel | Ending::Rieul => "로",
        Ending::Consonant => "으로",
    }
}

/// Of something that is kept the moment it is changed.
pub const KEPT: Word = Word("저장했어요", "Saved");
/// Of a setting of one pack: whether it goes by what all packs do.
pub const AS_USUAL: Word = Word("기본값대로", "Use default");
pub const OWN_HERE: Word = Word("이 모드팩만", "This modpack only");
pub const BACK_TO_USUAL: Word = Word("기본값으로 되돌리기", "Reset to default");

pub const SETTINGS: Word = Word("설정", "Settings");
pub const GAME: Word = Word("게임", "Game");
pub const TRANSLATION: Word = Word("번역", "Translation");
pub const ACCOUNTS: Word = Word("계정과 AI", "Accounts & AI");
pub const FILES: Word = Word("폴더와 받기", "Folders");
pub const GENERAL: Word = Word("일반", "General");
pub const ACCOUNT: Word = Word("계정", "Account");
pub const OFFICIAL_LAUNCHER: Word = Word("공식 런처", "Official launcher");
pub const BRIGHTNESS: Word = Word("밝게 또는 어둡게", "Switch theme");
pub const PLAY: Word = Word("플레이", "Play");
pub const TRANSLATE: Word = Word("번역", "Translate");
pub const STOP: Word = Word("게임 끄기", "Stop game");
pub const LOG: Word = Word("게임 기록 보기", "View game log");
pub const DETAILS: Word = Word("자세히", "Details");
pub const LESS: Word = Word("접기", "Show less");
/// Ends what is under way. What only closes a question is `CLOSE`.
pub const CANCEL: Word = Word("그만두기", "Stop");
pub const CLOSE: Word = Word("닫기", "Close");
pub const BACK: Word = Word("뒤로", "Back");
pub const KOREAN: Word = Word("한국어", "Korean");
pub const MODS: Word = Word("모드", "Mods");
pub const UNDO: Word = Word("되돌리기", "Undo");
pub const DELETE: Word = Word("지우기", "Delete");
pub const RETRY: Word = Word("다시 해 보기", "Try again");
/// While a game has the world.
pub const QUIT_TO_BACK_UP: Word = Word(
    "게임을 끄면 백업하거나 되돌릴 수 있어요",
    "Quit the game to back up or restore this world",
);
/// Of a pack that somebody has put together himself.
pub const MADE_BY_YOU: Word = Word("직접 만든 모드팩", "Made by you");
pub const CLEAR_SEARCH: Word = Word("검색어 지우기", "Clear search");

/// 「‘SkyFactory’에 맞는 이름이 없어요」
pub fn no_such_name(asked: &str, cx: &App) -> SharedString {
    match language(cx) {
        Language::Korean => format!("‘{asked}’에 맞는 이름이 없어요"),
        Language::English => format!("No matches for “{asked}”"),
    }
    .into()
}

/// Wherever room is made.
pub const ONLY_UNUSED: Word = Word(
    "어느 모드팩도 쓰지 않는 파일만 비워요. 월드와 번역은 그대로 남아요.",
    "This only clears files no modpack uses. Your worlds and translations stay intact.",
);

/// 「모드 398개」, `Mods 398 mods`: how many mods there are.
pub fn mod_count(count: usize, cx: &App) -> SharedString {
    match language(cx) {
        Language::Korean => format!("모드 {count}개"),
        Language::English if count == 1 => "1 mod".to_owned(),
        Language::English => format!("{count} mods"),
    }
    .into()
}

/// 「3일 전」, 「어제」: so many minutes ago.
pub fn ago(minutes: u32, cx: &App) -> SharedString {
    const HOUR: u32 = 60;
    const DAY: u32 = 24 * HOUR;
    let count = |count: u32, korean: &str, english: &str| match is_korean(cx) {
        true => format!("{count}{korean} 전").into(),
        false => format!("{count} {english} ago").into(),
    };
    match (minutes, minutes / DAY) {
        (0, _) => Word("방금", "Just now").say(cx),
        (..HOUR, _) => count(minutes, "분", "min"),
        (_, 0) => count(minutes / HOUR, "시간", "hr"),
        (_, 1) => Word("어제", "Yesterday").say(cx),
        (_, days) => count(days, "일", "days"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_the_particle_it_is_said_with() {
        let of = |name: &str| (object(name), toward(name));
        assert_eq!(of("야생 서버팩"), ("을", "으로"));
        assert_eq!(of("우리 마을"), ("을", "로"));
        assert_eq!(of("Backrooms: Found Footage"), ("를", "로"));
        assert_eq!(of("COBBLEVERSE"), ("를", "로"));
        assert_eq!(of("Create+"), ("를", "로"));
        assert_eq!(of("FPS Modpack"), ("을", "으로"));
        assert_eq!(of("The Pixelmon"), ("을", "으로"));
        assert_eq!(of("Fabric"), ("을", "으로"));
        assert_eq!(of("NeoForge"), ("를", "로"));
        assert_eq!(of("3.0.1"), ("을", "로"));
        assert_eq!(of("3.0.3"), ("을", "으로"));
        assert_eq!(of("4.2"), ("를", "로"));
        assert_eq!(of("…"), ("를", "로"));
    }

    #[test]
    fn an_ai_is_named_the_way_it_is_said() {
        let said = |names: &[&str], particle| {
            for name in names {
                assert_eq!(subject(name), particle, "{name}");
            }
        };
        said(
            &[
                "ChatGPT",
                "Claude Code",
                "DeepSeek",
                "OpenAI",
                "Ollama",
                "LM Studio",
            ],
            "가",
        );
        said(&["Google", "Groq", "Mistral", "Qwen", "vLLM"], "이");
    }
}
