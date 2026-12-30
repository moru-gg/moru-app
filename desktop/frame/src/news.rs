//! What stands above the content of a page: where one has come to, what is under way, and what went wrong.

use gpui::{
    App, ClickEvent, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use moru_ui::{
    Button, Colors, Icon, Mood, Notice, Type, icon_button, line_icon, notice, progress, text,
};

use crate::{parts::log, words};

/// The head of a page that was opened from another: the way back, and what this one is called. What comes as a child stands
/// at the far end.
pub fn heading(
    title: SharedString,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let back = icon_button("back", Icon::ArrowLeft, words::BACK.say(cx)).on_click(back);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(40.))
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(8.))
                .child(back)
                .child(
                    text(title)
                        .style(Type {
                            tracking: -0.025,
                            ..Type::of(21., 680, 28.)
                        })
                        .ellipsis(),
                ),
        )
}

/// Something that takes its time, and how to stop it.
pub fn under_way(words: SharedString, percent: u8, stop: Button, cx: &App) -> Notice {
    let p = cx.colors();
    notice(Mood::Info)
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(words).style(Type::SMALL).semibold().wrap()),
                )
                .child(
                    text(format!("{percent}%"))
                        .style(Type::SMALL)
                        .semibold()
                        .tabular()
                        .color(p.info),
                ),
        )
        .child(
            div()
                .mt(px(8.))
                .child(progress(f32::from(percent) / 100., p.info, cx)),
        )
        .action(stop.small())
}

/// Something that couldn't be done, with the raw reason folded under it.
pub fn failed(
    words: SharedString,
    reason: SharedString,
    open: bool,
    turn: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    action: impl IntoElement,
    cx: &App,
) -> Notice {
    let p = cx.colors();
    notice(Mood::Danger)
        .child(
            div()
                .flex()
                .items_center()
                .min_h(px(22.))
                .gap(px(8.))
                .child(line_icon(Icon::Alert, 16., p.danger, Type::BODY))
                .child(div().min_w_0().child(text(words).size(13.5).bold().wrap())),
        )
        .child(log("why", reason, open, turn, cx))
        .action(div().flex_none().child(action))
}
