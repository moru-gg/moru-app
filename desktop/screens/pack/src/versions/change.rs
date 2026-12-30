//! A change of version on its way, done, or not done. Until its last step the pack is as it was.

use gpui::{
    AnyElement, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{parts::log, words as common};
use moru_ui::{
    Colors, Icon, Mood, Type, button, line_icon, mix, notice, page_button, pill, plate, progress,
    text,
};

use super::{
    VersionsScreen,
    data::{Plan, Running, Step, Why},
    is_compact,
    parts::{Cx, calm, head, strip, translation},
    review, words,
};
use crate::data::{Act, Pack};

pub fn running(
    pack: &Pack,
    plan: &Plan,
    running: &Running,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    // It goes on while one is elsewhere, so the way back leads to the pack.
    let back = cx.listener(|screen, _, window, cx| screen.open_pack(window, cx));
    let far = pill(words::how_far(running, cx), Mood::Info).into_any_element();
    let head = head(words::title_running(plan, cx), back, Some(far), cx);
    let cancel = page_button(button("cancel-change", common::CANCEL.say(cx)), window)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::CancelChange, cx)));
    let about = words::fetched(plan, running);
    let cancel = Some(cancel.into_any_element());
    let strip = strip(pack, about, cancel, window, cx);
    let p = cx.colors();
    let done = f32::from(running.percent) / 100.;
    let line = Type {
        weight: 600,
        ..Type::ROW
    };
    let steps = Step::ALL.map(|step| self::step(step, running, cx));
    let steps = match is_compact(window) {
        false => div().flex().gap(px(8.)).children(steps),
        true => {
            let [first, second, third, fourth] = steps;
            let pair = |one, other| div().flex().gap(px(8.)).child(one).child(other);
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(pair(first, second))
                .child(pair(third, fourth))
        }
    };
    let small = |words: SharedString| text(words).style(Type::NOTE).tabular().color(p.fg_muted);
    let body = plate(cx)
        .flex()
        .flex_col()
        .gap(px(14.))
        .px(px(18.))
        .py(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(words::doing(running, cx)).style(line).ellipsis()),
                )
                .child(
                    text(format!("{}%", running.percent))
                        .style(line)
                        .tabular()
                        .color(p.info),
                ),
        )
        .child(progress(done, p.info, cx).h(px(6.)))
        .child(steps)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .pt(px(10.))
                .border_t_1()
                .border_color(p.line_soft)
                .child(small(words::can_cancel(&plan.from, cx)))
                .when(running.reused > 0, |foot| {
                    foot.child(small(words::reused(running.reused, cx)))
                }),
        );
    vec![
        head.into_any_element(),
        strip.into_any_element(),
        body.into_any_element(),
    ]
}

/// `.u-step`
fn step(step: Step, running: &Running, cx: &gpui::App) -> gpui::Div {
    let p = cx.colors();
    let now = step == running.step;
    let state = match step.cmp(&running.step) {
        std::cmp::Ordering::Less => words::FINISHED.say(cx),
        std::cmp::Ordering::Equal if running.of > 0 => {
            format!("{} / {}", running.done, running.of).into()
        }
        std::cmp::Ordering::Equal => format!("{}%", running.percent).into(),
        std::cmp::Ordering::Greater => words::WAITS.say(cx),
    };
    let line = |words: SharedString| {
        text(words)
            .style(Type::NOTE)
            .tabular()
            .weight(if now { 600 } else { 400 })
            .color(match step.cmp(&running.step) {
                std::cmp::Ordering::Less => p.ok,
                std::cmp::Ordering::Equal => p.fg,
                std::cmp::Ordering::Greater => p.fg_subtle,
            })
    };
    let (ground, edge) = match now {
        true => (p.info_soft, mix(p.info, 0.45, p.line)),
        false => (p.bg_deep, p.line_soft),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(8.))
        .bg(ground)
        .border_1()
        .border_color(edge)
        .child(line(words::step(step).say(cx)))
        .child(line(state))
}

/// Back to the version `before` the last change.
pub fn take_back(before: &str, window: &Window, cx: &mut Cx) -> moru_ui::Button {
    page_button(button("take-back", words::take_back(before, cx)), window)
        .icon(Icon::Undo)
        .on_click(cx.listener(|screen, _, window, cx| screen.take_back(window, cx)))
}

#[allow(clippy::too_many_arguments)]
pub fn done(
    screen: &VersionsScreen,
    pack: &Pack,
    plan: &Plan,
    backup: Option<&SharedString>,
    restored: bool,
    way_back: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let take_back = way_back.then(|| take_back(&plan.from, window, cx).into_any_element());
    let back = cx.listener(|screen, _, window, cx| screen.open_pack(window, cx));
    let title = words::title_done(plan).say(cx);
    let head = head(title, back, take_back, cx);
    let play = button("play-new", common::PLAY.say(cx))
        .primary()
        .large()
        .icon(Icon::Play)
        .on_click(cx.listener(|screen, _, window, cx| {
            screen.act(Act::Play, cx);
            screen.act(Act::EndChange, cx);
            screen.open_pack(window, cx);
        }));
    let ai = (plan.new_lines > 0)
        .then_some(plan.estimate.as_ref())
        .flatten();
    let ai = ai.map(|estimate| {
        let place = moru_frame::Place::Translate(pack.id.clone());
        button(
            "translate-new",
            words::by_ai_for(&estimate.cost.say(cx), cx),
        )
        .small()
        .icon(Icon::Languages)
        .on_click(cx.listener(move |screen, _, window, cx| screen.go(place.clone(), window, cx)))
        .into_any_element()
    });
    let translation = plan
        .translated
        .map(|(_, after)| translation(None, after, plan.new_lines, None, ai, cx));

    let mut rows = vec![(
        words::MOD_CHANGES.say(cx),
        words::mods_have_changed(plan, cx),
        None,
    )];
    if let Some(settings) = words::my_settings_did(plan, cx) {
        rows.push((words::MY_SETTINGS.say(cx), settings, None));
    }
    if let Some(date) = backup {
        rows.push((words::BACKUP.say(cx), words::backed_up(date, cx), None));
    }
    let settings = (!plan.settings.is_empty()).then(|| {
        let mark = (words::so_many_files(plan.settings.len(), cx), Mood::Plain);
        let title = words::SETTING_DETAILS.say(cx);
        review::settings(screen, title, Some(mark), &plan.settings, true, window, cx)
    });
    let p = cx.colors();
    let went = notice(Mood::Good)
        .centered()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(line_icon(Icon::Check, 16., p.ok, Type::BODY))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(text(words::went(plan, cx)).bold())
                        .child(
                            div().mt(px(2.)).child(
                                text(words::stayed(plan, backup.is_some(), restored, cx))
                                    .style(Type::NOTE)
                                    .wrap()
                                    .color(p.fg_muted),
                            ),
                        ),
                ),
        )
        .action(play);
    [
        Some(head.into_any_element()),
        Some(went.into_any_element()),
        translation.map(IntoElement::into_any_element),
        Some(calm(None, rows, is_compact(window), cx).into_any_element()),
        settings,
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn failed(
    screen: &VersionsScreen,
    plan: &Plan,
    why: &Why,
    kept: u32,
    details: &SharedString,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let back = cx.listener(|screen, _, _, cx| {
        screen.act(Act::EndChange, cx);
        screen.choose_again(cx);
    });
    let same = pill(words::unchanged(&plan.from, cx), Mood::Good).into_any_element();
    let title = words::title_failed(plan).say(cx);
    let head = head(title, back, Some(same), cx);
    let again = button("change-again", words::TRY_AGAIN.say(cx))
        .primary()
        .wide()
        .icon(Icon::Refresh)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::RetryChange, cx)));
    let keep = button("keep-version", words::keep_version(&plan.from, cx))
        .ghost()
        .small()
        .on_click(cx.listener(|screen, _, window, cx| {
            screen.act(Act::EndChange, cx);
            screen.open_pack(window, cx);
        }));
    let log = log(
        "why-failed",
        details.clone(),
        screen.unfolded.contains("why"),
        cx.listener(|screen, _, _, cx| screen.turn_fold("why", cx)),
        cx,
    );
    let p = cx.colors();
    let body = notice(Mood::Danger)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(line_icon(Icon::Alert, 16., p.danger, Type::BODY))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(words::why(why, cx)).size(15.).bold().wrap()),
                ),
        )
        .child(
            div().mt(px(6.)).child(
                text(words::nothing_lost(&plan.from, kept, cx))
                    .style(Type::SMALL)
                    .wrap()
                    .color(p.fg_muted),
            ),
        )
        .when(!details.is_empty(), |notice| notice.child(log))
        .action(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(6.))
                .child(again)
                .child(keep),
        );
    vec![head.into_any_element(), body.into_any_element()]
}
