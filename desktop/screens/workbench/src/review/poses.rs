//! What the review is brought to for its pictures, a step at a time.

use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle, Styled, Window,
    div, px,
};
use moru_frame::Desk;
use moru_ui::page;

use super::{
    Reviewing, View,
    index::Ix,
    look::{Fits, look_card},
    tools::Doing,
};
use crate::{
    data::{
        Act, Source,
        look::{Found, Look},
    },
    review::side::Shows,
};

impl Reviewing {
    /// A view, and in the table a line that is open.
    pub fn pose(
        &mut self,
        view: View,
        open: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(view, window, cx);
        if let Some(ix) = open {
            self.open_row(ix as Ix, window, cx)
        }
    }

    /// From the sign a line is on to where the map shows it, with something written.
    pub fn pose_scene(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let ix = ix as Ix;
        self.open_row(ix, window, cx);
        self.table.field.update(cx, |field, cx| {
            field.set_words("국립 박물관".to_owned(), cx)
        });
        self.go_to_scene(ix, window, cx);
    }

    /// The last of the lines that are left to look at.
    pub fn pose_last(&mut self, cx: &mut Context<Self>) {
        self.one.row = self
            .lines
            .as_ref()
            .and_then(|lines| lines.open.last().copied());
        self.ask(cx);
        cx.notify();
    }

    /// A font of the map keeps its boxes, and its line may be seen in the game's letters.
    pub fn pose_boxes(&mut self, compared: bool, cx: &mut Context<Self>) {
        let font = self
            .review(cx)
            .and_then(|review| review.fonts.first().cloned());
        if let Some(font) = font {
            self.act(Act::FillFont(font.id, false), cx);
        }
        self.pose_compared(compared, cx);
    }

    pub fn pose_tool(&mut self, tool: Doing, window: &mut Window, cx: &mut Context<Self>) {
        self.show(View::All, window, cx);
        self.turn_tool(tool, window, cx)
    }

    /// The first lines chosen, and one that is wrong among them.
    pub fn pose_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(View::All, window, cx);
        self.table.chosen.extend([0, 1, 3]);
        cx.notify();
    }

    pub fn pose_words(&mut self, find: &str, with: &str, cx: &mut Context<Self>) {
        let write = |field: &Entity<moru_ui::Field>, words: &str, cx: &mut Context<Self>| {
            field.update(cx, |field, cx| field.set_words(words.to_owned(), cx))
        };
        write(&self.tools.find, find, cx);
        match self.tools.kind {
            Some(Doing::Term) => {
                let terms = self.review(cx).map(|review| review.terms.clone());
                self.tools.term = terms
                    .iter()
                    .flat_map(|terms| terms.iter())
                    .find(|term| *term.target == *with)
                    .cloned();
            }
            _ => write(&self.tools.with, with, cx),
        }
        cx.notify();
    }

    /// Presses the button of the tool that is open.
    pub fn pose_prepared(&mut self, cx: &mut Context<Self>) {
        match self.tools.kind {
            Some(Doing::Again) => self.retranslate(self.chosen_ids(), cx),
            _ => self.prepare_tool(cx),
        }
    }

    pub fn pose_beside(&mut self, shows: Shows, window: &mut Window, cx: &mut Context<Self>) {
        self.show_beside(shows, cx);
        self.open_side(true, window, cx)
    }

    /// So far down in the lines, whether the list scrolls or, in a small window, all of the page.
    pub fn scroll_to(&mut self, down: f32, cx: &mut Context<Self>) {
        for scroll in [&self.scroll, &self.table.scroll] {
            scroll.set_offset(gpui::point(px(0.), px(-down)));
        }
        cx.notify();
    }

    /// Writes words that can't be taken, and saves them.
    pub fn pose_refused(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_one(window, cx);
        self.one
            .field
            .update(cx, |field, cx| field.set_words(words.to_owned(), cx));
        self.save_one(cx)
    }
}

/// Every look a line can have, which no map has all of.
pub struct Looks {
    review: Entity<Reviewing>,
    looks: Vec<Arc<Found>>,
    scroll: ScrollHandle,
}

impl Looks {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        looks: Vec<Arc<Found>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            review: cx.new(|cx| Reviewing::new(desk, "looks".into(), |_, _| {}, window, cx)),
            looks,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn scroll_to(&mut self, down: f32, cx: &mut Context<Self>) {
        self.scroll.set_offset(gpui::point(px(0.), px(-down)));
        cx.notify();
    }
}

impl Render for Looks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let looks = self.looks.clone();
        let cards: Vec<_> = self.review.update(cx, |review, cx| {
            let looks = looks.into_iter().enumerate();
            looks
                .filter_map(|(ix, found)| {
                    let look = Look::Ready {
                        found,
                        refreshing: false,
                    };
                    let fits = Fits {
                        width: 400.,
                        height: 300.,
                        small: false,
                    };
                    let ix = 10_000 + ix as Ix;
                    look_card(review, ix, &look, None, fits, None, window, cx)
                })
                .collect()
        });
        page("looks", &self.scroll).child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(14.))
                .children(cards.into_iter().map(|card| div().w(px(400.)).child(card))),
        )
    }
}
