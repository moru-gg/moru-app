//! What the list of mods says.

use gpui::{App, SharedString};
use moru_frame::{Site, Word, is_korean, words::MODS};
use moru_ui::grouped;

use crate::data::{Content, Kind};

pub const UPDATE_ALL: Word = Word("모두 업데이트", "Update all");
pub const UPDATE_MINE: Word = Word("직접 추가한 모드만 업데이트", "Update my additions");
pub const BY_MORU: Word = Word("모루가 관리해요", "Managed by moru");
pub const KEEP: Word = Word("그대로 두기", "Keep as is");
pub const TURN_OFF: Word = Word("선택한 파일 끄기", "Disable selected");
pub const TURN_ON: Word = Word("선택한 파일 켜기", "Enable selected");
pub const CHOOSE_NONE: Word = Word("선택 풀기", "Clear selection");
pub const TRANSLATE_ONE: Word = Word("이 모드 번역하기", "Translate this mod");
pub const WORDLESS: Word = Word("글자 없음", "No text");
pub const UNTRANSLATED: Word = Word("번역 없음", "No translation");
pub const READY: Word = Word("한국어 번역", "Korean translation");
pub const ORDER: Word = Word(
    "겹치는 내용은 위에 있는 리소스팩을 따라요",
    "If two resource packs overlap, the higher one takes priority",
);
pub const ADD: Word = Word("받아서 넣기", "Download");
pub const INSTALLED: Word = Word("이미 들어 있어요", "Already added");
pub const PICK_FILE: Word = Word("파일 고르기", "Choose files");
pub const NO_WINDOW: Word = Word(
    "파일을 고르는 창을 열지 못했어요",
    "We couldn’t open the file picker",
);
pub const ONLY_THIS: Word = Word("이 모드만 지우기", "Delete just this mod");
pub const UP: Word = Word("위로 옮기기", "Move up");
pub const DOWN: Word = Word("아래로 옮기기", "Move down");
pub const IN_USE: Word = Word("게임에서 쓰기", "Use in game");
pub const FIND_HERE: Word = Word("이 목록에서 찾기", "Search these files");
pub const CLEAR_SEARCH: Word = Word("검색어 지우기", "Clear search");
pub const SHOW_ALL: Word = Word("모두 보기", "Show all");
pub const NONE_LIKE_THIS: Word = Word("조건에 맞는 모드가 없어요", "No mods match this filter");
pub const NO_ANSWER: Word = Word("Modrinth가 답하지 않아요", "Modrinth isn’t responding");
pub const COMING: Word = Word("받는 중", "Downloading");

/// 「모드 398」, and only 「모드」 as long as nobody knows how many.
pub fn so_many(what: Word, count: Option<usize>, cx: &App) -> SharedString {
    match count {
        Some(count) => format!("{} {}", what.say(cx), grouped(count as u64)).into(),
        None => what.say(cx),
    }
}

/// 「업데이트 1.20.1-1.3.6」
pub fn update_to(version: &str, cx: &App) -> SharedString {
    format!("{} {version}", Word("업데이트", "Update").say(cx)).into()
}

/// 「새 버전 4.4.1」
pub fn newer_version(version: &str, cx: &App) -> SharedString {
    format!("{} {version}", Word("새 버전", "New version").say(cx)).into()
}

pub fn updated(count: usize, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("모드 {count}개를 업데이트했어요"),
        false => format!("Updated {count} mods"),
    }
    .into()
}

/// 「업데이트 중 2 / 4 · Farmer's Delight 1.3.4 → 1.3.6」
pub fn updating(
    done: usize,
    total: usize,
    name: &str,
    from: &str,
    to: &str,
    cx: &App,
) -> SharedString {
    let step = match name.is_empty() {
        true => String::new(),
        false => format!(": {name} {from} → {to}"),
    };
    match is_korean(cx) {
        true => format!("모드 업데이트 중 ({done}/{total}){step}"),
        false => format!("Updating mods ({done}/{total}){step}"),
    }
    .into()
}

pub fn update_failed(name: &str, version: &str, cx: &App) -> SharedString {
    match (is_korean(cx), name.is_empty()) {
        (true, true) => "모드를 업데이트하지 못했어요".into(),
        (false, true) => "We couldn’t update the mod".into(),
        (true, false) => format!("{name} {version} 파일을 못 받아 버전은 그대로예요").into(),
        (false, false) => {
            format!("{name} {version} didn’t download. Your version is unchanged.").into()
        }
    }
}

pub const MAY_NOT_FIT: Word = Word(
    "모드팩에 맞춰 고른 버전이에요. 이 모드만 업데이트하면 다른 모드와 맞지 않을 수 있어요.",
    "This modpack was built for this version. Updating just this mod may cause problems with other mods.",
);
pub const UPDATE_ANYWAY: Word = Word("그래도 업데이트", "Update anyway");

/// 「Mine and Slash 모드를 끌까요?」
pub fn shall_go(mods: &[&Content], removes: bool, cx: &App) -> SharedString {
    let (count, first) = (mods.len(), mods.first().map(|content| &content.name));
    let name = first.map_or("", |name| name);
    match (is_korean(cx), count, removes) {
        (true, 1, false) => format!("{name} 모드를 끌까요?"),
        (true, 1, true) => format!("{name} 모드를 지울까요?"),
        (true, _, false) => format!("고른 모드 {count}개를 끌까요?"),
        (true, _, true) => format!("고른 모드 {count}개를 지울까요?"),
        (false, 1, false) => format!("Disable {name}?"),
        (false, 1, true) => format!("Delete {name}?"),
        (false, _, false) => format!("Disable the {count} selected mods?"),
        (false, _, true) => format!("Delete the {count} selected mods?"),
    }
    .into()
}

/// Of mods the pack came with.
pub fn may_break(count: usize, removes: bool) -> Word {
    match (count, removes) {
        (1, false) => Word(
            "모드팩에 원래 들어 있던 모드예요. 끄면 게임이 제대로 작동하지 않을 수 있어요.",
            "This mod came with the modpack. The game may not work properly without it.",
        ),
        (1, true) => Word(
            "모드팩에 원래 들어 있던 모드예요. 지우면 게임이 제대로 작동하지 않을 수 있어요.",
            "This mod came with the modpack. The game may not work properly if you delete it.",
        ),
        _ => Word(
            "모드팩에 원래 들어 있던 모드도 있어요. 이 모드들이 없으면 게임이 제대로 작동하지 않을 수 있어요.",
            "The selection includes mods that came with the modpack. The game may not work properly without these mods.",
        ),
    }
}

pub fn lost_with(count: usize) -> Word {
    match count {
        1 => Word(
            "이 월드를 열면 이 모드의 블록과 아이템이 사라져요",
            "Opening a listed world will remove this mod’s blocks and items",
        ),
        _ => Word(
            "이 월드를 열면 고른 모드의 블록과 아이템이 사라져요",
            "Opening a listed world will remove blocks and items from the selected mods",
        ),
    }
}

pub fn go(count: usize, removes: bool) -> Word {
    match (count, removes) {
        (_, false) => Word("끄기", "Disable"),
        (1, true) => Word("지우기", "Delete"),
        (_, true) => Word("고른 모드 지우기", "Delete selected mods"),
    }
}

pub fn protect(removes: bool) -> Word {
    match removes {
        false => Word("백업하고 끄기", "Back up and disable"),
        true => Word("백업하고 지우기", "Back up and delete"),
    }
}

/// 「Cupboard 4.2 → 4.4.1 · 새 버전(v4.3.0)에 이미 들어 있어요」
pub fn newer(content: &Content, to: &str, cx: &App) -> SharedString {
    let step = format!("{} {} → {to}", content.name, content.version);
    match (&content.comes_with, is_korean(cx)) {
        (Some(pack), true) => format!("{step} (모드팩 {pack} 버전에도 들어 있어요)"),
        (Some(pack), false) => format!("{step} (included in modpack version {pack})"),
        (None, _) => step,
    }
    .into()
}

pub fn update_pack(version: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("모드팩을 {version} 버전으로 바꾸기"),
        false => format!("Switch the modpack to {version}"),
    }
    .into()
}

pub fn differs(pack: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("모드팩에 든 버전: {pack}"),
        false => format!("Modpack uses {pack}"),
    }
    .into()
}

pub fn kind(kind: Kind) -> Word {
    match kind {
        Kind::Mods => MODS,
        Kind::Shaders => Word("셰이더", "Shaders"),
        Kind::ResourcePacks => Word("리소스팩", "Resource packs"),
        Kind::DataPacks => Word("데이터팩", "Data packs"),
    }
}

pub fn find(kind: Kind) -> Word {
    match kind {
        Kind::Mods => Word("모드 찾기", "Find mods"),
        Kind::Shaders => Word("셰이더 찾기", "Find shaders"),
        Kind::ResourcePacks => Word("리소스팩 찾기", "Find resource packs"),
        Kind::DataPacks => Word("데이터팩 찾기", "Find data packs"),
    }
}

/// 「Modrinth에서 찾기」, 「Modrinth에서 모드 찾기」
pub fn find_on(site: Site, kind: Option<Kind>, cx: &App) -> SharedString {
    let (site, find) = (site.name(), kind.map_or(Word("찾기", "Find"), find).say(cx));
    match is_korean(cx) {
        true => format!("{site}에서 {find}"),
        false => format!("{find} on {site}"),
    }
    .into()
}

pub fn none(kind: Kind) -> Word {
    match kind {
        Kind::Mods => Word(
            "이 모드팩에는 아직 모드가 없어요",
            "This modpack has no mods yet",
        ),
        Kind::Shaders => Word(
            "이 모드팩에는 아직 셰이더가 없어요",
            "This modpack has no shaders yet",
        ),
        Kind::ResourcePacks => Word(
            "이 모드팩에는 아직 리소스팩이 없어요",
            "This modpack has no resource packs yet",
        ),
        Kind::DataPacks => Word(
            "이 모드팩에는 아직 데이터팩이 없어요",
            "This modpack has no data packs yet",
        ),
    }
}

/// Where the lines would be of a pack that has mods.
pub const BEFORE_LINES: Word = Word(
    "모드를 가져오면 모루가 번역할 글을 찾아요",
    "Import mods and moru will look for text to translate",
);

pub fn can_be_imported(kind: Kind) -> Word {
    match kind {
        Kind::Mods => Word(
            "이 컴퓨터에 있는 모드 파일을 가져올 수 있어요",
            "Import mod files from this computer",
        ),
        Kind::Shaders => Word(
            "이 컴퓨터에 있는 셰이더 파일을 가져올 수 있어요",
            "Import shader files from this computer",
        ),
        Kind::ResourcePacks => Word(
            "이 컴퓨터에 있는 리소스팩 파일을 가져올 수 있어요",
            "Import resource pack files from this computer",
        ),
        Kind::DataPacks => Word(
            "이 컴퓨터에 있는 데이터팩 파일을 가져올 수 있어요",
            "Import data pack files from this computer",
        ),
    }
}

pub fn import(kind: Kind) -> Word {
    match kind {
        Kind::Mods => Word("모드 가져오기", "Import mods"),
        Kind::Shaders => Word("셰이더 가져오기", "Import shaders"),
        Kind::ResourcePacks => Word("리소스팩 가져오기", "Import resource packs"),
        Kind::DataPacks => Word("데이터팩 가져오기", "Import data packs"),
    }
}

pub const NOTHING_FOUND: Word = Word("검색어에 맞는 결과가 없어요", "Nothing matches your search");

pub fn offer_hint(minecraft: &str, loader: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("이름으로 찾기 (마인크래프트 {minecraft}, {loader})"),
        false => format!("Search by name (Minecraft {minecraft}, {loader})"),
    }
    .into()
}

pub fn chosen(count: usize, cx: &App) -> SharedString {
    if is_korean(cx) {
        format!("고른 파일 {count}개")
    } else {
        format!("{count} selected")
    }
    .into()
}

pub fn needed_warning(count: usize, cx: &App) -> SharedString {
    if is_korean(cx) {
        format!("이 모드를 필요로 하는 모드가 {count}개 있어요")
    } else {
        format!("Required by {count} mods")
    }
    .into()
}

pub fn remove_all(count: usize, cx: &App) -> SharedString {
    if is_korean(cx) {
        format!("{count}개 모두 지우기")
    } else {
        format!("Delete all {count}")
    }
    .into()
}

pub fn with_needed(names: &[SharedString], cx: &App) -> SharedString {
    let count = names.len();
    let names = names.join(", ");
    if is_korean(cx) {
        format!("함께 필요한 모드 {count}개 ({names})")
    } else {
        format!("Needs {count} more ({names})")
    }
    .into()
}

/// The first names, and how many more there are.
pub fn names(names: &[SharedString], cx: &App) -> SharedString {
    const SHOWN: usize = 4;
    let shown = names[..names.len().min(SHOWN)].join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => shown,
        more if is_korean(cx) => format!("{shown} 외 {more}개"),
        more => format!("{shown} and {more} more"),
    }
    .into()
}
