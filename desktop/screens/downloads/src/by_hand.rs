//! Files the person gets himself: which they are, where each of them is, and which have come already.

use gpui::{
    AnyElement, IntoElement, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px,
};
use moru_frame::words as common;
use moru_ui::{Colors, Icon, Type, button, icon, text};

use crate::{
    Cx, Fit, ask,
    data::{Act, App, ByHand, Download, Wanted},
    summary::{buttons, says},
    words,
};

/// `opened` are the files whose pages somebody has been to, each behind the download it belongs to.
pub fn parts(
    download: &Download,
    by_hand: &ByHand,
    opened: &[(SharedString, SharedString)],
    fit: Fit,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let asks = by_hand.app != App::AtWork && by_hand.missing() > 0;
    let is_opened = |file: &Wanted| {
        opened
            .iter()
            .any(|(of, name)| *of == download.id && *name == file.name)
    };
    let mut files = by_hand.files.iter();
    let next = files.position(|file| !file.is_here && !is_opened(file));
    let rows = by_hand.files.iter().enumerate();
    let rows: Vec<_> = rows
        .map(|(ix, file)| {
            let is_next = next == Some(ix);
            row(download, file, ix, is_next, asks, fit, cx)
        })
        .collect();
    let line = cx.colors().line;
    let (above, below) = match fit.is_short {
        true => (12., 12.),
        false => (18., 14.),
    };
    let rows = div()
        .flex()
        .flex_col()
        .mt(px(above))
        // The paragraph after it keeps its own distance otherwise.
        .mb(px(if asks { below - 8. } else { 0. }))
        .border_t_1()
        .border_b_1()
        .border_color(line)
        .children(rows);
    let mut parts = Vec::new();
    if asks {
        parts.push(says(words::not_by_moru(by_hand).say(cx), cx));
    }
    parts.push(rows.into_any_element());
    if asks {
        parts.push(says(words::SAVE_THEM.say(cx), cx));
    }
    let app = (asks && by_hand.app == App::Ready).then(|| {
        fit.button(button("app", words::USE_APP.say(cx)))
            .icon(Icon::External)
            .on_click(ask(Act::UseApp(download.id.clone()), cx))
            .into_any_element()
    });
    let one = download.clone();
    let stop = match download.is_start() {
        // The pack has come long ago.
        true => fit
            .button(button("stop-start", common::CANCEL.say(cx)))
            .on_click(ask(Act::Cancel(one.id), cx)),
        false => fit.button(button("give-up", words::STOP.say(cx))).on_click(
            cx.listener(move |drawer, _, window, cx| drawer.ask_to_stop(&one, window, cx)),
        ),
    };
    let stop = stop.ghost();
    parts.push(buttons(app, stop, 24.));
    parts
}

/// One of them. Its name is what the person looks for, so all of it is there, on as many lines as it takes.
fn row(
    download: &Download,
    file: &Wanted,
    ix: usize,
    is_next: bool,
    asks: bool,
    fit: Fit,
    cx: &mut Cx,
) -> AnyElement {
    let (id, name) = (download.id.clone(), file.name.clone());
    let open = cx.listener(move |drawer, _, _, cx| drawer.open_page(&id, &name, cx));
    let p = cx.colors();
    let letters = if fit.is_compact { 14. } else { 15. };
    let end = match (file.is_here, asks) {
        (true, _) => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .min_w(px(108.))
            .child(icon(Icon::Check, 16., p.ok))
            .child(
                text(words::FOUND.say(cx))
                    .style(Type::of(14., 590, 22.))
                    .color(p.ok),
            )
            .into_any_element(),
        (false, false) => icon(Icon::Clock, 16., p.fg).into_any_element(),
        (false, true) => {
            let words = words::OPEN_PAGE.say(cx);
            let named = format!("{words}: {}", file.name);
            let button = button(("page", ix), words)
                .named(named)
                .icon(Icon::External)
                .when(is_next, |button| button.primary());
            let button = match fit.is_compact {
                true => button.small().tall(34.),
                false => button.in_row(),
            };
            button.on_click(open).into_any_element()
        }
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .min_h(px(if fit.is_short { 64. } else { 73. }))
        .py(px(7.))
        .when(ix > 0, |row| row.border_t_1().border_color(p.line))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(
                    text(file.name.clone())
                        .style(Type::of(letters, 590, 22.))
                        .tabular()
                        .wrap()
                        .color(p.fg),
                )
                .child(
                    text(words::file_size(file.bytes, cx))
                        .style(Type::of(13., 490, 18.))
                        .tabular()
                        .color(p.fg_muted),
                ),
        )
        .child(end)
        .into_any_element()
}
