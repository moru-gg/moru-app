//! What the drawer says.

use gpui::{App, SharedString};
use moru_frame::{Now, Word, clock, is_korean, lasting, size, words as common};
use moru_ui::grouped;

use crate::data::{Again, App as TheApp, ByHand, Download, Is, Passage, State, Step, Stuck, Why};

pub const DOWNLOADS: Word = Word("받기", "Downloads");
pub const IN_PROGRESS: Word = Word("진행 중", "In progress");
pub const LAUNCH: Word = Word("게임 켜기", "Launch game");
pub const PAUSE_ALL: Word = Word("모두 멈추기", "Pause all");
pub const RESUME_ALL: Word = Word("모두 이어서 받기", "Resume all");
pub const PAUSE: Word = Word("잠시 멈추기", "Pause");
pub const RESUME: Word = Word("이어서 받기", "Resume download");
pub const STOP: Word = Word("받기 그만두기", "Stop download");
pub const FIRST: Word = Word("먼저 받기", "Download first");
pub const AFTER_OTHERS: Word = Word(
    "앞의 모드팩을 다 받으면 시작해요",
    "Starts when the current download finishes",
);
pub const OTHER_FOLDER: Word = Word("다른 폴더에 받기", "Choose another location");
pub const STOP_ASK: Word = Word(
    "이 모드팩 받기를 그만둘까요?",
    "Stop downloading this modpack?",
);
pub const KEEP: Word = Word("계속 받기", "Keep downloading");

/// What the person gets himself.
pub const OPEN_PAGE: Word = Word("받는 곳 열기", "Open file page");
pub const FOUND: Word = Word("찾았어요", "Found");
pub const SAVE_THEM: Word = Word(
    "다운로드 폴더에 저장하면 모루가 찾아서 이어서 받아요",
    "Save them in Downloads. moru will find them and resume automatically.",
);
pub const USE_APP: Word = Word("CurseForge 앱으로 받기", "Use the CurseForge app");

pub const LAST_MINUTE: Word = Word("지난 1분 속도", "Speed over the last minute");
pub const LOG: Word = Word("게임 기록", "Game log");
pub const SOURCE: Word = Word("받는 곳", "Source");

/// The lists of files.
pub const NOW: Word = Word("받는 중", "Active");
pub const DONE: Word = Word("받은 파일", "Finished");
pub const AGAIN: Word = Word("다시 받는 중", "Retrying");
pub const STUCK: Word = Word("기다리는 중", "Waiting");
pub const NO_FILES: Word = Word("여기에 해당하는 파일이 없어요", "No files in this group");

const HERE: Word = Word("이미 있어요", "Already installed");
const PUT_IN: Word = Word("게임에 넣은 번역", "Added to your game");
const SHARED: Word = Word(
    "다른 사람이 moru.gg에 올린 무료 번역",
    "Free translation uploaded to moru.gg",
);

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

/// What the bar says of all of them. The first that moves is what there is to say; that it stands still, too.
pub fn all_in_short(lead: &Download, downloads: usize, starts: usize, cx: &App) -> SharedString {
    match (&lead.state, downloads, starts) {
        (State::Paused, ..) => Word("받기 멈춤", "Downloads paused").say(cx),
        (State::Offline { .. }, ..) => Word("인터넷 대기 중", "Waiting for internet").say(cx),
        (State::Active | State::Waiting, 0, _) => either(
            cx,
            || format!("켜는 중 {starts}개"),
            || format!("Launching ({starts})"),
        ),
        (State::Active | State::Waiting, _, 0) => either(
            cx,
            || format!("받는 중 {downloads}개"),
            || format!("Downloads ({downloads})"),
        ),
        (State::Active | State::Waiting, ..) => either(
            cx,
            || format!("받기 {downloads}개, 켜는 중 {starts}개"),
            || format!("Downloads: {downloads}, launching: {starts}"),
        ),
        _ => lead.far.brief(cx),
    }
}

/// The largest words on it: how long it will still take, or why nobody can say.
pub fn title(download: &Download, cx: &App) -> SharedString {
    let far = &download.far;
    match &download.state {
        State::Active => match (far.left, far.since) {
            (Some(left), _) => {
                let left = lasting(left.max(1), cx);
                either(
                    cx,
                    || format!("{left}쯤 남았어요"),
                    || format!("About {left} left"),
                )
            }
            (None, Some(_)) => far.brief(cx),
            (None, None) => doing(download, cx),
        },
        State::Paused => Word("받기를 멈췄어요", "Download paused").say(cx),
        State::Offline { .. } => Now::ForNetwork.say(cx),
        State::Waiting => Now::Queued.say(cx),
        State::ByHand(files) => by_hand(files, cx),
        State::Done => Now::Done.say(cx),
        State::NoRoom { .. } => Now::NoRoom.say(cx),
        State::BadFile { .. } | State::Failed { .. } => Now::Failed.say(cx),
    }
}

/// What it is at, for the time nobody can say how long that takes.
fn doing(download: &Download, cx: &App) -> SharedString {
    match download.far.now {
        Some(Now::Opening) => Word("모드팩을 열고 있어요", "Opening the modpack"),
        Some(Now::Loader | Now::Building(..)) => {
            Word("로더를 준비하고 있어요", "Preparing the loader")
        }
        Some(Now::BackUp) => Word("월드를 백업하고 있어요", "Backing up your worlds"),
        Some(Now::Placing(..)) => Word("게임 폴더를 준비하고 있어요", "Preparing the game folder"),
        Some(Now::ForSite(seconds)) => {
            let after = lasting(seconds, cx);
            return either(
                cx,
                || format!("{after} 뒤에 이어서 받아요"),
                || format!("Resuming in {after}"),
            );
        }
        Some(now @ (Now::ForGame | Now::ForServer(_))) => return now.say(cx),
        _ if download.is_start() && download.far.megabytes.is_none() => {
            Word("게임을 켜고 있어요", "Starting the game")
        }
        _ => Word("받고 있어요", "Downloading"),
    }
    .say(cx)
}

/// What stands behind the arrow: the file that comes, or what else it is at.
pub fn at(download: &Download, cx: &App) -> Option<SharedString> {
    let java = download
        .steps
        .iter()
        .find_map(|passage| match passage.step {
            Step::Java(java) => java,
            _ => None,
        });
    match (download.far.now, java) {
        (Some(Now::Java), Some(java)) if download.is_start() => {
            // 「자바 17을」, 「자바 25를」
            let object = match java % 10 {
                2 | 4 | 5 | 9 => "를",
                _ => "을",
            };
            Some(either(
                cx,
                || format!("게임을 켜는 데 쓸 자바 {java}{object} 받고 있어요"),
                || format!("Downloading Java {java} to launch the game"),
            ))
        }
        _ => {
            let file = download.files.now.first().map(|file| file.name.clone());
            file.or_else(|| download.far.left.map(|_| doing(download, cx)))
        }
    }
}

/// Why nothing comes, where the person can only wait.
pub fn why_it_waits(download: &Download, cx: &App) -> Option<SharedString> {
    match (&download.state, download.far.now) {
        (State::Offline { seconds }, _) => {
            let since = clock(*seconds);
            Some(either(
                cx,
                || format!("인터넷에 연결되면 알아서 이어서 받아요 ({since})"),
                || format!("Downloading resumes when you’re back online. ({since})"),
            ))
        }
        (State::Active, Some(Now::ForSite(_))) => Some(ASKED_TO_WAIT.say(cx)),
        _ => None,
    }
}

const ASKED_TO_WAIT: Word = Word(
    "받는 곳에서 잠시 쉬어 달라고 했어요",
    "The source asked us to wait a moment",
);

pub fn last_time(seconds: u32, cx: &App) -> SharedString {
    let last = clock(seconds);
    either(
        cx,
        || format!("지난번 {last}"),
        || format!("Last time: {last}"),
    )
}

pub fn since(seconds: u32, cx: &App) -> SharedString {
    let since = lasting(seconds, cx);
    either(
        cx,
        || format!("받기 시작한 지 {since}"),
        || format!("Started {since} ago"),
    )
}

/// 「1,878MB, 3분 41초 걸렸어요」
pub fn took(download: &Download, cx: &App) -> SharedString {
    let took = lasting(download.seconds.max(1), cx);
    let took = either(
        cx,
        || format!("{took} 걸렸어요"),
        || format!("Downloaded in {took}"),
    );
    match download.far.megabytes {
        Some((_, of)) => format!("{}, {took}", whole(of, cx)).into(),
        None => took,
    }
}

/// How much there is and how much there has to be.
pub fn too_small(disk: &str, free: u32, needed: u32, cx: &App) -> SharedString {
    let [free, needed] = [free, needed].map(|megabytes| large(megabytes, cx));
    either(
        cx,
        || format!("{disk}에 {free}가 남았어요. 받으려면 {needed}가 있어야 해요."),
        || format!("{disk} has {free} free. The download needs {needed}."),
    )
}

pub fn empty_cache(megabytes: u32, cx: &App) -> SharedString {
    let megabytes = large(megabytes, cx);
    either(
        cx,
        || format!("쓰지 않는 파일 {megabytes} 비우기"),
        || format!("Clear {megabytes} of unused files"),
    )
}

/// Why it didn't come.
pub fn why(state: &State, cx: &App) -> SharedString {
    match state {
        State::BadFile { file } => either(
            cx,
            || format!("받은 파일이 깨져 있어요: {file}"),
            || format!("A downloaded file is corrupt: {file}"),
        ),
        State::Failed { why } => why.clone(),
        _ => SharedString::default(),
    }
}

/// What is asked of the person, until all of them are here.
pub fn by_hand(files: &ByHand, cx: &App) -> SharedString {
    match (files.missing(), files.app) {
        (0, _) => Now::AllFound.say(cx),
        (_, TheApp::AtWork) => Now::InApp.say(cx),
        (1, _) => Word(
            "CurseForge에서 파일 하나만 더 받아 주세요",
            "Download one more file from CurseForge",
        )
        .say(cx),
        (files, _) => either(
            cx,
            || format!("CurseForge에서 파일 {files}개를 받아 주세요"),
            || format!("Download {files} files from CurseForge"),
        ),
    }
}

/// Why it is asked of the person at all.
pub fn not_by_moru(files: &ByHand) -> Word {
    match files.missing() {
        1 => Word(
            "모루가 대신 받을 수 없는 파일이에요",
            "moru can’t download this file for you",
        ),
        _ => Word(
            "모루가 대신 받을 수 없는 파일이에요",
            "moru can’t download these files for you",
        ),
    }
}

/// 「738KB」, 「7.1MB」, as the page of a file says it.
pub fn file_size(bytes: u64, cx: &App) -> SharedString {
    const MB: u64 = 1_000_000;
    let space = space(cx);
    match bytes {
        ..MB => format!("{}{space}KB", (bytes + 500) / 1000),
        _ => {
            let tenths = (bytes + MB / 20) / (MB / 10);
            let whole = grouped(tenths / 10);
            match tenths % 10 {
                0 => format!("{whole}{space}MB"),
                tenth => format!("{whole}.{tenth}{space}MB"),
            }
        }
    }
    .into()
}

/// Beside the name of one that isn't looked at.
pub fn in_short(download: &Download, cx: &App) -> SharedString {
    let queued = Now::Queued.say(cx);
    match (&download.state, download.far.megabytes) {
        (State::Waiting, Some((_, of))) => format!("{queued}, {}", whole(of, cx)).into(),
        (State::Waiting, None) => queued,
        _ => download.far.brief(cx),
    }
}

fn space(cx: &App) -> &'static str {
    if is_korean(cx) { "" } else { " " }
}

/// 「1,878MB」
pub fn whole(megabytes: u32, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => size(megabytes),
        false => format!("{} MB", grouped(megabytes.into())),
    }
    .into()
}

/// 「1,115 / 1,878MB」
pub fn megabytes((have, of): (u32, u32), cx: &App) -> SharedString {
    format!("{} / {}", grouped(have.into()), whole(of, cx)).into()
}

/// 「840MB」, 「2.5GB」, 「181GB」: how much room there is, which nobody counts in megabytes.
fn large(megabytes: u32, cx: &App) -> SharedString {
    match gigabytes(megabytes) {
        Some(gigabytes) => format!("{gigabytes}{}GB", space(cx)).into(),
        None => whole(megabytes, cx),
    }
}

fn gigabytes(megabytes: u32) -> Option<String> {
    let gigabytes = f64::from(megabytes) / 1024.;
    match megabytes {
        ..1024 => None,
        1024..10_240 => Some(format!("{gigabytes:.1}")),
        _ => Some(grouped(gigabytes as u64)),
    }
}

/// 「디스크 181GB 남음」
pub fn room(free: u32, cx: &App) -> SharedString {
    let free = large(free, cx);
    either(
        cx,
        || format!("디스크 {free} 남음"),
        || format!("Disk: {free} free"),
    )
}

pub fn step(step: &Step, cx: &App) -> SharedString {
    let word = match step {
        Step::Pack => Word("모드팩 파일", "Modpack file"),
        Step::Mods => common::MODS,
        Step::Game => Word("게임 파일", "Game files"),
        Step::Java(Some(java)) => {
            return either(cx, || format!("자바 {java}"), || format!("Java {java}"));
        }
        Step::Java(None) => Word("자바", "Java"),
        Step::Loader(_) => Word("로더", "Loader"),
        Step::BackUp => Word("월드 백업", "World backup"),
        Step::Ready => Word("준비", "Prepare"),
        Step::Translation => common::TRANSLATION,
        Step::Launch => LAUNCH,
    };
    word.say(cx)
}

/// 「213 / 458   405 / 1,164MB」: what is counted in a step, apart from each other without a sign between them.
pub fn numbers(passage: &Passage, cx: &App) -> SharedString {
    let name = match &passage.step {
        Step::Loader(name) => name.clone(),
        _ => None,
    };
    let is_now = passage.is == Is::UnderWay;
    // Before that its files have to be here, which say more.
    let built = passage.built.filter(|_| is_now && passage.has_files());
    let count = |(done, of): (u32, u32)| {
        let [done, of] = [done, of].map(|count| grouped(count.into()));
        SharedString::from(format!("{done} / {of}"))
    };
    let bytes = |(have, of): (u32, u32)| match is_now && have < of {
        true => megabytes((have, of), cx),
        false => whole(of, cx),
    };
    let parts = match (&passage.step, passage.is, built) {
        (Step::Translation, Is::Here | Is::Done, _) => [Some(PUT_IN.say(cx)), None],
        (Step::Translation, ..) => [Some(SHARED.say(cx)), None],
        (Step::Launch, ..) => [passage.count.map(|mods| loaded(mods, cx)), None],
        (_, _, Some((done, of))) => {
            let name = name.unwrap_or_default();
            let built = either(
                cx,
                || format!("{name} 준비 {done}/{of}"),
                || format!("{name} setup {done}/{of}"),
            );
            [Some(built), None]
        }
        (_, Is::Here, _) => [name.or_else(|| Some(HERE.say(cx))), None],
        // Of a loader nobody wants to know how many files it consists of.
        (_, Is::Ahead, _) => [name, passage.megabytes.map(bytes)],
        _ => [
            name.or_else(|| passage.count.map(count)),
            passage.megabytes.map(bytes),
        ],
    };
    let parts: Vec<SharedString> = parts.into_iter().flatten().collect();
    parts.join("   ").into()
}

/// 「모드 320개 중 213개를 읽었어요」
fn loaded((ready, mods): (u32, u32), cx: &App) -> SharedString {
    let [ready, mods] = [ready, mods].map(|count| grouped(count.into()));
    either(
        cx,
        || format!("모드 {mods}개 중 {ready}개를 읽었어요"),
        || format!("Loaded {ready} of {mods} mods"),
    )
}

/// 「112 / 281MB」, 「320 / 512KB」
pub fn so_far(bytes: u64, of_bytes: u64, cx: &App) -> SharedString {
    let (have, of, unit) = in_units(bytes, of_bytes);
    let space = space(cx);
    match have {
        Some(have) => format!("{have} / {of}{space}{unit}").into(),
        None => format!("{of}{space}{unit}").into(),
    }
}

/// How much of how much, both in the unit that fits the whole of it. Only the whole where the rest is known to be here, or
/// where nobody has said how much that is.
fn in_units(bytes: u64, of_bytes: u64) -> (Option<String>, String, &'static str) {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    let (unit, name) = match of_bytes.max(bytes) {
        MB.. => (MB, "MB"),
        _ => (KB, "KB"),
    };
    let [have, of] = [bytes, of_bytes].map(|bytes| grouped(bytes.div_ceil(unit)));
    match of_bytes {
        0 => (None, have, name),
        _ if bytes == of_bytes => (None, of, name),
        _ => (Some(have), of, name),
    }
}

/// 「그 밖에 58개」
pub fn more(count: usize, cx: &App) -> SharedString {
    let count = grouped(count as u64);
    either(
        cx,
        || format!("그 밖에 {count}개"),
        || format!("{count} more files"),
    )
}

/// 「최고 11.2MB/s」
pub fn most(speed: f32, cx: &App) -> SharedString {
    let speed = moru_frame::speed(speed, cx);
    either(cx, || format!("최고 {speed}"), || format!("Peak {speed}"))
}

fn went_wrong(why: Why, cx: &App) -> SharedString {
    match why {
        Why::Offline => Word("인터넷 연결이 끊겼어요", "The connection dropped").say(cx),
        Why::Busy(_) => ASKED_TO_WAIT.say(cx),
        Why::Wrong => Word("받은 파일이 깨져 있어요", "The file was corrupt").say(cx),
        Why::Refused(status) => either(
            cx,
            || format!("받는 곳에서 파일을 주지 않았어요 ({status})"),
            || format!("The source didn’t send the file ({status})."),
        ),
    }
}

/// 「받은 파일이 깨져서 2번 다시 받았어요」
pub fn came_again(again: &Again, cx: &App) -> SharedString {
    match (again.why, again.times) {
        (Why::Wrong, times) => either(
            cx,
            || format!("받은 파일이 깨져서 {times}번 다시 받았어요"),
            || format!("The file was corrupt. Retried {times} times."),
        ),
        (why, _) => went_wrong(why, cx),
    }
}

/// 「cdn.modrinth.com 요청으로 12초 뒤에 다시 받아요」
pub fn is_stuck(stuck: &Stuck, cx: &App) -> SharedString {
    let host = &stuck.host;
    match stuck.why {
        Why::Busy(seconds) if !host.is_empty() => either(
            cx,
            || format!("{host} 요청으로 {seconds}초 뒤에 다시 받아요"),
            || format!("{host} asked us to try again in {seconds} seconds."),
        ),
        why => went_wrong(why, cx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_said_in_gigabytes() {
        let said = [680, 1454, 2535, 185_344, 1_258_291].map(gigabytes);
        let said = said.map(Option::unwrap_or_default);
        assert_eq!(said, ["", "1.4", "2.5", "181", "1,228"]);
    }

    #[test]
    fn a_file_is_said_in_what_fits_it() {
        const MB: u64 = 1024 * 1024;
        let said = |bytes, of_bytes| {
            let (have, of, unit) = in_units(bytes, of_bytes);
            format!("{} / {of}{unit}", have.unwrap_or_default())
        };
        assert_eq!(said(112 * MB, 281 * MB), "112 / 281MB");
        assert_eq!(said(320 * 1024, 512 * 1024), "320 / 512KB");
        assert_eq!(said(281 * MB, 281 * MB), " / 281MB");
        assert_eq!(said(3 * MB, 0), " / 3MB");
    }
}
