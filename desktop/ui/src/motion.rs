//! Movement: how long, on which curve, and a value on its way.
//!
//! What a person does many times a minute (searching, filtering, changing tabs) has none.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, Pixels, Window, px};

/// Being held down.
pub const PRESS: Duration = Duration::from_millis(75);
/// Being let go again.
pub const RELEASE: Duration = Duration::from_millis(90);
/// Hovering, and what opens in its place.
pub const FAST: Duration = Duration::from_millis(120);
/// The knob of a switch, and going back.
pub const SNAP: Duration = Duration::from_millis(160);
/// Drawers, and going on.
pub const BASE: Duration = Duration::from_millis(190);
/// Looking closer.
pub const ZOOM: Duration = Duration::from_millis(220);
/// One picture for another.
pub const FADE: Duration = Duration::from_millis(240);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// `cubic-bezier(0.23, 1, 0.32, 1)`: what moves.
    Out,
    /// CSS's `ease`: colours.
    Ease,
}

impl Curve {
    pub fn at(self, time: f32) -> f32 {
        match self {
            Self::Out => bezier(0.23, 1., 0.32, 1., time),
            Self::Ease => bezier(0.25, 0.1, 0.25, 1., time),
        }
    }
}

/// `cubic-bezier(x1, y1, x2, y2)` as CSS has it.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, time: f32) -> f32 {
    if time <= 0. {
        return 0.;
    }
    if time >= 1. {
        return 1.;
    }
    let along = |a: f32, b: f32, t: f32| {
        let rest = 1. - t;
        3. * rest * rest * t * a + 3. * rest * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0., 1.);
    for _ in 0..18 {
        let middle = (low + high) / 2.;
        if along(x1, x2, middle) < time {
            low = middle
        } else {
            high = middle
        }
    }
    along(y1, y2, (low + high) / 2.)
}

/// A frame of what comes counts for no more than this, however long the one before it took: the first one of a page is the
/// slowest.
const STEP: Duration = Duration::from_millis(16);

/// A value that moves to where it is told.
#[derive(Clone, Debug)]
pub struct Moving {
    from: f32,
    to: f32,
    began: Option<Instant>,
    span: Duration,
    curve: Curve,
}

impl Moving {
    pub fn at(value: f32, span: Duration, curve: Curve) -> Self {
        Self {
            from: value,
            to: value,
            began: None,
            span,
            curve,
        }
    }

    /// Moves on from where it is now, so that turning back halfway doesn't jump.
    pub fn go(&mut self, to: f32, cx: &App) {
        if self.to != to {
            self.from = self.value(cx);
            self.to = to;
            self.began = (!cx.reduce_motion()).then(|| cx.background_executor().now());
        }
    }

    /// The same, taking another time than it took so far.
    pub fn go_in(&mut self, to: f32, span: Duration, cx: &App) {
        if self.to != to {
            self.go(to, cx);
            self.span = span;
        }
    }

    /// It was held up. It goes on from where it was, and not from where it would have been.
    fn go_on(&mut self, cx: &App) {
        if let Some(began) = &mut self.began {
            let now = cx.background_executor().now();
            *began = now.checked_sub(STEP).map_or(*began, |at| at.max(*began));
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, cx: &App) -> f32 {
        match self.began {
            Some(began) => {
                let time = (cx.background_executor().now() - began).as_secs_f32()
                    / self.span.as_secs_f32();
                self.from + (self.to - self.from) * self.curve.at(time)
            }
            None => self.to,
        }
    }

    /// The value for this frame; asks for another frame while there is a way to go.
    pub fn frame(&self, window: &Window, cx: &App) -> f32 {
        let value = self.value(cx);
        if value != self.to {
            window.request_animation_frame();
        }
        value
    }
}

/// Where a page lies from the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    On,
    Back,
}

/// How much is seen of a page that has just come, and how far it still is from its place. Each page needs an id of its own.
/// Who goes there with the keyboard finds it in its place.
pub fn turning(
    id: impl Into<ElementId>,
    turn: Turn,
    window: &mut Window,
    cx: &mut App,
) -> (f32, Pixels) {
    let (from, span) = match turn {
        Turn::On => (14., BASE),
        Turn::Back => (-12., SNAP),
    };
    let along = coming(id.into(), span, window, cx);
    (0.6 + 0.4 * along, px(from * (1. - along)))
}

/// How much is seen of something that has just opened in its place.
pub fn appearing(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> f32 {
    coming(id.into(), FAST, window, cx)
}

/// From 0 to 1, once, from when something with this `id` is first drawn.
fn coming(id: ElementId, span: Duration, window: &mut Window, cx: &mut App) -> f32 {
    let id = ElementId::from((id, "coming"));
    let coming = window.use_keyed_state(id, cx, |window, cx| {
        let is_there = window.last_input_was_keyboard();
        let mut along = Moving::at(f32::from(is_there), span, Curve::Out);
        along.go(1., cx);
        (along, 0_u8)
    });
    let along = coming.update(cx, |(along, drawn), cx| {
        *drawn = drawn.saturating_add(1);
        if *drawn == 2 {
            along.go_on(cx);
        }
        along.clone()
    });
    along.frame(window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_csss() {
        // Read off Chromium with an animation held still at these times.
        for (curve, time, value) in [
            (Curve::Ease, 0.1, 0.0948),
            (Curve::Ease, 0.25, 0.4085),
            (Curve::Ease, 0.5, 0.8024),
            (Curve::Out, 0.1, 0.3981),
            (Curve::Out, 0.25, 0.7754),
            (Curve::Out, 0.5, 0.9660),
        ] {
            assert!(
                (curve.at(time) - value).abs() < 0.0005,
                "{curve:?} at {time} is {}",
                curve.at(time)
            );
        }
        assert_eq!((Curve::Out.at(0.), Curve::Out.at(1.)), (0., 1.));
    }
}
