//! The packs that were found, two beside each other. For the keyboard they are one stop: arrows go from pack to pack, Enter
//! to the button that gets the one they are at.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role,
    canvas, div, point, prelude::FluentBuilder, px, size,
};
use moru_frame::Desk;
use moru_ui::{Colors, Picture, Room, Type, art, picture, rows, scrim_bottom, text};

use crate::{
    Browse,
    data::{Act, Found, Pack, Source},
    words,
};

const COLUMNS: usize = 2;
const GAP: f32 = 12.;

/// How the packs stand in a window.
#[derive(Clone, Copy)]
struct Shape {
    /// How high their pictures are.
    art: f32,
    /// What is under a picture is so far from the sides.
    sides: f32,
    lines: usize,
}

impl Shape {
    fn new(room: Room, packs: usize) -> Self {
        let (art, sides) = match room.is_compact() {
            true => (100., 8.),
            false => (138., 13.),
        };
        Self {
            art,
            sides,
            lines: packs.div_ceil(COLUMNS),
        }
    }

    /// Under its picture each has its name and a line of facts.
    fn height(&self) -> f32 {
        self.art + 85.
    }

    fn below(&self, line: usize) -> f32 {
        if line + 1 < self.lines { GAP } else { 0. }
    }
}

/// Where a key goes from `at`, among `count` packs in lines of `columns`, of which `seen` lines are in sight.
fn step(key: &str, at: usize, count: usize, columns: usize, seen: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let down = |by: usize| match at + by <= last {
        true => at + by,
        // The last line may end before the one above it does.
        false if at / columns < last / columns => last,
        false => at,
    };
    let up = |by: usize| at.checked_sub(by).unwrap_or(at % columns);
    Some(match key {
        "left" => at.saturating_sub(1),
        "right" => (at + 1).min(last),
        "up" => up(columns),
        "down" => down(columns),
        "pageup" => up(columns * seen),
        "pagedown" => down(columns * seen),
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

impl Browse {
    pub(crate) fn grid(
        &mut self,
        found: Arc<Found>,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shape = Shape::new(Room::of(window), found.packs.len());
        let ringed = self.grid.is_focused(window) && window.last_input_was_keyboard();
        if ringed && !self.was_ringed {
            self.reveal.set(true);
        }
        self.was_ringed = ringed;

        let list = {
            let (found, browse, asked_at) = (found.clone(), cx.entity(), self.asked_at.clone());
            let desk = self.desk.clone();
            rows(
                "packs",
                shape.lines,
                found.packs.len() as u64,
                move |line| px(shape.height() + shape.below(line)),
                move |line, _, cx| {
                    let there = found.packs.len();
                    if line + 1 == shape.lines && there < found.total && asked_at.get() != there {
                        asked_at.set(there);
                        let browse = browse.clone();
                        cx.defer(move |cx| {
                            browse.update(cx, |browse, cx| browse.act(Act::More, cx))
                        });
                    }
                    let start = line * COLUMNS;
                    let cells = (start..start + COLUMNS).map(|ix| {
                        let cell = div().flex_1().min_w_0().flex();
                        match found.packs.get(ix) {
                            Some(pack) => {
                                let here = ix == at;
                                let standing = Standing {
                                    picked: here,
                                    ringed: here && ringed,
                                };
                                cell.child(card(&browse, &desk, pack, standing, shape, cx))
                            }
                            None => cell,
                        }
                    });
                    let cells: Vec<_> = cells.collect();
                    div()
                        .flex()
                        .gap(px(GAP))
                        .pb(px(shape.below(line)))
                        .children(cells)
                        .into_any_element()
                },
            )
        };

        // The pack the keys are at may be far outside of what is drawn.
        let reveal = self.reveal.clone();
        let mark = canvas(
            move |bounds, window, _| {
                if !reveal.take() {
                    return;
                }
                let above = (at / COLUMNS) as f32 * (shape.height() + GAP);
                window.request_autoscroll(Bounds {
                    origin: point(bounds.left(), bounds.top() + px(above)),
                    size: size(bounds.size.width, px(shape.height())),
                });
            },
            |_, _, _, _| {},
        );
        div()
            .id("grid")
            .relative()
            .role(Role::ListBox)
            .aria_label(moru_frame::words::BROWSE.say(cx))
            .track_focus(&self.grid.clone().tab_stop(true))
            .on_key_down(
                cx.listener(move |browse, event: &KeyDownEvent, window, cx| {
                    let stroke = &event.keystroke;
                    if stroke.modifiers.modified() {
                        return;
                    }
                    if matches!(stroke.key.as_str(), "enter" | "space") {
                        window.focus_next(cx);
                        cx.stop_propagation();
                        return;
                    }
                    let high = f32::from(window.viewport_size().height) - shape.art;
                    let seen = (high / (shape.height() + GAP)).max(1.) as usize;
                    let to = step(&stroke.key, at, found.packs.len(), COLUMNS, seen);
                    if let Some(to) = to {
                        browse.pick(found.packs[to].id.clone(), cx);
                        browse.reveal.set(true);
                        cx.notify();
                        cx.stop_propagation();
                    }
                }),
            )
            .child(list)
            .child(mark.absolute().inset_0())
            .into_any_element()
    }
}

/// What one sees of a pack first: the picture its maker has put up, or else its icon.
pub fn front(
    source: &dyn Source,
    pack: &Pack,
    shape: impl FnOnce(Picture) -> Picture,
) -> Option<AnyElement> {
    if let Some(art) = &pack.art {
        let art = shape(picture(source.picture(art)?));
        return Some(art.size_full().into_any_element());
    }
    let icon = source.picture(pack.icon.as_ref()?)?;
    let icon = picture(icon).round(10.).size(px(56.));
    let ground = div().flex().size_full().items_center().justify_center();
    Some(ground.child(icon).into_any_element())
}

#[derive(Clone, Copy)]
struct Standing {
    /// The one that is shown beside the others.
    picked: bool,
    ringed: bool,
}

fn card(
    browse: &Entity<Browse>,
    desk: &Entity<Desk<dyn Source>>,
    pack: &Pack,
    standing: Standing,
    shape: Shape,
    cx: &App,
) -> impl IntoElement + use<> {
    let (pick, id) = (browse.clone(), pack.id.clone());
    let p = cx.colors();
    let small = |words: SharedString| {
        let words = text(words).style(Type::of(13., 500, 18.)).tabular();
        words.ellipsis().color(p.fg_muted)
    };
    let cover = div()
        .relative()
        .flex_none()
        .h(px(shape.art))
        .rounded_t(px(7.))
        .bg(p.bg_deep)
        .children(front(&**desk.read(cx), pack, |art| art.round_top(7.)))
        .child(
            div()
                .absolute()
                .inset_0()
                .child(scrim_bottom().round_top(7.)),
        )
        .child(
            div()
                .absolute()
                .left(px(12.))
                .right(px(12.))
                .bottom(px(12.))
                .child(
                    text(words::runs_on(pack))
                        .style(Type::of(13., 550, 22.))
                        .ellipsis()
                        .color(art::fg()),
                ),
        );
    // The one that is looked at says more than who made it.
    let (about, is_translated) = match standing.picked {
        true => (words::size_and_version(pack), pack.is_translated),
        false => (pack.author.clone(), None),
    };
    let facts = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(shape.sides))
        .mx(px(shape.sides))
        .pt(px(8.))
        .border_t_1()
        .border_color(p.line)
        .child(div().min_w_0().child(small(about)))
        .children(is_translated.map(|is_translated| {
            let has = words::translated(is_translated).say(cx);
            div().flex_none().child(small(has))
        }));
    // An edge of its own around the card, so that nothing moves for it.
    let around = |off: f32, width: f32| {
        div()
            .absolute()
            .inset(px(-off))
            .rounded(px(7. + off))
            .border(px(width))
            .border_color(p.cream)
    };
    div()
        .id(pack.id.clone())
        .role(Role::ListBoxOption)
        .aria_label(pack.name.clone())
        .aria_selected(standing.picked)
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            pick.update(cx, |browse, cx| {
                window.focus(&browse.grid, cx);
                browse.pick(id.clone(), cx)
            })
        })
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(10.))
        .pb(px(14.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .map(|card| match standing.picked {
            true => card.border_color(p.cream),
            false => card
                .border_color(p.line)
                .hover(|card| card.border_color(p.line_strong)),
        })
        .child(cover)
        .child(
            div().mx(px(13.)).child(
                text(pack.name.clone())
                    .style(Type::of(16., 620, 22.))
                    .ellipsis()
                    .color(p.fg),
            ),
        )
        .child(facts)
        .when(standing.picked, |card| card.child(around(2., 1.)))
        .when(standing.ringed, |card| card.child(around(5., 2.)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_go_from_pack_to_pack() {
        // Three lines: 0 1, 2 3, 4.
        let step = |key, at| step(key, at, 5, 2, 2);
        assert_eq!(step("right", 0), Some(1));
        assert_eq!(step("down", 1), Some(3));
        assert_eq!(step("down", 3), Some(4));
        assert_eq!(step("down", 4), Some(4));
        assert_eq!(step("up", 1), Some(1));
        assert_eq!(step("pagedown", 1), Some(4));
        assert_eq!(step("pageup", 3), Some(1));
        assert_eq!(step("end", 0), Some(4));
        assert_eq!(step("x", 0), None);
        assert_eq!(super::step("down", 0, 0, 2, 2), None);
    }
}
