//! What is said while nothing is to be had from CurseForge, which answers only who has a key.

use gpui::{App, SharedString};

use crate::Word;

/// Of a ZIP that only has the numbers of its mods.
pub const ZIP: Word = Word(
    "CurseForge ZIP은 바로 열 수 없어요. CurseForge 앱에서 받은 모드팩 폴더를 골라 주세요.",
    "Can’t open CurseForge ZIPs directly. Choose the modpack folder from the CurseForge app.",
);

/// Why it says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoCurseForge {
    /// It doesn't take moru's key, or there is none.
    Closed,
    /// It was asked too often.
    Busy,
    Silent,
    /// It doesn't have all files of a pack any more.
    Gone,
    /// Nobody can be asked.
    Offline,
}

impl NoCurseForge {
    pub const fn word(self) -> Word {
        match self {
            Self::Closed => Word(
                "지금은 모루에서 CurseForge를 쓸 수 없어요",
                "CurseForge isn’t available in moru right now",
            ),
            Self::Busy => Word(
                "CurseForge가 붐벼요. 잠시 뒤 다시 해 보세요.",
                "CurseForge is busy. Try again in a moment.",
            ),
            Self::Silent => Word("CurseForge가 답하지 않아요", "CurseForge isn’t answering"),
            Self::Gone => Word(
                "CurseForge에서 지워진 파일이 있어 설치할 수 없어요",
                "This modpack can’t be installed: CurseForge has removed some of its files",
            ),
            Self::Offline => Word("인터넷에 연결되지 않았어요", "You’re offline"),
        }
    }

    pub fn say(self, cx: &App) -> SharedString {
        self.word().say(cx)
    }

    /// Whether it helps to ask once more.
    pub fn may_answer(self) -> bool {
        !matches!(self, Self::Closed | Self::Gone)
    }
}
