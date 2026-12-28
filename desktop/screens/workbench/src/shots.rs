//! The states of a translation. Every page lists its own.

mod done;
mod lists;
mod review;
mod start;
mod work;

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Shell,
    shots::{Shot, shot},
};

use crate::{
    Jobs, Reading, Reviews, Workbench,
    review::poses::Looks,
    sample::{Sample, accounts, all_looks},
    terms::Glossary,
};

pub fn open(
    mut sample: Sample,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let glossary = std::mem::take(&mut sample.glossary);
    let accounts = accounts(sample.signs_in.clone(), cx);
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    match place {
        Place::Jobs => cx.new(|cx| Jobs::new(desk, shell, window, cx)).into(),
        Place::Review(None) => cx.new(|cx| Reviews::new(desk, shell, window, cx)).into(),
        Place::Review(Some(job)) => cx
            .new(|cx| Reading::new(desk, shell, job.clone(), window, cx))
            .into(),
        Place::Terms => {
            let desk = cx.new(|_| Desk::new(Box::new(glossary) as _));
            cx.new(|cx| Glossary::new(desk, shell, window, cx)).into()
        }
        Place::Translate(pack) => cx
            .new(|cx| Workbench::new(desk, accounts, shell, pack.clone(), window, cx))
            .into(),
        _ => cx
            .new(|cx| Looks::new(desk, all_looks(), window, cx))
            .into(),
    }
}

fn place() -> Place {
    Place::Translate("prominence-2".into())
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, place()).data(move |sample: &mut Sample| {
        sample.show(name.strip_prefix("workbench-").unwrap_or(name))
    })
}

pub fn all() -> Vec<Shot<Sample>> {
    let pages = [
        start::all(),
        work::all(),
        done::all(),
        review::all(),
        lists::all(),
    ];
    pages.into_iter().flatten().collect()
}
