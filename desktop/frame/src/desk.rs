//! The one way a screen gets to its data: it reads from a [`Desk`] and tells it what a person did.
//!
//! What stands behind a desk is up to the program. A screen says in a trait of its own what it wants to know and what can
//! be asked for; the design's data answers today, the engine later, and no screen knows which.

use std::{ops::Deref, rc::Rc};

use gpui::{App, Context, Entity, EventEmitter, SharedString, Subscription, WeakEntity, Window};

use crate::Shell;

pub struct Desk<Source: ?Sized> {
    source: Box<Source>,
}

/// Something was done and wants to be said.
#[derive(Clone)]
pub struct Said {
    pub words: SharedString,
    /// What takes it back, where that can be done.
    pub undo: Option<Undo>,
}

pub type Undo = Rc<dyn Fn(&mut Window, &mut App)>;

impl From<SharedString> for Said {
    fn from(words: SharedString) -> Self {
        Self { words, undo: None }
    }
}

impl<Source: ?Sized + 'static> EventEmitter<Said> for Desk<Source> {}

impl<Source: ?Sized + 'static> Desk<Source> {
    pub fn new(source: Box<Source>) -> Self {
        Self { source }
    }

    /// Hands on what a person did. What comes of it shows in what the source says from then on, and in the words it gives
    /// back, if there are any to say.
    pub fn act(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Source) -> Option<SharedString>,
    ) {
        if let Some(words) = act(&mut self.source) {
            cx.emit(Said::from(words));
        }
        cx.notify();
    }
}

impl<Source: ?Sized> Deref for Desk<Source> {
    type Target = Source;

    fn deref(&self) -> &Source {
        &self.source
    }
}

/// Lets what a desk says appear at the bottom of the window for as long as the screen `cx` belongs to is there.
pub fn say<Source: ?Sized + 'static, Screen: 'static>(
    desk: &Entity<Desk<Source>>,
    shell: &WeakEntity<Shell>,
    cx: &mut Context<Screen>,
) -> Subscription {
    let shell = shell.clone();
    cx.subscribe(desk, move |_, _, said: &Said, cx| {
        shell
            .update(cx, |shell, cx| shell.tell(said.clone(), cx))
            .ok();
    })
}
