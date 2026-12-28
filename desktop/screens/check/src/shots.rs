//! The states of a check.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Shell,
    shots::{Shot, shot},
};

use crate::{
    CheckScreen,
    data::{Act, Source as _, Stage},
    sample::Sample,
};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    _: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| CheckScreen::new(desk, shell, cx)).into()
}

fn state(name: &'static str, stage: Stage) -> Shot<Sample> {
    shot(name, Place::Check).data(move |sample: &mut Sample| sample.check_mut().stage = stage)
}

fn taken(name: &'static str, id: &'static str, after: bool) -> Shot<Sample> {
    state(name, Stage::Running).then(move |screen: &mut CheckScreen, _, cx| {
        screen.show(id.into(), cx);
        screen.show_after(after, cx);
    })
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("check-before", Stage::Before),
        state("check-queued", Stage::Queued),
        state("check-running", Stage::Running),
        state("check-running-after", Stage::Running)
            .then(|screen: &mut CheckScreen, _, cx| screen.show_after(true, cx)),
        state("check-running-zoom", Stage::Running).then(|screen: &mut CheckScreen, _, cx| {
            screen.select("f12-2".into(), cx);
            screen.turn_zoom(cx);
        }),
        state("check-running-zoom-after", Stage::Running).then(
            |screen: &mut CheckScreen, _, cx| {
                screen.select("f12-2".into(), cx);
                screen.show_after(true, cx);
                screen.turn_zoom(cx);
            },
        ),
        state("check-running-paused", Stage::Running)
            .data(|sample| sample.check_mut().paused = true),
        taken("check-running-guide", "frame-book", false),
        taken("check-running-guide-after", "frame-book", true),
        taken("check-running-quest", "frame-quest", false),
        taken("check-running-quest-after", "frame-quest", true),
        taken("check-running-chat", "frame-tellraw", false),
        taken("check-running-title-after", "frame-title", true),
        state("check-done", Stage::Done),
        state("check-done-reverted", Stage::Done).data(|sample| {
            sample.act(Act::RevertAll);
        }),
    ]
}
