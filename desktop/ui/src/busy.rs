//! The bar for what is under way without anybody knowing how far, `.c-prog-indet`.

use std::time::{Duration, Instant};

use gpui::{
    App, ElementId, Hsla, IntoElement, ParentElement, RenderOnce, Styled, Task, Window, div, px,
    relative,
};

use crate::color::Colors;

/// From one end to the other.
const PASS: Duration = Duration::from_millis(1600);
/// It runs beside a game that is starting, so it draws no more often than a slow screen would.
const FRAME: Duration = Duration::from_millis(16);
/// How much of the bar it takes, and where it stands for who wants no movement.
const LENGTH: f32 = 0.34;
const STILL: f32 = LENGTH * 0.65;

#[derive(IntoElement)]
pub struct Busy {
    id: ElementId,
    color: Hsla,
    thickness: f32,
}

impl Busy {
    pub fn thick(mut self, thickness: f32) -> Self {
        self.thickness = thickness;
        self
    }
}

pub fn busy(id: impl Into<ElementId>, color: Hsla) -> Busy {
    Busy {
        id: id.into(),
        color,
        thickness: 4.,
    }
}

struct Pass {
    began: Instant,
    _draws: Task<()>,
}

/// Where the piece begins after `time`: it comes in at one end and leaves at the other.
fn place(time: Duration) -> f32 {
    let along = (time.as_secs_f32() / PASS.as_secs_f32()).fract();
    // Slow at both ends, where it can't be seen.
    let eased = along * along * (3. - 2. * along);
    -LENGTH + (1. + LENGTH) * eased
}

impl RenderOnce for Busy {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let left = match cx.reduce_motion() {
            true => STILL,
            false => {
                let pass = window.use_keyed_state(self.id, cx, |_, cx| Pass {
                    began: cx.background_executor().now(),
                    _draws: cx.spawn(async move |pass, cx| {
                        loop {
                            cx.background_executor().timer(FRAME).await;
                            if pass.update(cx, |_, cx| cx.notify()).is_err() {
                                break;
                            }
                        }
                    }),
                });
                let began = pass.read(cx).began;
                place(cx.background_executor().now() - began)
            }
        };
        let right = (left + LENGTH).min(1.);
        let left = left.max(0.);
        div()
            .relative()
            .h(px(self.thickness))
            .rounded_full()
            .bg(cx.colors().surface_3)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .left(relative(left))
                    .w(relative(right - left))
                    .rounded_full()
                    .bg(self.color),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_in_at_one_end_and_leaves_at_the_other() {
        assert_eq!(place(Duration::ZERO), -LENGTH);
        assert!((place(PASS / 2) - (0.5 - LENGTH / 2.)).abs() < 0.001);
        assert!(place(PASS - Duration::from_millis(1)) > 0.999);
        assert!(place(PASS) < 0.);
    }
}
