//! The translations of a pack, and how much of it they are.

use gpui::SharedString;
use moru_frame::Both;
use serde::Deserialize;

/// How a translation came about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Hand,
    Ai,
    /// By an AI, and gone over by a person.
    AiChecked,
}

/// A language, by the game's name for it and as people call it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Language {
    pub id: SharedString,
    pub name: Both,
}

/// What a pack is translated from and into.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Languages {
    pub from: Both,
    pub to: Both,
    /// What else it could be translated into.
    pub others: Vec<Language>,
}

impl Default for Languages {
    fn default() -> Self {
        let both = |ko: &'static str, en: &'static str| Both {
            ko: ko.into(),
            en: en.into(),
        };
        Self {
            from: both("영어", "English"),
            to: both("한국어", "Korean"),
            others: Vec::new(),
        }
    }
}

/// A translation's files, which go into the pack itself. Nothing else is needed for them.
#[derive(Clone, Debug, PartialEq)]
pub enum Gift {
    /// One press puts it in.
    Offered(Given),
    /// It goes in, or comes out again. Which one is known as long as its note is there.
    Working { goes_in: bool, given: Option<Given> },
    In {
        given: Given,
        /// It has only just gone in.
        is_new: bool,
        /// How many lines more can be read, and how much of the pack that is in percent, before and now. None until somebody has
        /// counted.
        lines: Option<u32>,
        before: Option<u8>,
        after: Option<u8>,
    },
    /// It couldn't be put in. `why`: where one can do something about it.
    Failed { given: Given, why: Option<Obstacle> },
}

/// What kept one out of its pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// The game was open.
    Game,
    /// moru.gg didn't answer.
    Network,
    /// There was no room left.
    Disk,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    /// Who has shared it, where that is known.
    pub by: Option<SharedString>,
    /// The version of the pack it was made for.
    pub version: SharedString,
    /// Whether that is the one that is here.
    pub fits: bool,
    pub lines: Option<u32>,
    /// How many percent say that it works.
    pub works: Option<u8>,
    /// moru's own mod shows it, so that it is there and gone again at once, also while the game runs.
    pub by_mod: bool,
}

/// A translation of the pack that somebody shared. Only its version is always known.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Translation {
    pub id: SharedString,
    pub by: Option<SharedString>,
    pub way: Option<Way>,
    /// The AI it was made with.
    pub model: Option<SharedString>,
    /// The version of the pack it was made for.
    pub version: SharedString,
    /// What its maker says about it.
    pub note: Option<SharedString>,
    pub rating: Option<f32>,
    pub reviews: Option<u32>,
    /// How many of those who tried it say that it works, in percent.
    pub works: Option<u8>,
    pub downloads: Option<u64>,
    pub date: Option<SharedString>,
    /// How much of the pack it covers, in percent.
    pub translated: Option<u8>,
    /// How many lines there are in it.
    #[serde(default)]
    pub lines: Option<u32>,
}

/// The lines of a pack: how many of them can be read in the person's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Counted {
    pub done: u32,
    pub all: u32,
}

impl Counted {
    pub fn left(self) -> u32 {
        self.all.saturating_sub(self.done)
    }

    /// All of it only once nothing is left, and something as soon as there is anything.
    pub fn percent(self) -> u8 {
        let done = self.done.min(self.all);
        match u64::from(done) * 100 / u64::from(self.all.max(1)) {
            _ if self.left() == 0 => 100,
            0 if done > 0 => 1,
            percent => percent as u8,
        }
    }
}

/// An AI that could go on with the translation at once, for nothing more than somebody pays it anyway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherAi {
    pub id: SharedString,
    pub name: SharedString,
}

/// How much of a pack is translated, counted line by line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Numbers {
    pub quest_lines: u32,
    pub lines_left: u32,
    pub mods_translated: u32,
    pub mods_translatable: u32,
}

/// What translating the rest would take, and with whose AI.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Estimate {
    pub cost: Both,
    pub time: Both,
    pub by: SharedString,
}

/// How far the look over the game's screens is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Checking {
    pub done: u32,
    pub total: u32,
    pub fixed: u32,
    pub doubtful: u32,
}
