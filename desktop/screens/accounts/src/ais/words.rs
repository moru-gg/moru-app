//! What the connection of an AI says.

use gpui::{App, SharedString};
use moru_frame::Word;

pub use crate::words::{COPIED, STOP, WITH_CODE};

pub const TITLE: Word = Word("AI 연결", "AI connections");
pub const AT_FIRST: Word = Word("번역에 쓸 AI를 연결해요", "Connect an AI to translate");
pub const TO_START: Word = Word(
    "번역할 AI를 연결해 주세요",
    "Connect an AI to start translating",
);
pub const SIGNS_IN_FREE: Word = Word(
    "로그인만으로는 요금이 나가지 않아요. 구독 중이면 추가 요금 없이 번역해요.",
    "Signing in is free. If you subscribe, translation costs nothing extra.",
);
pub const FOUND: Word = Word(
    "로그인한 AI를 그대로 쓸까요?",
    "Use an AI you’re already signed in to?",
);
pub const FOUND_HERE: Word = Word(
    "이 컴퓨터에서 고른 계정의 구독으로 추가 요금 없이 번역해요",
    "Use an account signed in on this computer at no extra charge with a subscription",
);
pub const FROM_NEXT_ON: Word = Word(
    "직접 고른 AI를 다음 번역부터 써요",
    "Your choice applies to new translations",
);

pub const RECOMMENDED: Word = Word("추천", "Recommended");
const PLAN: Word = Word("{name} 구독", "{name} subscription");
const KEY: Word = Word("{name} API 키", "{name} API key");
const SIGN_IN: Word = Word("{name}로 로그인", "Sign in with {name}");
const USE_FOUND: Word = Word("{name} 그대로 쓰기", "Use {name}");
pub const OTHERS: Word = Word("다른 AI 보기", "Other AI options");
pub const FOLD_OTHERS: Word = Word("다른 AI 접기", "Hide other options");
pub const BY_KEY: Word = Word("API 키로 연결하기", "Connect with an API key");
pub const KEYS_COST: Word = Word(
    "API 키로 번역하면 구독과 별도로 쓴 만큼 AI 회사에 직접 내요",
    "With an API key, you pay the provider for usage separately from your subscription",
);
pub const LOCALLY: Word = Word(
    "이 컴퓨터에서 무료로 번역하기",
    "Translate locally for free",
);
pub const LOCALLY_SLOW: Word = Word(
    "이 컴퓨터에서 실행 중인 AI를 써요. 오래 걸릴 수 있어요.",
    "Use a model running on this computer. This may take longer.",
);
pub const USE: Word = Word("이 AI 쓰기", "Use this AI");

pub const ADD_SERVER: Word = Word("AI 서버 주소 적기", "Enter AI server address");
pub const SERVER_KIND: Word = Word("OpenAI 호환 서버", "OpenAI-compatible server");
pub const SERVER: Word = Word("직접 추가한 AI 서버", "Custom AI server");
pub const SERVER_FOR: Word = Word(
    "OpenAI와 같은 방식으로 요청을 받는 서버를 연결해요",
    "Connect a server that accepts OpenAI-compatible requests",
);
pub const ADDRESS: Word = Word("AI 서버 주소", "AI server address");
pub const MODEL: Word = Word("서버에서 쓰는 모델 이름", "Model name on the server");
pub const API_KEY: Word = Word("API 키", "API key");
pub const IF_ASKED: Word = Word(
    "서버에서 API 키를 요구할 때만 입력해 주세요",
    "Only enter an API key if the server requires one",
);
pub const NO_PRICE: Word = Word(
    "요금을 알 수 없어 비용 한도를 지킬 수 없어요",
    "Unknown pricing. No spending limit is possible.",
);

pub const MAKE_KEY: Word = Word("API 키 만들기", "Create an API key");
pub const CONNECT: Word = Word("연결하기", "Connect");
pub const BACK: Word = Word("뒤로", "Back");
const PASTE: Word = Word(
    "{name}에서 만든 API 키를 붙여넣어 주세요",
    "Paste the API key you created with {name}",
);
const PAYS: Word = Word(
    "쓴 만큼 {name}에 직접 내요",
    "Pay {name} directly for usage",
);
const REFUSED: Word = Word(
    "{name}에서 이 API 키를 인식하지 못했어요",
    "{name} didn’t recognize this API key",
);
pub const COPY_AGAIN: Word = Word(
    "API 키를 다시 복사하거나 새로 만들어 주세요",
    "Copy the API key again or create a new one",
);
pub const STAYS: Word = Word(
    "지금 쓰는 AI는 바뀌지 않았어요",
    "Your current AI hasn’t changed",
);
pub const NOT_CONNECTED: Word = Word("AI에 연결하지 못했어요", "We couldn’t connect to the AI");
pub const KEY_UNKEPT: Word = Word(
    "이 컴퓨터에 API 키를 저장하지 못했어요",
    "Couldn’t save your API key on this computer",
);

pub const ACTIVE: Word = Word("지금 쓰는 AI", "Current AI");
pub const SIGNED_OUT: Word = Word("다시 로그인해 주세요", "Sign in again");
pub const UNSURE: Word = Word("연결을 확인하지 못했어요", "Connection unverified");
pub const NO_EXTRA: Word = Word("추가 요금이 없어요", "No extra charge");
pub const FREE: Word = Word("무료", "Free");
pub const LEAVE: Word = Word("연결 끊기", "Disconnect");
const EXPIRED: Word = Word(
    "{name}에서 로그인이 풀렸어요",
    "You’ve been signed out of {name}",
);
pub const RESUMES: Word = Word(
    "다시 로그인하면 같은 AI로 이어서 번역해요",
    "Sign in again to continue with the same AI",
);
pub const SIGN_IN_AGAIN: Word = Word("다시 로그인하기", "Sign in again");
pub const OFFLINE: Word = Word(
    "지금은 인터넷이 없어 연결을 확인할 수 없어요",
    "You’re offline, so moru can’t check the connection",
);
pub const KEPT: Word = Word(
    "저장한 계정과 API 키는 그대로 있어요",
    "Your accounts and API keys are still saved",
);
pub const LOOK_AGAIN: Word = Word("다시 확인하기", "Check again");

pub const IN_BROWSER: Word = Word(
    "브라우저에서 로그인을 마쳐 주세요",
    "Finish signing in in your browser",
);
pub const AFTER_SIGN_IN: Word = Word(
    "브라우저에서 로그인하면 여기로 돌아와요",
    "After signing in, you’ll return here",
);
const TO_TRANSLATION: Word = Word(
    "로그인하면 {name} 구독을 고른 번역 시작 화면으로 돌아와요",
    "After sign-in, you’ll return to translation setup with your {name} subscription selected",
);
pub const NOT_BACK: Word = Word(
    "브라우저에서 돌아오지 않나요?",
    "Still waiting for your browser?",
);
pub const REOPEN: Word = Word("브라우저 다시 열기", "Reopen browser");
/// The menu is called this in ChatGPT itself, and the switch in it 「… 기기 코드 로그인 활성화」.
pub const CODES_MUST_BE_ON: Word = Word(
    "ChatGPT의 설정 → 보안 및 로그인에서 기기 코드 로그인이 켜져 있어야 해요. 회사 계정은 관리자가 켜요.",
    "Device code sign-in has to be on in ChatGPT under Settings → Security and login. On a work account, an admin turns it on.",
);
pub const OPEN_SETTING: Word = Word("ChatGPT 설정 열기", "Open ChatGPT settings");
pub const NEW_CODE: Word = Word("새 코드 받기", "Get a new code");
pub const WITHOUT_CODE: Word = Word("코드 없이 로그인하기", "Sign in without a code");
pub const CODE_IS_OVER: Word = Word("코드를 입력할 시간이 지났어요", "The code has expired");
const CODE_DENIED: Word = Word(
    "{name}에서 코드를 받지 않았어요",
    "{name} didn’t accept the code",
);
pub const TOO_LATE: Word = Word(
    "로그인할 시간이 지났어요",
    "Time ran out before you finished signing in",
);

const SAVED: Word = Word(
    "{name}로 번역하도록 저장했어요",
    "Saved {name} as your translation AI",
);

/// `words` of an AI or of who runs it.
fn of(words: Word, name: &str, cx: &App) -> SharedString {
    words.say(cx).replace("{name}", name).into()
}

macro_rules! named {
    ($($function:ident = $words:ident,)*) => {
        $(pub fn $function(name: &str, cx: &App) -> SharedString { of($words, name, cx) })*
    };
}

named! {
    plan = PLAN,
    key = KEY,
    sign_in = SIGN_IN,
    use_found = USE_FOUND,
    paste = PASTE,
    pays = PAYS,
    refused = REFUSED,
    expired = EXPIRED,
    code_denied = CODE_DENIED,
    to_translation = TO_TRANSLATION,
    saved = SAVED,
}
