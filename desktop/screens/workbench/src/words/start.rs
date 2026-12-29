//! What it says of a pack that is looked at, and before it begins.

use moru_frame::Word;

// --- Looking at it ---

pub const CHECKING: Word = Word("모드팩을 살펴보고 있어요", "Checking the modpack");
pub const CHECKING_MAP: Word = Word("맵을 살펴보고 있어요", "Checking the map");
pub const CHECKED_OF: Word = Word(
    "파일 {done} / {total}",
    "{done} / {total} {total|file|files}",
);
pub const CHECKED: Word = Word("파일 {done}개 확인", "{done} {done|file|files} checked");
pub const LANGUAGES: Word = Word("어떤 언어로 번역할까요?", "Choose translation languages");
pub const ALL_THERE: Word = Word("모두 {to}예요", "Everything is in {to}");
pub const NO_TEXT: Word = Word("번역할 글이 없어요", "There is nothing to translate");
pub const SEE_RESULT: Word = Word("번역 결과 보기", "View translation results");
pub const CHECK_FAILED: Word = Word("모드팩을 읽지 못했어요", "Could not read the modpack");
pub const CHECK_AGAIN: Word = Word("다시 확인하기", "Check again");
pub const SOURCE_LANGUAGE: Word = Word("원문 언어", "Source language");
pub const TARGET_LANGUAGE: Word = Word("번역 언어", "Target language");

// --- A file that only names its mods ---

pub const WITH_MODS: Word = Word("모드까지 번역할까요?", "Translate the mods too?");
pub const WITHOUT_MODS: Word = Word(
    "이 파일에는 모드 {n}개가 들어 있지 않아요",
    "This file doesn’t include the {n} {n|mod|mods}",
);
pub const ONLY_ITS_TEXT: Word = Word(
    "퀘스트와 메뉴만 번역할 수 있어요",
    "Only quests and menus can be translated",
);
pub const PRICE_LATER: Word = Word(
    "모드를 받은 뒤 전체 시간과 비용을 보여 줘요",
    "Download the mods, then see the full time and cost estimate",
);
pub const INSTALL_FIRST: Word = Word("설치하고 번역하기", "Install and translate");
pub const ONLY_THE_FILE: Word = Word("파일만 번역하기", "Translate the file only");
pub const MODS_COME: Word = Word("모드 {n}개를 받고 있어요", "Downloading {n} {n|mod|mods}");

// --- The question ---

pub const OPTIONS: Word = Word("이번 번역 설정", "Settings for this translation");
pub const ASK: Word = Word("{n}줄을 번역할까요?", "Translate {n} {n|line|lines}?");
pub const ASK_REST: Word = Word(
    "남은 {n}줄을 번역할까요?",
    "Translate the remaining {n} {n|line|lines}?",
);
pub const ASK_NEW: Word = Word(
    "새로 생긴 {n}줄만 번역할까요?",
    "Translate just the {n} new {n|line|lines}?",
);
pub const ASK_KEPT: Word = Word(
    "번역한 {n}줄을 그대로 쓸까요?",
    "Reuse {n} translated {n|line|lines}?",
);
pub const ALL_ANEW: Word = Word("전부 새로 번역", "Translate everything anew");
pub const KEEP_TRANSLATED: Word = Word("번역한 줄 그대로 쓰기", "Reuse translated lines");
pub const ASK_CHOSEN: Word = Word(
    "고른 {n}줄을 번역할까요?",
    "Translate the {n} selected {n|line|lines}?",
);
pub const ASK_QUESTS: Word = Word(
    "퀘스트 {n}줄을 번역할까요?",
    "Translate {n} quest {n|line|lines}?",
);
pub const ASK_FILE: Word = Word(
    "퀘스트와 메뉴 {n}줄을 번역할까요?",
    "Translate {n} {n|line|lines} of quests and menus?",
);
pub const ASK_PICTURES: Word = Word(
    "그림 속 글자만 번역할까요?",
    "Translate only the text in images?",
);
pub const NOTHING_CHOSEN: Word = Word("번역할 내용을 골라 주세요", "Choose something to translate");
pub const STAYS_AS_IT_IS: Word = Word(
    "이미 {to}인 {n}줄은 그대로 둬요",
    "The {n} {n|line|lines} already in {to} won’t change",
);
pub const STAYS_FROM_BEFORE: Word = Word(
    "지난번에 번역한 글은 그대로 둬요",
    "Your previous translations won’t change",
);
pub const PICTURES_LATER: Word = Word(
    "그림 속 글자는 읽은 뒤에 줄 수를 더해요",
    "Text in images is counted after they’re read",
);
pub const FREE_ONE: Word = Word(
    "moru.gg에 무료 번역이 있어요",
    "Free translation on moru.gg",
);
pub const PUT_FREE: Word = Word("무료 번역 넣기", "Add free translation");

pub const WHAT: Word = Word("번역할 내용", "What to translate");
pub const EVERYTHING: Word = Word("전부", "Everything");
pub const WITH_PICTURES: Word = Word(
    "그림 속 글자까지 전부",
    "Everything, including text in images",
);
pub const BUT_PICTURES: Word = Word("그림 속 글자 빼고 전부", "Everything except text in images");
pub const CHOSEN_ONLY: Word = Word("고른 글만", "Selected text only");
pub const NEW_ONLY: Word = Word("새로 생긴 글만", "New text only");
pub const MODS_CHOSEN: Word = Word("모드 {n}개 선택", "{n} {n|mod|mods} selected");

pub const CARE: Word = Word("꼼꼼함", "Quality");
pub const RECOMMENDED: Word = Word("추천", "Recommended");
pub const QUICK: Word = Word("빠르게", "Quick");
pub const BALANCED: Word = Word("알맞게", "Balanced");
pub const BEST: Word = Word("가장 좋게", "Best quality");
pub const QUICK_DOES: Word = Word(
    "어색한 줄만 다시 봐요",
    "Only awkward lines get a second look",
);
pub const BALANCED_DOES: Word = Word(
    "이름을 통일하고 모든 줄을 다시 봐요",
    "Use consistent names and review every line",
);
pub const BEST_DOES: Word = Word(
    "더 좋은 AI가 번역하고 모든 줄을 다시 봐요",
    "A more capable AI translates and reviews every line",
);
pub const SLOW_DOES: Word = Word(
    "느긋하게 번역해요. 요금은 약 반값이에요.",
    "No rush is on. Pay about half.",
);

pub const WHO: Word = Word("번역할 AI", "AI model");
pub const HERE: Word = Word("이 컴퓨터의 AI", "On-device AI");
pub const OWN_SERVER: Word = Word("직접 추가한 AI 서버", "Custom AI server");
pub const PAYS_PER_USE: Word = Word(
    "쓴 만큼 {name}에 직접 내요",
    "Pay {name} directly for usage",
);
pub const ON_A_PLAN: Word = Word("구독으로 써요", "Included in your plan");
pub const FREE: Word = Word("무료", "Free");
pub const LIKE_OPENAI: Word = Word("OpenAI 호환 서버", "OpenAI-compatible server");

// --- What becomes of it ---

pub const PUTS_IN: Word = Word(
    "번역이 끝나면 내 게임에만 넣어요. 나중에 되돌릴 수 있어요.",
    "The translation goes into your game only. You can undo this.",
);
pub const SAVES: Word = Word(
    "끝나면 게임에 넣지 않고 파일로 저장해요",
    "Save the translation as files without adding it to the game",
);
pub const FILES_FOR_GAME: Word = Word(
    "게임에 넣을 파일 두 개를 만들어요",
    "Creates two files to add to the game",
);
pub const SHOWN_AS_IT_COMES: Word = Word(
    "한 종류씩 번역이 끝날 때마다 망치 모드가 게임에 바로 보여 줘요",
    "Mangchi shows each category in the game as soon as it’s translated",
);
pub const SAVED_AS_IT_COMES: Word = Word(
    "번역이 끝난 종류부터 차례로 저장해요",
    "Each category is saved as it’s translated",
);
pub const ONCE: Word = Word(
    "이번만 {to}로 번역해요. 번역이 끝나면 내 게임에만 넣어요. 나중에 되돌릴 수 있어요.",
    "{to} this time only. The translation goes into your game only. You can undo this.",
);
pub const ONCE_PUTS_IN: Word = Word(
    "이번만 {to}로 번역해요. {before} 리소스팩은 게임 언어를 바꾸면 다시 써요. 퀘스트 등은 되돌릴 수 있어요.",
    "{to} this time only. Change game language for the {before} resource pack. Undo restores quests and other replaced files.",
);
pub const ONCE_SAVES: Word = Word(
    "이번만 {to}로 번역해요. 게임에 넣지 않고 파일로 저장해요.",
    "{to} this time only. Files are saved without changing the game.",
);
pub const ONCE_SHOWN: Word = Word(
    "이번만 {to}로 번역해요. 게임 언어를 {to}로 바꾸면 바로 보여요.",
    "Use {to} this time only. Switch the game to {to} to see the translation.",
);
pub const BOOKS_LOST: Word = Word(
    "{name}의 책은 읽지 못해 {from}로 남아요",
    "Books in {name} couldn’t be read and will stay in {from}",
);
pub const QUESTS_LOST: Word = Word(
    "{name}의 퀘스트는 읽지 못해 {from}로 남아요",
    "Quests in {name} couldn’t be read and will stay in {from}",
);
pub const MENUS_LOST: Word = Word(
    "{name}의 메뉴는 읽지 못해 {from}로 남아요",
    "Menus in {name} couldn’t be read and will stay in {from}",
);
pub const SOME_LOST: Word = Word(
    "{name}의 글 일부는 읽지 못해 {from}로 남아요",
    "Some text in {name} couldn’t be read and will stay in {from}",
);
pub const MORE_LOST: Word = Word(
    "{name} 외 모드 {n}개의 글 일부가 {from}로 남아요",
    "Some text in {name} and {n} other {n|mod|mods} will stay in {from}",
);
pub const LOST_IS: Word = Word(
    "게임에서 이 글을 만나면 원문이 보여요. 나머지 글은 번역해요.",
    "You’ll see the original text here in the game. The rest can still be translated.",
);
pub const BLIND: Word = Word(
    "이 AI는 그림을 읽지 못해 그림 속 글자는 {from}로 남아요",
    "This AI can’t read images. Text in them will stay in {from}.",
);
pub const ONE_THAT_SEES: Word = Word("그림도 번역할 AI 고르기", "Choose an AI that reads images");

// --- What it takes ---

pub const ESTIMATING: Word = Word(
    "걸리는 시간과 비용을 알아보고 있어요",
    "Estimating time and cost",
);
pub const NOTHING_EXTRA: Word = Word("추가 요금이 없어요", "No extra charge");
pub const TIME_DEPENDS: Word = Word(
    "시간은 컴퓨터 성능에 따라 달라요",
    "Time depends on your computer",
);
pub const NO_PRICE: Word = Word(
    "요금을 알 수 없어 비용 한도를 지킬 수 없어요",
    "Unknown pricing. No spending limit is possible.",
);
pub const PRICE_UNKNOWN: Word = Word("단가 미확인", "Price unknown");
pub const NO_EXTRA_COST: Word = Word("추가 비용 없음", "No extra cost");
pub const PLAN_SHARE: Word = Word("한도 약 {low}~{high}%", "~{low}–{high}% of limit");
pub const CAP_PAID: Word = Word(
    "많아도 {cap}이에요. {payer}에서 결제돼요",
    "at most {cap}, billed by {payer}",
);
pub const CAP_ORGANIZATION: Word = Word(
    "많아도 {cap}이에요. {org} 조직에서 결제돼요",
    "at most {cap}, billed to {org}",
);
pub const CAP_UNPRICED: Word = Word(
    "단가 미확인 · 상한 없음 ({model})",
    "Price unknown · no cap ({model})",
);
pub const CAP_PLAN: Word = Word("구독 한도 · 추가 비용 없음", "Plan limit · no extra cost");
pub const CAP_FREE: Word = Word("무료 · 로컬", "Free · local");
pub const NO_ESTIMATE: Word = Word(
    "시간과 비용을 미리 알 수 없어요",
    "Time and cost estimates aren’t available",
);
pub const HAVE_A_PLAN: Word = Word(
    "ChatGPT 구독이 있으면 추가 요금 없이 할 수 있어요",
    "A ChatGPT subscription covers this translation at no extra cost",
);
pub const SIGN_IN_WITH: Word = Word("{name}로 로그인", "Sign in with {name}");
pub const PLAN_GOES_ON: Word = Word(
    "구독 한도에 닿으면 잠시 쉬었다가 자동으로 이어서 번역해요",
    "If you reach your plan limit, translation pauses and resumes when the limit resets",
);
pub const PLAN_WAITS: Word = Word(
    "구독 한도에 닿으면 한도가 풀린 뒤 이어서 번역할 수 있어요",
    "If you reach your plan limit, you can resume when it resets",
);
pub const SLOW_FOR_HALF: Word = Word("느긋하게(약 반값)", "No rush (about half price)");
pub const STOPS_BEFORE: Word = Word("{cap} 넘기 전에 멈춰요", "{cap} cap");
pub const CAP_IS: Word = Word(
    "이번 번역의 한도는 {cap}이에요",
    "This translation has a {cap} limit",
);
pub const CAP_DOES: Word = Word(
    "이 금액을 넘기 전에 멈추고 물어봐요",
    "moru will stop and ask before exceeding this amount",
);
pub const CAP_PAYS: Word = Word(
    "내 API 키로 쓴 만큼 {name}에 직접 내요. 모루는 요금을 받지 않아요.",
    "{name} bills you directly for usage on your API key. You don’t pay moru.",
);
pub const BEGIN: Word = Word("번역 시작하기", "Start translating");
pub const BEGIN_NEXT: Word = Word("다음 차례에 번역하기", "Queue translation");
pub const SEE_PROGRESS: Word = Word("진행 상황 보기", "View progress");
pub const BEGIN_UNLIMITED: Word = Word("한도 없이 번역 시작하기", "Start without a spending limit");
pub const OTHER_AI: Word = Word("다른 AI 고르기", "Choose another AI");

// --- How thorough ---

pub const CARE_TITLE: Word = Word(
    "얼마나 꼼꼼하게 번역할까요?",
    "How thorough should the translation be?",
);
/// `{by}` has its 로 with it.
pub const QUICK_BY: Word = Word(
    "{by} 번역하고 어색한 줄만 다시 봐요",
    "{by} translates the text and checks only awkward lines",
);
pub const TWO_BY: Word = Word(
    "{by} 번역해요. {review} 이름을 정하고 모든 줄을 다시 봐요.",
    "{by} translates the text. {review} chooses names and checks every line.",
);
pub const ALL_BY: Word = Word(
    "{by} 이름을 정하고 번역한 뒤 모든 줄을 다시 봐요",
    "{by} chooses names, translates the text and checks every line",
);
pub const SLOW: Word = Word("느긋하게", "No rush");
pub const HALF_PRICE: Word = Word("약 반값", "About half price");
pub const SLOW_IS: Word = Word(
    "같은 AI가 시간을 더 들여 번역해요",
    "The same AI translates at a slower pace",
);
pub const ON: Word = Word("켜짐", "On");
pub const OFF: Word = Word("꺼짐", "Off");

// --- What is translated ---

pub const WHAT_TITLE: Word = Word("번역할 내용 고르기", "Choose what to translate");
pub const WHAT_HOW: Word = Word(
    "빼고 싶은 종류나 모드의 체크를 풀어 주세요",
    "Uncheck any categories or mods you want to skip",
);
pub const KIND: Word = Word("종류", "Category");
pub const MODS_WITH_MOST: Word = Word(
    "{from}로 남은 줄이 많은 모드",
    "Mods with the most lines in {from}",
);
pub const ALL_IN: Word = Word("모두 고르기", "Select all");
pub const ALL_OUT: Word = Word("모두 빼기", "Deselect all");
pub const LINES: Word = Word("{n}줄", "{n} {n|line|lines}");
pub const FIND_MOD: Word = Word("모드 이름으로 찾기", "Find a mod");
pub const NO_SUCH_MOD: Word = Word("이름이 맞는 모드가 없어요", "No matching mods");
pub const PICTURES_OF: Word = Word(
    "그림 {all}장 중 글자가 있을 만한 {n}장을 읽어요",
    "moru checks {n} of {all} images for likely text",
);
pub const SO_MANY_PICTURES: Word = Word("그림 {n}장", "{n} {n|image|images}");
pub const UNSEEN: Word = Word(
    "게임에 보이지 않는 {n}줄은 뺐어요",
    "Skipped {n} {n|line|lines} that don’t appear in the game",
);
pub const LINES_CHOSEN: Word = Word("선택한 글 {n}줄", "{n} {n|line|lines} selected");
pub const PICTURES_COST: Word = Word(
    "그림을 읽기 전에는 비용을 알 수 없어요",
    "Cost depends on the text found in images",
);
pub const USE_CHOSEN: Word = Word("이대로 쓰기", "Use this selection");

// --- Who translates ---

pub const WHO_TITLE: Word = Word("번역에 쓸 AI 고르기", "Choose an AI to translate");
pub const LOCAL_IS: Word = Word(
    "{name} / 무료예요. 컴퓨터 성능에 따라 오래 걸릴 수 있어요.",
    "{name} / Free. Speed depends on your computer.",
);
pub const IF_SUBSCRIBED: Word = Word(
    "이미 구독한다면 더 내는 돈이 없어요",
    "There’s no extra charge if you already subscribe",
);
pub const STRONGER_IS: Word = Word(
    "알맞게에서는 이름을 정하고 모든 줄을 확인해요. 이 AI를 고르면 번역도 맡아요.",
    "On Balanced, this AI chooses names and checks every line. Select it to translate the text too.",
);
pub const COSTS_MORE: Word = Word("{about} 더 들어요", "{about} more");
pub const CONNECTED: Word = Word("연결한 AI", "Connected");
pub const SIGN_IN: Word = Word("로그인하기", "Sign in");
pub const SIGN_IN_AGAIN: Word = Word("다시 로그인해 주세요", "Sign in again");
pub const USE_AI: Word = Word("이 AI 쓰기", "Use this AI");
pub const ADD_KEY: Word = Word("API 키 연결하기", "Add API key");
pub const ADD_SERVER: Word = Word("AI 서버 주소 적기", "Enter AI server address");

// --- Settings for this time ---

pub const ONLY_THIS_TIME: Word = Word(
    "이번에만 바꿔요. 기본값은 설정의 번역에서 바꿀 수 있어요.",
    "These changes are just for this job. Set defaults in Translation settings.",
);
pub const TONE: Word = Word("한국어 말투", "Korean tone");
pub const NEW_NAMES: Word = Word("처음 보는 이름", "New names");
pub const NEW_NAMES_ARE: Word = Word(
    "새 이름을 뜻으로 옮길지 소리 나는 대로 적을지 정해요",
    "Choose whether to translate new names by meaning or spell them as they sound",
);
pub const AUTOMATIC: Word = Word("자동", "Auto");
pub const POLITE: Word = Word("존댓말", "Polite");
pub const BANMAL: Word = Word("반말", "Casual");
pub const HAGE: Word = Word("하게체", "Familiar");
pub const BY_MEANING: Word = Word("뜻으로", "Meaning");
pub const BY_SOUND: Word = Word("소리대로", "Sound");
