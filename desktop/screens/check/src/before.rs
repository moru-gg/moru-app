//! Before a check begins: what it will look at, how long it takes, and whether there is memory for it.

use gpui::{IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px, relative};
use moru_frame::{
    Place,
    parts::{change, stat, stats},
    words as common,
};
use moru_ui::{
    Colors, Icon, Mood, Room, Type, button, chip, line_icon, notice, page, picture, pill, plate,
    text,
};

use super::{CheckScreen, words};
use crate::data::{Act, Check, Stage};

pub fn before(
    screen: &CheckScreen,
    check: &Check,
    room: Room,
    cx: &mut gpui::Context<CheckScreen>,
) -> impl IntoElement + use<> {
    let side_by_side = !room.is_compact();
    let half = |share: f32| {
        let half = div().flex().flex_col().min_w_0();
        // `1.05fr 1fr` of what the gap leaves.
        if side_by_side {
            half.flex_1().flex_grow(share).flex_basis(relative(0.))
        } else {
            half.w_full()
        }
    };
    page("before", screen.page_scroll()).centered().child(
        div()
            .flex()
            .when(!side_by_side, |stage| stage.flex_col())
            .items_start()
            .gap(px(if side_by_side { 36. } else { 18. }))
            .pt(px(24.))
            .pb(px(16.))
            .child(half(1.05).gap(px(15.)).children(offer(check, cx)))
            .child(
                half(1.)
                    .gap(px(12.))
                    .child(targets(screen, cx))
                    .child(findings(cx)),
            ),
    )
}

fn offer(check: &Check, cx: &mut gpui::Context<CheckScreen>) -> Vec<gpui::AnyElement> {
    let act = |act: Act| {
        cx.listener(
            move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                screen.act(act.clone(), cx)
            },
        )
    };
    let queued = check.stage == Stage::Queued;
    let p = cx.colors();
    let facts = format!(
        "{}, {}, {}",
        check.version,
        common::mod_count(check.mods, cx),
        check.loader
    );
    let name = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            picture(check.icon.clone())
                .round(9.)
                .size(px(46.))
                .flex_none(),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(text(check.pack.clone()).size(17.).bold().wrap())
                .child(text(facts).size(12.5).tabular().wrap().color(p.fg_muted)),
        );
    let state = match queued {
        true => notice(Mood::Warn).child(
            div()
                .flex()
                .items_start()
                .gap(px(9.))
                .child(
                    div()
                        .mt(px(2.))
                        .child(line_icon(Icon::Clock, 16., p.warn, Type::SMALL)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            text(words::NO_MEMORY.say(cx))
                                .style(Type::SMALL)
                                .bold()
                                .wrap(),
                        )
                        .child(
                            div().mt(px(2.)).child(
                                text(words::MEMORY.say(cx))
                                    .style(Type::NOTE)
                                    .tabular()
                                    .wrap()
                                    .color(p.fg_muted),
                            ),
                        ),
                ),
        ),
        false => notice(Mood::Info).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(line_icon(Icon::Shield, 16., p.info, Type::SMALL))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(words::SAFE.say(cx)).style(Type::SMALL).wrap()),
                ),
        ),
    };
    let figures = stats(
        vec![
            stat(words::SCREENS.say(cx), words::SCREEN_COUNT.say(cx)),
            stat(words::ESTIMATE.say(cx), words::ESTIMATED.say(cx)).sized(16.),
        ],
        2,
        cx,
    );
    let (first, second) = match queued {
        true => (
            button("start-later", words::START_LATER.say(cx))
                .icon(Icon::Clock)
                .on_click(act(Act::StartLater)),
            button("start-now", words::START_NOW.say(cx)).on_click(act(Act::Start)),
        ),
        false => (
            button("start", words::START.say(cx))
                .icon(Icon::Eye)
                .on_click(act(Act::Start)),
            button("to-packs", common::PACKS.say(cx))
                .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Home, window, cx))),
        ),
    };
    vec![
        name.into_any_element(),
        text(words::TITLE.say(cx))
            .style(Type::DISPLAY)
            .size(28.)
            .wrap()
            .into_any_element(),
        state.into_any_element(),
        div()
            .w_full()
            .max_w(px(440.))
            .child(figures)
            .into_any_element(),
        div()
            .flex()
            .flex_wrap()
            .gap(px(10.))
            .child(first.primary().large())
            .child(second.large())
            .into_any_element(),
    ]
}

/// `.plate.plate-pad`
fn panel(cx: &gpui::App) -> gpui::Div {
    plate(cx)
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(18.))
        .py(px(16.))
}

fn chips() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(px(4.))
}

fn targets(screen: &CheckScreen, cx: &mut gpui::Context<CheckScreen>) -> impl IntoElement + use<> {
    let targets = super::Target::ALL.map(|(target, word)| {
        let on = screen.looks_at(target);
        chip(
            gpui::SharedString::from(format!("{target:?}")),
            word.say(cx),
            on,
        )
        .icon(on.then_some(Icon::Check))
        .on_click(cx.listener(move |screen, _, _, cx| screen.turn_target(target, cx)))
    });
    panel(cx)
        .child(text(words::SCREENS.say(cx)).size(13.5).bold())
        .child(chips().children(targets))
}

fn findings(cx: &gpui::App) -> impl IntoElement + use<> {
    let marks = [
        (words::REVERSED, Mood::Warn),
        (words::UNTRANSLATED, Mood::Danger),
        (words::OVERFLOWING, Mood::Warn),
        (words::GLYPHS, Mood::Warn),
        (words::BARE_KEY, Mood::Danger),
    ];
    panel(cx)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(text(words::FINDINGS.say(cx)).size(13.5).bold())
                .child(pill(words::LIVE.say(cx), Mood::Plain)),
        )
        .child(chips().children(marks.map(|(word, mood)| pill(word.say(cx), mood))))
        .child(
            div()
                .pt(px(4.))
                .child(change("페이지 1 중 6", Some("6쪽 중 1쪽"), true, cx).gap(px(8.))),
        )
}
