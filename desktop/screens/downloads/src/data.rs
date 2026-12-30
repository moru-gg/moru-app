//! What this screen wants to know, and what can be asked for on it.

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;
use moru_frame::{Closing, Far, Offer};
use serde::Deserialize;

pub trait Source: 'static {
    /// Everything on its way, in the order it was asked for, and what is through since moru was opened.
    fn downloads(&self) -> Arc<[Download]>;
    /// Whether one of them shows its steps and files, or only how far it is.
    fn is_detailed(&self) -> bool;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Download {
    pub id: SharedString,
    pub name: SharedString,
    /// Which version of the pack, where it is one.
    #[serde(default)]
    pub version: SharedString,
    #[serde(default)]
    pub icon: Option<SharedString>,
    #[serde(default)]
    pub what: What,
    pub state: State,
    pub far: Far,
    /// How long it has been worked on.
    #[serde(default)]
    pub seconds: u32,
    /// Those it goes through, some of them side by side.
    #[serde(default)]
    pub steps: Arc<[Passage]>,
    /// Megabytes in each of the last seconds, the latest at the end; as many as have been counted, up to a minute.
    #[serde(default)]
    pub speeds: Arc<[f32]>,
    #[serde(default)]
    pub files: Files,
    /// How much room there still is on the disk it goes to, in megabytes.
    #[serde(default)]
    pub free_mb: Option<u32>,
    /// It is a pack that is being started, and these are the last lines of its log.
    #[serde(default)]
    pub says: Option<Vec<SharedString>>,
    /// How far such a one is with closing, once the person has given it up.
    #[serde(skip)]
    pub closing: Option<Closing>,
    /// It is here, and nobody has said yet whether Mangchi goes into it.
    #[serde(default)]
    pub mangchi: Option<Offer>,
}

impl Download {
    /// Whether it is a pack that is being started, which has nothing to do with the turns of the others.
    pub fn is_start(&self) -> bool {
        self.says.is_some()
    }

    /// Whether its game is still there a while after it was given up.
    pub fn stays(&self) -> bool {
        self.closing == Some(Closing::Stays)
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    /// Whether there is more to say of it than how far it is.
    pub fn has_details(&self) -> bool {
        matches!(
            self.state,
            State::Active | State::Paused | State::Offline { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    #[default]
    Pack,
    /// A Java for all packs.
    Java,
    /// What a version of the game has beside what it starts with: its music and records, and the other languages.
    Music,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Active,
    /// Its turn has not come.
    Waiting,
    Paused,
    /// Nothing has come for so many seconds. It goes on by itself once there is a network.
    Offline {
        seconds: u32,
    },
    /// The person gets some of its files, as nobody gives them to moru.
    ByHand(ByHand),
    /// All of it is here.
    Done,
    /// A file wasn't what it should be, even the second time.
    BadFile {
        file: SharedString,
    },
    NoRoom {
        needed_mb: u32,
        free_mb: u32,
        disk: SharedString,
        /// How much moru itself keeps there and could do without, where that was counted.
        cache_mb: Option<u32>,
    },
    /// Anything else, in words for the person.
    Failed {
        why: SharedString,
    },
}

/// What the person gets himself, in the order it is asked for.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ByHand {
    pub files: Vec<Wanted>,
    pub app: App,
}

impl ByHand {
    pub fn missing(&self) -> usize {
        self.files.iter().filter(|file| !file.is_here).count()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Wanted {
    pub name: SharedString,
    pub bytes: u64,
    #[serde(default)]
    pub is_here: bool,
}

/// How it stands with the CurseForge app, which may get such files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    /// It isn't here, or can't be asked for this pack.
    #[default]
    Missing,
    Ready,
    /// It was asked, and gets them.
    AtWork,
}

/// One thing it goes through until it can be played.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Passage {
    pub step: Step,
    pub is: Is,
    /// Files, or of a modpack its mods.
    #[serde(default)]
    pub count: Option<(u32, u32)>,
    #[serde(default)]
    pub megabytes: Option<(u32, u32)>,
    /// A loader that has to be put together, in so many steps.
    #[serde(default)]
    pub built: Option<(u32, u32)>,
    /// How long it took, or has taken so far. None for what was done another day.
    #[serde(default)]
    pub seconds: Option<u32>,
}

impl Passage {
    /// Whether all its files are here.
    pub fn has_files(&self) -> bool {
        self.megabytes.is_none_or(|(have, of)| have == of)
    }

    /// How much of it is done, from 0 to 1.
    pub fn done(&self) -> f32 {
        let part = |(done, of): (u32, u32)| done as f32 / of.max(1) as f32;
        let built = self.built.filter(|(done, _)| *done > 0);
        let counted = built.or(self.megabytes).or(self.count);
        counted.map_or(0., part)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Is {
    /// It was here before.
    Here,
    Ahead,
    UnderWay,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The modpack's own file.
    Pack,
    Mods,
    Game,
    /// Which one, once that is known.
    Java(Option<u32>),
    /// 「Fabric 0.19.5」
    Loader(Option<SharedString>),
    /// The worlds are copied before anything can happen to them.
    BackUp,
    Ready,
    /// A translation that somebody has shared goes into it.
    Translation,
    /// The game itself, until everything in it is loaded.
    Launch,
}

/// The files it consists of, as far as they are worth a look.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Files {
    /// Those that come now, the largest first.
    pub now: Vec<File>,
    /// How many are through, and the last few of them, the very last first.
    pub done: u32,
    pub arrived: Vec<File>,
    /// Those that had to be asked for once more.
    pub again: Vec<Again>,
    pub stuck: Vec<Stuck>,
    /// Where they come from.
    pub hosts: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct File {
    pub name: SharedString,
    pub bytes: u64,
    /// 0 where nobody has said how large it is.
    pub of_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Again {
    pub name: SharedString,
    pub why: Why,
    pub times: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stuck {
    pub name: SharedString,
    pub host: SharedString,
    pub why: Why,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Nobody answered, or the connection broke.
    Offline,
    /// The site wants to be left alone for so many seconds.
    Busy(u32),
    /// It was another file than the promised one.
    Wrong,
    /// What the site said instead.
    Refused(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Pause(SharedString),
    PauseAll,
    Resume(SharedString),
    ResumeAll,
    /// Before all others.
    First(SharedString),
    /// Once more, only what went wrong.
    Retry(SharedString),
    /// Doesn't want it any more; one that is through leaves the list.
    Cancel(SharedString),
    /// Ends the game of a pack that was being started, with everything in it that isn't saved. Whoever wants that was asked before.
    ForceStop(SharedString),
    /// Starts the pack that is here now.
    Play(SharedString),
    /// Opens the page where the person gets a file, by its name.
    OpenPage(SharedString, SharedString),
    /// Has the CurseForge app get those files.
    UseApp(SharedString),
    /// Whether Mangchi goes into the pack that is here now.
    Mangchi(SharedString, bool),
    /// Shows the steps and files from now on, or doesn't.
    Detail(bool),
    /// Packs are kept somewhere else from now on, and this one goes on there.
    ChangeFolder(PathBuf),
    EmptyCache,
}
