//! How many lines of a pack can be read in the person's language: of each kind, and of each mod that still has some that can't.

use std::{collections::BTreeSet, sync::Arc};

use gpui::SharedString;
use moru_frame::{Both, Seen};
use serde::Deserialize;

pub trait Source: 'static {
    /// None as long as nobody has counted.
    fn rate(&self, pack: &str) -> Option<Arc<Rate>>;
    /// What this one says, each line beside its translation.
    fn lines(&self, pack: &str, of: &Of) -> Lines;
    /// What happens to the lines of a pack.
    fn now(&self, pack: &str) -> Now;
    /// Whether somebody knows by now what is written in its pictures.
    fn pictures(&self, pack: &str) -> Pictures;
    /// What translating these would take, after [`Act::Price`] has asked for it.
    fn price(&self, pack: &str, of: &BTreeSet<Of>) -> Price;
    fn act(&mut self, pack: &str, act: Act) -> Option<SharedString>;
}

/// What a line is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Items, blocks, creatures and whatever else there is.
    Things,
    Menus,
    Books,
    Quests,
    Scripts,
    /// Written in the code of a mod, where only 망치 can change what it says.
    Code,
}

/// What it stands for in the game, as far as that can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Item,
    Block,
    Creature,
    Effect,
    Advancement,
    /// What something says of itself.
    About,
    Menu,
    Book,
    Quest,
    Script,
    Code,
    Other,
}

/// So many lines, and how many of them can be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Count {
    pub done: u32,
    pub all: u32,
}

impl Count {
    pub fn left(self) -> u32 {
        self.all.saturating_sub(self.done)
    }

    pub fn share(self) -> f32 {
        self.done as f32 / self.all.max(1) as f32
    }
}

/// Whose lines they are, by its file in the game's folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    Mod(SharedString),
    /// A resource pack or data pack.
    Pack(SharedString),
}

impl Of {
    pub fn file(&self) -> &SharedString {
        match self {
            Self::Mod(file) | Self::Pack(file) => file,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Part {
    pub of: Of,
    pub name: SharedString,
    pub count: Count,
    /// One of its lines that can't be read yet.
    #[serde(default)]
    pub example: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Kind {
    pub purpose: Purpose,
    pub count: Count,
    /// One of its lines that can't be read yet.
    #[serde(default)]
    pub example: Option<SharedString>,
}

/// What a pack is translated from and into.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Languages {
    pub from: Both,
    pub to: Both,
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
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Rate {
    #[serde(default)]
    pub languages: Languages,
    /// Only the kinds there are, in the order they are shown in.
    pub kinds: Vec<Kind>,
    /// Lines that are translated and can only be read with 망치, which isn't in the pack. No kind counts them.
    #[serde(default)]
    pub needs_mangchi: u32,
    /// Pictures that may have words in them.
    #[serde(default)]
    pub pictures: u32,
    /// Those with lines that can't be read yet, the most of them first.
    pub parts: Vec<Part>,
}

/// What happens to the lines of a pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Now {
    #[default]
    Nothing,
    /// Nothing either, but a part that is translated by itself would take the place of the translation that is there.
    Whole,
    /// They are counted again, or a translation goes in or comes out.
    Changing,
    Translating(UnderWay),
}

/// A translation that is being made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnderWay {
    /// 망치 shows what is translated. None where it goes into the game's files at the end.
    pub by_mod: Option<Seen>,
    /// Something of it has come into the game, and the numbers of before are still here.
    pub recounts: bool,
}

/// What became of the pictures that may have words in them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pictures {
    #[default]
    Unread,
    /// The translation under way is at them.
    Reading,
    /// It has read so many.
    ReadNow(u32),
    /// The last translation has.
    Read,
}

/// What translating something takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Price {
    /// It is being worked out.
    #[default]
    Counting,
    /// Nobody can say it beforehand.
    Unknown,
    /// As people say it. `to`: who gets it, where it is money.
    Known {
        cost: Both,
        to: Option<SharedString>,
    },
}

/// How a line stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    /// It can be read in the person's language.
    There,
    /// Somebody has it, and it isn't in the pack yet: moru.gg, or the mod in a file that the game can't read.
    Offered,
    Open,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Line {
    pub what: What,
    pub source: SharedString,
    /// None as long as nobody has one, and where only the whole page is known.
    #[serde(default)]
    pub translation: Option<SharedString>,
    pub stands: Stands,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Lines {
    #[default]
    Looking,
    Here(Arc<[Line]>),
    /// They couldn't be read.
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Reads the lines of this one.
    Open(Of),
    /// Works out what translating these would take. None of them: nobody wants to know any more.
    Price(BTreeSet<Of>),
    /// Only these are to be translated. The screen goes there after it.
    Translate(BTreeSet<Of>),
    /// The same with one kind of the whole pack.
    TranslateKind(Purpose),
    /// Has 망치 put into the pack.
    PutMangchi,
}
