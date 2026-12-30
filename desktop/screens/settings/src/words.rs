//! What this screen says.

use std::time::Duration;

use gpui::{App, SharedString};
use moru_frame::{
    Word, is_korean,
    starting::{AFTER, ARGS, BEFORE, VARIABLES, WINDOW},
};

use crate::data::{Also, Care, Lost, Names, Own, OwnMemory, Speech, Thing, Thrown};

fn both(ko: String, en: String, cx: &App) -> SharedString {
    if is_korean(cx) { ko } else { en }.into()
}

/// 「8GB」
pub fn gigabytes(mb: u32) -> String {
    format!("{}GB", (mb + 512) / 1024)
}

/// 「5.1GB」, and 「96MB」 for what is smaller than that. What is there is never 「0MB」.
pub fn size(bytes: u64) -> SharedString {
    let mb = bytes.div_ceil(1 << 20);
    match mb < 1000 {
        true => format!("{mb}MB"),
        false => format!("{:.1}GB", mb as f64 / 1024.),
    }
    .into()
}

pub const FOR_ALL: Word = Word(
    "따로 바꾸지 않은 모드팩에 쓰는 설정이에요",
    "Defaults for modpacks without their own settings",
);
pub const AT_ONCE_KEPT: Word = Word("바꾸면 바로 저장해요", "Changes are saved automatically");

pub const ON: Word = Word("켜짐", "On");
pub const OFF: Word = Word("꺼짐", "Off");
pub const AUTOMATIC: Word = Word("자동", "Auto");
pub const ADD: Word = Word("추가하기", "Add");
pub const REMOVE: Word = Word("지우기", "Remove");
pub const OPEN: Word = Word("열기", "Open");
pub const NOTIFY: Word = Word("알림", "Notifications");
pub const TRANSLATION_DATA: Word = Word("번역 자료", "Translation data");
pub const SHARING_REPORTS: Word = Word("공개와 보고", "Sharing & reports");
pub const SHARE_MODS: Word = Word("모드별 번역도 공개", "Publish individual mod translations");
pub const PROPOSE_TERMS: Word = Word("용어 제안", "Suggest terms");
pub const REPORT_ERRORS: Word = Word("실패 건수 보고", "Report failed translation counts");
pub const REPORT_UNTRANSLATABLE: Word = Word("번역 불가 보고", "Report untranslatable files");
pub const WHEN_SIGNED_IN: Word = Word(
    "공개할 때 · 로그인 필요",
    "When publishing · sign-in required",
);
pub const WHEN_PUBLIC: Word = Word(
    "공개하는 모드팩 · 로그인 없이도 · 용어·키 범위·모델·설치 ID",
    "Published modpacks · also without sign-in · terms, key scopes, model, installation ID",
);
pub const REPORT_SCOPE: Word = Word(
    "공개한 뒤 · 로그인 필요 · 건수·설치 ID·앱 버전·언어",
    "After publishing · sign-in required · counts, installation ID, app version, languages",
);

pub const CLOSES: Word = Word(
    "게임을 켜면 모루 창 숨기기",
    "Hide moru when the game starts",
);
pub const CLOSES_FOR: Word = Word(
    "창을 숨겨도 번역과 받기는 계속돼요",
    "Translations and downloads continue while the window is hidden",
);

pub const MANGCHI: Word = Word("망치 모드", "Mangchi mod");
pub const ASKS: Word = Word("켤 때 묻기", "Ask at launch");
pub const PUTS: Word = Word("묻지 않고 넣기", "Add without asking");

pub const OWN: Word = Word("따로 설정한 모드팩", "Modpacks with custom settings");

/// 「램 12GB, 게임 창」
pub fn own(pack: &Own, cx: &App) -> SharedString {
    let memory = pack.memory.map(|memory| {
        let much = match memory {
            OwnMemory::ByMods => AUTOMATIC.say(cx),
            OwnMemory::Megabytes(mb) => gigabytes(mb).into(),
        };
        both(
            format!("게임에 쓸 램 {much}"),
            format!("Game memory {much}"),
            cx,
        )
    });
    let others = pack.others.iter().map(|other| {
        let word = match other {
            Also::Window => WINDOW,
            Also::Java => JAVA,
            Also::Arguments => ARGS,
            Also::Before => BEFORE,
            Also::After => AFTER,
            Also::Variables => VARIABLES,
        };
        word.say(cx)
    });
    let all: Vec<_> = memory.into_iter().chain(others).collect();
    all.join(", ").into()
}

pub const FOR_EXPERTS: Word = Word("전문가용", "Advanced");
pub const FOR_EXPERTS_IS: Word = Word(
    "자바, JVM 인자, 실행 명령과 환경 변수를 바꿔요",
    "Change Java, JVM arguments, launch commands and environment variables",
);

pub const JAVA: Word = Word("자바", "Java");
pub const JAVA_FOR: Word = Word(
    "마인크래프트 버전에 맞는 자바를 골라요",
    "Choose a Java runtime for each Minecraft version",
);
pub const PICK_JAVA: Word = Word("자바 고르기", "Choose Java");
pub const FOR_EACH: Word = Word(
    "마인크래프트 버전마다 자바를 하나씩 골라요",
    "Choose one Java runtime for each Minecraft version",
);
pub const LOOK_AGAIN: Word = Word("다시 찾기", "Scan again");
pub const LOOKING: Word = Word("찾고 있어요", "Scanning");
pub const OURS: Word = Word("모루가 받은 자바", "Installed by moru");
pub const NOT_HERE: Word = Word("이 버전의 자바가 없어요", "This version isn’t installed");
pub const COMES: Word = Word(
    "이 버전을 켤 때 모루가 받아요",
    "moru downloads it with the first game that needs it",
);
pub const GET: Word = Word("받기", "Download");
pub const TRY: Word = Word("시험하기", "Test");
pub const TRYING: Word = Word("시험하고 있어요", "Testing");
pub const FORGET: Word = Word("목록에서 빼기", "Take off the list");
pub const NARROW: Word = Word(
    "32비트라 램을 1.5GB까지만 쓸 수 있어요",
    "This 32-bit version can use only 1.5GB",
);
pub const GONE: Word = Word(
    "골라 둔 자바가 없어져서 모루가 받은 자바로 켜요",
    "The one you picked is gone, so moru’s own is used",
);

/// 「1.20.5 – 1.21.11」, 「26.1+」, 「≤ 1.16.5」
pub fn versions((first, last): &(SharedString, SharedString)) -> SharedString {
    match (&**first, &**last) {
        ("", last) => format!("≤ {last}"),
        (first, "") => format!("{first}+"),
        (first, last) if first == last => first.to_owned(),
        (first, last) => format!("{first} – {last}"),
    }
    .into()
}

pub fn java_of(number: u32, cx: &App) -> SharedString {
    both(format!("자바 {number}"), format!("Java {number}"), cx)
}

pub fn getting(percent: u8, cx: &App) -> SharedString {
    both(
        format!("받고 있어요 {percent}%"),
        format!("Downloading {percent}%"),
        cx,
    )
}

/// 「잘 실행돼요 (0.2초)」
pub fn runs(took: Duration, cx: &App) -> SharedString {
    let seconds = took.as_secs_f32();
    both(
        format!("잘 실행돼요 ({seconds:.1}초)"),
        format!("Runs correctly ({seconds:.1} s)"),
        cx,
    )
}

pub fn fails(why: &str, cx: &App) -> SharedString {
    both(
        format!("실행되지 않아요: {why}"),
        format!("It doesn’t run: {why}"),
        cx,
    )
}

pub const LEAST: Word = Word("처음에 쓸 램", "Starting memory");
pub const LEAST_FOR: Word = Word(
    "게임을 켤 때 미리 확보할 램이에요",
    "Memory reserved at launch",
);
pub const FOR_NEXT: Word = Word(
    "다음에 번역할 때부터 써요",
    "Your next translation will use these settings",
);
pub const INTO: Word = Word("번역할 언어", "Translate into");
pub const INTO_FOR: Word = Word("새로 번역할 때 쓸 언어예요", "Used for new translations");
pub const AI: Word = Word("번역할 AI", "AI model");
pub const NO_AI: Word = Word(
    "번역할 AI를 연결해 주세요",
    "Connect an AI to start translating",
);
pub const AIS: Word = Word("AI 연결", "AI connections");
pub const CARE: Word = Word("꼼꼼함", "Quality");

pub fn care(care: Care) -> Word {
    match care {
        Care::Fast => Word("빠르게", "Quick"),
        Care::Even => Word("알맞게", "Balanced"),
        Care::Best => Word("가장 좋게", "Best quality"),
    }
}

/// What it does for that.
pub fn care_for(care: Care) -> Word {
    match care {
        Care::Fast => Word(
            "번역하고 어색한 줄만 다시 봐요",
            "Translate, then check only the lines that seem off",
        ),
        Care::Even => Word(
            "아이템 이름을 통일하고 번역한 뒤 모든 줄을 다시 봐요",
            "Use consistent item names, then translate and check every line",
        ),
        Care::Best => Word(
            "더 좋은 AI로 이름을 통일하고 번역한 뒤 모든 줄을 다시 봐요",
            "Use a more capable AI for consistent names, translation and a full review",
        ),
    }
}

pub const SPEECH: Word = Word("한국어 말투", "Korean tone");
pub const SPEECH_FOR: Word = Word(
    "대상에 어울리는 말투를 정해요",
    "Choose how formal the translated text sounds",
);
pub fn speech(speech: Speech) -> Word {
    match speech {
        Speech::Automatic => AUTOMATIC,
        Speech::Polite => Word("존댓말", "Polite"),
        Speech::Casual => Word("반말", "Casual"),
        Speech::Familiar => Word("하게체", "Familiar"),
    }
}

pub const NAMES: Word = Word("처음 보는 이름", "New names");
pub const NAMES_FOR: Word = Word(
    "새 이름을 뜻으로 옮길지 소리 나는 대로 적을지 정해요",
    "Choose whether to translate new names by meaning or spell them as they sound",
);

pub fn names(names: Names) -> Word {
    match names {
        Names::Automatic => AUTOMATIC,
        Names::Meaning => Word("뜻으로", "Meaning"),
        Names::Sound => Word("소리대로", "Sound"),
    }
}

pub const BUDGET: Word = Word("번역 비용 한도", "Spending limit");
pub const BUDGET_FOR: Word = Word(
    "이 금액을 넘기 전에 멈추고 물어봐요",
    "moru stops and asks before going over the limit",
);
pub const AS_SAID: Word = Word("시작할 때 알려 준 만큼", "Use starting estimate");
pub const OWN_LIMIT: Word = Word("직접 정하기", "Set a limit");
pub const LIMIT: Word = Word("번역 하나에 쓸 금액", "Limit per translation");
/// Prices are said in won in Korean, and in dollars in English.
pub const COINS: Word = Word("원", "USD");

pub const LOOKS_FIRST: Word = Word(
    "moru.gg에서 무료 번역 찾기",
    "Look for free translations on moru.gg",
);
pub const LOOKS_FIRST_FOR: Word = Word(
    "버전이 맞으면 모드팩 아래에 넣기 단추가 보여요",
    "Show an Add button when a translation matches the version",
);
pub const PUTS_IN: Word = Word("끝나면 게임에 넣기", "Add to game when finished");
pub const PUTS_IN_FOR: Word = Word(
    "끄면 번역한 파일만 이 컴퓨터에 남겨요",
    "Turn off to save the files without changing your game",
);
pub const GOES_ON: Word = Word(
    "사용 한도가 풀리면 이어서 번역하기",
    "Resume when the usage limit resets",
);
pub const GOES_ON_FOR: Word = Word(
    "끄면 직접 이어서 번역하기를 누를 때까지 기다려요",
    "Turn off to wait until you choose Resume translation",
);
pub const SHARES: Word = Word(
    "다음부터 묻지 않고 올리기",
    "Upload future translations without asking",
);
pub const SHARES_FROM_THERE: Word = Word(
    "번역이 끝난 뒤 공개할 내용을 보고 켤 수 있어요",
    "You can enable this after reviewing what will be public when a translation finishes",
);
pub const SHARES_NAMED: Word = Word(
    "나중에 moru.gg에서 지울 수 있어요",
    "You can delete it on moru.gg later",
);
pub const SHARES_UNNAMED: Word = Word(
    "로그인하지 않고 올리면 나중에 지울 수 없어요",
    "If you upload without signing in, you can’t delete it later",
);
pub const SKIPS: Word = Word("번역에서 늘 빼는 모드", "Always skip these mods");
pub const SKIPS_FOR: Word = Word(
    "×로 목록에서 빼면 다음부터 다시 번역해요",
    "Remove a mod with × to translate it again next time",
);
pub const MOD_ID: Word = Word("모드 ID", "Mod ID");

/// What a press on one of them does.
pub fn translate_again(id: &str, cx: &App) -> SharedString {
    both(
        format!("{id}: 다시 번역하기"),
        format!("{id}: translate it again"),
        cx,
    )
}
pub const WAKING: Word = Word("번역 기능을 준비하고 있어요", "Getting translation ready");

pub const FILES: Word = Word("파일과 받기", "Files & downloads");
pub const FOLDER: Word = Word("모드팩 폴더", "Modpack folder");
pub const FOLDER_FOR: Word = Word(
    "모루 폴더에 있는 모드팩과 월드를 모두 다른 곳으로 옮겨요",
    "Move all modpacks and worlds in the moru folder to a new location",
);
pub const MOVE: Word = Word("옮기기", "Move");
pub const COUNTING: Word = Word("크기를 재고 있어요", "Measuring");

/// 「모드팩 5.1GB, 함께 쓰는 파일 3.9GB」
pub fn uses(packs: u64, shared: u64, cx: &App) -> SharedString {
    let (packs, shared) = (size(packs), size(shared));
    both(
        format!("모드팩 {packs}, 함께 쓰는 파일 {shared}"),
        format!("Modpacks: {packs}, files used by multiple modpacks: {shared}"),
        cx,
    )
}

pub fn free(bytes: u64, cx: &App) -> SharedString {
    let size = size(bytes);
    both(format!("{size} 남음"), format!("{size} free"), cx)
}

pub const LOCKED: Word = Word(
    "이 폴더에 파일을 쓸 수 없어요. 다른 곳으로 옮겨 주세요.",
    "moru can’t write here. Move the folder somewhere else.",
);
pub const SPARE: Word = Word("지워도 되는 파일", "Unused files");

/// 「1.2GB 비우기」
pub fn free_up(bytes: u64, cx: &App) -> SharedString {
    let size = size(bytes);
    both(format!("{size} 비우기"), format!("Free up {size}"), cx)
}

pub const FREEING: Word = Word("비우고 있어요", "Clearing");
pub const NOTHING_TO_FREE: Word = Word("비울 파일이 없어요", "Nothing to clear");

pub const TRASH: Word = Word("최근 지운 항목", "Recently deleted");
pub const TRASH_FOR: Word = Word(
    "30일 뒤에 자동으로 지워져요. 그전에는 모드팩과 월드, 번역 작업을 되돌릴 수 있어요.",
    "Items are permanently deleted after 30 days. Until then, you can restore modpacks, worlds and translation jobs.",
);
pub const NOTHING_THROWN: Word = Word("최근에 지운 항목이 없어요", "No recently deleted items");
pub const BRING_BACK: Word = Word("되돌리기", "Restore");
pub const PACK_FIRST: Word = Word("모드팩부터 되돌려 주세요", "Restore the modpack first");

/// 「2.4GB 완전히 지우기」
pub fn empty(bytes: u64, cx: &App) -> SharedString {
    let size = size(bytes);
    both(
        format!("{size} 완전히 지우기"),
        format!("Delete {size} permanently"),
        cx,
    )
}

/// 「모두 보기 (12)」
pub fn all_thrown(count: usize, cx: &App) -> SharedString {
    both(
        format!("모두 보기 ({count})"),
        format!("Show all ({count})"),
        cx,
    )
}

/// 「월드 3개」
fn worlds(count: usize, is_korean: bool) -> String {
    match (is_korean, count) {
        (true, count) => format!("월드 {count}개"),
        (false, 1) => "1 world".to_owned(),
        (false, count) => format!("{count} worlds"),
    }
}

/// 「번역 작업 2개」
fn translations(count: usize, is_korean: bool) -> String {
    match (is_korean, count) {
        (true, count) => format!("번역 작업 {count}개"),
        (false, 1) => "1 translation job".to_owned(),
        (false, count) => format!("{count} translation jobs"),
    }
}

/// 「COBBLEVERSE의 번역」 for one, and for everything else what it is called itself.
pub fn thrown(one: &Thrown, cx: &App) -> SharedString {
    let name = &one.name;
    match one.what {
        Thing::Translation { .. } => both(
            format!("{name}의 번역"),
            format!("Translation for {name}"),
            cx,
        ),
        _ => name.clone(),
    }
}

/// 「모드팩, 월드 3개」, 「COBBLEVERSE의 월드」, 「직접 고친 12줄」
pub fn thing(what: &Thing, cx: &App) -> SharedString {
    match what {
        Thing::Pack { worlds: 0 } => Word("모드팩", "Modpack").say(cx),
        Thing::Pack { worlds: count } => {
            let (of, count) = (
                Word("모드팩", "Modpack").say(cx),
                worlds(*count, is_korean(cx)),
            );
            format!("{of}, {count}").into()
        }
        Thing::World { pack, .. } => both(format!("{pack}의 월드"), format!("World in {pack}"), cx),
        Thing::Translation { by_hand: 0 } => SharedString::default(),
        Thing::Translation { by_hand: 1 } => Word("직접 고친 1줄", "1 line edited").say(cx),
        Thing::Translation { by_hand } => both(
            format!("직접 고친 {by_hand}줄"),
            format!("{by_hand} lines edited"),
            cx,
        ),
    }
}

pub const REALLY_EMPTY: Word = Word(
    "최근 지운 항목을 모두 완전히 지울까요?",
    "Permanently delete all these items?",
);
pub const EMPTY: Word = Word("완전히 지우기", "Delete permanently");

/// The last line of the list, for what can't be had back from there.
pub fn files_too(count: usize, cx: &App) -> SharedString {
    match (is_korean(cx), count) {
        (true, 1) => "파일 1개는 여기서 되돌릴 수 없어요".to_owned(),
        (false, 1) => "One file can’t be restored here".to_owned(),
        (true, count) => format!("모드와 다른 파일 {count}개는 여기서 되돌릴 수 없어요"),
        (false, count) => format!("These {count} mods and other files can’t be restored here"),
    }
    .into()
}

/// Everything that goes: 「모드팩 2개, 월드 5개, 모드와 다른 파일 14개가 사라져요. 되돌릴 수 없어요.」
pub fn goes_for_good(lost: Lost, cx: &App) -> SharedString {
    let is_korean = is_korean(cx);
    let packs = match (is_korean, lost.packs) {
        (true, count) => format!("모드팩 {count}개"),
        (false, 1) => "1 modpack".to_owned(),
        (false, count) => format!("{count} modpacks"),
    };
    let files = match (is_korean, lost.files) {
        (true, 1) => "파일 1개".to_owned(),
        (false, 1) => "1 file".to_owned(),
        (true, count) => format!("모드와 다른 파일 {count}개"),
        (false, count) => format!("{count} mods and other files"),
    };
    let all = [
        (lost.packs, packs),
        (lost.worlds, worlds(lost.worlds, is_korean)),
        (
            lost.translations,
            translations(lost.translations, is_korean),
        ),
        (lost.files, files),
    ];
    let all = all.into_iter().filter(|(count, _)| *count > 0);
    let all: Vec<_> = all.map(|(_, words)| words).collect();
    match (is_korean, &all[..]) {
        (true, all) => format!("{}가 사라져요. 되돌릴 수 없어요.", all.join(", ")),
        (false, all) => {
            let all = match all {
                [one, other] => format!("{one} and {other}"),
                [before @ .., last] if !before.is_empty() => {
                    format!("{}, and {last}", before.join(", "))
                }
                all => all.join(", "),
            };
            format!("You’ll lose {all}. This can’t be undone.")
        }
    }
    .into()
}

pub const LAUNCHERS: Word = Word(
    "다른 런처에서 찾은 모드팩",
    "Modpacks found in other launchers",
);
pub const ADD_FOLDER: Word = Word("폴더 추가하기", "Add folder");
pub const NO_LAUNCHERS: Word = Word("찾은 모드팩이 없어요", "None were found");
/// For one that somebody has pointed out and that has no packs in it.
pub const FOLDER_ADDED: Word = Word("추가한 폴더", "Added folder");

pub const SPEED: Word = Word("받는 속도", "Download speed");
pub const SPEED_FOR: Word = Word(
    "인터넷이 느려지면 받는 속도를 낮춰 보세요",
    "Limit download speed to leave room for other apps",
);
pub const NO_LIMIT: Word = Word("제한 없이", "Unlimited");

pub fn speed(megabytes: u32, _: &App) -> SharedString {
    format!("{megabytes}MB/s").into()
}

pub const AT_ONCE: Word = Word("한 번에 받는 파일", "Simultaneous downloads");
pub const AT_ONCE_FOR: Word = Word(
    "자주 끊기면 자동으로 두세요",
    "Choose Auto if downloads often stall",
);

pub fn at_once(count: u32, cx: &App) -> SharedString {
    both(format!("{count}개"), format!("{count}"), cx)
}

pub const LANGUAGE: Word = Word("언어", "Language");
pub const LANGUAGE_FOR: Word = Word(
    "모루의 메뉴와 설명에 쓸 언어예요",
    "Choose the language for moru’s menus and descriptions",
);
pub const BRIGHTNESS: Word = Word("밝기", "Appearance");
pub const BRIGHTNESS_FOR: Word = Word("눈이 편한 화면을 고르세요", "Choose a light or dark window");
pub const DARK: Word = Word("어둡게", "Dark");
pub const LIGHT: Word = Word("밝게", "Light");
pub const VERSION: Word = Word("모루 버전", "moru version");
pub const UP_TO_DATE: Word = Word("최신 버전이에요", "You’re up to date");
pub const LOGS: Word = Word("모루 기록", "moru logs");

pub const MOVING: Word = Word("모드팩 폴더를 옮기고 있어요", "Moving your modpack folder");
pub const MOVING_IS: Word = Word(
    "다 옮기면 모루가 다시 켜져요. 그만두면 원래 폴더를 그대로 써요.",
    "moru restarts after the move. Stop to keep using the original folder.",
);
pub const STOP: Word = Word("그만두기", "Stop");
