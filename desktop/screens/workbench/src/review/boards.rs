//! A sign and a page of a book, which words stand on, in the game's own pixels.
//!
//! Wood and paper look the same whether the program is dark or light, so none of these colours is one of its own.

use gpui::Hsla;
use moru_ui::{hex, mix};

use super::drawn::{Pen, Way, color};
use crate::data::look::{Line, Shape};

const TIMBER: u32 = 0xc9a27c;
const HONEY: u32 = 0xe3b86a;
const DARK: u32 = 0x201f1c;
const SHEET: u32 = 0xfaf8f2;
const METAL: u32 = 0x97948a;
const RED: u32 = 0xb53b29;

fn paper() -> Hsla {
    mix(hex(0xece4cf), 0.63, hex(SHEET))
}

/// The colour of a wood's planks.
fn planks(wood: Option<&str>) -> Hsla {
    let name = wood.unwrap_or("oak").trim_start_matches("minecraft:");
    match name {
        "spruce" => mix(hex(TIMBER), 0.52, hex(0x4b4231)),
        "birch" => mix(hex(0xded5bd), 0.66, hex(HONEY)),
        "crimson" => mix(hex(0xc48f9c), 0.52, hex(0x3a3830)),
        "warped" => mix(hex(0x8fa8c4), 0.52, hex(0x2f3826)),
        "jungle" => hex(0xa87854),
        "acacia" => hex(0xb46237),
        "dark_oak" => hex(0x4c321c),
        "mangrove" => hex(0x7d3933),
        "cherry" => hex(0xe3b8b2),
        "bamboo" => hex(0xcfb758),
        "pale_oak" => hex(0xddd9d1),
        _ => mix(hex(TIMBER), 0.44, hex(HONEY)),
    }
}

/// What something of one colour is painted with, lit from its left and from above.
struct Paint {
    ground: Hsla,
    light: Hsla,
    shade: Hsla,
    rim: Hsla,
}

impl Paint {
    fn of(ground: Hsla) -> Self {
        Self {
            ground,
            light: mix(ground, 0.52, paper()),
            shade: mix(ground, 0.68, hex(DARK)),
            rim: mix(ground, 0.43, hex(DARK)),
        }
    }
}

/// How large a sign or a page is, and where on it the words are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    /// All of what is drawn.
    pub size: (f32, f32),
    /// In from its left and its top.
    pub words: (f32, f32),
    pub width: f32,
    pub pitch: f32,
    pub lines: usize,
}

/// Lines on a sign, and on a page.
const SIGN: usize = 4;
const PAGE: usize = 14;

impl Board {
    /// `None` for what is neither a sign nor a page.
    pub fn of(shape: &Shape) -> Option<Self> {
        match shape {
            Shape::Sign {
                hanging,
                wall,
                width,
                line_height,
                ..
            } => {
                let chain = if *hanging { 10. } else { 0. };
                let post = if *hanging || *wall { 0. } else { 6. };
                let high = SIGN as f32 * line_height + 12.;
                Some(Self {
                    size: (width + 16., chain + high + post),
                    words: (8., chain + 6.),
                    width: *width,
                    pitch: *line_height,
                    lines: SIGN,
                })
            }
            Shape::Book {
                page: Some(_),
                width,
                line_height,
                ..
            } => Some(Self {
                size: (138., 144.),
                words: (13., 9.),
                width: *width,
                pitch: *line_height,
                lines: PAGE,
            }),
            _ => None,
        }
    }

    pub fn is_page(&self) -> bool {
        self.lines == PAGE
    }

    /// A sign that hangs.
    pub fn is_narrow(&self) -> bool {
        self.size.0 < 100.
    }
}

/// Whether some of the line has no room.
pub fn is_cut(line: &Line) -> bool {
    !line.cut.is_empty()
}

pub(super) fn sign(shape: &Shape, pen: &mut Pen) {
    let (
        Shape::Sign {
            wood,
            hanging,
            wall,
            glowing,
            outline,
            lines,
            ..
        },
        Some(board),
    ) = (shape, Board::of(shape))
    else {
        return;
    };
    let wood = Paint::of(planks(wood.as_deref()));
    let wide = board.size.0;
    let high = SIGN as f32 * board.pitch + 12.;
    let top = board.words.1 - 6.;
    if !hanging && !wall {
        let middle = wide / 2.;
        pen.rect(middle - 5., high, 10., 6., wood.rim);
        pen.rect(middle - 4., high + 1., 7., 5., wood.shade);
    }
    pen.rect(0., top, wide, high, wood.rim);
    pen.rect(1., top + 1., wide - 2., high - 2., wood.shade);
    pen.rect(1., top + 1., wide - 3., high - 4., wood.ground);
    pen.rect(1., top + 1., wide - 3., 1., wood.light);
    pen.rect(1., top + 2., 1., high - 6., wood.light);
    let scratch = wood.shade.opacity(0.5);
    for (x, y, long) in [
        (3., 4., 13.),
        (wide - 29., 3., 19.),
        (11., high - 5., 25.),
        (wide - 19., high - 5., 14.),
    ] {
        pen.rect(x, top + y, long, 1., scratch);
    }
    for line in 0..SIGN {
        plank(line, wide, board, &wood, pen);
    }
    for x in [3., wide - 6.] {
        for y in [4., high - 8.] {
            pen.rect(x, top + y + 1., 3., 2., wood.rim);
            pen.rect(x, top + y, 2., 1., wood.light);
        }
    }
    if *hanging {
        for x in [10., wide - 14.] {
            chain(x, top, pen);
        }
    }

    let light = planks_are_dark(wood.ground);
    let guide = if light { hex(SHEET) } else { hex(DARK) };
    guides(lines, board, guide, 0., pen);
    let around = outline.as_ref().map_or(hex(0xf0ebcc), |code| color(code));
    let way = Way::on_sign(glowing.then_some(around));
    let (left, from) = board.words;
    for (ix, line) in lines.iter().take(SIGN).enumerate() {
        pen.pieces(&line.pieces, left, from + ix as f32 * board.pitch, way);
    }
}

fn planks_are_dark(ground: Hsla) -> bool {
    let of = gpui::Rgba::from(ground);
    of.r * 0.299 + of.g * 0.587 + of.b * 0.114 < 0.5
}

/// The grain behind a line, the other way round on every second one, and the gap above it.
fn plank(line: usize, wide: f32, board: Board, wood: &Paint, pen: &mut Pen) {
    let y = board.words.1 + line as f32 * board.pitch;
    if line > 0 {
        pen.rect(1., y, wide - 2., 1., wood.rim.opacity(0.46));
        pen.rect(2., y + 1., wide - 4., 1., wood.light.opacity(0.48));
    }
    let end = wide - 20.;
    let dark = [
        (0., 2., 11.),
        (9., 3., 10.),
        (24., 7., 15.),
        (35., 6., 15.),
        (57., 3., 8.),
        (64., 2., 5.),
        (end, 6., 10.),
        (end + 9., 5., 7.),
    ];
    let light = [
        (0., 6., 7.),
        (16., 1., 15.),
        (35., 4., 20.),
        (wide - 24., 1., 14.),
        (wide - 14., 8., 10.),
    ];
    let marks = dark.map(|at| (at, wood.shade));
    for ((x, down, long), color) in marks.into_iter().chain(light.map(|at| (at, wood.light))) {
        let x = match line % 2 {
            0 => 2. + x,
            _ => wide - 2. - x - long,
        };
        pen.rect(x, y + down, long, 1., color.opacity(0.22));
    }
}

/// Two links between a sign and what it hangs from.
fn chain(x: f32, top: f32, pen: &mut Pen) {
    let metal = hex(METAL);
    for (across, down, wide, high) in [
        (-1., -10., 2., 5.),
        (3., -10., 2., 5.),
        (-1., -7., 6., 2.),
        (-1., -3., 6., 2.),
        (-1., 2., 6., 2.),
        (-1., -3., 2., 7.),
        (3., -3., 2., 7.),
        (1., -7., 2., 6.),
    ] {
        pen.rect(x + across, top + down, wide, high, metal);
    }
    let gleam = paper().opacity(0.65);
    pen.rect(x - 1., top - 10., 1., 4., gleam);
    pen.rect(x - 1., top - 2., 1., 4., gleam);
}

/// Dots around the room for words and between its lines, red around those that need more of it. Their thickness is the
/// screen's, however large the rest is drawn.
fn guides(lines: &[Line], board: Board, color: Hsla, margin: f32, pen: &mut Pen) {
    let one = 1. / pen.unit();
    let (x, y) = board.words;
    let (left, wide) = (x - 0.7, board.width + 1.4);
    let high = board.pitch * board.lines as f32 + 2. * margin;
    let dots = (5. * one, 4. * one);
    let around = [left, y - margin, wide, high];
    pen.dashed(around, 1.3 * one, dots, color.opacity(0.6));
    if board.lines == PAGE {
        return;
    }
    for (ix, line) in lines.iter().enumerate().take(board.lines) {
        let top = y + ix as f32 * board.pitch;
        if is_cut(line) {
            let dots = (6. * one, 3. * one);
            pen.dashed([left, top, wide, board.pitch], 2. * one, dots, hex(RED));
        } else if ix > 0 && !is_cut(&lines[ix - 1]) {
            let between = color.opacity(0.35);
            pen.dashes((x, top), board.width, false, 1.3 * one, dots, between);
        }
    }
}

pub(super) fn page(shape: &Shape, pen: &mut Pen) {
    let (Shape::Book { lines, over, .. }, Some(board)) = (shape, Board::of(shape)) else {
        return;
    };
    let cover = Paint::of(hex(TIMBER));
    let edge = mix(hex(TIMBER), 0.48, paper());
    let sheet = hex(SHEET);
    let rim: &[[f32; 4]] = &[[1., 1., 134., 142.], [135., 3., 2., 138.]];
    for (color, rects) in [
        (cover.rim, rim),
        (cover.shade, &[[2., 2., 132., 140.], [134., 3., 2., 137.]]),
        (cover.ground, &[[4., 2., 128., 138.], [132., 3., 2., 135.]]),
        (paper(), &[[6., 2., 126., 135.], [132., 3., 1., 133.]]),
        (
            edge,
            &[
                [3., 2., 2., 137.],
                [6., 2., 1., 136.],
                [8., 3., 1., 133.],
                [10., 3., 1., 133.],
                [132., 5., 1., 130.],
                [8., 138., 123., 1.],
            ],
        ),
        (
            sheet,
            &[
                [11., 2., 120., 1.],
                [131., 4., 1., 130.],
                [8., 136., 122., 1.],
                [9., 139., 122., 1.],
            ],
        ),
        (cover.shade, &[[1., 6., 2., 5.], [1., 128., 2., 5.]]),
        // The shadow of the ribbon, and the ribbon.
        (
            edge,
            &[
                [115., 2., 8., 4.],
                [115., 6., 3., 1.],
                [120., 6., 3., 1.],
                [115., 7., 1., 1.],
                [122., 7., 1., 1.],
            ],
        ),
        (
            hex(0x295c91),
            &[
                [114., 0., 8., 5.],
                [114., 5., 3., 1.],
                [119., 5., 3., 1.],
                [114., 6., 1., 1.],
                [121., 6., 1., 1.],
            ],
        ),
        (hex(0x93b4d6), &[[115., 1., 1., 5.]]),
    ] {
        for [x, y, wide, high] in rects {
            pen.rect(*x, *y, *wide, *high, color);
        }
    }
    guides(lines, board, hex(DARK), 1., pen);
    let (x, y) = board.words;
    if !over.is_empty() {
        // The lower edge of the book, not a line below its last words.
        pen.rect(1., 141., 134., 3., hex(RED));
    }
    for (ix, line) in lines.iter().take(PAGE).enumerate() {
        pen.pieces(&line.pieces, x, y + ix as f32 * board.pitch, Way::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::look::Piece;

    fn sign(hanging: bool, wall: bool) -> Shape {
        Shape::Sign {
            wood: None,
            hanging,
            wall,
            back: false,
            glowing: false,
            outline: None,
            width: if hanging { 60. } else { 90. },
            line_height: if hanging { 9. } else { 10. },
            lines: vec![Line::default(); 4],
        }
    }

    #[test]
    fn a_sign_is_as_large_as_what_it_stands_on_or_hangs_from() {
        let size =
            |hanging, wall| Board::of(&sign(hanging, wall)).map(|board| (board.size, board.words));
        assert_eq!(size(false, true), Some(((106., 52.), (8., 6.))));
        assert_eq!(size(false, false), Some(((106., 58.), (8., 6.))));
        assert_eq!(size(true, true), Some(((76., 58.), (8., 16.))));
        assert_eq!(Board::of(&Shape::default()), None);
    }

    #[test]
    fn a_line_is_cut_when_something_of_it_has_no_room() {
        assert!(!is_cut(&Line::default()));
        assert!(is_cut(&Line {
            cut: vec![Piece::default()],
            ..Line::default()
        }));
    }
}
