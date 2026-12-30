//! What it says of a finished translation and its files.

use gpui::{App, SharedString};
use moru_frame::{
    Both, Word,
    words::{object, toward},
};

use super::{counted, fill};
use crate::{
    data::{MadeKind, Preset, Reason},
    figures::count,
};

/// 「47,692줄이 한국어가 됐어요」
pub fn became(lines: usize, to: &Both, cx: &App) -> SharedString {
    let word = Word(
        "{n}줄이 {to}{가} 됐어요",
        "{n} {n|line|lines} translated into {to}",
    );
    let to = to.say(cx);
    let subject = if object(&to) == "을" { "이" } else { "가" };
    let values = [("n", &*count(lines)), ("to", &to), ("가", subject)];
    fill(word, &values, cx)
}

pub const DONE_TITLE: Word = Word("번역이 끝났어요", "Translation finished");
pub const IS_IN_GAME: Word = Word("게임에 넣었어요", "Added to the game");
pub const IS_SAVED: Word = Word(
    "번역 파일을 이 컴퓨터에 저장했어요",
    "Translation files saved on this computer",
);
pub const RATE_ROSE: Word = Word("{to} {before}% → {now}%", "{to} {before}% → {now}%");
pub const TOOK: Word = Word("{time} 걸렸어요", "Took {time}");
pub const SPENT_IN_ALL: Word = Word("쓴 돈 {amount}", "Total spent: {amount}");
pub const ONLY_WITH_MOD: Word = Word(
    "모드 코드에 적힌 글 {n}줄도 번역했어요. 망치 모드를 넣으면 보여요.",
    "{n} {n|line|lines} built into the mods {n|is|are} translated too. Mangchi makes {n|it|them} visible in the game.",
);
pub const MANUAL_DATAPACK: Word = Word(
    "아직 월드가 없어 데이터팩은 못 넣었어요. 월드를 만든 뒤 되돌렸다가 다시 넣으면 들어가요.",
    "The data pack needs a world first. After creating one, undo the translation and add it again.",
);
pub const WERE_CHANGED: Word = Word(
    "고친 줄을 아직 게임에 넣지 않았어요",
    "Your edits aren’t in the game yet",
);

// --- What came of it, by numbers ---

pub const STAT_LINES: Word = Word("번역한 글", "Translated text");
pub const STAT_PICTURES: Word = Word("번역한 그림", "Images translated");
pub const STAT_REVIEWED: Word = Word("검수한 줄", "Lines reviewed");
pub const STAT_CORRECTED: Word = Word("고친 표현", "Phrases revised");
pub const STAT_LEFT: Word = Word("원문 유지", "Kept original");
pub const N_LINES: Word = Word("{n}줄", "{n} {n|line|lines}");
pub const N_PICTURES: Word = Word("{n}장", "{n} {n|image|images}");
pub const N_FIXES: Word = Word("{n}개", "{n}");

pub fn care(preset: Preset) -> Word {
    match preset {
        Preset::Quick => Word("빠르게", "Quick"),
        Preset::Balanced => Word("알맞게", "Balanced"),
        Preset::Best => Word("가장 좋게", "Best quality"),
    }
}

// --- Lines that stayed as they were, and what an AI can still do ---

/// So many lines are in the language they were in. `reason`: why, where that is the same for all of them.
pub fn left(lines: usize, reason: Option<Reason>, from: &Both, cx: &App) -> SharedString {
    let word = match reason {
        Some(Reason::Marks | Reason::Lines) => Word(
            "글자 색이나 줄바꿈 표시가 달라 {n}줄은 {from}{로} 남겼어요",
            "{n} {n|line|lines} stayed in {from} because colors or line breaks changed",
        ),
        Some(Reason::Length) => Word(
            "글이 칸에 다 들어가지 않아 {n}줄은 {from}{로} 남겼어요",
            "{n} {n|line|lines} stayed in {from} because the translation didn’t fit",
        ),
        Some(Reason::Name) => Word(
            "정해 둔 이름과 달라 {n}줄은 {from}{로} 남겼어요",
            "{n} {n|line|lines} stayed in {from} because names didn’t match your glossary",
        ),
        Some(Reason::Unchanged) => Word(
            "번역이 원문과 같아 {n}줄은 {from}{로} 남았어요",
            "{n} {n|line|lines} stayed in {from} because the translation matched the original",
        ),
        Some(Reason::NoAnswer) => Word(
            "AI가 답하지 않아 {n}줄은 {from}{로} 남았어요",
            "{n} {n|line|lines} stayed in {from} because the AI didn’t respond",
        ),
        _ => Word(
            "{n}줄은 {from}{로} 남았어요",
            "{n} {n|line|lines} stayed in {from}",
        ),
    };
    let from = from.say(cx);
    let values = [
        ("n", &*count(lines)),
        ("from", &from),
        ("로", toward(&from)),
    ];
    fill(word, &values, cx)
}

pub const PICTURES_LEFT: Word = Word(
    "그림 {n}장은 읽지 못했어요",
    "{n} {n|image|images} couldn’t be read",
);
pub const NOT_REVIEWED: Word = Word(
    "{n}줄은 아직 검수하지 않았어요",
    "{n} {n|line hasn’t|lines haven’t} been reviewed yet",
);
pub const NEVER_REVIEWED: Word = Word(
    "번역을 검수한 기록이 없어요",
    "There’s no record of a review",
);
pub const DO_AGAIN: Word = Word("다시 번역", "Translate again");
pub const HAVE_REVIEWED: Word = Word("한 번에 검수", "Review it all");
pub const RETRY_LEFT: Word = Word(
    "남은 {n}줄 다시 번역하기",
    "Translate the remaining {n} {n|line|lines} again",
);
pub const RETRY_SAYS_WHY: Word = Word(
    "게임에서 글이 깨지지 않도록 원문의 표시를 지켜 다시 번역해요",
    "Keep the original formatting so the text displays correctly",
);
pub fn read_pictures(pictures: usize, cx: &App) -> SharedString {
    let word = match pictures {
        1 => Word("그림 1장 다시 읽기", "Read the image again"),
        _ => Word("그림 {n}장 다시 읽기", "Read {n} images again"),
    };
    counted(word, "n", pictures, cx)
}

pub const READ_PICTURES_SAYS: Word = Word(
    "그림에서 놓친 글자를 다시 찾아 번역해요",
    "Look for text missed in {n|the image|the images} and translate it",
);
pub const REVIEW_REST: Word = Word(
    "남은 {n}줄 한 번에 검수하기",
    "Review all {n} remaining lines",
);
pub const REVIEW_REST_SAYS: Word = Word(
    "AI가 아직 검수하지 않은 줄만 읽고 어색한 표현을 고쳐요",
    "Have the AI revise only the lines it hasn’t reviewed yet",
);
pub const REVIEW_ALL: Word = Word("전체 한 번에 검수하기", "Review the whole translation");
pub const REVIEW_ALL_SAYS: Word = Word(
    "AI가 모든 줄을 읽고 어색한 표현을 고쳐요",
    "Have the AI read every line and revise awkward wording",
);
pub const RETRYING: Word = Word(
    "남은 {total}줄 다시 번역하기: {done}줄 했어요",
    "Translating the remaining {total} {total|line|lines} again: {done} done",
);
pub const RETRY_BEGINS: Word = Word(
    "남은 {n}줄 다시 번역하기: 번역하고 있어요",
    "Translating the remaining {n} {n|line|lines} again",
);
pub const RETRIED: Word = Word(
    "{n}줄을 다시 번역해 저장했어요",
    "{n} more {n|line|lines} translated",
);
pub const RETRIED_NONE: Word = Word(
    "다시 번역했지만 바뀐 줄이 없어요",
    "Tried again, but no line changed",
);
pub const COUNTS_PRICE: Word = Word("비용 계산 중", "Estimating cost");
pub const PRICE_AGAIN: Word = Word("비용 다시 계산하기", "Estimate again");

pub const START_ASK: Word = Word("이 작업을 시작할까요?", "Start this job?");
pub const START_IT: Word = Word("시작하기", "Start");
pub const PAID_BY_KEY: Word = Word(
    "내 API 키로 쓴 만큼 {name}에 직접 내요. 모루는 요금을 받지 않아요.",
    "{name} bills you directly for usage on your API key. You don’t pay moru.",
);
pub const PAID_BY_PLAN: Word = Word(
    "{name} 구독으로 번역해요. 추가 요금이 없어요.",
    "This uses your {name} plan. There’s no extra charge.",
);
pub const PAID_BY_NOBODY: Word = Word(
    "이 컴퓨터에서 번역해요. 무료예요.",
    "This runs on your computer. It’s free.",
);
pub const COMES_TO: Word = Word(
    "{price} 들어요. {cap}을 넘기 전에 멈춰요.",
    "Estimated cost: {price}. Stops before {cap}.",
);

// --- What there is to do ---

pub const PUT_IN: Word = Word("게임에 넣기", "Add to game");
pub const PUT_IN_AGAIN: Word = Word("다시 게임에 넣기", "Add to game again");
pub const SEND_FIXES: Word = Word("고친 줄 넣기", "Add your edits");
pub const TAKE_OUT: Word = Word("되돌리기", "Undo");
pub const OPEN_REVIEW: Word = Word("직접 고치기", "Edit text");
pub const OPEN_OUTPUT: Word = Word("결과 폴더 열기", "Open output folder");
pub const UPLOAD: Word = Word("moru.gg에 올리기", "Upload to moru.gg");
pub const UPLOADED: Word = Word("moru.gg에 올렸어요", "Uploaded to moru.gg");

// --- Where it isn't in the game ---

pub const NOT_IN_GAME: Word = Word(
    "번역은 끝났지만 게임에 넣지 못했어요",
    "Translation finished, but couldn’t be added to the game",
);
pub const GAME_IS_OPEN: Word = Word(
    "게임이 켜져 있어 파일을 바꾸지 않았어요. 게임을 끈 뒤 다시 넣어 주세요.",
    "The game is open. No files were changed. Close the game, then try again.",
);
pub const IS_ON_COMPUTER: Word = Word(
    "번역 파일은 이 컴퓨터에 있어요",
    "The translation is saved on this computer",
);
pub const TAKEN_OUT: Word = Word(
    "번역을 넣기 전으로 되돌렸어요",
    "Undid the translation in your game",
);
pub const TAKEN_OUT_IN_PART: Word = Word(
    "바뀐 파일을 빼고 되돌렸어요",
    "Undid the translation except in changed files",
);
pub fn kept_files(files: usize, cx: &App) -> SharedString {
    let word = match files {
        1 => Word(
            "번역을 넣은 뒤 바뀐 파일 1개는 그대로 뒀어요",
            "We kept one file that changed after the translation was added",
        ),
        _ => Word(
            "번역을 넣은 뒤 바뀐 파일 {n}개는 그대로 뒀어요",
            "We kept {n} files that changed after the translation was added",
        ),
    };
    counted(word, "n", files, cx)
}

pub const FOLDER_IS_GONE: Word = Word(
    "번역은 끝났지만 모드팩 폴더를 찾지 못했어요",
    "Translation finished, but the modpack folder is missing",
);
pub const IS_GAME_CLOSED: Word = Word(
    "게임이 꺼져 있는지 확인해 주세요",
    "Check if Minecraft is closed",
);
pub const IS_GAME_CLOSED_SAYS: Word = Word(
    "게임을 켠 채로 넣으면 다음에 번역이 안 보일 수 있어요",
    "If the game is open, translations may not show up next time",
);
pub const GAME_IS_CLOSED: Word = Word("꺼져 있어요. 게임에 넣기", "It’s closed. Add to game");
pub const IS_IN_USE: Word = Word("번역은 끝났어요", "Translation is ready");
pub const IS_IN_USE_SAYS: Word = Word(
    "다른 모루 창에서 이 번역을 쓰고 있어요. 그 창의 작업이 끝나면 알아서 게임에 넣을게요.",
    "Another moru window is using this translation. moru will add it to your game when that window finishes.",
);

// --- A modpack that came in one file ---

pub const TWO_FILES: Word = Word(
    "게임에 넣을 파일 두 개를 만들었어요",
    "Two files are ready for your game",
);
pub const ONE_FILE: Word = Word(
    "게임에 넣을 파일을 만들었어요",
    "A file is ready for your game",
);
pub const INTO_RESOURCE_PACKS: Word = Word(
    "resourcepacks 폴더에 넣고 게임에서 켜 주세요",
    "Put it in resourcepacks and enable it in the game",
);
pub const INTO_GAME_FOLDER: Word = Word(
    "모드팩의 게임 폴더에 압축을 풀어 주세요",
    "Extract it into the modpack’s game folder",
);

// --- moru.gg ---

pub const SHARE_ASK: Word = Word("moru.gg에 올릴까요?", "Upload to moru.gg?");
/// So few lines that they only go with another translation. What the page of one on moru.gg says, too.
pub const SUPPLEMENT: Word = Word(
    "보충 · 번역한 {n}줄",
    "Supplement · {n} translated {n|line|lines}",
);
pub const PART: Word = Word("번역한 {n}줄", "{n} translated {n|line|lines}");
pub const REST_IS_ON_SITE: Word = Word(
    "나머지 {n}줄은 moru.gg에 있어요",
    "The other {n} {n|line is|lines are} on moru.gg",
);
pub const REST_IS_ELSEWHERE: Word = Word(
    "게임에 이미 있던 번역 {n}줄은 빠져요",
    "{n} {n|line|lines} from another translation {n|isn’t|aren’t} included",
);
pub const REST_WAS_LEFT_OUT: Word = Word("번역하지 않은 {n}줄", "{n} not translated");
pub const REST_FAILED: Word = Word("번역하지 못한 {n}줄", "{n} failed");
pub const EVERYBODY_GETS_IT: Word = Word(
    "누구나 번역 파일을 받을 수 있어요",
    "Anyone can download the translation",
);
pub const WHAT_IS_PUBLIC: Word = Word(
    "모드팩 이름과 버전, 사용한 AI 이름도 공개돼요",
    "The modpack name, version and AI model will be public",
);
pub const WHAT_IS_PUBLIC_OF_MAP: Word = Word(
    "맵 이름과 버전, 사용한 AI 이름도 공개돼요",
    "The map name, version and AI model will be public",
);
pub const STAYS_FOREVER: Word = Word(
    "로그인하지 않고 올리면 나중에 지울 수 없어요",
    "If you upload without signing in, you can’t delete it later",
);
pub const CAN_BE_DELETED: Word = Word(
    "나중에 moru.gg에서 지울 수 있어요",
    "You can delete it on moru.gg later",
);
pub const WITHOUT_A_NAME: Word = Word("내 이름은 공개되지 않아요", "Your name won’t appear");
pub const UNDER_THIS_NAME: Word = Word(
    "moru.gg에 {name} 이름으로 올라가요",
    "Your name on moru.gg will be {name}",
);
/// As it is called on the page there.
pub const NOTE: Word = Word("업로더 기록", "Uploader’s notes");
pub const NO_NOTE: Word = Word("없음", "None");
pub const SIGN_IN_DISCORD: Word = Word("Discord로 로그인", "Sign in with Discord");
pub const SIGN_OUT: Word = Word("로그아웃", "Sign out");
pub const SIGNS_IN: Word = Word(
    "브라우저에서 Discord 로그인을 마쳐 주세요",
    "Finish signing in to Discord in your browser",
);
pub const NEXT_TIME: Word = Word(
    "다음부터 묻지 않고 올리기",
    "Upload future translations without asking",
);
pub const DONT_SHARE: Word = Word("올리지 않기", "Don’t upload");
pub const SHARE_IT: Word = Word("공개로 올리기", "Upload publicly");
pub const SHARES: Word = Word(
    "moru.gg에 번역을 올리고 있어요",
    "Uploading your translation to moru.gg",
);
pub const WHEN_ONLINE: Word = Word(
    "인터넷에 연결되면 바로 올려요",
    "Your upload will start when you’re back online",
);
pub const WHEN_SITE_IS_BACK: Word = Word(
    "moru.gg에 다시 연결되면 올려요",
    "Your upload will start when moru.gg responds",
);
pub const NOT_THERE_YET: Word = Word(
    "번역은 게임에 들어갔고 아직 moru.gg에는 올라가지 않았어요",
    "The translation is in your game, but not yet on moru.gg",
);
pub const ONLY_HERE_YET: Word = Word(
    "번역은 이 컴퓨터에 있고 아직 moru.gg에는 올라가지 않았어요",
    "The translation is on this computer, but not yet on moru.gg",
);
pub const NOT_SHARED: Word = Word(
    "아직 moru.gg에 올리지 않았어요",
    "The translation isn’t on moru.gg yet",
);
pub const SKIP_SHARING: Word = Word("이번에는 올리지 않기", "Skip this upload");
pub const IS_SHARED: Word = Word(
    "moru.gg에 번역을 올렸어요",
    "Your translation is on moru.gg",
);
pub const COPY_LINK: Word = Word("주소 복사하기", "Copy link");
pub const LINK_COPIED: Word = Word("주소를 복사했어요", "Link copied");
pub const OPEN_LINK: Word = Word("열기", "Open");
pub const WHOSE_IS_IT: Word = Word(
    "어떤 모드팩의 번역인가요?",
    "Which modpack did you translate?",
);
pub const WHICH_MAP: Word = Word("어떤 맵의 번역인가요?", "Which map did you translate?");
pub const PACK_NAME: Word = Word("모드팩 이름", "Modpack name");
pub const MAP_NAME: Word = Word("맵 이름", "Map name");
pub const NAME_HINT: Word = Word("예: Hollow Era II", "e.g. Hollow Era II");
pub const LOOK_AT_UPLOAD: Word = Word("올릴 내용 확인하기", "Review upload");
pub const FIXES_NOT_SHARED: Word = Word(
    "고친 줄은 아직 moru.gg에 없어요",
    "Your edits aren’t on moru.gg yet",
);
pub const SHARE_FIXES: Word = Word("고친 줄도 올리기", "Upload your edits");

// --- Its files ---

pub const EXPORT: Word = Word("번역 파일 내보내기", "Export translation");
pub const WITH_MOD: Word = Word(
    "망치 모드가 있으면 이 파일만 써요",
    "With Mangchi, use just this file",
);
pub const WITHOUT_MOD: Word = Word(
    "망치 모드가 없으면 두 파일을 함께 써요",
    "Without Mangchi, use both files",
);
pub const WITHOUT_MOD_ONE: Word = Word(
    "망치 모드가 없으면 이 파일을 써요",
    "Without Mangchi, use this file",
);
pub const READING_FILES: Word = Word("파일 목록을 불러오고 있어요", "Loading the file list");
pub const NO_FILES: Word = Word("목록에 파일이 없어요", "There are no files to show");
/// `files`: those that have the translation in them.
pub fn always_together(files: usize, cx: &App) -> SharedString {
    let word = match files {
        1 => Word(
            "번역 파일과 기록을 항상 함께 내보내요",
            "Every export includes the translation file and a reuse record",
        ),
        2 => Word(
            "번역 파일 두 개와 기록을 항상 함께 내보내요",
            "Every export includes two translation files and a reuse record",
        ),
        _ => Word(
            "번역 파일 세 개와 기록을 항상 함께 내보내요",
            "Every export includes three translation files and a reuse record",
        ),
    };
    word.say(cx)
}

pub const BILINGUAL: Word = Word(
    "원문과 번역을 함께 보는 파일",
    "Files with original and translated text",
);
pub const PER_MOD: Word = Word(
    "모드마다 리소스팩 따로 만들기",
    "Separate resource packs for each mod",
);
pub const SAVE_FILES: Word = Word("폴더 고르고 내보내기", "Choose folder and export");
pub const SAVING_FILES: Word = Word("번역 파일을 내보내고 있어요", "Exporting translation files");
pub const HELD: Word = Word("다른 작업이 끝나면 내보내기", "Waiting for another task");

/// What one of the files is.
pub fn made(kind: MadeKind) -> Word {
    match kind {
        MadeKind::ResourcePack | MadeKind::ResourcePackBilingual => {
            Word("리소스팩", "Resource pack")
        }
        MadeKind::Overrides | MadeKind::OverridesBilingual => Word(
            "기존 파일 대신 쓸 번역 파일",
            "Translated replacement files",
        ),
        MadeKind::Mangchi => Word("망치 모드용 번역", "Translation for Mangchi"),
        MadeKind::MoruLock => Word(
            "번역을 다시 쓰기 위한 기록",
            "Record for reusing translations",
        ),
        MadeKind::ModPack => PER_MOD,
    }
}

// --- A map ---

pub const DONE_NO_COPY: Word = Word(
    "번역은 끝났지만 맵 사본을 만들지 못했어요",
    "Translated, but could not create map copy",
);
pub const DONE_NO_PACK: Word = Word(
    "번역은 끝났지만 리소스팩을 만들지 못했어요",
    "Translated, but could not build the resource pack",
);
pub const MAP_IS_GONE: Word = Word(
    "번역은 끝났지만 맵을 찾지 못했어요",
    "Translated, but the map is missing",
);
pub const NOT_SENT: Word = Word(
    "고친 줄을 아직 반영하지 않았어요",
    "Edited lines not applied yet",
);
pub const PREVIEW: Word = Word("번역 미리보기", "Sample lines");
pub const AI_IS_BLIND: Word = Word("지금 AI는 그림을 못 봐요", "This AI can’t see pictures");
pub const CHANGE_AI: Word = Word("AI 바꾸기", "Change AI");
pub const OPEN_SITE: Word = Word("moru.gg 열기", "Open moru.gg");
pub const TAKEN: Word = Word(
    "moru.gg에서 받은 번역이에요",
    "This translation came from moru.gg",
);

/// Why lines stayed as they were.
pub fn reason(reason: Reason) -> Word {
    match reason {
        Reason::NoAnswer => Word(
            "번역에 쓸 답을 받지 못했어요",
            "We didn’t get a usable reply from the AI",
        ),
        Reason::Limit => Word(
            "AI 사용 한도를 다 썼어요",
            "You’ve reached the AI usage limit",
        ),
        Reason::Credit => Word("AI에 충전한 돈을 다 썼어요", "Your AI balance has run out"),
        Reason::Account => Word(
            "AI 서비스가 이 계정을 거절했어요",
            "The AI service didn’t accept this account",
        ),
        Reason::Unchanged => Word(
            "번역이 원문과 같아요",
            "The translation matches the original text",
        ),
        Reason::Name => Word(
            "정해 둔 이름과 달라요",
            "This name differs from the one chosen earlier",
        ),
        Reason::Length => Word(
            "글이 길어서 다 들어가지 않아요",
            "The text is too long to fit",
        ),
        Reason::Lines => Word(
            "원문과 줄 수가 달라요",
            "The line count differs from the original",
        ),
        Reason::Marks => Word(
            "%s 같은 표시나 글자 꾸밈이 원문과 달라요",
            "Placeholders or text styles differ from the original",
        ),
        Reason::Place => Word(
            "이 자리에는 쓸 수 없는 번역이에요",
            "This translation won’t work here",
        ),
        Reason::SourceChanged => Word("그사이 원문이 바뀌었어요", "The source changed"),
        Reason::Other => Word(
            "번역이 규칙에 맞지 않아요",
            "The translation doesn’t follow the rules",
        ),
    }
}
