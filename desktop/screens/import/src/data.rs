//! What the screen wants to know, and what can be asked for on it.

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;
use moru_frame::NoCurseForge;
use serde::Deserialize;

pub trait Source: 'static {
    fn found(&self) -> Arc<Found>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// What was given here comes first, then what each launcher on this computer has.
    pub shelves: Vec<Shelf>,
    /// Something that was given is being looked into.
    pub is_looking: bool,
    /// Why something that was given isn't among them, as a person and as the computer says it.
    pub refused: Option<(Refusal, SharedString)>,
}

/// The packs that are from the same place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shelf {
    pub name: SharedString,
    pub packs: Vec<Pack>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pack {
    pub id: SharedString,
    pub name: SharedString,
    pub minecraft: SharedString,
    pub loader: SharedString,
    /// Somebody gave it here, so it is chosen until they say otherwise.
    pub is_given: bool,
    /// It has to be unpacked, however the others are brought in.
    pub is_archive: bool,
}

/// Why something that was given can't be brought in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It only names its mods, by numbers that CurseForge has to answer for.
    CurseForgeArchive,
    NotAPack,
    /// It is one, and couldn't be read.
    Broken,
    /// CurseForge doesn't say now what is in it. Nothing is wrong with the file.
    NoAnswer(NoCurseForge, PathBuf),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// Where it is, shared with the launcher it is from.
    #[default]
    InPlace,
    Copy,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody has come here with these files. What was given before is forgotten.
    Begin(Vec<PathBuf>),
    /// Finds out what these are, and puts them among the others.
    Look(Vec<PathBuf>),
    /// By their ids.
    Import { packs: Vec<SharedString>, way: Way },
}
