//! A map and its resource pack, before they are translated and after.

use gpui::SharedString;
use serde::Deserialize;

use super::{Asked, Cost};

/// What the translation of a map comes out as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapWay {
    /// The map with everything it says, and the resource pack that came with it.
    #[default]
    Overwrite,
    /// A resource pack with what that alone can show. The map stays as it is.
    Pack,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// The folder of a world.
    Folder,
    Zip,
    /// A resource pack without its map, whichever way it lies there.
    Pack,
}

/// A map or a resource pack as somebody finds it among their files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Thing {
    pub form: Form,
    /// None where there are too many files to count at once.
    pub bytes: Option<u64>,
}

// --- Before it begins ---

/// What there is to know of a map besides its lines.
#[derive(Clone, Debug, Deserialize)]
pub struct MapFacts {
    /// Only its resource pack is there.
    #[serde(default)]
    pub alone: bool,
    /// Lines to translate in the map itself, and in its resource pack.
    pub lines: (usize, usize),
    /// Names that something in it goes by, mostly commands. They stay as they are.
    #[serde(default)]
    pub names: usize,
    /// Those that stay because a font of the map draws pictures for their letters.
    #[serde(default)]
    pub drawn: usize,
    #[serde(default)]
    pub unreadable_chunks: usize,
    #[serde(default)]
    pub pack: Option<MapPack>,
    /// One that lies beside the map and seems to be its. It isn't used until somebody says so.
    #[serde(default)]
    pub offered: Option<Offered>,
    /// A map or a resource pack was given for it, and is being read.
    #[serde(default)]
    pub looking: bool,
    /// The world itself is changed, or a copy of it. None for a file, which is never changed.
    #[serde(default)]
    pub in_place: Option<bool>,
    #[serde(default)]
    pub usually: Usually,
}

/// Where the translation of a world goes unless somebody says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Usually {
    #[default]
    InWorld,
    InCopy,
    /// Nobody is asked: there is nothing else.
    OnlyInCopy,
}

/// The resource pack a map is read with.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MapPack {
    pub name: SharedString,
    pub bytes: Option<u64>,
    pub from: PackFrom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackFrom {
    /// The map has it itself.
    Map,
    /// Somebody chose it.
    Given,
    /// Of the installed pack the world is in.
    Installed,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Offered {
    pub name: SharedString,
    pub bytes: u64,
}

/// One of the things that can come out of a map.
#[derive(Clone, Debug, Deserialize)]
pub struct Way {
    pub way: MapWay,
    pub lines: usize,
    /// Pictures that may have words.
    #[serde(default)]
    pub pictures: usize,
    /// What it leaves as it is, by what holds it, the most first.
    #[serde(default)]
    pub stays: Vec<(SharedString, usize)>,
    /// With the AI and the care that are chosen. None while that is worked out.
    #[serde(default)]
    pub cost: Option<Cost>,
    #[serde(default)]
    pub blocked: Option<WayBlocked>,
}

/// Why nobody can choose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WayBlocked {
    /// A resource pack changes nothing of what the map says.
    Empty,
    /// There is only a resource pack.
    NoMap,
    /// The disk has too few bytes for what it writes and for the original it keeps.
    NoRoom { needs: u64, free: u64 },
}

// --- Done ---

/// What came of a map.
#[derive(Clone, Debug, Deserialize)]
pub struct MapDone {
    pub way: MapWay,
    /// What was written, the map itself first.
    pub made: Vec<Written>,
    /// The world itself is changed, and not a copy of it.
    #[serde(default)]
    pub goes_in: bool,
    /// Names that something in it goes by, which stayed as they were.
    #[serde(default)]
    pub names: usize,
    /// What else it can be saved as.
    #[serde(default)]
    pub others: Vec<WayLeft>,
    /// The installed pack that has it as a world, by its id: it can be played from here.
    #[serde(default)]
    pub home: Option<SharedString>,
    /// Something of it is being written somewhere else.
    #[serde(default)]
    pub saving: bool,
    #[serde(default)]
    pub undoing: Option<Undoing>,
    /// It was taken out, as long as it is known how.
    #[serde(default)]
    pub undone: Option<Undone>,
}

impl MapDone {
    /// Whether the map itself was changed where it is.
    pub fn is_in_place(&self) -> bool {
        self.made.iter().any(|made| made.in_place)
    }

    /// Whether it is where it is played, and can be taken out there.
    pub fn is_played(&self) -> bool {
        self.made.iter().any(|made| made.in_place || made.is_on)
    }

    /// Whether it is a world of its own beside the one it was made of.
    pub fn is_beside(&self) -> bool {
        self.made.iter().any(|made| made.is_beside)
    }

    /// Somebody has played there since, and has to say how much of that is to go.
    pub fn asks_how_much(&self) -> bool {
        matches!(self.undoing, Some(Undoing::Changed { .. }))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Written {
    pub what: WrittenAs,
    pub name: SharedString,
    /// The original was changed where it is, and kept. Otherwise this is a new file or folder.
    #[serde(default)]
    pub in_place: bool,
    #[serde(default)]
    pub zip: bool,
    /// A resource pack the game uses already, above the others.
    #[serde(default)]
    pub is_on: bool,
    /// The copy of a world in the folder that has the world.
    #[serde(default)]
    pub is_beside: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WrittenAs {
    Map,
    /// The resource pack that came with the map, with its words translated.
    Pack,
    /// A resource pack of its own, which lies above the others.
    Added,
}

/// Something else a finished map can be saved as.
#[derive(Clone, Debug, Deserialize)]
pub struct WayLeft {
    pub way: MapWay,
    /// What nobody has translated yet for it. Without either it can be saved at once.
    pub lines: usize,
    #[serde(default)]
    pub pictures: usize,
    #[serde(default)]
    pub asked: Asked,
}

/// Where a map is saved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveTo {
    Folder,
    Zip,
}

/// How far taking the translation out of a map has come, as long as there is something to say about it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Undoing {
    /// `undo_map`
    Doing,
    /// Minecraft has the world open.
    Open,
    /// It is in no world there, but uses the map's resource pack for as long as it runs.
    Playing,
    /// Files that are others than moru wrote, mostly because somebody has played there.
    Changed {
        files: Vec<SharedString>,
        /// The world as it is now is being kept, before what was played goes.
        #[serde(default)]
        backs_up: bool,
    },
}

/// What became of a map whose translation was taken out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Undone {
    /// Nobody had changed anything the translation was in.
    Whole,
    /// Those files are as they were before the translation, and the world with what was played since is in a backup.
    BackedUp,
    /// What was played since stayed.
    Kept,
}

/// What becomes of files that were changed since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfChanged {
    /// It says which, and does nothing.
    Ask,
    /// They stay as they are, translation and all.
    Keep,
    /// They are as they were before the translation. The world with what was played since is kept in a backup.
    Lose,
}
