//! What can be set about a pack.

use std::path::PathBuf;

use gpui::SharedString;
use moru_frame::{
    Both,
    starting::{Rule, Ways},
};
use serde::Deserialize;

/// Which picture stands behind a pack's name.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Behind {
    /// The best there is.
    #[default]
    Auto,
    /// What the pack shows behind its own menu.
    Menu,
    /// The newest one, whichever that is.
    Screenshot,
    /// A file of the person's own.
    Own(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Backdrop {
    pub what: Behind,
    pub picture: SharedString,
    /// Whether it is the one that was chosen.
    #[serde(default)]
    pub is_on: bool,
}

/// How much memory a pack's game gets, in megabytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// What somebody has said, for it alone or for all packs. None: as much as its mods need.
    pub set: Option<u32>,
    pub is_own: bool,
    /// None as long as nobody has counted them.
    pub needs: Option<u32>,
    /// None until that is known.
    pub computer: Option<Computer>,
}

/// How much memory the computer has, and how much of it a game can have without everything else getting slow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Computer {
    pub has_mb: u32,
    pub spare_mb: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Java {
    /// 「Eclipse Adoptium 21.0.4」, or 「Java 21」 for the one that goes with the game.
    pub name: SharedString,
    /// None for that one.
    pub program: Option<PathBuf>,
    /// Why the pack doesn't start with it.
    pub trouble: Option<Both>,
}

/// How a pack is started, and what else belongs to it alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub memory: Memory,
    pub java: Rule<Java>,
    /// Its window, and what only experts change.
    pub ways: Ways,
    pub group: Option<SharedString>,
    /// Who plays it, by the account's id. None: whoever plays all packs.
    pub account: Option<SharedString>,
}

/// A loader and its versions, the newest first.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Loader {
    pub name: SharedString,
    pub versions: Vec<SharedString>,
    pub recommended: Option<SharedString>,
    #[serde(default)]
    pub leaves: Leaves,
}

/// What of the mods that run now doesn't run on another loader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Leaves {
    pub mods: u32,
    /// So many are on in all.
    pub of: u32,
    /// Some of them have blocks or items, which worlds lose.
    pub things: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Choices {
    pub loaders: Vec<Loader>,
    /// Those there are packs in.
    pub groups: Vec<SharedString>,
    /// Those there are on this computer.
    #[serde(skip)]
    pub javas: Vec<(PathBuf, SharedString)>,
    /// The ids and names of those who have signed in to play. Without anybody the official launcher asks who it is.
    #[serde(skip)]
    pub accounts: Vec<(SharedString, SharedString)>,
}

/// moru's own mod, which shows the translation in the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Mangchi {
    /// None where the pack or the person has put one there: that one isn't moru's to switch.
    pub is_on: Option<bool>,
    /// Which one lies in the pack, 「0.1.0 · 17b0edf」. None while there is none.
    pub version: Option<SharedString>,
}
