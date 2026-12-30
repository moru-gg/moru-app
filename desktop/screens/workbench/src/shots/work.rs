//! A translation at work, what stands beside it, and what is asked over it.

use gpui::Context;
use moru_frame::{
    Bar, Going, Need, Shell, Wait,
    shots::{Shot, shot},
};

use super::{place, state};
use crate::{Beside, Workbench, data::Part, sample::Sample};

/// Those that go on, those that wait for something, and those that wait for somebody. The bar at the top tells them apart.
const RUN: &[&str] = &[
    "work-first",
    "work",
    "work-slow",
    "work-end",
    "work-mangchi",
    "work-mangchi-restart",
    "work-mangchi-language",
    "work-mangchi-end",
    "work-mangchi-end-restart",
    "work-mangchi-end-language",
    // Rarer ones.
    "work-stopping",
    "work-end-files",
    "work-mangchi-starting",
    "work-review",
    "work-map-pack",
    "work-pictures",
];
const WAIT: &[&str] = &[
    "work-turn",
    "work-limit",
    "work-retry",
    "work-game",
    "work-paused",
    // Rarer ones.
    "work-paused-limit",
    "work-limit-unsure",
    "work-silent",
    "work-map-open",
    "work-map-game",
];
const NEED: &[&str] = &[
    "work-login",
    "work-credit",
    "work-money",
    "work-model",
    "work-version",
    "work-disk",
    "work-folder",
    "work-trouble",
    // Rarer ones.
    "work-login-waiting",
    "work-login-failed",
    "work-key",
    "work-price",
];

fn runs(bar: &mut Bar) {
    bar.translates = Some(Going::Running)
}

fn waits(bar: &mut Bar) {
    bar.translates = Some(Going::Waiting(Wait::Turn))
}

fn needs(bar: &mut Bar) {
    bar.translates = Some(Going::Needs(Need::Model))
}

fn told(names: &'static [&'static str], tells: fn(&mut Bar)) -> impl Iterator<Item = Shot<Sample>> {
    names.iter().map(move |name| state(name).bar(tells))
}

pub(super) fn all() -> Vec<Shot<Sample>> {
    let shots = told(RUN, runs).chain(told(WAIT, waits));
    let mut shots: Vec<_> = shots.chain(told(NEED, needs)).collect();
    let at = |name, of: &'static str| {
        shot(name, place()).data(move |sample: &mut Sample| sample.show(of))
    };
    shots.extend([
        shot("work-map-first", place())
            .bar(runs)
            .data(|sample: &mut Sample| sample.map_before_lines(Part::Brief)),
        shot("work-map-terms", place())
            .bar(runs)
            .data(|sample: &mut Sample| sample.map_before_lines(Part::Terms)),
        state("work-stopped"),
        state("work-network")
            .bar(waits)
            .bar(|bar| bar.offline = true),
        at("work-inspect", "work")
            .bar(runs)
            .then(|screen: &mut Workbench, _, cx| {
                screen.look_beside(Some(Beside::Inspect), cx);
            }),
        at("work-others", "work-model")
            .bar(needs)
            .then(|screen: &mut Workbench, _, cx| {
                screen.look_beside(Some(Beside::Ais), cx);
            }),
        state("work-login-code")
            .bar(needs)
            .data(|sample| sample.signs_in = Some(moru_accounts::sample::Sample::chatgpt_code())),
        // The window is the one that asks, and it is busy with this.
        at("work-stop", "work")
            .bar(runs)
            .then(|_: &mut Workbench, window, cx| {
                cx.defer_in(window, |screen, window, cx| {
                    screen.ask_to_stop(true, true, window, cx);
                });
            }),
        at("work-close", "work")
            .bar(runs)
            .then(|_: &mut Workbench, window, cx| {
                cx.defer_in(window, |screen, window, cx| {
                    let question = crate::before_closing(screen.shell.clone(), |_, _| {}, cx);
                    let ask = |shell: &mut Shell, cx: &mut Context<Shell>| {
                        shell.ask(Some(question.into()), window, cx)
                    };
                    screen.shell.update(cx, ask).ok();
                });
            }),
        // Who has the page open sees its buttons where they were.
        at("work-end-watched", "work-end")
            .bar(runs)
            .then(|screen: &mut Workbench, _, _| {
                screen.came = Some(crate::work::Standing::Running);
            }),
    ]);
    shots
}
