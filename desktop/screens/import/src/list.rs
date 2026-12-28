//! The packs there are to choose from, by the place they are from.

use std::sync::Arc;

use gpui::{AnyElement, App, Entity, IntoElement, ParentElement, Styled, Window, div, px};
use moru_ui::{Colors, Tick, Type, how_many, rows, text, tick};

use crate::{
    Cx, Import,
    data::{Found, Shelf},
    words,
};

const HEAD: f32 = 34.;

/// A line of the list, by the places of what it shows.
#[derive(Clone, Copy)]
enum Line {
    Shelf(usize),
    Pack(usize, usize),
}

impl Import {
    pub(crate) fn list(&self, found: &Arc<Found>, cx: &mut Cx) -> impl IntoElement + use<> {
        let shelves = found.shelves.iter().enumerate();
        let lines = shelves.flat_map(|(at, shelf)| {
            let packs = (0..shelf.packs.len()).map(move |pack| Line::Pack(at, pack));
            std::iter::once(Line::Shelf(at)).chain(packs)
        });
        let lines: Arc<[Line]> = lines.collect();
        let (view, found, all) = (cx.entity(), found.clone(), lines.clone());
        let p = cx.colors();
        div()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .child(rows(
                "packs",
                lines.len(),
                self.revision,
                move |ix| match lines[ix] {
                    Line::Shelf(_) => px(HEAD),
                    Line::Pack(..) => px(Tick::LINE),
                },
                move |ix, _: &mut Window, cx| match all[ix] {
                    Line::Shelf(at) => head(&found.shelves[at], cx),
                    Line::Pack(at, pack) => line(&view, &found.shelves[at], pack, cx),
                },
            ))
    }
}

fn head(shelf: &Shelf, cx: &mut App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(HEAD))
        .px(px(12.))
        .bg(cx.colors().bg_deep)
        .child(text(shelf.name.clone()).style(Type::of(14., 610, 22.)))
        .child(how_many(shelf.packs.len().to_string(), cx))
        .into_any_element()
}

fn line(view: &Entity<Import>, shelf: &Shelf, at: usize, cx: &mut App) -> AnyElement {
    let pack = &shelf.packs[at];
    let on = view.read(cx).is_chosen(pack);
    let (view, id) = (view.clone(), pack.id.clone());
    tick(pack.id.clone(), pack.name.clone(), on)
        .line(14.)
        .note(words::about(pack))
        .on_click(move |_, _, cx| {
            view.update(cx, |screen, cx| screen.choose(id.clone(), !on, cx));
        })
        .into_any_element()
}
