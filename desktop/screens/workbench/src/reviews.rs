//! 「검수」: the translations whose lines somebody can go over. What has the most to look at comes first.

#[cfg(test)]
mod tests;

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Entity, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity,
    Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Place, Shell, ago, say, words as common};
use moru_ui::{
    Breadth, Colors, Field, FieldEvent, Icon, Touch, Type, blank, button, pressable, rows, scroll,
    single, text,
};

use crate::{
    data::{Job, Source, Status},
    lists::{self, Order},
    reading::Reading,
    words::lists as words,
};

/// One that has just got through can be gone over whatever there is in it.
const FRESH: Duration = Duration::from_secs(12 * 60 * 60);
/// In which order they stand is decided once all of them are counted, or after this long.
const PATIENCE: Duration = Duration::from_millis(600);

pub struct Reviews {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    search: Entity<Field>,
    jobs: Arc<[Job]>,
    order: Order,
    /// Where among all of them the one in each line is. None where one is gone.
    lines: Vec<Option<usize>>,
    /// Goes up when a number stands for another line.
    turn: u64,
    /// They have their order. Before that nobody sees any.
    is_settled: bool,
    is_late: bool,
    scroll: ScrollHandle,
    _patience: Task<()>,
    _watch: [Subscription; 3],
}

/// How wide what stands behind the names is.
#[derive(Clone, Copy)]
struct Columns {
    open: f32,
    by_hand: f32,
    /// After those, so that they don't touch the button.
    apart: f32,
    button: f32,
    fit: f32,
    gap: f32,
    /// The pictures somebody wrote on stand under the lines.
    is_tight: bool,
}

impl Columns {
    fn of(window: &Window) -> Self {
        match f32::from(window.viewport_size().width) <= 1080. {
            true => Self {
                open: 140.,
                by_hand: 108.,
                apart: 6.,
                button: 86.,
                fit: 103.,
                gap: 5.,
                is_tight: true,
            },
            false => Self {
                open: 142.,
                by_hand: 160.,
                apart: 10.,
                button: 105.,
                fit: 133.,
                gap: 8.,
                is_tight: false,
            },
        }
    }
}

fn can_be_read(job: &Job, now: SystemTime) -> bool {
    let age = now.duration_since(job.changed).unwrap_or_default();
    let has_any = job
        .headway
        .is_some_and(|headway| headway.open + headway.by_hand + headway.pictures > 0);
    job.status == Status::Done && (has_any || age < FRESH)
}

/// Some of its lines stand on something in a world, so that it can be seen whether they fit there.
fn has_places(job: &Job) -> bool {
    job.pack.map || job.headway.is_some_and(|headway| headway.has_places)
}

fn open(job: &Job) -> usize {
    job.headway.map_or(0, |headway| headway.open)
}

impl Reviews {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| lists::search("find-reviews", window, cx));
        let watch = [
            cx.observe(&desk, |screen, _, cx| screen.follow(cx)),
            say(&desk, &shell, cx),
            cx.subscribe(&search, |screen, _, event: &FieldEvent, cx| {
                if matches!(event, FieldEvent::Changed) {
                    screen.lay_out(cx)
                }
            }),
        ];
        let patience = cx.spawn(async move |screen, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let settle = |screen: &mut Self, cx: &mut Context<Self>| {
                screen.is_late = true;
                screen.take(cx);
            };
            screen.update(cx, settle).ok();
        });
        let mut screen = Self {
            jobs: desk.read(cx).past(),
            desk,
            shell,
            search,
            order: Order::default(),
            lines: Vec::new(),
            turn: 0,
            is_settled: false,
            is_late: false,
            scroll: ScrollHandle::new(),
            _patience: patience,
            _watch: watch,
        };
        screen.take(cx);
        screen.count_lines(cx);
        screen
    }

    /// Somebody is back from the lines of one. Everything stands where it stood.
    pub fn come_again(&mut self, cx: &mut Context<Self>) {
        self.count_lines(cx)
    }

    fn count_lines(&self, cx: &mut Context<Self>) {
        lists::count_lines(&self.desk, cx)
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let jobs = self.desk.read(cx).past();
        if Arc::ptr_eq(&jobs, &self.jobs) {
            return;
        }
        self.jobs = jobs;
        self.take(cx);
        let shell = self.shell.upgrade();
        if !self.is_counted() && shell.is_some_and(|shell| shell.read(cx).shows(cx)) {
            self.count_lines(cx);
        }
    }

    fn is_counted(&self) -> bool {
        let mut done = self.jobs.iter().filter(|job| job.status == Status::Done);
        done.all(|job| job.headway.is_some())
    }

    fn take(&mut self, cx: &mut Context<Self>) {
        let is_known = self.desk.read(cx).knows_past();
        self.is_settled |= is_known && (self.is_late || self.is_counted());
        if !self.is_settled {
            return;
        }
        let now = SystemTime::now();
        let jobs = self.jobs.iter().enumerate();
        let mut jobs: Vec<_> = jobs.filter(|(_, job)| can_be_read(job, now)).collect();
        jobs.sort_by_key(|(_, job)| std::cmp::Reverse(open(job)));
        // One that was gone over to its end is no less there than before.
        let done = self.jobs.iter().enumerate();
        let done = done.filter(|(_, job)| {
            job.status == Status::Done && self.order.has(&job.id) && !can_be_read(job, now)
        });
        jobs.extend(done.collect::<Vec<_>>());
        let named = |(at, job): (usize, &Job)| (at, job.id.clone(), job.pack.name.clone());
        self.order.follow(jobs.into_iter().map(named));
        self.lay_out(cx);
    }

    fn lay_out(&mut self, cx: &mut Context<Self>) {
        let wanted = lists::wanted(&self.search, cx);
        let lines: Vec<_> = self.order.with(&wanted).map(|slot| slot.at).collect();
        if lines != self.lines {
            self.lines = lines;
            self.turn += 1;
        }
        cx.notify();
    }

    /// Goes to the lines of one, or right to where they stand in the game.
    fn read(&self, id: &str, places: bool, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place::Review(Some(id.to_owned().into()));
        let go = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.go(place, window, cx);
            shell.screen()
        };
        let screen = self.shell.update(cx, go);
        let reading = screen.map(|screen| screen.downcast::<Reading>());
        if let Ok(Ok(reading)) = reading
            && places
        {
            reading.update(cx, |reading, cx| reading.show_places(window, cx));
        }
    }

    fn row(&self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let height = height(window);
        let at = self.lines.get(ix).copied().flatten();
        let Some(job) = at.and_then(|at| self.jobs.get(at)) else {
            return lists::gap(height, cx).into_any_element();
        };
        let is_first = self.lines.iter().position(Option::is_some) == Some(ix);
        let columns = Columns::of(window);
        let name = &job.pack.name;
        let since = SystemTime::now().duration_since(job.changed);
        let when = ago((since.unwrap_or_default().as_secs() / 60) as u32, cx);
        let about = SharedString::from(format!("{when}, {}", words::of(job, cx)));
        let headway = job.headway.unwrap_or_default();
        let id = SharedString::from(format!("open-{}", job.id));
        let touch = Touch::on(id.clone(), window, cx);
        let reads = |places: bool| {
            let id = job.id.clone();
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.read(&id, places, window, cx)
            })
        };
        let named = pressable(id, format!("{name}, {about}"), &touch, cx)
            .on_click(reads(false))
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(if columns.is_tight { 6. } else { 11. }))
            .h_full()
            .min_w_0()
            .child(lists::mark(&job.pack, cx))
            .child(lists::named(name.clone(), about, cx))
            .children(touch.ring_inside(6., cx));
        let p = cx.colors();
        let some = |word, number: usize| {
            let words = crate::words::counted(word, "n", number, cx);
            let words = text(words).style(Type::of(13., 400, 22.)).tabular();
            (number > 0).then(|| words.end())
        };
        let by_hand = div()
            .flex()
            .flex_none()
            .justify_end()
            .w(px(columns.by_hand))
            .pr(px(columns.apart))
            .gap_x(px(4.))
            .when(columns.is_tight, |by_hand| by_hand.flex_col())
            .children(some(words::EDITED, headway.by_hand))
            .children(some(words::EDITED_PICTURES, headway.pictures));
        let (id, fits) = (&job.id, words::SEE_FIT.say(cx));
        let button = button(SharedString::from(format!("read-{id}")), {
            let word = match headway.open {
                0 => words::VIEW_TEXT,
                _ => words::EDIT_TEXT,
            };
            word.say(cx)
        })
        .small()
        .wide()
        .on_click(reads(false));
        let fit = has_places(job).then(|| {
            let fit = SharedString::from(format!("fit-{id}"));
            lists::beside(fit, fits, Icon::Monitor, columns.is_tight).on_click(reads(true))
        });
        lists::row(&job.id, height, 12., cx)
            .gap(px(columns.gap))
            .text_color(p.fg_2)
            .child(named)
            .child(
                div()
                    .flex_none()
                    .w(px(columns.open))
                    .children(some(words::TO_CHECK, headway.open).map(|words| words.color(p.warn))),
            )
            .child(by_hand)
            .child(
                div()
                    .flex_none()
                    .w(px(columns.button))
                    .child(match is_first {
                        true => button.primary(),
                        false => button,
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(columns.fit))
                    .children(fit),
            )
            .into_any_element()
    }

    fn list(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut listed = self
            .lines
            .iter()
            .flatten()
            .filter_map(|at| self.jobs.get(*at));
        let hint = match listed.any(has_places) {
            true => words::EDIT_AND_SEE_FREE,
            false => words::EDIT_FREE,
        };
        let number = self.is_settled.then(|| self.order.len());
        let (title, hint) = (common::REVIEW.say(cx), hint.say(cx));
        let head = lists::head(title, number, Some(hint), &self.search, window, cx);
        let rows = match self.lines.is_empty() {
            _ if !self.is_settled => lists::waiting().into_any_element(),
            true => {
                let clear = cx.listener(|screen, _: &ClickEvent, window, cx| {
                    lists::clear(&screen.search, window, cx)
                });
                lists::nothing(&self.search, true, clear, window, cx).into_any_element()
            }
            false => {
                let (screen, height) = (cx.entity(), height(window));
                rows(
                    "reviews",
                    self.lines.len(),
                    self.turn,
                    move |_| px(height),
                    move |ix, window, cx| {
                        screen.update(cx, |screen, cx| screen.row(ix, window, cx))
                    },
                )
                .into_any_element()
            }
        };
        let rows = scroll("all-reviews", &self.scroll).child(rows);
        lists::shell(cx)
            .child(head)
            .child(div().flex_1().min_h_0().child(rows))
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let language = self.desk.read(cx).language();
        let to_packs = lists::to_packs(cx).on_click(cx.listener(|screen, _, window, cx| {
            let go = |shell: &mut Shell, cx: &mut Context<Shell>| shell.go(Place::Home, window, cx);
            screen.shell.update(cx, go).ok();
        }));
        single("empty-review", &self.scroll)
            .most(560.)
            .child(
                blank("nothing-to-read", Icon::Eye, words::NOTHING_TO_READ.say(cx))
                    .says(words::read_here(&language, cx))
                    .action(to_packs),
            )
            .into_any_element()
    }
}

fn height(window: &Window) -> f32 {
    lists::height(48., 46., window)
}

impl Render for Reviews {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_settled && self.order.len() == 0 {
            return self.empty(cx);
        }
        lists::page(1630., Breadth::Table, window)
            .child(self.list(window, cx))
            .into_any_element()
    }
}
