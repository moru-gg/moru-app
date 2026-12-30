//! What a pack's page says about its translations.

use gpui::{App, SharedString};
use moru_frame::Word;
use moru_ui::grouped;

use super::{either, ends_closed};
use crate::data::{Counted, Languages, Obstacle, Pack};

pub const TRANSLATE: Word = Word("번역하기", "Translate");
pub const WITH_MY_AI: Word = Word("AI로 번역하기", "Translate with AI");
pub const ALL_OF_IT: Word = Word("모두 번역하기", "Translate all");
pub const ON_THIS_COMPUTER: Word = Word(
    "이 컴퓨터에서 무료로 번역하기",
    "Translate locally for free",
);
pub const PROGRESS: Word = Word("진행 상황 보기", "View progress");
pub const RESULT: Word = Word("결과 보기", "View result");
pub const GO_ON: Word = Word("이어서 번역하기", "Resume translation");
pub const PAUSE: Word = Word("잠시 멈추기", "Pause");
pub const SIGN_IN_AGAIN: Word = Word("다시 로그인하기", "Sign in again");
pub const COUNTING: Word = Word("줄 수 세는 중", "Counting lines");
pub const ANOTHER_LANGUAGE: Word = Word("다른 언어로 번역하기", "Translate to another language");
pub const COUNT_AGAIN: Word = Word("번역할 줄 다시 세기", "Recount lines to translate");

pub const AFTER_IT_CAME: Word = Word(
    "모드팩을 다 받으면 번역할 글을 셀 수 있어요",
    "moru can count the lines once the download finishes",
);
pub const TO_SEE_WHAT: Word = Word(
    "번역하기를 눌러 번역할 내용을 확인해 주세요",
    "Select Translate to see what’s included",
);
pub const COUNTS_AGAIN: Word = Word(
    "바뀐 줄이 있는지 다시 세고 있어요",
    "Checking for changes to the line count",
);
pub const WHEN_ONLINE: Word = Word(
    "인터넷에 연결하면 moru.gg에 번역이 있는지 확인할게요",
    "moru will check for translations on moru.gg when you’re back online",
);
pub const IN_THE_GAME: Word = Word("지금 게임에 들어 있는 글", "Currently in the game");

pub const FROM_MORU: Word = Word(
    "다른 사람이 moru.gg에 올린 무료 번역",
    "Free translation uploaded to moru.gg",
);
pub const ADD: Word = Word("무료 번역 넣기", "Add free translation");
pub const CAN_GO_IN: Word = Word(
    "이 버전에 맞는 번역을 무료로 게임에 넣을 수 있어요",
    "Add a free translation that matches your version",
);
pub const CAN_BE_UNDONE: Word = Word(
    "바로 넣고 나중에 되돌릴 수 있어요",
    "Added immediately. You can undo it.",
);
pub const AFTER_THE_GAME: Word = Word(
    "게임을 끄면 넣을 수 있어요",
    "You can add it after you quit the game",
);
pub const FOR_ANOTHER: Word = Word(
    "moru.gg에 다른 버전용 번역이 있어요",
    "The translation on moru.gg is for a different version",
);
pub const ONLY_THE_SAME: Word = Word(
    "원문이 같은 줄만 바꿔요. 나중에 되돌릴 수 있어요.",
    "Only matching lines will change. You can undo this.",
);
pub const ADD_THE_SAME: Word = Word("같은 줄만 무료로 넣기", "Add matching lines for free");
pub const FILE_FACTS: Word = Word("번역 파일 정보", "Translation file details");
pub const FILE_MEANS: Word = Word(
    "번역 파일의 줄 수와 게임에서 바뀌는 줄 수는 다를 수 있어요",
    "The file can contain more lines than it changes in your game.",
);
pub const PICK: Word = Word("무료 번역 고르기", "Choose a free translation");
pub const SIDE_BY_SIDE: Word = Word("원문 함께 보기", "Show original text too");
pub const SIDE_BY_SIDE_MEANS: Word = Word(
    "게임에서 원문과 번역을 나란히 볼 수 있게 넣어요",
    "Add a file that shows the original alongside the translation",
);
pub const PICK_LANGUAGE: Word = Word(
    "이번에 쓸 언어를 고르면 시간과 비용을 보여 줘요",
    "Choose a language to see the time and cost for this translation",
);

pub const GOES_IN: Word = Word(
    "moru.gg에서 받은 번역을 게임에 넣고 있어요",
    "Adding the translation from moru.gg to your game",
);
pub const COMES_OUT: Word = Word("번역을 되돌리고 있어요", "Undoing the translation");
pub const NOT_PUT: Word = Word(
    "번역을 게임에 넣지 못했어요",
    "Couldn’t add the translation to your game",
);
pub const PUT_AGAIN: Word = Word("다시 게임에 넣기", "Add to game again");
pub fn kept_out(by: Obstacle) -> Word {
    match by {
        Obstacle::Game => Word(
            "게임이 켜져 있어 파일을 바꾸지 않았어요. 게임을 끈 뒤 다시 넣어 주세요.",
            "The game is open. No files were changed. Close the game, then try again.",
        ),
        Obstacle::Network => Word("인터넷에 연결되지 않았어요", "You’re offline"),
        Obstacle::Disk => Word("저장 공간이 모자라요", "There isn’t enough disk space"),
    }
}
pub const IS_IN: Word = Word("번역을 게임에 넣었어요", "The translation is in the game");
pub const PUT_IN: Word = Word("게임에 넣은 번역", "Added to your game");
pub const ONLY_SAME_WENT_IN: Word = Word(
    "원문이 같은 줄만 게임에 넣었어요",
    "Only matching lines were added to the game",
);

/// 「ChatGPT 구독으로 이어서 번역하기」
pub fn go_on_with(ai: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{ai} 구독으로 이어서 번역하기"),
        || format!("Resume with your {ai} plan"),
    )
}

/// 「이번 작업 62%」
pub fn this_job(percent: u8, cx: &App) -> SharedString {
    either(
        cx,
        || format!("이번 작업 {percent}%"),
        || format!("Job progress: {percent}%"),
    )
}

/// 「모드 465개에서 번역할 글을 세고 있어요」
pub fn counts_in(mods: usize, cx: &App) -> SharedString {
    if mods == 0 {
        return COUNTING.say(cx);
    }
    either(
        cx,
        || format!("모드 {mods}개에서 번역할 글을 세고 있어요"),
        || format!("Counting lines to translate across {mods} mods"),
    )
}

/// 「596줄 남음」
pub fn still_left(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("{count}줄 남음"),
        || format!("{count} lines left"),
    )
}

/// 「47,692줄을 더 번역할 수 있어요」
pub fn so_many_left(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("{count}줄을 더 번역할 수 있어요"),
        || format!("{count} more lines to translate"),
    )
}

/// 「남은 596줄 번역하기」
pub fn translate_rest(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("남은 {count}줄 번역하기"),
        || format!("Translate {count} remaining lines"),
    )
}

/// 「전체 77,555줄 중 29,863줄」
pub fn so_many_of(lines: Counted, cx: &App) -> SharedString {
    let (done, all) = (grouped(lines.done.into()), grouped(lines.all.into()));
    either(
        cx,
        || format!("전체 {all}줄 중 {done}줄"),
        || format!("{done} of {all} lines"),
    )
}

/// 「한국어」 before a percentage, 「In Korean」.
pub fn in_it(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(cx, || to.to_string(), || format!("In {to}"))
}

/// The word with the one of two endings it takes.
fn with(word: &str, closed: &str, open: &str) -> String {
    let ending = if ends_closed(word) { closed } else { open };
    format!("{word}{ending}")
}

/// 「모두 한국어예요」
pub fn all_of_it(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("모두 {}", with(&to, "이에요", "예요")),
        || format!("Everything is in {to}"),
    )
}

/// 「아직 한국어 번역이 없어서 AI로 처음부터 번역할 수 있어요」
pub fn nothing_yet(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("아직 {to} 번역이 없어서 AI로 처음부터 번역할 수 있어요"),
        || format!("No {to} translation yet. Start one with AI."),
    )
}

/// 「무료 번역을 넣으면 한국어가 98%가 돼요」
pub fn with_offer(percent: u8, languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || {
            format!(
                "무료 번역을 넣으면 {} {percent}%가 돼요",
                with(&to, "이", "가")
            )
        },
        || format!("The free translation brings {to} coverage to {percent}%"),
    )
}

/// What the shared translation brings that fits it.
pub fn offered(pack: &Pack, cx: &App) -> SharedString {
    match pack.with_offer {
        Some(percent) => with_offer(percent, &pack.languages, cx),
        None => CAN_GO_IN.say(cx),
    }
}

/// 「21,507줄이 새로 한국어로 바뀌었어요」
pub fn became(count: u32, languages: &Languages, cx: &App) -> SharedString {
    let (count, to) = (grouped(count.into()), languages.to.say(cx));
    either(
        cx,
        || format!("{count}줄이 새로 {to}로 바뀌었어요"),
        || format!("{count} more lines are now in {to}"),
    )
}

/// 「40,175줄 중 39,579줄이 한국어예요」
pub fn so_many_in(lines: Counted, languages: &Languages, cx: &App) -> SharedString {
    let (done, all) = (grouped(lines.done.into()), grouped(lines.all.into()));
    let to = languages.to.say(cx);
    either(
        cx,
        || format!("{all}줄 중 {done}줄이 {}", with(&to, "이에요", "예요")),
        || format!("{done} of {all} lines are in {to}"),
    )
}

/// 「번역을 넣은 뒤에 만든 월드에도 한국어를 넣어 주세요」
pub fn new_worlds(languages: &Languages, cx: &App) -> SharedString {
    let to = languages.to.say(cx);
    either(
        cx,
        || {
            let to = with(&to, "을", "를");
            format!("번역을 넣은 뒤에 만든 월드에도 {to} 넣어 주세요")
        },
        || "Add the translation to the world you created afterwards".to_owned(),
    )
}

/// 「영어 → 한국어」
pub fn from_into(languages: &Languages, cx: &App) -> SharedString {
    format!("{} → {}", languages.from.say(cx), languages.to.say(cx)).into()
}

/// 「1.8.1용」
pub fn for_version(version: &str, cx: &App) -> SharedString {
    either(cx, || format!("{version}용"), || format!("For {version}"))
}

/// 「만든 이 dalbit_kr」
pub fn made_by(name: &str, cx: &App) -> SharedString {
    either(cx, || format!("만든 이 {name}"), || format!("By {name}"))
}

/// 「내 모드팩은 5.4이고 올라온 무료 번역은 5.3용이에요」
pub fn two_versions(mine: &str, theirs: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("내 모드팩은 {mine}이고 올라온 무료 번역은 {theirs}용이에요"),
        || format!("Your modpack is version {mine}. The free translation is for {theirs}."),
    )
}

/// 「파일 전체 40,446줄」
pub fn lines_in_file(count: u32, cx: &App) -> SharedString {
    let count = grouped(count.into());
    either(
        cx,
        || format!("파일 전체 {count}줄"),
        || format!("{count} lines in the file"),
    )
}

/// 「Prominence II에 맞는 번역을 넣었어요」
pub fn fitted(pack: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{pack}에 맞는 번역을 넣었어요"),
        || format!("Added the translation for {pack}."),
    )
}
