//! What this screen wants to know, and what can be asked for on it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{
    Answer, Closing, Far, NoCurseForge,
    stage::{Art, Mark},
};

pub trait Source: 'static {
    /// Where the link with this address has led.
    fn opened(&self, link: &str) -> Arc<Opened>;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, link: &str, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Opened {
    /// Nobody knows more than the address yet.
    #[default]
    Looking,
    /// Nobody can be asked. It goes on by itself once there is a network.
    Offline,
    Nowhere(Nowhere),
    /// The pack is on this computer already, under this id.
    Here(SharedString),
    Found(Box<Found>),
}

/// Why there is nothing to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nowhere {
    /// moru.gg has no such translation, or not any more.
    Gone,
    /// The site has no such pack, or not any more.
    NoPack,
    /// The address says something only a later moru understands.
    Later,
    /// Somebody who was asked doesn't answer, in words for the person.
    NoAnswer(SharedString),
    /// The pack is on CurseForge, and there is nothing to be had from there.
    NoCurseForge(NoCurseForge),
}

impl Nowhere {
    /// Whether it helps to ask once more.
    pub fn may_answer(&self) -> bool {
        match self {
            Self::NoAnswer(_) => true,
            Self::NoCurseForge(why) => why.may_answer(),
            Self::Gone | Self::NoPack | Self::Later => false,
        }
    }
}

/// A pack, and the translation that was meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: SharedString,
    pub author: SharedString,
    pub site: SharedString,
    /// The one that is to be installed.
    pub version: SharedString,
    pub icon: Option<Mark>,
    pub cover: Option<Art>,
    /// What it is called among the packs that are here, once it is one of them.
    pub pack: Option<SharedString>,
    pub inside: Inside,
    /// The version the translation was made for and the newest one, where these are two.
    pub versions: Option<[SharedString; 2]>,
    pub translation: Option<Translation>,
    /// None where it doesn't run, or can't show this translation.
    pub mangchi: Option<Mangchi>,
    /// Whether the game starts as soon as everything is there.
    pub plays: bool,
    pub state: State,
    /// How far its game is with closing, once it was asked to.
    pub closing: Option<Closing>,
}

impl Found {
    /// Whether its game is still there a while after it was asked to close.
    pub fn stays(&self) -> bool {
        self.closing == Some(Closing::Stays)
    }
}

/// What comes with it, in megabytes; nothing of what is on the computer already.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inside {
    pub mods: Option<u32>,
    /// None as long as nobody knows, and where it isn't moru that gets it.
    pub pack_mb: Option<u32>,
    /// 「Minecraft 1.20.1 · Fabric 0.19.5」
    pub runs_on: SharedString,
    pub game_mb: Option<u32>,
    pub java: Option<u8>,
    pub java_mb: Option<u32>,
    /// All of that together, as far as it is known.
    pub whole_mb: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Translation {
    /// Who has shared it, where that is said.
    pub by: Option<SharedString>,
    pub is_by_hand: bool,
    /// The version it was made for, where another one is to be installed.
    pub made_for: Option<SharedString>,
    /// How many percent say that it works, and how many there are.
    pub works: Option<(u8, u32)>,
    /// What of it goes into the pack itself. Nothing where the mod shows it.
    pub files: Vec<File>,
    pub put: Put,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    ResourcePack,
    Overrides,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Put {
    #[default]
    NotYet,
    Done,
    /// The pack can be played, only without it.
    Failed,
}

/// The mod that shows translations in the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mangchi {
    pub answer: Answer,
    /// Whether nobody has decided about it yet. What was said once for all packs is only shown.
    pub asks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nothing happens before somebody wants it.
    Before,
    NoRoom {
        needed_mb: u32,
        free_mb: u32,
        /// How much moru itself keeps there and could do without.
        cache_mb: Option<u32>,
    },
    /// Others come first.
    Waiting,
    Getting(Far),
    Paused(Far),
    /// It goes on by itself once there is a network.
    NoNetwork(Far),
    /// A file wasn't what it should be, even the second time.
    BadFile {
        file: SharedString,
        far: Far,
    },
    /// Anything else, in words for the person.
    Failed {
        why: SharedString,
        far: Far,
    },
    /// It can be played.
    Here,
    Starting(Option<Far>),
    /// 「01:14」
    Running(SharedString),
    /// The pack is one that only the CurseForge app gets.
    App(App),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    /// It isn't on this computer. Once it is, that is seen by itself.
    Missing,
    Ready,
    /// It is at work on the pack: so many files are there.
    Getting {
        done: u32,
        of: u32,
    },
    /// It has the pack.
    HasIt,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Asks once more.
    Look,
    /// Gets a newer moru, or shows where there is one.
    GetMoru,
    /// One of [`Found::versions`].
    Choose(SharedString),
    PlayAfter(bool),
    Mangchi(Answer),
    Install,
    Pause,
    /// Goes on, also after something went wrong.
    Resume,
    Cancel,
    FreeUp,
    /// Puts the translation in once more.
    PutTranslation,
    /// Shows where the CurseForge app is to be had.
    GetApp,
    /// Has the app get the pack.
    OpenApp,
    /// Makes the pack the app has one of those here.
    Link,
    Play,
    /// Asks the game to close, or keeps it from starting.
    Stop,
    /// Ends the game with everything in it that isn't saved. Whoever wants that was asked before.
    ForceStop,
    OpenLog,
}
