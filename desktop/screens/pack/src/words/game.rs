//! What it says about the game, its worlds and servers, and the pictures taken in it.

use gpui::{App, SharedString};
use moru_frame::{Both, Word, is_korean, lasting};
use moru_ui::grouped;

use super::{ago, either};
use crate::{
    data::{Backup, Mode, Opens, Pack, Played, Trouble, World},
    standing::Standing,
};

pub fn mode(mode: Mode) -> Word {
    match mode {
        Mode::Survival => Word("서바이벌", "Survival"),
        Mode::Creative => Word("크리에이티브", "Creative"),
        Mode::Adventure => Word("어드벤처", "Adventure"),
        Mode::Hardcore => Word("하드코어", "Hardcore"),
    }
}

/// Its place in the band.
pub const STARTING: Word = Word("켜는 중", "Starting");

pub fn last_time(seconds: u32, cx: &App) -> SharedString {
    let last = moru_frame::clock(seconds);
    either(
        cx,
        || format!("지난번 {last}"),
        || format!("Last time: {last}"),
    )
}

pub fn playing(since: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("플레이 중 {since}"),
        || format!("Playing {since}"),
    )
}

pub const STOP_ASK: Word = Word("게임을 끌까요?", "Quit the game?");
pub const STOP_LOSES: Word = Word(
    "저장하지 않은 내용이 사라질 수 있어요. 월드를 먼저 저장해 주세요.",
    "Unsaved changes may be lost. Save your world first.",
);
pub const KEEP_PLAYING: Word = Word("계속 플레이하기", "Keep playing");

/// Above one's worlds.
pub const SEE_DOWNLOADS: Word = Word("받는 상황 보기", "View downloads");
pub const SEE_START: Word = Word("켜는 과정 보기", "Launch details");
pub const GETS_FILES: Word = Word(
    "게임을 켜기 전에 필요한 파일을 받고 있어요",
    "Downloading files needed to launch the game",
);
pub const READS_MODS: Word = Word(
    "게임 파일과 모드를 읽고 있어요",
    "Loading game files and mods",
);
pub const IN_GAME: Word = Word("게임 중", "Playing");

pub fn going_into(place: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{place}에 들어가고 있어요"),
        || format!("Opening {place}"),
    )
}

pub fn playing_in(place: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{place}에서 플레이하고 있어요"),
        || format!("Playing in {place}"),
    )
}

/// 「램 6.8 / 10GB」, and 「램 11.8GB」 for a game that takes more than it was given: Java needs some for itself beside that.
pub fn memory(used: f32, given: u32, cx: &App) -> SharedString {
    let of = match used > given as f32 {
        true => String::new(),
        false => format!(" / {given}"),
    };
    either(
        cx,
        || format!("램 {used:.1}{of}GB"),
        || format!("Memory: {used:.1}{of}GB"),
    )
}

/// What is done in the official launcher.
pub const OPENING: Word = Word(
    "Minecraft Launcher를 열고 있어요",
    "Opening Minecraft Launcher",
);
pub const THEN_PLAY: Word = Word(
    "공식 런처 창이 열리면 거기서 플레이를 눌러 주세요",
    "When the official launcher opens, press Play in that window",
);
pub const PLAY_THERE: Word = Word(
    "이제 Minecraft Launcher 창에서 플레이를 눌러 주세요",
    "Now press Play in Minecraft Launcher",
);
pub const OPEN_AGAIN: Word = Word("런처 창 다시 열기", "Reopen launcher");
pub const GET_OFFICIAL: Word = Word(
    "minecraft.net에서 공식 런처를 설치해 주세요",
    "Install the official launcher from minecraft.net",
);
pub const AFTER_THAT: Word = Word(
    "설치한 뒤 내 모드팩에서 다시 플레이를 눌러 주세요",
    "After installing it, go back to My modpacks and press Play again",
);
pub const SITE_AGAIN: Word = Word("받는 곳 다시 열기", "Reopen download page");
/// Beside that, as long as nobody has.
pub const SIGN_IN_INSTEAD: Word = Word(
    "로그인하고 모루에서 바로 켜기",
    "Sign in to play straight from moru",
);
/// Before all that, for somebody who has neither.
pub const SIGN_IN_TO_PLAY: Word =
    Word("로그인하면 바로 켤 수 있어요", "Sign in to play right away");
pub const WITH_MICROSOFT: Word = Word("Microsoft로 로그인", "Sign in with Microsoft");
pub const PLAY_OFFICIALLY: Word = Word("공식 런처로 켜기", "Use the official launcher");

/// Why the last try came to nothing: 「이 계정에는 마인크래프트 자바 에디션이 없어요. 다른 Microsoft 계정으로 로그인해 보세요.」
pub fn not_signed_in(why: &Both, then: Option<&Both>, cx: &App) -> SharedString {
    match then {
        Some(then) => format!("{}. {}.", why.say(cx), then.say(cx)).into(),
        None => why.say(cx),
    }
}

pub fn is_there(pack: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("공식 런처에 {pack} 모드팩을 추가했어요. 모루에서 할 일은 끝났어요."),
        || format!("{pack} is in the official launcher. You’re done here in moru."),
    )
}

/// Why it ended.
pub fn trouble(trouble: &Trouble, cx: &App) -> SharedString {
    match trouble {
        Trouble::NoStart { why } => why.clone(),
        Trouble::NoPlayer { why, .. } => why.say(cx),
        Trouble::Memory { given, .. } => either(
            cx,
            || format!("게임에 쓸 램 {given}GB가 모자라서 게임이 꺼졌어요"),
            || format!("The game ran out of its {given}GB of memory"),
        ),
        Trouble::TooMuchMemory { given, .. } => either(
            cx,
            || format!("게임에 {given}GB를 쓰기엔 컴퓨터에 남은 램이 모자라요"),
            || format!("Your computer doesn’t have {given}GB free for the game"),
        ),
        Trouble::Missing { mods, .. } => {
            let first = mods.first().cloned().unwrap_or_default();
            match mods.len() {
                ..2 => either(
                    cx,
                    || format!("게임에 필요한 {first} 모드가 빠졌어요"),
                    || format!("The game is missing a required mod: {first}"),
                ),
                all => {
                    let more = all - 1;
                    either(
                        cx,
                        || format!("게임에 필요한 {first} 외 {more}개 모드가 빠졌어요"),
                        || format!("The game is missing required mods: {first} and {more} more"),
                    )
                }
            }
        }
        Trouble::Twice { name, .. } => either(
            cx,
            || format!("{name} 모드가 두 개라서 게임이 꺼졌어요"),
            || format!("The game found two copies of {name}"),
        ),
        Trouble::Broken { name, .. } => either(
            cx,
            || format!("{name} 파일이 깨져서 게임을 켜지 못했어요"),
            || format!("A damaged {name} file stopped the game from launching"),
        ),
        Trouble::WrongLoader {
            name,
            theirs: Some(theirs),
            ours,
            ..
        } => either(
            cx,
            || format!("{name} 모드는 {theirs}용이라 이 모드팩의 {ours}에서 쓸 수 없어요"),
            || format!("{name} is for {theirs}, but this modpack uses {ours}"),
        ),
        Trouble::WrongLoader { name, ours, .. } => either(
            cx,
            || format!("{name} 모드는 이 모드팩의 {ours}에서 쓸 수 없어요"),
            || format!("{name} doesn’t work with {ours}, which this modpack uses"),
        ),
        Trouble::Java {
            needs: Some(java), ..
        } => either(
            cx,
            || format!("이 모드팩은 자바 {java}에서 실행돼요"),
            || format!("This modpack needs Java {java} to run"),
        ),
        Trouble::Java { needs: None, .. } => Word(
            "고른 자바로는 이 모드팩을 켤 수 없어요",
            "This modpack doesn’t run on the Java you chose",
        )
        .say(cx),
        Trouble::Arguments { .. } => Word(
            "입력한 JVM 인자를 자바가 인식하지 못했어요",
            "Java didn’t recognize one of your JVM arguments",
        )
        .say(cx),
        Trouble::Command { .. } => Word(
            "게임을 켜기 전 명령이 제대로 끝나지 않았어요",
            "The command you set to run before launch didn’t finish successfully",
        )
        .say(cx),
        Trouble::Graphics {
            page: Some((maker, _)),
        } => either(
            cx,
            || format!("{maker} 그래픽 드라이버를 업데이트해 주세요"),
            || format!("Update your {maker} graphics driver"),
        ),
        Trouble::Graphics { page: None } => Word(
            "그래픽 드라이버를 업데이트해 주세요",
            "Update your graphics driver",
        )
        .say(cx),
        Trouble::Mod { name, .. } => either(
            cx,
            || format!("{name} 모드 때문에 게임이 꺼진 것 같아요"),
            || format!("{name} may have caused the crash"),
        ),
        Trouble::Unknown => Word(
            "게임이 꺼진 이유를 기록에서 찾지 못했어요",
            "The game log doesn’t say why it crashed",
        )
        .say(cx),
    }
}

/// What the button does about it. None where moru can only start the game once more.
pub fn mend(trouble: &Trouble, cx: &App) -> Option<SharedString> {
    let words = match trouble {
        Trouble::Memory {
            enough: Some(enough),
            ..
        } => either(
            cx,
            || format!("램을 {enough}GB로 늘리고 다시 켜기"),
            || format!("Increase memory to {enough}GB and relaunch"),
        ),
        Trouble::TooMuchMemory {
            enough: Some(enough),
            ..
        } => either(
            cx,
            || format!("{enough}GB로 줄이고 다시 켜기"),
            || format!("Use {enough}GB and relaunch"),
        ),
        Trouble::Missing { mods, can: true } => match &mods[..] {
            [one] => either(
                cx,
                || format!("{one}{} 받고 다시 켜기", object(one)),
                || format!("Download {one} and relaunch"),
            ),
            _ => Word(
                "빠진 모드를 받고 다시 켜기",
                "Download missing mods and relaunch",
            )
            .say(cx),
        },
        Trouble::Twice { can: true, .. } => Word(
            "이전 버전을 빼고 다시 켜기",
            "Disable the older version and relaunch",
        )
        .say(cx),
        Trouble::Broken { can: true, .. } => Word(
            "파일을 다시 받고 켜기",
            "Download the file again and launch",
        )
        .say(cx),
        Trouble::WrongLoader { can: true, .. } => {
            Word("이 모드를 빼고 다시 켜기", "Disable this mod and relaunch").say(cx)
        }
        Trouble::Java {
            needs: Some(java),
            can: true,
            is_here: true,
        } => either(
            cx,
            || format!("자바 {java}{} 다시 켜기", by(*java)),
            || format!("Relaunch with Java {java}"),
        ),
        Trouble::Java {
            needs: Some(java),
            can: true,
            ..
        } => either(
            cx,
            || format!("자바 {java}{} 받고 다시 켜기", object(&java.to_string())),
            || format!("Download Java {java} and relaunch"),
        ),
        Trouble::Java { can: true, .. } => {
            Word("맞는 자바로 다시 켜기", "Relaunch with the right Java").say(cx)
        }
        Trouble::Mod { name, can: true } => either(
            cx,
            || format!("{name} 모드를 잠시 빼고 다시 켜기"),
            || format!("Relaunch without {name} this time"),
        ),
        _ => return None,
    };
    Some(words)
}

/// What should be known before that, or after it.
pub fn besides(trouble: &Trouble, cx: &App) -> Option<SharedString> {
    let words = match trouble {
        Trouble::NoPlayer { then, .. } => return then.as_ref().map(|then| then.say(cx)),
        Trouble::Graphics { .. } => Word(
            "설치한 뒤 컴퓨터를 다시 켜 주세요",
            "Restart your computer after installing the driver",
        ),
        Trouble::Unknown => Word(
            "도움을 요청할 때 복사한 기록을 문의에 붙여넣어 주세요",
            "Paste the copied log into your support request",
        ),
        _ => return None,
    };
    Some(words.say(cx))
}

pub const START_AGAIN: Word = Word("다시 켜기", "Relaunch");
pub const MEND_ARGUMENTS: Word = Word("JVM 인자 고치기", "Edit JVM arguments");
pub const MEND_COMMAND: Word = Word("켜기 전 명령 고치기", "Edit launch command");
pub const GAMES_LOG: Word = Word("게임이 남긴 기록", "Game log");
pub const COPY_LOG: Word = Word("기록 복사하기", "Copy log");
pub const LOG_COPIED: Word = Word("기록을 복사했어요", "Log copied");

pub fn driver_page(maker: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{maker} 드라이버 페이지 열기"),
        || format!("Open {maker} driver support"),
    )
}

pub const WITHOUT_MANGCHI: Word = Word(
    "망치 모드를 넣지 못해 번역이 안 보일 수 있어요",
    "Mangchi couldn’t be added, so translations may not show",
);

/// 「총 61시간 플레이」
pub fn played_for(minutes: u32, cx: &App) -> SharedString {
    let time = hours(minutes, cx);
    either(
        cx,
        || format!("총 {time} 플레이"),
        || format!("{time} played"),
    )
}

pub fn played_last(when: Played, cx: &App) -> SharedString {
    let when = ago(when, cx);
    either(
        cx,
        || format!("마지막 플레이 {when}"),
        || format!("Last played {when}"),
    )
}

/// 「14시간 20분」
fn hours(minutes: u32, cx: &App) -> SharedString {
    lasting(minutes.saturating_mul(60), cx)
}

/// How its translation stands, for whom playing comes first.
pub fn translation_in_short(pack: &Pack, cx: &App) -> Option<SharedString> {
    if let Some(of) = &pack.translating {
        return Some(of.say(cx));
    }
    if let Standing::Offered(given) = Standing::of(pack)
        && given.fits
    {
        return Some(super::offered(pack, cx));
    }
    match pack.percent()? {
        0 => Some(Word("아직 번역이 없어요", "No translation yet").say(cx)),
        percent => Some(super::translated(percent, &pack.languages, cx)),
    }
}

pub const SINGLE: Word = Word("월드", "Worlds");
pub const MULTI: Word = Word("서버", "Servers");
pub const NO_WORLD_YET: Word = Word(
    "게임에서 월드를 만들면 여기에 보여요",
    "Worlds you create in the game will appear here",
);
pub const IMPORT_WORLD: Word = Word("월드 가져오기", "Import world");
pub const ANOTHER_FILE: Word = Word("다른 파일 고르기", "Choose another file");
pub const NOT_A_WORLD: Word = Word(
    "마인크래프트 월드가 아니에요. level.dat이 든 폴더나 ZIP을 골라 주세요.",
    "This isn’t a world. Choose a folder or ZIP with level.dat.",
);
pub const ENTER: Word = Word("들어가기", "Play world");
pub const JOIN: Word = Word("접속하기", "Join server");
pub const NO_ANSWER_THERE: Word = Word("서버에서 답이 없어요", "Server not responding");

/// 「접속 중 3 / 12명」
pub fn playing_there(on: u32, room: u32, cx: &App) -> SharedString {
    let [on, room] = [on, room].map(|count| grouped(count.into()));
    either(
        cx,
        || format!("접속 중 {on} / {room}명"),
        || format!("{on} / {room} online"),
    )
}

pub const WORLD_TOOLS: Word = Word("월드 더 보기", "World options");
pub const TRANSLATE_WORLD: Word = Word("이 월드 번역하기", "Translate this world");
pub const BACK_UP: Word = Word("백업하기", "Back up");
pub const DUPLICATE_WORLD: Word = Word("월드 복제하기", "Duplicate world");
pub const REMOVE_WORLD: Word = Word("월드 지우기", "Delete world");
pub const MAP_TRANSLATED: Word = Word("한국어로 보여요", "In Korean");

pub fn map_lines(lines: u32, cx: &App) -> SharedString {
    let lines = grouped(lines.into());
    either(
        cx,
        || format!("맵 속 글 {lines}줄"),
        || format!("{lines} map lines"),
    )
}

fn megabytes(size: u32, cx: &App) -> SharedString {
    let space = if is_korean(cx) { "" } else { " " };
    match size {
        ..1024 => format!("{size}{space}MB"),
        _ => format!("{:.1}{space}GB", f64::from(size) / 1024.),
    }
    .into()
}

/// 「412MB」, 「34시간」, 「2시간 전」
pub fn about_world(world: &World, cx: &App) -> Vec<SharedString> {
    let when = world.last_played.map(|when| ago(when, cx));
    // Nobody has been in it yet.
    let played = when.is_some().then(|| hours(world.played, cx));
    let facts = [Some(megabytes(world.size_mb, cx)), played, when];
    facts.into_iter().flatten().collect()
}

pub const RESTORE_BACKUP: Word = Word("백업으로 되돌리기", "Restore from backup");
pub const WHICH_BACKUP: Word = Word(
    "언제의 월드로 되돌릴까요?",
    "Which backup do you want to restore?",
);
pub const BACKS_UP_FIRST: Word = Word(
    "지금 월드를 먼저 백업한 뒤 되돌려요",
    "Your current world will be backed up before restoring",
);
pub const IS_BACKED_UP: Word = Word(
    "마지막으로 플레이한 뒤에 만든 백업이 있어요",
    "Your latest progress is already backed up",
);
pub const NO_BACKUP_YET: Word = Word(
    "아직 이 월드의 백업이 없어요",
    "No backups of this world yet",
);
pub const UNREADABLE_BACKUP: Word = Word(
    "이 백업 파일을 읽지 못했어요",
    "Can’t read this backup file",
);
pub const CURRENT_WORLD: Word = Word("지금 월드", "Current world");
pub const RESTORE: Word = Word("되돌리기", "Restore");

/// Of so many worlds.
pub fn backs_up(worlds: usize) -> Word {
    match worlds {
        1 => Word("월드를 백업하고 있어요", "Backing up your world"),
        _ => Word("월드를 백업하고 있어요", "Backing up your worlds"),
    }
}

pub fn go_back(worlds: usize) -> Word {
    match worlds {
        1 => Word("월드를 되돌리고 있어요", "Restoring your world"),
        _ => Word("월드를 되돌리고 있어요", "Restoring your worlds"),
    }
}

/// 「백업 3개」
pub fn backups(count: u32, cx: &App) -> SharedString {
    either(
        cx,
        || format!("백업 {count}개"),
        || match count {
            1 => "1 backup".into(),
            _ => format!("{count} backups"),
        },
    )
}

/// 「412MB / 34시간 플레이 / Minecraft 1.20.1」
pub fn about_backup(backup: &Backup, cx: &App) -> SharedString {
    let mut about = megabytes(backup.size_mb, cx).to_string();
    if let Some(was) = &backup.was {
        about += " / ";
        about += &match is_korean(cx) {
            true => format!("{} 플레이", hours(was.played, cx)),
            false => format!("{} played", hours(was.played, cx)),
        };
        if let Some(game) = &was.game {
            about += " / Minecraft ";
            about += game;
        }
    }
    about.into()
}

/// What the pack's `version` of the game makes of a world that another one has saved.
pub fn opening(opens: Opens, version: &str, cx: &App) -> Option<SharedString> {
    let words = match opens {
        Opens::AsItIs => return None,
        Opens::Upgraded => either(
            cx,
            || format!("이 월드를 열면 Minecraft {version} 버전으로 바뀌어요"),
            || format!("Opening this world will upgrade it to Minecraft {version}"),
        ),
        Opens::MayBreak => either(
            cx,
            || format!("예전 버전인 Minecraft {version}에서 열면 월드가 깨질 수 있어요"),
            || {
                format!(
                    "Opening this world in Minecraft {version}, an older version, could damage it"
                )
            },
        ),
    };
    Some(words)
}

/// 「2026-12-26 16:30 백업으로 되돌릴까요?」
pub fn restore_from(made: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{made} 백업으로 되돌릴까요?"),
        || format!("Restore the backup from {made}?"),
    )
}

pub fn saved_in(version: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("Minecraft {version}에서 저장한 월드예요"),
        || format!("This world was saved in Minecraft {version}"),
    )
}

/// 「백업하는 중 120 / 412MB」
pub fn backed_up_so_far(done: u32, total: u32, cx: &App) -> SharedString {
    let (done, total) = (grouped(done.into()), grouped(total.into()));
    either(
        cx,
        || format!("백업하는 중 {done} / {total}MB"),
        || format!("Backing up: {done} / {total} MB"),
    )
}

/// 「보스 실험장을 지웠어요」
pub fn removed(world: &str, cx: &App) -> SharedString {
    either(
        cx,
        || format!("{world}{} 지웠어요", object(world)),
        || format!("Deleted {world}"),
    )
}

/// 「을」 or 「를」.
fn object(word: &str) -> &'static str {
    if ends_closed(word) { "을" } else { "를" }
}

/// 「으로」 or 「로」 after a number, as it is read out.
fn by(number: u32) -> &'static str {
    match number % 10 {
        0 | 3 | 6 => "으로",
        _ => "로",
    }
}

/// Whether a word ends in a consonant when it is said, by which its particle is chosen.
pub fn ends_closed(word: &str) -> bool {
    let last = word.chars().rev().find(|letter| letter.is_alphanumeric());
    match last {
        Some(letter @ '가'..='힣') => !(letter as u32 - '가' as u32).is_multiple_of(28),
        // As they are read out: 일, 삼, 육, 칠, 팔 and 영 end in one.
        Some(digit @ '0'..='9') => matches!(digit, '0' | '1' | '3' | '6' | '7' | '8'),
        Some(letter) => matches!(letter.to_ascii_lowercase(), 'l' | 'm' | 'n' | 'r'),
        None => false,
    }
}

pub const PHOTO_BEFORE: Word = Word("이전 스크린샷", "Previous screenshot");
pub const PHOTO_NEXT: Word = Word("다음 스크린샷", "Next screenshot");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_takes_the_particle_it_ends_for() {
        let words = [
            "보스 실험장",
            "빌드 테스트",
            "Sunken Citadel",
            "하스투리안 생존 (복사본)",
            "World 2",
            "월드 3",
        ];
        assert_eq!(words.map(object), ["을", "를", "을", "을", "를", "을"]);
    }
}
