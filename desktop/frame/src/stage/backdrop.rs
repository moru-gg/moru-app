//! The stage behind the chosen pack: one scene over the other while it changes, and the ground they all melt into.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, Pixels, Render, Size, Styled,
    Window, div, prelude::FluentBuilder,
};
use moru_ui::{Colors, Curve, FADE, Moving, Ready, SNAP, Tone, fitted, glow, shade_down};

use super::scene::Scene;

/// How much larger a scene is when it comes in.
const GROWN: f32 = 0.018;

pub struct Backdrop {
    /// The one that was there first is at the bottom.
    layers: Vec<Layer>,
    /// How much there is of the stronger shade a screenshot has.
    strong: Moving,
    /// What may be chosen next, the nearest first.
    beside: Vec<Rc<[Scene]>>,
    /// The size and the brightness those were made ready for.
    prepared: Option<(Size<Pixels>, Tone)>,
}

struct Layer {
    /// All there is for a pack; the first that isn't missing is the one to see.
    scenes: Rc<[Scene]>,
    /// Which one that is, once there is something of it to draw.
    shown: Option<usize>,
    /// Whether it had to wait for that.
    waited: bool,
    seen: Moving,
    /// How much of the sharp picture there is over the soft one.
    sharp: Moving,
}

fn there() -> Moving {
    Moving::at(1., FADE, Curve::Out)
}

impl Layer {
    fn new(scenes: Rc<[Scene]>) -> Self {
        Self {
            scenes,
            shown: None,
            waited: false,
            seen: Moving::at(0., FADE, Curve::Out),
            sharp: Moving::at(0., SNAP, Curve::Ease),
        }
    }

    /// Lets it come in as soon as something of it can be drawn. With nothing under it, it is simply there if it can be.
    fn look(&mut self, alone: bool, size: Size<Pixels>, window: &Window, cx: &mut App) {
        let tone = cx.tone();
        if let Some(shown) = self.shown {
            let is_sharp = self.sharp.target() >= 1.;
            if !is_sharp && self.scenes[shown].ready(size, tone, window, cx).0 == Ready::Now {
                self.sharp.go(1., cx);
            }
            return;
        }
        for (ix, scene) in self.scenes.iter().enumerate() {
            let (sharp, soft) = scene.ready(size, tone, window, cx);
            if sharp == Ready::Never {
                continue;
            }
            if sharp == Ready::Now {
                self.sharp = there();
            } else if soft != Ready::Now {
                self.waited = true;
                return;
            }
            self.shown = Some(ix);
            if alone && !self.waited {
                self.seen = there();
            } else {
                self.seen.go(1., cx);
            }
            return;
        }
    }

    fn scene(&self) -> Option<&Scene> {
        self.shown.map(|shown| &self.scenes[shown])
    }

    fn is_whole(&self, cx: &App) -> bool {
        self.shown.is_some() && self.seen.value(cx) >= 1.
    }

    fn draw(&self, size: Size<Pixels>, window: &Window, cx: &App) -> Option<Div> {
        let scene = self.scene()?;
        let (seen, sharp) = (self.seen.frame(window, cx), self.sharp.frame(window, cx));
        let stage = scene.stage(size, 1. + GROWN * (1. - seen), sharp, window, cx);
        Some(div().absolute().inset_0().opacity(seen).child(stage))
    }
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            strong: Moving::at(0., FADE, Curve::Out),
            beside: Vec::new(),
            prepared: None,
        }
    }
}

impl Backdrop {
    /// Changes over to these. `beside` may be chosen next, and is made ready while nothing else is to do.
    pub fn show(&mut self, scenes: Rc<[Scene]>, beside: Vec<Rc<[Scene]>>, cx: &mut Context<Self>) {
        if self.beside != beside {
            self.beside = beside;
            self.prepared = None;
        }
        let shows = |layers: &[Layer]| layers.last().is_some_and(|top| top.scenes == scenes);
        if !shows(&self.layers) {
            // One that couldn't be drawn until now isn't waited for any longer.
            self.layers.pop_if(|top| top.shown.is_none());
        }
        if !shows(&self.layers) {
            self.layers.push(Layer::new(scenes));
        }
        cx.notify();
    }

    fn build(&mut self, size: Size<Pixels>, window: &Window, cx: &mut App) -> AnyElement {
        let alone = self.layers.len() == 1;
        if let Some(top) = self.layers.last_mut() {
            top.look(alone, size, window, cx);
        }
        // What lies under one that is there completely can't be seen.
        if let Some(whole) = self.layers.iter().rposition(|layer| layer.is_whole(cx)) {
            self.layers.drain(..whole);
        }
        if let Some(scene) = self.layers.iter().rev().find_map(Layer::scene) {
            let strong = f32::from(matches!(scene, Scene::Screenshot(_)));
            match self.layers.as_slice() {
                [only] if only.is_whole(cx) => self.strong = Moving::at(strong, FADE, Curve::Out),
                _ => self.strong.go(strong, cx),
            }
        }
        self.prepare(size, window, cx);
        let layers: Vec<_> = self
            .layers
            .iter()
            .filter_map(|layer| layer.draw(size, window, cx))
            .collect();
        div()
            .relative()
            .size_full()
            .children(layers)
            .child(melt(self.strong.frame(window, cx), cx))
            .into_any_element()
    }

    /// Once what was chosen is there, what is beside it is made ready.
    fn prepare(&mut self, size: Size<Pixels>, window: &Window, cx: &mut App) {
        let wanted = Some((size, cx.tone()));
        let settled = self
            .layers
            .last()
            .is_some_and(|top| top.shown.is_some() && top.sharp.target() >= 1.);
        if self.prepared == wanted || !settled {
            return;
        }
        self.prepared = wanted;
        for (ix, scenes) in self.beside.iter().enumerate() {
            if let Some(scene) = scenes.first() {
                scene.prepare(ix < 2, size, cx.tone(), window, cx);
            }
        }
    }
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let backdrop = cx.entity();
        fitted(move |size, window, cx| {
            backdrop.update(cx, |backdrop, cx| backdrop.build(size, window, cx))
        })
        .absolute()
        .inset_0()
    }
}

/// How the picture goes over into the ground: down the stage, and around the name. Where, and how much ground there is.
struct Melt {
    down: [(f32, f32); 4],
    middle: (f32, f32),
    reach: (f32, f32),
    around: [(f32, f32); 3],
}

const DARK: Melt = Melt {
    down: [(0.44, 0.), (0.75, 0.56), (0.93, 0.95), (1., 1.)],
    middle: (0.15, 0.88),
    reach: (0.64, 0.58),
    around: [(0., 0.72), (0.55, 0.24), (1., 0.)],
};
const LIGHT: Melt = Melt {
    down: [(0.44, 0.), (0.75, 0.68), (0.92, 0.97), (1., 1.)],
    middle: (0.15, 0.9),
    reach: (0.68, 0.58),
    around: [(0., 0.88), (0.56, 0.36), (1., 0.)],
};
/// For screenshots, whose lower edge is full of what the game draws there.
const DARK_STRONG: Melt = Melt {
    down: [(0.36, 0.), (0.68, 0.64), (0.87, 0.96), (1., 1.)],
    middle: (0.16, 0.88),
    reach: (0.68, 0.62),
    around: [(0., 0.78), (0.58, 0.28), (1., 0.)],
};
const LIGHT_STRONG: Melt = Melt {
    down: [(0.36, 0.), (0.68, 0.74), (0.87, 0.98), (1., 1.)],
    middle: (0.16, 0.9),
    reach: (0.7, 0.62),
    around: [(0., 0.9), (0.58, 0.42), (1., 0.)],
};

/// `.st-melt`, and what is between the usual one and the strong one while a screenshot comes or goes.
fn melt(strong: f32, cx: &App) -> Div {
    let ground = cx.colors().bg;
    let (usual, stronger) = match cx.tone() {
        Tone::Dark => (DARK, DARK_STRONG),
        Tone::Light => (LIGHT, LIGHT_STRONG),
    };
    let down: Vec<_> = std::iter::zip(usual.down, stronger.down)
        .map(|((from, share), (to, more))| {
            (
                from + (to - from) * strong,
                ground.alpha(share + (more - share) * strong),
            )
        })
        .collect();
    let around = |melt: Melt, share: f32| {
        let stops = melt.around.map(|(at, share)| (at, ground.alpha(share)));
        div()
            .absolute()
            .inset_0()
            .opacity(share)
            .child(glow(melt.middle, melt.reach, &stops))
    };
    // So much of the second that both together are about as much as either alone.
    let second = strong / (1. - (1. - strong) * 0.8);
    div()
        .absolute()
        .inset_0()
        .child(shade_down(&down))
        .when(strong < 1., |melt| melt.child(around(usual, 1. - strong)))
        .when(strong > 0., |melt| melt.child(around(stronger, second)))
}
