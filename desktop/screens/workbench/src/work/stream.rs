//! The lines as they come: three of them, and every new one below the others.

use std::{collections::VecDeque, time::Duration};

use gpui::{
    App, AppContext, Context, Div, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity,
    Window, div, prelude::FluentBuilder, px,
};
use moru_frame::Desk;
use moru_ui::{Colors, Type, appearing, art, is_short, picture, scrim_side, text};

use crate::{
    Workbench,
    data::{Kind, Live, Source, Stage, Work},
    names, words,
};

const SHOWN: usize = 3;
/// Slowly enough to read one before the next takes its place.
const EACH: Duration = Duration::from_millis(5200);

pub(crate) struct Stream {
    desk: Entity<Desk<dyn Source>>,
    pack: SharedString,
    /// The oldest first.
    lines: VecDeque<Live>,
    /// The one that has come since the page is there.
    new: Option<u64>,
    is_running: bool,
    /// The pointer is over them: somebody reads.
    is_held: bool,
    _goes_on: Task<()>,
}

impl Stream {
    pub(super) fn open(
        desk: Entity<Desk<dyn Source>>,
        pack: SharedString,
        cx: &mut Context<Workbench>,
    ) -> Entity<Self> {
        cx.new(|cx| Self {
            desk,
            pack,
            lines: VecDeque::with_capacity(SHOWN),
            new: None,
            is_running: false,
            is_held: false,
            _goes_on: cx.spawn(async move |stream: WeakEntity<Self>, cx| {
                loop {
                    cx.background_executor().timer(EACH).await;
                    if stream.update(cx, Self::go_on).is_err() {
                        break;
                    }
                }
            }),
        })
    }

    /// Fills up with the last there are. A run that begins anew counts its lines from the first again.
    pub(super) fn follow(&mut self, work: &Work, is_running: bool) {
        self.is_running = is_running;
        let newest = work.live.first().map(|line| line.id);
        let last = self.lines.back().map(|line| line.id);
        if self.lines.len() < SHOWN.min(work.live.len()) || newest < last {
            self.lines.clear();
            self.lines
                .extend(work.live.iter().take(SHOWN).rev().cloned());
        }
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        if !self.is_running || self.is_held {
            return;
        }
        let Stage::Work(work) = self.desk.read(cx).stage(&self.pack) else {
            return;
        };
        let last = self.lines.back().map(|line| line.id);
        let Some(line) = work.live.first().filter(|line| Some(line.id) > last) else {
            return;
        };
        if self.lines.len() == SHOWN {
            self.lines.pop_front();
        }
        self.lines.push_back(line.clone());
        self.new = Some(line.id);
        cx.notify();
    }
}

/// What stands over the lines, on the picture of the pack.
pub(super) fn head(title: SharedString, cover: Option<SharedString>, height: f32, cx: &App) -> Div {
    let p = cx.colors();
    let color = if cover.is_some() { art::fg() } else { p.fg };
    let cover = cover.map(|path| {
        let picture = picture(path).focus(50., 59.).round_top(9.);
        div()
            .absolute()
            .inset_0()
            .child(picture.absolute().size_full())
            .child(scrim_side().round_top(9.))
    });
    let title = text(title).style(Type::of(17., 660, 24.)).color(color);
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(height))
        .px(px(20.))
        .rounded_t(px(9.))
        .bg(p.bg_deep)
        .children(cover)
        .child(div().relative().child(title))
}

/// Where a line is met: 「퀘스트」, or the mod it is from.
fn place(line: &Live, cx: &App) -> SharedString {
    match line.kind {
        Kind::Quests => words::kind(Kind::Quests).say(cx),
        _ => names::file_name(&line.file, cx),
    }
}

impl Render for Stream {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_short = is_short(window);
        let (above, below, gap) = if is_short {
            (7., 7., 1.)
        } else {
            (11., 12., 3.)
        };
        let words = match is_short {
            true => Type::of(15., 570, 21.),
            false => Type::of(16., 570, 23.),
        };
        let mut rows = Vec::with_capacity(SHOWN);
        for (ix, line) in self.lines.iter().enumerate() {
            let seen = match self.new == Some(line.id) {
                true => appearing(ElementId::from(("line", line.id)), window, cx),
                false => 1.,
            };
            let p = cx.colors();
            let place = text(place(line, cx)).style(Type::of(13., 500, 18.));
            let source = text(line.source.clone()).style(Type::of(14., 400, 20.));
            let row = div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .justify_center()
                .gap(px(gap))
                .min_w_0()
                .px(px(20.))
                .pt(px(above))
                .pb(px(below))
                .opacity(seen)
                .when(ix > 0, |row| {
                    let line = div().absolute().top_0().left(px(20.)).right(px(20.));
                    row.child(line.h(px(1.)).bg(p.line))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(div().min_w_0().child(source.ellipsis().color(p.fg_2)))
                        .child(div().flex_none().child(place.color(p.fg_muted))),
                )
                .child(text(line.text.clone()).style(words).ellipsis().color(p.fg));
            rows.push(row);
        }
        div()
            .id("lines")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .on_hover(cx.listener(|stream, over, _, _| stream.is_held = *over))
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::sample::Sample;

    #[gpui::test]
    fn a_new_line_comes_below_and_the_oldest_goes(cx: &mut TestAppContext) {
        let mut sample = Sample::default();
        sample.show("work");
        let Stage::Work(work) = sample.stage("") else {
            panic!("it is at work")
        };
        let line = |id: u64| Live {
            id,
            ..work.live[0].clone()
        };
        let with = |ids: &[u64]| Work {
            live: ids.iter().rev().map(|id| line(*id)).collect(),
            ..Work::clone(&work)
        };
        let desk = cx.new(|_| Desk::new(Box::new(sample) as Box<dyn Source>));
        let mut stream = Stream {
            desk,
            pack: "pack".into(),
            lines: VecDeque::new(),
            new: None,
            is_running: true,
            is_held: false,
            _goes_on: Task::ready(()),
        };
        let shown = |stream: &Stream| stream.lines.iter().map(|line| line.id).collect::<Vec<_>>();
        stream.follow(&with(&[1, 2]), true);
        assert_eq!(shown(&stream), [1, 2]);
        stream.follow(&with(&[1, 2, 3, 4]), true);
        assert_eq!(shown(&stream), [2, 3, 4]);
        // What comes after that comes one by one, and not all at once.
        stream.follow(&with(&[4, 5, 6, 7]), true);
        assert_eq!(shown(&stream), [2, 3, 4]);
        // Another run of the same job.
        stream.follow(&with(&[1]), true);
        assert_eq!(shown(&stream), [1]);
    }
}
