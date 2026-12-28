//! What somebody wants things to be called, and what can be asked for on that screen.

use std::sync::Arc;

use gpui::SharedString;
use serde::Deserialize;

pub trait Source: 'static {
    /// None as long as nobody has read them: `own_terms`.
    fn terms(&self) -> Option<Arc<Terms>>;

    fn is_unreadable(&self) -> bool;

    /// Something that was asked for isn't done yet.
    fn is_saving(&self) -> bool;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody comes here: `own_terms`, with `packs_called`.
    Come,
    /// `set_term`, in place of the second one if there is one.
    Set(Term, Option<Term>),
    /// `drop_term`
    Drop(Term),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Terms {
    /// From the first one into the second, by their codes in the game.
    pub languages: (SharedString, SharedString),
    pub list: Vec<Term>,
    /// Those a term can be for.
    pub packs: Vec<Pack>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pack {
    /// What it goes by in the glossary.
    pub key: SharedString,
    pub name: SharedString,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Term {
    pub source: SharedString,
    pub target: SharedString,
    /// The keys it only goes for; for everything where there are none.
    #[serde(default)]
    pub scope: Vec<SharedString>,
    /// The one pack it goes for, by its key.
    #[serde(default)]
    pub pack: Option<SharedString>,
    /// Earlier translations call it so, and nobody has said it.
    #[serde(default)]
    pub found: bool,
    /// What moru.gg or the game calls it, which goes for it again without this one.
    #[serde(default)]
    pub shared: Option<SharedString>,
}

impl Term {
    /// The same thing in the same places can only have one name.
    pub fn is_same(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    /// What it goes by.
    pub fn key(&self) -> SharedString {
        let mut key = self.source.trim().to_lowercase();
        for part in self.pack.iter().chain(&self.scope) {
            key.push('\n');
            key.push_str(part);
        }
        // Between a pack and a key of the same name.
        if self.pack.is_none() && !self.scope.is_empty() {
            key.push('\n');
        }
        key.into()
    }

    /// What moru.gg calls it, where that is something else.
    pub fn other(&self) -> Option<&SharedString> {
        self.shared
            .as_ref()
            .filter(|shared| **shared != self.target)
    }
}

impl Terms {
    /// What a pack is called here. One that isn't here any more goes by its key.
    pub fn name_of<'t>(&'t self, pack: &'t SharedString) -> &'t SharedString {
        let known = self.packs.iter().find(|known| known.key == *pack);
        known.map_or(pack, |known| &known.name)
    }
}
