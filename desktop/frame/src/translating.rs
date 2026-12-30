//! A pack's translation that isn't through yet, in the same words wherever the pack stands.

use gpui::{App, SharedString};
use serde::Deserialize;

use crate::words::{Word, is_korean, subject};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Translating {
    /// Of all of it. None as long as nobody knows.
    pub percent: Option<u8>,
    pub now: Going,
    /// So many minutes until it is through, or until it goes on by itself. None as long as nobody knows.
    pub left: Option<u32>,
    /// Whose AI does it: 「Google」, 「ChatGPT」.
    pub ai: SharedString,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Going {
    #[default]
    Running,
    /// It goes on by itself.
    Waiting(Wait),
    Paused,
    /// Somebody has to do something first.
    Needs(Need),
    /// Through, and on its way into the game.
    Placing,
}

/// What it waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    /// Another one is being translated.
    Turn,
    /// The AI does no more for now.
    Limit,
    Network,
    /// The AI doesn't answer, and others do.
    Silent,
    /// Something went wrong, and it is tried again.
    Retry,
    /// All of it is translated, and the game it goes into still runs.
    Game,
}

/// What somebody has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    SignIn,
    /// The account with the AI has nothing left in it.
    Credit,
    /// It would cost more than somebody has said yes to.
    Budget,
    /// The model isn't offered any more.
    Model,
    /// The pack is another version now.
    Version,
    /// There is no room on the disk.
    Disk,
    /// The pack isn't where it was.
    Folder,
    /// It doesn't get on, however often it is tried.
    Trouble,
}

fn either(cx: &App, korean: String, english: String) -> SharedString {
    if is_korean(cx) { korean } else { english }.into()
}

/// 「2시간 10분」
fn duration(minutes: u32, cx: &App) -> SharedString {
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, _) => either(cx, format!("{rest}분"), format!("{rest} min")),
        (_, 0) => either(cx, format!("{hours}시간"), format!("{hours} hr")),
        _ => either(
            cx,
            format!("{hours}시간 {rest}분"),
            format!("{hours} hr {rest} min"),
        ),
    }
}

impl Translating {
    /// How it stands, in a sentence: 「번역이 끝나기까지 18분쯤 남았어요」.
    pub fn say(&self, cx: &App) -> SharedString {
        let words = match (self.now, self.left) {
            (Going::Running, Some(minutes)) => {
                let time = duration(minutes, cx);
                return either(
                    cx,
                    format!("번역이 끝나기까지 {time}쯤 남았어요"),
                    format!("About {time} left to finish translating"),
                );
            }
            (Going::Running, None) => Word("번역하고 있어요", "Translating"),
            (Going::Waiting(Wait::Limit), Some(minutes)) => {
                let time = duration(minutes, cx);
                return either(
                    cx,
                    format!("AI 사용 한도가 풀리는 {time} 뒤에 이어서 번역해요"),
                    format!("Translation resumes in {time} when your AI allowance resets"),
                );
            }
            (Going::Waiting(Wait::Turn), _) => Word(
                "먼저 시작한 모드팩의 번역이 끝나면 바로 시작해요",
                "This translation starts as soon as the previous one finishes",
            ),
            (Going::Waiting(Wait::Network), _) => Word(
                "인터넷에 다시 연결되면 이어서 번역해요",
                "Translation resumes as soon as you’re back online",
            ),
            (Going::Waiting(Wait::Silent), Some(minutes)) => {
                let (ai, time) = (&self.ai, duration(minutes, cx));
                return either(
                    cx,
                    format!("{ai}{} 답하지 않아 {time} 뒤에 다시 확인해요", subject(ai)),
                    format!("{ai} isn’t responding. Checking again in {time}."),
                );
            }
            (Going::Waiting(Wait::Limit | Wait::Silent | Wait::Retry), _) => {
                Word("잠시 뒤에 다시 해요", "Trying again shortly")
            }
            (Going::Waiting(Wait::Game), _) => Word(
                "게임을 끄면 번역을 게임에 넣어요",
                "moru will add the translation when you quit the game",
            ),
            (Going::Paused, _) => Word("번역을 잠시 멈췄어요", "Translation paused"),
            (Going::Needs(what), _) => return self.asks(what, cx),
            (Going::Placing, _) => Word(
                "번역을 게임에 넣고 있어요",
                "Adding the translation to your game",
            ),
        };
        words.say(cx)
    }

    /// What somebody has to do so that it goes on.
    fn asks(&self, what: Need, cx: &App) -> SharedString {
        let ai = &self.ai;
        let words = match what {
            Need::SignIn => {
                return either(
                    cx,
                    format!("{ai} 계정에 다시 로그인하면 이어서 번역해요"),
                    format!("Sign back in to your {ai} account to resume translation"),
                );
            }
            Need::Credit => {
                return either(
                    cx,
                    format!("{ai} 계정에 충전하거나 다른 AI로 이어서 번역해 주세요"),
                    format!("Top up your {ai} account or resume with another AI"),
                );
            }
            Need::Budget => Word(
                "번역을 시작할 때 안내한 요금 한도예요",
                "That’s the spending limit shown before you started",
            ),
            Need::Model => Word(
                "다른 AI를 고르면 이어서 번역해요",
                "Choose another AI to resume translation",
            ),
            Need::Version => Word(
                "새 버전과 바뀐 줄을 확인하고 이어서 번역해 주세요",
                "Check the new version for changed lines before resuming",
            ),
            Need::Disk => Word("저장 공간이 모자라요", "Your disk is full"),
            Need::Folder => Word(
                "끝낸 줄은 저장했어요. 옮긴 폴더를 고르면 이어서 번역해요.",
                "Completed lines are saved. Select the new folder to resume.",
            ),
            Need::Trouble => Word(
                "끝낸 줄은 저장했어요. 다음 줄부터 다시 시작할 수 있어요.",
                "Completed lines are saved. You can resume at the next line.",
            ),
        };
        words.say(cx)
    }
}
