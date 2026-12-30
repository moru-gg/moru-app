//! Whether what a font has for a letter is that letter. Maps put icons, keys
//! and frames where a font has its letters, and words made of those say
//! nothing.

use std::sync::LazyLock;

/// The letters as small as they can be drawn, row by row, and once more those
/// that are drawn in another way just as often.
pub(in crate::world) const LETTERS: &str = "\
A .###. #...# #...# ##### #...# #...# #...#
A ..#.. ..#.. .#.#. .#.#. ##### #...# #...#
B ####. #...# #...# ####. #...# #...# ####.
C .###. #...# #.... #.... #.... #...# .###.
D ####. #...# #...# #...# #...# #...# ####.
E ##### #.... #.... ####. #.... #.... #####
F ##### #.... #.... ####. #.... #.... #....
G .###. #...# #.... #.### #...# #...# .###.
G .###. #...# #.... #.... #..## #...# .####
H #...# #...# #...# ##### #...# #...# #...#
I ### .#. .#. .#. .#. .#. ###
I # # # # # # #
J ....# ....# ....# ....# ....# #...# .###.
J .### ..#. ..#. ..#. ..#. ..#. ##..
K #...# #..#. #.#.. ##... #.#.. #..#. #...#
L #.... #.... #.... #.... #.... #.... #####
M #...# ##.## #.#.# #.#.# #...# #...# #...#
M #...# ##.## ##.## #.#.# #.#.# #...# #...#
N #...# ##..# #.#.# #..## #...# #...# #...#
O .###. #...# #...# #...# #...# #...# .###.
P ####. #...# #...# ####. #.... #.... #....
Q .###. #...# #...# #...# #.#.# #..#. .##.#
Q .###. #...# #...# #...# #...# .###. ...##
R ####. #...# #...# ####. #.#.. #..#. #...#
S .#### #.... #.... .###. ....# ....# ####.
T ##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#..
U #...# #...# #...# #...# #...# #...# .###.
V #...# #...# #...# #...# #...# .#.#. ..#..
W #...# #...# #...# #.#.# #.#.# ##.## #...#
W #.#.# #.#.# #.#.# #.#.# #.#.# .#.#. .#.#.
X #...# #...# .#.#. ..#.. .#.#. #...# #...#
Y #...# #...# .#.#. ..#.. ..#.. ..#.. ..#..
Z ##### ....# ...#. ..#.. .#... #.... #####
a .###. ....# .#### #...# .####
a .#### #...# #...# #..## .##.#
b #.... #.... #.##. ##..# #...# #...# ####.
c .###. #...# #.... #...# .###.
d ....# ....# .##.# #..## #...# #...# .####
e .###. #...# ##### #.... .####
f ..## .#.. #### .#.. .#.. .#.. .#..
f .### #... ###. #... #... #... #...
g .#### #...# #...# .#### ....# ####.
g .###. #...# .###. #.... .#### #...# .###.
h #.... #.... #.##. ##..# #...# #...# #...#
i # . # # # # #
i .#. ... ##. .#. .#. .#. ###
j ...# .... ...# ...# ...# ...# #..# .##.
k #... #... #..# #.#. ##.. #.#. #..#
l #. #. #. #. #. #. .#
l # # # # # # #
l .#. .#. .#. .#. .#. .#. ###
m ##.#. #.#.# #.#.# #...# #...#
n ####. #...# #...# #...# #...#
o .###. #...# #...# #...# .###.
p #.##. ##..# #...# ####. #.... #....
q .##.# #..## #...# .#### ....# ....#
r #.##. ##..# #.... #.... #....
r #.# ##. #.. #.. #..
s .#### #.... .###. ....# ####.
t .#. ### .#. .#. .#. .#. ..#
t .#.. .#.. #### .#.. .#.. .#.. ..##
u #...# #...# #...# #...# .####
v #...# #...# #...# .#.#. ..#..
w #...# #...# #.#.# #.#.# .####
w #.#.# #.#.# #.#.# .#.#. .#.#.
x #...# .#.#. ..#.. .#.#. #...#
y #...# #...# #...# .#### ....# ####.
y #...# #...# .#.#. .#.#. ..#.. ..#.. ##...
z ##### ...#. ..#.. .#... #####";

/// Two drawings of any size are held against each other on so many squares
/// across, and down.
const GRID: usize = 8;
/// How alike a drawing has to be to the letter it stands for. In the fonts of
/// maps nine letters in ten are, and of pictures of anything else two in a
/// hundred.
const ALIKE: f32 = 0.4;
/// Of a pixel that can be seen less than a tenth, the game draws nothing.
const SEEN: u8 = 26;
/// How far red, green and blue are apart in a colour that is no grey. The
/// game paints letters in the colour of their text, so they have none.
const COLOURED: u8 = 48;
/// As far apart are the tones of a letter on a ground of its own.
const TWO_TONES: u32 = 40;
/// Pixels of the game's interface that no text is high.
const LARGE: f32 = 40.0;

/// What there is in the place of a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sight {
    Nothing,
    Letter,
    /// Something else, or a letter of which nobody here knows how it looks.
    /// `loud`: with colours of its own, or larger than any text.
    Other {
        loud: bool,
    },
}

impl Sight {
    /// What `pixel` has in red, green, blue and how much of it is seen, on
    /// `size` pixels that the game draws `height` high.
    pub fn of(
        c: char,
        size: (usize, usize),
        height: f32,
        pixel: &dyn Fn(usize, usize) -> [u8; 4],
    ) -> Self {
        let seen = |[.., seen]: [u8; 4]| seen >= SEEN;
        let light =
            |[r, g, b, _]: [u8; 4]| (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10;
        let (mut drawn, mut coloured) = (0, 0);
        let (mut dark, mut bright) = (u32::MAX, 0);
        for at in (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))) {
            let pixel = pixel(at.0, at.1);
            if !seen(pixel) {
                continue;
            }
            let [r, g, b, _] = pixel;
            drawn += 1;
            coloured += usize::from(r.max(g).max(b) - r.min(g).min(b) >= COLOURED);
            (dark, bright) = (dark.min(light(pixel)), bright.max(light(pixel)));
        }
        if drawn == 0 {
            return Sight::Nothing;
        }
        if c.is_ascii_alphabetic() {
            let whole = Shape::of(size, &|x, y| seen(pixel(x, y)));
            let half = |bright_half: bool| {
                let middle = (dark + bright) / 2;
                Shape::of(size, &|x, y| {
                    let pixel = pixel(x, y);
                    seen(pixel) && (light(pixel) > middle) == bright_half
                })
            };
            let halves = (bright - dark > TWO_TONES).then(|| [half(true), half(false)]);
            let mut shapes = halves.into_iter().flatten().chain([whole]).flatten();
            if shapes.any(|shape| shape.is(c)) {
                return Sight::Letter;
            }
        }
        Sight::Other {
            loud: coloured * 5 >= drawn || height > LARGE,
        }
    }
}

/// A drawing in one tone, without what is empty around it.
struct Shape {
    /// How much of each square is drawn on.
    squares: [f32; GRID * GRID],
    /// How wide it is for its height.
    ratio: f32,
    parts: usize,
    holes: usize,
}

static SHAPES: LazyLock<Vec<(char, Shape)>> = LazyLock::new(|| {
    let shape = |line: &str| {
        let mut rows = line.split(' ');
        let c = rows.next()?.chars().next()?;
        let rows: Vec<&[u8]> = rows.map(str::as_bytes).collect();
        let shape = Shape::of((rows[0].len(), rows.len()), &|x, y| rows[y][x] == b'#')?;
        Some((c, shape))
    };
    LETTERS.lines().filter_map(shape).collect()
});

impl Shape {
    fn of((wide, high): (usize, usize), on: &dyn Fn(usize, usize) -> bool) -> Option<Self> {
        let drawn = || {
            let all = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y)));
            all.filter(|(x, y)| on(*x, *y))
        };
        let top = drawn().next()?.1;
        let bottom = drawn().last()?.1;
        let left = drawn().map(|(x, _)| x).min()?;
        let right = drawn().map(|(x, _)| x).max()?;
        let (wide, high) = (right - left + 1, bottom - top + 1);

        // From where to where a pixel goes on the squares.
        let across = |at: usize, of: usize| {
            let edge = |at: usize| (at * GRID) as f32 / of as f32;
            (edge(at), edge(at + 1))
        };
        let mut squares = [0.0; GRID * GRID];
        for (x, y) in drawn() {
            let (from_x, to_x) = across(x - left, wide);
            let (from_y, to_y) = across(y - top, high);
            for row in from_y as usize..GRID.min(to_y.ceil() as usize) {
                let part = to_y.min(row as f32 + 1.0) - from_y.max(row as f32);
                for column in from_x as usize..GRID.min(to_x.ceil() as usize) {
                    let width = to_x.min(column as f32 + 1.0) - from_x.max(column as f32);
                    squares[row * GRID + column] += part * width;
                }
            }
        }
        let (parts, holes) = parts((wide, high), &|x, y| on(left + x, top + y));
        Some(Shape {
            squares,
            ratio: wide as f32 / high as f32,
            parts,
            holes,
        })
    }

    /// Whether it is the letter `c`, small or large.
    fn is(&self, c: char) -> bool {
        let same = SHAPES
            .iter()
            .filter(|(own, _)| own.eq_ignore_ascii_case(&c));
        let mut same = same.map(|(_, shape)| shape);
        same.any(|shape| {
            (self.parts, self.holes) == (shape.parts, shape.holes) && self.like(shape) >= ALIKE
        })
    }

    /// 1 for the same drawing, and 0 for two that have nothing to do with each
    /// other.
    fn like(&self, other: &Shape) -> f32 {
        let least = self.ratio.min(other.ratio) / self.ratio.max(other.ratio);
        let near = (least / 0.35).min(1.0);
        let mean = |shape: &Shape| shape.squares.iter().sum::<f32>() / (GRID * GRID) as f32;
        let (own, theirs) = (mean(self), mean(other));
        let (mut together, mut apart, mut other_apart) = (0.0, 0.0, 0.0);
        for (a, b) in self.squares.iter().zip(&other.squares) {
            let (a, b) = (a - own, b - theirs);
            together += a * b;
            apart += a * a;
            other_apart += b * b;
        }
        const NONE: f32 = 1e-6;
        match (apart < NONE, other_apart < NONE) {
            // Two strokes, which are nothing but as long.
            (true, true) if near == 1.0 => 1.0,
            (false, false) => together / (apart * other_apart).sqrt() * near,
            _ => 0.0,
        }
    }
}

/// How many parts a drawing has, and how many holes there are in them.
fn parts((wide, high): (usize, usize), on: &dyn Fn(usize, usize) -> bool) -> (usize, usize) {
    // Parts may touch at their corners, the ground can't go through there. It
    // is the last four that are at the corners.
    const AROUND: [(isize, isize); 8] = [
        (0, 1),
        (1, 0),
        (0, -1),
        (-1, 0),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
    ];
    // With ground on all sides.
    let (across, down) = (wide + 2, high + 2);
    let is =
        |x: usize, y: usize| (1..=wide).contains(&x) && (1..=high).contains(&y) && on(x - 1, y - 1);
    let mut met = vec![false; across * down];
    let mut open = Vec::new();
    let (mut parts, mut grounds) = (0, 0);
    for start in 0..met.len() {
        if std::mem::replace(&mut met[start], true) {
            continue;
        }
        let drawn = is(start % across, start / across);
        match drawn {
            true => parts += 1,
            false => grounds += 1,
        }
        open.push(start);
        while let Some(at) = open.pop() {
            for (right, below) in &AROUND[..if drawn { 8 } else { 4 }] {
                let x = (at % across).checked_add_signed(*right);
                let y = (at / across).checked_add_signed(*below);
                let next = x.zip(y).filter(|(x, y)| *x < across && *y < down);
                if let Some((x, y)) = next
                    && is(x, y) == drawn
                    && !std::mem::replace(&mut met[y * across + x], true)
                {
                    open.push(y * across + x);
                }
            }
        }
    }
    (parts, grounds - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a picture is for the letter `c`, with a `#` where it is white, `o`
    /// where it is black and `r` where it is red, each as `scale` by `scale`
    /// pixels.
    fn sight(c: char, drawn: &str, scale: usize, height: f32) -> Sight {
        let rows: Vec<&[u8]> = drawn.split(' ').map(str::as_bytes).collect();
        let size = (rows[0].len() * scale, rows.len() * scale);
        Sight::of(c, size, height, &|x, y| match rows[y / scale][x / scale] {
            b'#' => [255; 4],
            b'o' => [0, 0, 0, 255],
            b'r' => [230, 20, 20, 255],
            _ => [0; 4],
        })
    }

    #[test]
    fn a_letter_is_one_in_any_size_and_on_a_ground_of_its_own() {
        for line in LETTERS.lines() {
            let (c, drawn) = line.split_at(1);
            let c = c.chars().next().unwrap();
            for scale in [1, 3] {
                assert_eq!(sight(c, drawn.trim(), scale, 8.0), Sight::Letter, "{c}");
            }
            // A font may have small letters that are only smaller large ones.
            let other = c.to_ascii_uppercase();
            assert_eq!(sight(other, drawn.trim(), 1, 48.0), Sight::Letter, "{c}");
        }
        // Serifs, a ground of black, and red all over.
        let serifs = ".###... ..##... .#.#... .####.. .#..#.. ##..##.";
        assert_eq!(sight('A', serifs, 1, 8.0), Sight::Letter);
        let box_of_black = "ooooooo oo###oo o#ooo#o o#####o o#ooo#o o#ooo#o ooooooo";
        assert_eq!(sight('A', box_of_black, 2, 16.0), Sight::Letter);
        assert_eq!(sight('T', "rrrrr ..r.. ..r.. ..r..", 1, 8.0), Sight::Letter);
    }

    #[test]
    fn what_is_no_letter_is_loud_in_colour_or_when_it_is_large() {
        let quiet = Sight::Other { loud: false };
        let loud = Sight::Other { loud: true };
        let heart = ".r.r. rrrrr rrrrr .rrr. ..r..";
        let shield = "##### ##### ##### .###. ..#..";
        for c in ['A', 'O', 'w', '심', 'я'] {
            assert_eq!(sight(c, heart, 2, 8.0), loud, "{c}");
            assert_eq!(sight(c, shield, 2, 8.0), quiet, "{c}");
            assert_eq!(sight(c, shield, 2, 64.0), loud, "{c}");
            assert_eq!(sight(c, "..... .....", 2, 8.0), Sight::Nothing, "{c}");
        }
        // One letter in the place of another says nothing either.
        assert_eq!(sight('A', "##### ..#.. ..#.. ..#..", 1, 8.0), quiet);
    }
}
