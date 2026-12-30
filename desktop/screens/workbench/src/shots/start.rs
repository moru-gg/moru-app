//! A pack that is looked at, and before it begins.

use gpui::{Context, ExternalPaths, FileDropEvent, PlatformInput, Window, point, px};
use moru_accounts::{
    data::{Step, Why},
    sample::Sample as Accounts,
};
use moru_frame::{
    ByName, Shell, Side,
    shots::{Shot, shot},
};

use super::place;
use crate::{Workbench, data::Usually, parts::Folds, sample::Sample, start::Asks};

fn state(name: &'static str) -> Shot<Sample> {
    shown(name, name)
}

/// A shot of a state that has another name, because somebody has opened something on it.
fn shown(name: &'static str, state: &'static str) -> Shot<Sample> {
    shot(name, place())
        .side(Side::Translate)
        .data(move |sample: &mut Sample| sample.show(state))
}

fn asking(name: &'static str, on: &'static str, asks: Asks) -> Shot<Sample> {
    shown(name, on).then(move |screen: &mut Workbench, window, cx| screen.ask(asks, window, cx))
}

/// One that moru.gg isn't asked about before somebody wants that.
fn by_name(name: &'static str, asked: ByName) -> Shot<Sample> {
    const FILE: &str = "start-file-only";
    shown(name, FILE).data(move |sample: &mut Sample| {
        sample.show(FILE);
        sample.asks_by_name(asked);
    })
}

/// What comes out of a world where it isn't changed itself, unless somebody says so.
fn copying(name: &'static str, usually: Usually) -> Shot<Sample> {
    const COPY: &str = "start-map-copy";
    asking(name, COPY, Asks::Way).data(move |sample: &mut Sample| {
        sample.show(COPY);
        sample.goes_usually(usually);
    })
}

/// What the window says while a file is held over it.
fn held_over(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let _ = shell;
    let paths = ExternalPaths(["resources.zip".into()].into_iter().collect());
    window.defer(cx, move |window, cx| {
        let held = FileDropEvent::Entered {
            position: point(px(400.), px(300.)),
            paths,
        };
        window.dispatch_event(PlatformInput::FileDrop(held), cx);
    });
}

fn unfold(screen: &mut Workbench, _: &mut Window, cx: &mut Context<Workbench>) {
    screen.unfold("lost", cx)
}

pub(super) fn all() -> Vec<Shot<Sample>> {
    let mut shots = vec![
        state("start"),
        shown("start-roles", "start").data(|sample| sample.with_roles(false)),
        shown("start-role-missing", "start").data(|sample| sample.with_roles(true)),
        shown("start-role-details", "start")
            .data(|sample| sample.with_roles(false))
            .then(|screen: &mut Workbench, _, cx| screen.open_details(true, cx)),
        asking("start-care", "start", Asks::Care),
        asking("start-what", "start", Asks::What),
        asking("start-ai", "start", Asks::Who),
        asking("start-ai-connected", "start-ai-connected", Asks::Who),
        state("start-no-ai"),
        state("start-plan"),
        shown("start-login", "start-no-ai").data(|sample| {
            sample.show("start-no-ai");
            sample.signs_in = Some(Step::Browser);
        }),
        shown("start-login-code", "start-no-ai")
            .data(|sample| sample.signs_in = Some(Accounts::chatgpt_code())),
        shown("start-login-code-over", "start-no-ai")
            .data(|sample| sample.signs_in = Some(Accounts::code_failed(Why::TooLate))),
        state("start-unpriced"),
        state("start-new"),
        state("start-free"),
        state("start-pricing"),
        state("start-unread"),
        state("start-unread-many"),
        state("start-quest"),
        state("start-slow"),
        asking("start-care-slow", "start-slow", Asks::Care),
        shown("start-details", "start")
            .then(|screen: &mut Workbench, _, cx| screen.open_details(true, cx)),
        state("start-ja"),
        state("start-ja-mangchi"),
        state("start-shared"),
        state("start-mangchi"),
        state("start-mangchi-restart"),
        state("start-mangchi-language"),
        state("start-map"),
        asking("start-map-result", "start-map", Asks::Way),
        state("start-map-beside"),
        state("start-map-both"),
        state("start-map-pack"),
        state("start-map-permafrost"),
        state("start-map-permafrost-pack"),
        asking(
            "start-map-result-permafrost",
            "start-map-permafrost",
            Asks::Way,
        ),
        state("start-map-alpine"),
        asking("start-map-result-alpine", "start-map-alpine", Asks::Way),
        state("start-blind"),
        state("start-file"),
        state("start-file-only"),
    ];
    // What nobody has drawn, because it differs in a word or can't be seen without the program.
    shots.extend([
        shown("workbench-start-unread-open", "start-unread").then(unfold),
        shown("workbench-start-unread-many-open", "start-unread-many").then(unfold),
        shown("workbench-start-kept", "start-kept"),
        shown("workbench-start-kept-older", "start-kept-older"),
        shown("workbench-start-all-kept", "start-all-kept"),
        shown("workbench-start-anew", "start-anew"),
        shown("workbench-start-shown", "start-shown"),
        shown("workbench-start-behind", "start-behind"),
        shown("workbench-start-running", "start-running"),
        shown("workbench-start-limit", "start-limit"),
        shown("workbench-start-nothing", "start-nothing"),
        shown("workbench-start-pictures", "start-pictures"),
        shown("workbench-start-trouble", "start-trouble"),
        asking("workbench-start-what-quests", "start-quest", Asks::What),
        asking("workbench-start-care-pricing", "start-pricing", Asks::Care),
        asking("workbench-start-care-plan", "start-plan", Asks::Care),
        shown("workbench-start-file-comes", "start-file-comes"),
        by_name("workbench-start-by-name", ByName::Unasked),
        by_name("workbench-start-by-name-asking", ByName::Asking),
        by_name("workbench-start-by-name-none", ByName::Nothing),
        by_name("workbench-start-by-name-failed", ByName::Unanswered),
        shown("workbench-start-map-more", "start-map-more"),
        shown("workbench-start-map-copy", "start-map-copy"),
        shown("workbench-start-map-plain", "start-map-plain"),
        shown("workbench-start-map-reading", "start-map-reading"),
        copying("workbench-start-map-result-copy", Usually::InCopy),
        copying("workbench-start-map-result-copies", Usually::OnlyInCopy),
        asking(
            "workbench-start-map-result-full",
            "start-map-full",
            Asks::Way,
        ),
        shown("workbench-start-map-left", "start-map-permafrost-pack")
            .then(|screen: &mut Workbench, _, cx| screen.unfold("left-in-map", cx)),
        shown("workbench-start-drop", "start").act(held_over),
        shown("workbench-start-map-drop", "start-map").act(held_over),
        shown("workbench-check", "check"),
        shown("workbench-check-languages", "check-languages"),
        shown("workbench-check-map", "check-map"),
        shown("workbench-check-map-pack", "check-map-pack"),
        shown("workbench-check-map-part", "check-map-part"),
        shown("workbench-check-map-taking", "check-map-taking"),
        shown("workbench-check-done", "check-done"),
        shown("workbench-check-nothing", "check-nothing"),
        shown("workbench-check-shown", "check-shown"),
        shown("workbench-check-failed", "check-failed"),
    ]);
    shots
}
