//! All packs, as many beside each other as there is room for, and all in the same place on both sides.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    point, px, size,
};
use moru_frame::{Side, margin_of_packs, words as common};
use moru_ui::{Icon, blank, button, is_short, rows};

use crate::{
    Home,
    card::{Held, INSET, MORE, Seen, card},
    data::{Act, CardSize, Library},
    menu::Of,
};

/// Between two cards, and between two lines of them.
const BESIDE: f32 = 14.;
const BELOW: f32 = 16.;

/// How cards are drawn where they stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub width: f32,
    pub cover: f32,
    pub side: Side,
}

impl Look {
    /// A line of a name, and the one below the name.
    pub const NAME: f32 = 20.;
    pub const LINE: f32 = 18.;

    /// All are as high as one whose name takes two lines, so that every line of them is.
    pub fn height(&self) -> f32 {
        self.cover + 7. + Self::NAME * 2. + 2. + Self::LINE
    }
}

/// How close what stands above the packs is to each other, from the most room to the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Wide,
    Snug,
    Tight,
    /// The orders are behind a button.
    Narrow,
    /// Buttons that have an icon have no words, and the pack above all others says what it says below its name.
    Slim,
    Bare,
    Least,
}

impl Fit {
    fn of(whole: f32) -> Self {
        match whole {
            ..370. => Self::Least,
            ..485. => Self::Bare,
            ..680. => Self::Slim,
            ..820. => Self::Narrow,
            ..980. => Self::Tight,
            ..1130. => Self::Snug,
            _ => Self::Wide,
        }
    }
}

/// How everything stands in the room there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// Above it, and below it.
    pub top: f32,
    pub bottom: f32,
    /// How high the line with the lead is, and the one with the tools.
    pub line: f32,
    /// At its left and at its right.
    pub sides: f32,
    /// How wide it is without them.
    pub whole: f32,
    pub fit: Fit,
    pub columns: usize,
    pub look: Look,
    /// Pixels of the screen for one of the window's.
    scale: f32,
}

impl Laid {
    /// `room`: how wide the screen is. How many packs there are makes no difference.
    pub fn of(side: Side, size: CardSize, room: f32, is_short: bool, scale: f32) -> Self {
        let (top, bottom, line) = match is_short {
            true => (8., 8., 50.),
            false => (12., 22., 56.),
        };
        let sides = margin_of_packs(room);
        let whole = room - sides * 2.;
        let (least, most) = size.limits();
        let columns = ((whole + BESIDE) / (least + BESIDE)) as usize;
        let columns = columns.clamp(1, most);
        let width = (whole + BESIDE) / columns as f32 - BESIDE;
        Self {
            top,
            bottom,
            line,
            sides,
            whole,
            fit: Fit::of(whole),
            columns,
            look: Look {
                width,
                cover: sharp(width / 1.6, scale),
                side,
            },
            scale,
        }
    }

    /// Where a card begins and ends, on whole pixels of the screen: the first and the last one end where everything else does.
    fn column(&self, ix: usize) -> (f32, f32) {
        let left = ix as f32 * (self.look.width + BESIDE);
        let right = match ix + 1 == self.columns {
            true => self.whole,
            false => left + self.look.width,
        };
        let [left, right] = [left, right].map(|at| sharp(at, self.scale));
        (left, right - left)
    }

    fn row(&self) -> f32 {
        self.look.height() + BELOW
    }

    /// Where the packs begin on what scrolls.
    fn above(&self) -> f32 {
        self.top + self.line * 2.
    }

    /// Where on it the line begins that this one of them is in.
    pub(crate) fn top_of(&self, place: usize) -> f32 {
        self.above() + (place / self.columns) as f32 * self.row()
    }

    /// How high all of it is with so many packs.
    fn height(&self, count: usize) -> f32 {
        let lines = count.div_ceil(self.columns) as f32;
        self.above() + lines * self.row() - BELOW + self.bottom
    }
}

fn sharp(at: f32, scale: f32) -> f32 {
    (at * scale).round() / scale
}

pub fn grid(
    home: &Home,
    library: &Arc<Library>,
    laid: &Laid,
    window: &Window,
    cx: &mut Context<Home>,
) -> AnyElement {
    if home.found.is_empty() {
        return nothing_found(home, window, cx).into_any_element();
    }
    let (view, found, library, laid) = (cx.entity(), home.found.clone(), library.clone(), *laid);
    let open = home.menu.as_ref().map(|menu| menu.of.clone());
    let by_keys = home.has_ring(window);
    let (chosen, over) = (home.chosen.clone(), home.over.clone());
    let faces = home.faces.clone();
    let count = found.len().div_ceil(laid.columns);
    let high = move |line: usize| match line + 1 == count {
        true => px(laid.look.height()),
        false => px(laid.row()),
    };
    let lines = rows(
        "packs",
        count,
        // The number of a line stands for other packs once these have changed.
        home.revision,
        high,
        move |line, window, cx| {
            let first = line * laid.columns;
            let cards = (0..laid.columns).filter_map(|column| {
                // The place of one that is gone stays empty.
                let pack = &library.packs[(*found.get(first + column)?)?];
                let key = pack.key();
                let held = match &open {
                    Some(Of::Pack(of)) if of == key => Held::Opened,
                    // The pointer is on its way through a menu.
                    Some(_) => Held::Alone,
                    None if by_keys && *key == chosen => Held::Shown,
                    None if !by_keys && over.as_ref() == Some(key) => Held::Shown,
                    None => Held::Alone,
                };
                let (left, width) = laid.column(column);
                let face = faces.get(key);
                let seen = Seen { face, held };
                let look = Look { width, ..laid.look };
                Some(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(left))
                        .w(px(width))
                        .child(card(&view, pack, &library, seen, &look, window, cx)),
                )
            });
            let cards: Vec<_> = cards.collect();
            div()
                .relative()
                .h(high(line))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(laid.look.height()))
                        .children(cards),
                )
                .into_any_element()
        },
    );
    div()
        .id("cards")
        .role(Role::ListBox)
        .aria_label(common::PACKS.say(cx))
        .track_focus(&home.cards)
        .child(lines)
        .into_any_element()
}

fn nothing_found(home: &Home, window: &Window, cx: &mut Context<Home>) -> impl IntoElement + use<> {
    let above = window.viewport_size().height * 0.11;
    let asked = home.search.read(cx).words().trim().to_owned();
    let clear = button("clear", common::CLEAR_SEARCH.say(cx))
        .primary()
        .icon(Icon::X)
        .on_click(cx.listener(|home, _, window, cx| home.search_nothing(window, cx)));
    div().pt(above).child(
        blank("nothing", Icon::Search, common::no_such_name(&asked, cx))
            .action(clear)
            .in_middle(),
    )
}

/// A card that stays where it is on the screen while all of them are laid out anew.
#[derive(Clone, Debug)]
pub struct Anchor {
    key: SharedString,
    /// From the upper edge of what is seen to its line.
    below: f32,
    /// How far everything was scrolled then. Once that is another, somebody has gone on to other packs.
    at: f32,
}

impl Home {
    fn laid(&self, window: &Window, cx: &App) -> Laid {
        let shell = self.shell.upgrade();
        let room = match &shell {
            Some(shell) => shell.read(cx).room(window),
            None => f32::from(window.viewport_size().width),
        };
        let scale = window.scale_factor();
        Laid::of(self.side(cx), self.size, room, is_short(window), scale)
    }

    pub(crate) fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    pub(crate) fn scroll_to(&self, at: f32) {
        self.scroll.set_offset(point(px(0.), px(-at.max(0.))));
    }

    /// Lays everything out in the room there is now. In another one the card somebody looks at stays where it is.
    pub(crate) fn lay_out(&mut self, window: &Window, cx: &mut Context<Self>) -> Laid {
        let laid = self.laid(window, cx);
        let Some(before) = self.laid.replace(laid) else {
            return laid;
        };
        // On the other side everything stands where it did.
        let side = laid.look.side;
        let look = Look {
            side,
            ..before.look
        };
        if (Laid { look, ..before }) != laid {
            self.keep_in_place(&before, &laid, window, cx);
            self.revision += 1;
            // They stand elsewhere now, under the pointer and under a menu.
            (self.over, self.menu) = (None, None);
        }
        laid
    }

    fn keep_in_place(
        &mut self,
        before: &Laid,
        laid: &Laid,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.scrolled();
        // As long as nobody has scrolled it is the same one: what makes way comes back as it was.
        let held = self
            .anchor
            .take()
            .filter(|anchor| (anchor.at - at).abs() < 1.);
        let held = held.or_else(|| {
            let place = self.looked_at(before, at, window, cx)?;
            self.anchor_at(place, before, cx)
        });
        let library = self.library(cx);
        let Some(anchor) = held else { return };
        let Some(place) = self.place_of(&anchor.key, &library) else {
            return;
        };
        let seen = f32::from(self.scroll.bounds().size.height);
        let below = anchor
            .below
            .clamp(0., (seen - laid.look.cover.min(seen / 2.)).max(0.));
        let most = (laid.height(self.found.len()) - seen).max(0.);
        let at = (laid.top_of(place) - below).clamp(0., most);
        self.scroll_to(at);
        self.anchor = Some(Anchor { at, ..anchor });
    }

    /// The one the keys are at, or else the first of those that are seen as a whole. At the very top it is nobody.
    fn looked_at(&self, laid: &Laid, at: f32, window: &Window, cx: &App) -> Option<usize> {
        if self.has_ring(window) {
            return self.place(&self.library(cx));
        }
        if at < 1. {
            return None;
        }
        let line = ((at - laid.above()) / laid.row()).ceil().max(0.) as usize;
        let first = (line * laid.columns).min(self.found.len().checked_sub(1)?);
        // The place of one that is gone is empty.
        (first..self.found.len()).find(|place| self.found[*place].is_some())
    }

    fn anchor_at(&self, place: usize, laid: &Laid, cx: &App) -> Option<Anchor> {
        let library = self.library(cx);
        let pack = library.packs.get((*self.found.get(place)?)?)?;
        let at = self.scrolled();
        Some(Anchor {
            key: pack.key().clone(),
            below: laid.top_of(place) - at,
            at,
        })
    }

    /// With Ctrl the wheel makes the cards larger or smaller, around the one it is turned over.
    pub(crate) fn turn_wheel(
        &mut self,
        wheel: &ScrollEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        /// As far as two fingers go for a step. A wheel turns further with each of its clicks.
        const STEP: f32 = 40.;
        let by = f32::from(wheel.delta.pixel_delta(px(20.), window.viewport_size()).y);
        if by * self.turned < 0. {
            self.turned = 0.;
        }
        self.turned += by;
        if self.turned.abs() < STEP {
            return;
        }
        let is_larger = std::mem::take(&mut self.turned) > 0.;
        if let Some(over) = &self.over {
            let place = self.place_of(over, &self.library(cx));
            let laid = self.laid(window, cx);
            self.anchor = place.and_then(|place| self.anchor_at(place, &laid, cx));
        }
        self.choose_size(self.size.next(is_larger), cx);
    }

    pub(crate) fn choose_size(&mut self, size: CardSize, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.size, size) != size {
            self.act(Act::Size(size), cx);
            cx.notify();
        }
    }

    /// So many lines further down, or up.
    pub fn step_down(&mut self, lines: i32, window: &Window, cx: &mut Context<Self>) {
        let columns = self.laid(window, cx).columns;
        self.step(lines * columns as i32, false, window, cx);
    }

    /// Brings the line with this place into sight.
    pub(crate) fn follow(&mut self, place: usize, window: &Window, cx: &Context<Self>) {
        const CLEAR: f32 = 6.;
        let laid = self.laid(window, cx);
        let top = laid.top_of(place);
        let seen = f32::from(self.scroll.bounds().size.height);
        // With the first line comes what stands above it.
        let above = if place < laid.columns {
            0.
        } else {
            top - CLEAR
        };
        let there = self
            .scrolled()
            .max(top + laid.look.height() + CLEAR - seen)
            .min(above);
        self.scroll_to(there);
    }

    /// Where 「···」 is on the card at this place.
    pub(crate) fn more_button(
        &self,
        place: usize,
        window: &Window,
        cx: &Context<Self>,
    ) -> Bounds<Pixels> {
        let laid = self.laid(window, cx);
        let (left, width) = laid.column(place % laid.columns);
        let left = laid.sides + left + width - INSET - MORE.0;
        let top = laid.top_of(place) + INSET;
        let origin = self.scroll.bounds().origin + self.scroll.offset();
        Bounds {
            origin: origin + point(px(left), px(top)),
            size: size(px(MORE.0), px(MORE.1)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(size: CardSize, room: f32, scale: f32) -> Laid {
        Laid::of(Side::Translate, size, room, false, scale)
    }

    #[test]
    fn cards_grow_with_the_room_there_is() {
        use CardSize::{Large, Normal, Small};
        let measures = [
            (900., [(6, 130.7), (4, 203.), (3, 275.3)]),
            (445., [(3, 128.3), (2, 199.5), (1, 413.)]),
            (1280., [(8, 139.8), (6, 191.), (5, 232.)]),
            (780., [(5, 136.8), (4, 174.5), (3, 237.3)]),
            (1920., [(10, 172.2), (7, 252.), (6, 296.3)]),
            (1420., [(9, 137.3), (7, 180.6), (6, 213.)]),
            (2560., [(10, 236.2), (7, 343.4), (6, 403.)]),
            (2060., [(10, 186.2), (7, 272.), (6, 319.7)]),
        ];
        for (room, all) in measures {
            for (size, (columns, width)) in [Small, Normal, Large].into_iter().zip(all) {
                let laid = laid(size, room, 1.);
                assert_eq!(laid.columns, columns, "{size:?} in {room}");
                assert!((laid.look.width - width).abs() < 0.06, "{size:?} in {room}");
            }
        }
    }

    /// Whatever the window, the last card ends where the line above it does, and before the room does.
    #[test]
    fn no_card_is_cut_at_its_side() {
        for scale in [1., 1.25, 1.5, 2.] {
            for room in (320..3840).step_by(7) {
                for size in CardSize::ALL {
                    let laid = laid(size, room as f32, scale);
                    let ends: Vec<_> = (0..laid.columns).map(|ix| laid.column(ix)).collect();
                    assert_eq!(ends[0].0, 0.);
                    let (left, width) = ends[laid.columns - 1];
                    assert!((left + width - sharp(laid.whole, scale)).abs() < 0.01);
                    assert!(laid.sides * 2. + left + width < room as f32 + 0.51 / scale);
                    // None is more than a pixel of the screen wider than another.
                    let widths = ends.iter().map(|(_, width)| *width);
                    let (least, most) = widths.fold((f32::MAX, 0f32), |(least, most), width| {
                        (least.min(width), most.max(width))
                    });
                    assert!(most - least < 1.01 / scale);
                }
            }
        }
    }
}
