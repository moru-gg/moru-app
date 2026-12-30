//! What it says at work.

use gpui::{App, SharedString};
use moru_frame::{Word, words::language};

use super::named;
use crate::data::{Fix, Part, Remedy, Trouble};

pub const TIME_LEFT: Word = Word("{time}쯤 남았어요", "About {time} left");
pub const AT_WORK: Word = Word("번역하고 있어요", "Translating");
pub const AT_WORK_HERE: Word = Word(
    "이 컴퓨터에서 번역하고 있어요",
    "Translating on this computer",
);
pub const STARTED: Word = Word("시작한 지 {n}초", "Started {n} {n|second|seconds} ago");
pub const STARTED_MINUTES: Word = Word("시작한 지 {n}분", "Started {n} {n|minute|minutes} ago");
pub const AT_QUEUE: Word = Word("차례를 기다리고 있어요", "Waiting in line");
pub const QUEUE_SAYS: Word = Word(
    "먼저 시작한 모드팩의 번역이 끝나면 바로 시작해요",
    "This translation starts as soon as the previous one finishes",
);
pub const PAUSED: Word = Word("번역을 잠시 멈췄어요", "Translation paused");
pub const PAUSED_SAYS: Word = Word(
    "끝낸 줄은 저장했어요. 이어서 번역하기를 누를 때까지 쉬어요.",
    "Your work is saved. Translation stays paused until you resume.",
);
pub const PAUSED_AT_LIMIT: Word = Word(
    "한도가 풀리면 이어서 번역하기를 눌러 주세요",
    "Choose Resume translation after the limit resets",
);
pub const STOPPED: Word = Word("그만둔 번역이에요", "Translation stopped");
pub const RESUMES_IN: Word = Word("{time} 뒤에 이어서 해요", "Resumes in {time}");
pub const CHECKS_IN: Word = Word("{time} 뒤에 다시 확인해요", "Checking again in {time}");
pub const LIMIT_SAYS: Word = Word(
    "{name} 사용 한도가 풀리면 자동으로 이어서 번역해요",
    "Translation resumes automatically when your {name} allowance resets",
);
pub const WAITS_NETWORK: Word = Word("인터넷이 끊겼어요", "You’re offline");
pub const NETWORK_SAYS: Word = Word(
    "인터넷에 다시 연결되면 이어서 번역해요",
    "Translation resumes as soon as you’re back online",
);
/// `{subject}`: 이 or 가.
pub const WAITS_SILENT: Word = Word("{name}{subject} 답하지 않아요", "{name} isn’t responding");
pub const WAITS_RETRY: Word = Word("잠시 뒤에 다시 해요", "Trying again shortly");
pub const RETRY_SAYS: Word = Word(
    "오류가 나서 {n}초 뒤에 다시 해 봐요",
    "Something went wrong. Retrying in {n} {n|second|seconds}.",
);
pub const RETRY_SAYS_MINUTES: Word = Word(
    "오류가 나서 {n}분 뒤에 다시 해 봐요",
    "Something went wrong. Retrying in {n} {n|minute|minutes}.",
);
pub const WAITS_FOR_GAME: Word = Word("번역은 끝났어요", "Translation is ready");
pub const GAME_SAYS: Word = Word(
    "게임을 끄면 번역을 게임에 넣어요",
    "moru will add the translation when you quit the game",
);

// --- At its end ---

pub const GOES_IN: Word = Word(
    "번역을 게임에 넣고 있어요",
    "Adding the translation to your game",
);
pub const SAVES_FILES: Word = Word(
    "번역한 글로 파일을 만들고 있어요",
    "Creating files with your translation",
);
pub const MAKES_PACK: Word = Word(
    "번역한 글로 리소스팩을 만들고 있어요",
    "Building a resource pack with your translation",
);
pub const WRITES_PACK: Word = Word(
    "리소스팩을 게임 폴더에 쓰고 있어요",
    "Writing the resource pack to the game folder",
);
pub const ONLY_FILES: Word = Word(
    "끝나면 게임에 넣지 않고 파일로 저장해요",
    "Save the translation as files without adding it to the game",
);
pub const SO_FAR: Word = Word("{time}째", "{time} so far");
pub const SHOWS_FIXES: Word = Word(
    "고친 표현까지 게임에 보여 주고 있어요",
    "Showing the final revisions in the game",
);
pub const SAVES_FIXES: Word = Word(
    "고친 표현까지 저장하고 있어요",
    "Saving the final revisions",
);
pub const NO_RESTART: Word = Word(
    "게임을 다시 켜지 않아도 돼요",
    "No need to restart the game",
);
pub const GAME_STARTS: Word = Word("게임이 켜지고 있어요", "The game is starting");

// --- As moru's own mod gets it, one kind after the other ---

pub const SEEN_IN_GAME: Word = Word(
    "게임에서 {kind} 번역을 볼 수 있어요",
    "Now in the game: {kind}",
);
pub const KIND_IS_DONE: Word = Word("{kind} 번역을 마쳤어요", "Finished translating: {kind}");
pub const CHANGES_BY_KIND: Word = Word(
    "한 종류씩 끝날 때마다 게임에서 바로 바뀌어요. 그림과 고친 표현은 마지막에 바뀌어요.",
    "Each category updates in the game as it’s finished. Images and revisions appear at the end.",
);
pub const CHANGES_BY_KIND_WITHOUT_PICTURES: Word = Word(
    "한 종류씩 끝날 때마다 게임에서 바로 바뀌어요. 고친 표현은 마지막에 바뀌어요.",
    "Each category updates in the game as it’s finished. Revisions appear at the end.",
);
pub const SAVED_BY_KIND: Word = Word(
    "번역이 끝난 종류부터 차례로 저장해요",
    "Each category is saved as it’s translated",
);
pub const SAVED_LAST: Word = Word(
    "그림과 고친 표현은 마지막에 저장해요",
    "Images and revisions are saved last",
);
pub const FIXES_SAVED_LAST: Word =
    Word("고친 표현은 마지막에 저장해요", "Revisions are saved last");

// --- The parts of it ---

/// A part of the job, as the list of them names it.
pub fn part(part: Part) -> Word {
    match part {
        Part::Pictures => Word("그림 읽기", "Read images"),
        Part::Brief => Word("모드팩 살펴보기", "Scan the modpack"),
        Part::Terms => Word("이름과 용어 정하기", "Choose names and terms"),
        Part::Translate => Word("번역하기", "Translate"),
        Part::Review => Word("다시 읽어 보기", "Review the translation"),
        Part::Redo => Word("어색한 표현 고치기", "Improve awkward wording"),
        Part::Place => Word("게임에 넣기", "Add to game"),
        Part::Share => Word("moru.gg에 올리기", "Upload to moru.gg"),
    }
}

pub const PART_MAP: Word = Word("맵 살펴보기", "Scan the map");
pub const PART_COPY: Word = Word("맵 사본 만들기", "Make a copy of the map");
pub const PART_PACK: Word = Word("리소스팩 만들기", "Make a resource pack");
pub const PART_FILES: Word = Word("파일로 저장하기", "Save files");
pub const PART_SHOWN: Word = Word("그림과 고친 표현 보여 주기", "Show images and revisions");
pub const PART_SHOWN_WITHOUT_PICTURES: Word = Word("고친 표현 보여 주기", "Show revisions");
pub const PART_SAVED: Word = Word("그림과 고친 표현 저장하기", "Save images and revisions");
pub const PART_SAVED_WITHOUT_PICTURES: Word = Word("고친 표현 저장하기", "Save revisions");

/// What goes on as long as no line of it can be shown.
pub fn begins(at: Option<Part>) -> Word {
    match at {
        Some(Part::Pictures) => Word("그림 속 글자를 읽고 있어요", "Reading text in images"),
        None | Some(Part::Brief) => Word(
            "모드팩의 글을 살펴보고 있어요",
            "Scanning the modpack for text",
        ),
        Some(Part::Terms) => Word("이름과 용어를 정하고 있어요", "Choosing names and terms"),
        Some(Part::Review) => Word("번역을 다시 읽고 있어요", "Reviewing the translation"),
        Some(Part::Redo) => Word("어색한 표현을 고치고 있어요", "Improving awkward wording"),
        Some(Part::Translate | Part::Place | Part::Share) => AT_WORK,
    }
}

pub const BEGINS_MAP: Word = Word("맵의 글을 살펴보고 있어요", "Scanning the map for text");
pub const JUST_NOW: Word = Word("방금 번역한 글", "Just translated");
pub const UNTIL_NOW: Word = Word("지금까지 번역한 글", "Translated so far");
pub const NO_LINE_YET: Word = Word("아직 번역한 글이 없어요", "Nothing is translated yet");

// --- Who translates, and for how much ---

pub const SO_FAR_DONE: Word = Word("이번 작업 {n}%", "Job progress: {n}%");
pub const NO_RUSH: Word = Word("느긋하게 번역 중", "No rush mode");
pub const NO_RUSH_LATER: Word = Word("느긋하게", "No rush");
pub const SPENT: Word = Word("지금까지 쓴 돈", "Spent so far");
pub const TO_FINISH: Word = Word("남은 번역에 더 드는 돈", "Estimated cost to finish");
pub const MORE_AT_MOST: Word = Word("추가 요금 한도", "Maximum extra cost");

// --- What there is to do ---

pub const PAUSE: Word = Word("잠시 멈추기", "Pause");
pub const PAUSING: Word = Word("멈추는 중…", "Pausing…");
pub const STOP: Word = Word("그만두기", "Stop");
pub const STOPPING: Word = Word("그만두는 중…", "Stopping…");
pub const RESUME: Word = Word("이어서 번역하기", "Resume translation");
pub const TO_PACKS: Word = Word("내 모드팩 보기", "View my modpacks");
pub const PLAY_MEANWHILE: Word = Word("기다리며 플레이", "Play while you wait");
pub const TO_GAME: Word = Word("게임으로 돌아가기", "Back to game");
pub const WATCH_START: Word = Word("켜는 과정 보기", "View launch progress");
pub const GO_ON_WITH_PLAN: Word = Word(
    "{name} 구독으로 이어서 번역하기",
    "Resume with your {name} plan",
);
pub const PLAN_COSTS_NOTHING: Word = Word(
    "{name} 구독으로 바꾸면 추가 요금 없이 바로 이어 가요",
    "Switch to your {name} plan to resume now at no extra charge",
);
pub const ALLOW_MORE: Word = Word(
    "최대 {cost} 더 허용하고 이어 하기",
    "Allow up to {cost} more and resume",
);
pub const GO_ON_FOR: Word = Word("이 금액으로 이어서 번역하기", "Resume at this cost");

pub const GOES_ON_MEANWHILE: Word = Word(
    "창을 최소화하거나 게임을 해도 번역은 계속돼요. 게임을 끈 뒤에 번역을 넣어요.",
    "Translation continues when you minimize moru or play. It’s added when you quit the game.",
);
pub const GOES_ON_ANYWHERE: Word = Word(
    "다른 모드팩을 보는 동안에도 계속 번역해요",
    "Translation continues while you browse your modpacks",
);
pub const ELSEWHERE_MEANWHILE: Word = Word(
    "기다리는 동안 다른 모드팩을 보거나 게임을 해도 돼요",
    "You can browse modpacks or play while you wait",
);
pub const CLOSING_STOPS: Word = Word(
    "창을 닫으면 번역이 멈춰요. 모루를 다시 켜면 알아서 이어 가요.",
    "Closing moru pauses the translation. It resumes automatically when you reopen it.",
);
pub const CLOSING_IS_FINE: Word = Word(
    "창을 닫아도 돼요. 한도가 풀린 뒤 모루를 켜면 알아서 이어 가요.",
    "You can close moru. Reopen it after the limit resets and translation will resume.",
);
pub const PLAY_AFTER_THAT: Word = Word(
    "번역 파일을 다 쓴 뒤에 플레이할 수 있어요",
    "You can play once the translation files are ready",
);
pub const LINES_ARE_SAVED: Word = Word("끝낸 줄은 저장했어요", "Completed lines are saved");
pub const FINISH_TO_ADD: Word = Word(
    "끝낸 줄은 저장했어요. 번역을 마쳐야 게임에 넣을 수 있어요.",
    "Completed lines are saved. Finish the translation to add it to your game.",
);

pub const STOP_ASK: Word = Word("여기서 번역을 그만둘까요?", "Stop translating here?");
pub const STOP_KEEPS: Word = Word(
    "지금 하는 일에서 빠져요. 번역한 줄은 이 컴퓨터에 남아 나중에 이어서 할 수 있어요.",
    "This removes the job from the queue. Completed lines stay on this computer so you can resume later.",
);
pub const STOP_COSTS: Word = Word(
    "이미 쓴 돈은 돌려받을 수 없어요",
    "Charges for work already done aren’t refundable",
);
pub const KEEP_GOING: Word = Word("계속 번역하기", "Keep translating");

pub const CLOSE_ASK: Word = Word(
    "창을 닫으면 번역이 잠시 멈춰요",
    "Closing moru pauses the translation",
);
pub const CLOSE_SAYS: Word = Word(
    "모루를 다시 켜면 끝낸 줄 다음부터 알아서 이어 가요",
    "Reopen moru and translation resumes automatically from the next line",
);
pub const CLOSE_WINDOW: Word = Word("창 닫기", "Close moru");
pub const MINIMIZE: Word = Word("최소화하고 계속하기", "Minimize and keep translating");

pub const IN_BROWSER: Word = Word("브라우저에서 로그인해 주세요", "Sign in in your browser");
pub const CANCEL_SIGN_IN: Word = Word("로그인 그만두기", "Stop waiting for sign-in");
pub const SIGN_IN_FAILED: Word = Word("로그인을 마치지 못했어요", "Could not finish signing in");
pub const OTHER_AIS: Word = Word("다른 AI 고르기", "Choose another AI");
pub const CONNECT_AI: Word = Word("AI 연결하기", "Connect an AI");

// --- The work from close by ---

pub const FILES_AT_WORK: Word = Word("파일별 진행 상황", "Progress by file");
pub const NO_FILE_YET: Word = Word(
    "파일을 읽기 시작하면 진행 상황이 여기에 보여요",
    "Progress appears when the files are being read",
);
pub const AT_ONCE: Word = Word("한 번에 보내는 요청 수", "Simultaneous requests");
pub const FEWER_AT_ONCE: Word = Word("요청 수 줄이기", "Fewer requests");
pub const MORE_AT_ONCE: Word = Word("요청 수 늘리기", "More requests");
pub const AT_ONCE_SAYS: Word = Word(
    "한 번에 많이 보내면 AI의 사용 한도에 더 빨리 닿을 수 있어요",
    "More requests may reach the provider’s rate limit sooner",
);
pub const SLOWED: Word = Word(
    "지금은 AI의 속도 제한 때문에 {n}개씩 보내요",
    "Sending {n} at a time for now because of the provider’s rate limit",
);
pub const DONE_OF: Word = Word("{done} / {total}줄", "{done} / {total} {total|line|lines}");
pub const SAVE_LOG: Word = Word("기록 저장하기", "Save log");

// --- What keeps it ---

/// What only the person can put right: its title, and what there is to know or to do about it. `{name}` is the account
/// that pays.
pub fn trouble(trouble: Trouble) -> (Word, Word) {
    match trouble {
        Trouble::Approval => (
            Word("이어서 번역할까요?", "Resume translation?"),
            Word(
                "남은 {lines}줄을 번역하는 값이에요",
                "The cost of the remaining {lines} {lines|line|lines}",
            ),
        ),
        Trouble::Budget => (
            Word(
                "{cost}을 넘기 전에 멈췄어요",
                "Paused before going over {cost}",
            ),
            Word(
                "번역을 시작할 때 안내한 요금 한도예요",
                "That’s the spending limit shown before you started",
            ),
        ),
        Trouble::Credit => (
            Word(
                "{name}에 충전한 돈을 다 썼어요",
                "Your {name} balance has run out",
            ),
            Word(
                "{name} 계정에 충전하거나 다른 AI로 이어서 번역해 주세요",
                "Top up your {name} account or resume with another AI",
            ),
        ),
        Trouble::SignIn => (
            Word("다시 로그인해 주세요", "Sign in again"),
            Word(
                "{name} 계정에 다시 로그인하면 이어서 번역해요",
                "Sign back in to your {name} account to resume translation",
            ),
        ),
        Trouble::Model => (
            Word(
                "이 AI를 더는 쓸 수 없어요",
                "This AI is no longer available",
            ),
            Word(
                "다른 AI를 고르면 이어서 번역해요",
                "Choose another AI to resume translation",
            ),
        ),
        Trouble::Folder => (
            Word(
                "모드팩 폴더를 찾지 못했어요",
                "Couldn’t find the modpack folder",
            ),
            Word(
                "끝낸 줄은 저장했어요. 옮긴 폴더를 고르면 이어서 번역해요.",
                "Completed lines are saved. Select the new folder to resume.",
            ),
        ),
        Trouble::MapPack => (
            Word(
                "고른 리소스팩을 찾지 못했어요",
                "Couldn’t find the resource pack you chose",
            ),
            Word(
                "끝낸 줄은 저장했어요. 파일을 다시 고르면 이어서 번역해요.",
                "Completed lines are saved. Choose the file again to resume.",
            ),
        ),
        Trouble::Version => (
            Word("모드팩 버전이 바뀌었어요", "The modpack version changed"),
            Word(
                "새 버전과 바뀐 줄을 확인하고 이어서 번역해 주세요",
                "Check the new version for changed lines before resuming",
            ),
        ),
        Trouble::Nothing => (
            Word("더 번역할 줄이 없어요", "There’s nothing left to translate"),
            Word("", ""),
        ),
        Trouble::Batch => (
            Word(
                "AI가 느긋한 번역을 받지 않았어요",
                "The AI didn’t accept the no-rush request",
            ),
            Word(
                "끝낸 줄은 저장했어요. 다음 줄부터 다시 시작할 수 있어요.",
                "Completed lines are saved. You can resume at the next line.",
            ),
        ),
        Trouble::Disk => (
            Word("저장 공간이 모자라요", "Your disk is full"),
            Word(
                "끝낸 줄은 저장했어요. 공간을 비우고 다시 확인해 주세요.",
                "Completed lines are saved. Free up some space, then check again.",
            ),
        ),
        Trouble::Trouble => (
            Word(
                "같은 문제가 반복돼 번역을 멈췄어요",
                "Translation paused after repeated errors",
            ),
            Word(
                "끝낸 줄은 저장했어요. 다음 줄부터 다시 시작할 수 있어요.",
                "Completed lines are saved. You can resume at the next line.",
            ),
        ),
    }
}

/// Nobody is signed in with a key: it was refused.
pub const KEY_REFUSED: Word = Word(
    "{name}에서 API 키를 받지 않아요",
    "{name} didn’t accept your API key",
);
pub const KEY_REFUSED_SAYS: Word = Word(
    "키를 다시 넣거나 다른 AI를 고르면 이어서 번역해요",
    "Enter the key again or choose another AI to resume translation",
);
pub const DISK_LEFT: Word = Word(
    "{disk}에 {free}가 남았어요. 공간을 비우고 다시 확인해 주세요.",
    "{disk} has {free} free. Free up some space, then check again.",
);
pub const THIS_DISK: Word = Word("디스크", "Your disk");

pub fn remedy(remedy: Remedy) -> Word {
    match remedy {
        Remedy::SeePrice => GO_ON_FOR,
        Remedy::SignIn => Word("다시 로그인하기", "Sign in again"),
        Remedy::TopUp => Word("충전하러 가기", "Top up balance"),
        Remedy::ChooseAi => OTHER_AIS,
        Remedy::FindFolder => Word("모드팩 폴더 고르기", "Choose a modpack folder"),
        Remedy::FindPack => Word("리소스팩 고르기", "Choose the resource pack"),
        Remedy::CheckAgain => Word("바뀐 줄 확인하기", "Check for changes"),
        Remedy::Resume => RESUME,
        Remedy::OtherPack => TO_PACKS,
    }
}

/// What a reviewer says to a line it changed, unless that only repeats the kind it stands under.
pub fn reason_of_fix(fix: &Fix, kind: &str) -> Option<SharedString> {
    let plain = |words: &str| {
        words
            .split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let reason = fix.reason.as_ref()?;
    let said = plain(reason);
    let repeats = said == plain(kind) || said == format!("{:?}", fix.fault).to_lowercase();
    (!repeats).then(|| reason.clone())
}

/// Why somebody could not be signed in.
pub fn sign_in_failure(cause: &str, cx: &App) -> SharedString {
    named(SIGN_IN_FAILURES, cause, language(cx)).unwrap_or_else(|| SIGN_IN_FAILED.say(cx))
}

const SIGN_IN_FAILURES: &[(&str, Word)] = &[
    (
        "denied",
        Word(
            "로그인이 허용되지 않았어요. 다시 로그인해 주세요.",
            "Your sign-in was denied. Sign in again.",
        ),
    ),
    (
        "timed-out",
        Word(
            "브라우저에서 로그인할 시간이 지났어요. 다시 로그인하거나 다른 방법으로 연결해 주세요.",
            "Time ran out before you finished signing in. Sign in again or connect another way.",
        ),
    ),
    (
        "cancelled",
        Word("로그인을 그만뒀어요", "You stopped signing in"),
    ),
    (
        "browser",
        Word(
            "로그인 페이지를 열지 못했어요. 기본 브라우저를 확인해 주세요.",
            "We couldn’t open the sign-in page. Check your default browser.",
        ),
    ),
    (
        "in-use",
        Word(
            "다른 모루 창에서 ChatGPT를 쓰고 있어요. 그 창을 닫고 다시 해 보세요.",
            "Another moru window is using this ChatGPT connection. Close that window and try again.",
        ),
    ),
    (
        "keychain",
        Word(
            "이 컴퓨터의 암호 저장소가 잠겨 있어요. 잠금을 풀고 다시 해 보세요.",
            "Your computer’s keychain is locked. Unlock it and try again.",
        ),
    ),
    (
        "storage",
        Word(
            "연결 정보를 읽거나 저장하지 못했어요. 남은 저장 공간과 모루 폴더의 권한을 확인해 주세요.",
            "We couldn’t read or save the connection details. Check the available disk space and permissions for the moru folder.",
        ),
    ),
    (
        "network",
        Word(
            "ChatGPT에 연결하지 못했어요. 인터넷 연결을 확인하고 다시 해 보세요.",
            "We couldn’t connect to ChatGPT. Check your internet connection and try again.",
        ),
    ),
    (
        "unverified",
        Word(
            "ChatGPT에 로그인했는지 확인하지 못했어요. 다시 로그인해 주세요.",
            "We couldn’t verify your ChatGPT sign-in. Sign in again.",
        ),
    ),
    (
        "clock",
        Word(
            "컴퓨터의 날짜와 시간이 맞지 않아요. 시계를 맞추고 다시 로그인해 주세요.",
            "Your computer’s date and time are off. Set the clock and sign in again.",
        ),
    ),
    (
        "not-eligible",
        Word(
            "지금 계정이나 워크스페이스, 요금제로는 연결할 수 없어요. 다른 계정이나 방법으로 연결해 주세요.",
            "Your account, workspace or plan doesn’t support this connection. Try another account or connection method.",
        ),
    ),
    (
        "model",
        Word(
            "이 계정으로는 고른 AI를 쓸 수 없어요. 다른 AI를 골라 주세요.",
            "You can’t use this AI with your account. Choose another AI.",
        ),
    ),
    (
        "wrong-account",
        Word(
            "다른 ChatGPT 계정으로 로그인했어요. 원래 계정을 고르거나 지금 계정을 새로 추가해 주세요.",
            "You signed in with a different ChatGPT account. Choose the original account or add this one.",
        ),
    ),
    (
        "expired",
        Word(
            "로그인이 풀렸어요. 다시 로그인해 주세요.",
            "You’re signed out. Sign in again.",
        ),
    ),
    (
        "consent",
        Word(
            "모루에 요금제를 쓸 권한이 없어요. 다시 로그인할 때 허용하거나 다른 방법으로 연결해 주세요.",
            "moru doesn’t have permission to use your plan. Sign in again to allow it or connect another way.",
        ),
    ),
    (
        "changed",
        Word(
            "연결한 계정이 바뀌었어요. 쓸 계정을 확인하고 다시 시작해 주세요.",
            "The connected account changed. Check which account you want to use and start again.",
        ),
    ),
    (
        "busy",
        Word(
            "ChatGPT에 로그인하거나 로그아웃하는 중이에요. 끝나면 다시 해 보세요.",
            "ChatGPT is still signing you in or out. Try again when it’s done.",
        ),
    ),
    (
        "unrevoked",
        Word(
            "이 컴퓨터에서는 로그아웃했어요. ChatGPT 설정에서 모루 연결도 확인해 주세요.",
            "You’re signed out on this computer. Check the connection to moru in your ChatGPT settings too.",
        ),
    ),
    (
        "not-installed",
        Word(
            "이 컴퓨터에 Claude Code가 없어요. 설치한 뒤 다시 해 보세요.",
            "Claude Code isn’t installed on this computer. Install it and try again.",
        ),
    ),
    (
        "too-old",
        Word(
            "Claude Code 버전이 너무 오래됐어요. 업데이트한 뒤 다시 해 보세요.",
            "This version of Claude Code is too old. Update it and try again.",
        ),
    ),
];
