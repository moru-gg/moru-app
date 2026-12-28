//! What the game shows, in the game's own pixels: a sign, a page of a book, the chat, a dialog.
//!
//! No colour here is one of the program's. Wood, parchment and the chat look the same whether that is dark or light.

use std::{ops::Range, time::Duration};

use gpui::{
    App, Bounds, Context, Font, FontWeight, Hsla, IntoElement, Pixels, Point, SharedString, Styled,
    Task, TextRun, Window, canvas, fill, point, px,
};
use moru_ui::{hex, hexa};

use super::boards::{self, Board};
use crate::data::look::{Align, Entry, Goal, Input, Line, Named, Piece, Shape};

/// How large something is drawn, and how much larger than in the game it may get.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    most: f32,
}

/// Letters nobody knows the width of are taken for this wide.
const LETTER: f32 = 6.;
/// The widest that what has no room is drawn.
const LANE: f32 = 124.;

fn width_of(pieces: &[Piece]) -> f32 {
    pieces.iter().fold(0f32, |widest, piece| {
        let own = piece
            .width
            .unwrap_or(piece.text.chars().count() as f32 * LETTER);
        widest.max(piece.x.unwrap_or(0.) + own)
    })
}

/// How wide a line is, with what has no room when `whole`.
fn line_width(line: &Line, whole: bool) -> f32 {
    let mut width = line.width.unwrap_or(0.).max(width_of(&line.pieces));
    if whole {
        width = width.max(width_of(&line.cut));
    }
    width.ceil()
}

fn widest<'a>(lines: impl IntoIterator<Item = &'a Line>, whole: bool) -> f32 {
    let widths = lines.into_iter().map(|line| line_width(line, whole));
    widths.fold(0., f32::max)
}

/// How wide the lane beside the chat is, for what has no room in it.
fn lane(lines: &[Line], room: f32) -> f32 {
    let over = lines
        .iter()
        .filter(|line| !line.cut.is_empty())
        .map(|line| {
            let first = line.cut[0].x.unwrap_or(room);
            let mut end = first;
            for piece in &line.cut {
                let own = piece
                    .width
                    .unwrap_or(piece.text.chars().count() as f32 * LETTER);
                end = end.max(piece.x.unwrap_or(end) + own);
            }
            (end - first).ceil()
        });
    match over.fold(0., f32::max) {
        0. => 0.,
        over => (over + 10.).min(LANE),
    }
}

/// The two columns of a scoreboard, and how wide the names and numbers in it are.
fn board(width: Option<f32>, title: Option<&Line>, entries: &[(Line, Option<Line>)]) -> f32 {
    if let Some(width) = width {
        return width.ceil();
    }
    let title = title.map_or(0., |title| line_width(title, false));
    let rows = entries.iter().fold(48f32, |most, (name, score)| {
        let name = line_width(name, false);
        let score = score.as_ref().map_or(0., |score| {
            let own = line_width(score, false);
            let placed = score.pieces.first().and_then(|piece| piece.x);
            match placed.is_some_and(|x| x > 0.) {
                true => own - 2. - name,
                false => own + 6.,
            }
        });
        most.max(name).max(name + score)
    });
    title.max(rows)
}

const ENTRIES: usize = 15;

/// What a shape takes up, in the game's pixels.
pub fn frame(shape: &Shape) -> Frame {
    let frame = |width: f32, height: f32, most: f32| Frame {
        width,
        height,
        most,
    };
    let count = |lines: &[Line]| lines.len().max(1) as f32;
    match shape {
        Shape::Sign { .. } | Shape::Book { page: Some(_), .. } => {
            let (width, height) = Board::of(shape).expect("it is one of them").size;
            frame(width, height, 4.)
        }
        Shape::Book { .. } => frame(160., 176., 2.),
        Shape::Item {
            id,
            name,
            lore,
            line_height,
        } => {
            let lines = name.iter().count() + lore.len();
            let own = id
                .as_ref()
                .map_or(48., |id| id.chars().count() as f32 * LETTER);
            let words = widest(name.iter().chain(lore), false).max(own);
            let gap = if name.is_some() && !lore.is_empty() {
                2.
            } else {
                0.
            };
            let high = lines.max(1) as f32 * line_height + gap;
            frame((words + 16.).max(76.), high + 14., 3.)
        }
        Shape::Display {
            line_height, lines, ..
        } => {
            let words = widest(lines, true).max(36.);
            frame(
                (words + 22.).min(340.),
                count(lines) * line_height + 18.,
                3.,
            )
        }
        Shape::Name { of, line, .. } => {
            let words = line_width(line, false);
            match of {
                Named::Container => frame((words + 16.).max(176.), 42., 3.),
                Named::Map => frame((words + 28.).max(88.), 42., 3.),
                Named::Entity => frame((words + 20.).max(48.), 24., 4.),
            }
        }
        Shape::Chat {
            width,
            line_height,
            lines,
        } => frame(
            chat_width(*width, lines) + 4. + lane(lines, *width),
            count(lines) * line_height + 12.,
            3.,
        ),
        Shape::Title { title, subtitle } => {
            let words =
                |line: &Option<Line>| line.as_ref().map_or(0., |line| line_width(line, false));
            let wide = (words(title) * 2.).max(words(subtitle)) + 28.;
            let high: f32 =
                title.as_ref().map_or(0., |_| 26.) + subtitle.as_ref().map_or(0., |_| 14.);
            frame(wide.clamp(180., 320.), (high + 18.).max(40.), 2.)
        }
        Shape::ActionBar { line } => {
            frame((line_width(line, false) + 24.).clamp(186., 340.), 34., 3.)
        }
        Shape::BossBar { line, .. } => {
            frame((line_width(line, false) + 16.).clamp(198., 340.), 28., 3.)
        }
        Shape::Sidebar {
            title,
            entries,
            width,
            line_height,
        } => {
            let entries = &entries[..entries.len().min(ENTRIES)];
            let inner = board(*width, title.as_ref(), entries);
            let lines = title.iter().count() + entries.len();
            frame(
                ((inner + 4.).max(52.) + 8.).max(68.),
                lines.max(1) as f32 * line_height + 12.,
                3.,
            )
        }
        Shape::Dialog { .. } => {
            let (inner, high) = dialog_frame(shape);
            frame(inner + 20., (high + 8.).max(64.), 2.)
        }
        Shape::Advancement {
            title,
            description,
            width,
            description_width,
            ..
        } => {
            let words = widest(title.iter().chain(description), false)
                .max(*width)
                .max(*description_width);
            let below = match description.len() {
                0 => 0.,
                lines => lines as f32 * 10. + 4.,
            };
            frame(
                (words + 42.).max(160.),
                (14. + count(title) * 10. + below).max(36.),
                3.,
            )
        }
        Shape::Tooltip {
            width,
            line_height,
            lines,
        } => {
            let words = widest(lines, false).min(width.max(200.)).max(48.);
            frame(words + 16., count(lines) * line_height + 14., 3.)
        }
        Shape::Text { lines } => {
            let words = widest(lines, true).max(48.);
            frame((words + 16.).min(340.), count(lines) * 10. + 14., 3.)
        }
    }
}

fn chat_width(width: f32, lines: &[Line]) -> f32 {
    (widest(lines, false).max(150.) + 14.)
        .ceil()
        .min(width + 8.)
}

/// How wide the inside of a dialog is, and how high all of it.
fn dialog_frame(shape: &Shape) -> (f32, f32) {
    let Shape::Dialog {
        title,
        body,
        inputs,
        buttons,
        columns,
        exit,
    } = shape
    else {
        return (0., 0.);
    };
    let columns = (*columns).max(1);
    let bodies = body
        .iter()
        .map(|body| body.width + if body.item.is_some() { 22. } else { 0. });
    let entries = inputs.iter().map(|entry| {
        let label = entry
            .label
            .as_ref()
            .map_or(0., |label| line_width(label, false));
        match entry.of {
            Input::Boolean => entry.width.max(22. + label),
            _ => entry.width,
        }
    });
    let button = buttons.iter().map(|button| button.width).fold(0., f32::max);
    let grid = match button {
        0. => 0.,
        button => columns as f32 * button + (columns - 1) as f32 * 4.,
    };
    let inner = bodies
        .chain(entries)
        .chain(title.iter().map(|title| line_width(title, false)))
        .chain(exit.iter().map(|exit| exit.width))
        .fold(grid, f32::max)
        .clamp(140., 310.);
    let mut high = 12.;
    if title.is_some() {
        high += 16.
    }
    for body in body {
        high += body_height(body.item.is_some(), body.lines.len());
        high += if body.item.is_some() { 8. } else { 6. };
    }
    for entry in inputs {
        high += if has_label_above(entry) { 37. } else { 26. };
    }
    if !buttons.is_empty() {
        let rows = buttons.len().div_ceil(columns) as f32;
        high += rows * 20. + (rows - 1.) * 4. + 8.;
    }
    if exit.is_some() {
        high += 22.
    }
    (inner, high)
}

fn body_height(item: bool, lines: usize) -> f32 {
    (lines.max(1) as f32 * 10.).max(if item { 16. } else { 0. })
}

fn has_label_above(entry: &Entry) -> bool {
    entry.of == Input::Text && entry.label.is_some()
}

impl Frame {
    /// How much larger it is drawn: in whole steps while there is room, so that every pixel stays a square.
    pub fn zoom(&self, width: f32, height: f32) -> f32 {
        let fit = (width / self.width).min(height / self.height);
        if fit >= 1. {
            fit.floor().min(self.most)
        } else {
            fit.max(0.05)
        }
    }

    /// Wide enough for another one that takes its place.
    pub fn at_least(mut self, other: &Self) -> Self {
        self.width = self.width.max(other.width);
        self
    }
}

/// Whether letters in it change all the time.
fn is_scrambled(shape: &Shape) -> bool {
    lines_of(shape).iter().any(|line| {
        line.pieces
            .iter()
            .chain(&line.cut)
            .any(|piece| piece.obfuscated)
    })
}

/// Every line in a shape, in the order they are read.
pub fn lines_of(shape: &Shape) -> Vec<&Line> {
    match shape {
        Shape::Sign { lines, .. }
        | Shape::Display { lines, .. }
        | Shape::Chat { lines, .. }
        | Shape::Tooltip { lines, .. }
        | Shape::Text { lines } => lines.iter().collect(),
        Shape::Book {
            title,
            author,
            lines,
            over,
            ..
        } => title
            .iter()
            .chain(author)
            .chain(lines)
            .chain(over)
            .collect(),
        Shape::Item { name, lore, .. } => name.iter().chain(lore).collect(),
        Shape::Name { line, .. } | Shape::ActionBar { line } | Shape::BossBar { line, .. } => {
            vec![line]
        }
        Shape::Title { title, subtitle } => title.iter().chain(subtitle).collect(),
        Shape::Sidebar { title, entries, .. } => title
            .iter()
            .chain(
                entries
                    .iter()
                    .flat_map(|(name, score)| [name].into_iter().chain(score)),
            )
            .collect(),
        Shape::Dialog {
            title,
            body,
            inputs,
            buttons,
            exit,
            ..
        } => title
            .iter()
            .chain(body.iter().flat_map(|body| &body.lines))
            .chain(
                inputs
                    .iter()
                    .flat_map(|entry| entry.label.iter().chain(&entry.options)),
            )
            .chain(buttons.iter().chain(exit).map(|button| &button.label))
            .collect(),
        Shape::Advancement {
            title, description, ..
        } => title.iter().chain(description).collect(),
    }
}

// --- Drawing ---

/// Goes on for as long as something scrambled is seen.
struct Scramble {
    step: usize,
    _ticks: Task<()>,
}

/// A shape `zoom` times as large as the game's pixels. `row` is the line that is being written, which is marked.
pub fn drawn(
    shape: Shape,
    frame: Frame,
    zoom: f32,
    row: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let still = cx.reduce_motion();
    let step = match is_scrambled(&shape) && !still {
        true => {
            let view = window.current_view();
            let scramble =
                window.use_keyed_state("scramble", cx, |_, cx: &mut Context<Scramble>| {
                    let ticks = cx.spawn(async move |scramble, cx| {
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(85))
                                .await;
                            let gone = scramble.update(cx, |scramble, cx| {
                                scramble.step += 1;
                                cx.notify();
                                cx.defer(move |cx| cx.notify(view));
                            });
                            if gone.is_err() {
                                return;
                            }
                        }
                    });
                    Scramble {
                        step: 0,
                        _ticks: ticks,
                    }
                });
            scramble.read(cx).step
        }
        false => 13,
    };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut pen = Pen {
                at: bounds.origin,
                zoom,
                scale: 1.,
                step,
                still,
                row,
                window,
            };
            draw(&shape, frame, &mut pen);
        },
    )
    .flex_none()
    .w(px((frame.width * zoom).round()))
    .h(px((frame.height * zoom).round()))
}

pub(super) struct Pen<'a> {
    at: Point<Pixels>,
    zoom: f32,
    /// For what the game itself draws larger, such as a title.
    scale: f32,
    step: usize,
    still: bool,
    row: Option<usize>,
    window: &'a mut Window,
}

/// How the words of a line stand on what they are on.
#[derive(Clone, Copy, Default)]
pub(super) struct Way {
    shadow: bool,
    outline: Option<Hsla>,
    /// Without room, and struck through.
    cut: bool,
    /// In the colour of what is lost.
    lost: bool,
    opacity: Option<f32>,
}

impl Way {
    /// `outline` goes around letters that glow.
    pub(super) fn on_sign(outline: Option<Hsla>) -> Self {
        Way {
            outline,
            ..Way::default()
        }
    }
}

const SHADOW: Way = Way {
    shadow: true,
    outline: None,
    cut: false,
    lost: false,
    opacity: None,
};
const CUT: Way = Way {
    shadow: false,
    outline: None,
    cut: true,
    lost: true,
    opacity: Some(0.92),
};

const LOST_GROUND: u32 = 0x3a1816;
const LOST_EDGE: u32 = 0xe3876f;
const LOST_LINE: u32 = 0xff7c68;
const LOST_WORDS: u32 = 0xffd0c6;
/// Above the baseline, of a line that is nine pixels high.
const RISE: f32 = 7.5;
/// What the game draws for a letter that a font doesn't have, with the pixel after it.
const BOX: f32 = 6.;

/// `#rrggbb`, or with the opacity behind it.
pub(super) fn color(code: &str) -> Hsla {
    let code = code.trim_start_matches('#');
    let number = |range: Range<usize>| {
        code.get(range)
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
    };
    match (number(0..6), number(6..8)) {
        (Some(color), Some(opacity)) => hexa(color, opacity as f32 / 255.),
        (Some(color), None) => hex(color),
        _ => hex(0xffffff),
    }
}

/// The game's shadow of a colour: a quarter of it.
fn shadow_of(code: &str) -> Hsla {
    let code = code.trim_start_matches('#');
    let part = |at: usize| {
        let digits = code.get(at..at + 2);
        digits.and_then(|digits| u32::from_str_radix(digits, 16).ok())
    };
    match (part(0), part(2), part(4)) {
        (Some(red), Some(green), Some(blue)) => {
            hex(((red / 4) << 16) | ((green / 4) << 8) | (blue / 4))
        }
        _ => hex(0x1a1a1a),
    }
}

/// Other letters in the place of these, as `§k` has it.
fn scrambled(words: &str, step: usize, seed: usize) -> String {
    const LETTERS: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789#@%&?$*+=~";
    let other = |(ix, letter): (usize, char)| match letter {
        ' ' | '\t' => letter,
        _ => LETTERS[(step * 5 + seed * 11 + ix * 7) % LETTERS.len()] as char,
    };
    words.chars().enumerate().map(other).collect()
}

impl Pen<'_> {
    /// How many pixels of the screen one of the game's is.
    pub(super) fn unit(&self) -> f32 {
        self.zoom * self.scale
    }

    fn place(&self, x: f32, y: f32) -> Point<Pixels> {
        self.at + point(px(x * self.unit()), px(y * self.unit()))
    }

    pub(super) fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Hsla) {
        if width <= 0. || height <= 0. {
            return;
        }
        let (from, to) = (self.place(x, y), self.place(x + width, y + height));
        self.window
            .paint_quad(fill(Bounds::from_corners(from, to), color));
    }

    /// Only its edge, half of it outside, as a stroke is.
    fn edge(&mut self, x: f32, y: f32, width: f32, height: f32, line: f32, color: Hsla) {
        let half = line / 2.;
        let (left, top) = (x - half, y - half);
        let (wide, high) = (width + line, height + line);
        self.rect(left, top, wide, line, color);
        self.rect(left, top + high - line, wide, line, color);
        self.rect(left, top + line, line, high - 2. * line, color);
        self.rect(
            left + wide - line,
            top + line,
            line,
            high - 2. * line,
            color,
        );
    }

    fn boxed(&mut self, at: [f32; 4], ground: Hsla, line: f32, edge: Hsla) {
        let [x, y, width, height] = at;
        self.rect(x, y, width, height, ground);
        self.edge(x, y, width, height, line, edge);
    }

    /// A line of dashes, down or across.
    pub(super) fn dashes(
        &mut self,
        from: (f32, f32),
        length: f32,
        down: bool,
        line: f32,
        dash: (f32, f32),
        color: Hsla,
    ) {
        let (on, off) = dash;
        let half = line / 2.;
        let mut at = 0.;
        while at < length {
            let long = on.min(length - at);
            match down {
                true => self.rect(from.0 - half, from.1 + at, line, long, color),
                false => self.rect(from.0 + at, from.1 - half, long, line, color),
            }
            at += on + off;
        }
    }

    pub(super) fn dashed(&mut self, at: [f32; 4], line: f32, dash: (f32, f32), color: Hsla) {
        let [x, y, width, height] = at;
        self.dashes((x, y), width, false, line, dash, color);
        self.dashes((x, y + height), width, false, line, dash, color);
        self.dashes((x, y), height, true, line, dash, color);
        self.dashes((x + width, y), height, true, line, dash, color);
    }

    /// Words with their baseline at `y`, `size` high, spread to `fit` where the game has them another width.
    fn letters(
        &mut self,
        words: &str,
        (x, y): (f32, f32),
        size: f32,
        fit: Option<f32>,
        italic: bool,
        color: Hsla,
    ) {
        if words.is_empty() {
            return;
        }
        let run = TextRun {
            len: words.len(),
            font: Font {
                family: SharedString::new_static("Galmuri9"),
                weight: FontWeight::NORMAL,
                ..Font::default()
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let letters = px(size * self.unit());
        let line = self.window.text_system().layout_line(
            SharedString::from(words.to_owned()),
            letters,
            &[run],
            None,
        );
        let spread = match fit.filter(|fit| *fit > 1.) {
            Some(fit) if line.width > px(0.) => fit * self.unit() / f32::from(line.width),
            _ => 1.,
        };
        let from = self.place(x, y);
        let unit = self.unit();
        let paint = |window: &mut Window, along: Pixels| {
            for run in &line.runs {
                for glyph in run.glyphs.iter() {
                    let at = from + point(glyph.position.x * spread + along, glyph.position.y);
                    window
                        .paint_glyph(at, run.font_id, glyph.id, letters, color)
                        .ok();
                }
            }
        };
        if !italic {
            return paint(self.window, px(0.));
        }
        // Each row of pixels leans a little further than the one below it.
        for row in -3..9 {
            let above = row as f32 + 0.5;
            let top = from.y - px((row + 1) as f32 * unit);
            let band = Bounds {
                origin: point(from.x - px(8. * unit), top),
                size: gpui::size(line.width * spread + px(24. * unit), px(unit)),
            };
            self.window
                .with_content_mask(Some(gpui::ContentMask { bounds: band }), |window| {
                    paint(window, px(above * 0.2126 * unit))
                });
        }
    }

    pub(super) fn pieces(&mut self, pieces: &[Piece], x: f32, y: f32, way: Way) {
        let mut along = 0.;
        for (ix, piece) in pieces.iter().enumerate() {
            let own = piece.width;
            let width = own.unwrap_or(piece.text.chars().count() as f32 * LETTER);
            let at = piece.x.unwrap_or(along);
            along = at + width;
            self.piece(piece, ix, x + at, y, width, way);
        }
    }

    /// With a box for each letter that its font doesn't have.
    fn with_boxes(&mut self, piece: &Piece, ix: usize, x: f32, y: f32, width: f32, way: Way) {
        let is_missing = |letter: char| piece.missing.contains(letter);
        let boxes = piece.text.chars().filter(|letter| is_missing(*letter));
        let boxes = boxes.count();
        let wide = BOX + f32::from(u8::from(piece.bold));
        // The others share what those leave.
        let letters = (piece.text.chars().count() - boxes).max(1);
        let each = (width - boxes as f32 * wide) / letters as f32;
        let fade = way.opacity.unwrap_or(1.);
        let own = match way.lost {
            true => hex(LOST_WORDS),
            false => color(&piece.color),
        };
        let shade = way.shadow.then(|| shadow_of(&piece.color));
        let mut at = x;
        let mut rest = piece.text.as_ref();
        while let Some(first) = rest.chars().next() {
            let missing = is_missing(first);
            let end = rest.find(|letter| is_missing(letter) != missing);
            let (run, after) = rest.split_at(end.unwrap_or(rest.len()));
            let many = run.chars().count() as f32;
            if missing {
                if self.row.is_some() && piece.row == self.row && !way.cut {
                    let ground = hexa(0xded5bd, 0.22 * fade);
                    self.rect(at - 0.5, y, many * wide + 1., 9., ground);
                }
                for box_ in 0..many as usize {
                    let left = at + box_ as f32 * wide;
                    let shade = shade.map(|shade| (1., shade));
                    for (aside, color) in shade.into_iter().chain([(0., own)]) {
                        let (left, top) = (left + aside, y + aside);
                        let color = color.opacity(fade);
                        self.rect(left, top, 5., 1., color);
                        self.rect(left, top + 7., 5., 1., color);
                        self.rect(left, top + 1., 1., 6., color);
                        self.rect(left + 4., top + 1., 1., 6., color);
                    }
                }
                at += many * wide;
            } else {
                let own = Piece {
                    text: run.to_owned().into(),
                    missing: SharedString::default(),
                    x: Some(0.),
                    width: Some(many * each),
                    ..piece.clone()
                };
                self.piece(&own, ix, at, y, many * each, way);
                at += many * each;
            }
            rest = after;
        }
    }

    /// A picture for each letter. What is on them only the map knows.
    fn pictures(&mut self, piece: &Piece, x: f32, y: f32, width: f32, way: Way) {
        let many = piece.text.chars().filter(|letter| *letter != ' ').count();
        let wide = width / many.max(1) as f32;
        let own = color(&piece.color).opacity(way.opacity.unwrap_or(1.) * 0.8);
        for picture in 0..many {
            let left = x + picture as f32 * wide;
            self.edge(left + 0.8, y + 0.8, wide - 2.6, 6.4, 0.6, own);
            if wide < 7. {
                continue;
            }
            self.rect(left + 2.2, y + 2., 1.2, 1.2, own);
            let middle = left + wide * 0.56;
            for row in 0..3 {
                let half = 0.5 + row as f32;
                self.rect(middle - half, y + 3.6 + row as f32, 2. * half, 1., own);
            }
        }
    }

    fn piece(&mut self, piece: &Piece, ix: usize, x: f32, y: f32, width: f32, way: Way) {
        if !piece.missing.is_empty() && !piece.obfuscated {
            return self.with_boxes(piece, ix, x, y, width, way);
        }
        if piece.pictures {
            return self.pictures(piece, x, y, width, way);
        }
        let faded = |color: Hsla| match way.opacity {
            Some(opacity) => color.opacity(opacity),
            None => color,
        };
        if self.row.is_some() && piece.row == self.row && !way.cut && width > 0. {
            self.rect(x - 0.5, y, width + 1., 9., faded(hexa(0xded5bd, 0.22)));
        }
        if piece.value.is_some() && width > 0. {
            self.rect(
                x - 1.,
                y - 0.5,
                width + 2.,
                9.5,
                faded(hexa(0x93b4d6, 0.22)),
            );
            self.dashed(
                [x - 1., y - 0.5, width + 2., 9.5],
                0.6,
                (1.5, 1.),
                faded(hex(0x93b4d6)),
            );
        }
        let own = match way.lost {
            true => faded(hex(LOST_WORDS)),
            false => faded(color(&piece.color)),
        };
        let shade = faded(shadow_of(&piece.color));
        // Spaces at its ends aren't drawn, and the letters between them are spread over what is left.
        let space = if piece.bold { 5. } else { 4. };
        let words = piece.text.trim_matches(' ');
        let lead = (piece.text.len() - piece.text.trim_start_matches(' ').len()) as f32;
        let trail = (piece.text.len() - piece.text.trim_end_matches(' ').len()) as f32;
        let at = if words.is_empty() {
            x
        } else {
            x + lead * space
        };
        let fit = (piece.x.is_some() && piece.width.is_some())
            .then_some(width - (lead + trail) * space)
            .filter(|fit| *fit > 1.);
        let words = match piece.obfuscated {
            true => scrambled(words, self.step, ix),
            false => words.to_owned(),
        };
        let base = y + RISE;
        let mut letter = |x: f32, y: f32, color: Hsla| {
            self.letters(&words, (x, y), 9., fit, piece.italic, color);
        };
        if let Some(outline) = way.outline.map(faded) {
            for (right, down) in [
                (-1., -1.),
                (0., -1.),
                (1., -1.),
                (-1., 0.),
                (1., 0.),
                (-1., 1.),
                (0., 1.),
                (1., 1.),
            ] {
                letter(at + right, base + down, outline);
            }
        } else if way.shadow {
            letter(at + 1., base + 1., shade);
            if piece.bold {
                letter(at + 1.75, base + 1., shade);
            }
        }
        letter(at, base, own);
        if piece.bold {
            letter(at + 0.75, base, own);
        }
        let shaded = way.shadow && way.outline.is_none();
        if piece.underlined && width > 0. {
            if shaded {
                self.rect(x + 1., y + 9., width, 1., shade);
            }
            self.rect(x, y + 8., width, 1., own);
        }
        if (piece.strikethrough || way.cut) && width > 0. {
            if shaded && !way.cut {
                self.rect(x + 1., y + 5., width, 1., shade);
            }
            match way.cut {
                true => self.rect(x, y + 4., width, 0.85, faded(hex(LOST_LINE))),
                false => self.rect(x, y + 4., width, 1., own),
            }
        }
        if piece.obfuscated && self.still && width > 0. {
            self.dashes((x, y + 8.5), width, false, 0.6, (1., 1.), own.opacity(0.7));
        }
    }

    /// What of a line has no room, from where it would go on.
    fn cut(&mut self, line: &Line, x: f32, y: f32, room: f32) {
        let first = line.cut.first().and_then(|piece| piece.x).unwrap_or(room);
        let moved: Vec<_> = line
            .cut
            .iter()
            .map(|piece| Piece {
                x: piece.x.map(|x| x - first),
                ..piece.clone()
            })
            .collect();
        self.pieces(&moved, x, y, CUT);
    }

    fn centered(&mut self, line: &Line, middle: f32, y: f32, way: Way) {
        let x = (middle - line_width(line, false) / 2.).floor();
        self.pieces(&line.pieces, x, y, way);
    }

    /// Nothing outside of this is drawn.
    fn within(&mut self, x: f32, y: f32, width: f32, height: f32, draw: impl FnOnce(&mut Pen)) {
        let bounds = Bounds::from_corners(self.place(x, y), self.place(x + width, y + height));
        let (at, zoom, scale, step, still, row) = (
            self.at, self.zoom, self.scale, self.step, self.still, self.row,
        );
        let mask = gpui::ContentMask { bounds };
        self.window.with_content_mask(Some(mask), |window| {
            draw(&mut Pen {
                at,
                zoom,
                scale,
                step,
                still,
                row,
                window,
            })
        });
    }
}

/// Fill, ground and light of a boss bar.
fn boss(color: &str) -> [u32; 3] {
    match color.to_ascii_lowercase().as_str() {
        "pink" => [0xec46b8, 0x4c163b, 0xf88ad6],
        "blue" => [0x3aa0f2, 0x15344f, 0x7cc4fa],
        "red" => [0xdf3d36, 0x4c1513, 0xf27873],
        "green" => [0x4bd44b, 0x184418, 0x89eb89],
        "yellow" => [0xe8d838, 0x4a4412, 0xf5ec7d],
        "purple" => [0x9f46df, 0x321647, 0xc683f2],
        _ => [0xebebeb, 0x484848, 0xffffff],
    }
}

/// A title is four times as large as other words, and what is wider than the screen then is cut off on both sides.
pub fn is_too_wide(title: &Line) -> bool {
    title.width.is_some_and(|width| width * 4. > 427.)
}

fn draw(shape: &Shape, frame: Frame, pen: &mut Pen) {
    let (width, height) = (frame.width, frame.height);
    let middle = width / 2.;
    match shape {
        Shape::Sign { .. } => boards::sign(shape, pen),
        Shape::Book { page: Some(_), .. } => boards::page(shape, pen),
        Shape::Book { .. } => cover(shape, pen),
        Shape::Item {
            id,
            name,
            lore,
            line_height,
        } => {
            tooltip(width, height, pen);
            if let Some(name) = name {
                pen.pieces(&name.pieces, 8., 7., SHADOW);
            } else if let Some(id) = id {
                pen.letters(id, (8., 14.5), 9., None, false, hex(0xaaaaaa));
            }
            let from = match name.is_some() || id.is_some() {
                true => 9. + line_height,
                false => 7.,
            };
            for (ix, line) in lore.iter().enumerate() {
                pen.pieces(&line.pieces, 8., from + ix as f32 * line_height, SHADOW);
            }
        }
        Shape::Tooltip {
            line_height, lines, ..
        } => {
            tooltip(width, height, pen);
            for (ix, line) in lines.iter().enumerate() {
                pen.pieces(&line.pieces, 8., 7. + ix as f32 * line_height, SHADOW);
            }
        }
        Shape::Display { .. } => display(shape, width, height, pen),
        Shape::Name { of, line, .. } => name(*of, line, width, height, pen),
        Shape::Chat {
            width: room,
            line_height,
            lines,
        } => {
            let boxed = chat_width(*room, lines);
            let cut = lines.iter().any(|line| !line.cut.is_empty());
            pen.rect(0., 0., width, height, hex(0x1f252b));
            let ground = if cut { boxed } else { width - 4. };
            pen.rect(2., 2., ground, height - 4., hexa(0, 0.56));
            if cut {
                let from = 2. + boxed;
                lost_lane(from, 2., width - from - 2., height - 4., pen);
                pen.dashes((from, 1.), height - 2., true, 1., (2., 1.), hex(LOST_LINE));
            }
            for (ix, line) in lines.iter().enumerate() {
                let y = 6. + ix as f32 * line_height;
                pen.pieces(&line.pieces, 6., y, SHADOW);
                if !line.cut.is_empty() {
                    let from = line.cut[0].x.unwrap_or(*room);
                    pen.cut(line, (4. + boxed).max(6. + from), y, *room);
                }
            }
        }
        Shape::Title { title, subtitle } => {
            pen.rect(0., 0., width, height, hex(0x1c2228));
            if title.as_ref().is_some_and(is_too_wide) {
                for x in [3., width - 3.] {
                    pen.dashes((x, 4.), height - 8., true, 1., (2., 1.5), hex(LOST_EDGE));
                }
            }
            if let Some(title) = title {
                pen.scale = 2.;
                let x = (middle - line_width(title, false)) / 2.;
                pen.pieces(&title.pieces, x, 4., SHADOW);
                pen.scale = 1.;
            }
            if let Some(subtitle) = subtitle {
                let y = match title {
                    Some(_) => 30.,
                    None => ((height - 10.) / 2.).floor(),
                };
                pen.centered(subtitle, middle, y, SHADOW);
            }
        }
        Shape::ActionBar { line } => {
            pen.rect(0., 0., width, height, hex(0x1c2228));
            pen.centered(line, middle, 6., SHADOW);
            let x = ((width - 144.) / 2.).floor();
            pen.boxed(
                [x, 21., 144., 10.],
                hexa(0, 0.45),
                0.75,
                hexa(0xffffff, 0.16),
            );
            for slot in 1..9 {
                let at = x + slot as f32 * 16. - 0.375;
                pen.rect(at, 21., 0.75, 10., hexa(0xffffff, 0.12));
            }
        }
        Shape::BossBar {
            line,
            color,
            overlay,
        } => {
            let [full, ground, light] = boss(color);
            let x = ((width - 182.) / 2.).floor();
            pen.rect(0., 0., width, height, hex(0x1c2228));
            pen.centered(line, middle, 4., SHADOW);
            pen.rect(x, 17., 182., 5., hex(ground));
            pen.rect(x, 17., 136., 5., hex(full));
            pen.rect(x, 17., 136., 1., hexa(light, 0.6));
            let notches: usize = overlay
                .strip_prefix("notched_")
                .and_then(|number| number.parse().ok())
                .unwrap_or(0);
            for notch in 1..notches {
                let at = (notch as f32 * 182. / notches as f32).round();
                pen.rect(x + at, 17., 1., 5., hexa(0x181818, 0.75));
            }
        }
        Shape::Sidebar {
            title,
            entries,
            width: room,
            line_height,
        } => {
            let entries = &entries[..entries.len().min(ENTRIES)];
            let inner = room.unwrap_or(width - 12.).ceil().max(48.);
            let wide = (inner + 4.).min(width - 8.);
            let x = ((width - wide) / 2.).floor();
            let from = x + 2.;
            let own = |line: &Line| {
                line.pieces
                    .iter()
                    .any(|piece| piece.x.is_some_and(|x| x > 0.))
            };
            pen.rect(0., 0., width, height, hex(0x1c2228));
            let mut y = 5.;
            if let Some(title) = title {
                pen.rect(x, 3., wide, line_height + 2., hexa(0, 0.4));
                let aside = match own(title) {
                    true => 0.,
                    false => ((inner - line_width(title, false)) / 2.).floor().max(0.),
                };
                pen.pieces(&title.pieces, from + aside, 5., Way::default());
                y += line_height + 1.;
            }
            if !entries.is_empty() {
                let high = entries.len() as f32 * line_height + 2.;
                pen.rect(x, y - 1., wide, high, hexa(0, 0.3));
            }
            for (ix, (name, score)) in entries.iter().enumerate() {
                let y = y + ix as f32 * line_height;
                pen.pieces(&name.pieces, from, y, Way::default());
                if let Some(score) = score {
                    let at = match own(score) {
                        true => from,
                        false => from.max(x + wide - line_width(score, false)),
                    };
                    pen.pieces(&score.pieces, at, y, Way::default());
                }
            }
        }
        Shape::Dialog { .. } => dialog(shape, width, height, pen),
        Shape::Advancement {
            frame: goal,
            title,
            description,
            ..
        } => {
            let edge = hex(match goal {
                Goal::Challenge => 0xc864e0,
                Goal::Goal => 0x70c2e8,
                Goal::Task => 0xb8b8b8,
            });
            pen.boxed(
                [1., 1., width - 2., height - 2.],
                hex(0x212121),
                1.,
                hex(0x555555),
            );
            pen.edge(3., 3., width - 6., height - 6., 0.75, hex(0x363636));
            pen.boxed([8., 8., 20., 20.], hex(0x383838), 1.2, edge);
            pen.rect(13., 13., 10., 10., edge.opacity(0.65));
            for (ix, line) in title.iter().enumerate() {
                pen.pieces(&line.pieces, 34., 7. + ix as f32 * 10., SHADOW);
            }
            let below = 10. + title.len().max(1) as f32 * 10.;
            for (ix, line) in description.iter().enumerate() {
                pen.pieces(&line.pieces, 34., below + ix as f32 * 10., SHADOW);
            }
        }
        Shape::Text { lines } => {
            pen.boxed(
                [1., 1., width - 2., height - 2.],
                hex(0x1e2228),
                0.75,
                hex(0x3b4049),
            );
            for (ix, line) in lines.iter().enumerate() {
                pen.pieces(&line.pieces, 8., 7. + ix as f32 * 10., SHADOW);
            }
        }
    }
}

/// The violet box behind a tooltip.
fn tooltip(width: f32, height: f32, pen: &mut Pen) {
    pen.rect(1., 1., width - 2., height - 2., hexa(0x100010, 0.95));
    pen.edge(2., 2., width - 4., height - 4., 1., hex(0x2d0a63));
    pen.rect(2., 1.5, width - 4., 1., hexa(0x5000ff, 0.55));
}

/// Where what has no room would stand.
fn lost_lane(x: f32, y: f32, width: f32, height: f32, pen: &mut Pen) {
    if width > 4. {
        pen.rect(x, y, width, height, hex(LOST_GROUND));
        pen.dashed([x, y, width, height], 0.75, (2., 1.5), hex(LOST_EDGE));
    }
}

/// A book that is closed, with its title.
fn cover(shape: &Shape, pen: &mut Pen) {
    let Shape::Book {
        signed,
        title,
        author,
        generation,
        ..
    } = shape
    else {
        return;
    };
    pen.rect(2., 2., 156., 172., hex(0x4f3422));
    pen.rect(4., 4., 152., 168., hex(0x6b472f));
    pen.rect(8., 6., 144., 164., hex(0xd9c69e));
    pen.rect(10., 8., 140., 160., hex(0xf3e8ce));
    pen.rect(10., 8., 5., 160., hex(0xe5d5b3));
    pen.rect(15., 8., 1., 160., hex(0xcbb78e));
    pen.edge(8., 6., 144., 164., 1., hex(0x8c6d4a));
    pen.boxed([22., 22., 116., 132.], hex(0x6e2d2c), 1., hex(0x3e1717));
    pen.edge(25., 25., 110., 126., 1., hex(0xc89e4e));
    pen.boxed([32., 48., 96., 44.], hex(0x2a1515), 0.75, hex(0xc89e4e));
    if let Some(title) = title {
        let x = (80. - line_width(title, false) / 2.).floor().max(36.);
        pen.pieces(&title.pieces, x, 60., SHADOW);
    }
    if let Some(author) = author {
        let x = (80. - (line_width(author, false) + 16.) / 2.)
            .floor()
            .max(34.);
        pen.letters("by", (x, 108.5), 9., None, false, hex(0xd8c8a8));
        pen.pieces(&author.pieces, x + 16., 101., Way::default());
    }
    if *signed {
        // The game says it in the player's language; what it says in English is known everywhere.
        let which = match generation {
            0 => "Original",
            1 => "Copy of original",
            2 => "Copy of a copy",
            _ => "Tattered",
        };
        let wide = which.len() as f32 * 5.;
        pen.letters(
            which,
            (80. - wide / 2., 138.),
            9.,
            Some(wide),
            false,
            hex(0xc8b08a),
        );
    }
}

fn display(shape: &Shape, width: f32, height: f32, pen: &mut Pen) {
    let Shape::Display {
        line_height,
        align,
        background,
        opacity,
        shadow,
        lines,
        ..
    } = shape
    else {
        return;
    };
    let words = widest(lines, true).max(20.);
    let wide = (words + 2.).min(width - 12.);
    let high = lines.len().max(1) as f32 * line_height + 2.;
    let (x, y) = (
        ((width - wide) / 2.).floor(),
        ((height - high) / 2.).floor(),
    );
    pen.rect(0., 0., width, height, hex(0x252c34));
    let ground = (height * 0.62).floor();
    pen.rect(0., ground, width, height - ground, hex(0x1d2428));
    match background {
        Some(background) => pen.rect(x, y, wide, high, color(background)),
        None => pen.dashed([x, y, wide, high], 0.6, (2., 2.), hexa(0xffffff, 0.14)),
    }
    let way = Way {
        shadow: *shadow,
        opacity: Some((opacity / 255.).clamp(0.12, 1.)),
        ..Way::default()
    };
    for (ix, line) in lines.iter().enumerate() {
        let free = (words - line_width(line, false)).max(0.);
        let own = line
            .pieces
            .iter()
            .any(|piece| piece.x.is_some_and(|x| x > 0.));
        let aside = match align {
            _ if own => 0.,
            Align::Left => 0.,
            Align::Center => free / 2.,
            Align::Right => free,
        };
        pen.pieces(
            &line.pieces,
            x + 1. + aside,
            y + 1. + ix as f32 * line_height,
            way,
        );
    }
}

fn name(of: Named, line: &Line, width: f32, height: f32, pen: &mut Pen) {
    let words = line_width(line, false);
    match of {
        Named::Container => {
            pen.rect(0., 0., width, height, hex(0xc6c6c6));
            pen.rect(0., 0., width, 2., hex(0xffffff));
            pen.rect(0., 0., 2., height, hex(0xffffff));
            pen.rect(0., height - 2., width, 2., hex(0x555555));
            pen.rect(width - 2., 0., 2., height, hex(0x555555));
            for slot in 0..9 {
                let x = 7. + slot as f32 * 18.;
                if x + 16. < width - 6. {
                    pen.rect(x, 18., 16., 16., hex(0x8b8b8b));
                    pen.rect(x, 18., 16., 1., hex(0x373737));
                    pen.rect(x, 18., 1., 16., hex(0x373737));
                    pen.rect(x, 33., 16., 1., hexa(0xffffff, 0.65));
                    pen.rect(x + 15., 18., 1., 16., hexa(0xffffff, 0.65));
                }
            }
            pen.pieces(&line.pieces, 8., 6., Way::default());
        }
        Named::Map => {
            let wide = (words + 6.).min(width - 12.);
            let (x, middle) = (((width - wide) / 2.).floor(), (width / 2.).floor());
            pen.rect(0., 0., width, height, hex(0xd7c496));
            pen.rect(2., 2., (width * 0.42).floor(), 14., hexa(0xa2b476, 0.5));
            pen.rect(
                (width * 0.64).floor(),
                2.,
                (width * 0.34).floor(),
                18.,
                hexa(0x6d92ba, 0.45),
            );
            pen.rect(2., 26., (width * 0.3).floor(), 14., hexa(0xc7b27f, 0.55));
            pen.edge(1., 1., width - 2., height - 2., 1., hex(0x967e4f));
            pen.rect(middle - 4., 6., 8., 10., hex(0x231c15));
            pen.rect(middle - 3., 7., 6., 8., hex(0xc94f44));
            pen.rect(middle - 2., 8., 4., 2., hex(0xe9c88b));
            pen.rect(middle - 1., 16., 2., 3., hex(0x59432d));
            pen.rect(x, 22., wide, 12., hexa(0x14110e, 0.72));
            pen.pieces(&line.pieces, x + 3., 24., Way::default());
        }
        Named::Entity => {
            let wide = words + 6.;
            let x = ((width - wide) / 2.).floor();
            pen.rect(0., 0., width, height, hex(0x28313a));
            pen.rect(x, 6., wide, 12., hexa(0, 0.25));
            pen.pieces(&line.pieces, x + 3., 7., Way::default());
        }
    }
}

/// A button of a dialog: its ground, the light above and the shade below.
fn pushed(at: [f32; 4], [ground, light, shade]: [u32; 3], label: &Line, pen: &mut Pen) {
    let [x, y, width, height] = at;
    pen.boxed(at, hex(ground), 1., hex(0x101114));
    pen.rect(x + 1., y + 1., width - 2., 1., hex(light));
    pen.rect(x + 1., y + height - 2., width - 2., 1., hex(shade));
    let words = line_width(label, false);
    pen.within(x + 2., y, (width - 4.).max(4.), height, |pen| {
        let from = x + ((width - words) / 2.).floor().max(4.);
        pen.pieces(&label.pieces, from, y + 5., SHADOW)
    });
}

fn dialog(shape: &Shape, width: f32, height: f32, pen: &mut Pen) {
    let Shape::Dialog {
        title,
        body,
        inputs,
        buttons,
        columns,
        exit,
    } = shape
    else {
        return;
    };
    let (inner, middle) = (width - 20., width / 2.);
    pen.rect(0., 0., width, height, hex(0x18191d));
    pen.edge(2., 2., width - 4., height - 4., 1., hex(0x454852));
    let mut y = 12.;
    if let Some(title) = title {
        pen.centered(title, middle, y, SHADOW);
        y += 16.;
    }
    for body in body {
        let item = body.item.is_some();
        let words = widest(&body.lines, false);
        let wide = match (item, words > 0.) {
            (true, true) => (20. + body.width.min(words)).min(inner),
            (true, false) => 16.,
            (false, _) => body.width.min(inner),
        };
        let x = ((width - wide) / 2.).floor();
        let high = body_height(item, body.lines.len());
        if item {
            pen.boxed([x, y, 16., 16.], hex(0x2c2f36), 0.75, hex(0x666b78));
            pen.rect(x + 1., y + 1., 14., 1., hex(0x181a1f));
            pen.rect(x + 1., y + 1., 1., 14., hex(0x181a1f));
            // Something with a gleam on it: what it is, the map says only by its name.
            for row in 0..10 {
                let half = 5. - (row as f32 - 4.5).abs();
                pen.rect(
                    x + 8. - half,
                    y + 3. + row as f32,
                    half * 2.,
                    1.,
                    hex(0xd7b86a),
                );
            }
            pen.rect(x + 7., y + 6., 2., 2., hex(0xfff0be));
        }
        let down = match item && body.lines.len() == 1 {
            true => ((high - 10.) / 2.).floor(),
            false => 0.,
        };
        let from = x + if item { 20. } else { 0. };
        for (ix, line) in body.lines.iter().enumerate() {
            pen.pieces(&line.pieces, from, y + down + ix as f32 * 10., SHADOW);
        }
        y += high + if item { 8. } else { 6. };
    }
    for entry in inputs {
        let wide = entry.width.min(inner);
        let x = ((width - wide) / 2.).floor();
        if has_label_above(entry) {
            if let Some(label) = &entry.label {
                pen.pieces(&label.pieces, x, y, SHADOW);
            }
            y += 11.;
        }
        input(entry, [x, y, wide, 20.], width, inner, pen);
        y += 26.;
    }
    let columns = (*columns).max(1);
    if !buttons.is_empty() {
        let gaps = (columns - 1) as f32 * 4.;
        let most = buttons
            .iter()
            .map(|button| button.width)
            .fold(64., f32::max);
        let wide = most.min(((inner - gaps) / columns as f32).floor());
        let from = ((width - columns as f32 * wide - gaps) / 2.).floor();
        for (ix, button) in buttons.iter().enumerate() {
            let x = from + (ix % columns) as f32 * (wide + 4.);
            let at = [
                x,
                y + (ix / columns) as f32 * 24.,
                button.width.min(wide),
                20.,
            ];
            pushed(at, [0x5e616a, 0x8e929d, 0x3c3f46], &button.label, pen);
        }
        y += buttons.len().div_ceil(columns) as f32 * 24. + 4.;
    }
    if let Some(exit) = exit {
        let wide = exit.width.min(inner);
        let at = [((width - wide) / 2.).floor(), y, wide, 20.];
        pushed(at, [0x50535b, 0x7d818b, 0x35373d], &exit.label, pen);
    }
}

fn input(entry: &Entry, at: [f32; 4], width: f32, inner: f32, pen: &mut Pen) {
    let [x, y, wide, high] = at;
    let empty = Line::default();
    let label = entry.label.as_ref().unwrap_or(&empty);
    let words = line_width(label, false);
    match entry.of {
        Input::Text => pen.boxed(at, hex(0x0d0e11), 1., hex(0x8a8f9c)),
        Input::Boolean => {
            let pair = match &entry.label {
                Some(_) => (22. + words).min(inner),
                None => 17.,
            };
            let x = ((width - pair) / 2.).floor();
            pen.boxed([x, y + 2., 16., 16.], hex(0x101114), 1., hex(0x8a8f9c));
            // A tick, in the steps it has in the game.
            for (right, down) in [
                (3., 9.),
                (4., 10.),
                (5., 11.),
                (6., 12.),
                (7., 11.),
                (8., 10.),
                (9., 9.),
                (10., 8.),
                (11., 7.),
            ] {
                pen.rect(x + right, y + down, 1.6, 1.6, hex(0xa6c875));
            }
            pen.pieces(&label.pieces, x + 21., y + 5., SHADOW);
        }
        Input::NumberRange => {
            let knob = x + (wide * 0.24).floor().max(2.);
            pen.boxed(at, hex(0x3a3d46), 1., hex(0x101114));
            pen.rect(x + 1., y + 1., wide - 2., 1., hex(0x2a2d34));
            pen.boxed([knob, y + 1., 8., 18.], hex(0x585c68), 0.6, hex(0x22242a));
            pen.rect(knob + 1., y + 1.5, 6., 1., hex(0x858a99));
            pen.rect(knob + 1., y + 17.5, 6., 1., hex(0x373a42));
            pen.within(x + 2., y, (wide - 4.).max(4.), high, |pen| {
                let from = x + ((wide - words) / 2.).floor().max(4.);
                pen.pieces(&label.pieces, from, y + 5., SHADOW)
            });
        }
        Input::SingleOption => {
            let option = entry.options.first();
            let own = option.map_or(0., |option| line_width(option, false));
            let both = option.is_some() && entry.label.is_some();
            let colon = if both { 7. } else { 0. };
            let from = x + ((wide - words - colon - own) / 2.).floor().max(4.);
            pen.boxed(at, hex(0x5b5f6a), 1., hex(0x101114));
            pen.rect(x + 1., y + 1., wide - 2., 1., hex(0x8c909c));
            pen.rect(x + 1., y + 18., wide - 2., 1., hex(0x3c3f46));
            pen.within(x + 2., y, (wide - 4.).max(4.), high, |pen| {
                pen.pieces(&label.pieces, from, y + 5., SHADOW);
                if both {
                    pen.letters(
                        ":",
                        (from + words + 1., y + 13.5),
                        9.,
                        None,
                        false,
                        hex(0x3f3f3f),
                    );
                    pen.letters(
                        ":",
                        (from + words, y + 12.5),
                        9.,
                        None,
                        false,
                        hex(0xffffff),
                    );
                }
                if let Some(option) = option {
                    pen.pieces(&option.pieces, from + words + colon, y + 5., SHADOW);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &'static str, width: f32) -> Line {
        Line {
            pieces: vec![Piece {
                text: words.into(),
                x: Some(0.),
                width: Some(width),
                ..Piece::default()
            }],
            width: Some(width),
            cut: Vec::new(),
        }
    }

    #[test]
    fn what_has_no_room_gets_a_lane_of_its_own() {
        let chat = |lines| Shape::Chat {
            width: 320.,
            line_height: 9.,
            lines,
        };
        let whole = frame(&chat(vec![line("성문", 30.)]));
        assert_eq!((whole.width, whole.height), (168., 21.));
        let mut long = line("성문", 30.);
        long.cut = line("넘침", 40.).pieces;
        long.cut[0].x = Some(30.);
        assert_eq!(frame(&chat(vec![long])).width, 168. + 50.);
    }

    #[test]
    fn pixels_stay_square_while_there_is_room() {
        let frame = Frame {
            width: 100.,
            height: 50.,
            most: 4.,
        };
        assert_eq!(frame.zoom(430., 340.), 4.);
        assert_eq!(frame.zoom(330., 340.), 3.);
        assert_eq!(frame.zoom(900., 900.), 4.);
        assert_eq!(frame.zoom(80., 340.), 0.8);
    }

    #[test]
    fn colours_are_read_as_the_game_writes_them() {
        assert_eq!(color("#a6c875"), hex(0xa6c875));
        assert_eq!(color("#00000080"), hexa(0, 128. / 255.));
        assert_eq!(shadow_of("#fcfcfc"), hex(0x3f3f3f));
        assert_eq!(scrambled("a b", 13, 0).chars().nth(1), Some(' '));
    }
}
