//! What this screen says.

use gpui::{App, SharedString};
use moru_frame::{
    Language, NoCurseForge, Word, curseforge,
    words::{self as common, language},
};

pub use self::{done::*, map::*, start::*, work::*};
use crate::{
    data::{Hold, Kind, Pack, Problem, Purpose, Status, Trouble, Wait},
    figures::count,
};

mod done;
pub mod lists;
mod map;
mod start;
mod work;

/// Puts values into `{name}`, and for `{name|line|lines}` the word for one of it or for any other number.
pub fn fill(word: Word, values: &[(&str, &str)], cx: &App) -> SharedString {
    filled(&word.say(cx), values).into()
}

fn filled(template: &str, values: &[(&str, &str)]) -> String {
    let mut words = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some((before, (inside, after))) = rest
        .split_once('{')
        .and_then(|(before, tail)| Some((before, tail.split_once('}')?)))
    {
        words.push_str(before);
        let mut parts = inside.split('|');
        let name = parts.next().unwrap_or_default();
        let value = values
            .iter()
            .find_map(|(known, value)| (*known == name).then_some(*value))
            .unwrap_or_default();
        words.push_str(match (parts.next(), parts.next()) {
            (Some(one), _) if value == "1" => one,
            (Some(_), Some(other)) => other,
            _ => value,
        });
        rest = after;
    }
    words.push_str(rest);
    words
}

/// The one number a word has a place for.
pub fn counted(word: Word, name: &str, number: usize, cx: &App) -> SharedString {
    fill(word, &[(name, &count(number))], cx)
}

/// Where one gets to from a translation: back to its pack, or to all of them, as a map is no pack.
pub fn way_back(pack: &Pack) -> Word {
    match pack.map {
        true => common::PACKS,
        false => TO_PACK,
    }
}

/// `name` with 로 or 으로 behind it, as Korean needs it.
pub fn with(name: &str, cx: &App) -> String {
    match language(cx) {
        Language::Korean if closes(name) => format!("{name}으로"),
        Language::Korean => format!("{name}로"),
        Language::English => name.to_owned(),
    }
}

/// Whether a name, the way Koreans read it, ends in a consonant other than ㄹ.
fn closes(name: &str) -> bool {
    let word = name
        .rsplit(|letter: char| !letter.is_alphanumeric())
        .find(|word| !word.is_empty())
        .unwrap_or_default();
    let Some(end) = word.chars().next_back() else {
        return false;
    };
    match end {
        '가'..='힣' => !matches!((end as u32 - '가' as u32) % 28, 0 | 8),
        // 영, 삼, 육.
        '0'..='9' => matches!(end, '0' | '3' | '6'),
        _ => {
            let letters: Vec<char> = word.chars().collect();
            let upper = letters.len() > 1
                && letters[letters.len() - 2..]
                    .iter()
                    .all(char::is_ascii_uppercase);
            // Spelled out, only M and N do: 엠, 엔.
            if upper {
                return matches!(end, 'M' | 'N');
            }
            let word = word.to_ascii_lowercase();
            let vowel =
                |letter: Option<u8>| letter.is_some_and(|letter| b"aeiou".contains(&letter));
            let before = |back: usize| word.len().checked_sub(back).map(|ix| word.as_bytes()[ix]);
            // 그록, 소넷 and 팀 do; 딥시크, 스파크 and 스카우트 end in a vowel of their own.
            let short = |tail: usize| {
                (vowel(before(tail + 1)) || before(tail + 1) == Some(b'y'))
                    && !vowel(before(tail + 2))
            };
            matches!(end, 'm' | 'n' | 'M' | 'N')
                || word.ends_with("ng")
                || (word.ends_with("ck") && short(2))
                || (matches!(before(1), Some(b'k' | b'p' | b't' | b'b')) && short(1))
        }
    }
}

// --- Around every stage ---

pub const TO_PACK: Word = Word("모드팩으로 돌아가기", "Back to the modpack");
pub const BACK: Word = Word("뒤로", "Back");
pub const NO_MATCHES: Word = Word("검색어와 맞는 항목이 없어요", "Nothing matches your search");

// --- Pictures with words on them ---

pub const AFTER: Word = Word("번역", "Translated");
pub const BEFORE: Word = Word("원본", "Original");
pub const NOT_TRANSLATED: Word = Word("번역 전", "Not translated yet");
pub const REDRAWING: Word = Word("다시 그리는 중", "Redrawing");
pub const PICTURE_COMES: Word = Word("그림 불러오는 중", "Loading picture");

/// What a text is for.
pub fn kind(kind: Kind) -> Word {
    match kind {
        Kind::Language => Word("이름과 설명", "Names and descriptions"),
        Kind::Quests => Word("퀘스트", "Quests"),
        Kind::Books => Word("안내서", "Guidebooks"),
        Kind::Scripts => Word("스크립트", "Scripts"),
        Kind::Menus => Word("메뉴", "Menus"),
        Kind::Data => Word("발전 과제와 데이터", "Advancements and data"),
        Kind::World => Word("맵 속 글", "Text in the map"),
        Kind::Pictures => Word("그림", "Pictures"),
        Kind::Code => Word("코드 속 글자", "Text in code"),
    }
}

/// The same as the page of a pack has it.
pub fn purpose(purpose: Purpose) -> Word {
    match purpose {
        Purpose::Things => Word("아이템과 블록", "Items and blocks"),
        Purpose::Menus => Word("메뉴와 메시지", "Menus and messages"),
        Purpose::Books => Word("책", "Books"),
        Purpose::Quests => Word("퀘스트", "Quests"),
        Purpose::Scripts => Word("상황에 따라 뜨는 글", "Event messages"),
        Purpose::Code => Word("코드 속 글자", "Text in code"),
        Purpose::Pictures => Word("그림 속 글자", "Text in images"),
    }
}

/// A translation in a word or two: what it needs or waits for, where it does.
pub fn standing(
    status: Status,
    need: Option<Trouble>,
    waits: Option<Wait>,
    hold: Option<Hold>,
) -> Word {
    match (need, waits, hold) {
        (Some(need), ..) => match need {
            Trouble::Approval => Word("비용을 확인해 주세요", "Check the cost"),
            Trouble::Budget => Word("정한 금액을 다 썼어요", "Spending limit reached"),
            Trouble::Credit => Word("충전한 돈을 다 썼어요", "Out of AI credit"),
            Trouble::SignIn => Word("AI 로그인이 풀렸어요", "Sign in to AI"),
            Trouble::Model => Word("다른 AI를 골라 주세요", "Choose another AI"),
            Trouble::Folder => Word("폴더를 못 찾았어요", "Find the folder"),
            Trouble::MapPack => Word("리소스팩을 못 찾았어요", "Find the resource pack"),
            Trouble::Version => Word("버전이 바뀌었어요", "The version changed"),
            Trouble::Nothing => Word("번역할 줄이 없어요", "Nothing to translate"),
            Trouble::Batch => Word("반값 번역이 거절됐어요", "AI declined half-price"),
            Trouble::Disk => Word("저장 공간이 모자라요", "Your disk is full"),
            Trouble::Trouble => Word("오류로 멈췄어요", "Paused after errors"),
        },
        (_, Some(waits), _) => match waits {
            Wait::Limit => Word("한도가 풀리면 이어갈게요", "Waiting for AI limit"),
            Wait::Network => Word("인터넷이 되면 이어갈게요", "Resuming when online"),
            Wait::Silent => Word("AI가 답하면 이어갈게요", "Waiting for AI to respond"),
            Wait::Retry => Word("곧 다시 해 볼게요", "Trying again soon"),
        },
        (_, _, Some(hold)) => match hold {
            Hold::Game => Word("게임을 끄면 넣을게요", "Waiting while you play"),
            Hold::World => Word(
                "월드를 닫으면 넣을게요",
                "Waiting until you close the world",
            ),
            Hold::GameUnsure => Word("게임이 꺼져 있나요?", "Is the game closed?"),
            Hold::Folder => Word("폴더를 못 찾았어요", "Find the folder"),
            Hold::Network | Hold::Site => Word("다시 연결되면 올릴게요", "Waiting to upload"),
            Hold::Name => Word("어떤 이름으로 올릴까요?", "Name your upload"),
            Hold::Busy => Word("다른 창에서 쓰고 있어요", "In use elsewhere"),
        },
        _ => match status {
            Status::Queued => Word("차례를 기다리고 있어요", "Waiting in line"),
            Status::Running => Word("번역하고 있어요", "Translating"),
            Status::Waiting => Word("잠시 기다리고 있어요", "Waiting"),
            Status::Paused => Word("잠시 멈춰 뒀어요", "Paused"),
            Status::Needs => Word("확인해 주세요", "Take a look"),
            Status::Finishing => Word("마무리하고 있어요", "Finishing up"),
            Status::Done => Word("다 됐어요", "Done"),
            Status::Stopped => Word("그만뒀어요", "Stopped"),
        },
    }
}

/// What went wrong and what to do about it. The raw text of some says a file.
pub fn problem(problem: &Problem, cx: &App) -> SharedString {
    let code = &*problem.code;
    let word = PROBLEMS
        .iter()
        .find_map(|(known, word)| (*known == code).then_some(*word))
        .unwrap_or(match code.starts_with("signin-") {
            true => SIGN_IN_UNUSABLE,
            false => UNFINISHED,
        });
    let file = problem
        .detail
        .strip_prefix(code)
        .and_then(|rest| rest.strip_prefix(": "));
    fill(word, &[("file", file.unwrap_or(&problem.detail))], cx)
}

/// What the raw text of a map's trouble says, if it begins with a cause that is known.
pub fn cause(detail: &str, cx: &App) -> Option<SharedString> {
    let code = detail.split_once(':')?.0;
    let known = PROBLEMS.iter().any(|(known, _)| *known == code);
    let of_map = code.starts_with("world-") || code.starts_with("map-pack-");
    (known && of_map).then(|| {
        let problem = Problem {
            code: code.to_owned().into(),
            detail: detail.to_owned().into(),
        };
        self::problem(&problem, cx)
    })
}

const SIGN_IN_UNUSABLE: Word = Word(
    "AI 계정에 로그인했는지 확인하지 못했어요. 다시 로그인해 주세요.",
    "We couldn’t verify your AI sign-in. Sign in again.",
);
const UNFINISHED: Word = Word(
    "작업을 마치지 못했어요. 잠시 뒤 다시 해 보세요.",
    "We couldn’t finish this step. Try again in a moment.",
);
const DISK_FULL: Word = Word(
    "저장 공간이 모자라요. 공간을 비운 뒤 다시 해 보세요.",
    "There isn’t enough disk space. Free up some space and try again.",
);
const PROBLEMS: &[(&str, Word)] = &[
    (
        "export-empty",
        Word(
            "내보낼 번역이 없어요. 검수에서 원문으로 남는 줄을 고쳐 주세요.",
            "There’s no translation to export. In Review, fix the lines that still show the original text.",
        ),
    ),
    (
        "export-denied",
        Word(
            "여기에 파일을 저장할 수 없어요. 다른 폴더를 고르거나 이 폴더에 쓸 권한이 있는지 확인해 주세요.",
            "We can’t save files here. Choose another folder or check that you have permission to save files here.",
        ),
    ),
    (
        "export-path",
        Word(
            "폴더 경로가 너무 길거나 쓸 수 없는 이름이 있어요. 경로가 짧은 다른 폴더를 골라 주세요.",
            "The folder path is too long or contains an invalid name. Choose a folder with a shorter path.",
        ),
    ),
    (
        "export-in-use",
        Word(
            "다른 프로그램이 이 파일을 쓰고 있어요. 그 프로그램을 닫고 다시 해 보세요.",
            "Another program is using this file. Close that program and try again.",
        ),
    ),
    (
        "export-folder-gone",
        Word(
            "폴더를 찾지 못했어요. 다시 골라 주세요.",
            "We couldn’t find the folder. Choose it again.",
        ),
    ),
    (
        "made-gone",
        Word(
            "저장한 파일이 그 자리에 없어요",
            "The saved files are no longer there",
        ),
    ),
    (
        "export-folder-moved",
        Word(
            "폴더가 옮겨졌거나 바뀌었어요. 다시 골라 주세요.",
            "The folder moved or was replaced. Choose it again.",
        ),
    ),
    (
        "export-inside-pack",
        Word(
            "모드팩 폴더 밖에 저장할 곳을 골라 주세요",
            "Choose a folder outside the modpack folder",
        ),
    ),
    (
        "price-unseen",
        Word(
            "예상 비용을 확인한 뒤 단추를 다시 눌러 주세요",
            "Check the estimated cost, then press the button again",
        ),
    ),
    (
        "approval-needed",
        Word(
            "예상 비용을 확인한 뒤 단추를 다시 눌러 주세요",
            "Check the estimated cost, then press the button again",
        ),
    ),
    (
        "limit-unpriced",
        Word(
            "이 AI는 요금을 알 수 없어 정한 금액에 맞춰 멈출 수 없어요. 다른 AI를 고르거나 금액 한도를 없애 주세요.",
            "We can’t stay within your spending limit without knowing this AI’s rates. Choose another AI or remove the limit.",
        ),
    ),
    (
        "ai-missing",
        Word(
            "번역에 쓸 AI를 먼저 연결해 주세요",
            "Connect an AI to start translating",
        ),
    ),
    (
        "key-missing",
        Word(
            "번역에 쓸 AI를 먼저 연결해 주세요",
            "Connect an AI to start translating",
        ),
    ),
    (
        "ai-unknown",
        Word(
            "지금은 이 AI로 번역할 수 없어요. 다른 AI를 골라 주세요.",
            "This AI can’t translate right now. Choose another AI.",
        ),
    ),
    (
        "model-unknown",
        Word(
            "지금은 이 AI로 번역할 수 없어요. 다른 AI를 골라 주세요.",
            "This AI can’t translate right now. Choose another AI.",
        ),
    ),
    (
        "batches-out",
        Word(
            "지금 쓰는 AI가 아직 작업 중이에요. 끝나면 다른 AI로 이어서 번역할 수 있어요.",
            "The current AI is still working on your requests. You can switch to another AI when it finishes.",
        ),
    ),
    (
        "version-changed",
        Word(
            "모드팩 버전이 바뀌었어요. 지금 버전으로 번역을 새로 시작해 주세요.",
            "The modpack version changed. Start a new translation for the current version.",
        ),
    ),
    (
        "nothing-to-translate",
        Word(
            "번역할 글이 없어요. 다른 모드팩이나 맵을 골라 주세요.",
            "There is nothing to translate. Choose another modpack or map.",
        ),
    ),
    (
        "scan-cancelled",
        Word(
            "번역할 글 찾기를 그만뒀어요",
            "We stopped looking for text to translate",
        ),
    ),
    (
        "taken",
        Word(
            "moru.gg에서 받은 번역은 여기서 고치거나 올릴 수 없어요. 직접 번역한 글은 고칠 수 있어요.",
            "You can’t edit or upload a translation from moru.gg here. You can edit your own translations.",
        ),
    ),
    (
        "taken-gone",
        Word(
            "지금은 moru.gg에 이 번역이 없어요. 직접 번역할 수 있어요.",
            "This translation is no longer on moru.gg. You can make your own translation.",
        ),
    ),
    (
        "taken-broken",
        Word(
            "번역 파일이 손상됐어요. 직접 번역할 수 있어요.",
            "The translation file is damaged. You can make your own translation.",
        ),
    ),
    (
        "patch-invalid",
        Word(
            "번역 파일이 손상됐어요. 직접 번역할 수 있어요.",
            "The translation file is damaged. You can make your own translation.",
        ),
    ),
    (
        "patch-large",
        Word(
            "번역 파일이 너무 커요. 직접 번역할 수 있어요.",
            "The translation file is too large. You can make your own translation.",
        ),
    ),
    (
        "patch-empty",
        Word(
            "번역할 글이 없어요. 다른 모드팩이나 맵을 골라 주세요.",
            "There is nothing to translate. Choose another modpack or map.",
        ),
    ),
    (
        "pack-empty",
        Word(
            "이 맵의 글은 리소스팩만으로 바꿀 수 없어요. ‘맵 수정’을 골라 주세요.",
            "A resource pack alone can’t change the text in this map. Choose “Change the map” instead.",
        ),
    ),
    (
        "patch-newer",
        Word(
            "더 새로운 버전의 모루로 만든 번역이에요. 모루를 업데이트해 주세요.",
            "This translation was made with a newer version of moru. Update moru to use it.",
        ),
    ),
    (
        "patch-mismatch",
        Word(
            "다른 맵의 번역이라 이 맵에 맞는 줄이 없어요",
            "None of the lines match because this translation is for a different map",
        ),
    ),
    (
        "other-pack",
        Word(
            "다른 모드팩의 폴더예요. 번역하던 모드팩의 폴더를 골라 주세요.",
            "This folder belongs to a different modpack. Choose the folder for the modpack you were translating.",
        ),
    ),
    (
        "launcher-missing",
        Word(
            "런처를 찾지 못했어요. 직접 켜 주세요.",
            "We couldn’t find the launcher. Open it yourself.",
        ),
    ),
    (
        "game-running",
        Word(
            "마인크래프트가 켜져 있어요. 게임을 끄고 다시 눌러 주세요.",
            "Minecraft is running. Close the game and press the button again.",
        ),
    ),
    (
        "game-unsure",
        Word(
            "마인크래프트가 꺼져 있는지 알 수 없어요. 꺼져 있으면 다시 눌러 주세요.",
            "We can’t tell if Minecraft is closed. If it is, press the button again.",
        ),
    ),
    (
        "world-invalid",
        Word(
            "Java 에디션 월드를 찾지 못했어요. level.dat 파일이 있는 폴더나 ZIP을 골라 주세요.",
            "We couldn’t find a Java Edition world. Choose a folder or ZIP that contains level.dat.",
        ),
    ),
    (
        "world-several",
        Word(
            "월드가 여러 개예요. 번역할 월드의 폴더 하나만 골라 주세요.",
            "There are several worlds here. Choose the folder for the one you want to translate.",
        ),
    ),
    (
        "pack-unknown",
        Word(
            "모드팩이나 맵을 찾지 못했어요. 모드팩이나 맵이 든 폴더나 ZIP을 골라 주세요.",
            "We couldn’t find a modpack or map. Choose a folder or ZIP that contains one.",
        ),
    ),
    (
        "drop-several",
        Word("한 번에 하나씩 열어 주세요", "Open one item at a time"),
    ),
    (
        "zip-unreadable",
        Word(
            "ZIP 파일이 손상됐거나 잠겨 있어요. 다시 받아 주세요.",
            "The ZIP file is damaged or locked. Download it again.",
        ),
    ),
    ("disk-full", DISK_FULL),
    ("disk-short", DISK_FULL),
    (
        "apply-no-game",
        Word(
            "ZIP으로 열어서 번역을 게임에 넣을 수 없어요. 저장된 폴더의 번역 파일을 쓰거나 설치한 모드팩을 골라 주세요.",
            "You opened a ZIP, not an installed modpack. Use the saved translation files or choose the installed modpack.",
        ),
    ),
    (
        "share-part",
        Word(
            "ZIP에 모드가 빠져 있어 일부만 번역했어요. 설치한 모드팩을 번역하면 moru.gg에 올릴 수 있어요.",
            "The ZIP is missing mods, so we translated only part of it. Translate the installed modpack to upload to moru.gg.",
        ),
    ),
    (
        "world-open",
        Word(
            "마인크래프트에서 이 월드가 열려 있어요. 월드에서 나온 뒤 다시 해 보세요.",
            "This world is open in Minecraft. Leave the world and try again.",
        ),
    ),
    (
        "world-old",
        Word(
            "마인크래프트 1.2보다 오래된 월드예요. 최신 버전에서 한 번 열고 다시 골라 주세요.",
            "This world is older than Minecraft 1.2. Open it once in the latest version of Minecraft, then choose it again.",
        ),
    ),
    (
        "world-bedrock",
        Word(
            "베드락 에디션 월드예요. Java 에디션 맵을 골라 주세요.",
            "This is a Bedrock Edition world. Choose a Java Edition map.",
        ),
    ),
    (
        "world-large",
        Word(
            "압축을 풀면 너무 커지는 파일이 있어요. 맵이 손상됐을 수 있어요.",
            "One file would be too large to unpack. The map may be damaged.",
        ),
    ),
    (
        "world-limit",
        Word(
            "맵이 너무 커요. 파일은 최대 20만 개까지, 전체 크기는 64GB까지 읽을 수 있어요.",
            "This map is too large. We can read up to 200,000 files totaling up to 64GB.",
        ),
    ),
    (
        "world-changed",
        Word(
            "맵 파일을 읽는 동안 내용이 바뀌었어요. 마인크래프트를 끄고 다시 해 보세요.",
            "The map changed while we were reading it. Close Minecraft and try again.",
        ),
    ),
    (
        "world-destination",
        Word(
            "여기에는 저장할 수 없어요. 맵 폴더 밖의 다른 곳을 골라 주세요.",
            "We can’t save here. Choose another place outside the map folder.",
        ),
    ),
    (
        "world-denied",
        Word(
            "월드의 파일 하나를 다룰 수 없어요. 읽기 전용이거나 다른 프로그램이 쓰고 있는지 확인해 주세요.",
            "We can’t get at one of the world’s files. Check whether it’s read-only or another program is using it.",
        ),
    ),
    (
        "map-pack-gone",
        Word(
            "고른 리소스팩을 찾지 못했어요. 파일이 어디에 있는지 확인하고 다시 골라 주세요.",
            "We couldn’t find the resource pack you chose. Check where the file is and choose it again.",
        ),
    ),
    (
        "backup-failed",
        Word(
            "지금 월드를 백업하지 못해 아무것도 되돌리지 않았어요",
            "Your current world couldn’t be backed up, so nothing was undone",
        ),
    ),
    (
        "map-pack-invalid",
        Word(
            "리소스팩이 아니에요. pack.mcmeta가 든 폴더나 ZIP을 골라 주세요.",
            "This is not a resource pack. Choose a folder or ZIP that has pack.mcmeta.",
        ),
    ),
    (
        "map-pack-large",
        Word(
            "리소스팩이 너무 크거나 손상됐을 수 있어요. 파일 크기를 확인해 주세요.",
            "This resource pack may be too large or damaged. Check the file size.",
        ),
    ),
    (
        "only-tried",
        Word(
            "시험용 모루는 moru.gg에 올리지 않아요. 올릴 사이트를 MORU_SITE에 적어 주세요.",
            "This is a test build, so it doesn’t upload to moru.gg. Set MORU_SITE to the site to upload to.",
        ),
    ),
    (
        "refused-program",
        Word(
            "프로그램이나 모드는 moru.gg에 올릴 수 없어요 ({file})",
            "You can’t upload programs or mods to moru.gg ({file})",
        ),
    ),
    (
        "refused-path",
        Word(
            "압축을 풀 때 폴더 밖에 저장되는 파일이 있어 moru.gg에 올리지 못했어요 ({file})",
            "We couldn’t upload to moru.gg because {file} would unpack outside its folder",
        ),
    ),
    (
        "refused-encrypted",
        Word(
            "암호로 잠긴 파일은 moru.gg에 올릴 수 없어요 ({file})",
            "We couldn’t upload {file} to moru.gg because it’s encrypted",
        ),
    ),
    (
        "refused-bomb",
        Word(
            "moru.gg에 올리기엔 파일이 너무 커요 ({file})",
            "This file is too large to upload to moru.gg ({file})",
        ),
    ),
    (
        "refused-size",
        Word(
            "moru.gg에 올리기엔 파일이 너무 커요 ({file})",
            "This file is too large to upload to moru.gg ({file})",
        ),
    ),
    (
        "refused-format",
        Word(
            "moru.gg에서 {file} 파일을 읽지 못했어요. 다시 올려 주세요.",
            "moru.gg couldn’t read {file}. Upload it again.",
        ),
    ),
    (
        "refused-other",
        Word(
            "moru.gg에서 {file} 파일을 읽지 못했어요. 다시 올려 주세요.",
            "moru.gg couldn’t read {file}. Upload it again.",
        ),
    ),
    (
        "key-refused",
        Word(
            "AI 서비스가 API 키를 거절했어요. 키를 다시 복사해 붙여 넣어 주세요.",
            "The AI service didn’t accept your API key. Copy and paste the key again.",
        ),
    ),
    (
        "folder-gone",
        Word(
            "모드팩 폴더를 찾지 못했어요. 폴더를 다시 골라 주세요.",
            "We couldn’t find the modpack folder. Choose it again.",
        ),
    ),
    (
        "unreadable",
        Word(
            "모루에 이 폴더를 읽을 권한이 없어요. 권한을 확인하거나 다른 폴더를 골라 주세요.",
            "moru doesn’t have permission to read this folder. Check its permissions or choose another folder.",
        ),
    ),
    (
        "apply",
        Word(
            "게임 설정을 저장하지 못했어요. 마인크래프트를 끄고 다시 해 보세요.",
            "We couldn’t save the game settings. Close Minecraft and try again.",
        ),
    ),
    (
        "limit",
        Word(
            "AI 사용 한도를 다 썼어요. 한도가 풀릴 때까지 기다리거나 다른 AI로 이어서 번역할 수 있어요.",
            "You’ve reached the AI usage limit. Wait for it to reset or continue with another AI.",
        ),
    ),
    ("curseforge-closed", curseforge::ZIP),
    ("curseforge-busy", NoCurseForge::Busy.word()),
    ("curseforge-silent", NoCurseForge::Silent.word()),
    ("curseforge-gone", NoCurseForge::Gone.word()),
    ("curseforge-offline", NoCurseForge::Offline.word()),
    (
        "network",
        Word(
            "인터넷 연결이 끊겼어요. 다시 연결되면 이어서 번역할게요.",
            "You’re offline. We’ll resume translating when you’re back online.",
        ),
    ),
    (
        "retry",
        Word(
            "답을 받는 중에 문제가 생겼어요. 잠시 뒤 다시 해 볼게요.",
            "There was a problem with the reply. We’ll try again in a moment.",
        ),
    ),
];

/// What holds a text in a map, by the names a scan counts under.
const HOLDERS: &[(&str, Word)] = &[
    ("signs", Word("표지판", "Signs")),
    ("book_titles", Word("책 제목", "Book titles")),
    ("book_pages", Word("책 페이지", "Book pages")),
    ("item_names", Word("아이템 이름", "Item names")),
    ("item_lore", Word("아이템 설명", "Item lore")),
    (
        "entity_names",
        Word("몹과 주민 이름", "Mob and villager names"),
    ),
    ("container_names", Word("상자 이름", "Container names")),
    ("text_displays", Word("글자 표시", "Text displays")),
    ("command_blocks", Word("명령 블록", "Command blocks")),
    ("functions", Word("함수", "Functions")),
    ("advancements", Word("발전 과제", "Advancements")),
    ("dialogs", Word("대화 상자", "Dialogs")),
    (
        "descriptions",
        Word("데이터팩 설명", "Data pack descriptions"),
    ),
    (
        "level",
        Word(
            "맵 이름, 점수판, 보스바",
            "Map name, scoreboard and boss bars",
        ),
    ),
    ("storage", Word("명령어 저장소", "Command storage")),
    (
        "resources",
        Word("리소스팩의 글", "Text in the resource pack"),
    ),
    ("picture", Word("그림", "Picture")),
    ("pictures", Word("그림", "Pictures")),
];

/// The lists of a map's lines, by the first part of their path.
const LISTS: &[(&str, Word)] = &[
    ("names", Word("이름", "Names")),
    ("books", Word("책", "Books")),
    ("languages", Word("언어 파일", "Language files")),
    ("items", Word("아이템 설명", "Item lore")),
    (
        "level",
        Word(
            "맵 이름, 점수판, 보스바",
            "Map name, scoreboard and boss bars",
        ),
    ),
    ("storage", Word("명령어 저장소", "Command storage")),
    (
        "resources",
        Word("리소스팩의 글", "Text in the resource pack"),
    ),
    ("signs", Word("표지판", "Signs")),
    ("displays", Word("글자 표시", "Text displays")),
    ("commands", Word("명령 블록", "Command blocks")),
    ("functions", Word("함수", "Functions")),
    ("advancements", Word("발전 과제", "Advancements")),
    ("dialogs", Word("대화 상자", "Dialogs")),
    (
        "descriptions",
        Word("데이터팩 설명", "Data pack descriptions"),
    ),
    ("pictures", Word("그림", "Pictures")),
];

/// The same in a word, for what a resource pack leaves as it is.
const STAYS_BY: &[(&str, Word)] = &[
    ("signs", Word("표지판", "Signs")),
    ("books", Word("책", "Books")),
    ("names", Word("이름", "Names")),
    ("items", Word("아이템", "Items")),
    ("commands", Word("명령어", "Commands")),
    ("functions", Word("함수", "Functions")),
    ("displays", Word("글자 표시", "Text displays")),
    ("dialogs", Word("대화 상자", "Dialogs")),
    ("advancements", Word("발전 과제", "Advancements")),
    ("descriptions", Word("설명", "Descriptions")),
    ("level", Word("점수판과 보스바", "Scoreboard and boss bars")),
    ("storage", Word("명령어 저장소", "Command storage")),
    ("resources", Word("리소스팩", "Resource pack")),
    ("pictures", Word("그림", "Pictures")),
    ("languages", Word("언어 파일", "Language files")),
];

const DIMENSIONS: &[(&str, Word)] = &[
    ("overworld", Word("오버월드", "Overworld")),
    ("the_nether", Word("네더", "Nether")),
    ("the_end", Word("엔드", "End")),
];

fn named(table: &[(&str, Word)], name: &str, language: Language) -> Option<SharedString> {
    let (_, Word(korean, english)) = table.iter().find(|(known, _)| *known == name)?;
    Some(SharedString::new_static(match language {
        Language::Korean => korean,
        Language::English => english,
    }))
}

pub fn holder(name: &str, cx: &App) -> SharedString {
    named(HOLDERS, name, language(cx)).unwrap_or_else(|| name.to_owned().into())
}

/// The name of a list of a map's lines.
pub fn list(name: &str, language: Language) -> SharedString {
    named(LISTS, name, language).unwrap_or_else(|| name.to_owned().into())
}

pub fn dimension(name: &str, language: Language) -> SharedString {
    named(DIMENSIONS, name, language).unwrap_or_else(|| name.to_owned().into())
}

pub fn stays_name(name: &str, cx: &App) -> SharedString {
    named(STAYS_BY, name, language(cx)).unwrap_or_else(|| list(name, language(cx)))
}

/// The languages a pack can be in, by the names the game gives their files.
pub const LANGUAGES_OF_THE_GAME: &[(&str, Word)] = &[
    ("en_us", Word("영어", "English")),
    ("ko_kr", Word("한국어", "Korean")),
    ("ja_jp", Word("일본어", "Japanese")),
    ("zh_cn", Word("중국어(간체)", "Simplified Chinese")),
    ("zh_tw", Word("중국어(번체)", "Traditional Chinese")),
    ("de_de", Word("독일어", "German")),
    ("es_es", Word("스페인어", "Spanish")),
    ("fr_fr", Word("프랑스어", "French")),
    ("pt_br", Word("포르투갈어(브라질)", "Brazilian Portuguese")),
    ("ru_ru", Word("러시아어", "Russian")),
];

pub fn game_language(code: &str, cx: &App) -> SharedString {
    named(LANGUAGES_OF_THE_GAME, code, language(cx)).unwrap_or_else(|| code.to_owned().into())
}

/// `영어 → 한국어`
pub fn from_into(source: &str, target: &str, cx: &App) -> SharedString {
    format!(
        "{} → {}",
        game_language(source, cx),
        game_language(target, cx)
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_takes_its_number() {
        let template = "{n} unread {n|line|lines} of {total}";
        assert_eq!(
            filled(template, &[("n", "1"), ("total", "3")]),
            "1 unread line of 3"
        );
        assert_eq!(
            filled(template, &[("n", "2"), ("total", "3")]),
            "2 unread lines of 3"
        );
        assert_eq!(filled("그대로", &[("n", "1")]), "그대로");
    }

    #[test]
    fn names_are_read_as_koreans_read_them() {
        for (name, closed) in [
            ("Claude Code", false),
            ("ChatGPT (Codex)", false),
            ("gemini-2.5-flash", false),
            ("gpt-4.1", false),
            ("Grok", true),
            ("Sonnet", true),
            ("LLM", true),
            ("OpenAI", false),
            ("한국어", false),
            ("모델", false),
            ("구독", true),
            ("GPT-5.6", true),
            ("Spark", false),
        ] {
            assert_eq!(closes(name), closed, "{name}");
        }
    }
}
