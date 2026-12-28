//! Light in the colours of an icon, for a pack that has nothing else to show.
//!
//! The icon is thought far larger than it is, in the upper right of the stage: once out of focus, so that its colours
//! still lie where they are in it, and once so much that they fill all there is. What comes of it is made once and kept.

use gpui::{Pixels, SharedString, Size, px, size};
use image::RgbaImage;
use moru_ui::{Finish, Palette, Picture, Tone, picture};

/// Everything in it is soft: the graphics card makes a stage of so few pixels without anybody seeing them.
const SIDE: f32 = 160.;

/// Fills a stage or a tile with the light of this icon.
pub fn light(icon: SharedString, tone: Tone, scale: f32) -> Picture {
    let finish = match tone {
        Tone::Dark => Finish::new("light on dark", |image, _| shine(image, &DARK, Tone::Dark)),
        Tone::Light => Finish::new("light on light", |image, _| {
            shine(image, &LIGHT, Tone::Light)
        }),
    };
    picture(icon).finished(finish).made_for(light_size(scale))
}

pub fn light_size(scale: f32) -> Size<Pixels> {
    size(px(SIDE / scale), px(SIDE / scale))
}

/// Everything below was measured on the design's own two icons, in shares of the width.
struct Recipe {
    /// How much the icon covers of the ground, and how much light it adds.
    cover: f32,
    add: f32,
    /// How much of the wide light there is anywhere, and more of it near the icon.
    wide: (f32, f32),
    /// How far the wide light goes from its own colour to the ground's.
    pale: f32,
    /// How much brighter or darker the wide light is made to come to this, for a light ground.
    even: Option<f32>,
    /// How much of it all is gone at the lower edge, and where that begins.
    fade: (f32, f32),
    /// A vivid icon is held back, by more the more vivid it is.
    vivid: f32,
    hold: f32,
    most: f32,
    wide_vivid: f32,
    /// A bright one is held back to this, so that it doesn't shine through what stands on it.
    bright: f32,
}

const DARK: Recipe = Recipe {
    cover: 0.489,
    add: 0.623,
    wide: (0.291, 0.672),
    pale: 0.672,
    even: None,
    fade: (0.507, 0.463),
    vivid: 0.512,
    hold: 2.2,
    most: 1.147,
    wide_vivid: 1.27,
    bright: 0.55,
};

const LIGHT: Recipe = Recipe {
    cover: 0.037,
    add: 0.253,
    wide: (0.425, 0.56),
    pale: 0.647,
    even: Some(0.339),
    fade: (0.4, 0.584),
    vivid: 0.537,
    hold: 1.99,
    most: 1.637,
    wide_vivid: 0.847,
    bright: 1.,
};

/// The stage is a band of 16:9 across the middle of the square that is made.
const BAND: f32 = 9. / 16.;
/// Where the icon's middle is in the band, and how large it is.
const MIDDLE: (f32, f32) = (0.64, 0.38);
const SIZE: f32 = 0.625;
const NEAR: f32 = 30. / 640.;
const FAR: f32 = 170. / 640.;

/// Red, green, blue, each times how much there is, and how much there is.
type Pixel = [f32; 4];

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

fn vivid(color: [f32; 3], by: f32) -> [f32; 3] {
    let grey = luma(color);
    color.map(|channel| grey + (channel - grey) * by)
}

fn chroma([r, g, b]: [f32; 3]) -> f32 {
    r.max(g).max(b) - r.min(g).min(b)
}

/// The colour itself, where there is any.
fn pure([r, g, b, a]: Pixel) -> [f32; 3] {
    let a = a.max(0.001);
    [r / a, g / a, b / a]
}

/// What nine out of ten of them don't exceed.
fn most_of(colors: &[[f32; 3]], of: fn([f32; 3]) -> f32) -> f32 {
    let mut values: Vec<_> = colors.iter().map(|color| of(*color)).collect();
    if values.is_empty() {
        return 0.;
    }
    let ninth = values.len() * 9 / 10;
    *values.select_nth_unstable_by(ninth, f32::total_cmp).1
}

/// The icon where it lies in the square, on nothing.
fn lay(icon: &RgbaImage) -> Vec<Pixel> {
    let side = icon.width() as f32;
    let (left, top) = (
        MIDDLE.0 - SIZE / 2.,
        0.5 + (MIDDLE.1 - 0.5) * BAND - SIZE / 2.,
    );
    let from = |at: u32, start: f32| ((at as f32 + 0.5) / side - start) / SIZE * side;
    let inside = |at: f32| (0. ..side).contains(&at);
    let mut laid = Vec::with_capacity(icon.len() / 4);
    for down in 0..icon.height() {
        for across in 0..icon.width() {
            let (x, y) = (from(across, left), from(down, top));
            laid.push(match inside(x) && inside(y) {
                true => {
                    let [r, g, b, a] = icon.get_pixel(x as u32, y as u32).0.map(f32::from);
                    let a = a / 255.;
                    [r / 255. * a, g / 255. * a, b / 255. * a, a]
                }
                false => [0.; 4],
            });
        }
    }
    laid
}

/// Out of focus by this many pixels: three boxes one after the other are as good as a gaussian.
fn blur(image: &mut Vec<Pixel>, side: usize, sigma: f32) {
    // Three boxes of this width spread as far as it does.
    let reach = (((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.)
        .round()
        .max(1.) as usize;
    let mut turned = vec![[0.; 4]; image.len()];
    for _ in 0..2 {
        for (row, line) in image.chunks_exact_mut(side).enumerate() {
            let mut soft = line.to_vec();
            for _ in 0..3 {
                soft = boxed(&soft, reach);
            }
            // Written down as a column, so that the second time the columns are done.
            for (column, pixel) in soft.into_iter().enumerate() {
                turned[column * side + row] = pixel;
            }
        }
        std::mem::swap(image, &mut turned);
    }
}

/// Every pixel the mean of those no further from it than `reach`; past the ends there is nothing.
fn boxed(line: &[Pixel], reach: usize) -> Vec<Pixel> {
    fn add(sum: &mut Pixel, pixel: Option<&Pixel>, by: f32) {
        for (sum, channel) in sum.iter_mut().zip(pixel.unwrap_or(&[0.; 4])) {
            *sum += channel * by;
        }
    }
    let share = 1. / (reach * 2 + 1) as f32;
    let mut sum = [0.; 4];
    for pixel in line.iter().take(reach) {
        add(&mut sum, Some(pixel), 1.);
    }
    (0..line.len())
        .map(|at| {
            add(&mut sum, line.get(at + reach), 1.);
            if at > reach {
                add(&mut sum, line.get(at - reach - 1), -1.);
            }
            sum.map(|sum| sum * share)
        })
        .collect()
}

/// Makes an icon that fills a square into the light it gives.
fn shine(image: &mut RgbaImage, recipe: &Recipe, tone: Tone) {
    let side = image.width() as usize;
    let mut near = lay(image);
    let covered = near.iter().map(|pixel| pixel[3]).sum::<f32>()
        / (SIZE * SIZE * (side * side) as f32).max(1.);
    let mut far = near.clone();
    blur(&mut near, side, NEAR * side as f32);
    blur(&mut far, side, FAR * side as f32);

    let colors = near.iter().filter(|pixel| pixel[3] > 0.35);
    let colors: Vec<_> = colors.map(|pixel| pure(*pixel)).collect();
    let hold = (recipe.vivid / most_of(&colors, chroma).max(0.01))
        .powf(recipe.hold)
        .clamp(0.3, recipe.most);
    let dim = (recipe.bright / most_of(&colors, luma).max(0.01)).min(1.);
    let brightness =
        far.iter().map(|pixel| luma(pure(*pixel))).sum::<f32>() / far.len().max(1) as f32;
    let lift = recipe.even.map_or(0., |even| even - brightness);
    // For a dark ground the thickness of the light is that of the icon's shape, not of how much of it is see-through.
    let thick = match recipe.even {
        Some(_) => 1.,
        None => covered.max(0.05),
    };

    let palette = match tone {
        Tone::Dark => Palette::dark(),
        Tone::Light => Palette::light(),
    };
    let ground = gpui::Rgba::from(palette.bg);
    let ground = [ground.r, ground.g, ground.b];
    for (at, (near, far)) in near.iter().zip(&far).enumerate() {
        let (across, down) = ((at % side) as u32, (at / side) as u32);
        let wide = vivid(pure(*far), hold * recipe.wide_vivid).map(|channel| channel * dim + lift);
        let there = (recipe.wide.0 + recipe.wide.1 * far[3] / thick).clamp(0., 1.);
        let glow = vivid([near[0], near[1], near[2]], hold).map(|channel| channel * dim);
        let height = ((down as f32 + 0.5) / side as f32 - 0.5) / BAND + 0.5;
        let kept =
            1. - recipe.fade.0 * ((height - recipe.fade.1) / (1. - recipe.fade.1)).clamp(0., 1.);
        // Half a step up or down, or the steps between two colours would show as lines.
        let grain = (noise(across, down) - 0.5) / 255.;
        let pixel = image.get_pixel_mut(across, down);
        for channel in 0..3 {
            let wide = match recipe.even {
                Some(_) => 1. - (1. - wide[channel]) * recipe.pale,
                None => wide[channel] * recipe.pale,
            };
            let base = ground[channel] + (wide - ground[channel]) * there;
            let lit = base * (1. - recipe.cover * near[3]) + recipe.add * glow[channel];
            let faded = ground[channel] + (lit - ground[channel]) * kept;
            pixel.0[channel] = ((faded + grain) * 255.).round().clamp(0., 255.) as u8;
        }
        pixel.0[3] = 255;
    }
}

/// Between 0 and 1, evenly, and nothing like its neighbours.
fn noise(x: u32, y: u32) -> f32 {
    let mixed =
        (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).wrapping_mul(0xc2b2_ae3d);
    (mixed ^ (mixed >> 15)).wrapping_mul(0x27d4_eb2f) as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const SIDE: u32 = 80;

    fn lit(icon: impl Fn(u32, u32) -> [u8; 4], recipe: &Recipe, tone: Tone) -> RgbaImage {
        let mut image = RgbaImage::from_fn(SIDE, SIDE, |x, y| Rgba(icon(x, y)));
        shine(&mut image, recipe, tone);
        image
    }

    fn at(image: &RgbaImage, x: f32, y: f32) -> [f32; 3] {
        let row = 0.5 + (y - 0.5) * BAND;
        let [r, g, b, a] = image
            .get_pixel((x * SIDE as f32) as u32, (row * SIDE as f32) as u32)
            .0;
        assert_eq!(a, 255);
        [r, g, b].map(|channel| f32::from(channel) / 255.)
    }

    #[test]
    fn its_colours_lie_where_they_are_in_the_icon() {
        // Red at the left, blue at the right.
        let two = |x: u32, _| match x < SIDE / 2 {
            true => [200, 40, 40, 255],
            false => [40, 40, 200, 255],
        };
        for (recipe, tone) in [(&DARK, Tone::Dark), (&LIGHT, Tone::Light)] {
            let image = lit(two, recipe, tone);
            let (left, right) = (at(&image, 0.45, 0.38), at(&image, 0.83, 0.38));
            assert!(left[0] > left[2], "{left:?}");
            assert!(right[2] > right[0], "{right:?}");
        }
    }

    #[test]
    fn a_shrill_icon_gives_calm_light() {
        for (recipe, tone) in [(&DARK, Tone::Dark), (&LIGHT, Tone::Light)] {
            let image = lit(|_, _| [255, 0, 0, 255], recipe, tone);
            let most = image
                .pixels()
                .map(|pixel| chroma([0, 1, 2].map(|ix| f32::from(pixel.0[ix]) / 255.)))
                .fold(0., f32::max);
            assert!(most < 0.36, "{most} is left of a full red");
        }
    }

    #[test]
    fn it_stays_near_the_ground_whatever_the_icon() {
        let white = lit(|_, _| [255; 4], &DARK, Tone::Dark);
        let dark = white.pixels().all(|pixel| pixel.0[0] < 160);
        assert!(dark, "white words couldn't be read on it");
        let black = lit(|_, _| [0, 0, 0, 255], &LIGHT, Tone::Light);
        let bright = black.pixels().all(|pixel| pixel.0[0] > 120);
        assert!(bright, "black words couldn't be read on it");
        // Nothing to see at all is no reason to fail.
        lit(|_, _| [0; 4], &DARK, Tone::Dark);
    }

    #[test]
    fn a_blur_spreads_and_loses_nothing() {
        let mut image = vec![[0.; 4]; 41 * 41];
        image[20 * 41 + 20] = [1.; 4];
        blur(&mut image, 41, 4.);
        let whole: f32 = image.iter().map(|pixel| pixel[3]).sum();
        assert!((whole - 1.).abs() < 0.001, "{whole}");
        let spread: f32 = (0..image.len())
            .map(|at| image[at][3] * ((at % 41) as f32 - 20.).powi(2))
            .sum();
        // Boxes are whole pixels wide, so it isn't exact.
        assert!((spread.sqrt() - 4.).abs() < 0.5, "{}", spread.sqrt());
        // The same on both sides.
        assert!((image[20 * 41 + 14][3] - image[14 * 41 + 20][3]).abs() < 0.0001);
    }
}
