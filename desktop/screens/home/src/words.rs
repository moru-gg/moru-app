//! What the first screen says.

use gpui::{App, SharedString};
use moru_frame::{Both, Going, Translating, Word, ago, is_korean, lasting};
use moru_ui::grouped;

use crate::data::{By, CardSize, Pack, Puts};

pub const SEARCH: Word = Word("모드팩 찾기", "Find a modpack");
pub const STARTING: Word = Word("켜는 중", "Starting");
pub const GROUP: Word = Word("묶음", "Group");
pub const ORDER: Word = Word("순서", "Sort by");
pub const CARD_SIZE: Word = Word("카드 크기", "Card size");
pub const ALL: Word = Word("모두", "All");
pub const FROM_MORU: Word = Word("모루로 받은 것", "Downloaded with moru");
pub const WITH_TROUBLE: Word = Word("문제가 있는 것", "Needs attention");
pub const IMPORT: Word = Word("가져오기", "Import");
pub const CREATE: Word = Word("만들기", "Create");
pub const DROP_HERE: Word = Word(
    "맵, 리소스팩, 모드팩을 여기에 놓으세요",
    "Drop maps, resource packs or modpacks here",
);
pub const DROP_SHORT: Word = Word("파일 놓기", "Drop files here");
pub const DROP: Word = Word(
    "창 어디에나 파일을 놓으세요",
    "Drop files anywhere in this window",
);
pub const DROP_KINDS: Word = Word(
    "맵, 리소스팩, 모드팩을 가져올 수 있어요",
    "Import maps, resource packs or modpacks",
);
pub const LOOKING: Word = Word(
    "이 컴퓨터에서 모드팩을 찾고 있어요",
    "Looking for modpacks on this computer",
);
pub const LATER: Word = Word("나중에 할게요", "Maybe later");
pub const NONE: Word = Word("아직 모드팩이 없어요", "No modpacks yet");
pub const NONE_TO_TRANSLATE: Word = Word(
    "이 컴퓨터에 있는 모드팩을 가져와서 번역해 보세요",
    "Import a modpack from this computer to translate it",
);
pub const BROWSE: Word = Word("모드팩 둘러보기", "Browse modpacks");

pub const TRANSLATE: Word = Word("번역하기", "Translate");
pub const BY_AI: Word = Word("AI로 번역하기", "Translate with AI");
pub const FOLLOW: Word = Word("진행 상황 보기", "View progress");
pub const GO_ON: Word = Word("이어서 번역하기", "Resume translation");
pub const RESULT: Word = Word("결과 보기", "View result");
pub const PUT_FREE: Word = Word("무료 번역 넣기", "Add free translation");
pub const DETAILS: Word = Word("자세히 보기", "View details");
pub const DOWNLOADS: Word = Word("받는 상황 보기", "View downloads");
pub const START: Word = Word("켜는 과정 보기", "Launch details");
pub const WHY: Word = Word("원인 보기", "See why");
pub const MORE: Word = Word("더 보기", "More");

pub const ENDED: Word = Word("게임이 꺼졌어요", "Game crashed");
pub const JUST_ADDED: Word = Word("방금 넣었어요", "just added");
pub const JUST_TRANSLATED: Word = Word("방금 번역했어요", "just translated");

fn both(
    korean: impl FnOnce() -> String,
    english: impl FnOnce() -> String,
    cx: &App,
) -> SharedString {
    match is_korean(cx) {
        true => korean(),
        false => english(),
    }
    .into()
}

pub fn by(by: By) -> Word {
    match by {
        By::Work => Word("최근 작업순", "Recent activity"),
        By::Left => Word("남은 줄순", "Lines left"),
        By::Name => Word("이름순", "Name"),
        By::Played => Word("최근 플레이순", "Last played"),
        By::Added => Word("최근 추가순", "Recently added"),
    }
}

pub fn size(size: CardSize) -> Word {
    match size {
        CardSize::Small => Word("작게", "Small"),
        CardSize::Normal => Word("보통", "Medium"),
        CardSize::Large => Word("크게", "Large"),
    }
}

/// 「카드 크기: 보통 (Ctrl+휠)」
pub fn size_now(now: CardSize, cx: &App) -> SharedString {
    let now = size(now).say(cx);
    both(
        || format!("카드 크기: {now} (Ctrl+휠)"),
        || format!("Card size: {now} (Ctrl+scroll)"),
        cx,
    )
}

/// What is said with a comma between: 「한국어 38%, 2시간 전」
fn and(first: &str, second: &str) -> SharedString {
    format!("{first}, {second}").into()
}

/// 「한국어 38%」
pub fn spoken(language: &Both, percent: u8, cx: &App) -> SharedString {
    let language = language.say(cx);
    both(
        || format!("{language} {percent}%"),
        || format!("{percent}% {language}"),
        cx,
    )
}

pub fn just(spoken: SharedString, done: Word, cx: &App) -> SharedString {
    and(&spoken, &done.say(cx))
}

pub fn and_played(spoken: SharedString, played: Option<u32>, cx: &App) -> SharedString {
    match played {
        Some(minutes) => and(&spoken, &ago(minutes, cx)),
        None => spoken,
    }
}

fn lines(count: u32) -> &'static str {
    if count == 1 { "line" } else { "lines" }
}

/// 「한국어 98%, 596줄 남음」
pub fn and_left(spoken: SharedString, left: u32, cx: &App) -> SharedString {
    let count = grouped(left.into());
    let left = both(
        || format!("{count}줄 남음"),
        || format!("{count} {} left", lines(left)),
        cx,
    );
    and(&spoken, &left)
}

/// When it was played last, or where it is from.
pub fn played_or_from(pack: &Pack, cx: &App) -> SharedString {
    if let Some(minutes) = pack.played {
        let when = ago(minutes, cx);
        return both(
            || format!("마지막 플레이 {when}"),
            || format!("Last played {when}"),
            cx,
        );
    }
    match &pack.theirs {
        Some(theirs) => theirs.launcher.clone(),
        None if pack.is_own => moru_frame::words::MADE_BY_YOU.say(cx),
        None => FROM_MORU.say(cx),
    }
}

/// 「플레이 중 03:07」
pub fn playing(time: &str, cx: &App) -> SharedString {
    both(
        || format!("플레이 중 {time}"),
        || format!("Playing {time}"),
        cx,
    )
}

pub fn puts(puts: Puts, cx: &App) -> SharedString {
    match puts {
        Puts::Out => Word("게임에서 빼는 중", "Removing from game"),
        Puts::In | Puts::Done => Word("게임에 넣는 중", "Adding to game"),
    }
    .say(cx)
}

/// A translation that isn't through, on a card.
pub fn translating(of: &Translating, cx: &App) -> SharedString {
    match (of.now, of.percent, of.left) {
        (Going::Placing, ..) => puts(Puts::In, cx),
        (Going::Needs(_), ..) => Word(
            "번역을 이어가려면 확인해 주세요",
            "Translation needs attention",
        )
        .say(cx),
        (Going::Waiting(_), ..) => Word("번역 대기 중", "Waiting to translate").say(cx),
        (Going::Paused, Some(percent), _) => both(
            || format!("번역 잠시 멈춤 {percent}%"),
            || format!("Translation paused at {percent}%"),
            cx,
        ),
        (Going::Paused, None, _) => Word("번역을 잠시 멈췄어요", "Translation paused").say(cx),
        (Going::Running, Some(percent), _) => both(
            || format!("번역 중 {percent}%"),
            || format!("Translating {percent}%"),
            cx,
        ),
        (Going::Running, None, Some(minutes)) => {
            let time = lasting(minutes.saturating_mul(60), cx);
            both(
                || format!("번역 중, {time} 남음"),
                || format!("Translating, {time} left"),
                cx,
            )
        }
        (Going::Running, None, None) => Word("번역하고 있어요", "Translating").say(cx),
    }
}

/// 「47,692줄을 더 번역할 수 있어요」
pub fn could_be_translated(left: u32, cx: &App) -> SharedString {
    let count = grouped(left.into());
    both(
        || format!("{count}줄을 더 번역할 수 있어요"),
        || format!("{count} more {} to translate", lines(left)),
        cx,
    )
}

/// What a free translation would come to. The number comes first where there is no room for all of it.
pub fn offers(language: &Both, percent: Option<u8>, brief: bool, cx: &App) -> SharedString {
    let language = language.say(cx);
    match percent {
        None => Word(
            "이 버전에 맞는 번역을 무료로 게임에 넣을 수 있어요",
            "Add a free translation that matches your version",
        )
        .say(cx),
        Some(percent) if brief => both(
            || format!("무료 번역을 넣으면 {language} {percent}%예요"),
            || format!("{percent}% {language} with the free translation"),
            cx,
        ),
        Some(percent) => both(
            || format!("무료 번역을 넣으면 {language}가 {percent}%가 돼요"),
            || format!("The free translation brings {language} coverage to {percent}%"),
            cx,
        ),
    }
}

/// 「한국어로 플레이할 수 있는 모드팩을 찾아보세요」
pub fn none_to_play(language: &Both, cx: &App) -> SharedString {
    let language = language.say(cx);
    both(
        || format!("{language}로 플레이할 수 있는 모드팩을 찾아보세요"),
        || format!("Find a modpack you can play in {language}"),
        cx,
    )
}

/// 「Prominence II에 쓸 램을 10GB로 저장했어요」
pub fn has_memory(name: &str, gigabytes: Option<u32>, cx: &App) -> SharedString {
    match gigabytes {
        None => Word("저장했어요", "Saved").say(cx),
        Some(size) => both(
            || format!("{name}에 쓸 램을 {size}GB로 저장했어요"),
            || format!("Saved {size}GB for {name}"),
            cx,
        ),
    }
}

pub fn is_in_group(group: Option<&str>, cx: &App) -> SharedString {
    match group {
        None => Word(
            "묶음에서 뺐어요. 내 모드팩에는 그대로 있어요.",
            "Removed from the group, not from My modpacks",
        )
        .say(cx),
        Some(name) => both(
            || format!("‘{name}’에 넣었어요"),
            || format!("Added to “{name}”"),
            cx,
        ),
    }
}

/// What a screen reader says of a card: what is seen on it.
pub fn describe(pack: &Pack, status: &str) -> SharedString {
    format!("{}, {status}", pack.name).into()
}
