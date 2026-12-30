//! 「이전 버전으로 내리기」, where a world was played with the newer version: beside this pack, or with the worlds as they
//! were before.

use gpui::{AnyElement, App, ClickEvent, IntoElement, ParentElement, Styled, Window, div, px};
use moru_ui::{Colors, Icon, Mood, Type, button, fact, line_icon, notice, pill, text, way, ways};

use super::{
    VersionsScreen, change_to,
    data::{Down, Plan, PlayedWorld},
    is_compact,
    parts::{Cx, beside, calm, cancel, does, from_to, head, stack},
    review::back,
    words,
};
use crate::data::Pack;

pub fn down(
    screen: &VersionsScreen,
    pack: &Pack,
    plan: &Plan,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let is_narrow = is_compact(window);
    let Some(world) = &plan.played else {
        return Vec::new();
    };
    // Without a backup there is nothing to go back to.
    let down = match &world.backup {
        Some(_) => screen.down,
        None => Down::Copy,
    };
    let back = back(cx);
    let color = cx.colors().warn;
    let corner = from_to(&plan.from, &plan.to, color, cx).into_any_element();
    let head = head(words::GO_DOWN.say(cx), back, Some(corner), cx);

    let ways = choice(plan, world, down, is_narrow, cx);
    let mut rows = vec![(
        words::MOD_CHANGES.say(cx),
        words::mods_will_change(plan, cx),
        None,
    )];
    if let Some((before, after)) = plan.translated {
        rows.push((
            words::TRANSLATION.say(cx),
            words::translation_returns(before, after, cx),
            None,
        ));
    }
    let files = match plan.download_mb > 0. {
        true => words::size(plan, cx),
        false => words::NOTHING_TO_FETCH.say(cx),
    };
    rows.push((words::FILES.say(cx), files, None));
    let left = stack()
        .child(ways)
        .child(calm(Some(words::stays(plan, cx)), rows, is_narrow, cx));
    let right = summary(pack, plan, world, down, window, cx);
    vec![
        head.into_any_element(),
        warning(plan, world, cx).into_any_element(),
        beside(left, right).into_any_element(),
    ]
}

fn warning(plan: &Plan, world: &PlayedWorld, cx: &gpui::App) -> impl IntoElement + use<> {
    let p = cx.colors();
    notice(Mood::Warn).child(
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .child(
                div()
                    .mt(px(1.))
                    .child(line_icon(Icon::Alert, 16., p.warn, Type::BODY)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(words::may_break(&plan.from, cx))
                            .style(Type::of(15., 600, 22.))
                            .wrap(),
                    )
                    .child(
                        div().mt(px(3.)).child(
                            text(words::played(world, &plan.from, cx))
                                .style(Type::NOTE)
                                .tabular()
                                .wrap()
                                .color(p.fg_muted),
                        ),
                    ),
            ),
    )
}

fn choice(
    plan: &Plan,
    world: &PlayedWorld,
    chosen: Down,
    is_narrow: bool,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    fn to(down: Down, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |screen, _, _, cx| screen.choose_way(down, cx))
    }
    let copy = way("copy", words::COPY.say(cx), chosen == Down::Copy)
        .mark(pill(words::COPY_MARK.say(cx), Mood::Good))
        .note(words::copy_does(&plan.from, &plan.to, cx))
        .on_click(to(Down::Copy, cx));
    let restore = world.backup.as_ref().map(|date| {
        way("restore", words::RESTORE.say(cx), chosen == Down::Restore)
            .mark(pill(words::RESTORE_MARK.say(cx), Mood::Plain))
            .note(words::restore_does(date, cx))
            .on_click(to(Down::Restore, cx))
    });
    ways(std::iter::once(copy).chain(restore).collect(), is_narrow)
}

fn summary(
    pack: &Pack,
    plan: &Plan,
    world: &PlayedWorld,
    down: Down,
    window: &Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let act = change_to(plan, Some(down), false);
    let (from, to) = (&plan.from, &plan.to);
    let (title, way, worlds, back, label, icon) = match (down, &world.backup) {
        (Down::Restore, Some(date)) => (
            format!("{from} → {to}"),
            words::RESTORE_SHORT.say(cx),
            words::restored(date, cx),
            words::kept_state(from, cx),
            words::RESTORE_DO.say(cx),
            Icon::Undo,
        ),
        _ => (
            format!("{} ({to})", words::short(&pack.name)),
            words::COPY_SHORT.say(cx),
            words::KEPT.say(cx),
            words::untouched(from, cx),
            words::copy_do(to, cx),
            Icon::Copy,
        ),
    };
    let go = button("change", label)
        .primary()
        .icon(icon)
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx)));
    let cancel = cancel(cx);
    let game = words::game(&plan.minecraft.1, &plan.loader, cx);
    let rows = vec![
        fact(words::GAME.say(cx), game),
        fact(words::WAY.say(cx), way),
        fact(words::world_of(from, cx), worlds),
        fact(words::WAY_BACK.say(cx), back),
    ];
    does(title.into(), rows, go, cancel, window)
}
