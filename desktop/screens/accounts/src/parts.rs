//! What the accounts and the AIs have in common.

use gpui::{App, ClickEvent, Div, ElementId, ParentElement, SharedString, Styled, Window, div, px};
use moru_ui::{Button, Colors, Icon, Type, button, text, waits};

use crate::words;

/// A button at the end of a row.
pub fn small(id: impl Into<ElementId>, words: SharedString) -> Button {
    button(id, words).in_row().raised()
}

/// A plate for signing in somewhere, named by who that is.
pub fn signing_in(name: SharedString, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .gap(px(15.))
        .p(px(18.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(text(name).style(Type::of(15., 620, 22.)).color(p.fg))
}

pub type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What can be done with a code.
pub struct WithCode {
    pub copy: Press,
    /// Opens the page it is entered at.
    pub open: Press,
    /// None where the page around it has a button for that.
    pub stop: Option<Press>,
}

/// The code to be entered in a browser, on this computer or on another one. It may still be on its way.
pub fn code_entry(name: SharedString, code: Option<SharedString>, does: WithCode, cx: &App) -> Div {
    let p = cx.colors();
    let line = || div().flex().flex_wrap().items_center();
    let is_here = code.is_some();
    let shown = match code {
        Some(code) => {
            let code = text(code).style(Type {
                tracking: 0.08,
                ..Type::of(22., 700, 32.)
            });
            line().gap(px(16.)).child(code.mono().color(p.cream)).child(
                button("copy-code", words::COPY.say(cx))
                    .in_row()
                    .icon(Icon::Copy)
                    .on_click(does.copy),
            )
        }
        None => line().child(waits("code-coming")),
    };
    let stop = does.stop.map(|stop| {
        button("stop", words::STOP.say(cx))
            .in_row()
            .ghost()
            .on_click(stop)
    });
    signing_in(name, cx)
        .child(
            text(words::ENTER_CODE.say(cx))
                .style(Type::of(15., 400, 22.))
                .wrap()
                .color(p.fg),
        )
        // As high without a code as with one.
        .child(shown.min_h(px(34.)))
        .child(
            line()
                .gap(px(8.))
                .child(
                    button("open-entry", words::OPEN_ENTRY.say(cx))
                        .in_row()
                        .primary()
                        .icon(Icon::External)
                        .disabled(!is_here)
                        .on_click(does.open),
                )
                .children(stop),
        )
}
