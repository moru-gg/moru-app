//! How far something is that is being fetched or made ready, said with the same numbers wherever it is seen.

use gpui::{App, SharedString};
use moru_ui::grouped;
use serde::Deserialize;

use crate::words::{Word, is_korean};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Far {
    /// All of it together, and no hundred before its end.
    pub percent: u8,
    /// How much of all there is to get is here, in megabytes. None where nothing has to come.
    pub megabytes: Option<(u32, u32)>,
    /// Megabytes a second, while something comes.
    pub speed: Option<f32>,
    /// In seconds, until everything is here.
    pub left: Option<u32>,
    pub now: Option<Now>,
    /// Of a start: how many seconds it has taken so far, and how many the last one took.
    pub since: Option<(u32, Option<u32>)>,
}

/// By a name of its own, or serde would ask for all of [`Far`] to be borrowed for good.
type Name = &'static str;

/// What it is at, and how much of that is done where it can be counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Now {
    /// The modpack's own file comes, and is read through after that.
    Pack,
    Opening,
    Mods(u32, u32),
    Game(u32, u32),
    Java,
    Loader,
    /// The loader is put together, in so many steps.
    Building(u32, u32),
    /// Worlds are copied before anything can happen to them.
    BackUp,
    /// Files go into the pack's folder.
    Placing(u32, u32),
    /// Its turn has not come.
    Queued,
    Paused,
    /// So many files the person has to get himself, as nobody gives them to moru.
    ByHand(u32),
    /// The CurseForge app gets those.
    InApp,
    /// All of them are here now.
    AllFound,
    NoRoom,
    /// Something else is in its way.
    Failed,
    Done,
    /// It goes on once its game is closed.
    ForGame,
    /// Nothing comes, and it goes on by itself once something does.
    ForNetwork,
    /// The site wants to be left alone for so many seconds.
    ForSite(u32),
    /// The site of this name has been asked, and thinks for long before it sends anything.
    #[serde(skip)]
    ForServer(Name),
    /// The game begins, and has not said anything yet.
    Launching,
    /// Its mods get ready: how many are, where their loader says so, and how many there are.
    Loading(Option<u32>, u32),
    /// Pictures, sounds and words are read, and the pictures put together.
    Reading,
    Painting,
}

impl Now {
    /// Whether it stands still at the moment.
    pub fn is_waiting(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::Paused
                | Self::ByHand(_)
                | Self::InApp
                | Self::AllFound
                | Self::NoRoom
                | Self::Failed
                | Self::Done
                | Self::ForGame
                | Self::ForNetwork
                | Self::ForSite(_)
                | Self::ForServer(_)
        )
    }

    /// 「모드 95 / 458」
    pub fn say(self, cx: &App) -> SharedString {
        let counted = |word: Word, done: u32, of: u32| {
            let [done, all] = [done, of].map(|count| grouped(count.into()));
            match of {
                0 => word.say(cx),
                _ => format!("{} {done} / {all}", word.say(cx)).into(),
            }
        };
        match self {
            Self::Pack => PACK.say(cx),
            Self::Opening => OPENING.say(cx),
            Self::Mods(done, of) => counted(crate::words::MODS, done, of),
            Self::Game(done, of) => counted(GAME, done, of),
            Self::Java => JAVA.say(cx),
            Self::Loader => LOADER.say(cx),
            Self::Building(done, of) => counted(BUILDING, done, of),
            Self::BackUp => BACK_UP.say(cx),
            Self::Placing(done, of) => counted(PLACING, done, of),
            Self::Queued => QUEUED.say(cx),
            Self::Paused => PAUSED.say(cx),
            Self::ByHand(files) => match is_korean(cx) {
                true => format!("직접 받을 파일 {files}개"),
                false => format!("Files to download: {files}"),
            }
            .into(),
            Self::InApp => IN_APP.say(cx),
            Self::AllFound => ALL_FOUND.say(cx),
            Self::NoRoom => NO_ROOM.say(cx),
            Self::Failed => FAILED.say(cx),
            Self::Done => DONE.say(cx),
            Self::ForGame => FOR_GAME.say(cx),
            Self::ForNetwork => FOR_NETWORK.say(cx),
            Self::Launching | Self::Loading(None, 0) => LAUNCHING.say(cx),
            Self::Loading(ready, mods) => {
                let mods = grouped(mods.into());
                let ready = ready.map(|ready| grouped(ready.into()));
                match (ready, is_korean(cx)) {
                    (Some(ready), true) => format!("모드 {ready} / {mods} 읽는 중"),
                    (Some(ready), false) => format!("Loading mods {ready} / {mods}"),
                    (None, true) => format!("모드 {mods}개 읽는 중"),
                    (None, false) => format!("Loading {mods} mods"),
                }
                .into()
            }
            Self::Reading => READING.say(cx),
            Self::Painting => PAINTING.say(cx),
            Self::ForServer(name) => match is_korean(cx) {
                true => format!("{name} 서버를 기다리고 있어요"),
                false => format!("Waiting for the {name} server"),
            }
            .into(),
            Self::ForSite(seconds) => match is_korean(cx) {
                true => format!("사이트가 쉬어 달라고 했어요. {seconds}초 뒤에 이어서 받아요."),
                false => format!("The site asked for a break. Continues in {seconds}s."),
            }
            .into(),
        }
    }
}

const PACK: Word = Word("모드팩 파일", "Modpack file");
const OPENING: Word = Word("모드팩 여는 중", "Opening the modpack");
const GAME: Word = Word("게임 파일", "Game files");
const JAVA: Word = Word("자바", "Java");
const LOADER: Word = Word("로더", "Loader");
const BUILDING: Word = Word("로더 조립", "Building the loader");
const BACK_UP: Word = Word("월드 백업 중", "Backing up worlds");
const PLACING: Word = Word("준비", "Getting ready");
const LAUNCHING: Word = Word("게임 켜는 중", "Starting the game");
const READING: Word = Word("그림과 소리 읽는 중", "Loading pictures and sounds");
const PAINTING: Word = Word("그림 붙이는 중", "Putting pictures together");
const LAST_TIME: Word = Word("지난번", "last time");
const FOR_GAME: Word = Word(
    "게임을 닫으면 이어서 해요",
    "Continues when the game is closed",
);
const FOR_NETWORK: Word = Word("인터넷을 기다리고 있어요", "Waiting for a connection");
const QUEUED: Word = Word("다음 차례", "Queued");
const PAUSED: Word = Word("받기 멈춤", "Download paused");
const IN_APP: Word = Word(
    "CurseForge 앱에서 받고 있어요",
    "Downloading in the CurseForge app",
);
const ALL_FOUND: Word = Word(
    "파일을 다 찾아서 이어서 받아요",
    "All files found. Resuming download.",
);
const NO_ROOM: Word = Word("저장 공간이 모자라요", "Not enough disk space");
const FAILED: Word = Word("받지 못했어요", "Couldn’t finish downloading");
const DONE: Word = Word("모드팩을 다 받았어요", "Your modpack is ready");

impl Far {
    /// 「88 / 1,878MB · 9.1MB/s · 3분 10초 남음 · 모드 95 / 458」, as much of it as there is to say. Of a game that loads:
    /// 「0:41 · 지난번 1:12 · 모드 213 / 398 읽는 중」.
    pub fn line(&self, cx: &App) -> SharedString {
        let now = self.now.map(|now| now.say(cx));
        self.said(
            cx,
            [self.speed.map(|now| speed(now, cx)), self.left(cx), now],
        )
    }

    /// 「0:41 · 지난번 1:12」, of a game that loads.
    pub fn since(&self, cx: &App) -> Option<SharedString> {
        let (since, last) = self.since.filter(|_| self.left.is_none())?;
        let since = clock(since);
        Some(match last {
            Some(last) => format!("{since} · {} {}", LAST_TIME.say(cx), clock(last)).into(),
            None => since.into(),
        })
    }

    /// The one line there is room for on a card: 「받는 중 59%, 1분 22초 남음」, 「켜는 중, 0:41 지남」, 「직접 받을 파일 2개」.
    pub fn brief(&self, cx: &App) -> SharedString {
        let korean = is_korean(cx);
        if let Some((since, _)) = self.since {
            let since = clock(since);
            return match korean {
                true => format!("켜는 중, {since} 지남"),
                false => format!("Starting, {since} elapsed"),
            }
            .into();
        }
        let percent = self.percent;
        match self.now {
            Some(Now::Paused) if korean => format!("받기 멈춤 {percent}%").into(),
            Some(Now::Paused) => format!("Download paused at {percent}%").into(),
            Some(now) if now.is_waiting() => now.say(cx),
            _ => {
                let far = match korean {
                    true => format!("받는 중 {percent}%"),
                    false => format!("Downloading {percent}%"),
                };
                match self.left(cx) {
                    Some(left) => format!("{far}, {left}").into(),
                    None => far.into(),
                }
            }
        }
    }

    /// 「88 / 1,878MB」
    pub fn amount(&self) -> Option<String> {
        let (have, of) = self.megabytes?;
        Some(format!("{} / {}", grouped(have.into()), size(of)))
    }

    /// 「1분 22초 남음」
    pub fn left(&self, cx: &App) -> Option<SharedString> {
        let left = lasting(self.left?.max(1), cx);
        Some(match is_korean(cx) {
            true => format!("{left} 남음").into(),
            false => format!("{left} left").into(),
        })
    }

    fn said(&self, cx: &App, rest: [Option<SharedString>; 3]) -> SharedString {
        let since = self.since(cx).map(|since| since.to_string());
        let mut said = since.or_else(|| self.amount()).unwrap_or_default();
        for part in rest.into_iter().flatten() {
            if !said.is_empty() {
                said.push_str(" · ");
            }
            said.push_str(&part);
        }
        said.into()
    }
}

/// 「1,878MB」. All that comes is said in megabytes, so that one number looks the same everywhere.
pub fn size(megabytes: u32) -> String {
    format!("{}MB", grouped(megabytes.into()))
}

/// 「9.1MB/s」, 「840KB/s」
pub fn speed(megabytes: f32, cx: &App) -> SharedString {
    a_second(megabytes, is_korean(cx)).into()
}

fn a_second(megabytes: f32, korean: bool) -> String {
    let space = if korean { "" } else { " " };
    match megabytes {
        ..=0. => format!("0{space}MB/s"),
        ..0.95 => format!("{:.0}{space}KB/s", megabytes * 1024.),
        99.95.. => format!("{megabytes:.0}{space}MB/s"),
        _ => format!("{megabytes:.1}{space}MB/s"),
    }
}

/// 「0:48」, 「1:02:33」
pub fn clock(seconds: u32) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes / 60 {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

/// 「28초」, 「1분 22초」, 「2시간 5분」
pub fn lasting(seconds: u32, cx: &App) -> SharedString {
    in_words(seconds, is_korean(cx)).into()
}

fn in_words(seconds: u32, korean: bool) -> String {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    let [hour, minute, second] = match korean {
        true => ["시간", "분", "초"],
        false => [" hr", " min", " sec"],
    };
    // After an hour nobody counts seconds.
    let parts = match hours {
        0 => [(minutes, minute), (seconds % 60, second)],
        _ => [(hours, hour), (minutes, minute)],
    };
    match parts {
        [(0, _), (count, unit)] | [(count, unit), (0, _)] => format!("{count}{unit}"),
        [(first, large), (then, small)] => format!("{first}{large} {then}{small}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_speeds_are_said_shortly() {
        let times = [0, 28, 82, 240, 3600, 7520].map(|seconds| in_words(seconds, true));
        assert_eq!(
            times,
            ["0초", "28초", "1분 22초", "4분", "1시간", "2시간 5분"]
        );
        assert_eq!(in_words(82, false), "1 min 22 sec");
        let speeds = [0., 0.52, 0.96, 9.14, 99.9, 112.4].map(|speed| a_second(speed, true));
        assert_eq!(
            speeds,
            [
                "0MB/s", "532KB/s", "1.0MB/s", "9.1MB/s", "99.9MB/s", "112MB/s"
            ]
        );
        assert_eq!(a_second(9.14, false), "9.1 MB/s");
        assert_eq!([88, 1878].map(size), ["88MB", "1,878MB"]);
        assert_eq!(
            [0, 48, 221, 3753].map(clock),
            ["0:00", "0:48", "3:41", "1:02:33"]
        );
    }
}
