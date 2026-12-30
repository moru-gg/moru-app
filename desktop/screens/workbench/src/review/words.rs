//! What the review says.

use moru_frame::Word;

use crate::data::{
    Fault,
    review::{Row, RowStatus},
};

// --- The views ---

pub const REVIEW: Word = Word("검수", "Review");
pub const ATTENTION: Word = Word("확인할 줄", "Lines to check");
pub const ALL_LINES: Word = Word("전체 표", "All lines");
pub const MAP_SCENES: Word = Word("맵 장면", "Map scenes");
pub const PICTURES: Word = Word("그림", "Pictures");
pub const EDITS_ARE_FREE: Word = Word(
    "직접 고치는 동안 AI 요금은 들지 않아요",
    "Manual edits don’t use AI or cost money",
);
pub const READING: Word = Word("검수할 줄을 불러오고 있어요", "Loading lines to review");
pub const PREPARING: Word = Word("바뀔 내용을 확인하고 있어요", "Checking your edits");
pub const SAVING: Word = Word("고친 내용을 저장하고 있어요", "Saving your edits");
pub const NOT_DONE: Word = Word("작업을 마치지 못했어요", "We couldn’t finish this step");
pub const NOTHING_FITS: Word = Word("조건에 맞는 줄이 없어요", "No lines match your filters");
pub const READ_AGAIN: Word = Word("새로고침", "Refresh");

// --- Finding and choosing ---

pub const ALL: Word = Word("모두", "All");
pub const FAILED: Word = Word("원문으로 남은 줄", "Untranslated");
pub const WARNING: Word = Word("살펴볼 번역", "Needs review");
pub const EDITED: Word = Word("고친 줄", "Edited");
pub const ALL_FILES: Word = Word("모든 파일과 모드", "All files and mods");
pub const ALL_KINDS: Word = Word("모든 종류", "All kinds");
pub const SEARCH: Word = Word(
    "원문, 번역, 줄 ID 찾기",
    "Search original, translation or ID",
);
pub const ROWS: Word = Word("{n}줄", "{n} {n|line|lines}");
pub const SELECTED: Word = Word("선택", "Selected");
pub const SELECT_SHOWN: Word = Word("거른 줄 모두 고르기", "Select all filtered lines");
pub const CLEAR: Word = Word("선택 해제", "Clear selection");
pub const SOURCE: Word = Word("원문", "Original");
pub const TARGET: Word = Word("번역문", "Translation");

// --- What can be done ---

pub const REPLACE_ALL: Word = Word("찾아 바꾸기", "Find and replace");
pub const REPLACE_TERM: Word = Word("용어로 바꾸기", "Use glossary");
pub const UNIFY: Word = Word("이름 하나로 맞추기", "Unify names");
pub const RETRANSLATE: Word = Word("다시 번역", "Translate again");
pub const APPROVE: Word = Word("검수한 줄로 표시", "Mark reviewed");
pub const EDIT: Word = Word("고치기", "Edit");
pub const PREVIEW: Word = Word("미리보기", "Preview");
pub const APPLY: Word = Word("선택한 줄 저장", "Save selected");
pub const APPLY_ONE: Word = Word("저장하기", "Save");
pub const APPLY_LINES: Word = Word("{n}줄 저장하기", "Save {n} {n|line|lines}");
pub const KEEP_SOURCE: Word = Word("원문으로 두기", "Keep original");
pub const KEEP_AS_IS: Word = Word("이대로 두기", "Keep as is");
pub const EDIT_LINE: Word = Word("고치기", "Edit");
pub const SAVE_NEXT: Word = Word("저장하고 다음 줄로", "Save and continue");
pub const SKIP: Word = Word("건너뛰기", "Skip");
pub const TYPE_IT: Word = Word("직접 쓰기", "Write it");
pub const PRICE_FAILED: Word = Word("비용을 계산하지 못했어요", "We couldn’t estimate the cost");
pub const UNDONE: Word = Word("되돌렸어요", "Undone");
pub const SAVED: Word = Word("저장했어요", "Saved");
pub const BLOCKED: Word = Word("저장 전에 고칠 줄", "Fix before saving");
/// The same said of one line, when nobody knows what is wrong with it.
pub const NOT_SAVED: Word = Word(
    "고친 내용을 저장하지 못했어요",
    "We couldn’t save your changes",
);
/// Lines that were translated again, and got nothing they could take.
pub const NOT_RENEWED: Word = Word("새 번역이 없는 줄", "No new translation");
/// What was typed into a line, and not saved yet.
pub const DROP_EDITS: Word = Word("고친 내용 버리기", "Discard changes");
pub const NO_CHANGES: Word = Word("바뀔 줄이 없어요", "No lines would change");
pub const MORE: Word = Word("더 보기", "Show more");
pub const MATCHES: Word = Word("찾은 곳", "Matches");
pub const FIND: Word = Word("찾을 말", "Find");
pub const REPLACE: Word = Word("바꿀 말", "Replace with");
pub const EVERYWHERE: Word = Word("모든 줄", "All lines");
pub const PREPARE: Word = Word("미리보기", "Preview");
pub const GLOSSARY: Word = Word("용어집", "Glossary");
pub const FIND_TERM: Word = Word("용어 찾기", "Find a term");
pub const NO_TERMS: Word = Word("맞는 용어가 없어요", "No terms match");
pub const PICK_TERM: Word = Word("용어집에서 고르기", "Choose a glossary term");
pub const KEEP: Word = Word("그대로 두기", "Keep as is");
pub const NO_NAMES: Word = Word(
    "여러 가지로 번역한 이름이 없어요",
    "Each name has just one translation",
);
pub const RETRANSLATING: Word = Word("다시 번역하고 있어요", "Translating again");
pub const STOP: Word = Word("그만두기", "Stop");
pub const STOPPING: Word = Word("그만두는 중", "Stopping");
pub const MODEL_SWITCHED: Word = Word("바뀐 AI", "Backup AI");
pub const NO_MODEL: Word = Word("아직 고른 AI가 없어요", "No AI selected yet");
pub const ELAPSED: Word = Word("걸린 시간", "Time so far");

// --- One line ---

pub const PREVIOUS_LINE: Word = Word("이전 줄", "Previous line");
pub const NEXT_LINE: Word = Word("다음 줄", "Next line");
pub const PREVIOUS: Word = Word("이전", "Previous");
pub const NEXT: Word = Word("다음", "Next");
pub const ALL_CHECKED: Word = Word(
    "확인할 줄을 모두 살펴봤어요",
    "You’ve checked every line needing a look",
);
pub const ALL_CHECKED_MORE: Word = Word(
    "전체 표에서 나머지 줄도 볼 수 있어요",
    "Open All lines to see the rest of the translation",
);

// --- Beside the lines ---

pub const TERMS: Word = Word("용어", "Terms");
pub const FIXES: Word = Word("다듬은 줄", "AI fixes");
pub const HISTORY: Word = Word("기록", "History");
pub const UNDO_HISTORY: Word = Word("되돌리기 기록", "Edit history");
pub const MATCHED_TERMS: Word = Word("이 줄의 용어", "Terms in this line");
pub const NO_FIXES: Word = Word("AI가 다듬은 줄이 없어요", "The AI didn’t fix any lines");
pub const NOTHING_FOR_AI: Word = Word(
    "AI가 검수할 줄이 남지 않았어요",
    "There are no lines left for the AI to review",
);
pub const NO_HISTORY: Word = Word(
    "아직 고쳐서 저장한 줄이 없어요",
    "You haven’t saved any edits yet",
);

// --- Looks ---

pub const LOOK_LOADING: Word = Word(
    "게임에서 보일 모습을 불러오고 있어요",
    "Loading the in-game preview",
);
pub const READING_MAP: Word = Word("맵을 읽고 있어요", "Reading the map");
pub const PLACES: Word = Word("{n}곳", "{n} {n|place|places}");
pub const PLACE_BEFORE: Word = Word("이전 위치", "Previous place");
pub const PLACE_AFTER: Word = Word("다음 위치", "Next place");
pub const NO_SCENES: Word = Word(
    "보여 줄 맵 장면이 없어요",
    "There are no map scenes to show",
);
pub const PICTURE_NUMBER: Word = Word("그림 {n}", "Picture {n}");
pub const NO_PICTURES: Word = Word(
    "글자가 있는 그림이 없어요",
    "There are no pictures with text",
);
pub const NEEDS_ATTENTION: Word = Word("확인할 곳", "To check");
pub const TYPE_TRANSLATION: Word = Word("번역을 적어 주세요", "Enter a translation");
pub const IN_GAME_VALUE: Word = Word("게임이 채우는 값", "Filled by the game");

/// How it stands with a line.
pub fn state(row: &Row) -> Word {
    match row.status {
        _ if row.is_left_drawn() => DRAWN_STAYS,
        RowStatus::Passed => Word("번역했어요", "Translated"),
        RowStatus::Warning => WARNING,
        RowStatus::Failed => Word(
            "이 줄은 게임에서 원문으로 보여요",
            "The game will show the original text for this line",
        ),
        RowStatus::TmHit => Word("저장해 둔 번역을 썼어요", "Used a saved translation"),
        RowStatus::PreviousVersion => {
            Word("이전 버전의 번역을 썼어요", "From the previous version")
        }
        RowStatus::Skipped if row.text.is_none() => {
            Word("moru.gg 번역이 나와요", "Shown from moru.gg")
        }
        RowStatus::Skipped => Word("건너뛰었어요", "Skipped"),
        RowStatus::Pending => Word("차례를 기다리고 있어요", "Waiting in line"),
    }
}

/// What the reviewers of the job put right, said at the head of its lines.
pub fn fault(fault: Fault) -> Word {
    match fault {
        Fault::Format => Word("%s 같은 표시와 글자 꾸밈", "Placeholders and text styles"),
        Fault::Terminology => Word("용어", "Terms"),
        Fault::Style => Word("말투", "Tone"),
        Fault::Translation => Word("뜻", "Meaning"),
    }
}

// --- What speaks against a line ---

pub const MISSING: Word = Word("번역이 비어 있어요", "The translation is empty");
pub const SAME_AS_SOURCE: Word = Word(
    "번역이 원문과 같아요",
    "The translation matches the original text",
);
pub const LENGTH: Word = Word("원문과 비교한 길이", "Length compared with the original");
pub const PLACEHOLDER: Word = Word("%s 같은 표시", "Placeholder");
pub const CODES: Word = Word("글자 꾸밈 표시", "Style code");
pub const DROPPED_ONCE: Word = Word("{what} 표시가 한 번 빠졌어요", "{what} is missing");
pub const DROPPED: Word = Word(
    "{what} 표시가 {n}번 빠졌어요",
    "{what} is missing ({n} times)",
);
pub const EXTRA_ONCE: Word = Word(
    "{what} 표시가 한 번 더 들어갔어요",
    "{what} appears once too often",
);
pub const EXTRA: Word = Word(
    "{what} 표시가 {n}번 더 들어갔어요",
    "{what} appears {n} extra times",
);
pub const TOO_MANY: Word = Word(
    "%s 같은 표시가 더 들어갔어요",
    "There are extra placeholders",
);
pub const ORDER: Word = Word(
    "%s 같은 표시의 순서가 바뀌었어요",
    "Placeholders are out of order",
);
pub const DIFFERS: Word = Word(
    "%s 같은 표시가 원문과 달라요",
    "Placeholders differ from the original",
);
pub const NO_ANSWER: Word = Word("AI가 답하지 않았어요", "The AI didn’t reply");
pub const UNAVAILABLE: Word = Word("AI에 연결하지 못했어요", "We couldn’t connect to the AI");
pub const QUOTA: Word = Word(
    "AI 사용 한도를 다 썼어요",
    "You’ve reached the AI usage limit",
);
pub const CREDIT: Word = Word("AI에 충전한 돈을 다 썼어요", "Your AI balance has run out");
pub const ACCOUNT: Word = Word(
    "AI 로그인이나 API 키를 확인해 주세요",
    "Check your AI sign-in or API key",
);
pub const UNREADABLE: Word = Word(
    "AI가 보낸 답을 쓸 수 없었어요",
    "We couldn’t use the AI’s reply",
);
pub const STOPPED: Word = Word(
    "AI에 보낸 요청을 멈췄어요",
    "The request to the AI was stopped",
);
pub const TIMED_OUT: Word = Word("AI가 제때 답하지 않았어요", "The AI didn’t reply in time");
pub const LITERAL: Word = Word("번역할 글이 없어요", "There’s no text to translate");
pub const BUSY_JOB: Word = Word(
    "다른 작업이 끝난 뒤 다시 해 주세요",
    "Try again when the other task finishes",
);
pub const TOO_LARGE: Word = Word(
    "AI에 한 번에 보내기엔 이 줄이 너무 길어요",
    "This line is too long to send to the AI at once",
);
pub const STALE: Word = Word(
    "그사이 이 줄이 바뀌었어요. 미리보기를 다시 열어 주세요.",
    "This line changed. Preview the changes again.",
);
pub const SOURCE_CHANGED: Word = Word(
    "원문이 바뀌었거나 사라졌어요",
    "The original text changed or is missing",
);
pub const TOO_LONG: Word = Word("글을 줄여 주세요", "Shorten the text");
pub const READS_AS_CODE: Word = Word(
    "게임이 이 글을 코드로 읽어요",
    "The game reads this as code, not text",
);
pub const ONE_LINE: Word = Word("한 줄로 써 주세요", "Keep the text on one line");
pub const MAP_SIGN: Word = Word(
    "표지판에 다 들어가지 않아요",
    "The text doesn’t fit on the sign",
);
pub const MAP_HANGING_SIGN: Word = Word(
    "매다는 표지판에 다 들어가지 않아요",
    "The text doesn’t fit on the hanging sign",
);
pub const MAP_PAGE: Word = Word(
    "책 한 쪽에 다 들어가지 않아요",
    "The text doesn’t fit on one page",
);
pub const MAP_LINES: Word = Word(
    "빈 줄까지 원문처럼 {n}줄로 맞춰 주세요",
    "Match the original {n} {n|line|lines}, including blank lines",
);
pub const MAP_ORDER: Word = Word(
    "꾸민 글과 값의 순서를 원문에 맞춰 주세요",
    "Keep styled text and values in their original order",
);
pub const MAP_MARKS: Word = Word(
    "꾸밈 표시와 값을 원래 줄에 한 번씩 넣어 주세요",
    "Keep each style mark and value once on its original line",
);
pub const MAP_PLACE: Word = Word(
    "이 값 옆은 원문처럼 비워 주세요",
    "Leave the space beside this value empty, as in the original",
);
pub const MAP_EVENT: Word = Word(
    "누를 수 있는 부분에 글이 없어요",
    "The clickable part has no text",
);
pub const MAP_ID: Word = Word(
    "함수나 파일 이름은 원문대로 써 주세요",
    "Keep the original function or file name",
);
pub const MAP_PICTURE: Word = Word(
    "맵 글꼴의 그림 문자가 빠졌거나 더 들어갔어요",
    "A symbol from the map’s font is missing or was added",
);
pub const MAP_SELECTOR: Word = Word(
    "@p처럼 대상을 고르는 표시는 그대로 두세요",
    "Keep target selectors like @p as they are",
);
pub const MAP_SAME_NAME: Word = Word(
    "명령어가 구별할 수 있게 서로 다른 이름을 써 주세요",
    "Use different names so commands can tell them apart",
);
pub const MAP_UNWRITABLE: Word = Word(
    "이 번역을 쓸 수 없는 곳이 있어요",
    "This translation won’t work everywhere the text appears",
);
pub const UNEVEN: Word = Word(
    "다른 곳에선 이렇게 번역했어요",
    "Here’s how it’s translated elsewhere",
);
pub const UNTRANSLATED: Word = Word(
    "원문이 그대로 남았어요",
    "This part is still in the original language",
);
pub const SCRIPT: Word = Word(
    "다른 언어의 글자가 섞여 있어요",
    "Some characters are from another language",
);
pub const VALUE: Word = Word(
    "숫자나 값이 빠졌거나 바뀌었어요",
    "A number or value is missing or has changed",
);
pub const SHORT: Word = Word(
    "원문보다 훨씬 짧아요",
    "The translation is much shorter than the original",
);
pub const LONG: Word = Word(
    "원문보다 훨씬 길어요",
    "The translation is much longer than the original",
);
pub const REPEATED: Word = Word("같은 말이 겹쳐 있어요", "This is repeated");
pub const REGISTER: Word = Word(
    "한 줄 안에서 말투가 바뀌어요",
    "The tone changes within this line",
);
pub const GRAMMAR: Word = Word(
    "앞말에 맞는 조사인지 봐 주세요",
    "Check this Korean particle",
);
pub const UNREADABLE_FORMAT: Word = Word(
    "게임이 이 꾸밈 표시를 읽지 못해요",
    "The game can’t read this style code",
);
pub const EXTRA_KEY: Word = Word("원문에 없는 줄이에요", "This line isn’t in the original");

// --- What keeps a line off its picture ---

pub const NOT_ON_PICTURE: Word = Word("그림에 못 넣었어요", "Not in the picture");
pub const LETTERS_NOT_FOUND: Word = Word(
    "그림에서 원래 글자가 있던 곳을 찾지 못했어요",
    "We couldn’t find the original text in the picture",
);
pub const TOO_SMALL: Word = Word(
    "글자 자리가 작아서 원본을 뒀어요",
    "Too little room to read a translation, so the original stays",
);
pub const NO_FONT: Word = Word(
    "번역한 글자를 모두 보여 줄 글꼴이 없어요",
    "No font can display all the translated text",
);
pub const FONT_MISSING: Word = Word(
    "{font} 글꼴을 받지 못했어요",
    "We couldn’t download the font {font}",
);
pub const NOT_DRAWN: Word = Word(
    "번역한 글자를 그림에 넣지 못했어요",
    "We couldn’t add the translated text to the picture",
);
pub const PICTURE_GONE: Word = Word("이 그림을 찾을 수 없어요", "We couldn’t find this picture");
pub const PICTURE_BUSY: Word = Word(
    "다른 작업이 끝나면 다시 불러올게요",
    "We’ll try loading it again when the other task finishes",
);
pub const PICTURE_FAILED: Word = Word("그림을 불러오지 못했어요", "We couldn’t load the picture");
pub const MENU: Word = Word("메뉴", "Menu");

// --- What a line stands on in the game ---

pub const SIGN: Word = Word("표지판", "Sign");
pub const HANGING_SIGN: Word = Word("매다는 표지판", "Hanging sign");
pub const SIGN_BACK: Word = Word("뒷면", "Back");
pub const BOOK: Word = Word("책", "Book");
pub const BOOK_COVER: Word = Word("책 표지", "Book cover");
pub const ITEM: Word = Word("아이템 설명", "Item tooltip");
pub const DISPLAY: Word = Word("글자 표시", "Text display");
pub const ENTITY_NAME: Word = Word("몹 이름", "Entity name");
pub const CONTAINER_NAME: Word = Word("상자 이름", "Container name");
pub const MAP_NAME: Word = Word("지도 표식", "Map marker");
pub const CHAT: Word = Word("채팅", "Chat");
pub const TITLE: Word = Word("화면 제목", "Title");
pub const ACTION_BAR: Word = Word("액션바", "Action bar");
pub const BOSS_BAR: Word = Word("보스바", "Boss bar");
pub const SIDEBAR: Word = Word("점수판", "Scoreboard");
pub const DIALOG: Word = Word("대화 상자", "Dialog");
pub const ADVANCEMENT: Word = Word("발전 과제", "Advancement");
pub const TOOLTIP: Word = Word("툴팁", "Tooltip");
pub const GAME_TEXT: Word = Word("게임 속 글", "In-game text");

pub const LOOK_FAILED: Word = Word(
    "게임에서 보일 모습을 불러오지 못했어요",
    "We couldn’t load the in-game preview",
);
/// Of a line that moru reads otherwise today than when it was translated. Beside it is the button that translates this
/// line again, which doesn't help.
pub const LOOK_OF_BEFORE: Word = Word(
    "예전 번역이라 미리 볼 수 없어요. 맵을 새로 번역하면 보여요",
    "This is an older translation without a preview. Translate the map anew to see one",
);
/// Where a line that is too long goes on. None of it gets into the map.
pub const HAS_NO_ROOM: Word = Word("넘치는 글자", "Doesn’t fit");
pub const LINES_WITHOUT_ROOM: Word = Word("넘친 {n}줄", "{n} {n|line|lines} over");
pub const FITS_NOW: Word = Word("이제 다 들어가요", "It fits now");
/// What a line takes of the room it has.
pub const LINES_OF: Word = Word("{n} / {most}줄", "{n} / {most} lines");
pub const PAGE_OF: Word = Word("{n} / {of}쪽", "Page {n} of {of}");
pub const STAYS_UNLESS_SHORTER: Word = Word(
    "줄이지 않으면 게임에는 원문이 그대로 나와요",
    "Shorten it or the game will show the original",
);
/// For a line that has no room where it stands.
pub const RETRANSLATE_SHORTER: Word = Word("짧게 다시 번역하기", "Translate again, shorter");
/// Of words that are no longer than what the map had there.
pub const SIGN_CUT: Word = Word(
    "넘치는 글자는 게임에서 잘려요",
    "The game cuts off what doesn’t fit",
);
pub const PAGE_CUT: Word = Word(
    "넘친 줄은 게임에 보이지 않아요",
    "The extra lines won’t show in the game",
);
pub const WIDTH_UNKNOWN: Word = Word(
    "이 글꼴은 글자 폭을 알 수 없어요. 게임에서 확인해 주세요",
    "We can’t measure this font. Check it in the game",
);
/// Of a font of the map that lacks letters of the translation.
pub const KOREAN_FILLED: Word = Word(
    "맵 글꼴에 한글이 없어 게임 글꼴로 채웠어요",
    "The map’s font has no Korean, so the game’s font fills in",
);
pub const LETTERS_FILLED: Word = Word(
    "맵 글꼴에 없는 글자를 게임 글꼴로 채웠어요",
    "The game’s font fills in the letters the map’s font lacks",
);
pub const KOREAN_BOXED: Word = Word(
    "맵 글꼴에 한글이 없어 □로 보여요",
    "The map’s font shows □ instead of Korean",
);
pub const LETTERS_BOXED: Word = Word(
    "맵 글꼴에 없는 글자가 □로 보여요",
    "The map’s font shows □ for the letters it lacks",
);
pub const FILL_LETTERS: Word = Word(
    "빠진 글자를 게임 글꼴로 채우기",
    "Fill gaps with the game’s font",
);
pub const FILLED_LINES: Word = Word(
    "같은 글꼴을 쓰는 {n}줄을 함께 채웠어요",
    "Filled gaps in {n} {n|line|lines} using this font",
);
pub const FILLS_LINES: Word = Word(
    "같은 글꼴을 쓰는 {n}줄이 함께 채워져요",
    "Fills gaps in {n} {n|line|lines} using this font",
);
pub const FONT_NAME: Word = Word("글꼴 이름 보기", "Show font name");
pub const COMPARE_FONT: Word = Word(
    "누르는 동안 게임 글꼴로 비교",
    "Hold to compare with game font",
);
pub const COMPARING: Word = Word("비교 중", "Preview only");
pub const SHOWS_BOXES: Word = Word("게임에는 □로 나와요", "Still □ in game");
pub const LACKING: Word = Word("글자가 빠진 줄", "Lines with missing letters");
pub const LACKING_BEFORE: Word = Word("글자가 빠진 이전 줄", "Previous line with missing letters");
pub const LACKING_AFTER: Word = Word("글자가 빠진 다음 줄", "Next line with missing letters");
/// Of a line in letters that are pictures.
pub const DRAWN_STAYS: Word = Word("그림이라 그대로 뒀어요", "Left as is: these are pictures");
pub const TRANSLATE_ANYWAY: Word = Word("그래도 번역하기", "Translate anyway");
pub const SAME_TEXT: Word = Word(
    "같은 글 {n}곳이 함께 바뀌어요",
    "This changes the text in all {n} places",
);
pub const PLACE: Word = Word("위치", "Location");
pub const SHOW_SCENE: Word = Word("맵 장면에서 보기", "Show in map scenes");
pub const SIGN_FRONT: Word = Word("앞면", "Front");
pub const GLOWING: Word = Word("빛나는 글자", "Glowing text");
pub const LETTERS_OVER: Word = Word("{n}자가 넘쳐요", "{n} {n|char|chars} over");
pub const LINES_OVER: Word = Word(
    "{lines}줄에서 {n}자가 넘쳐요",
    "{lines} lines, {n} chars over",
);
pub const TITLE_TOO_WIDE: Word = Word(
    "글자가 화면 양쪽에서 잘릴 수 있어요",
    "The text may be cut off at the edges of the screen",
);
pub const STAYS_IN_MAP: Word = Word("맵엔 원문이 남아요", "The map keeps the original text");
