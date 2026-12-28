//! The fonts of a map that lack letters of its translation. The game's letters stand in for those, unless somebody would
//! rather have the boxes that the game draws in their place.

use std::{collections::HashMap, sync::Arc};

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton, ParentElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Language, words::language};
use moru_ui::{Colors, Icon, Mood, Type, button, icon, icon_button, pill, text, toggle};

use super::{
    Cx, Reviewing,
    index::{Ix, Sheet},
    parts, words as say,
};
use crate::{
    data::{
        Act, Letters,
        look::{Found, Look},
        review::{Font, Review},
    },
    figures::count,
    words::counted,
};

const TOLD: Type = Type {
    size: 14.,
    weight: 610,
    leading: 1.4,
    ..Type::BODY
};
const ABOUT: Type = Type {
    size: 13.,
    leading: 1.45,
    ..Type::BODY
};
/// Beside the boards, with what is around it.
const SIDES: f32 = 20.;

#[derive(Default)]
pub struct Fonts {
    /// What it was gathered from.
    from: Option<(Arc<[Font]>, Arc<Sheet>)>,
    /// How often lines had begun to look another way when that was asked for last.
    looks: u64,
    of: HashMap<Ix, usize>,
    /// The lines the game draws boxes in.
    boxed: Vec<Ix>,
    /// A line is seen in the game's letters for as long as the button for that is held.
    comparing: bool,
    /// What the map calls the font is shown.
    is_named: bool,
}

impl Fonts {
    /// Lines look another way since this was asked for last.
    pub fn is_behind(&mut self, review: &Review) -> bool {
        std::mem::replace(&mut self.looks, review.looks) != review.looks
    }

    /// Which state of the fonts a line is seen in.
    pub fn state(&self) -> u64 {
        self.looks
    }

    /// Whether the game draws boxes for letters of this line.
    pub fn has_boxes(&self, ix: Ix) -> bool {
        self.boxed.binary_search(&ix).is_ok()
    }

    pub fn close(&mut self) {
        (self.comparing, self.is_named) = (false, false);
    }
}

/// Where a list of `many` goes on from `here`, which is one of them or stands before the one it names.
fn next_of(many: usize, here: Option<Result<usize, usize>>, back: bool) -> usize {
    match (here, back) {
        (None, false) => 0,
        (None, true) => many - 1,
        (Some(Ok(at)), false) => (at + 1) % many,
        (Some(Err(at)), false) => at % many,
        (Some(Ok(at) | Err(at)), true) => (at + many - 1) % many,
    }
}

impl Reviewing {
    /// Takes in which fonts lack letters now.
    pub(super) fn follow_fonts(&mut self, review: &Review) {
        let Some(lines) = &self.lines else {
            return self.fonts.from = None;
        };
        let known = |(fonts, of): &(Arc<[Font]>, _)| {
            Arc::ptr_eq(fonts, &review.fonts) && Arc::ptr_eq(of, lines)
        };
        if self.fonts.from.as_ref().is_some_and(known) {
            return;
        }
        let fonts = &mut self.fonts;
        fonts.from = Some((review.fonts.clone(), lines.clone()));
        fonts.of.clear();
        fonts.boxed.clear();
        for (at, font) in review.fonts.iter().enumerate() {
            for ix in font.rows.iter().filter_map(|row| lines.find(row)) {
                // One with boxes is the one to know of.
                if !font.filled || !fonts.of.contains_key(&ix) {
                    fonts.of.insert(ix, at);
                }
                if !font.filled {
                    fonts.boxed.push(ix);
                }
            }
        }
        fonts.boxed.sort_unstable();
        fonts.boxed.dedup();
    }

    /// To the next line with boxes in it, or the one before.
    pub(super) fn go_to_boxed(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let boxed = &self.fonts.boxed;
        if boxed.is_empty() {
            return;
        }
        let here = self.table.here().map(|ix| boxed.binary_search(&ix));
        let to = boxed[next_of(boxed.len(), here, back)];
        self.open_row(to, window, cx)
    }

    /// How the line that is open looks in the game's letters, while that is held.
    pub(super) fn compared(&self, ix: Ix, cx: &App) -> Option<Arc<Found>> {
        let lines = self.lines.as_ref();
        let lines = lines.filter(|_| self.fonts.comparing && self.fonts.has_boxes(ix))?;
        let look = &lines.row(ix).id;
        match (self.desk.read(cx)).look(&self.pack, look, Letters::Games) {
            Look::Ready { found, .. } => Some(found),
            _ => None,
        }
    }

    #[cfg(feature = "shots")]
    pub(super) fn pose_compared(&mut self, on: bool, cx: &mut Context<Self>) {
        self.compare(on, cx)
    }

    fn compare(&mut self, on: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.fonts.comparing, on) != on {
            cx.notify()
        }
    }
}

/// How wide it is beside the boards.
pub fn width(cx: &App) -> f32 {
    match language(cx) {
        Language::Korean => 330.,
        _ => 376.,
    }
}

/// What there is to know of the font a line lacks letters in, and to do about it.
pub fn panel(screen: &Reviewing, ix: Ix, cx: &mut Cx) -> Option<gpui::Div> {
    let review = screen.review(cx)?;
    let font = review.fonts.get(*screen.fonts.of.get(&ix)?)?;
    let is_korean = *review.languages.1 == *"ko_kr";
    let words = match (font.filled, is_korean) {
        (true, true) => say::KOREAN_FILLED,
        (true, false) => say::LETTERS_FILLED,
        (false, true) => say::KOREAN_BOXED,
        (false, false) => say::LETTERS_BOXED,
    };
    let p = cx.colors();
    let (mark, color) = match font.filled {
        true => (Icon::Check, p.ok),
        false => (Icon::Alert, p.warn),
    };
    let (fg, muted) = (p.fg, p.fg_muted);
    let named = screen.fonts.is_named;
    let about = icon_button("font-name", Icon::Info, say::FONT_NAME.say(cx))
        .small()
        .on_click(cx.listener(|review, _, _, cx| {
            review.fonts.is_named = !review.fonts.is_named;
            cx.notify()
        }));
    let told = div()
        .flex()
        .items_start()
        .gap(px(7.))
        .child(div().flex_none().mt(px(2.)).child(icon(mark, 16., color)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(words.say(cx)).style(TOLD).balanced().color(fg)),
        )
        .child(div().flex_none().child(about));
    let name = named.then(|| div().pl(px(23.)).child(parts::key_name(&font.id, muted)));
    let (id, on) = (font.id.clone(), font.filled);
    let rows = match on {
        true => say::FILLED_LINES,
        false => say::FILLS_LINES,
    };
    let fill = font.fills.then(|| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .child(text(say::FILL_LETTERS.say(cx)).style(TOLD).wrap().color(fg))
                    .child(
                        text(counted(rows, "n", font.rows.len(), cx))
                            .style(ABOUT)
                            .tabular()
                            .wrap()
                            .color(muted),
                    ),
            )
            .child(
                toggle("fill-letters", say::FILL_LETTERS.say(cx), on).on_click(cx.listener(
                    move |review, _, _, cx| {
                        review.fonts.comparing = false;
                        review.act(Act::FillFont(id.clone(), !on), cx)
                    },
                )),
            )
    });
    let compare = (!on).then(|| held(cx));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(13.))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(told)
                    .children(name),
            )
            .children(fill)
            .children(compare),
    )
}

/// The same beside the boards, with a line between.
pub fn aside(panel: gpui::Div, cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(width(cx)))
        .py(px(16.))
        .child(
            panel
                .flex_1()
                .px(px(SIDES))
                .py(px(6.))
                .border_l_1()
                .border_color(cx.colors().line),
        )
}

/// Shows the line in the game's letters for as long as it is held, by the pointer or the space bar.
fn held(cx: &mut Cx) -> gpui::Div {
    div()
        .flex()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|review, _, _, cx| review.compare(true, cx)),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|review, _, _, cx| review.compare(false, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|review, _, _, cx| review.compare(false, cx)),
        )
        .on_key_down(cx.listener(|review, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "space" {
                review.compare(true, cx)
            }
        }))
        .on_key_up(cx.listener(|review, event: &KeyUpEvent, _, cx| {
            if event.keystroke.key == "space" {
                review.compare(false, cx)
            }
        }))
        .child(
            button("compare-font", say::COMPARE_FONT.say(cx))
                .small()
                .icon(Icon::Eye)
                .keys("Space"),
        )
}

/// What stands beside the name of a board that is seen in the game's letters: the game doesn't have it so.
pub fn compared_mark(cx: &App) -> gpui::Div {
    let warn = cx.colors().warn;
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(pill(say::COMPARING.say(cx), Mood::Warn))
        .child(
            text(say::SHOWS_BOXES.say(cx))
                .size(13.)
                .weight(560)
                .color(warn),
        )
}

/// To the lines with boxes, one after the other.
pub fn finder(screen: &Reviewing, cx: &mut Cx) -> Option<AnyElement> {
    let boxed = &screen.fonts.boxed;
    if boxed.is_empty() {
        return None;
    }
    let p = cx.colors();
    let (warn, fg) = (p.warn, p.fg_2);
    let at = screen
        .table
        .here()
        .and_then(|ix| boxed.binary_search(&ix).ok());
    let step = |id: &'static str, mark: Icon, word: moru_frame::Word, back: bool, cx: &mut Cx| {
        icon_button(id, mark, word.say(cx)).small().on_click(
            cx.listener(move |review, _, window, cx| review.go_to_boxed(back, window, cx)),
        )
    };
    let many = count(boxed.len());
    let number = match at {
        Some(at) => format!("{} / {many}", count(at + 1)),
        None => many,
    };
    let number = text(number)
        .style(Type::SMALL)
        .semibold()
        .tabular()
        .color(fg);
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(4.))
            .child(icon(Icon::Alert, 15., warn))
            .child(
                text(say::LACKING.say(cx))
                    .style(Type::SMALL)
                    .semibold()
                    .color(warn),
            )
            .when(at.is_some(), |finder| {
                finder.child(step(
                    "boxed-before",
                    Icon::ChevronLeft,
                    say::LACKING_BEFORE,
                    true,
                    cx,
                ))
            })
            .child(number)
            .child(step(
                "boxed-after",
                Icon::ChevronRight,
                say::LACKING_AFTER,
                false,
                cx,
            ))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_with_boxes_are_gone_through_in_a_circle() {
        for (here, back, to) in [
            (None, false, 0),
            (None, true, 2),
            (Some(Ok(0)), false, 1),
            (Some(Ok(2)), false, 0),
            (Some(Ok(0)), true, 2),
            // From between two of them.
            (Some(Err(1)), false, 1),
            (Some(Err(1)), true, 0),
            (Some(Err(3)), false, 0),
            (Some(Err(0)), true, 2),
        ] {
            assert_eq!(next_of(3, here, back), to, "{here:?} {back}");
        }
    }
}
