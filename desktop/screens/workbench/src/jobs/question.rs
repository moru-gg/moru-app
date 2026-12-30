//! Whether a translation is really to be deleted, and what goes with it.

use gpui::{
    App, ClickEvent, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use moru_frame::words as common;
use moru_ui::{Colors, Dialog, Icon, Leave, Type, asking, button, dialog, line_icon, text};

use super::{Asked, Jobs};
use crate::{
    data::{Act, Job, Problem},
    words::{lists as words, problem},
};

/// How many days what is deleted can be brought back.
const KEPT: usize = 30;

pub(super) struct Question {
    job: Job,
    /// It is being taken out of the game.
    leaves: bool,
    /// Why it couldn't be.
    problem: Option<Problem>,
    asked: Asked,
}

impl Question {
    pub(super) fn of(job: Job) -> Self {
        Self {
            asked: Asked::of(&job),
            leaves: false,
            problem: None,
            job,
        }
    }

    /// What it asks, what has to be known for that, and what can be answered.
    pub(super) fn says(&self, cx: &App) -> Says {
        let job = &self.job;
        if job.applied {
            return Says {
                title: words::IS_IN_GAME.say(cx),
                lines: vec![
                    Said::Loud(job.pack.name.clone()),
                    Said::Plain(words::TAKE_OUT_FIRST.say(cx)),
                ],
                note: None,
                trouble: self.problem.as_ref().map(|trouble| match &*trouble.code {
                    "game-running" => words::QUIT_FIRST.say(cx),
                    _ => problem(trouble, cx),
                }),
                answer: Answer::TakeOut,
            };
        }
        let goes = job
            .headway
            .map(|headway| words::goes_too(headway.by_hand, cx));
        Says {
            title: words::delete_which(&job.pack.name, cx),
            answer: Answer::Delete {
                // Nobody agrees to lose what he hasn't been told of.
                can: goes.is_some(),
            },
            lines: [Said::Plain(words::of(job, cx))]
                .into_iter()
                .chain(goes.map(Said::Loud))
                .chain([Said::Plain(words::LINES_STAY.say(cx))])
                .collect(),
            note: Some(words::comes_back(KEPT, cx)),
            trouble: None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Says {
    pub title: SharedString,
    pub lines: Vec<Said>,
    pub note: Option<SharedString>,
    pub trouble: Option<SharedString>,
    pub answer: Answer,
}

#[derive(Debug, PartialEq)]
pub(super) enum Said {
    Plain(SharedString),
    Loud(SharedString),
}

#[derive(Debug, PartialEq)]
pub(super) enum Answer {
    Delete { can: bool },
    TakeOut,
}

impl Jobs {
    /// Asks whether a translation is to go. One that is in the game is taken out of it first.
    pub(crate) fn ask(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.job(id).cloned() else {
            return;
        };
        self.question = Some(Question::of(job));
        let jobs = cx.weak_entity();
        let view = asking(cx, move |_, cx| {
            let says = jobs.upgrade().and_then(|jobs| {
                let jobs = jobs.read(cx);
                let question = jobs.question.as_ref()?;
                Some((question.says(cx), question.leaves))
            });
            let Some((says, leaves)) = says else {
                return dialog("delete-job", "");
            };
            let on = |does: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                let jobs = jobs.clone();
                move |window: &mut Window, cx: &mut App| {
                    jobs.update(cx, |jobs, cx| does(jobs, window, cx)).ok();
                }
            };
            shown(says, leaves, on(Self::unask), on(Self::answer), cx)
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(view.into()), window, cx))
            .ok();
    }

    fn unask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.question = None;
        self.shell
            .update(cx, |shell, cx| shell.ask(None, window, cx))
            .ok();
    }

    pub(super) fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &mut self.question else {
            return;
        };
        let job = question.job.clone();
        if !job.applied {
            self.unask(window, cx);
            return self.act(&job, Act::Delete(job.id.clone()), cx);
        }
        (question.leaves, question.problem) = (true, None);
        self.act(&job, Act::Detach(job.id.clone()), cx);
        cx.notify();
    }

    /// Follows what becomes of the one that is asked about.
    pub(super) fn hear_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &mut self.question else {
            return;
        };
        let now = self.jobs.iter().find(|job| job.id == question.job.id);
        let Some(now) = now else {
            return self.unask(window, cx);
        };
        if let Some(trouble) = question.asked.hear(now) {
            (question.problem, question.leaves) = (Some(trouble), false);
        }
        let is_out = question.job.applied && !now.applied;
        question.job = now.clone();
        // Whether it is to be deleted as well is another question.
        if is_out {
            self.unask(window, cx)
        }
    }
}

fn shown(
    says: Says,
    leaves: bool,
    close: impl Fn(&mut Window, &mut App) + Clone + 'static,
    answer: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Dialog {
    let p = cx.colors();
    let line = |said| match said {
        Said::Plain(words) => {
            let words = text(words).style(Type::of(15., 400, 24.)).wrap();
            words.into_any_element()
        }
        Said::Loud(words) => {
            let words = text(words).style(Type::of(15., 600, 24.)).wrap();
            // What gets lost stands apart from what it is.
            let above = if says.note.is_some() { 5. } else { 0. };
            div()
                .mt(px(above))
                .child(words.color(p.fg))
                .into_any_element()
        }
    };
    let small = Type::of(14., 430, 22.);
    let note = says.note.as_ref().map(|note| {
        div()
            .flex()
            .gap(px(8.))
            .mt(px(8.))
            .child(line_icon(Icon::Info, 17., p.fg_muted, small))
            .child(text(note.clone()).style(small).wrap().color(p.fg_muted))
    });
    let trouble = says
        .trouble
        .as_ref()
        .map(|trouble| text(trouble.clone()).style(small).wrap().color(p.warn));
    let shut = common::CLOSE.say(cx);
    let leave = close.clone();
    let stay = button("keep", shut.clone())
        .first()
        .on_click(move |_: &ClickEvent, window, cx| close(window, cx));
    let press = move |_: &ClickEvent, window: &mut Window, cx: &mut App| answer(window, cx);
    let whole = dialog("delete-job", says.title);
    let whole = whole
        .children(says.lines.into_iter().map(line))
        .children(note)
        .children(trouble);
    match says.answer {
        Answer::Delete { can } => whole
            .answer(
                button("delete", words::DELETE_JOB.say(cx))
                    .danger()
                    .icon(Icon::Trash)
                    .disabled(!can)
                    .on_click(press),
            )
            .answer(stay),
        Answer::TakeOut => whole.answer(stay).answer(
            button("take-out", words::TAKE_IT_OUT.say(cx))
                .icon(Icon::Undo)
                .busy(leaves)
                .disabled(leaves)
                .on_click(press),
        ),
    }
    .on_close(shut, move |_: &Leave, window, cx| leave(window, cx))
}
