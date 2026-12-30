//! A sign or a page of a book as it was and as it will be: beside each other where there is room for both, and what each
//! line of the translation takes of its own.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::Word;
use moru_ui::{Colors, Icon, Type, icon, text};

use super::{
    boards::{Board, is_cut},
    drawn::{drawn, frame},
    fonts, words as say,
};
use crate::{
    data::look::{Line, Piece, Shape},
    figures::count,
    words::{counted, fill},
};

/// Less than this wide, only one of the two is seen at a time.
pub const BOTH: f32 = 860.;

const fn letters(size: f32, weight: u16, leading: f32) -> Type {
    Type {
        size,
        weight,
        leading: leading / size,
        ..Type::BODY
    }
}

const CAPTION: Type = letters(15., 640, 20.);
const FIGURES: Type = Type {
    tabular: true,
    ..letters(14., 500, 18.)
};

/// How the words stand on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Whole,
    Over,
    /// In a font of the map's that nobody can measure.
    Unknown,
}

fn lines(shape: &Shape) -> &[Line] {
    match shape {
        Shape::Sign { lines, .. } | Shape::Book { lines, .. } => lines,
        _ => &[],
    }
}

/// Lines that no longer stand on the page.
fn beyond(shape: &Shape) -> &[Line] {
    match shape {
        Shape::Book { over, .. } => over,
        _ => &[],
    }
}

/// All a line takes, in the game's pixels.
fn taken(line: &Line) -> Option<f32> {
    let cut: Option<f32> = line.cut.iter().map(|piece| piece.width).sum();
    Some((line.width? + cut?).ceil())
}

fn has_words(line: &Line) -> bool {
    line.pieces
        .iter()
        .any(|piece| !piece.text.trim().is_empty())
}

pub fn fit(shape: &Shape) -> Fit {
    let lines = lines(shape);
    if !beyond(shape).is_empty() || lines.iter().any(is_cut) {
        Fit::Over
    } else if lines.iter().any(|line| taken(line).is_none()) {
        Fit::Unknown
    } else {
        Fit::Whole
    }
}

/// Whether something of the line that is `row` there has no room, or of any without one.
pub fn runs_over(shape: &Shape, row: Option<usize>) -> bool {
    let mine = |piece: &Piece| row.is_none_or(|row| piece.row.is_none_or(|of| of == row));
    let lost = lines(shape).iter().flat_map(|line| &line.cut);
    let below = beyond(shape).iter().flat_map(|line| &line.pieces);
    lost.chain(below).any(mine)
}

/// The room there is for a pair.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub width: f32,
    /// Of the boards alone.
    pub height: f32,
    /// It is what is looked at, one line after the other.
    pub large: bool,
    /// Of the width, by what stands beside all of it.
    pub taken: f32,
}

/// How a pair is laid out, all of it in the screen's pixels but the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    zoom: f32,
    /// Between the boards, and to what has no room.
    gap: f32,
    /// For what each line takes.
    figures: f32,
    /// For what has no room.
    cuts: f32,
}

impl Space {
    pub fn has_both(&self) -> bool {
        self.width >= BOTH
    }

    fn lay_out(&self, board: Board, fit: Fit, cuts: bool) -> Layout {
        let both = self.has_both();
        let page = board.is_page();
        let width = self.width - self.taken;
        let gap = match (both, page) {
            (false, false) => 10.,
            (false, true) => 14.,
            (true, false) => (width * 0.05).clamp(28., 72.),
            (true, true) => (width * 0.06).min(80.),
        };
        let figures = match (page || fit == Fit::Unknown, both) {
            (true, _) => 0.,
            (false, true) => 90.,
            (false, false) => 80.,
        };
        let cuts = match (cuts, page, both) {
            (false, ..) => 0.,
            (true, true, true) => 268.,
            (true, false, true) => 210.,
            (true, true, false) => 212.,
            (true, false, false) => 192.,
        };
        let most = match (page, both) {
            (true, true) => 2.,
            (true, false) if self.large => 1.65,
            (true, false) => 1.5,
            (false, _) if board.is_narrow() => 3.45,
            (false, true) if self.large && cuts > 0. => 3.4,
            (false, true) if self.large => 3.6,
            (false, false) if cuts > 0. => 2.4,
            (false, _) => 3.,
        };
        let boards = if both { 2. } else { 1. };
        let gaps = (boards - 1. + f32::from(u8::from(cuts > 0.))) * gap;
        let sides = if both { 40. } else { 24. };
        let free = width - sides - gaps - figures - cuts;
        let (wide, high) = board.size;
        let zoom = (free / boards / wide).min(self.height / high).min(most);
        Layout {
            zoom: zoom.max(0.5),
            gap,
            figures,
            cuts,
        }
    }
}

/// Both, or the one that is turned to, with what the lines of the translation take.
pub struct Pair<'a> {
    pub before: &'a Shape,
    pub after: Option<&'a Shape>,
    /// The translation in other letters than the game would have it in, to be held against it.
    pub compared: Option<&'a Shape>,
    /// Something of it had no room since it is being written, so the place for that stays.
    pub was_over: bool,
    /// Only one is seen, and that is the original.
    pub turned: bool,
}

impl Pair<'_> {
    fn shape(&self) -> &Shape {
        self.after.unwrap_or(self.before)
    }
}

/// `switch` turns from one to the other where only one is seen.
pub fn pair(
    of: &Pair,
    space: Space,
    switch: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> Option<gpui::Div> {
    let shape = of.shape();
    let board = Board::of(shape)?;
    let fit = fit(shape);
    let layout = space.lay_out(board, fit, fit == Fit::Over || of.was_over);
    let zoom = layout.zoom;
    let both = space.has_both();
    let shows_after = of.after.is_some() && !of.turned;
    let has_cuts = layout.cuts > 0. && (both || shows_after);
    let fg = cx.colors().fg;
    let name = |word: Word, cx: &App| text(word.say(cx)).style(CAPTION).color(fg);
    let mut switch = switch;
    let original = (both || !shows_after).then(|| {
        let own = figure(of.before, zoom, window, cx);
        let first = match both {
            true => Some(name(say::SOURCE, cx).into_any_element()),
            false => switch.take(),
        };
        column(caption(both, first, None), own)
    });
    let translated = of.after.filter(|_| both || shows_after).map(|after| {
        let after = of.compared.unwrap_or(after);
        let own = figure(after, zoom, window, cx);
        let own = match of.compared {
            Some(_) => held_against(own, cx),
            None => own,
        };
        let figures =
            (layout.figures > 0.).then(|| figures(after, board, zoom, layout.figures, cx));
        let own = div().flex().items_start().child(own).children(figures);
        let first = match both {
            true => Some(name(say::TARGET, cx).into_any_element()),
            false => switch.take(),
        };
        let mark = of.compared.map(|_| fonts::compared_mark(cx));
        let first = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .children(first)
            .children(mark);
        let lines = page_lines(after, board, cx).filter(|_| both || !has_cuts);
        column(caption(both, Some(first.into_any_element()), lines), own)
    });
    let cuts = has_cuts.then(|| without_room(shape, board, layout, both, cx));
    let row = div()
        .flex()
        .items_start()
        .justify_center()
        .gap(px(layout.gap))
        .children(original)
        .children(translated)
        .children(cuts);
    Some(match (both, board.is_page()) {
        (true, false) => row.px(px(20.)).pt(px(14.)).pb(px(16.)),
        (true, true) => row.px(px(20.)).py(px(8.)),
        (false, _) => row.px(px(12.)).pt(px(8.)).pb(px(10.)),
    })
}

fn figure(shape: &Shape, zoom: f32, window: &mut Window, cx: &mut App) -> AnyElement {
    drawn(shape.clone(), frame(shape), zoom, None, window, cx).into_any_element()
}

/// A board that isn't in the game like this.
fn held_against(board: AnyElement, cx: &App) -> AnyElement {
    let edge = div()
        .absolute()
        .inset(px(-5.))
        .border_2()
        .border_dashed()
        .border_color(cx.colors().warn);
    div().relative().child(board).child(edge).into_any_element()
}

/// What stands over a board, as high over all of them.
fn caption(both: bool, first: Option<AnyElement>, last: Option<AnyElement>) -> gpui::Div {
    let (high, below) = if both { (20., 8.) } else { (30., 7.) };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(high))
        .mb(px(below))
        .child(div().flex().children(first))
        .children(last)
}

fn column(caption: gpui::Div, own: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(caption)
        .child(own)
}

/// How many lines the words take of a page, `None` on a sign.
fn page_lines(shape: &Shape, board: Board, cx: &App) -> Option<AnyElement> {
    let Shape::Book { lines, over, .. } = shape else {
        return None;
    };
    let p = cx.colors();
    let color = if over.is_empty() { p.fg_2 } else { p.danger };
    let (all, most) = (count(lines.len() + over.len()), count(board.lines));
    let words = fill(say::LINES_OF, &[("n", &all), ("most", &most)], cx);
    let words = text(words).style(FIGURES).weight(610).color(color);
    Some(words.into_any_element())
}

/// What each line takes, at the height it stands at.
fn figures(shape: &Shape, board: Board, zoom: f32, width: f32, cx: &App) -> gpui::Div {
    let p = cx.colors();
    let lines = lines(shape).iter().take(board.lines).map(|line| {
        let words = taken(line).filter(|_| has_words(line)).map(|taken| {
            let (own, rest) = match is_cut(line) {
                true => (p.danger, p.danger),
                false => (p.fg, p.fg_muted),
            };
            text("")
                .style(FIGURES)
                .span(count(taken as usize), Some(620), Some(own))
                .span(format!(" / {}px", board.width), None, Some(rest))
        });
        div()
            .flex()
            .items_center()
            .justify_end()
            .h(px(board.pitch * zoom))
            .children(words)
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(width))
        .pt(px(board.words.1 * zoom))
        .children(lines)
}

/// The words that have no room: each beside its line on a sign, and with its number after a page.
fn without_room(
    shape: &Shape,
    board: Board,
    Layout { zoom, cuts, .. }: Layout,
    both: bool,
    cx: &App,
) -> gpui::Div {
    let p = cx.colors();
    let over = beyond(shape);
    let is_whole = fit(shape) != Fit::Over;
    let (color, words) = match (is_whole, over.len()) {
        (true, _) => (p.ok, say::FITS_NOW.say(cx)),
        (false, 0) => (p.fg_2, say::HAS_NO_ROOM.say(cx)),
        (false, more) => {
            let more = counted(say::LINES_WITHOUT_ROOM, "n", more, cx);
            (p.danger, more)
        }
    };
    let title = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .children(is_whole.then(|| icon(Icon::Check, 15., color)))
        .child(text(words).style(FIGURES).weight(600).color(color));
    let said = |line: &Line, cut: bool| -> SharedString {
        let pieces = if cut { &line.cut } else { &line.pieces };
        let words: String = pieces.iter().map(|piece| piece.text.as_ref()).collect();
        words.trim().to_owned().into()
    };
    let danger = p.danger;
    let own = match over.is_empty() {
        // At the height of the line it goes on from.
        true => div()
            .flex()
            .flex_col()
            .pt(px(board.words.1 * zoom))
            .children(lines(shape).iter().take(board.lines).map(|line| {
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .min_h(px(board.pitch * zoom))
                    .when(is_cut(line), |row| {
                        let words = text(said(line, true)).style(FIGURES).leading(1.15);
                        row.child(div().min_w_0().child(words.wrap().color(danger)))
                    })
            }))
            .into_any_element(),
        false => {
            let rows = over.iter().enumerate().map(|(ix, line)| {
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(
                        text(count(board.lines + ix + 1))
                            .style(FIGURES)
                            .size(13.)
                            .weight(590)
                            .color(danger),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(text(said(line, false)).style(FIGURES).wrap().color(danger)),
                    )
            });
            div()
                .id("without-room")
                .flex()
                .flex_col()
                .gap(px(8.))
                .max_h(px(board.size.1 * zoom))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        }
    };
    let from = match (board.is_page(), both) {
        (true, true) => 23.,
        (false, true) => 17.,
        (_, false) => 14.,
    };
    let edged = |content: gpui::Div| content.pl(px(from)).border_l_1().border_color(p.line);
    let whole = div().flex().flex_col().flex_none().w(px(cuts));
    match (both, board.is_page()) {
        (true, _) => edged(whole)
            .child(caption(true, Some(title.into_any_element()), None))
            .child(own),
        // Over the words themselves, beside the switch.
        (false, false) => {
            let title = Some(title.into_any_element());
            whole
                .child(caption(false, title, None).pl(px(from + 1.)))
                .child(edged(div()).child(own))
        }
        (false, true) => {
            let lines = page_lines(shape, board, cx);
            whole.child(caption(false, None, lines)).child(
                edged(div())
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(title)
                    .child(own),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &'static str, width: Option<f32>, cut: Option<f32>) -> Line {
        let piece = |words: &'static str, width| Piece {
            text: words.into(),
            width,
            ..Piece::default()
        };
        Line {
            pieces: vec![piece(words, width)],
            width,
            cut: cut
                .map(|cut| piece("넘침", Some(cut)))
                .into_iter()
                .collect(),
        }
    }

    fn sign(lines: Vec<Line>) -> Shape {
        Shape::Sign {
            wood: None,
            hanging: false,
            wall: true,
            back: false,
            glowing: false,
            outline: None,
            width: 90.,
            line_height: 10.,
            lines,
        }
    }

    #[test]
    fn a_line_takes_what_is_cut_off_as_well() {
        assert_eq!(taken(&line("성문", Some(18.), None)), Some(18.));
        assert_eq!(taken(&line("성문", Some(84.5), Some(79.))), Some(164.));
        assert_eq!(taken(&line("성문", None, None)), None);
        assert_eq!(fit(&sign(vec![line("성문", Some(18.), None)])), Fit::Whole);
        let long = line("성문", Some(84.), Some(79.));
        assert_eq!(fit(&sign(vec![Line::default(), long])), Fit::Over);
        assert_eq!(fit(&sign(vec![line("성문", None, None)])), Fit::Unknown);
    }

    #[test]
    fn both_boards_and_what_stands_beside_them_have_room() {
        let shape = sign(Vec::new());
        let board = Board::of(&shape).unwrap();
        for (width, taken, cuts, zoom) in [
            (1196., 0., false, 3.),
            (1196., 0., true, 3.),
            (1196., 330., false, 3.),
            (1196., 376., true, 1.8),
            (880., 0., true, 1.8),
            (880., 376., false, 1.6),
            (529., 0., true, 2.1),
        ] {
            let space = Space {
                width,
                height: 300.,
                large: false,
                taken,
            };
            let fit = if cuts { Fit::Over } else { Fit::Whole };
            let layout = space.lay_out(board, fit, cuts);
            assert!(layout.zoom >= zoom, "{width} {cuts} {layout:?}");
            let boards = if space.has_both() { 2. } else { 1. };
            let own = boards * board.size.0 * layout.zoom + layout.figures + layout.cuts;
            assert!(
                own + boards * layout.gap < width - taken,
                "{width} {cuts} {layout:?}"
            );
        }
    }
}
