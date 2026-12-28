//! What the tabs share.

use gpui::{
    App, Div, ExternalPaths, Hsla, InteractiveElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{Button, Colors, Icon, Type, line_icon, plate, spinner, text};

/// Two columns beside each other, `.c-pack-cols` and `.c-flow-grid`: each takes its share of the room, the right one at
/// least so many pixels.
pub fn columns(left: Div, right: Div, shares: (f32, f32), least: f32, gap: f32) -> Div {
    // The share is of a box around the column, as a column with edges of its own would take these beforehand.
    let column = |column: Div, share: f32| {
        div()
            .flex()
            .flex_col()
            .flex_grow(share)
            .flex_shrink(1.)
            .flex_basis(px(0.))
            .min_w_0()
            .child(column)
    };
    div()
        .flex()
        .items_start()
        .gap(px(gap))
        .child(column(left, shares.0))
        .child(column(right, shares.1).min_w(px(least)))
}

/// In a wide window, two parts beside each other: how wide the left one is of so much room, and how far they are apart.
pub fn panes(width: f32) -> (f32, f32) {
    ((width * 0.4).clamp(640., 960.), 32.)
}

/// One thing after the other in a line, this far apart from an edge of this colour between them.
pub fn beside(all: Vec<Div>, edge: Hsla, apart: f32) -> Div {
    let all = all.into_iter().enumerate().map(|(ix, one)| {
        one.flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .when(ix > 0, |one| {
                one.pl(px(apart + 1.)).border_l_1().border_color(edge)
            })
    });
    div().flex().gap_x(px(apart)).gap_y(px(4.)).children(all)
}

/// `.inline-file`: what a file of this computer can be for, and the way to pick one. It lights up while one is dragged over
/// what has the name `group`.
pub fn by_file(group: &'static str, words: SharedString, pick: Button, cx: &App) -> Div {
    let p = cx.colors();
    let words = text(words).style(Type::of(13., 500, 18.)).wrap();
    div()
        .group_drag_over::<ExternalPaths>(group, |area| area.bg(p.sage_soft).border_color(p.sage))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .p(px(14.))
        .rounded(px(8.))
        .border_1()
        .border_dashed()
        .border_color(p.line_strong)
        .child(div().flex_1().min_w_0().child(words.color(p.fg_muted)))
        .child(pick)
}

/// In place of a list that is still being read.
pub fn looking(cx: &App) -> Div {
    let turning = spinner(20., cx.colors().fg_subtle, cx);
    div().flex().justify_center().py(px(48.)).child(turning)
}

/// In place of a list that couldn't be read or asked for.
pub fn unread(words: SharedString, cx: &App) -> Div {
    nothing(Icon::Alert, words, cx)
}

/// In place of a list that is empty, `.c-empty-box`.
pub fn nothing(mark: Icon, words: SharedString, cx: &App) -> Div {
    plate(cx)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .px(px(24.))
        .py(px(36.))
        .child(line_icon(mark, 16., cx.colors().fg_subtle, Type::BODY))
        .child(text(words).bold())
}
