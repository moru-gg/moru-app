//! Three dots for what takes longer than one would think. They come after a second: what is there sooner never had any.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Task, Window, div, px};

use crate::{color::Colors, motion::Curve};

const PATIENCE: Duration = Duration::from_millis(1000);
/// A dot grows bright in this time, and pale again in as much.
const BEAT: Duration = Duration::from_millis(280);
/// How long each comes after the one before it.
const APART: Duration = Duration::from_millis(90);
/// Often enough for a beat, and seldom enough to run beside a game that is starting.
const FRAME: Duration = Duration::from_millis(33);

#[derive(IntoElement)]
pub struct Waits {
    id: ElementId,
    patience: Duration,
}

/// The dots keep their room while they aren't seen, so that nothing moves when they come.
pub fn waits(id: impl Into<ElementId>) -> Waits {
    Waits {
        id: id.into(),
        patience: PATIENCE,
    }
}

impl Waits {
    /// From the start, for what always takes longer.
    pub fn at_once(mut self) -> Self {
        self.patience = Duration::ZERO;
        self
    }
}

struct Since {
    began: Instant,
    _draws: Task<()>,
}

/// How bright a dot is `time` after the first of them came.
fn brightness(time: Duration, dot: u32) -> f32 {
    let Some(time) = time.checked_sub(APART * dot) else {
        return 0.32;
    };
    let along = time.as_secs_f32() / BEAT.as_secs_f32();
    let part = along.fract();
    let up = if (along as u32).is_multiple_of(2) {
        part
    } else {
        1. - part
    };
    0.32 + 0.68 * Curve::Ease.at(up)
}

impl RenderOnce for Waits {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let stands = cx.reduce_motion();
        let patience = self.patience;
        let since = window.use_keyed_state(self.id, cx, |_, cx| Since {
            began: cx.background_executor().now(),
            _draws: cx.spawn(async move |since, cx| {
                let mut pause = patience;
                loop {
                    cx.background_executor().timer(pause).await;
                    if since.update(cx, |_, cx| cx.notify()).is_err() || stands {
                        break;
                    }
                    pause = FRAME;
                }
            }),
        });
        let time = cx.background_executor().now() - since.read(cx).began;
        let time = time.checked_sub(patience);
        let dots = (0..3).map(|dot| {
            let seen = match time {
                None => 0.,
                Some(_) if stands => 1.,
                Some(time) => brightness(time, dot),
            };
            div()
                .size(px(5.))
                .rounded_full()
                .bg(cx.colors().cream.opacity(seen))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .h(px(20.))
            .children(dots.collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dots_brighten_one_after_the_other() {
        assert_eq!(brightness(Duration::ZERO, 0), 0.32);
        assert_eq!(brightness(Duration::ZERO, 2), 0.32);
        assert!((brightness(BEAT, 0) - 1.).abs() < 0.001);
        assert!(brightness(BEAT, 1) < 1.);
        assert!((brightness(BEAT * 2, 0) - 0.32).abs() < 0.001);
    }
}
