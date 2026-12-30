//! What the lists of all translations and of all terms say.

use std::time::SystemTime;

use gpui::{App, SharedString};
use moru_frame::{
    Word, is_korean, lasting,
    words::{object, toward},
};

use super::{
    CHOSEN_ONLY, PAUSING, TIME_LEFT, counted, fill, from_into, game_language, kind, standing,
    trouble,
};
use crate::{
    data::{Extent, Job, Kind, Span, Status, Stopping, Trouble, Wait},
    figures::count,
};

pub const FIND: Word = Word("목록에서 찾기", "Search this list");
pub const SEE_PACKS: Word = Word("내 모드팩 보기", "View my modpacks");

// --- 작업 ---

pub const UNDER_WAY: Word = Word("지금 하는 일", "In progress");
pub const JUST_NOW: Word = Word("방금", "Just now");
pub const PAST: Word = Word("지난 작업", "Past jobs");
pub const PAUSE_IT: Word = Word("잠시 멈추기", "Pause");
pub const FOLLOW: Word = Word("진행 상황 보기", "View progress");
pub const RESULT: Word = Word("결과 보기", "View result");
pub const EDIT_TEXT: Word = Word("직접 고치기", "Edit text");
pub const VIEW_TEXT: Word = Word("번역문 보기", "View text");
pub const DELETE_JOB: Word = Word("작업 지우기", "Delete job");
pub const ADDED: Word = Word("게임에 넣었어요", "Added to game");
pub const SAVED_HERE: Word = Word("이 컴퓨터에 저장했어요", "Saved on this computer");
pub const UPLOADED: Word = Word("moru.gg에 올렸어요", "Uploaded to moru.gg");
pub const RESOURCE_PACK: Word = Word("리소스팩", "Resource pack");
pub const NO_JOBS: Word = Word("아직 번역한 모드팩이 없어요", "No translations yet");
pub const NO_JOBS_IS: Word = Word(
    "내 모드팩에서 번역하기를 누르면 여기에 진행 상황이 보여요",
    "Choose Translate on a modpack to track its progress here",
);

const SIGNED_OUT: Word = Word("로그인이 풀렸어요", "Signed out");
/// The same of an AI that is paid by a key.
const KEY_REFUSED: Word = Word(
    "AI가 API 키를 받지 않아요",
    "The AI didn’t accept your API key",
);
const NEXT: Word = Word(
    "앞의 번역이 끝나면 시작해요",
    "Starts after the current job",
);
const AFTER_LIMIT: Word = Word(
    "AI 사용 한도가 풀리는 {time} 뒤에 이어서 번역해요",
    "Translation resumes in {time} when your AI allowance resets",
);
const TRANSLATING_AT: Word = Word("번역 중 {n}%", "Translating {n}%");
const PAUSED_AT: Word = Word("번역 잠시 멈춤 {n}%", "Translation paused at {n}%");
const STAYED: Word = Word(
    "{n}줄은 {from}{to} 남았어요",
    "{n} {n|line|lines} still in {from}",
);

/// How it stands with one that isn't through, and how long it still takes.
pub fn far(job: &Job, now: SystemTime, cx: &App) -> SharedString {
    if job.stopping == Some(Stopping::Pause) {
        return PAUSING.say(cx);
    }
    let percent = job.progress.map(|done| ((done * 100.) as u8).to_string());
    let at = |word, percent: &str| fill(word, &[("n", percent)], cx);
    match (job.status, percent, job.need, job.waits) {
        (Status::Needs, _, Some(Trouble::SignIn), _) => match job.signs_in {
            true => SIGNED_OUT.say(cx),
            false => KEY_REFUSED.say(cx),
        },
        (Status::Needs, _, Some(need), _) => trouble(need).0.say(cx),
        (Status::Queued, ..) => NEXT.say(cx),
        (Status::Waiting, _, _, Some(Wait::Limit)) if job.until.is_some() => {
            let left = job.until.and_then(|until| until.duration_since(now).ok());
            let minutes = left.unwrap_or_default().as_secs().div_ceil(60).max(1);
            let time = lasting(minutes as u32 * 60, cx);
            fill(AFTER_LIMIT, &[("time", &time)], cx)
        }
        (Status::Running, Some(percent), ..) => {
            let far = at(TRANSLATING_AT, &percent);
            let Some(Span(_, minutes)) = job.minutes_left else {
                return far;
            };
            let time = lasting(minutes.ceil().max(1.) as u32 * 60, cx);
            format!("{far} {}", fill(TIME_LEFT, &[("time", &time)], cx)).into()
        }
        (Status::Paused, Some(percent), ..) => at(PAUSED_AT, &percent),
        _ => standing(job.status, job.need, job.waits, job.hold).say(cx),
    }
}

/// Where what came of it is, or that nothing did.
pub fn ended(job: &Job, cx: &App) -> SharedString {
    match job.status {
        Status::Done if job.applied => ADDED.say(cx),
        Status::Done => SAVED_HERE.say(cx),
        status => standing(status, None, None, None).say(cx),
    }
}

/// 「12줄은 영어로 남았어요」
pub fn stayed(left: usize, source: &str, cx: &App) -> SharedString {
    let from = game_language(source, cx);
    let values = [
        ("n", count(left)),
        ("to", toward(&from).to_owned()),
        ("from", from.to_string()),
    ];
    let values = values
        .each_ref()
        .map(|(name, value)| (*name, value.as_str()));
    fill(STAYED, &values, cx)
}

/// What it is a translation of: 「퀘스트, 영어 → 한국어」.
pub fn of(job: &Job, cx: &App) -> SharedString {
    let what = match &job.extent {
        _ if job.pack.map => Some(MAP.say(cx)),
        Extent::All => Some(ALL_LINES.say(cx)),
        Extent::Chosen => Some(CHOSEN_ONLY.say(cx)),
        Extent::Kinds(kinds) => kinds_of(kinds, cx),
    };
    let (source, target) = &job.languages;
    let languages = from_into(source, target, cx);
    match what {
        Some(what) => format!("{what}, {languages}").into(),
        None => languages,
    }
}

const MAP: Word = Word("맵", "Map");
const ALL_LINES: Word = Word("남은 글 전부", "All lines");

/// More than two of them nobody would read.
fn kinds_of(kinds: &[Kind], cx: &App) -> Option<SharedString> {
    match kinds {
        [] => None,
        [one] => Some(kind(*one).say(cx)),
        [one, other] => {
            let (one, other) = (kind(*one).say(cx), kind(*other).say(cx));
            Some(format!("{one}, {other}").into())
        }
        _ => Some(CHOSEN_ONLY.say(cx)),
    }
}

// --- Deleting one ---

pub const FILES_GO_TOO: Word = Word(
    "번역 파일도 함께 지워져요",
    "This also deletes the translation files",
);
pub const LINES_STAY: Word = Word(
    "AI가 번역한 줄은 남겨 둬요. 다시 번역할 때 대부분의 줄은 요금이 들지 않아요.",
    "Saved AI translations can be reused. Most lines won’t cost anything to translate again.",
);
pub const IS_IN_GAME: Word = Word(
    "이 번역은 게임에 들어 있어요",
    "This translation is in the game",
);
pub const TAKE_OUT_FIRST: Word = Word(
    "게임에서 번역을 먼저 빼야 작업을 지울 수 있어요",
    "Remove the translation from the game before deleting this job",
);
pub const TAKE_IT_OUT: Word = Word("게임에서 번역 빼기", "Remove from game");
pub const QUIT_FIRST: Word = Word(
    "게임을 끄면 번역을 뺄 수 있어요",
    "You can remove the translation after you quit the game",
);
const DELETE_WHICH: Word = Word(
    "{name} 번역 작업을 지울까요?",
    "Delete the translation job for {name}?",
);
const LINES_GO_TOO: Word = Word(
    "번역 파일과 직접 고친 {n}줄도 함께 지워져요",
    "This also deletes the translation files and the {n} lines you edited",
);
const LINE_GOES_TOO: Word = Word(
    "번역 파일과 직접 고친 1줄도 함께 지워져요",
    "This also deletes the translation files and the line you edited",
);
const COMES_BACK: Word = Word(
    "{n}일 동안 설정에서 되돌릴 수 있어요",
    "You can restore it in Settings for {n} days",
);

pub fn delete_which(name: &str, cx: &App) -> SharedString {
    fill(DELETE_WHICH, &[("name", name)], cx)
}

/// What goes with a translation of which somebody wrote so many lines himself.
pub fn goes_too(by_hand: usize, cx: &App) -> SharedString {
    match by_hand {
        0 => FILES_GO_TOO.say(cx),
        1 => LINE_GOES_TOO.say(cx),
        lines => counted(LINES_GO_TOO, "n", lines, cx),
    }
}

pub fn comes_back(days: usize, cx: &App) -> SharedString {
    counted(COMES_BACK, "n", days, cx)
}

// --- 검수 ---

pub const EDIT_FREE: Word = Word(
    "게임을 켜지 않고 무료로 글을 고쳐요",
    "Edit text for free without opening the game",
);
/// Where a map is among them.
pub const EDIT_AND_SEE_FREE: Word = Word(
    "게임을 켜지 않고 무료로 글을 고치거나 잘리는지 봐요",
    "Edit and preview text for free without opening the game",
);
pub const SEE_FIT: Word = Word("글이 잘리는지 보기", "Preview text fit");
pub const TO_CHECK: Word = Word("확인할 {n}줄", "{n} {n|line|lines} to check");
pub const EDITED: Word = Word("고친 글 {n}줄", "{n} {n|line|lines} edited");
pub const EDITED_PICTURES: Word = Word("그림 {n}장", "{n} {n|image|images}");
pub const NOTHING_TO_READ: Word = Word("지금은 읽어 볼 글이 없어요", "Nothing to review");

/// 「번역이 끝나면 여기서 한국어를 읽고 고칠 수 있어요」
pub fn read_here(language: &str, cx: &App) -> SharedString {
    let language = game_language(language, cx);
    match is_korean(cx) {
        true => {
            let object = object(&language);
            format!("번역이 끝나면 여기서 {language}{object} 읽고 고칠 수 있어요")
        }
        false => {
            format!("You can read and edit {language} text here after a translation finishes")
        }
    }
    .into()
}

// --- 용어집 ---

pub const TERMS_ARE: Word = Word(
    "이름을 정해 두면 다음 번역부터 같은 이름을 써요",
    "Save a name here to use it consistently in future translations",
);
pub const ORIGINAL_NAME: Word = Word("원문 이름", "Original name");
pub const USE_IN: Word = Word("쓸 모드팩", "Use in");
pub const ALL_PACKS: Word = Word("모든 모드팩", "All modpacks");
pub const ADD_TERM: Word = Word("용어 추가하기", "Add term");
pub const EDIT_NAME: Word = Word("이름 고치기", "Edit translation");
pub const SAVE_NAME: Word = Word("저장하기", "Save");
pub const REMOVE: Word = Word("지우기", "Remove");
pub const YOURS: Word = Word("직접 정했어요", "Your choice");
pub const FOUND: Word = Word("게임에서 찾았어요", "From the game");
pub const USE_THIS_NAME: Word = Word("이 이름으로 바꾸기", "Use this name");
pub const SAME_TERM: Word = Word(
    "같은 이름이 있어요. 목록에서 고쳐 주세요.",
    "That name already exists. Edit the entry below.",
);
pub const NO_TERMS: Word = Word("아직 정해 둔 이름이 없어요", "Your glossary is empty");
pub const UNREADABLE: Word = Word("용어집을 열지 못했어요", "We couldn’t open your glossary");
const ON_SITE: Word = Word("moru.gg에서는 {name}", "{name} on moru.gg");
const NAME_IN: Word = Word("{language} 이름", "{language} name");
const NO_TERMS_ARE: Word = Word(
    "원문과 {language} 이름을 적어 두면 다음 번역부터 써요",
    "Save a name and its {language} translation to use it next time",
);

/// 「한국어 이름」
pub fn name_in(language: &str, cx: &App) -> SharedString {
    fill(NAME_IN, &[("language", &game_language(language, cx))], cx)
}

pub fn no_terms_are(language: &str, cx: &App) -> SharedString {
    let language = game_language(language, cx);
    fill(NO_TERMS_ARE, &[("language", &language)], cx)
}

/// 「moru.gg에서는 에테르 결계」
pub fn on_site(name: &str, cx: &App) -> SharedString {
    fill(ON_SITE, &[("name", name)], cx)
}
