//! The states of this screen.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Shell,
    shots::{Shot, shot},
};

use crate::{Create, data::Work, sample::Sample};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Create::new(desk, shell, window, cx)).into()
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Create)
}

fn named(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|screen: &mut Create, _, cx| {
        screen
            .name
            .update(cx, |name, cx| name.set_words("주말 모험", cx))
    })
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("make"),
        named(state("make-named")),
        named(state("make-vanilla"))
            .then(|screen: &mut Create, _, cx| screen.choose_loader(None, cx)),
        named(state("make-busy").data(|sample| sample.set_work(Work::Making))),
        named(state("make-failed").data(|sample| sample.set_work(Sample::failure()))),
    ]
}
