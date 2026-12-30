//! The states of this screen.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, NoCurseForge, Place, Shell,
    shots::{Shot, shot},
};

use crate::{
    Browse,
    data::{Query, State},
    sample::Sample,
};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Browse::new(desk, shell, window, cx)).into()
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Browse)
}

fn asked(name: &'static str, change: fn(&mut Query)) -> Shot<Sample> {
    state(name).data(move |sample| sample.ask(change))
}

fn looked_at(name: &'static str, pack: &'static str) -> Shot<Sample> {
    state(name).then(move |browse: &mut Browse, _, cx| browse.pick(pack.into(), cx))
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("browse"),
        state("browse-end").then(|browse: &mut Browse, _, cx| browse.scroll_to(f32::MAX, cx)),
        looked_at("browse-installed", "fabulously-optimized"),
        looked_at("browse-untranslated", "aged"),
        // The filter takes away the one that was picked.
        state("browse-forge").then(|browse: &mut Browse, _, cx| {
            browse.look(|query| query.loader = Some("Forge".into()), cx)
        }),
        asked("browse-search", |query| query.words = "better".into()),
        asked("browse-no-such-name", |query| {
            query.words = "SkyFactory".into()
        }),
        asked("browse-nothing", |query| {
            (query.minecraft, query.loader) = (Some("26.4.1".into()), Some("Forge".into()));
        }),
        state("browse-little-known").data(Sample::know_little),
        state("browse-looking").data(|sample| sample.become_state(State::Looking)),
        state("browse-first").data(Sample::know_nothing),
        state("browse-failed").data(|sample| sample.become_state(State::Failed)),
        state("browse-curseforge").data(Sample::at_curseforge),
        state("browse-curseforge-busy")
            .data(|sample| sample.without_curseforge(NoCurseForge::Busy)),
        state("browse-curseforge-closed")
            .data(|sample| sample.without_curseforge(NoCurseForge::Closed)),
        state("browse-coming").data(Sample::install_first),
        state("browse-thousands")
            .data(Sample::thousands)
            .then(|browse: &mut Browse, _, cx| browse.scroll_to(400_000., cx)),
        state("browse-offline")
            .bar(|bar| bar.offline = true)
            .data(|sample| sample.become_state(State::Offline)),
    ]
}
