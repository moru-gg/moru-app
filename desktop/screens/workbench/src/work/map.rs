//! A map whose translation waits for the game: what of it is there already, and another way to have it now.

use gpui::{App, Div, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};
use moru_ui::{Colors, Icon, Type, icon, plate, text};

use crate::{
    data::{MapWay, MapWork, Work},
    words,
};

/// The world itself is changed. Another resource pack only comes beside it.
pub(super) fn goes_into_world(work: &Work) -> bool {
    work.map.is_some_and(|map| map.in_place) && work.way != Some(MapWay::Pack)
}

/// How many lines of what are translated, and what becomes of the original.
pub(super) fn translated(work: &Work, map: &MapWork, is_short: bool, cx: &App) -> Div {
    let p = cx.colors();
    let lines = |n: usize| words::counted(words::N_LINES, "n", n, cx);
    let (inside, pack) = map.lines;
    let rows = [
        (inside > 0).then(|| (words::MAP_TEXT, lines(inside))),
        (pack > 0).then(|| (words::PACK_TEXT, lines(pack))),
        (map.pictures > 0).then(|| {
            let pictures = words::counted(words::SO_MANY_PICTURES, "n", map.pictures, cx);
            (words::WALL_PICTURES, pictures)
        }),
    ];
    let row = |(ix, (word, value)): (usize, (moru_frame::Word, SharedString))| {
        let label = text(word.say(cx)).style(Type::BODY);
        let value = text(value).style(Type::of(15., 610, 22.)).tabular();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(if is_short { 39. } else { 48. }))
            .when(ix > 0, |row| row.border_t_1().border_color(p.line))
            .child(label.wrap().color(p.fg_2))
            .child(div().flex_none().child(value.color(p.fg)))
    };
    let rows: Vec<_> = rows.into_iter().flatten().enumerate().map(row).collect();
    let original = match (work.way, map.in_place) {
        (Some(MapWay::Pack), _) => words::ONE_PACK,
        (_, true) => words::ORIGINAL_KEPT,
        (_, false) => words::NEW_COPY,
    };
    let title = text(words::TRANSLATED_TEXT.say(cx)).style(Type::of(17., 660, 24.));
    let original = text(original.say(cx)).style(Type::of(14., 400, 22.));
    plate(cx)
        .flex()
        .flex_col()
        .flex_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(if is_short { 64. } else { 68. }))
                .px(px(20.))
                .rounded_t(px(9.))
                .bg(p.bg_deep)
                .child(title.color(p.fg)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .justify_center()
                .px(px(20.))
                .py(px(11.))
                .children(rows),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(20.))
                .pt(px(10.))
                .pb(px(if is_short { 12. } else { 18. }))
                .child(icon(Icon::CircleCheck, 17., p.cream))
                .child(div().min_w_0().child(original.wrap().color(p.fg_2))),
        )
}
