//! From which size on words can be read. A translation drawn smaller than that
//! is a row of blots, and the old words say more, in whatever language.

use crate::Image;
use crate::find::Old;

/// How high the letters of a script have to be. From there on nine of ten words
/// and more were read rightly by who didn't know them, as small as the game
/// shows them.
#[derive(Clone, Copy)]
pub(crate) struct Least {
    /// A letter as high as most are.
    pub letter: char,
    /// In squares, where a font is made of them.
    pub squares: f32,
    /// In pixels, where it is not.
    pub smooth: f32,
}

/// What the script in a text that needs most needs.
pub(crate) fn least(text: &str) -> Least {
    let all = text.chars().map(of);
    let most = all.max_by(|a, b| a.smooth.total_cmp(&b.smooth));
    most.unwrap_or_else(|| of(' '))
}

fn of(c: char) -> Least {
    let (letter, squares, smooth) = match c {
        // Hangul.
        '\u{1100}'..='\u{11ff}' | '\u{3131}'..='\u{318e}' | '\u{ac00}'..='\u{d7a3}' => {
            ('한', 9.0, 9.0)
        }
        // Han, whose strokes run into each other without squares.
        '\u{2e80}'..='\u{2fdf}'
        | '\u{3400}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{3ffff}' => ('高', 9.0, 10.0),
        // Kana.
        '\u{3041}'..='\u{30ff}' => ('ホ', 7.0, 7.0),
        // From Arabic to Lao, letters are joined or have signs above and below.
        '\u{600}'..='\u{eff}' => ('H', 8.0, 8.0),
        _ => ('H', 6.0, 6.0),
    };
    Least {
        letter,
        squares,
        smooth,
    }
}

/// How much of the screen a picture takes at the most: half of the window the
/// game opens in, and all of its height.
const SHOWN: [f32; 2] = [427.0, 480.0];

/// How large a pixel of the picture is shown. One that is made of squares of
/// several pixels was blown up from a small one, and nobody looks at it as if
/// its letters were drawn that large.
pub(crate) fn shown<'a>(image: &Image, olds: impl Iterator<Item = &'a Old>) -> f32 {
    let square = olds.map(Old::square).fold(f32::MAX, f32::min);
    if square < 1.5 {
        return 1.0;
    }
    let [width, height] = SHOWN;
    let fits = (width / image.width as f32).min(height / image.height as f32);
    fits.clamp(1.0 / square, 1.0)
}
