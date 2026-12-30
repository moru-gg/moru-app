//! The states of this screen.

use std::path::Path;

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Shell, Side,
    shots::{Shot, shot},
};

use crate::{Import, data::Way, sample::Sample};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    _: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Import::new(desk, shell, cx)).into()
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Import).side(Side::Play)
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("import"),
        state("import-chosen").then(|screen: &mut Import, _, cx| {
            screen.choose_way(Way::Copy, cx);
            for pack in ["cobbleverse", "craft-to-exile-2", "all-the-mods-10"] {
                screen.choose(format!("CurseForge/{pack}").into(), true, cx);
            }
        }),
        state("import-given").data(|sample| sample.give(Path::new("Prominence II v4.3.0.zip"))),
        state("import-refused").data(Sample::refuse),
        state("import-unanswered").data(Sample::go_unanswered),
        state("import-nothing").data(|sample| sample.change(|found| found.shelves.clear())),
    ]
}
