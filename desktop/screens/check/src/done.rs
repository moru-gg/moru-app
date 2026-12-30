//! What came of a check: how much was looked at, what was found, and every change, which can be taken back.

use gpui::{
    AnyElement, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{
    parts::{change, stat, stats},
    words as common,
};
use moru_ui::{
    Colors, Icon, Margins, Mood, Room, Type, Width, button, column, page, picture, pill, plate,
    row, table, text,
};

use super::{CheckScreen, running::mood, words};
use crate::data::{Act, Change, Check};

pub fn done(
    screen: &CheckScreen,
    check: &Check,
    room: Room,
    window: &Window,
    cx: &mut gpui::Context<CheckScreen>,
) -> impl IntoElement + use<> {
    let result = &check.result;
    let width = Margins::page(room).width(window) - px(2.);
    let rows: Vec<_> = result
        .changes
        .iter()
        .map(|change| line(change, cx))
        .collect();
    let columns = vec![
        column(words::SCREEN.say(cx), Width::Fixed(92.)),
        column(words::FINDING.say(cx), Width::Fixed(110.)),
        column(words::CHANGE.say(cx), Width::Content),
        column(words::MOD_AND_KEY.say(cx), Width::Content),
        column(words::ACTION.say(cx), Width::Fixed(140.)).end(),
    ];
    let none_left = result.changes.iter().all(|change| change.reverted);
    let head = head(check, cx).into_any_element();
    let p = cx.colors();
    let figures = stats(
        vec![
            stat(words::CHECKED.say(cx), result.checked.to_string()),
            stat(words::FIXED.say(cx), result.fixed.to_string()).colored(p.ok),
            stat(words::KEPT.say(cx), result.kept.to_string()),
            stat(words::DOUBTFUL.say(cx), result.doubtful.to_string()).colored(p.warn),
        ],
        room.pick(2, 4, 4),
        cx,
    );
    let found = result.findings.iter().map(|finding| {
        pill(
            format!("{} {}", finding.label.say(cx), finding.count),
            mood(finding.look),
        )
    });
    page("done", screen.page_scroll())
        .child(head)
        .child(figures)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .children(found),
        )
        .child(
            plate(cx)
                .flex_none()
                .overflow_hidden()
                .child(table(width, columns, rows))
                .when(none_left, |plate| {
                    plate.child(
                        div()
                            .px(px(14.))
                            .py(px(10.))
                            .border_t_1()
                            .border_color(p.line_soft)
                            .child(
                                text(words::ALL_REVERTED.say(cx))
                                    .style(Type::NOTE)
                                    .color(p.fg_muted),
                            ),
                    )
                }),
        )
}

fn head(check: &Check, cx: &mut gpui::Context<CheckScreen>) -> impl IntoElement + use<> {
    let result = &check.result;
    let screens = match common::is_korean(cx) {
        true => format!("화면 {}개", result.screens),
        false => format!("{} screens", result.screens),
    };
    let facts = [
        check.pack.clone(),
        check.version.clone(),
        common::mod_count(check.mods, cx),
        screens.into(),
        result.elapsed.say(cx),
        result.cost.say(cx),
    ]
    .join(", ");
    let p = cx.colors();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .min_w_0()
                .child(
                    picture(check.icon.clone())
                        .round(8.)
                        .size(px(42.))
                        .flex_none(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(text(words::DONE.say(cx)).style(Type::TITLE).wrap())
                        .child(
                            div()
                                .mt(px(2.))
                                .child(text(facts).size(12.5).tabular().wrap().color(p.fg_muted)),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(8.))
                .child(
                    button("revert-all", words::REVERT_ALL.say(cx))
                        .danger()
                        .icon(Icon::Undo)
                        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::RevertAll, cx))),
                )
                .child(button("share", words::SHARE.say(cx)))
                .child(
                    button("play", common::PLAY.say(cx))
                        .primary()
                        .icon(Icon::Play),
                ),
        )
}

fn line(made: &Change, cx: &mut gpui::Context<CheckScreen>) -> moru_ui::Row {
    let flip = cx.listener({
        let id = made.id.clone();
        move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
            screen.act(Act::Flip(id.clone()), cx)
        }
    });
    let p = cx.colors();
    let action = match made.reverted {
        true => button(made.id.clone(), words::APPLY.say(cx)).icon(Icon::Check),
        false => button(made.id.clone(), common::UNDO.say(cx)).icon(Icon::Undo),
    };
    let finding = pill(
        made.finding.say(cx),
        if mood(made.look) == Mood::Danger {
            Mood::Danger
        } else {
            Mood::Warn
        },
    );
    let cells: Vec<AnyElement> = vec![
        text(made.screen.clone())
            .style(Type::NOTE)
            .tabular()
            .wrap()
            .color(p.fg_muted)
            .into_any_element(),
        div().flex().child(finding).into_any_element(),
        change(
            made.before.clone(),
            Some(made.after.clone()),
            !made.reverted,
            cx,
        )
        .into_any_element(),
        text(SharedString::from(format!(
            "{}, {}",
            made.mod_name, made.key
        )))
        .style(Type::KEY)
        .wrap()
        .color(p.fg_subtle)
        .into_any_element(),
        action.small().on_click(flip).into_any_element(),
    ];
    if made.reverted {
        row(cells).faded()
    } else {
        row(cells)
    }
}
