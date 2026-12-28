//! When the game of a pack shows what 망치 has for it.

use gpui::{App, SharedString};
use serde::Deserialize;

use crate::words::{Word, is_korean, toward};

/// The mod asks once which language is wanted, when the game starts, and after that follows what is chosen in the game. So it can
/// have a translation that nobody sees yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Seen {
    /// The game that runs is in the language of the translation.
    AtOnce,
    /// The game is closed, and starts in it.
    #[default]
    WhenPlayed,
    /// The game runs in another one, and starts in it the next time.
    AfterRestart,
    /// The game stays in another one, which somebody has chosen for it.
    OnceChosen,
    /// The game is still starting, and nobody knows.
    Unknown,
}

impl Seen {
    /// `to` is the language of the translation: 「한국어」.
    pub fn say(self, to: &str, cx: &App) -> SharedString {
        let word = match self {
            Self::AtOnce => Word(
                "게임에서 바로 바뀌었어요",
                "Updated in the game without restarting",
            ),
            Self::WhenPlayed => Word("게임을 켜면 바로 보여요", "Ready the next time you play"),
            Self::Unknown => Word("번역을 저장했어요", "Translation saved"),
            Self::AfterRestart => {
                return match is_korean(cx) {
                    true => format!("게임을 다시 켜면 {to}{} 보여요", toward(to)),
                    false => format!("Restart the game to see it in {to}"),
                }
                .into();
            }
            Self::OnceChosen => {
                return match is_korean(cx) {
                    true => format!("게임 언어를 {to}{} 바꾸면 바로 보여요", toward(to)),
                    false => format!("Switch the game to {to} to see the translation"),
                }
                .into();
            }
        };
        word.say(cx)
    }

    /// Whether somebody has to do something with the game first.
    pub fn is_away(self) -> bool {
        matches!(self, Self::AfterRestart | Self::OnceChosen)
    }
}
