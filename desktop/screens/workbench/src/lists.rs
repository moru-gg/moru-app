//! What the lists of all translations and of all terms have in common: they fill the window, what stands above the rows
//! stays there, and no row moves while somebody looks at them.

use std::collections::HashMap;

use gpui::{
    App, Div, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    Styled, Window, div, px, relative,
};
use moru_frame::{Desk, words as common};
use moru_ui::{
    Breadth, Button, Colors, Field, Icon, Room, Type, blank, button, icon, is_short, picture, text,
    waits,
};

use crate::{
    data::{Act, Pack, Source},
    figures::count,
    words::lists as words,
};

/// Where a row stands. It stays there when the row itself is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub key: SharedString,
    /// In small letters, for a search.
    name: String,
    /// Where among all of them what stands here is.
    pub at: Option<usize>,
}

/// The order rows are in as long as somebody looks at them: what is new comes at the end.
#[derive(Debug, Default)]
pub struct Order {
    slots: Vec<Slot>,
    places: HashMap<SharedString, usize>,
}

impl Order {
    /// Takes over which there are now: where each is among all of them, its key and its name.
    pub fn follow(&mut self, rows: impl IntoIterator<Item = (usize, SharedString, SharedString)>) {
        self.slots.iter_mut().for_each(|slot| slot.at = None);
        for (at, key, name) in rows {
            let place = *self.places.entry(key.clone()).or_insert_with(|| {
                self.slots.push(Slot {
                    key,
                    name: String::new(),
                    at: None,
                });
                self.slots.len() - 1
            });
            let slot = &mut self.slots[place];
            (slot.name, slot.at) = (name.to_lowercase(), Some(at));
        }
    }

    /// What goes by another key from now on stands where it stood.
    pub fn call(&mut self, was: &str, now: SharedString) {
        if self.places.contains_key(&now) {
            return;
        }
        if let Some(place) = self.places.remove(was) {
            self.slots[place].key = now.clone();
            self.places.insert(now, place);
        }
    }

    pub fn has(&self, key: &str) -> bool {
        self.places.contains_key(key)
    }

    /// Those whose name has this in it, in small letters.
    pub fn with<'s>(&'s self, wanted: &'s str) -> impl Iterator<Item = &'s Slot> {
        self.slots
            .iter()
            .filter(move |slot| slot.name.contains(wanted))
    }

    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.at.is_some()).count()
    }
}

/// Has the lines of all translations counted that stand still.
pub fn count_lines(desk: &Entity<Desk<dyn Source>>, cx: &mut App) {
    desk.update(cx, |desk, cx| {
        desk.act(cx, |source| source.act("", Act::List))
    })
}

/// What a search asks for, in small letters.
pub fn wanted(search: &Entity<Field>, cx: &App) -> String {
    search.read(cx).words().trim().to_lowercase()
}

/// Stops looking for anything, and has something else written there.
pub fn clear(search: &Entity<Field>, window: &mut Window, cx: &mut App) {
    search.update(cx, |search, cx| {
        search.set_words("", cx);
        search.take_all(window, cx);
    })
}

pub fn search(id: &'static str, window: &mut Window, cx: &mut gpui::Context<Field>) -> Field {
    Field::new(id, words::FIND.say(cx), window, cx)
        .search()
        .quiet()
        .high(31.)
        .lettering(Type::of(14., 400, 20.))
}

/// How far a page is from the edges of the window, and its parts from each other.
#[derive(Clone, Copy)]
struct Edges {
    sides: f32,
    top: f32,
    bottom: f32,
    gap: f32,
}

impl Edges {
    fn of(window: &Window) -> Self {
        let edges = match Room::of(window).is_compact() {
            true => Self {
                sides: 15.,
                top: 14.,
                bottom: 18.,
                gap: 13.,
            },
            false => Self {
                sides: 24.,
                top: 18.,
                bottom: 20.,
                gap: 13.,
            },
        };
        match is_short(window) {
            true => Self {
                top: 11.,
                bottom: 11.,
                gap: 9.,
                ..edges
            },
            false => edges,
        }
    }
}

/// The part of the window a list stands in: at most `most` wide, and in a wide window where all pages of its kind are.
pub fn page(most: f32, breadth: Breadth, window: &Window) -> Div {
    let edges = Edges::of(window);
    let page = div()
        .flex()
        .flex_col()
        .h_full()
        .gap(px(edges.gap))
        .pt(px(edges.top))
        .pb(px(edges.bottom));
    match breadth.of(window) {
        Some((left, width)) => page.ml(px(left)).w(px(width)),
        None => page.w_full().max_w(px(most)).mx_auto().px(px(edges.sides)),
    }
}

pub fn page_width(most: f32, breadth: Breadth, window: &Window) -> f32 {
    match breadth.of(window) {
        Some((_, width)) => width,
        None => {
            f32::from(window.viewport_size().width).min(most) - 2. * Edges::of(window).sides
        }
    }
}

/// The list itself, as high as the page lets it be. Its rows scroll inside.
pub fn shell(cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
}

pub fn title(words: SharedString, size: f32) -> moru_ui::Text {
    text(words).style(Type {
        tracking: -0.02,
        ..Type::of(size, 640, 22.)
    })
}

/// What it is a list of, how many there are once that is known, and where one is looked for.
pub fn head(
    name: SharedString,
    number: Option<usize>,
    hint: Option<SharedString>,
    search: &Entity<Field>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let small = Type::of(13., 500, 18.);
    let width = if Room::of(window).is_compact() {
        180.
    } else {
        220.
    };
    let hint = hint.map(|hint| {
        let hint = text(hint).style(small).ellipsis().color(p.fg_muted);
        div().min_w_0().child(hint)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(46.))
        .px(px(14.))
        .py(px(7.))
        .bg(p.bg_deep)
        .border_b_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(title(name, 16.))
                .children(number.map(|number| {
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(p.surface_2)
                        .child(text(count(number)).style(small).tabular().color(p.fg_2))
                }))
                .children(hint),
        )
        .child(div().flex_none().w(px(width)).child(search.clone()))
}

/// How high a row of this height is in this window, with the line under it.
pub fn height(usual: f32, short: f32, window: &Window) -> f32 {
    if is_short(window) { short } else { usual }
}

/// A row, which lights up under the pointer as a whole.
pub fn row(key: &SharedString, height: f32, sides: f32, cx: &App) -> Stateful<Div> {
    let p = cx.colors();
    let over = p.surface_2;
    div()
        .id(SharedString::from(format!("row-{key}")))
        .flex()
        .items_center()
        .w_full()
        .h(px(height))
        .px(px(sides))
        .border_b_1()
        .border_color(p.line_soft)
        .hover(move |row| row.bg(over))
}

/// Where a row was that is gone, for as long as somebody looks at the list.
pub fn gap(height: f32, cx: &App) -> Div {
    let line = cx.colors().line_soft;
    div().w_full().h(px(height)).border_b_1().border_color(line)
}

/// The picture of what was translated, or how its name begins.
pub fn mark(pack: &Pack, cx: &App) -> Div {
    const SIDE: f32 = 29.;
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(SIDE))
        .rounded(px(6.));
    if let Some(path) = &pack.icon {
        return mark.child(picture(path.clone()).round(6.).size(px(SIDE)));
    }
    let p = cx.colors();
    let mark = mark.bg(p.bg_deep);
    if pack.map {
        return mark.child(icon(Icon::Map, 16., p.fg_2));
    }
    let letters: String = pack.name.chars().take(2).collect();
    mark.child(text(letters).size(13.).color(p.fg_2))
}

/// What something is called, and in a smaller line what there is to know of it.
pub fn named(name: SharedString, about: SharedString, cx: &App) -> Div {
    let name = text(name).style(Type {
        tracking: -0.012,
        ..Type::of(15., 590, 20.)
    });
    let about = text(about).style(Type::of(13., 400, 18.)).tabular();
    div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .min_w_0()
        .child(name.ellipsis().color(cx.colors().fg))
        .child(about.ellipsis().color(cx.colors().fg_muted))
}

/// How far something is, on a line of its own.
pub fn rail(done: f32, color: gpui::Hsla, cx: &App) -> Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(cx.colors().bg_deep)
        .child(
            div()
                .h_full()
                .w(relative(done.clamp(0., 1.)))
                .rounded_full()
                .bg(color),
        )
}

/// Instead of the rows as long as nobody knows them.
pub fn waiting() -> Div {
    div()
        .flex()
        .justify_center()
        .pt(px(60.))
        .child(waits("rows-come"))
}

/// Instead of the rows, where none is called what was looked for. `clear` stops looking.
pub fn nothing(
    search: &Entity<Field>,
    is_first: bool,
    clear: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> Div {
    let asked = search.read(cx).words().trim().to_owned();
    let clear = button("clear", common::CLEAR_SEARCH.say(cx))
        .icon(Icon::X)
        .on_click(clear);
    let above = window.viewport_size().height * 0.11;
    div().pt(above).child(
        blank("nothing", Icon::Search, common::no_such_name(&asked, cx))
            .action(match is_first {
                true => clear.primary(),
                false => clear,
            })
            .in_middle(),
    )
}

/// The one thing to do where there is nothing yet: to the packs, where a translation begins.
pub fn to_packs(cx: &App) -> Button {
    button("to-packs", words::SEE_PACKS.say(cx))
        .icon(Icon::Grid)
        .primary()
}

/// A word that does something beside the button of a row.
pub fn beside(id: SharedString, words: SharedString, sign: Icon, bare: bool) -> Button {
    let word = button(id, words).link().lettering(13.).sides(0.);
    match bare {
        true => word,
        false => word.icon(sign),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(names: &[&'static str]) -> Vec<(usize, SharedString, SharedString)> {
        let row = |(at, name): (usize, &&'static str)| (at, (*name).into(), (*name).into());
        names.iter().enumerate().map(row).collect()
    }

    fn shown(order: &Order, wanted: &str) -> Vec<String> {
        let name = |slot: &Slot| match slot.at {
            Some(at) => format!("{}{at}", slot.key),
            None => "-".to_owned(),
        };
        order.with(wanted).map(name).collect()
    }

    #[test]
    fn no_row_moves_while_somebody_looks() {
        let mut order = Order::default();
        order.follow(rows(&["Create", "Drehmal", "Exile"]));
        // The second one is gone, the last one comes first by now, and there is a new one.
        order.follow(rows(&["Exile", "Astral", "Create"]));
        assert_eq!(shown(&order, ""), ["Create2", "-", "Exile0", "Astral1"]);
        assert_eq!(order.len(), 3);
        // Also among those that were looked for.
        assert_eq!(shown(&order, "e"), ["Create2", "-", "Exile0"]);
        // Brought back, it stands where it stood.
        order.follow(rows(&["Exile", "Astral", "Create", "Drehmal"]));
        assert_eq!(
            shown(&order, ""),
            ["Create2", "Drehmal3", "Exile0", "Astral1"]
        );
    }

    #[test]
    fn what_goes_by_another_key_stays_in_its_place() {
        let mut order = Order::default();
        order.follow(rows(&["a", "b"]));
        order.call("a", "c".into());
        order.follow(rows(&["b", "c"]));
        assert_eq!(shown(&order, ""), ["c1", "b0"]);
        assert!(!order.has("a"));
        // One that is there already keeps its own.
        order.call("b", "c".into());
        assert!(order.has("b"));
    }
}
