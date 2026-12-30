//! The states of this screen, each called as in the design.

use gpui::{AnyView, App, AppContext as _, Entity, Global, WeakEntity, Window};
use moru_frame::{
    Closing, Desk, Place, Shell,
    shots::{Nothing, Shot, shot},
};

use crate::{
    Downloads,
    data::{Act, Source},
    details::List,
    follow,
    sample::Sample,
};

/// The page behind the drawer is opened first and is handed the data, which the drawer then shows.
struct Behind(Entity<Desk<dyn Source>>, Option<List>);

impl Global for Behind {}

pub fn open(
    sample: Sample,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    if *place == Place::Browse {
        let list = sample.list;
        let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
        follow(&desk, shell, cx).detach();
        cx.set_global(Behind(desk, list));
        return cx.new(|_| Nothing).into();
    }
    let Behind(desk, list) = cx.global::<Behind>();
    let (desk, list) = (desk.clone(), *list);
    let drawer = cx.new(|cx| Downloads::new(desk, shell, window, cx));
    if let Some(list) = list {
        drawer.update(cx, |drawer, cx| drawer.list(list, cx));
    }
    drawer.into()
}

fn state(name: &'static str, of: &'static str) -> Shot<Sample> {
    shot(name, Place::Browse)
        .data(move |sample: &mut Sample| sample.show(of))
        .act(|shell, window, cx| shell.show_downloads(true, window, cx))
}

fn unfolded(name: &'static str, of: &'static str) -> Shot<Sample> {
    state(name, of).data(Sample::unfold)
}

fn listed(name: &'static str, list: List) -> Shot<Sample> {
    unfolded(name, "busy").data(move |sample| sample.list = Some(list))
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("fetch", "busy"),
        unfolded("fetch-open", "busy"),
        state("fetch-first", "first"),
        state("fetch-paused", "paused"),
        state("fetch-offline", "offline").bar(|bar| bar.offline = true),
        state("fetch-no-room", "no_room"),
        state("fetch-done", "done").data(Sample::offers_mangchi),
        unfolded("fetch-crowd", "crowd"),
        listed("fetch-again", List::Again),
        unfolded("fetch-building", "building"),
        unfolded("fetch-starting", "launching"),
        unfolded("fetch-starting-fetch", "launching_fetch"),
        state("fetch-closing", "launching").data(|sample| sample.closes(Closing::Asked)),
        state("fetch-stays", "launching").data(|sample| sample.closes(Closing::Stays)),
        state("fetch-by-hand", "by_hand"),
        state("fetch-by-hand-one", "by_hand_one"),
        state("fetch-by-hand-no-app", "by_hand_no_app"),
        state("mangchi-fetch", "done").data(Sample::offers_mangchi),
        // Not drawn for themselves.
        state("downloads-done", "done"),
        listed("downloads-arrived", List::Done),
        listed("downloads-stuck", List::Stuck),
        unfolded("downloads-paused", "paused"),
        unfolded("downloads-offline", "offline"),
        unfolded("downloads-first", "first"),
        state("downloads-music", "music"),
        unfolded("downloads-music-alone", "music").data(|sample| {
            sample.act(Act::Cancel("prominence".into()));
        }),
    ]
}
