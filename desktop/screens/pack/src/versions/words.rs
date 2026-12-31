//! What is said about a pack's versions. Sentences are put together from what is known, and leave out what isn't there.

use gpui::{App, SharedString};
use moru_frame::{Word, is_korean};

use super::data::{
    Back, Channel, Difference, Fate, Plan, PlayedWorld, Running, Settled, Step, Version, Why,
};
use crate::{
    data::{Languages, Pack},
    words::{ends_closed, translated},
};

pub const CHOOSE: Word = Word("버전 고르기", "Choose a version");
pub const REVIEW: Word = Word("바꾸기 전에 살펴보기", "Before you switch");
pub const GO_DOWN: Word = Word("예전 버전으로 바꾸기", "Switch to an older version");
pub const BETAS: Word = Word("베타 버전도 보기", "Include beta versions");
pub const NOW: Word = Word("지금 버전", "Current version");
pub const NEW: Word = Word("새 버전", "New version");
pub const FROM_FILE: Word = Word(
    "다른 버전의 모드팩 파일을 고를 수 있어요",
    "Choose another version from a modpack file",
);
pub const PICK_FILE: Word = Word("파일 고르기", "Choose a file");
pub const NO_VERSIONS: Word = Word("버전을 찾지 못했어요", "We couldn’t find any versions");
pub const NO_ANSWER: Word = Word(
    "버전 목록을 받지 못했어요. 다시 해 보세요.",
    "We couldn’t load the version list. Try again.",
);

pub const MOD_CHANGES: Word = Word("모드", "Mod changes");
pub const MY_MODS: Word = Word("직접 추가한 모드", "Mods you added");
pub const MY_SETTINGS: Word = Word("고친 설정", "Settings you changed");
pub const TRANSLATION: Word = Word("번역", "Translation");
pub const FILES: Word = Word("받을 파일", "Files to download");
pub const NOTHING_TO_FETCH: Word = Word(
    "이미 다 받아 둬서 새로 받을 파일이 없어요",
    "You already have all the files you need",
);
pub const BY_AI: Word = Word("AI로 번역하기", "Translate with AI");

pub const MOD_DETAILS: Word = Word("바뀌는 모드 자세히", "See which mods change");
pub const SHOW_ALL: Word = Word("모두 보기", "Show all");
pub const REMOVED: Word = Word("제외", "Removed");
pub const ADDED: Word = Word("추가", "Added");
pub const NEWER: Word = Word("새 버전으로 바뀌어요", "Newer version");
pub const OLDER: Word = Word("예전 버전으로 바뀌어요", "Older version");
const WORLDS_WENT_BACK: Word = Word(
    "방금까지 쓰던 월드는 따로 백업했어요. 예전에 백업한 월드로 돌아왔어요.",
    "We backed up your current worlds first. Then we restored the earlier backup.",
);
pub const ALL_KEPT: Word = Word("모두 남아요", "All kept");
pub const SETTINGS_KEPT: Word = Word("설정은 그대로예요", "Settings unchanged");
/// All of it is on the computer.
const NO_DOWNLOAD: Word = Word("0MB", "0MB");
pub const STAYS_OFF: Word = Word("계속 꺼 둬요", "Still off");
pub const OFF_NOT_GONE: Word = Word("지우지 않고 꺼 둬요", "Turned off, not deleted");
pub const SETTING_DETAILS: Word = Word("고친 설정 자세히", "Settings you changed");

pub const GAME: Word = Word("게임과 로더", "Game");
pub const SIZE: Word = Word("받을 파일 크기", "Download size");
pub const BACKUP: Word = Word("월드 백업", "World backup");
pub const BACKED_UP: Word = Word("켜기 전에 자동 백업", "Automatic before play");
pub const WAY_BACK: Word = Word("되돌리기", "Undo");
pub const WAY: Word = Word("바꾸는 방법", "How to switch");

pub const COPY: Word = Word("예전 버전 모드팩 따로 만들기", "Create a separate modpack");
pub const COPY_MARK: Word = Word("기본 선택", "Default");
pub const COPY_SHORT: Word = Word("모드팩 따로 만들기", "Separate modpack");
pub const RESTORE: Word = Word(
    "지금 모드팩을 예전 버전으로 바꾸기",
    "Switch this modpack to the older version",
);
pub const RESTORE_MARK: Word = Word("월드 되돌리기", "Restore backup");
pub const RESTORE_SHORT: Word = Word("백업으로 되돌리기", "Restore from backup");
pub const RESTORE_DO: Word = Word("월드 되돌리고 버전 바꾸기", "Restore backup and switch");
pub const KEPT: Word = Word("그대로 둬요", "Unchanged");

pub const WAITS: Word = Word("차례를 기다려요", "Waiting");
pub const FINISHED: Word = Word("끝났어요", "Done");
pub const TRY_AGAIN: Word = Word("다시 해 보기", "Try again");

pub const DROPPED: Word = Word("모드팩 파일 확인", "Check the modpack file");
pub const LOOKING_AT_FILE: Word = Word("파일을 살펴보고 있어요", "Checking the file");
pub const NOT_A_PACK: Word = Word(
    "모드팩 파일이 아니에요. 다른 파일을 골라 주세요.",
    "This isn’t a modpack file. Choose another file.",
);
pub const NO_ZIP: Word = Word(
    "CurseForge ZIP은 바로 열 수 없어요",
    "Can’t open CurseForge ZIPs directly",
);
pub const AS_NEW: Word = Word("새 모드팩으로 가져오기", "Import as a separate modpack");
pub const MAKE_NEW: Word = Word("모드팩 가져오기", "Import modpack");
pub const THIS_PACK: Word = Word("지금 모드팩", "Current modpack");
pub const MODS: Word = Word("모드", "Mods");
pub const JAVA: Word = Word("자바", "Java");

fn either(
    cx: &App,
    korean: impl FnOnce() -> String,
    english: impl FnOnce() -> String,
) -> SharedString {
    match is_korean(cx) {
        true => korean(),
        false => english(),
    }
    .into()
}

/// 「Prominence II」: a pack's name without what it is called besides.
pub fn short(name: &str) -> String {
    let end = [":", " - ", " [", " ("]
        .iter()
        .filter_map(|mark| name.find(mark))
        .filter(|at| *at > 0)
        .min();
    name[..end.unwrap_or(name.len())].replace(['™', '®'], "")
}

/// 「version 4.3.0」 in the middle of an English sentence.
fn number(version: &str) -> &str {
    version.trim_start_matches(['v', 'V'])
}

pub fn channel(channel: Channel) -> Word {
    match channel {
        Channel::Release => Word("정식", "Release"),
        Channel::Beta => Word("베타", "Beta"),
    }
}

pub const FETCHING: Word = Word("버전 목록을 불러오고 있어요", "Loading the version list");
pub const COMPARING: Word = Word(
    "무엇이 바뀌는지 살펴보고 있어요",
    "Checking what would change",
);

pub fn minecraft(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("마인크래프트 {version}"),
        || format!("Minecraft {version}"),
    )
}

pub fn game(minecraft: &str, loader: &str, cx: &App) -> SharedString {
    format!("{} ({loader})", self::minecraft(minecraft, cx)).into()
}

/// 「2026-12-14 (정식)」
pub fn dated(version: &Version, cx: &App) -> SharedString {
    format!("{} ({})", version.date, channel(version.channel).say(cx)).into()
}

/// 「v4.2.0 / Minecraft 1.20.1 / 한국어 97%」
pub fn present(pack: &Pack, cx: &App) -> SharedString {
    let percent = pack.percent();
    let facts = [
        Some(pack.version.clone()),
        Some(format!("Minecraft {}", pack.minecraft).into()),
        percent.map(|percent| translated(percent, &pack.languages, cx)),
    ];
    beside(facts)
}

fn beside<const N: usize>(facts: [Option<SharedString>; N]) -> SharedString {
    let facts = facts.into_iter().flatten().filter(|fact| !fact.is_empty());
    facts.collect::<Vec<_>>().join(" / ").into()
}

/// 「0.16.10」 of 「Fabric 0.16.10」: with another version the loader is mostly the same.
fn loader(version: &Version) -> SharedString {
    let name = &version.loader;
    let (_, number) = name.rsplit_once(' ').unwrap_or(("", name));
    number.to_owned().into()
}

fn size_of(version: &Version) -> Option<SharedString> {
    version.size_mb.map(|size| {
        let size = format!("{size:.1}");
        format!("{}MB", size.trim_end_matches(".0")).into()
    })
}

/// 「0.16.10 / 460.2MB」
pub fn loader_and_size(version: &Version) -> SharedString {
    beside([Some(loader(version)), size_of(version)])
}

/// 「2026-12-23 / 0.16.10 / 460.2MB」, and for which Minecraft it is where that is another than `minecraft`.
pub fn facts(version: &Version, minecraft: &str, cx: &App) -> SharedString {
    let other = Some(&version.minecraft).filter(|other| *other != minecraft);
    beside([
        Some(version.date.clone()),
        other.map(|other| self::minecraft(other, cx)),
        Some(loader(version)),
        size_of(version),
    ])
}

/// 「모드 14개 추가, 21개 제외, 15개 변경」
pub fn difference(difference: Difference, cx: &App) -> SharedString {
    let korean = is_korean(cx);
    let parts = [
        (difference.added, "추가", "added"),
        (difference.removed, "제외", "removed"),
        (difference.updated, "변경", "changed"),
    ];
    let parts = parts.into_iter().filter(|(count, ..)| *count > 0);
    let parts = parts
        .enumerate()
        .map(|(ix, (count, ko, en))| match (korean, ix, count) {
            (true, 0, _) => format!("모드 {count}개 {ko}"),
            (true, ..) => format!("{count}개 {ko}"),
            (false, 0, 1) => format!("1 mod {en}"),
            (false, 0, _) => format!("{count} mods {en}"),
            (false, ..) => format!("{count} {en}"),
        });
    parts.collect::<Vec<_>>().join(", ").into()
}

/// 「한국어 97%, 바꾼 뒤 한국어 91%」
pub fn coverage(now: Option<u8>, then: Option<u8>, to: &Languages, cx: &App) -> SharedString {
    const UNKNOWN: Word = Word(
        "번역률은 바꾼 뒤에 알 수 있어요",
        "Translation coverage is available after switching",
    );
    let Some(then) = then else {
        return UNKNOWN.say(cx);
    };
    let then = translated(then, to, cx);
    let then = either(
        cx,
        || format!("바꾼 뒤 {then}"),
        || format!("{then} after updating"),
    );
    match now {
        Some(now) => format!("{}, {then}", translated(now, to, cx)).into(),
        None => then,
    }
}

pub fn changes(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version}에서 바뀐 점"),
        || format!("Changes in {version}"),
    )
}

pub fn go_to(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전으로 바꾸기"),
        || format!("Switch to {version}"),
    )
}

/// The same on the button that does it.
pub fn go_now(version: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => go_to(version, cx),
        false => go_to(&format!("version {}", number(version)), cx),
    }
}

pub fn about(plan: &Plan, version: Option<&Version>, cx: &App) -> SharedString {
    let (before, after) = plan.mods;
    let korean = is_korean(cx);
    let mods = match (before == after, korean) {
        (true, true) => format!("모드 {after}개"),
        (true, false) => format!("{after} mods"),
        (false, true) => format!("모드 {before}개 → {after}개"),
        (false, false) => format!("{before} → {after} mods"),
    };
    let known = version.map(|version| format!("{}, ", dated(version, cx)));
    let step = match plan.minecraft.0 == plan.minecraft.1 {
        true => String::new(),
        false => format!("{} → {}, ", plan.from, plan.to),
    };
    format!("{step}{}{mods}", known.unwrap_or_default()).into()
}

pub fn minecraft_changes(plan: &Plan, cx: &App) -> Option<SharedString> {
    let (from, to) = &plan.minecraft;
    (from != to).then(|| {
        either(
            cx,
            || format!("마인크래프트 {from} → {to}"),
            || format!("Minecraft {from} → {to}"),
        )
    })
}

/// How many of the person's mods come to this end.
fn fated(plan: &Plan, fate: Fate) -> usize {
    plan.mine.iter().filter(|mine| mine.fate == fate).count()
}

fn replaced(plan: &Plan) -> usize {
    plan.settings
        .iter()
        .filter(|setting| matches!(setting.settled, Settled::Replaced { .. }))
        .count()
}

fn all_settings_kept(plan: &Plan) -> bool {
    plan.settings
        .iter()
        .all(|setting| setting.settled == Settled::Kept)
}

/// How many of the person's mods stay as they are.
fn staying(plan: &Plan) -> usize {
    plan.mine.len() - fated(plan, Fate::TurnedOff) - fated(plan, Fate::Fitted)
}

/// 「월드와 조작 키, 직접 추가한 모드 5개」: what stays as it is, the most precious first.
fn safe(plan: &Plan, korean: bool) -> String {
    let mine = plan.mine.len();
    let all_stay = staying(plan) == mine;
    let settings = plan.settings.len();
    match (all_stay && mine > 0, korean) {
        (true, true) => format!("월드와 조작 키, 직접 추가한 모드 {mine}개"),
        (true, false) => format!("Your worlds, controls and the mods you added ({mine})"),
        (false, true) if settings > 0 && all_settings_kept(plan) => {
            format!("월드, 조작 키, 서버 목록과 고친 설정 {settings}개")
        }
        (false, false) if settings > 0 && all_settings_kept(plan) => {
            format!("Your worlds, controls, server list and edited settings ({settings})")
        }
        (false, true) => "월드와 서버 목록, 조작 키".into(),
        (false, false) => "Your worlds, controls and server list".into(),
    }
}

/// The same for going down.
fn safe_down(plan: &Plan, korean: bool) -> String {
    match (staying(plan), plan.off.len(), korean) {
        (0, 0, true) => "조작 키".into(),
        (0, 0, false) => "Your controls".into(),
        (0, off, true) => format!("꺼 둔 모드 {off}개"),
        (0, off, false) => format!("The mods you turned off ({off})"),
        (mine, 0, true) => format!("직접 추가한 모드 {mine}개"),
        (mine, 0, false) => format!("The mods you added ({mine})"),
        (mine, off, true) => format!("직접 추가한 모드 {mine}개와 꺼 둔 모드 {off}개"),
        (mine, off, false) => {
            format!("The mods you added ({mine}) and the ones you turned off ({off})")
        }
    }
}

/// The first thing to say: what nobody has to worry about.
pub fn stays(plan: &Plan, cx: &App) -> SharedString {
    let what = if plan.down { safe_down } else { safe };
    either(
        cx,
        || format!("{}는 그대로예요", what(plan, true)),
        || format!("{} won’t change", what(plan, false)),
    )
}

pub fn stayed(plan: &Plan, backup: bool, restored: bool, cx: &App) -> SharedString {
    if restored {
        return WORLDS_WENT_BACK.say(cx);
    }
    either(
        cx,
        || {
            let backup = if backup {
                ". 월드는 미리 백업해 뒀어요."
            } else {
                ""
            };
            format!("{}는 그대로예요{backup}", safe(plan, true))
        },
        || {
            let backup = match backup {
                true => ". We backed up your worlds first.",
                false => "",
            };
            format!("{} didn’t change{backup}", safe(plan, false))
        },
    )
}

/// Which mods come and go, as a sentence.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tense {
    Will,
    /// To an older version: what was gone returns.
    Back,
    /// It has happened.
    Did,
}

fn mods_change(plan: &Plan, tense: Tense, korean: bool) -> String {
    let counts = [plan.added.len(), plan.removed.len(), plan.updated.len()];
    let some: Vec<_> = (0..3).filter(|ix| counts[*ix] > 0).collect();
    let Some(last) = some.last() else {
        return match korean {
            true => "모드는 그대로예요".into(),
            false => "The mods are unchanged".into(),
        };
    };
    if korean {
        let (goes_on, ends): ([&str; 3], [&str; 3]) = match tense {
            Tense::Will => (
                ["추가되고", "빠지고", "버전이 바뀌고"],
                ["추가돼요", "빠져요", "버전이 바뀌어요"],
            ),
            Tense::Back => (
                ["돌아오고", "빠지고", "예전 버전으로 바뀌고"],
                ["돌아와요", "빠져요", "예전 버전으로 바뀌어요"],
            ),
            Tense::Did => (
                ["추가되고", "빠지고", "버전이 바뀌고"],
                ["추가됐어요", "빠졌어요", "버전이 바뀌었어요"],
            ),
        };
        let parts: Vec<_> = some
            .iter()
            .map(|ix| {
                let verb = if ix == last { ends[*ix] } else { goes_on[*ix] };
                format!("{}개는 {verb}", counts[*ix])
            })
            .collect();
        let sentence = format!("모드 {}", parts.join(" "));
        return match tense {
            Tense::Did => format!("{sentence}. 지금은 모두 {}개예요.", plan.mods.1),
            _ => sentence,
        };
    }
    let verbs = match tense {
        Tense::Will => ["will be added", "will be removed", "will change versions"],
        Tense::Back => [
            "will return",
            "will be removed",
            "will switch to older versions",
        ],
        Tense::Did => ["added", "removed", "changed"],
    };
    let parts: Vec<_> = some
        .iter()
        .map(|ix| format!("{} {}", counts[*ix], verbs[*ix]))
        .collect();
    let sentence = match parts.as_slice() {
        [first, second] => format!("{first} and {second}"),
        [first, second, third] => format!("{first}, {second}, and {third}"),
        parts => parts.concat(),
    };
    match tense {
        Tense::Did => format!("{sentence} ({} in total)", plan.mods.1),
        _ => sentence,
    }
}

pub fn mods_will_change(plan: &Plan, cx: &App) -> SharedString {
    let (updated, to) = (plan.updated.len(), &plan.minecraft.1);
    let only_fitted = plan.minecraft.0 != *to && plan.added.is_empty() && plan.removed.is_empty();
    if only_fitted && updated > 0 {
        return either(
            cx,
            || format!("모드 {updated}개를 마인크래프트 {to} 버전에 맞춰 바꿔요"),
            || format!("We’ll update {updated} mods to work with Minecraft {to}"),
        );
    }
    let tense = if plan.down { Tense::Back } else { Tense::Will };
    mods_change(plan, tense, is_korean(cx)).into()
}

pub fn mods_have_changed(plan: &Plan, cx: &App) -> SharedString {
    mods_change(plan, Tense::Did, is_korean(cx)).into()
}

/// What becomes of the person's own mods, and of those that are turned off.
pub fn my_mods(plan: &Plan, cx: &App) -> Option<(SharedString, Option<SharedString>)> {
    let (all, off) = (plan.mine.len(), plan.off.len());
    let to = &plan.minecraft.1;
    let (shared, fitted, turned_off) = (
        fated(plan, Fate::Shared),
        fated(plan, Fate::Fitted),
        fated(plan, Fate::TurnedOff),
    );
    let stay_off = (off > 0).then(|| {
        either(
            cx,
            || format!("꺼 둔 모드 {off}개는 계속 꺼 둬요"),
            || format!("The mods you turned off ({off}) will stay off"),
        )
    });
    let mine = either(
        cx,
        || match (fitted, turned_off, shared) {
            (0, 0, 0) => String::new(),
            (0, 0, shared) => {
                format!("고른 버전에도 들어 있는 모드 {shared}개는 하나씩만 남겨요")
            }
            (fitted, 0, _) => format!("{fitted}개를 고른 버전에 맞춰 바꿔요"),
            (0, off, _) => format!("{all}개 중 {off}개는 지우지 않고 꺼 둬요"),
            (fitted, off, _) => format!(
                "{all}개 중 {fitted}개는 고른 버전에 맞춰 바꿔요. {off}개는 지우지 않고 꺼 둬요."
            ),
        },
        || {
            match (fitted, turned_off, shared) {
            (0, 0, 0) => String::new(),
            (0, 0, 1) => {
                "The version you chose already includes one of your mods, so we’ll keep just one copy".into()
            }
            (0, 0, shared) => format!(
                "The version you chose includes {shared} of your mods, so we’ll keep one copy of each"
            ),
            (fitted, 0, _) => format!("We’ll update {fitted} of your mods for Minecraft {to}"),
            (0, off, _) => {
                format!("We’ll turn off {off} of your mods without deleting them")
            }
            (fitted, off, _) => format!(
                "We’ll update {fitted} of your mods for Minecraft {to}. We’ll turn off {off} without deleting them."
            ),
        }
        },
    );
    match mine.is_empty() {
        false => Some((mine, stay_off)),
        true => stay_off.map(|off| (off, None)),
    }
}

/// What becomes of the settings the person has changed. Nothing when the first sentence has said that they stay.
pub fn my_settings(plan: &Plan, cx: &App) -> Option<SharedString> {
    let (all, replaced) = (plan.settings.len(), replaced(plan));
    let said = safe(plan, true).contains("고친 설정");
    if all == 0 || said {
        return None;
    }
    let words = match (replaced, all_settings_kept(plan)) {
        (0, true) => either(
            cx,
            || format!("고친 설정 파일 {all}개는 그대로예요"),
            || format!("Your edited settings files ({all}) stay as they are"),
        ),
        (0, false) => either(
            cx,
            || format!("고친 설정 파일 {all}개는 새 설정과 함께 써요"),
            || format!("Your edits carry over into the new settings ({all} files)"),
        ),
        (replaced, _) => either(
            cx,
            || {
                format!(
                    "고친 설정 파일 {all}개 중 {replaced}개는 새 파일로 바꿔요. 고친 파일도 따로 남겨 둬요."
                )
            },
            || {
                format!(
                    "We’ll replace {replaced} of {all} settings files. We’ll keep your edits in separate files."
                )
            },
        ),
    };
    Some(words)
}

pub fn my_settings_did(plan: &Plan, cx: &App) -> Option<SharedString> {
    let (all, replaced) = (plan.settings.len(), replaced(plan));
    if replaced == 0 {
        return my_settings(plan, cx);
    }
    Some(either(
        cx,
        || {
            format!(
                "고친 설정 파일 {all}개 중 {replaced}개를 새 파일로 바꿨어요. 고친 파일도 따로 남겨 뒀어요."
            )
        },
        || {
            format!(
                "We replaced {replaced} of {all} settings files. We kept your edits in separate files."
            )
        },
    ))
}

pub fn untranslated(lines: u32, cx: &App) -> SharedString {
    let lines = moru_ui::grouped(lines.into());
    either(
        cx,
        || format!("새로 생긴 {lines}줄은 아직 원문이에요"),
        || format!("{lines} new lines aren’t translated yet"),
    )
}

pub fn carries_over(mine: u32, cx: &App) -> SharedString {
    let mine = moru_ui::grouped(mine.into());
    either(
        cx,
        || format!("지금 쓰는 번역과 직접 고친 {mine}줄은 그대로 써요"),
        || format!("We’ll keep your translations, including the lines you edited ({mine})"),
    )
}

pub fn by_ai_on(cost: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("AI로 번역할 예정이에요 ({cost})"),
        || format!("AI translation is on ({cost})"),
    )
}

pub fn by_ai_for(cost: &str, cx: &App) -> SharedString {
    format!("{} ({cost})", BY_AI.say(cx)).into()
}

/// 「지금은 91%, 바꾸면 97%예요」
pub fn translation_returns(from: u8, to: u8, cx: &App) -> SharedString {
    either(
        cx,
        || format!("지금은 {from}%, 바꾸면 {to}%예요"),
        || format!("{from}% now, {to}% after switching"),
    )
}

// The lists behind it.

pub fn removed_mods(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("빠지는 모드 {count}개"),
        || format!("Removed mods ({count})"),
    )
}

pub fn removed_mark(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("빠지는 모드 {count}개"),
        || format!("{count} removed"),
    )
}

pub fn removed_in(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전에는 없어요"),
        || format!("Not in {version}"),
    )
}

pub fn added_mods(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("새로 들어오는 모드 {count}개"),
        || format!("Mods being added ({count})"),
    )
}

pub fn added_in(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전에 들어 있어요"),
        || format!("Included in {version}"),
    )
}

pub fn updated_mods(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("버전이 바뀌는 모드 {count}개"),
        || format!("Mods changing versions ({count})"),
    )
}

/// 「Chipped, Friends&Foes 외 15개」
pub fn and_more(names: &[&str], more: usize, cx: &App) -> SharedString {
    let korean = is_korean(cx);
    match (more, korean) {
        (0, _) => names.join(", "),
        (more, true) => format!("{} 외 {more}개", names.join(", ")),
        (more, false) => match names {
            [name] => format!("{name} and {more} more"),
            names => format!("{}, and {more} more", names.join(", ")),
        },
    }
    .into()
}

pub fn setting_details(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("고친 설정 파일 {count}개 자세히"),
        || format!("Settings files you edited ({count})"),
    )
}

/// How many of them use the new version's file, if any.
pub fn replaced_mark(plan: &Plan, cx: &App) -> Option<SharedString> {
    let count = replaced(plan);
    (count > 0).then(|| {
        either(
            cx,
            || format!("바꿀 파일 {count}개"),
            || format!("{count} to replace"),
        )
    })
}

pub fn settled(settled: &Settled, done: bool, cx: &App) -> SharedString {
    match settled {
        Settled::Kept => Word("내 설정 그대로", "Your file stays as is").say(cx),
        Settled::Merged { .. } if done => {
            Word("새 설정과 합쳤어요", "Merged with the new settings").say(cx)
        }
        Settled::Merged { mine, new } => either(
            cx,
            || format!("내 설정 {mine}개와 새 설정 {new}개를 합쳐요"),
            || format!("Merging {mine} edits and {new} new"),
        ),
        Settled::Replaced { kept_as } if done => either(
            cx,
            || format!("따로 뒀어요 ({kept_as})"),
            || format!("Saved as {kept_as}"),
        ),
        Settled::Replaced { kept_as } => either(
            cx,
            || format!("새 설정을 쓰고 따로 둬요 ({kept_as})"),
            || format!("New file, yours saved as {kept_as}"),
        ),
    }
}

pub fn mine_details(plan: &Plan, cx: &App) -> SharedString {
    let (mine, off) = (plan.mine.len(), plan.off.len());
    let (turned_off, fitted) = (fated(plan, Fate::TurnedOff), fated(plan, Fate::Fitted));
    if turned_off + fitted > 0 {
        return either(
            cx,
            || {
                let mut parts = Vec::new();
                if turned_off > 0 {
                    parts.push(format!("꺼 둘 모드 {turned_off}개"));
                }
                if fitted > 0 {
                    parts.push(format!("버전에 맞춰 바꿀 모드 {fitted}개"));
                }
                parts.join(", ")
            },
            || format!("Your mods ({turned_off} turned off, {fitted} updated)"),
        );
    }
    either(
        cx,
        || match (mine, off) {
            (0, off) => format!("꺼 둔 모드 {off}개 자세히"),
            (mine, 0) => format!("직접 추가한 모드 {mine}개 자세히"),
            (mine, off) => format!("직접 추가한 모드 {mine}개, 꺼 둔 모드 {off}개 자세히"),
        },
        || match (mine, off) {
            (0, off) => format!("Mods you turned off ({off})"),
            (mine, 0) => format!("Mods you added ({mine})"),
            (mine, off) => {
                format!("Mods you added ({mine}) or turned off ({off})")
            }
        },
    )
}

pub fn turned_off_mark(plan: &Plan, cx: &App) -> Option<SharedString> {
    let count = fated(plan, Fate::TurnedOff);
    (count > 0).then(|| {
        either(
            cx,
            || format!("{count}개를 꺼요"),
            || format!("Turning off {count}"),
        )
    })
}

pub fn fate(fate: Fate, minecraft: &str, cx: &App) -> SharedString {
    match fate {
        Fate::Kept => Word("그대로 둬요", "Unchanged").say(cx),
        Fate::Shared => Word("겹쳐서 하나만 남겨요", "Keeping one copy").say(cx),
        Fate::Fitted => either(
            cx,
            || format!("마인크래프트 {minecraft}용으로 바꿔요"),
            || format!("Updated for Minecraft {minecraft}"),
        ),
        Fate::TurnedOff => either(
            cx,
            || format!("마인크래프트 {minecraft}용이 없어요"),
            || format!("No version for Minecraft {minecraft}"),
        ),
        Fate::OnAgain => Word("다시 켜져요", "Turned on again").say(cx),
    }
}

/// 「바뀌는 모드 37개, 꺼 둔 모드 2개, 고친 설정 3개 자세히」
pub fn rest_details(plan: &Plan, cx: &App) -> SharedString {
    let (mods, off, settings) = (plan.updated.len(), plan.off.len(), plan.settings.len());
    let korean = is_korean(cx);
    let parts = [
        (mods, "바뀌는 모드", "Changed mods"),
        (off, "꺼 둔 모드", "Disabled mods"),
        (settings, "고친 설정", "Edited settings"),
    ];
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|(count, ..)| *count > 0)
        .map(|(count, ko, en)| match korean {
            true => format!("{ko} {count}개"),
            false => format!("{en}: {count}"),
        })
        .collect();
    match (korean, parts.as_slice()) {
        (true, parts) => format!("{} 자세히", parts.join(", ")),
        (false, [first, second, third]) => format!("{first}, {second}, {third}"),
        (false, parts) => format!("See {}", parts.join(", ")),
    }
    .into()
}

pub fn for_minecraft(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("마인크래프트 {version} 버전"),
        || format!("Minecraft {version}"),
    )
}

pub fn all_so_many_kept(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{count}개 모두 그대로예요"),
        || format!("All {count} unchanged"),
    )
}

// The card beside it.

/// 「68.4 MB (약 4초)」
pub fn size(plan: &Plan, cx: &App) -> SharedString {
    if plan.download_mb == 0. {
        return NO_DOWNLOAD.say(cx);
    }
    let megabytes = format!("{:.1}MB", plan.download_mb);
    match plan.seconds {
        0 => megabytes.into(),
        seconds => format!("{megabytes} ({})", about_seconds(seconds, cx)).into(),
    }
}

fn about_seconds(seconds: u32, cx: &App) -> SharedString {
    let minutes = seconds.div_ceil(60);
    either(
        cx,
        || match seconds {
            0..100 => format!("약 {seconds}초"),
            _ => format!("약 {minutes}분"),
        },
        || match seconds {
            0..100 => format!("about {seconds}s"),
            _ => format!("about {minutes}min"),
        },
    )
}

pub fn kept_state(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전으로"),
        || format!("Can go back to {}", number(version)),
    )
}

// Going down.

pub fn may_break(played: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{played} 버전에서 연 월드는 예전 버전에서 깨질 수 있어요"),
        || {
            format!(
                "Opening a world from version {} in an older version could damage it",
                number(played)
            )
        },
    )
}

pub fn played(world: &PlayedWorld, version: &str, cx: &App) -> SharedString {
    let (name, when) = (&world.name, crate::words::ago(world.last_played, cx));
    let korean = is_korean(cx);
    // Without one there may still be backups, which wouldn't open in the older version either.
    let backup = match (&world.backup, korean) {
        (Some(date), true) => format!(", 백업 {date}"),
        (Some(date), false) => format!(", backed up {date}"),
        (None, _) => String::new(),
    };
    match korean {
        true => format!("{name} ({version}), 마지막 플레이 {when}{backup}"),
        false => format!("{name} ({version}), played {when}{backup}"),
    }
    .into()
}

pub fn copy_does(from: &str, to: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{from} 모드팩과 월드는 그대로 둬요. {to} 모드팩을 따로 만들어요."),
        || {
            format!(
                "Your {from} modpack and worlds stay as they are. We’ll create a separate {to} modpack."
            )
        },
    )
}

pub fn restore_does(date: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{date} 백업 시점의 월드로 되돌아가요. 그 뒤에 플레이한 내용은 빠져요."),
        || {
            format!(
                "We’ll roll back to the {date} backup. Progress after that won’t be in this world."
            )
        },
    )
}

pub fn world_of(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 월드"),
        || format!("{version} worlds"),
    )
}

/// 「2026-12-23 백업 복원」
pub fn restored(date: &str, cx: &App) -> SharedString {
    let day = date.split(' ').next().unwrap_or(date);
    either(
        cx,
        || format!("{day} 백업 쓰기"),
        || format!("Use {day} backup"),
    )
}

pub fn untouched(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전은 그대로 둬요"),
        || format!("{version} stays untouched"),
    )
}

pub fn copy_do(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 모드팩 따로 만들기"),
        || format!("Create a separate {version} modpack"),
    )
}

// On the way, done, and not done.

pub fn title_running(plan: &Plan, cx: &App) -> SharedString {
    let to = &plan.to;
    either(
        cx,
        || format!("{to} 버전으로 바꾸고 있어요"),
        || format!("Switching to version {}", number(to)),
    )
}

pub fn how_far(running: &Running, cx: &App) -> SharedString {
    let percent = running.percent;
    match running.left {
        None => format!("{percent}%").into(),
        Some(left) => {
            let left = about_seconds(left, cx);
            either(
                cx,
                || format!("{percent}% · {left} 남았어요"),
                || format!("{percent}% · {left} left"),
            )
        }
    }
}

pub fn fetched(plan: &Plan, running: &Running) -> SharedString {
    let step = format!("{} → {}", plan.from, plan.to);
    let speed = running
        .speed
        .map(|speed| format!(" ({speed:.1}MB/s)"))
        .unwrap_or_default();
    let (done, total) = (running.done_mb, running.total_mb);
    format!("{step} · {done:.1}MB / {total:.1}MB{speed}").into()
}

pub fn doing(running: &Running, cx: &App) -> SharedString {
    let (done, of) = (running.done, running.of);
    let file = match running.file.is_empty() {
        true => String::new(),
        false => format!(": {}", running.file),
    };
    either(
        cx,
        || match running.step {
            Step::Fetch => format!("새 파일을 받고 있어요 ({of}개 중 {done}개){file}"),
            Step::Verify => format!("받은 파일을 확인하고 있어요 ({of}개 중 {done}개){file}"),
            Step::BackUp => format!("월드를 백업하고 있어요{file}"),
            Step::Switch => format!("버전을 바꾸고 있어요{file}"),
        },
        || match running.step {
            Step::Fetch => format!("Downloading new files ({done} of {of}){file}"),
            Step::Verify => format!("Checking the files ({done} of {of}){file}"),
            Step::BackUp => format!("Backing up your worlds{file}"),
            Step::Switch => format!("Switching versions{file}"),
        },
    )
}

pub fn step(step: Step) -> Word {
    match step {
        Step::Fetch => Word("1. 새 파일 받기", "1. Download files"),
        Step::Verify => Word("2. 파일 확인하기", "2. Check files"),
        Step::BackUp => Word("3. 월드 백업하기", "3. Back up worlds"),
        Step::Switch => Word("4. 버전 바꾸기", "4. Switch versions"),
    }
}

pub fn can_cancel(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("지금 그만둬도 {version} 버전과 월드는 그대로예요"),
        || {
            let version = number(version);
            format!("If you stop now, version {version} and your worlds won’t change")
        },
    )
}

pub fn reused(files: u32, cx: &App) -> SharedString {
    either(
        cx,
        || format!("이미 받은 파일 {files}개는 그대로 써요"),
        || format!("Reusing {files} files"),
    )
}

pub fn title_done(plan: &Plan) -> Word {
    match plan.down {
        true => Word("예전 버전으로 바꿨어요", "Switched to an older version"),
        false => Word("새 버전으로 바꿨어요", "Switched to a newer version"),
    }
}

/// 「v4.2.0 버전으로 어떻게 돌아갈까요?」
pub fn how_back(before: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{before} 버전으로 어떻게 돌아갈까요?"),
        false => format!("How do you want to go back to {before}?"),
    }
    .into()
}

pub fn may_damage(now: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{now} 버전에서 연 월드는 예전 버전에서 깨질 수 있어요"),
        false => format!("Opening a world from {now} in an older version could damage it"),
    }
    .into()
}

pub fn back_id(back: Back) -> &'static str {
    match back {
        Back::Beside => "beside",
        Back::Worlds => "worlds",
        Back::Pack => "pack",
    }
}

pub fn back_title(back: Back) -> Word {
    match back {
        Back::Beside => Word("예전 버전 모드팩 따로 만들기", "Create a separate modpack"),
        Back::Worlds => Word("월드 되돌리고 버전 바꾸기", "Restore backup and switch"),
        Back::Pack => Word("모드팩 버전만 바꾸기", "Switch only the modpack version"),
    }
}

/// `backup`: when the worlds were backed up before the update.
pub fn back_does(
    back: Back,
    before: &str,
    backup: Option<&SharedString>,
    cx: &App,
) -> SharedString {
    match (back, backup, is_korean(cx)) {
        (Back::Beside, _, true) => {
            format!("지금 모드팩과 월드는 그대로 두고 {before} 모드팩을 따로 만들어요").into()
        }
        (Back::Beside, _, false) => format!(
            "Keep this modpack and its worlds as they are and create a separate {before} modpack"
        )
        .into(),
        (Back::Worlds, Some(date), true) => {
            format!("{date} 백업으로 되돌려요. 그 뒤에 플레이한 내용은 이 월드에서 빠져요.").into()
        }
        (Back::Worlds, Some(date), false) => {
            format!("Restore the backup from {date}. Later progress won’t be in this world.").into()
        }
        (Back::Worlds, None, _) => Word(
            "이 버전으로 바꾸기 전의 백업이 없어요",
            "There’s no backup from before the update",
        )
        .say(cx),
        (Back::Pack, ..) => Word(
            "지금 월드를 그대로 써요. 새 버전의 블록과 아이템이 사라질 수 있어요.",
            "Keep your current worlds. Blocks and items from the newer version may disappear.",
        )
        .say(cx),
    }
}

pub fn take_back(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전으로 되돌리기"),
        || format!("Go back to version {}", number(version)),
    )
}

pub fn went(plan: &Plan, cx: &App) -> SharedString {
    let to = &plan.to;
    either(
        cx,
        || format!("이제 {to} 버전이에요"),
        || format!("You’re now on version {}", number(to)),
    )
}

pub fn backed_up(date: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{date}에 백업을 하나 만들어 뒀어요"),
        || format!("We saved a backup ({date})"),
    )
}

pub fn so_many_files(count: usize, cx: &App) -> SharedString {
    either(
        cx,
        || format!("파일 {count}개"),
        || format!("{count} files"),
    )
}

pub fn title_failed(plan: &Plan) -> Word {
    match plan.down {
        true => Word(
            "예전 버전으로 바꾸지 못했어요",
            "We couldn’t switch to the older version",
        ),
        false => Word(
            "새 버전으로 바꾸지 못했어요",
            "We couldn’t switch to the newer version",
        ),
    }
}

pub fn unchanged(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전 그대로"),
        || format!("Still on version {}", number(version)),
    )
}

/// What went wrong and what to do about it.
pub fn why(why: &Why, cx: &App) -> SharedString {
    match why {
        Why::BadFile => Word(
            "받은 파일 하나가 깨졌어요. 다시 해 보면 그 파일을 새로 받아요.",
            "One of the downloaded files is damaged. Try again to download a fresh copy.",
        )
        .say(cx),
        Why::Unreachable => Word(
            "서버가 답하지 않아요. 인터넷 연결을 확인하고 다시 해 보세요.",
            "The server isn’t responding. Check your internet connection and try again.",
        )
        .say(cx),
        Why::NoRoom => Word(
            "저장 공간이 모자라요. 공간을 비우고 다시 해 보세요.",
            "There isn’t enough disk space. Free up some space and try again.",
        )
        .say(cx),
        Why::Other(words) => words.clone(),
    }
}

pub fn nothing_lost(version: &str, kept: u32, cx: &App) -> SharedString {
    either(
        cx,
        || {
            let kept = match kept {
                0 => String::new(),
                kept => format!(" 이미 받은 파일 {kept}개는 그대로 써요."),
            };
            format!("{version} 버전과 월드는 그대로예요. 바로 게임을 켤 수 있어요.{kept}")
        },
        || {
            let kept = match kept {
                0 => String::new(),
                kept => format!(" We’ll reuse the files you already downloaded ({kept})."),
            };
            let version = number(version);
            format!("Version {version} and your worlds are unchanged. You can play now.{kept}")
        },
    )
}

pub fn keep_version(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{version} 버전 그대로 쓰기"),
        || format!("Keep version {}", number(version)),
    )
}

// A file that was dropped.

pub fn recognised(down: bool) -> Word {
    match down {
        true => Word(
            "이 모드팩의 예전 버전이에요",
            "This is an older version of your modpack",
        ),
        false => Word(
            "이 모드팩의 새 버전이에요",
            "This is a newer version of your modpack",
        ),
    }
}

pub fn another_pack(pack: &Pack, cx: &App) -> SharedString {
    let name = &pack.name;
    let with = if ends_closed(name) { "과" } else { "와" };
    either(
        cx,
        || format!("{name}{with} 다른 모드팩이에요"),
        || format!("This modpack is different from {name}"),
    )
}

pub fn mods(count: u32, cx: &App) -> SharedString {
    either(cx, || format!("{count}개"), || format!("{count}"))
}

pub fn stays_beside(name: &str, cx: &App) -> SharedString {
    let name = short(name);
    either(
        cx,
        || format!("{name} 모드팩은 그대로예요"),
        || format!("{name} stays as it is"),
    )
}

pub fn java(version: u8, cx: &App) -> SharedString {
    either(
        cx,
        || format!("자바 {version} 버전을 자동으로 준비해요"),
        || format!("We’ll set up Java {version}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::sample::Sample;

    #[test]
    fn a_name_is_said_without_its_surname() {
        let names = [
            "Prominence™ II: Hasturian Era",
            "All the Mods 10 - ATM10",
            "Cobblemon Official Modpack [Fabric]",
            "Craft to Exile 2",
        ];
        assert_eq!(
            names.map(short),
            [
                "Prominence II",
                "All the Mods 10",
                "Cobblemon Official Modpack",
                "Craft to Exile 2"
            ]
        );
    }

    #[test]
    fn a_sentence_leaves_out_what_does_not_happen() {
        let mut plan = Sample::default().up();
        let say = |plan: &Plan| mods_change(plan, Tense::Will, true);
        assert_eq!(
            say(&plan),
            "모드 14개는 추가되고 21개는 빠지고 15개는 버전이 바뀌어요"
        );
        plan.updated.clear();
        assert_eq!(say(&plan), "모드 14개는 추가되고 21개는 빠져요");
        plan.added.clear();
        assert_eq!(say(&plan), "모드 21개는 빠져요");
        plan.removed.clear();
        assert_eq!(say(&plan), "모드는 그대로예요");

        let plan = Sample::default().up();
        assert_eq!(
            mods_change(&plan, Tense::Did, false),
            "14 added, 21 removed, and 15 changed (634 in total)"
        );
    }

    #[test]
    fn only_what_stays_is_said_to_stay() {
        let mut plan = Sample::default().up();
        assert_eq!(safe(&plan, true), "월드와 조작 키, 직접 추가한 모드 5개");
        plan.mine[0].fate = Fate::TurnedOff;
        // One of the settings files is replaced.
        assert_eq!(safe(&plan, true), "월드와 서버 목록, 조작 키");
        plan.settings.pop();
        plan.settings.pop();
        assert_eq!(
            safe(&plan, true),
            "월드, 조작 키, 서버 목록과 고친 설정 1개"
        );

        plan.off = vec!["Jade".into(), "Sodium".into()];
        let down = |plan: &Plan| safe_down(plan, true);
        assert_eq!(down(&plan), "직접 추가한 모드 4개와 꺼 둔 모드 2개");
        plan.mine.truncate(1);
        assert_eq!(down(&plan), "꺼 둔 모드 2개");
        plan.off.clear();
        assert_eq!(down(&plan), "조작 키");
    }
}
