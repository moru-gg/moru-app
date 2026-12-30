//! A field of several lines: where its words break, and how the caret goes from one line to the next.

use std::{ops::Range, sync::Arc};

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    InspectorElementId, LayoutId, LineLayout, Pixels, Point, SharedString, Style, TextRun, Window,
    fill, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use super::Field;
use crate::{
    color::Colors,
    text::{Baseline, Type, breaks, font_of, line_height},
};

/// What a field of several lines has besides.
pub(super) struct Tall {
    /// How high it is with little in it.
    pub(super) least: f32,
    /// Enter submits, and doesn't break the line.
    pub(super) sends: bool,
    pub(super) set: Option<Set>,
    /// How far along a line the caret wants to be while it goes up and down.
    pub(super) along: Option<Pixels>,
    /// The caret has moved and should be seen.
    pub(super) follow: bool,
}

impl Tall {
    pub(super) fn new(least: f32) -> Self {
        Self {
            least,
            sends: false,
            set: None,
            along: None,
            follow: false,
        }
    }
}

/// One line as it is seen: a part of the layout of the line it was broken out of.
struct Row {
    layout: Arc<LineLayout>,
    /// Where the unbroken line begins among the words.
    begins: usize,
    range: Range<usize>,
    /// How far along the unbroken line this one starts.
    left: Pixels,
    /// It goes on in the next row.
    broken: bool,
}

impl Row {
    fn x(&self, at: usize) -> Pixels {
        self.layout.x_for_index(at - self.begins) - self.left
    }

    fn at(&self, x: Pixels) -> usize {
        let at = self.begins + self.layout.closest_index_for_x(x + self.left);
        at.clamp(self.range.start, self.range.end)
    }
}

/// The words set in a width.
pub(super) struct Set {
    pub(super) words: SharedString,
    rows: Vec<Row>,
    line: Pixels,
    pub(super) origin: Point<Pixels>,
}

/// Where a line has to break to fit, by the place each row ends at; the last one ends with the line.
fn ends(line: &str, x: impl Fn(usize) -> Pixels, room: Pixels) -> Vec<usize> {
    let mut ends = Vec::new();
    let (mut from, mut fits) = (0, 0);
    for stop in breaks(line).skip(1) {
        // A space at the end of a row hangs over.
        let seen = line[..stop].trim_end_matches(' ').len().max(from);
        if x(seen) - x(from) <= room {
            fits = stop;
            continue;
        }
        if fits > from {
            ends.push(fits);
            from = fits;
        }
        // A word longer than the row breaks where the row ends.
        while x(seen) - x(from) > room {
            let letters = line[from..seen].grapheme_indices(true);
            let cut = letters
                .map(|(ix, letter)| from + ix + letter.len())
                .enumerate()
                .take_while(|(ix, end)| *ix == 0 || x(*end) - x(from) <= room)
                .last()
                .map_or(seen, |(_, end)| end);
            if cut >= seen {
                break;
            }
            ends.push(cut);
            from = cut;
        }
        fits = stop;
    }
    ends.push(line.len());
    ends
}

impl Set {
    fn new(words: SharedString, style: &Type, room: Pixels, window: &Window) -> Self {
        let mut rows = Vec::new();
        let mut begins = 0;
        for line in words.split('\n') {
            let run = TextRun {
                len: line.len(),
                font: font_of(style),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let layout = window.text_system().layout_line(
                SharedString::new(line),
                px(style.size),
                &[run],
                None,
            );
            let ends = match layout.width <= room {
                true => vec![line.len()],
                false => ends(line, |at| layout.x_for_index(at), room),
            };
            let last = ends.len() - 1;
            let mut from = 0;
            for (ix, end) in ends.into_iter().enumerate() {
                rows.push(Row {
                    left: layout.x_for_index(from),
                    layout: layout.clone(),
                    begins,
                    range: begins + from..begins + end,
                    broken: ix < last,
                });
                from = end;
            }
            begins += line.len() + 1;
        }
        Self {
            words,
            rows,
            line: line_height(style),
            origin: Point::default(),
        }
    }

    fn height(&self) -> Pixels {
        self.line * self.rows.len() as f32
    }

    /// The row a place is in, and how far along it.
    fn place(&self, at: usize) -> (usize, Pixels) {
        let after = self.rows.partition_point(|row| row.range.start <= at);
        let ix = after.saturating_sub(1);
        (ix, self.rows[ix].x(at.min(self.rows[ix].range.end)))
    }

    /// What is `along` a row. The end of a broken row is the start of the next, so the caret stays before it.
    fn along(&self, row: usize, along: Pixels) -> usize {
        let row = &self.rows[row];
        let at = row.at(along);
        match row.broken && at == row.range.end {
            true => self.words[row.range.clone()]
                .grapheme_indices(true)
                .next_back()
                .map_or(at, |(ix, _)| row.range.start + ix),
            false => at,
        }
    }

    pub(super) fn at(&self, position: Point<Pixels>) -> usize {
        let down = (position.y - self.origin.y) / self.line;
        let row = (down.max(0.) as usize).min(self.rows.len() - 1);
        self.along(row, position.x - self.origin.x)
    }

    /// One row up or down from a place, or the end of the words where there is none.
    pub(super) fn step(&self, at: usize, down: bool, along: Option<Pixels>) -> (usize, Pixels) {
        let (row, here) = self.place(at);
        let along = along.unwrap_or(here);
        let to = match down {
            true if row + 1 == self.rows.len() => self.words.len(),
            true => self.along(row + 1, along),
            false if row == 0 => 0,
            false => self.along(row - 1, along),
        };
        (to, along)
    }

    /// The start or the end of the row a place is in.
    pub(super) fn edge(&self, at: usize, end: bool) -> usize {
        let (row, _) = self.place(at);
        match end {
            true => self.along(row, px(f32::MAX)),
            false => self.rows[row].range.start,
        }
    }

    pub(super) fn bounds(&self, range: Range<usize>) -> Bounds<Pixels> {
        let ((row, from), (last, to)) = (self.place(range.start), self.place(range.end));
        let to = if last == row { to } else { from };
        Bounds {
            origin: self.origin + point(from, self.line * row as f32),
            size: size(to - from, self.line),
        }
    }

    /// What a stretch of the words covers, row by row.
    fn covered(&self, range: &Range<usize>) -> Vec<Bounds<Pixels>> {
        let (first, last) = (self.place(range.start).0, self.place(range.end).0);
        (first..=last)
            .map(|ix| {
                let row = &self.rows[ix];
                let from = row.x(range.start.max(row.range.start));
                let to = row.x(range.end.min(row.range.end));
                // A line that is chosen to its end shows that its break is too.
                let over = if ix < last { px(4.) } else { px(0.) };
                Bounds {
                    origin: self.origin + point(from, self.line * ix as f32),
                    size: size(to - from + over, self.line),
                }
            })
            .collect()
    }
}

/// The words themselves, with what is selected, what is being composed, and the caret.
pub(super) struct FieldRows {
    pub(super) field: Entity<Field>,
}

impl FieldRows {
    fn words(field: &Field) -> SharedString {
        match field.line.words.is_empty() {
            true => field.hint.clone(),
            false => field.line.words.clone().into(),
        }
    }
}

impl Element for FieldRows {
    type RequestLayoutState = ();
    type PrepaintState = Option<Set>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let field = self.field.read(cx);
        let (words, style) = (Self::words(field), field.style);
        let wide = Style {
            flex_grow: 1.,
            flex_basis: px(0.).into(),
            min_size: size(px(0.).into(), gpui::Length::Auto),
            size: size(relative(1.).into(), gpui::Length::Auto),
            ..Style::default()
        };
        let key = (words.clone(), style);
        let layout =
            window.request_keyed_measured_layout(wide, key, move |known, room, window, _| {
                let width = known.width.unwrap_or(match room.width {
                    AvailableSpace::Definite(width) => width,
                    _ => px(f32::MAX),
                });
                let set = Set::new(words.clone(), &style, width, window);
                size(known.width.unwrap_or(px(0.)), set.height())
            });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Set> {
        let field = self.field.read(cx);
        let mut set = Set::new(Self::words(field), &field.style, bounds.size.width, window);
        set.origin = bounds.origin;
        let caret = match field.line.words.is_empty() {
            true => 0,
            false => field.line.caret(),
        };
        if field.tall.as_ref().is_some_and(|tall| tall.follow) {
            window.request_autoscroll(set.bounds(caret..caret));
            self.field.update(cx, |field, _| {
                if let Some(tall) = &mut field.tall {
                    tall.follow = false
                }
            });
        }
        Some(set)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        set: &mut Option<Set>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(set) = set.take() else { return };
        let focus = self.field.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.field.clone()),
            cx,
        );
        let p = cx.colors();
        let (fg, hint, chosen) = (p.fg, p.fg_muted, p.cream.opacity(0.3));
        let field = self.field.read(cx);
        let (line, empty) = (&field.line, field.line.words.is_empty());
        let focused = focus.is_focused(window);
        if focused && !empty && !line.selected.is_empty() && line.composing.is_none() {
            for part in set.covered(&line.selected) {
                window.paint_quad(fill(part, chosen));
            }
        }
        let baseline = Baseline::of(&field.style, window);
        let font_size = px(field.style.size);
        let color = if empty { hint } else { fg };
        window.paint_layer(|window| {
            for (ix, row) in set.rows.iter().enumerate() {
                let y = baseline.at(bounds.top(), ix, window);
                let part = row.range.start - row.begins..row.range.end - row.begins;
                let glyphs = row
                    .layout
                    .runs
                    .iter()
                    .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
                    .filter(|(_, glyph)| part.contains(&glyph.index));
                for (font, glyph) in glyphs {
                    let origin = point(
                        bounds.left() + glyph.position.x - row.left,
                        y + glyph.position.y,
                    );
                    let painted = match glyph.is_emoji {
                        true => window.paint_emoji(origin, font, glyph.id, font_size),
                        false => window.paint_glyph(origin, font, glyph.id, font_size, color),
                    };
                    if let Err(error) = painted {
                        log::error!("a glyph in a field can't be drawn: {error:#}");
                    }
                }
            }
        });
        if let Some(composing) = &line.composing {
            let (row, _) = set.place(composing.start);
            for (ix, part) in set.covered(composing).into_iter().enumerate() {
                let under = Bounds {
                    origin: point(
                        part.left(),
                        baseline.at(bounds.top(), row + ix, window) + px(2.),
                    ),
                    size: size(part.size.width, px(1.)),
                };
                window.paint_quad(fill(under, fg));
            }
        }
        if focused && field.lit && (empty || line.selected.is_empty()) {
            let at = if empty { 0 } else { line.caret() };
            let caret = set.bounds(at..at);
            let caret = Bounds {
                origin: point(window.pixel_snap(caret.left()), caret.top()),
                size: size(px(1.), caret.size.height),
            };
            window.paint_quad(fill(caret, fg));
        }
        self.field.update(cx, |field, _| {
            if let Some(tall) = &mut field.tall {
                tall.set = Some(set)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every letter as wide as another.
    fn broken(line: &str, room: f32) -> Vec<&str> {
        let x = |at: usize| px(line[..at].chars().count() as f32 * 10.);
        let mut from = 0;
        ends(line, x, px(room))
            .into_iter()
            .map(|end| &line[std::mem::replace(&mut from, end)..end])
            .collect()
    }

    #[test]
    fn a_line_breaks_between_words() {
        assert_eq!(
            broken("잔불 코어를 가져가", 60.),
            ["잔불 코어를 ", "가져가"]
        );
        assert_eq!(broken("한 줄", 60.), ["한 줄"]);
        assert_eq!(broken("", 60.), [""]);
        // The space that has no room any more hangs over.
        assert_eq!(broken("가나다라마바 사", 60.), ["가나다라마바 ", "사"]);
    }

    #[test]
    fn a_word_longer_than_the_line_breaks_where_that_ends() {
        assert_eq!(broken("abcdefghij kl", 40.), ["abcd", "efgh", "ij ", "kl"]);
        // However little room there is, a letter goes into each row.
        assert_eq!(broken("abc", 1.), ["a", "b", "c"]);
    }
}
