//! The way back from an update that worlds were opened after.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, ClickEvent, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{Shell, words as common};
use moru_ui::{Choice, Colors, Icon, asking, button, choice, dialog, icon, is_short};

use super::{
    data::{Back, Since},
    words,
};
use crate::{data::Pack, safety};

const EVERY: [Back; 3] = [Back::Beside, Back::Worlds, Back::Pack];

impl Since {
    fn has(&self, back: Back) -> bool {
        match back {
            Back::Beside => self.has_files,
            Back::Worlds => self.backup.is_some(),
            Back::Pack => true,
        }
    }
}

fn risk(from: &str, cx: &App) -> impl IntoElement + use<> {
    let words = safety::said(words::may_damage(from, cx));
    div()
        .flex()
        .items_start()
        .gap(px(9.))
        .child(
            div()
                .flex_none()
                .mt(px(2.))
                .child(icon(Icon::Alert, 17., cx.colors().warn)),
        )
        .child(div().min_w_0().child(words))
}

/// Asks how the pack goes back to `before`. `go` is told which way.
pub(super) fn ask(
    shell: &WeakEntity<Shell>,
    pack: &Pack,
    before: SharedString,
    since: Since,
    go: impl Fn(Back, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let first = EVERY.into_iter().find(|back| since.has(*back));
    let chosen = Rc::new(Cell::new(first.unwrap_or(Back::Pack)));
    let (now, worlds) = (pack.version.clone(), pack.worlds.clone());
    let of = shell.clone();
    let asks = asking(cx, move |window, cx| {
        let is_short = is_short(window);
        let shut = {
            let shell = of.clone();
            move |window: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |shell, cx| shell.ask(None, window, cx))
                    .ok();
            }
        };
        let row = |back: Back| -> Choice {
            let chosen = chosen.clone();
            choice(
                words::back_id(back),
                words::back_title(back).say(cx),
                chosen.get() == back,
            )
            .small()
            .note(words::back_does(back, &before, since.backup.as_ref(), cx))
            .disabled(!since.has(back))
            .on_click(move |_: &ClickEvent, window, _| {
                chosen.set(back);
                window.refresh();
            })
        };
        let choices = EVERY.into_iter().filter(|back| match back {
            Back::Beside => since.has_files,
            _ => true,
        });
        let choices = div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .mt(px(if is_short { 9. } else { 14. }))
            .children(choices.map(row));
        let (leave, keep, gone) = (shut.clone(), shut.clone(), shut);
        let (go, back) = (go.clone(), chosen.get());
        let opened = safety::names(since.worlds.iter().map(|world| &world.name), cx);
        // A pack beside this one leaves its worlds alone, so nothing is done for them.
        let note = safety::note(safety::has_news(&worlds), cx)
            .mt(px(if is_short { 9. } else { 16. }))
            .when(back == Back::Beside, |note| note.invisible());
        dialog("way-back", words::how_back(&before, cx))
            .laid_out()
            .snug(is_short)
            .child(risk(&now, cx))
            .child(div().mt(px(7.)).child(safety::said(opened)))
            .child(choices)
            .child(note)
            .answer(
                button("keep", common::CLOSE.say(cx))
                    .on_click(move |_, window, cx| keep(window, cx)),
            )
            .answer(
                button("go", words::back_title(back).say(cx))
                    .primary()
                    .on_click(move |_, window, cx| {
                        gone(window, cx);
                        go(back, window, cx)
                    }),
            )
            .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                leave(window, cx)
            })
    });
    shell
        .update(cx, |shell, cx| shell.ask(Some(asks.into()), window, cx))
        .ok();
}
