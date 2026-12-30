//! What the check of a game's screens says.

use moru_frame::Word;

pub const TITLE: Word = Word(
    "게임을 켜서 AI와 함께 번역을 살펴볼까요?",
    "Open Minecraft to check the translation with AI?",
);
pub const SAFE: Word = Word(
    "내 월드 대신 임시 월드를 열어요. 화면 검수가 끝날 때까지 창을 열어 두세요.",
    "We’ll open a temporary world instead of yours. Keep the window open until the check is done.",
);
pub const NO_MEMORY: Word = Word(
    "게임을 켜 둔 채로 화면을 검수하기엔 램이 모자라요",
    "There isn’t enough memory to check screens while you play",
);
pub const MEMORY: Word = Word(
    "16GB 중 11.4GB를 쓰고 있어요. 화면 검수엔 따로 6GB가 필요해요.",
    "11.4 of 16GB is in use. Screen check needs another 6GB.",
);
pub const SCREENS: Word = Word("볼 화면", "Screens to check");
pub const SCREEN_COUNT: Word = Word("32개", "32");
pub const ESTIMATE: Word = Word("예상 시간과 비용", "Estimated time and cost");
pub const ESTIMATED: Word = Word("3~4분 · 약 220원", "3–4min · about US$0.16");
pub const START: Word = Word("화면 검수 시작하기", "Start screen check");
pub const START_LATER: Word = Word("게임을 끄면 시작하기", "Start after I close the game");
pub const START_NOW: Word = Word("지금 게임 끄고 시작하기", "Close the game and start now");
pub const FINDINGS: Word = Word("AI가 살펴볼 내용", "What the AI looks for");
pub const LIVE: Word = Word("바로 보고 되돌릴 수 있어요", "Undo any edit right away");

pub const TOOLTIPS: Word = Word("아이템 설명", "Item tooltips");
pub const QUESTS: Word = Word("퀘스트 책", "Quest book");
pub const GUIDES: Word = Word("안내서", "Guidebooks");
pub const MOD_WINDOWS: Word = Word("모드 창", "Mod windows");
pub const MENUS: Word = Word("메뉴", "Menus");

pub const REVERSED: Word = Word("뒤바뀐 순서", "Wrong order");
pub const UNTRANSLATED: Word = Word("남은 원문", "Untranslated text");
pub const OVERFLOWING: Word = Word("칸을 넘는 글", "Doesn’t fit");
pub const GLYPHS: Word = Word("어긋난 글자", "Misaligned text");
pub const BARE_KEY: Word = Word("글 대신 줄 ID", "Shows line ID");

pub const TEMPORARY: Word = Word("임시 월드", "Temporary world");
pub const CHECKED: Word = Word("검수한 줄", "Lines checked");
pub const FIXED: Word = Word("고친 줄", "Edited");
pub const KEPT: Word = Word("그대로 둔 줄", "Unchanged");
pub const DOUBTFUL: Word = Word("확인할 줄", "To check");
pub const PAUSE: Word = Word("잠시 멈추기", "Pause");
pub const RESUME: Word = Word("이어서 검수하기", "Resume check");
pub const END: Word = Word("그만두기", "Stop");
pub const BEFORE: Word = Word("고치기 전", "Before");
pub const AFTER: Word = Word("고친 뒤", "After");
pub const CLOSER: Word = Word("2배 확대", "2× zoom");

pub const FINDING: Word = Word("검수 결과", "Result");
pub const CHANGE: Word = Word("고치기 전 → 고친 뒤", "Before → After");
pub const REASON: Word = Word("까닭과 줄 ID", "Reason and line ID");
pub const ACTION: Word = Word("작업", "Action");
pub const MOD_AND_KEY: Word = Word("모드와 줄 ID", "Mod and line ID");
pub const SCREEN: Word = Word("화면", "Screen");

pub const APPLIED: Word = Word("고쳤어요", "Edited");
pub const REVERTED: Word = Word("되돌렸어요", "Undone");
pub const REVIEW: Word = Word("직접 봐 주세요", "Needs a look");
pub const FINE: Word = Word("그대로 둬도 돼요", "Looks good");
pub const APPLY: Word = Word("이대로 고치기", "Use this edit");
pub const PASSED: Word = Word("—", "—");

pub const DONE: Word = Word("화면 검수가 끝났어요", "Screen check complete");
pub const REVERT_ALL: Word = Word("모두 되돌리기", "Undo all edits");
pub const SHARE: Word = Word("moru.gg에 올리기", "Upload to moru.gg");
pub const ALL_REVERTED: Word = Word("지금은 바뀐 줄이 없어요", "There are no changes");
