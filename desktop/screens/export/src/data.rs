//! What the screen wants to know, and what can be asked for on it.

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;
use serde::Deserialize;

pub trait Source: 'static {
    /// What there is of a pack to give away.
    fn pack(&self, id: &str) -> Arc<Pack>;

    /// Where such a file is put as long as no other place is picked.
    fn folder(&self) -> PathBuf;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Pack {
    pub id: SharedString,
    pub name: SharedString,
    pub version: SharedString,
    /// The language of the one that is in use, `ko_kr`.
    pub translation: Option<SharedString>,
    pub folders: Vec<Folder>,
    /// Files of which it isn't known where to get them. None at all while that is still being looked up.
    pub loose: Option<Vec<Loose>>,
    #[serde(default, skip)]
    pub work: Work,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Folder {
    /// What it is called on the disk.
    pub id: SharedString,
    /// Whether it goes into the file as long as nobody says otherwise.
    pub proposed: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Loose {
    /// From the pack's folder on.
    pub path: SharedString,
    pub kilobytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Work {
    #[default]
    None,
    Exporting {
        percent: u8,
    },
    Failed {
        why: Trouble,
        details: SharedString,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The folder doesn't let anything be written into it.
    Forbidden,
    NoRoom,
    Broken,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Modrinth,
    Prism,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody comes to look at a pack; there may be more in it than the last time.
    Look(SharedString),
    Export {
        pack: SharedString,
        format: Format,
        translation: bool,
        /// By their ids and paths.
        folders: Vec<SharedString>,
        loose: Vec<SharedString>,
        to: PathBuf,
    },
    Cancel(SharedString),
}
