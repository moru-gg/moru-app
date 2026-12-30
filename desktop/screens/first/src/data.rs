//! What the first questions want to know beside the packs, which the first screen has, and the AIs.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{Both, Side, stage::Art};

pub trait Source: 'static {
    fn here(&self) -> Arc<Here>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Here {
    /// What packs are translated into: 「한국어」. None where they are written in it.
    pub language: Option<Both>,
    /// Something was translated on this computer before.
    pub has_translated: bool,
    /// The official launcher is on it, which plays for as long as nobody has signed in.
    pub has_official: bool,
    /// The packs have all the pictures by now that can be had.
    pub is_dressed: bool,
    /// Wide pictures of packs that many play, for somebody with few of his own.
    pub popular: Vec<Art>,
    pub offered: Offered,
}

/// A pack for somebody who has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Offered {
    /// One is being looked for.
    #[default]
    Looking,
    /// Nobody could name one.
    Nothing,
    One(Popular),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Popular {
    pub name: SharedString,
    pub author: SharedString,
    pub icon: Option<SharedString>,
    /// People have shared a translation of it, which comes along.
    pub is_translated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// This is what somebody is here for. He is never asked again.
    Answer(Side),
    /// Somebody looks at these: how much of them can be read is found out before that of any other.
    Count(Vec<SharedString>),
    /// Fetches the pictures of popular packs.
    ShowPopular,
    /// Looks for a pack to offer.
    Offer,
    /// Gets the one that is offered.
    Get,
}
