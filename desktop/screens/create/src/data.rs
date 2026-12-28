//! What the screen wants to know, and what can be asked for on it.

use std::sync::Arc;

use gpui::SharedString;

pub trait Source: 'static {
    fn choices(&self) -> Arc<Choices>;

    /// The loaders there are for a version of Minecraft. None as long as nobody knows.
    fn loaders(&self, minecraft: &str) -> Option<Arc<[Loader]>>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    /// The versions of Minecraft, those most packs are for first.
    pub minecraft: Vec<SharedString>,
    pub work: Work,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loader {
    pub kind: Kind,
    /// The one that is advised.
    pub version: SharedString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fabric,
    Forge,
    NeoForge,
    Quilt,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
            Self::Quilt => "Quilt",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Work {
    #[default]
    None,
    Making,
    Failed {
        why: Trouble,
        details: SharedString,
    },
    /// It is among the packs, under this id. What it needs may still be on its way.
    Made(SharedString),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Offline,
    NoRoom,
    Broken,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Make(Plan),
    /// Asks for the versions once more, or goes on making what failed.
    Retry,
}

/// The pack that is to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub name: SharedString,
    pub minecraft: SharedString,
    pub loader: Option<Loader>,
}
