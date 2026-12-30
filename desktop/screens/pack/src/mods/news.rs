//! What is being done to the content, what was done, and what went wrong, above the list.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};
use moru_frame::{is_korean, parts::log, words as common};
use moru_ui::{
    Colors, Icon, Mood, Type, button, icon_button, line_icon, notice, pill, progress, text,
};

use super::{Mods, words};
use crate::data::{Act, Added, Work};

pub fn work(work: &Work, details: bool, cx: &mut gpui::Context<Mods>) -> Option<AnyElement> {
    let act = |act: Act| {
        cx.listener(move |mods: &mut Mods, _: &gpui::ClickEvent, _, cx| mods.act(act.clone(), cx))
    };
    let p = cx.colors();
    Some(match work {
        Work::None => return None,
        // Where the mods are.
        Work::BackingUp { .. } => return None,
        Work::Updating {
            done,
            total,
            name,
            from,
            to,
            percent,
        } => {
            let words = words::updating(*done, *total, name, from, to, cx);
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
                        .child(progress(f32::from(*percent) / 100., p.info, cx)),
                )
                .action(
                    button("cancel-update", common::CANCEL.say(cx))
                        .small()
                        .on_click(act(Act::CancelUpdate)),
                )
                .into_any_element()
        }
        Work::Updated(changes) => notice(Mood::Good)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(line_icon(
                        Icon::Check,
                        16.,
                        p.ok,
                        Type {
                            size: 13.5,
                            ..Type::BODY
                        },
                    ))
                    .child(text(words::updated(changes.len(), cx)).size(13.5).bold()),
            )
            .child(
                div().flex().flex_wrap().gap(px(6.)).mt(px(7.)).children(
                    changes
                        .iter()
                        .map(|change| pill(change.clone(), Mood::Plain)),
                ),
            )
            .action(
                button("undo-update", common::UNDO.say(cx))
                    .small()
                    .icon(Icon::Undo)
                    .on_click(act(Act::UndoUpdate)),
            )
            .into_any_element(),
        Work::Failed {
            name,
            version,
            details: reason,
        } => {
            let words = words::update_failed(name, version, cx);
            notice(Mood::Danger)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(line_icon(Icon::Alert, 16., p.danger, Type::BODY))
                        .child(text(words).size(13.5).bold()),
                )
                .child(log(
                    "why",
                    reason.clone(),
                    details,
                    cx.listener(|mods, _, _, cx| mods.toggle_details(cx)),
                    cx,
                ))
                .action(
                    button("retry", common::RETRY.say(cx))
                        .danger()
                        .small()
                        .icon(Icon::Refresh)
                        .on_click(act(Act::UpdateAll)),
                )
                .into_any_element()
        }
    })
}

/// What was just added, what came with it, and whether it already speaks Korean.
pub fn added(
    added: &Added,
    can_translate: bool,
    cx: &mut gpui::Context<Mods>,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let ready = added.translated.map(|percent| {
        let applied = match is_korean(cx) {
            true => format!("{percent}%"),
            false => format!("{percent}%"),
        };
        pill(format!("{} {applied}", words::READY.say(cx)), Mood::Good)
    });
    let with =
        (!added.with.is_empty()).then(|| pill(words::with_needed(&added.with, cx), Mood::Plain));
    let line = || div().flex().flex_wrap().items_center().gap(px(7.));
    let body = div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .min_w_0()
        .child(
            line()
                .child(line_icon(Icon::Check, 16., p.ok, Type::SMALL))
                .child(text(added.name.clone()).style(Type::SMALL).bold())
                .children(with)
                .children(ready),
        )
        .children(
            added
                .untranslated
                .clone()
                .filter(|_| can_translate)
                .map(|(id, name)| {
                    line()
                        .child(text(name).style(Type::NOTE).semibold().color(p.fg_2))
                        .child(pill(words::UNTRANSLATED.say(cx), Mood::Warn))
                        .child(
                            button("translate-added", words::TRANSLATE_ONE.say(cx))
                                .small()
                                .icon(Icon::Languages)
                                .on_click(cx.listener(move |mods, _, window, cx| {
                                    mods.translate(id.clone(), window, cx)
                                })),
                        )
                }),
        );
    notice(Mood::Good).child(body).action(
        icon_button("dismiss", Icon::X, common::CLOSE.say(cx))
            .small()
            .on_click(cx.listener(|mods, _, _, cx| mods.act(Act::DismissAdded, cx))),
    )
}
