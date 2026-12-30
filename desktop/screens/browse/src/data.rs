//! What this screen wants to know, and what can be asked for on it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{NoCurseForge, Site};

pub trait Source: 'static {
    /// Whether there is another site to look at.
    fn has_choice(&self) -> bool;
    /// What was asked for last. It stays when one comes back.
    fn query(&self) -> Query;
    fn found(&self) -> Arc<Found>;
    /// The versions of Minecraft there are packs for, the newest first.
    fn minecrafts(&self) -> Arc<[SharedString]>;
    /// The file of a picture that a pack names, once it is here. Only asked for what is in sight.
    fn picture(&self, name: &SharedString) -> Option<SharedString>;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Downloads,
    /// Those that changed last first.
    Updated,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub site: Site,
    pub words: SharedString,
    pub minecraft: Option<SharedString>,
    pub loader: Option<SharedString>,
    pub sort: Sort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Here,
    /// What is there answers an earlier question, or nothing is there yet.
    Looking,
    /// It didn't answer.
    Failed,
    Offline,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The first of them, in order. More come with [`Act::More`].
    pub packs: Vec<Pack>,
    /// How many there are.
    pub total: usize,
    pub state: State,
    /// Once it has failed, and wasn't Modrinth.
    pub why: Option<NoCurseForge>,
}

/// What comes beside the pack itself: what it runs on, and nothing of that is on this computer yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Besides {
    pub megabytes: u32,
    /// Whether the game itself is counted with the loader.
    pub with_game: bool,
}

/// What its site and moru.gg know about a pack. What takes a look into its files comes later, once somebody looks at it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    pub id: SharedString,
    pub name: SharedString,
    pub author: SharedString,
    /// The newest first.
    pub minecraft: Vec<SharedString>,
    pub loaders: Vec<SharedString>,
    pub version: Option<SharedString>,
    pub mods: Option<u32>,
    pub size_mb: Option<u32>,
    pub besides: Option<Besides>,
    /// All that has to come for it: what is counted while it does.
    pub whole_mb: Option<u32>,
    /// See [`Source::picture`].
    pub art: Option<SharedString>,
    /// For those whose maker has put no picture up.
    pub icon: Option<SharedString>,
    /// Whether people share a translation of it, once somebody has asked.
    pub is_translated: Option<bool>,
    /// What it is called among the packs that are here, once it is.
    pub installed: Option<SharedString>,
    /// It is on its way.
    pub coming: bool,
    /// Somebody looked at it, and it couldn't be found out what is in it.
    pub is_closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Look(Query),
    /// The next ones, as the last that are there have come into sight.
    More,
    /// Finds out what comes with a pack.
    LookInto(SharedString),
    Install(SharedString),
}
