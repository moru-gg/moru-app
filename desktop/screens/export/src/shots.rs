//! The states of this screen.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Shell,
    shots::{Shot, shot},
};

use crate::{
    Export,
    data::{Format, Work},
    sample::{CRAFT, Sample},
};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    _: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Export::new(desk, shell, CRAFT.into(), cx))
        .into()
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Export(CRAFT.into()))
}

fn at_work(name: &'static str, work: fn() -> Work) -> Shot<Sample> {
    state(name).data(move |sample| sample.change(|pack| pack.work = work()))
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("export"),
        state("export-chosen").then(|screen: &mut Export, _, cx| {
            screen.choose_format(Format::Prism, cx);
            screen.take_translation(false, cx);
            screen.turn_folder("shaderpacks".into(), false, cx);
            screen.turn_folder("saves".into(), true, cx);
            screen.turn_loose("mods/CTE2ModpackArmors-1.0.3.jar".into(), cx);
        }),
        state("export-untranslated").data(|sample| sample.change(|pack| pack.translation = None)),
        state("export-looking").data(|sample| sample.change(|pack| pack.loose = None)),
        at_work("export-busy", || Work::Exporting { percent: 72 }),
        at_work("export-error", Sample::failure),
    ]
}
