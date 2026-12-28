//! What is said about the lines of a pack.

use gpui::{App, SharedString};
use moru_frame::{Word, is_korean};
use moru_ui::grouped;

use crate::data::{Languages, Purpose, What};

pub const KIND: Word = Word("종류", "Category");
pub const MOD: Word = Word("모드", "Mod");
pub const ORIGINAL: Word = Word("원문", "Original");
pub const IN_THE_GAME: Word = Word("지금 게임에 들어 있는 글", "Currently in the game");
pub const WHEN_ADDED: Word = Word(
    "이번 번역을 게임에 넣으면 바뀌어요",
    "Updates when this translation is added to the game",
);
pub const BY_MOD: Word = Word(
    "망치 모드가 번역이 끝난 종류부터 보여 줘요",
    "Mangchi shows each category as it’s completed",
);
pub const ONE_BY_ONE: Word = Word(
    "번역이 끝난 종류부터 차례로 저장해요",
    "Each category is saved as it’s translated",
);
pub const RECOUNTS: Word = Word(
    "모드별 줄 수를 다시 세고 있어요",
    "Recounting lines for each mod",
);
pub const READING: Word = Word("그림 속 글자를 읽고 있어요", "Reading text in images");
pub const ALL_READ: Word = Word("그림도 확인했어요", "Images checked");
pub const UNREAD: Word = Word(
    "번역을 시작할 때 그림 속 글자를 확인해요",
    "Images are checked for text when translation starts",
);
pub const ONLY_THIS: Word = Word("이 모드만 번역하기", "Translate just this mod");
pub const TO_THE_PRICE: Word = Word("시간과 비용 보기", "Check time and cost");
pub const PROGRESS: Word = Word("진행 상황 보기", "View progress");
pub const CLEAR: Word = Word("선택 풀기", "Clear selection");
pub const BACK: Word = Word("모드 목록", "Back to mods");
pub const BEFORE: Word = Word("이전", "Previous");
pub const AFTER: Word = Word("다음", "Next");
pub const TO_PUT_IN: Word = Word(
    "넣을 수 있는 번역이 있어요",
    "A translation is ready to add",
);
pub const NOT_READ: Word = Word("줄을 읽지 못했어요", "The lines couldn’t be read");
pub const AGAIN: Word = Word("다시 읽기", "Try again");
pub const NONE_LIKE_IT: Word = Word("조건에 맞는 글이 없어요", "No lines match your filters");
pub const SHOW_ALL: Word = Word("전체 보기", "Show all");
pub const ONLY_THIS_KIND: Word = Word("이 종류만 번역할 비용 보기", "Estimate this category");
pub const WHAT_SCRIPTS_SAY: Word = Word(
    "메뉴나 퀘스트 목록이 아니라 게임에서 특정 일이 일어날 때 뜨는 알림과 대사예요",
    "These messages appear when something happens in the game, not in menus or the quest list",
);

pub const PUT_MANGCHI: Word = Word("망치 모드 넣기", "Add Mangchi");

pub fn purpose(purpose: Purpose) -> Word {
    match purpose {
        Purpose::Things => Word("아이템과 블록", "Items and blocks"),
        Purpose::Menus => Word("메뉴와 메시지", "Menus and messages"),
        Purpose::Books => Word("책", "Books"),
        Purpose::Quests => Word("퀘스트", "Quests"),
        Purpose::Scripts => Word("상황에 따라 뜨는 글", "Event messages"),
        Purpose::Code => Word("코드 속 글자", "Text in code"),
    }
}

pub fn what(what: What) -> Word {
    match what {
        What::Item => Word("아이템", "Item"),
        What::Block => Word("블록", "Block"),
        What::Creature => Word("생물", "Creature"),
        What::Effect => Word("효과", "Effect"),
        What::Advancement => Word("발전 과제", "Advancement"),
        What::About => Word("설명", "Description"),
        What::Menu => Word("메뉴", "Menu"),
        What::Book => Word("책", "Book"),
        What::Quest => Word("퀘스트", "Quest"),
        What::Script => Word("알림과 대사", "Message"),
        What::Code => Word("코드", "Code"),
        What::Other => Word("기타", "Other"),
    }
}

fn either(
    cx: &App,
    korean: impl FnOnce() -> String,
    english: impl FnOnce() -> String,
) -> SharedString {
    if is_korean(cx) { korean() } else { english() }.into()
}

/// 「7,258줄」
pub fn lines(count: u32, cx: &App) -> SharedString {
    let lines = grouped(count.into());
    either(cx, || format!("{lines}줄"), || format!("{lines} lines"))
}

/// 「2,703줄 남음」
pub fn left(count: u32, cx: &App) -> SharedString {
    let lines = grouped(count.into());
    either(
        cx,
        || format!("{lines}줄 남음"),
        || format!("{lines} lines left"),
    )
}

/// 「675줄은 망치 모드를 넣으면 보여요」
pub fn with_mangchi(count: u32, cx: &App) -> SharedString {
    let lines = grouped(count.into());
    either(
        cx,
        || format!("{lines}줄은 망치 모드를 넣으면 보여요"),
        || match count {
            1 => "1 more line shows with Mangchi".to_owned(),
            _ => format!("{lines} more lines show with Mangchi"),
        },
    )
}

/// 「그림 351장」
pub fn pictures(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("그림 {count}장"),
        || format!("{count} images"),
    )
}

/// 「글자가 있을 만한 317장을 읽었어요」
pub fn read(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("글자가 있을 만한 {count}장을 읽었어요"),
        || format!("Checked {count} images for text"),
    )
}

/// 「한국어」 above a column of numbers.
pub fn in_it(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(cx, || to.to_string(), || format!("In {to}"))
}

/// 「영어로 남은 줄」
pub fn still(languages: &Languages, cx: &App) -> SharedString {
    let from = languages.from.say(cx);
    either(
        cx,
        || format!("{from}로 남은 줄"),
        || format!("Lines in {from}"),
    )
}

/// 「영어로 남은 줄이 많은 모드」
pub fn most(languages: &Languages, cx: &App) -> SharedString {
    let from = languages.from.say(cx);
    either(
        cx,
        || format!("{from}로 남은 줄이 많은 모드"),
        || format!("Mods with the most lines in {from}"),
    )
}

/// 「영어로 남은 글의 예」
pub fn example(languages: &Languages, cx: &App) -> SharedString {
    let from = languages.from.say(cx);
    either(
        cx,
        || format!("{from}로 남은 글의 예"),
        || format!("Example in {from}"),
    )
}

/// 「3,831줄이 영어로 남아 있어요」
pub fn so_many_still(count: u32, languages: &Languages, cx: &App) -> SharedString {
    let (lines, from) = (grouped(count.into()), languages.from.say(cx));
    either(
        cx,
        || format!("{lines}줄이 {from}로 남아 있어요"),
        || format!("{lines} lines are still in {from}"),
    )
}

/// 「이 종류는 모두 한국어예요」
pub fn all_of_it(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("이 종류는 모두 {to}예요"),
        || format!("Everything in this category is in {to}"),
    )
}

/// 「모드 2개 선택」
pub fn chosen(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("모드 {count}개 선택"),
        || {
            let mods = if count == 1 { "mod" } else { "mods" };
            format!("{count} {mods} selected")
        },
    )
}

/// 「Google에 낼 돈 약 2,000~3,200원」
pub fn costs(cost: &str, to: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{to}에 낼 돈 {cost}"),
        || format!("{cost} paid to {to}"),
    )
}

/// 「원문이나 한국어 찾기」
pub fn find(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("원문이나 {to} 찾기"),
        || format!("Find original or {to} text"),
    )
}

/// 「아직 영어인 줄만」
pub fn only_left(languages: &Languages, cx: &App) -> SharedString {
    let from = languages.from.say(cx);
    either(
        cx,
        || format!("아직 {from}인 줄만"),
        || format!("{from} only"),
    )
}

/// 「지금의 한국어」
pub fn now_in(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(cx, || format!("지금의 {to}"), || format!("Current {to}"))
}

/// 「아직 영어예요」
pub fn not_yet(languages: &Languages, cx: &App) -> SharedString {
    let from = languages.from.say(cx);
    either(
        cx,
        || format!("아직 {from}예요"),
        || format!("Still in {from}"),
    )
}

/// 「이 쪽은 한국어로 나와요」
pub fn on_its_page(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("이 쪽은 {to}로 나와요"),
        || format!("This page is in {to}"),
    )
}

/// 「1~50 / 2,703줄」
pub fn out_of(first: usize, last: usize, all: usize, cx: &App) -> SharedString {
    let [first, last, all] = [first, last, all].map(|number| grouped(number as u64));
    either(
        cx,
        || format!("{first}~{last} / {all}줄"),
        || format!("{first}–{last} of {all} lines"),
    )
}
