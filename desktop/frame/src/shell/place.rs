//! Where one can be, and on which side of the program.

use gpui::SharedString;
use moru_ui::Icon;
use serde::{Deserialize, Serialize};

use crate::{
    Section,
    words::{self, Word},
};

/// What somebody is here for. Both sides have the same packs, and each begins with what is done with them there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Play,
    #[default]
    Translate,
}

/// Where one can be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// What somebody is asked who has never been here. A link on moru.gg he has come by leads on from there.
    First(Option<SharedString>),
    /// 「내 모드팩」.
    Home,
    /// A pack, by its id, open at one of its tabs.
    Pack(SharedString, Tab),
    /// The versions of a pack, or what going to one of them would change.
    Versions(SharedString, Option<SharedString>),
    /// A pack being translated.
    Translate(SharedString),
    /// The translations that are under way, and those there have been.
    Jobs,
    /// Those that can be gone over, or the lines of one of them.
    Review(Option<SharedString>),
    /// What names are to be translated as.
    Terms,
    /// Which AI can be connected, for somebody who needs one right now.
    Ais,
    /// What a link on moru.gg stands for, by its address.
    Open(SharedString),
    Browse,
    Import,
    Export(SharedString),
    Create,
    Check,
    Accounts,
    /// A part of the settings of the whole program.
    Settings(Section),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Translation,
    Mods,
    Worlds,
    Settings,
}

/// The places in the bar. Each side has those that belong to it, and those that belong to neither.
pub(super) const AREAS: [(Place, Icon, Word); 5] = [
    (Place::Home, Icon::Grid, words::PACKS),
    (Place::Browse, Icon::Compass, words::BROWSE),
    (Place::Jobs, Icon::Jobs, words::JOBS),
    (Place::Review(None), Icon::Eye, words::REVIEW),
    (Place::Terms, Icon::Book, words::TERMS),
];

/// What stays of a place when one goes on from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trace {
    /// It was only on the way to the next one.
    None,
    /// Whoever comes back finds it anew. Its screen goes on by itself once something is done there, which it must not do
    /// while it isn't seen.
    Place,
    /// It is as it was left.
    Screen,
}

impl Place {
    /// The side it belongs to, if it isn't on both.
    pub(super) fn side(&self) -> Option<Side> {
        match self {
            Self::Browse | Self::Open(_) => Some(Side::Play),
            Self::Jobs | Self::Review(_) | Self::Terms | Self::Check => Some(Side::Translate),
            _ => None,
        }
    }

    /// The one in the bar it belongs to.
    pub(super) fn area(&self) -> Option<Self> {
        match self {
            Self::Browse => Some(Self::Browse),
            Self::Jobs => Some(Self::Jobs),
            Self::Review(_) | Self::Check => Some(Self::Review(None)),
            Self::Terms => Some(Self::Terms),
            Self::First(_) | Self::Accounts | Self::Settings(_) => None,
            _ => Some(Self::Home),
        }
    }

    /// The pack it is about, by its id.
    fn pack(&self) -> Option<&SharedString> {
        match self {
            Self::Pack(pack, _)
            | Self::Versions(pack, _)
            | Self::Translate(pack)
            | Self::Review(Some(pack))
            | Self::Export(pack) => Some(pack),
            _ => None,
        }
    }

    pub(super) fn is_of(&self, pack: &str) -> bool {
        self.pack().is_some_and(|its| its == pack)
    }

    /// Whether both are pages of the same thing, so that one doesn't leave it by turning from one to the other.
    pub(super) fn is_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Pack(one, _), Self::Pack(other, _))
            | (Self::Versions(one, _), Self::Versions(other, _)) => one == other,
            (Self::Accounts | Self::Settings(_), Self::Accounts | Self::Settings(_)) => true,
            _ => self == other,
        }
    }

    pub(super) fn trace(&self) -> Trace {
        match self {
            Self::First(_) | Self::Open(_) => Trace::None,
            Self::Versions(..) | Self::Import | Self::Export(_) | Self::Create | Self::Ais => {
                Trace::Place
            }
            _ => Trace::Screen,
        }
    }
}
