//! What turns while nobody knows how long something takes.

use std::time::Duration;

use gpui::{App, Hsla, IntoElement, Styled, TimedTransformation, Transformation, px};

use crate::icon::{Icon, drawing};

const TURN: Duration = Duration::from_millis(900);

/// As wide and high as `size`. It stands still for who wants less movement.
pub fn spinner(size: f32, color: Hsla, cx: &App) -> impl IntoElement + use<> {
    let mark = drawing(Icon::Spinner).size(px(size)).text_color(color);
    match cx.reduce_motion() {
        true => mark,
        false => mark.with_timed_transformation(TimedTransformation::rotation(
            TURN,
            Transformation::default(),
        )),
    }
}
