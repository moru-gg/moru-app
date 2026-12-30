//! All translations, those whose lines can be gone over, and what things are to be called.

use gpui::{Context, SharedString, Window};
use moru_frame::{
    Going, Need, Place,
    shots::{Shot, shot},
};

use crate::{
    jobs::Jobs,
    reading::Reading,
    review::{Reviewing, View},
    sample::Sample,
    terms::Glossary,
};

fn jobs(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Jobs).bar(|bar| bar.translates = Some(Going::Running))
}

/// Whether the last one is to go. The window that asks it is busy with this picture.
fn deletes(name: &'static str) -> Shot<Sample> {
    jobs(name).then(|_: &mut Jobs, window, cx| {
        let ask = |jobs: &mut Jobs, _: &(), window: &mut Window, cx: &mut Context<Jobs>| {
            jobs.ask("job-prominence-2-fabric", window, cx)
        };
        let ask = cx.listener(ask);
        window.defer(cx, move |window, cx| ask(&(), window, cx));
    })
}

fn all_lines(lines: &mut Reviewing, window: &mut Window, cx: &mut Context<Reviewing>) {
    lines.pose(View::All, None, window, cx)
}

impl Reading {
    fn pose(
        &mut self,
        pose: impl FnOnce(&mut Reviewing, &mut Window, &mut Context<Reviewing>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self.lines().expect("the lines are gone over");
        lines.update(cx, |lines, cx| pose(lines, window, cx));
    }

    pub fn show_all_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pose(all_lines, window, cx)
    }

    pub fn scroll_lines(&mut self, down: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.pose(|lines, _, cx| lines.scroll_to(down, cx), window, cx)
    }
}

/// The lines of one of them, where there are twenty thousand.
fn lines(
    name: &'static str,
    pose: impl Fn(&mut Reviewing, &mut Window, &mut Context<Reviewing>) + 'static,
) -> Shot<Sample> {
    let of = SharedString::new_static("job-hollow-era-2");
    shot(name, Place::Review(Some(of)))
        .data(|sample: &mut Sample| sample.go_over_many(20_000))
        .then(move |reading: &mut Reading, window, cx| {
            reading.pose(|lines, window, cx| pose(lines, window, cx), window, cx)
        })
}

pub(super) fn all() -> Vec<Shot<Sample>> {
    let terms = |name| shot(name, Place::Terms);
    vec![
        jobs("jobs"),
        jobs("jobs-need")
            .data(Sample::need)
            .bar(|bar| bar.translates = Some(Going::Needs(Need::SignIn))),
        jobs("jobs-rest")
            .data(Sample::rest)
            .bar(|bar| bar.translates = None),
        deletes("jobs-delete").data(|sample: &mut Sample| sample.takes_last_out(0)),
        deletes("jobs-delete-edited").data(|sample: &mut Sample| sample.takes_last_out(12)),
        deletes("jobs-delete-installed"),
        jobs("jobs-nothing-found").then(|jobs: &mut Jobs, _, cx| {
            let search = jobs.search.clone();
            search.update(cx, |search, cx| search.set_words("SkyFactory", cx))
        }),
        shot("empty-jobs", Place::Jobs).data(Sample::forget),
        shot("review", Place::Review(None)),
        lines("review-one", |_, _, _| {}),
        lines("review-many", all_lines),
        shot("empty-review", Place::Review(None)).data(Sample::forget),
        terms("terms"),
        terms("terms-edit").then(|terms: &mut Glossary, window, cx| {
            let first = terms.keys[0].clone();
            terms.begin_edit(&first, None, window, cx)
        }),
        terms("empty-terms").data(|sample: &mut Sample| sample.glossary.clear()),
    ]
}
