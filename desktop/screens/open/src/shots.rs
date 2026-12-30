//! The states of this screen.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Bar, Closing, Desk, NoCurseForge, Place, Shell,
    shots::{Shot, shot},
};

use crate::{
    Open,
    data::{App as TheirApp, Nowhere, Opened, State},
    sample::Sample,
};

const LINK: &str = "moru://pack/modrinth/EGs3lC8D/281701e7-e4f5-4881-8ae0-464e7fcfab3d";

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Open::new(LINK.into(), desk, shell, window, cx))
        .into()
}

fn state(name: &'static str, change: fn(&mut Sample)) -> Shot<Sample> {
    shot(name, Place::Open(LINK.into())).data(change)
}

/// Somebody has asked the game to close.
fn closes(sample: &mut Sample, state: State, closing: Closing) {
    sample.become_state(state);
    sample.change(|found| found.closing = Some(closing));
}

fn fetches(bar: &mut Bar, says: &'static str, percent: u8) {
    *bar = Bar::fetching(says, 1, "", percent);
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("open-before", |_| {}),
        state("open-only-install", |sample| {
            sample.change(|found| found.plays = false)
        }),
        state("open-files", Sample::become_files),
        state("open-older", Sample::grow_old),
        state("open-older-new", |sample| {
            sample.grow_old();
            sample.choose("v4.3.0".into());
        }),
        state("open-looking", |sample| {
            sample.become_opened(Opened::Looking)
        }),
        state("open-getting", Sample::getting).bar(|bar| fetches(bar, "받는 중 1개", 64)),
        state("open-paused", Sample::paused),
        state("open-no-network", Sample::without_network).bar(|bar| {
            fetches(bar, "인터넷 대기 중", 64);
            bar.offline = true;
        }),
        state("open-broken", Sample::broken).bar(|bar| fetches(bar, "받기 멈춤", 71)),
        state("open-failed", Sample::failed).bar(|bar| fetches(bar, "받기 멈춤", 0)),
        state("open-no-room", Sample::without_room),
        state("open-ready", |sample| sample.become_state(State::Here)),
        state("open-not-in", Sample::without_translation),
        state("open-starting", Sample::starting),
        state("open-running", |sample| {
            sample.become_state(State::Running("01:14".into()))
        }),
        state("open-closing", |sample| {
            closes(sample, State::Running("01:14".into()), Closing::Asked)
        }),
        state("open-stays", |sample| {
            closes(sample, State::Running("01:41".into()), Closing::Stays)
        }),
        state("open-starting-stays", |sample| {
            closes(sample, State::Starting(None), Closing::Stays)
        }),
        state("open-curseforge", |sample| {
            sample.become_theirs(TheirApp::Ready)
        }),
        state("open-curseforge-no-app", |sample| {
            sample.become_theirs(TheirApp::Missing)
        }),
        state("open-curseforge-waiting", |sample| {
            sample.become_theirs(TheirApp::Getting { done: 124, of: 312 })
        })
        .bar(|bar| fetches(bar, "받는 중 1개", 40)),
        state("open-curseforge-found", |sample| {
            sample.become_theirs(TheirApp::HasIt)
        }),
        state("open-unknown", |sample| {
            sample.become_nowhere(Nowhere::Gone)
        }),
        state("open-later", |sample| sample.become_nowhere(Nowhere::Later)),
        state("open-no-answer", |sample| {
            sample.become_nowhere(Nowhere::NoAnswer("moru.gg가 답하지 않아요".into()))
        }),
        state("open-curseforge-closed", |sample| {
            sample.become_nowhere(Nowhere::NoCurseForge(NoCurseForge::Closed))
        }),
        state("open-curseforge-busy", |sample| {
            sample.become_nowhere(Nowhere::NoCurseForge(NoCurseForge::Busy))
        }),
        state("open-offline", |sample| {
            sample.become_opened(Opened::Offline)
        })
        .bar(|bar| bar.offline = true),
    ]
}
