//! A picture with words on it, as it was and translated.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    Styled, Window, checkerboard, div, prelude::FluentBuilder, px,
};
use moru_ui::{Colors, Mood, Type, picture, pill, side, sides, spinner, text};

use crate::{data::Shown, words};

/// Which of the two is seen.
#[derive(Default)]
struct Seen {
    before: bool,
    /// Pressed, which shows how it was for as long.
    held: bool,
}

/// What a picture may take up.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub width: f32,
    pub height: f32,
    pub zoom: f32,
    /// It has a frame of its own, not that of what it stands in.
    pub framed: bool,
}

/// How large a picture is shown: one of large pixels in whole steps, any other never larger than it is.
fn shown_as(shown: &Shown, room: Room) -> (f32, f32) {
    let fit = (room.width / shown.width).min(room.height / shown.height);
    let scale = match shown.coarse {
        true if fit >= 1. => fit.floor().min(room.zoom),
        true => fit,
        false => fit.min(1.),
    };
    (
        (shown.width * scale).round().max(1.),
        (shown.height * scale).round().max(1.),
    )
}

/// The bar over it and the picture itself. What else there is to say of it goes at the start of the bar.
pub fn before_after(
    id: impl Into<SharedString>,
    shown: &Shown,
    room: Room,
    redrawing: bool,
    about: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let seen = window.use_keyed_state(SharedString::from(format!("{id}-seen")), cx, |_, _| {
        Seen::default()
    });
    let before = shown.after.is_none() || seen.read(cx).before || seen.read(cx).held;
    let turn = |to: bool| {
        let seen = seen.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            seen.update(cx, |seen, cx| {
                seen.before = to;
                cx.notify();
            })
        }
    };
    let hold = |held: bool| {
        let seen = seen.clone();
        move |_: &mut Window, cx: &mut App| {
            seen.update(cx, |seen, cx| {
                seen.held = held;
                cx.notify();
            })
        }
    };
    let (press, release, lose) = (hold(true), hold(false), hold(false));
    let p = cx.colors();
    let (width, height) = shown_as(shown, room);
    let path = match (&shown.after, before) {
        (Some(after), false) => after,
        _ => &shown.before,
    };
    let of = picture(path.clone()).w(px(width)).h(px(height));
    let of = if shown.coarse { of.pixelated() } else { of };
    let canvas = div()
        .id(SharedString::from(format!("{id}-picture")))
        .flex_none()
        .border_1()
        .border_color(p.line)
        .bg(checkerboard(p.surface, 8.))
        .child(of)
        .when(redrawing, |canvas| canvas.opacity(0.72))
        .when(shown.after.is_some(), |canvas| {
            canvas
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| press(window, cx))
                .on_mouse_up(MouseButton::Left, move |_, window, cx| release(window, cx))
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| lose(window, cx))
        });
    let bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(12.))
        .gap_y(px(8.))
        .px(px(if room.framed { 12. } else { 14. }))
        .py(px(if room.framed { 8. } else { 7. }))
        .when(room.framed, |bar| bar.bg(p.surface).rounded_t(px(9.)))
        .border_b_1()
        .border_color(p.line_soft)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .map(|row| {
                    let new = (shown.after.is_none())
                        .then(|| pill(words::NOT_TRANSLATED.say(cx), Mood::Plain));
                    match room.framed {
                        true => row.children(new).child(about),
                        false => row.child(about).children(new),
                    }
                })
                .when(redrawing, |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(spinner(13., p.fg_2, cx))
                            .child(
                                text(words::REDRAWING.say(cx))
                                    .style(Type::NOTE)
                                    .color(p.fg_2),
                            ),
                    )
                }),
        )
        .when(shown.after.is_some(), |bar| {
            let after = side(format!("{id}-after"), words::AFTER.say(cx), !before, true);
            let original = side(format!("{id}-before"), words::BEFORE.say(cx), before, false);
            bar.child(sides(
                vec![after.on_click(turn(false)), original.on_click(turn(true))],
                cx,
            ))
        });
    let (sides, ends) = if room.framed { (8., 8.) } else { (14., 12.) };
    div()
        .flex()
        .flex_col()
        .child(bar)
        .child(
            div()
                .flex()
                .justify_center()
                .px(px(sides))
                .py(px(ends))
                .child(canvas),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_pixels_stay_whole() {
        let shown = |width: f32, height: f32, coarse: bool| Shown {
            width,
            height,
            before: "before".into(),
            after: None,
            coarse,
            left: Vec::new(),
        };
        let room = Room {
            width: 420.,
            height: 200.,
            zoom: 3.,
            framed: false,
        };
        assert_eq!(shown_as(&shown(256., 128., true), room), (256., 128.));
        assert_eq!(shown_as(&shown(64., 32., true), room), (192., 96.));
        assert_eq!(shown_as(&shown(960., 360., false), room), (420., 158.));
        assert_eq!(shown_as(&shown(64., 32., false), room), (64., 32.));
        assert_eq!(shown_as(&shown(840., 100., true), room), (420., 50.));
    }
}
