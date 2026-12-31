//! The versions a pack has, what going to another one changes, and how far that is.

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;
use moru_frame::{Far, NoCurseForge};
use serde::Deserialize;

use crate::data::{Estimate, Played, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Release,
    Beta,
}

/// How many mods one version has more, less, and in another version than the one there is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Difference {
    pub added: u32,
    pub removed: u32,
    pub updated: u32,
}

/// A part of what the maker writes about a version.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Note {
    pub title: SharedString,
    pub lines: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Version {
    pub name: SharedString,
    pub date: SharedString,
    pub minecraft: SharedString,
    pub loader: SharedString,
    pub channel: Channel,
    /// None until somebody has looked into it.
    pub size_mb: Option<f32>,
    /// How much of it is translated, in percent, where anybody knows.
    pub translated: Option<u8>,
    /// Nothing for the version there is now, and where nobody knows.
    pub difference: Option<Difference>,
    pub notes: Vec<Note>,
    /// Whether its notes and its size have been asked for.
    #[serde(skip)]
    pub read: State,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Here,
    Looking,
    /// Whoever has the versions didn't answer.
    Failed,
}

/// Everything there is to say about a pack's versions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Versions {
    /// The newest first, betas among them.
    pub list: Vec<Version>,
    pub state: State,
    /// Why nobody says which there are, where it is known.
    pub unanswered: Option<NoCurseForge>,
    /// Where they are from: 「Modrinth」.
    pub from: SharedString,
    pub change: Change,
    pub way_back: Option<WayBack>,
    /// The pack that was just made of an older version, beside this one.
    pub beside: Option<SharedString>,
    pub file: Option<Dropped>,
}

impl Versions {
    pub fn version(&self, name: &str) -> Option<&Version> {
        self.list.iter().find(|version| version.name == name)
    }

    /// The newest release among those that came after this one.
    pub fn newer_than(&self, present: &str) -> Option<&Version> {
        let newer = self.list.iter();
        let mut newer = newer.take_while(|version| version.name != present);
        newer.find(|version| version.channel == Channel::Release)
    }
}

/// What becomes of a mod the person has added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    Kept,
    /// The new version has it as well, so only one of the two stays.
    Shared,
    /// Another version of it takes its place, for another Minecraft.
    Fitted,
    /// There is none for the new Minecraft yet: it is turned off, not deleted.
    TurnedOff,
    /// Turned off for the version before, it runs in this one and is turned on again.
    OnAgain,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Mine {
    pub name: SharedString,
    pub version: Option<SharedString>,
    pub fate: Fate,
}

/// What becomes of a settings file the person has changed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Settled {
    Kept,
    /// So many of the person's changes and so many of the new version's in one file.
    Merged {
        mine: u32,
        new: u32,
    },
    /// The new version's is used; the person's lies beside it under another name.
    Replaced {
        kept_as: SharedString,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Setting {
    pub file: SharedString,
    pub settled: Settled,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Updated {
    pub name: SharedString,
    pub from: SharedString,
    pub to: SharedString,
}

/// A world that was played with the newer version, which may not open in the older one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PlayedWorld {
    pub name: SharedString,
    pub last_played: Played,
    /// When it was backed up before the pack went up.
    pub backup: Option<SharedString>,
}

/// What going from one version to another changes, found out before anything is done.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Plan {
    pub from: SharedString,
    pub to: SharedString,
    /// To an older version.
    #[serde(default)]
    pub down: bool,
    /// How many mods there are now, and how many there will be.
    pub mods: (u32, u32),
    pub added: Vec<SharedString>,
    pub removed: Vec<SharedString>,
    pub updated: Vec<Updated>,
    pub mine: Vec<Mine>,
    /// Mods of the pack the person has turned off, which stay off.
    pub off: Vec<SharedString>,
    pub settings: Vec<Setting>,
    /// In percent, now and then.
    pub translated: Option<(u8, u8)>,
    /// Lines nobody has translated yet.
    pub new_lines: u32,
    /// Lines the person has corrected, which stay as they are.
    pub my_lines: u32,
    /// Whether these three have been counted. It takes longer than the rest.
    #[serde(skip)]
    pub counted: State,
    /// What translating the new lines with one's own AI takes.
    pub estimate: Option<Estimate>,
    pub minecraft: (SharedString, SharedString),
    pub loader: SharedString,
    /// Nothing when all files are on the computer already.
    pub download_mb: f32,
    /// How long that takes, in seconds.
    pub seconds: u32,
    pub played: Option<PlayedWorld>,
}

/// What is known of going to a version.
#[derive(Clone, Debug, PartialEq)]
pub enum Planned {
    /// It is being found out: how far the files are that say it.
    Looking(Far),
    /// It couldn't be found out, and why, where that is known.
    Failed(Option<NoCurseForge>),
    Here(Arc<Plan>),
}

impl Default for Planned {
    fn default() -> Self {
        Self::Looking(Far::default())
    }
}

/// How to go down to a version that may not open one's worlds any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Down {
    /// Another pack beside this one.
    #[default]
    Copy,
    /// This one, with the worlds as they were before it went up.
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Fetch,
    Verify,
    BackUp,
    Switch,
}

impl Step {
    pub const ALL: [Self; 4] = [Self::Fetch, Self::Verify, Self::BackUp, Self::Switch];
}

/// How far a change of version is. Until its last step nothing in the pack is touched.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub step: Step,
    /// So many of so many files.
    pub done: u32,
    pub of: u32,
    /// The file that is being fetched.
    pub file: SharedString,
    pub percent: u8,
    pub done_mb: f32,
    pub total_mb: f32,
    /// In megabytes a second.
    pub speed: Option<f32>,
    /// In seconds.
    pub left: Option<u32>,
    /// How many files are on the computer already.
    pub reused: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// A file isn't what it should be.
    BadFile,
    Unreachable,
    NoRoom,
    /// In words for the person.
    Other(SharedString),
}

/// To the version there was before the last change.
#[derive(Clone, Debug, PartialEq)]
pub struct WayBack {
    pub to: SharedString,
    /// None as long as nobody has opened a world since.
    pub since: Option<Since>,
}

/// The worlds that were opened since the last change: the version that was left may break them.
#[derive(Clone, Debug, PartialEq)]
pub struct Since {
    pub worlds: Vec<World>,
    /// When all of them were backed up before the update.
    pub backup: Option<SharedString>,
    /// The version that was left can be got once more, to stand beside this one.
    pub has_files: bool,
}

/// The ways back from an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    /// A pack of its own with the version before.
    Beside,
    /// The worlds as they were too.
    Worlds,
    /// Only the pack.
    Pack,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    #[default]
    None,
    Running(Box<Plan>, Running),
    Done {
        plan: Box<Plan>,
        /// When the worlds were backed up, if there were any.
        backup: Option<SharedString>,
        /// They are what they were before the version that was left.
        restored: bool,
    },
    Failed {
        plan: Box<Plan>,
        why: Why,
        /// Files that are there already and are used the next time.
        kept: u32,
        details: SharedString,
    },
}

/// What a file turned out to be that was dropped on the pack.
#[derive(Clone, Debug, PartialEq)]
pub enum Dropped {
    Looking {
        file: SharedString,
    },
    /// Another version of this pack.
    Version {
        file: SharedString,
        version: SharedString,
    },
    /// A pack of its own.
    Other(Box<Other>),
    /// Nothing that holds a pack.
    Unknown {
        file: SharedString,
    },
    /// A pack whose mods only CurseForge knows, and it doesn't say. `from` is where the file is.
    NoAnswer {
        file: SharedString,
        why: NoCurseForge,
        from: PathBuf,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Other {
    pub file: SharedString,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub version: SharedString,
    pub loader: SharedString,
    pub minecraft: SharedString,
    pub mods: u32,
    pub translated: Option<u8>,
    pub size_mb: u32,
    pub java: u8,
}

#[cfg(test)]
mod tests {
    use crate::{
        data::Source,
        sample::{PROMINENCE, Sample},
    };

    #[test]
    fn what_is_older_is_no_new_version() {
        let versions = Sample::default().versions(PROMINENCE);
        let newer = |present: &str| versions.newer_than(present).map(|newer| &*newer.name);
        assert_eq!(newer("v4.1.12"), Some("v4.3.0"));
        // Only a beta came after it, and nothing after that.
        assert_eq!(newer("v4.3.0"), None);
        assert_eq!(newer("v4.3.1-beta.1"), None);
    }
}
