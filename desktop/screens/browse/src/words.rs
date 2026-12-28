//! What this screen says.

use gpui::{App, SharedString};
use moru_frame::{Word, size};

use crate::data::{Besides, Pack, Sort};

pub const FIND: Word = Word("모드팩 찾기", "Find a modpack");
pub const IMPORT: Word = Word("가져오기", "Import");
pub const ANY_MINECRAFT: Word = Word("모든 게임 버전", "All game versions");
pub const LOADER: Word = Word("모드 로더", "Mod loader");
pub const ANY_LOADER: Word = Word("모두", "All");
pub const ORDER: Word = Word("순서", "Sort by");
pub const SIZE: Word = Word("전체 크기", "Total size");
pub const GET: Word = Word("받기", "Download");
pub const OPEN: Word = Word("모드팩 열기", "Open modpack");
const GAME_AND_LOADER: Word = Word("게임과 모드 로더", "Game and mod loader");
/// Nobody could say what is in a pack.
const UNKNOWN: Word = Word("확인하지 못했어요", "Unavailable");

pub const LOOKING: Word = Word("모드팩을 찾고 있어요", "Looking for modpacks");
pub const NOTHING: Word = Word(
    "조건에 맞는 모드팩이 없어요",
    "No modpacks match your search",
);
pub const EVERYTHING: Word = Word("모두 보기", "Show all");
pub const NO_ANSWER: Word = Word(
    "Modrinth에서 답을 받지 못했어요",
    "We couldn’t reach Modrinth",
);
pub const OFFLINE: Word = Word("인터넷에 연결되지 않았어요", "You’re offline");
pub const STILL_PLAYS: Word = Word(
    "이 컴퓨터에 있는 모드팩은 켤 수 있어요",
    "You can still play modpacks on this computer",
);
pub const MINE: Word = Word("내 모드팩 보기", "View my modpacks");
pub const CHECK_AGAIN: Word = Word("다시 확인하기", "Check again");

pub fn sort(sort: Sort) -> Word {
    match sort {
        Sort::Downloads => Word("많이 받은 순", "Most downloaded"),
        Sort::Updated => Word("최근에 바뀐 순", "Recently updated"),
    }
}

/// 「A / B」, of what there is.
fn beside(parts: impl IntoIterator<Item = Option<SharedString>>) -> SharedString {
    let known: Vec<_> = parts.into_iter().flatten().collect();
    known.join(" / ").into()
}

/// 「1.21.1 / Fabric」
pub fn runs_on(pack: &Pack) -> SharedString {
    let loaders = (!pack.loaders.is_empty()).then(|| pack.loaders.join(", ").into());
    beside([pack.minecraft.first().cloned(), loaders])
}

/// 「113MB / 1.8.4」, or who made it as long as nobody has looked at it.
pub fn size_and_version(pack: &Pack) -> SharedString {
    let size = pack.whole_mb.map(|whole| size(whole).into());
    match (&size, &pack.version) {
        (None, None) => pack.author.clone(),
        _ => beside([size, pack.version.clone()]),
    }
}

/// 「1.8.4 / CobbledStudios」
pub fn version_and_author(pack: &Pack) -> SharedString {
    beside([pack.version.clone(), Some(pack.author.clone())])
}

/// How much of it that is can't be said before it is here.
pub fn translated(is_translated: bool) -> Word {
    match is_translated {
        true => Word("번역이 있어요", "Translation available"),
        false => Word("아직 번역이 없어요", "No translation yet"),
    }
}

/// The same where there is something in its place as long as nobody knows.
pub fn has_translation(pack: &Pack, cx: &App) -> SharedString {
    let known = pack.is_translated.map(|is| translated(is).say(cx));
    known.unwrap_or_else(|| "—".into())
}

/// What stands in place of something nobody has found out yet, or never will.
fn or_unknown(known: SharedString, pack: &Pack, cx: &App) -> SharedString {
    match known.is_empty() {
        true if pack.is_closed => UNKNOWN.say(cx),
        true => "—".into(),
        false => known,
    }
}

/// 「77 / 101MB」
pub fn mods(pack: &Pack, cx: &App) -> SharedString {
    let count = pack.mods.map(|mods| moru_ui::grouped(mods.into()).into());
    let size = pack.size_mb.map(|own| size(own).into());
    or_unknown(beside([count, size]), pack, cx)
}

/// What comes beside the pack, and how much that is: 「모드 로더」, 「Fabric / 12MB」.
pub fn besides(pack: &Pack, cx: &App) -> (SharedString, SharedString) {
    let loader = pack.loaders.first().cloned();
    let loader = loader.unwrap_or_else(|| "Minecraft".into());
    match pack.besides {
        // All of it is here.
        None | Some(Besides { megabytes: 0, .. }) => (LOADER.say(cx), loader),
        Some(Besides {
            megabytes,
            with_game,
        }) => {
            let name = if with_game { GAME_AND_LOADER } else { LOADER };
            (
                name.say(cx),
                beside([Some(loader), Some(size(megabytes).into())]),
            )
        }
    }
}

/// 「113MB」
pub fn whole(pack: &Pack, cx: &App) -> SharedString {
    let whole = pack.whole_mb.map(size).unwrap_or_default();
    or_unknown(whole.into(), pack, cx)
}
