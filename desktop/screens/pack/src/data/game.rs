//! A pack that is played: the game, its worlds and servers, and the pictures taken in it.

use gpui::SharedString;
use moru_frame::{Both, Far};
use serde::Deserialize;

/// When something was played last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Played {
    Now,
    /// So many minutes ago.
    Ago(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Survival,
    Creative,
    Adventure,
    Hardcore,
}

/// How many are on a server, and how many could be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Players(pub u32, pub u32);

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kin {
    World(Mode),
    Server {
        /// Nobody knows while it doesn't answer.
        players: Option<Players>,
    },
}

/// A world or a server one was in not long ago.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Recent {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: Kin,
    pub last_played: Played,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct World {
    /// There is a backup that has it as it is now.
    #[serde(default)]
    pub is_kept: bool,
    pub id: SharedString,
    pub name: SharedString,
    pub mode: Mode,
    pub size_mb: u32,
    /// In minutes.
    pub played: u32,
    /// None for one nobody has been in yet.
    pub last_played: Option<Played>,
    pub backups: u32,
    /// How much there is to read in a map that was made by somebody, once it was looked through.
    pub map_lines: Option<u32>,
    pub map_translated: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Server {
    pub id: SharedString,
    pub name: SharedString,
    pub address: SharedString,
    /// Without them it doesn't answer.
    pub players: Option<Players>,
    pub last_played: Option<Played>,
    /// It was asked and hasn't answered yet.
    #[serde(default)]
    pub is_asked: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Screenshot {
    pub picture: SharedString,
    pub name: Option<SharedString>,
    pub date: SharedString,
}

/// The backups of the world somebody has looked at last.
#[derive(Clone, Debug, PartialEq)]
pub struct Backups {
    /// The world's id.
    pub world: SharedString,
    /// The newest first. None until they have been read.
    pub all: Option<Vec<Backup>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub id: SharedString,
    /// 「2026-12-26 16:30」
    pub made: SharedString,
    pub size_mb: u32,
    /// None when its file can't be read, so that it brings nothing back.
    pub was: Option<Was>,
    /// The world is still like this.
    pub is_now: bool,
}

/// How far a world was when it was backed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Was {
    /// In minutes.
    pub played: u32,
    /// The version of the game that saved it last.
    pub game: Option<SharedString>,
    pub opens: Opens,
}

/// What becomes of it when the pack's version of the game opens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    AsItIs,
    /// It was saved in an older version, and is made one of this.
    Upgraded,
    /// It was saved in a newer one.
    MayBreak,
}

/// What is being done to the pack's worlds.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum WorldWork {
    #[default]
    None,
    /// On their own, or before something else is done.
    BackingUp {
        worlds: Vec<SharedString>,
        done_mb: u32,
        total_mb: u32,
    },
    /// They are what they were when that backup was made in a moment, and nothing can stop that.
    Restoring {
        worlds: Vec<SharedString>,
        made: SharedString,
    },
    /// What was picked isn't a world.
    NotAWorld { details: SharedString },
}

/// What the game is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Game {
    #[default]
    Off,
    /// It is made ready or loads. None in the first moment, when there is nothing to say of that yet.
    Starting(Option<Far>),
    Running {
        since: SharedString,
        /// How much memory it takes and how much it may take, in gigabytes, once somebody has looked.
        memory: Option<(f32, u32)>,
    },
    /// The official launcher has the pack, and is being opened.
    Opening,
    /// It is open, and the rest is done there. Nobody knows whether that has been done.
    HandedOver,
    /// The official launcher isn't on this computer.
    NoLauncher,
    /// The same, and nobody has signed in to play here. `why` nobody has after the last try, and what can be done about it.
    Nobody {
        why: Option<Both>,
        then: Option<Both>,
    },
    /// It ended by itself, or didn't even begin.
    Crashed {
        trouble: Trouble,
        log: SharedString,
        /// Whether it is still being found out what can be done about it.
        seeks: bool,
    },
}

/// Why it did. Those with `can` are what moru could put right before it starts the game again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Something else than the game kept it from starting.
    NoStart {
        why: SharedString,
    },
    /// The account that was to play couldn't, and what can be done about it. `signs_in`: it takes a sign-in, with this account
    /// or another one.
    NoPlayer {
        why: Both,
        then: Option<Both>,
        signs_in: bool,
    },
    /// So many gigabytes were too few, and so many will do.
    Memory {
        given: u32,
        enough: Option<u32>,
    },
    /// This computer has no room for so many, but it has for these.
    TooMuchMemory {
        given: u32,
        enough: Option<u32>,
    },
    /// These mods aren't there, and others need them.
    Missing {
        mods: Vec<SharedString>,
        can: bool,
    },
    /// The same mod in several files.
    Twice {
        name: SharedString,
        can: bool,
    },
    Broken {
        name: SharedString,
        can: bool,
    },
    /// A mod for another loader than the pack's.
    WrongLoader {
        name: SharedString,
        theirs: Option<SharedString>,
        ours: SharedString,
        can: bool,
    },
    /// `is_here`: the right one is on this computer already.
    Java {
        needs: Option<u32>,
        can: bool,
        is_here: bool,
    },
    /// Java didn't take what the person has given it, and said so. `is_own`: for this pack, not for all.
    Arguments {
        said: SharedString,
        is_own: bool,
    },
    /// The same of the person's command before the start.
    Command {
        said: SharedString,
        is_own: bool,
    },
    /// Whose graphics it is and where a newer driver for them is, where that can be told.
    Graphics {
        page: Option<(SharedString, SharedString)>,
    },
    /// What the game itself suspects.
    Mod {
        name: SharedString,
        can: bool,
    },
    Unknown,
}
