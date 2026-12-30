//! The picture of a game's screen with its lines marked, and twice as large around the one that is selected.

use gpui::{
    AnyElement, App, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Size, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, size,
};
use moru_ui::{Colors, Palette, Type, fitted, hex, hexa, picture, text};

use super::CheckScreen;
use crate::data::{Line, LineState, Look, Screen};

/// What is fine, and what has been put right, is marked the same in dark and light.
const GOOD: u32 = 0xa6c875;

/// Where a transformed picture stays in place, in percent, as far in as the marks near its edges need.
pub fn origin(line: &Line) -> (f32, f32) {
    let [x, y, width, height] = line.place;
    (
        (x + width / 2.).clamp(12., 88.),
        (y + height / 2.).clamp(14., 86.),
    )
}

struct Mark {
    line: Line,
    selected: bool,
    /// The corrected words stand in its place.
    applied: bool,
    side: bool,
}

/// `.c-canvas-stage`
pub fn canvas(
    screen: &CheckScreen,
    shown: &Screen,
    selected: &Line,
    cx: &mut gpui::Context<CheckScreen>,
) -> impl IntoElement + use<> {
    let after = screen.shows_after();
    let mut marks: Vec<Mark> = shown
        .lines
        .iter()
        .map(|line| Mark {
            selected: line.id == selected.id,
            applied: after && line.state == LineState::Fixed,
            // Above the topmost lines there is no room for the number.
            side: line.place[1] < 5.,
            line: line.clone(),
        })
        .collect();
    // Two lines that touch: the lower one's number would cover the upper one.
    for ix in 1..marks.len() {
        let (above, below) = (marks[ix - 1].line.place, marks[ix].line.place);
        let gap = below[1] - (above[1] + above[3]);
        marks[ix].side |= (-1. ..1.).contains(&gap)
            && below[0] < above[0] + above[2]
            && above[0] < below[0] + below[2];
    }
    marks.sort_by_key(|mark| mark.selected);
    let (image, view) = (shown.picture.clone(), cx.entity());
    let zoom = screen.zoom();
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .items_center()
        .justify_center()
        .p(px(4.))
        .rounded_b(px(7.))
        .bg(hex(0x0d0d0c))
        .child(
            fitted(move |room, window, cx| {
                // As tall as there is room, never wider than there is.
                let width = (room.height * (16. / 9.)).min(room.width);
                let frame = size(width, room.height);
                let (scale, (across, down)) = zoom.now(window, cx);
                let drawing = Drawing {
                    whole: frame.map(|side| side * scale),
                    scale,
                    wide: f32::from(window.viewport_size().width),
                    p: cx.colors(),
                };
                let drawn = div()
                    .absolute()
                    .left(frame.width * (across / 100.) * (1. - scale))
                    .top(frame.height * (down / 100.) * (1. - scale))
                    .w(drawing.whole.width)
                    .h(drawing.whole.height)
                    .child(
                        picture(image)
                            .made_for(frame.map(|side| side * zoom.goal()))
                            .size_full(),
                    )
                    .children(marks.into_iter().map(|mark| drawing.mark(&view, mark)));
                div()
                    .size_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(width)
                            .h_full()
                            .overflow_hidden()
                            .child(drawn),
                    )
                    .into_any_element()
            })
            .size_full(),
        )
}

/// The picture as large as it is just now. What lies on it grows with it.
struct Drawing {
    whole: Size<Pixels>,
    scale: f32,
    /// How wide the window is, which decides how large the new words are.
    wide: f32,
    p: &'static Palette,
}

impl Drawing {
    fn at(&self, value: f32) -> Pixels {
        px(value * self.scale)
    }

    /// `.c-bbox`: a line in the picture, with its number and, when it is put right, its new words.
    fn mark(&self, view: &Entity<CheckScreen>, mark: Mark) -> AnyElement {
        let (line, whole) = (&mark.line, self.whole);
        let (color, ground): (Hsla, Hsla) = match (mark.applied, line.look) {
            (true, _) => (hex(GOOD), moru_ui::clear()),
            (false, Look::Warn) => (self.p.warn, hexa(0xe3b86a, 0.14)),
            (false, Look::Danger) => (self.p.danger, hexa(0xe3876f, 0.16)),
            (false, Look::Ok) => (hexa(GOOD, 0.7), hexa(GOOD, 0.08)),
        };
        let border = if mark.selected { 2.5 } else { 1.5 };
        let [x, y, width, height] = line.place.map(|share| share / 100.);
        let (click, id) = (view.clone(), line.id.clone());
        div()
            .id(SharedString::from(format!("mark-{}", line.id)))
            .absolute()
            .left(whole.width * x)
            .top(whole.height * y)
            .w(whole.width * width)
            .h(whole.height * height)
            .cursor_pointer()
            .on_click(move |_, _, cx: &mut App| {
                click.update(cx, |screen, cx| screen.select(id.clone(), cx))
            })
            // The ring that sets the selected one off from what is behind it.
            .when(mark.selected, |element| {
                element.child(
                    div()
                        .absolute()
                        .inset(self.at(-2.))
                        .rounded(self.at(4.))
                        .border(self.at(2.))
                        .border_color(hexa(0x141311, 0.85)),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(self.at(2.))
                    .bg(ground)
                    .border(self.at(border))
                    .border_color(color),
            )
            .when(mark.applied, |element| {
                element.child(self.new_words(line, border))
            })
            .child(self.number(&mark, border))
            .into_any_element()
    }

    /// `.c-bbox-num`
    fn number(&self, mark: &Mark, border: f32) -> impl IntoElement + use<> {
        let (ground, ink) = match (mark.applied, mark.line.look) {
            (true, _) | (false, Look::Ok) => (hex(GOOD), hex(0x1b2410)),
            (false, Look::Warn) => (self.p.warn, hex(0x1b1915)),
            (false, Look::Danger) => (self.p.danger, hex(0x1b1412)),
        };
        let (left, top) = if mark.side { (-17., 0.) } else { (-2., -15.) };
        div()
            .absolute()
            .left(self.at(border + left))
            .top(self.at(border + top))
            .min_w(self.at(15.))
            .h(self.at(15.))
            .px(self.at(3.))
            .flex()
            .justify_center()
            .rounded(self.at(3.))
            .bg(ground)
            .child(
                text(mark.line.number.to_string())
                    .size(9.5)
                    .bold()
                    .leading(15. / 9.5)
                    .scaled(self.scale)
                    .color(ink),
            )
    }

    /// `.c-bbox-replace`: the new words, in the game's letters and on the colour the old ones stood on.
    fn new_words(&self, line: &Line, border: f32) -> impl IntoElement + use<> {
        let long = line.place[3] > 5.5;
        let words = text(line.after.clone())
            .style(Type::GAME)
            .color(colour(&line.ink));
        let base = div()
            .absolute()
            .inset(self.at(border))
            .overflow_hidden()
            .bg(colour(&line.ground))
            .flex();
        match long {
            true => base.items_start().px(self.at(4.)).py(self.at(3.)).child(
                div().flex_1().min_w_0().child(
                    words
                        .size((self.wide * 0.0072).clamp(7., 10.))
                        .leading(1.4)
                        .wrap()
                        .scaled(self.scale),
                ),
            ),
            false => base.items_center().px(self.at(3.)).child(
                words
                    .size((self.wide * 0.008).clamp(7.5, 11.))
                    .leading(1.15)
                    .scaled(self.scale),
            ),
        }
    }
}

/// `#rrggbb` as the data has it.
fn colour(hash: &str) -> Hsla {
    hex(u32::from_str_radix(hash.trim_start_matches('#'), 16).unwrap_or(0))
}
