//! What stands behind a pack: its best picture, or what can be made of its icon, or of its name.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, Pixels, SharedString, Size, Styled,
    Window, div, hsla, linear_color_stop, linear_gradient, point, px, relative, size,
};
use image::{RgbaImage, imageops};
use moru_ui::{Colors, Finish, Picture, Ready, Tone, Type, picture, text};
use serde::Deserialize;

use super::light::{light, light_size};

/// A picture of a pack.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Art {
    pub path: SharedString,
    /// The part that stays when it is cut, in percent from the left and from the top.
    pub focus: (f32, f32),
}

/// All that could stand behind a pack.
#[derive(Clone, Debug, Default)]
pub struct Sights<'p> {
    /// What somebody has chosen for it.
    pub wanted: Option<Scene>,
    /// The picture of the page it was published on.
    pub cover: Option<&'p Art>,
    /// What it shows behind its own main menu.
    pub menu: Option<&'p Art>,
    pub screenshot: Option<&'p Art>,
    pub icon: Option<&'p SharedString>,
    pub name: &'p str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Scene {
    Picture(Art),
    /// From closer by, so that what the game draws at the edges of the screen stays outside.
    Screenshot(Art),
    /// The light of this icon.
    Light(SharedString),
    /// The beginning of its name, on a ground of this hue.
    Letters(SharedString, f32),
}

/// How much closer a screenshot is, and the point of it that stays where it is.
const CLOSER: f32 = 1.28;
const AROUND: (f32, f32) = (0.24, 0.44);

/// On a very large screen a picture is made of no more pixels than this. It has fewer itself.
const MOST: f32 = 2560. * 1440.;

impl Scene {
    /// All there is for a pack, the first one first: a picture can turn out to be missing. The last never is.
    pub fn all(sights: &Sights) -> Rc<[Self]> {
        let picture = |art: Option<&Art>| art.cloned().map(Self::Picture);
        [
            sights.wanted.clone(),
            picture(sights.cover),
            picture(sights.menu),
            sights.screenshot.cloned().map(Self::Screenshot),
            sights.icon.cloned().map(Self::Light),
            Some(Self::Letters(letters(sights.name), hue(sights.name))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Behind a stage without a pack: moru's own name.
    pub fn nobody() -> Rc<[Self]> {
        Rc::new([Self::Letters("모루".into(), 0.28)])
    }

    /// The picture for a stage of this size, and where on it it lies.
    fn on_stage(&self, stage: Size<Pixels>, tone: Tone, window: &Window) -> Option<Placed> {
        let whole = Bounds {
            origin: point(px(0.), px(0.)),
            size: stage,
        };
        let placed = |art: &Art, bounds: Bounds<Pixels>| {
            let made = no_larger(bounds.size, window.scale_factor());
            Placed {
                sharp: picture(art.path.clone())
                    .focus(art.focus.0, art.focus.1)
                    // A name of its own, or the small one of a tile would stand in for it until it is there.
                    .finished(Finish::new("stage", |_, _| {}))
                    .made_for(made),
                made,
                bounds,
            }
        };
        match self {
            Self::Picture(art) => Some(placed(art, whole)),
            Self::Screenshot(art) => Some(placed(art, grown(whole, stage, CLOSER, AROUND))),
            Self::Light(icon) => Some(Placed {
                sharp: light(icon.clone(), tone, window.scale_factor()),
                made: light_size(window.scale_factor()),
                bounds: whole,
            }),
            Self::Letters(..) => None,
        }
    }

    /// The same, so small and soft that it can be there at once.
    fn soft(&self, stage: Size<Pixels>) -> Option<Picture> {
        let (Self::Picture(art) | Self::Screenshot(art)) = self else {
            return None;
        };
        let soft = Finish::new("soft", |image: &mut RgbaImage, _| {
            *image = imageops::blur(image, 1.2)
        });
        Some(
            picture(art.path.clone())
                .focus(art.focus.0, art.focus.1)
                .finished(soft)
                .made_for(soft_size(stage)),
        )
    }

    /// How it stands with it, sharp and soft; it is on its way from now on.
    pub fn ready(
        &self,
        stage: Size<Pixels>,
        tone: Tone,
        window: &Window,
        cx: &mut App,
    ) -> (Ready, Ready) {
        match self.on_stage(stage, tone, window) {
            Some(Placed { sharp, made, .. }) => (
                sharp.ready(made, window, cx),
                match self.soft(stage) {
                    Some(soft) => soft.ready(soft_size(stage), window, cx),
                    None => Ready::Soon,
                },
            ),
            None => (Ready::Now, Ready::Now),
        }
    }

    /// Has it made before it is asked for; only the soft one, for what is further away.
    pub fn prepare(
        &self,
        near: bool,
        stage: Size<Pixels>,
        tone: Tone,
        window: &Window,
        cx: &mut App,
    ) {
        if let Some(soft) = self.soft(stage) {
            soft.prepare(soft_size(stage), window, cx);
        }
        // Light is small as it is.
        if (near || matches!(self, Self::Light(_)))
            && let Some(Placed { sharp, made, .. }) = self.on_stage(stage, tone, window)
        {
            sharp.prepare(made, window, cx);
        }
    }

    /// Over the whole stage, `scale` as large as that; `sharp` of what is over the soft one, from 0 to 1.
    pub fn stage(
        &self,
        stage: Size<Pixels>,
        scale: f32,
        sharp: f32,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let layer = div().absolute().inset_0();
        if let Self::Letters(letters, hue) = self {
            return layer
                .bg(ground(*hue, cx))
                .child(large(letters.clone(), window, cx))
                .into_any_element();
        }
        let Some(placed) = self.on_stage(stage, cx.tone(), window) else {
            return layer.into_any_element();
        };
        let bounds = grown(placed.bounds, stage, scale, (0.5, 0.5));
        let lay = |picture: Picture| {
            picture
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
        };
        let soft = (sharp < 1.).then(|| self.soft(stage)).flatten();
        layer
            .children(soft.map(lay))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(sharp)
                    .child(lay(placed.sharp)),
            )
            .into_any_element()
    }

    /// What is drawn of it on a tile, but for letters, which are no picture. `made` is the size it comes to when nothing
    /// moves any more.
    fn on_tile(&self, made: Size<Pixels>, window: &Window, cx: &App) -> Option<Picture> {
        let cut = |art: &Art| {
            picture(art.path.clone())
                .focus(art.focus.0, art.focus.1)
                .made_for(made)
        };
        match self {
            Self::Picture(art) => Some(cut(art).filling()),
            Self::Screenshot(art) => {
                let finish = Finish::new("closer", |image, _| closer(image));
                Some(cut(art).finished(finish.leaving(closer_part())))
            }
            Self::Light(icon) => Some(light(icon.clone(), cx.tone(), window.scale_factor())),
            Self::Letters(..) => None,
        }
    }

    /// Whether there is nothing behind it, as when a picture has been deleted since.
    pub fn is_missing(&self, made: Size<Pixels>, window: &Window, cx: &mut App) -> bool {
        self.on_tile(made, window, cx)
            .is_some_and(|picture| picture.ready(made, window, cx) == Ready::Never)
    }

    /// On a tile, in its round corners.
    pub fn cover(
        &self,
        radius: f32,
        made: Size<Pixels>,
        scale: f32,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        match self {
            Self::Picture(_) | Self::Screenshot(_) | Self::Light(_) => div()
                .size_full()
                .children(
                    self.on_tile(made, window, cx)
                        .map(|picture| picture.round(radius).size_full()),
                )
                .into_any_element(),
            Self::Letters(letters, hue) => {
                let (dark, p) = (cx.tone() == Tone::Dark, cx.colors());
                let (from, to) = match dark {
                    true => (hsla(*hue, 0.104, 0.188, 1.), hsla(*hue, 0.077, 0.127, 1.)),
                    false => (hsla(*hue, 0.206, 0.867, 1.), hsla(*hue, 0.163, 0.916, 1.)),
                };
                div()
                    .relative()
                    .size_full()
                    .rounded(px(radius))
                    .overflow_hidden()
                    .bg(linear_gradient(
                        145.,
                        linear_color_stop(from, 0.),
                        linear_color_stop(to, 1.),
                    ))
                    .child(
                        div()
                            .absolute()
                            .right(px(10. * scale))
                            .bottom(px(-8. * scale))
                            .child(
                                text(letters.clone())
                                    .style(LETTERS)
                                    .size(64.)
                                    .leading(0.9)
                                    .scaled(scale)
                                    .color(p.fg.alpha(if dark { 0.16 } else { 0.13 })),
                            ),
                    )
                    .into_any_element()
            }
        }
    }
}

struct Placed {
    sharp: Picture,
    /// The size it is made in.
    made: Size<Pixels>,
    bounds: Bounds<Pixels>,
}

fn soft_size(stage: Size<Pixels>) -> Size<Pixels> {
    stage.map(|side| side / 8.)
}

fn no_larger(size: Size<Pixels>, scale: f32) -> Size<Pixels> {
    let pixels = f32::from(size.width) * f32::from(size.height) * scale * scale;
    let share = (MOST / pixels.max(1.)).sqrt().min(1.);
    size.map(|side| side * share)
}

/// `bounds` made `scale` as large, while the point `around` of the stage stays where it is.
fn grown(
    bounds: Bounds<Pixels>,
    stage: Size<Pixels>,
    scale: f32,
    around: (f32, f32),
) -> Bounds<Pixels> {
    let still = point(stage.width * around.0, stage.height * around.1);
    let far = bounds.origin - still;
    Bounds {
        origin: still + point(far.x * scale, far.y * scale),
        size: bounds.size.map(|side| side * scale),
    }
}

/// What is left of a picture that is seen from closer by.
fn closer_part() -> Bounds<f32> {
    let side = 1. / CLOSER;
    Bounds {
        origin: point((1. - side) * AROUND.0, (1. - side) * AROUND.1),
        size: size(side, side),
    }
}

/// What [`Scene::Screenshot`] is on a stage, for a tile, whose picture has to end in its round corners.
fn closer(image: &mut RgbaImage) {
    let (width, height) = image.dimensions();
    let part = |side: u32| ((side as f32 / CLOSER).round() as u32).max(1);
    let at = |side: u32, around: f32| ((side - part(side)) as f32 * around).round() as u32;
    let cut = imageops::crop_imm(
        &*image,
        at(width, AROUND.0),
        at(height, AROUND.1),
        part(width),
        part(height),
    );
    *image = imageops::resize(&*cut, width, height, imageops::FilterType::CatmullRom);
}

const LETTERS: Type = Type {
    weight: 700,
    leading: 0.92,
    tracking: -0.055,
    ..Type::BODY
};

/// The letters across the upper right of the stage, barely there.
fn large(letters: SharedString, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let size = (f32::from(window.viewport_size().width) * 0.24).clamp(200., 340.);
    let share = if cx.tone() == Tone::Dark {
        0.085
    } else {
        0.075
    };
    div()
        .absolute()
        .right(relative(0.045))
        .top(relative(0.09))
        .child(
            text(letters)
                .style(LETTERS)
                .size(size)
                .color(cx.colors().fg.alpha(share)),
        )
}

/// A quiet colour that goes over into the page's own.
fn ground(hue: f32, cx: &App) -> gpui::Background {
    let (from, to): (Hsla, f32) = match cx.tone() {
        Tone::Dark => (hsla(hue, 0.103, 0.171, 1.), 0.66),
        Tone::Light => (hsla(hue, 0.207, 0.886, 1.), 0.7),
    };
    linear_gradient(
        135.,
        linear_color_stop(from, 0.),
        linear_color_stop(cx.colors().bg, to),
    )
}

/// The letters a name is known by: 「VH」 for Vault Hunters, 「우리」 for 우리 반 야생 서버팩.
fn letters(name: &str) -> SharedString {
    // What comes after these is a second name.
    let first = name.split([':', '-']).next().unwrap_or(name);
    let mut words = first
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let (word, next) = (words.next().unwrap_or_default(), words.next());
    let initial = |word: &str| word.chars().next().filter(char::is_ascii_alphabetic);
    match initial(word).zip(next.and_then(initial)) {
        Some((one, other)) => format!("{one}{other}").to_uppercase().into(),
        None => {
            let two: String = word.chars().take(2).collect();
            two.to_uppercase().into()
        }
    }
}

/// Quiet hues, in degrees. A name always has the same one.
const HUES: [f32; 6] = [18., 262., 190., 38., 126., 215.];

fn hue(name: &str) -> f32 {
    let sum = name.bytes().fold(2_166_136_261_u32, |sum, byte| {
        (sum ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    HUES[sum as usize % HUES.len()] / 360.
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn it_is_known_what_is_left_of_a_screenshot() {
        let colour = |x: f32, y: f32| [x * 255., y * 255.];
        let mut image = RgbaImage::from_fn(400, 200, |x, y| {
            let [across, down] = colour(x as f32 / 399., y as f32 / 199.);
            Rgba([across as u8, down as u8, 0, 255])
        });
        closer(&mut image);
        let part = closer_part();
        for (x, y) in [(0.02, 0.05), (0.5, 0.5), (0.97, 0.9)] {
            let there = colour(
                part.origin.x + part.size.width * x,
                part.origin.y + part.size.height * y,
            );
            let here = image.get_pixel((x * 400.) as u32, (y * 200.) as u32).0;
            let is_near = |ix: usize| (there[ix] - f32::from(here[ix])).abs() < 3.;
            assert!(is_near(0) && is_near(1), "{there:?} {here:?}");
        }
    }

    #[test]
    fn a_name_gives_its_first_letters() {
        let names = [
            ("우리 반 1.21.1 야생 서버팩", "우리"),
            ("GT: New Horizons", "GT"),
            ("Vault Hunters 3rd Edition", "VH"),
            ("Homestead - Cozy Survival", "HO"),
            ("[FTB] skies", "FS"),
            ("1", "1"),
            ("™", ""),
        ];
        for (name, known_by) in names {
            assert_eq!(letters(name), known_by);
        }
    }

    #[test]
    fn what_was_chosen_comes_before_the_best_and_something_is_always_there() {
        let art = |path: &'static str| Art {
            path: path.into(),
            focus: (50., 50.),
        };
        let (cover, menu) = (art("cover"), art("menu"));
        let mut sights = Sights {
            cover: Some(&cover),
            menu: Some(&menu),
            name: "One",
            ..Sights::default()
        };
        assert_eq!(Scene::all(&sights)[0], Scene::Picture(cover.clone()));
        sights.wanted = Some(Scene::Picture(menu.clone()));
        assert_eq!(Scene::all(&sights)[0], Scene::Picture(menu.clone()));
        let last = Scene::all(&sights).last().cloned();
        assert!(matches!(last, Some(Scene::Letters(..))));
    }

    #[test]
    fn a_stage_on_a_large_screen_is_made_of_fewer_pixels() {
        let made = |width: f32, height: f32, scale| no_larger(size(px(width), px(height)), scale);
        assert_eq!(made(1280., 575., 1.5), size(px(1280.), px(575.)));
        let large = made(1920., 1080., 2.);
        let pixels = f32::from(large.width) * f32::from(large.height) * 4.;
        assert!((pixels / MOST - 1.).abs() < 0.001);
    }

    #[test]
    fn growing_keeps_one_point_in_place() {
        let stage = size(px(1000.), px(500.));
        let whole = Bounds {
            origin: point(px(0.), px(0.)),
            size: stage,
        };
        let grown = grown(whole, stage, 1.28, (0.24, 0.44));
        assert!((f32::from(grown.origin.x) + 67.2).abs() < 0.01);
        assert!((f32::from(grown.origin.y) + 61.6).abs() < 0.01);
        assert!((f32::from(grown.size.width) - 1280.).abs() < 0.01);
    }
}
