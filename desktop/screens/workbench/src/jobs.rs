//! 「작업」: each translation that is under way on a card of its own, and under them all there have been.

mod question;
#[cfg(test)]
mod tests;

use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, Hsla, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, canvas, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Place, Shell, Word, ago, say};
use moru_ui::{
    Breadth, Colors, Field, FieldEvent, Icon, Room, Touch, Type, blank, button, icon_button,
    pressable, rows, scroll, single, text,
};

use crate::{
    data::{Act, Job, MapWay, Problem, Remedy, Source, Status, Trouble},
    lists::{self, Order},
    words::{lists as words, problem, remedy},
};
use question::Question;

/// Beside each other so many cards have room, and what is on them can still be read.
const CARDS: usize = 3;
/// How long what came of a translation is worth a look before the lines it is made of.
const FRESH: Duration = Duration::from_secs(12 * 60 * 60);

pub struct Jobs {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    pub(crate) search: Entity<Field>,
    jobs: Arc<[Job]>,
    /// Those that were under way when somebody came or have begun since, by their ids. They stay here once they are through.
    cards: Vec<SharedString>,
    is_arranged: bool,
    /// The card somebody comes for most likely.
    lead: Option<SharedString>,
    order: Order,
    lines: Vec<Line>,
    /// Goes up when a number stands for another line.
    turn: u64,
    is_wide: bool,
    scroll: ScrollHandle,
    cards_scroll: ScrollHandle,
    /// How high the cards were at most in a window that is this wide. One that is through needs less, and nothing below them
    /// is to move for that.
    held: Rc<Cell<(f32, f32)>>,
    question: Option<Question>,
    asked: Option<Asked>,
    _watch: [Subscription; 3],
}

/// What stands in a line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// By its place among all of them.
    Job(usize),
    Gone,
}

/// A job something was asked of, for whatever goes wrong with that.
struct Asked {
    id: SharedString,
    heard: Option<Problem>,
}

impl Asked {
    fn of(job: &Job) -> Self {
        Self {
            id: job.id.clone(),
            heard: job.problem.clone(),
        }
    }

    /// What has gone wrong since. What did before that is no answer to it.
    fn hear(&mut self, job: &Job) -> Option<Problem> {
        if job.problem == self.heard {
            return None;
        }
        self.heard = job.problem.clone();
        self.heard.clone()
    }
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deed {
    Follow,
    Result,
    SignIn,
    GoOn,
    Pause,
    Read,
}

impl Deed {
    fn word(self, job: &Job) -> Word {
        match self {
            Self::Follow => words::FOLLOW,
            Self::Result => words::RESULT,
            Self::SignIn => remedy(Remedy::SignIn),
            Self::GoOn => remedy(Remedy::Resume),
            Self::Pause => words::PAUSE_IT,
            Self::Read if job.headway.is_some_and(|headway| headway.open > 0) => words::EDIT_TEXT,
            Self::Read => words::VIEW_TEXT,
        }
    }
}

/// What stands first among those that are under way. None for one that isn't.
fn rank(job: &Job) -> Option<u8> {
    match job.status {
        Status::Running | Status::Finishing => Some(0),
        Status::Needs => Some(1),
        Status::Waiting => Some(2),
        Status::Queued => Some(3),
        Status::Paused => Some(4),
        Status::Done | Status::Stopped => None,
    }
}

/// Whether nothing goes on with it, so that it can be deleted.
fn is_at_rest(job: &Job) -> bool {
    matches!(
        job.status,
        Status::Done | Status::Stopped | Status::Paused | Status::Needs
    )
}

fn is_signed_out(job: &Job) -> bool {
    job.need == Some(Trouble::SignIn) && job.signs_in
}

/// What there is to do about one on a card. What the first one is for isn't pausing it.
fn deed(job: &Job, leads: bool) -> Deed {
    match job.status {
        Status::Done => Deed::Result,
        Status::Paused => Deed::GoOn,
        Status::Needs if is_signed_out(job) => Deed::SignIn,
        Status::Running if !leads && job.stopping.is_none() => Deed::Pause,
        _ => Deed::Follow,
    }
}

/// The same in the list.
fn deed_in_list(job: &Job, now: SystemTime) -> Deed {
    let age = now.duration_since(job.changed).unwrap_or_default();
    match job.status {
        Status::Done if age >= FRESH => Deed::Read,
        _ => deed(job, false),
    }
}

impl Jobs {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| lists::search("find-jobs", window, cx));
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.follow(window, cx)
            }),
            say(&desk, &shell, cx),
            cx.subscribe(&search, |screen, _, event: &FieldEvent, cx| {
                if matches!(event, FieldEvent::Changed) {
                    screen.lay_out(cx)
                }
            }),
        ];
        let mut screen = Self {
            desk,
            shell,
            search,
            jobs: Arc::new([]),
            cards: Vec::new(),
            lead: None,
            is_arranged: false,
            order: Order::default(),
            lines: Vec::new(),
            turn: 0,
            is_wide: Breadth::Whole.of(window).is_some(),
            scroll: ScrollHandle::new(),
            cards_scroll: ScrollHandle::new(),
            held: Rc::default(),
            question: None,
            asked: None,
            _watch: watch,
        };
        let jobs = screen.desk.read(cx).past();
        screen.take(jobs, cx);
        screen.count_lines(cx);
        screen
    }

    /// Which of those that are under way come first, for as long as somebody is here.
    fn arrange(&mut self) {
        let mut under_way: Vec<_> = self.jobs.iter().filter(|job| rank(job).is_some()).collect();
        // They are here with the newest first, and get their turns the other way around.
        let since = |job: &Job| match job.status {
            Status::Queued => job.changed,
            _ => SystemTime::UNIX_EPOCH,
        };
        under_way.sort_by_key(|job| (rank(job), since(job)));
        self.cards = under_way.iter().map(|job| job.id.clone()).collect();
        if !self.is_wide {
            under_way.truncate(CARDS);
        }
        let first = |status| under_way.iter().find(|job| job.status == status);
        let lead = first(Status::Needs)
            .or_else(|| first(Status::Paused))
            .or_else(|| under_way.first());
        self.lead = lead.map(|job| job.id.clone());
    }

    /// Somebody is back from one of them. Everything stands where it stood.
    pub fn come_again(&mut self, cx: &mut Context<Self>) {
        self.count_lines(cx)
    }

    fn count_lines(&self, cx: &mut Context<Self>) {
        lists::count_lines(&self.desk, cx)
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let jobs = self.desk.read(cx).past();
        if Arc::ptr_eq(&jobs, &self.jobs) {
            return;
        }
        self.take(jobs, cx);
        // Whoever has gone on from here is led nowhere any more.
        if !self
            .shell
            .upgrade()
            .is_some_and(|shell| shell.read(cx).shows(cx))
        {
            self.asked = None;
            return;
        }
        let is_unknown = |job: &Job| is_at_rest(job) && job.headway.is_none();
        if self.jobs.iter().any(is_unknown) {
            self.count_lines(cx);
        }
        self.hear(window, cx);
    }

    fn take(&mut self, jobs: Arc<[Job]>, cx: &mut Context<Self>) {
        self.jobs = jobs;
        if !self.is_arranged && self.desk.read(cx).knows_past() {
            self.is_arranged = true;
            self.arrange();
        }
        // Another one that has begun gets a card as long as there is room, and stands at the end of the list otherwise.
        for job in self.jobs.iter().filter(|job| rank(job).is_some()) {
            let has_room = self.is_wide || self.cards.len() < CARDS;
            if has_room && !self.cards.contains(&job.id) && !self.order.has(&job.id) {
                self.cards.push(job.id.clone());
            }
        }
        let past = self.jobs.iter().enumerate();
        let past = past.filter(|(_, job)| !self.cards.contains(&job.id));
        let named = |(at, job): (usize, &Job)| (at, job.id.clone(), job.pack.name.clone());
        self.order.follow(past.map(named));
        self.lay_out(cx);
    }

    fn at(&self, id: &str) -> Option<usize> {
        self.jobs.iter().position(|job| job.id == *id)
    }

    fn job(&self, id: &str) -> Option<&Job> {
        self.at(id).map(|at| &self.jobs[at])
    }

    /// Those that have a card; the others are the first lines of the list.
    fn on_cards(&self) -> (&[SharedString], &[SharedString]) {
        let room = if self.is_wide { usize::MAX } else { CARDS };
        self.cards.split_at(self.cards.len().min(room))
    }

    fn lay_out(&mut self, cx: &mut Context<Self>) {
        let wanted = lists::wanted(&self.search, cx);
        let more = self.on_cards().1.iter().filter_map(|id| self.at(id));
        let is_wanted = |at: &usize| {
            let name = &self.jobs[*at].pack.name;
            name.to_lowercase().contains(&wanted)
        };
        let more = more.filter(is_wanted).map(Line::Job);
        let past = self.order.with(&wanted);
        let past = past.map(|slot| slot.at.map_or(Line::Gone, Line::Job));
        let lines: Vec<_> = more.chain(past).collect();
        if lines != self.lines {
            self.lines = lines;
            self.turn += 1;
        }
        cx.notify();
    }

    /// Whether what was last asked for went wrong.
    fn hear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hear_question(window, cx);
        let Some(asked) = &mut self.asked else { return };
        let job = self.jobs.iter().find(|job| job.id == asked.id);
        let Some((job, trouble)) = job.and_then(|job| Some((job, asked.hear(job)?))) else {
            return;
        };
        let job = job.clone();
        self.asked = None;
        // What it costs has to be seen first, and that stands on its page.
        if matches!(&*trouble.code, "price-unseen" | "approval-needed") {
            return self.open(&job, window, cx);
        }
        let words = problem(&trouble, cx);
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    fn act(&self, job: &Job, act: Act, cx: &mut Context<Self>) {
        let place = job.place.clone();
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&place, act))
        });
    }

    fn go(&self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// Shows it where its pack is translated.
    fn open(&mut self, job: &Job, window: &mut Window, cx: &mut Context<Self>) {
        self.act(job, Act::Open(job.id.clone()), cx);
        self.go(Place::Translate(job.place.clone()), window, cx);
    }

    fn does(&mut self, id: &str, deed: Deed, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.job(id).cloned() else {
            return;
        };
        let act = match deed {
            Deed::Follow | Deed::Result => return self.open(&job, window, cx),
            Deed::Read => return self.go(Place::Review(Some(job.id)), window, cx),
            Deed::SignIn => Act::Fix,
            Deed::GoOn => Act::Resume,
            Deed::Pause => Act::Pause,
        };
        self.asked = Some(Asked::of(&job));
        self.act(&job, Act::Open(job.id.clone()), cx);
        self.act(&job, act, cx);
        // How far that is, and what ends it, is on its page.
        if deed == Deed::SignIn {
            self.go(Place::Translate(job.place), window, cx);
        }
    }

    fn cards(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let ids = self.on_cards().0.iter();
        let jobs: Vec<_> = ids.filter_map(|id| self.job(id)).cloned().collect();
        if jobs.is_empty() {
            return None;
        }
        let p = cx.colors();
        let is_over = jobs.iter().all(|job| rank(job).is_none());
        let title = if is_over {
            words::JUST_NOW
        } else {
            words::UNDER_WAY
        };
        let title = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .ml(px(2.))
            .mb(px(7.))
            .child(moru_ui::dot(p.ok))
            .child(lists::title(title.say(cx), 14.).color(p.fg_2));
        let shape = Shape::of(self.is_wide, jobs.len(), window);
        let twice = |job: &Job| {
            let mut others = jobs.iter().filter(|other| other.id != job.id);
            others.any(|other| other.place == job.place)
        };
        let cards: Vec<_> = jobs
            .iter()
            .map(|job| self.card(job, twice(job), shape, window, cx))
            .collect();
        let whole = div().flex().flex_col().min_h_0().min_w_0().child(title);
        if self.is_wide {
            let cards = div().flex().flex_col().gap(px(10.)).children(cards);
            return Some(whole.child(scroll("cards", &self.cards_scroll).snug().child(cards)));
        }
        let width = f32::from(window.viewport_size().width);
        let held = self.held.clone();
        let least = match held.get() {
            (of, height) if of == width => height,
            _ => 0.,
        };
        let hold = canvas(
            move |bounds, _, _| held.set((width, least.max(bounds.size.height.into()))),
            |_, _, _, _| {},
        );
        let cards = div()
            .relative()
            .flex()
            .gap(px(10.))
            .min_h(px(least))
            .children(cards)
            .child(hold.absolute().inset_0());
        Some(whole.flex_none().child(cards))
    }

    /// `twice`: there is another one of the same pack, so that only the language tells them apart.
    fn card(
        &self,
        job: &Job,
        twice: bool,
        shape: Shape,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = SharedString::from(format!("card-{}", job.id));
        let touch = Touch::on(id.clone(), window, cx);
        let p = cx.colors();
        let is_through = job.status == Status::Done;
        let needs = job.status == Status::Needs;
        let (ground, edge, color) = match needs {
            true => (p.warn_soft, p.warn, p.warn),
            false => (p.surface, p.line, p.fg_2),
        };
        let name = match twice {
            true => {
                let language = crate::words::game_language(&job.languages.1, cx);
                format!("{} ({language})", job.pack.name).into()
            }
            false => job.pack.name.clone(),
        };
        let now = match is_through {
            true => words::ended(job, cx),
            false => words::far(job, SystemTime::now(), cx),
        };
        let done = match job.status {
            Status::Done => Some(1.),
            // Also before anything is known of it, so that nothing below moves then.
            Status::Running | Status::Finishing | Status::Paused => {
                Some(job.progress.unwrap_or_default())
            }
            _ => None,
        };
        let bar = done.map(|done| {
            let color = match job.status {
                Status::Paused => p.cream,
                _ => p.sage,
            };
            lists::rail(done, color, cx)
        });
        let leads = self.lead.as_ref() == Some(&job.id);
        let deed = deed(job, leads);
        let press = {
            let id = job.id.clone();
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.does(&id, deed, window, cx)
            })
        };
        let open = {
            let id = job.id.clone();
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.does(&id, Deed::Follow, window, cx)
            })
        };
        let named = pressable(id, format!("{name}, {now}"), &touch, cx)
            .on_click(open)
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(if shape.is_tight { 7. } else { 12. }))
            .min_w_0()
            .when(shape.has_picture, |named| {
                named.child(lists::mark(&job.pack, cx))
            })
            .child(standing(name, now, color, bar, shape))
            .children(touch.ring(6., cx));
        let button = button(
            SharedString::from(format!("do-{}", job.id)),
            deed.word(job).say(cx),
        )
        .small()
        .on_click(press);
        div()
            .flex()
            .flex_1()
            .flex_basis(px(0.))
            .items_center()
            .gap(px(if shape.is_tight { 6. } else { 10. }))
            .min_w_0()
            .px(px(if shape.is_tight { 8. } else { 13. }))
            .py(px(shape.above))
            .rounded(px(8.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .child(named)
            .child(match leads {
                true => button.primary(),
                false => button,
            })
            .into_any_element()
    }

    fn list(
        &self,
        count: usize,
        is_alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = words::PAST.say(cx);
        let head = lists::head(title, Some(count), None, &self.search, window, cx);
        let rows = match self.lines.is_empty() {
            true => {
                let clear = cx.listener(|screen, _: &ClickEvent, window, cx| {
                    lists::clear(&screen.search, window, cx)
                });
                lists::nothing(&self.search, is_alone, clear, window, cx).into_any_element()
            }
            false => {
                let screen = cx.entity();
                let height = row_height(window);
                rows(
                    "past",
                    self.lines.len(),
                    self.turn,
                    move |_| px(height),
                    move |ix, window, cx| {
                        screen.update(cx, |screen, cx| screen.row(ix, is_alone, window, cx))
                    },
                )
                .into_any_element()
            }
        };
        let rows = scroll("past-jobs", &self.scroll).child(rows);
        lists::shell(cx)
            .child(head)
            .child(div().flex_1().min_h_0().child(rows))
    }

    /// `is_alone`: there are no cards, and the first row has the one thing to do here.
    fn row(
        &self,
        ix: usize,
        is_alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = row_height(window);
        let job = match self.lines.get(ix) {
            Some(Line::Job(at)) => self.jobs.get(*at),
            _ => None,
        };
        let Some(job) = job else {
            return lists::gap(height, cx).into_any_element();
        };
        let mut lines = self.lines.iter();
        let is_first = is_alone && lines.position(|line| *line != Line::Gone) == Some(ix);
        let now = SystemTime::now();
        let since = now.duration_since(job.changed).unwrap_or_default();
        let about = match rank(job) {
            Some(_) => words::far(job, now, cx),
            None => {
                let when = ago((since.as_secs() / 60) as u32, cx);
                format!("{when}, {}", words::ended(job, cx)).into()
            }
        };
        let open = SharedString::from(format!("open-{}", job.id));
        let touch = Touch::on(open.clone(), window, cx);
        let deed = deed_in_list(job, now);
        let does = |deed: Deed| {
            let id = job.id.clone();
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.does(&id, deed, window, cx)
            })
        };
        let named = pressable(open, format!("{}, {about}", job.pack.name), &touch, cx)
            .on_click(does(Deed::Result))
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(11.))
            .h_full()
            .min_w_0()
            .child(lists::mark(&job.pack, cx))
            .child(lists::named(job.pack.name.clone(), about, cx))
            .children(touch.ring_inside(6., cx));
        let id = SharedString::from(format!("do-{}", job.id));
        let button = button(id, deed.word(job).say(cx))
            .small()
            .on_click(does(deed));
        let delete = {
            let (id, name) = (job.id.clone(), &job.pack.name);
            let name = format!("{}: {name}", words::DELETE_JOB.say(cx));
            let delete = SharedString::from(format!("delete-{id}"));
            icon_button(delete, Icon::Trash, name)
                .danger()
                .on_click(cx.listener(move |screen, _, window, cx| screen.ask(&id, window, cx)))
        };
        lists::row(&job.id, height, 12., cx)
            .gap(px(14.))
            .child(named)
            .children(fact(job, cx).map(|(words, color)| {
                text(words)
                    .style(Type::of(13., 400, 22.))
                    .tabular()
                    .color(color)
            }))
            .child(match is_first {
                true => button.primary(),
                false => button,
            })
            .child(
                div()
                    .flex_none()
                    .w(px(32.))
                    .when(is_at_rest(job), |end| end.child(delete)),
            )
            .into_any_element()
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let to_packs = lists::to_packs(cx)
            .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Home, window, cx)));
        single("empty-jobs", &self.scroll)
            .most(560.)
            .child(
                blank("no-jobs", Icon::Jobs, words::NO_JOBS.say(cx))
                    .says(words::NO_JOBS_IS.say(cx))
                    .action(to_packs),
            )
            .into_any_element()
    }
}

/// How much there is on a card for the room it has.
#[derive(Clone, Copy)]
struct Shape {
    /// How it stands is under the name and not beside it, so far from it.
    under: Option<f32>,
    has_picture: bool,
    is_tight: bool,
    /// Over and under what is on it.
    above: f32,
    /// The same for the bar.
    bar: f32,
}

impl Shape {
    fn of(is_wide: bool, cards: usize, window: &Window) -> Self {
        let is_tight = Room::of(window).is_compact();
        let is_full = cards >= CARDS && !is_wide;
        Self {
            under: match () {
                () if is_full => Some(1.),
                () if is_wide || is_tight => Some(2.),
                () => None,
            },
            has_picture: !(is_full && is_tight),
            is_tight,
            above: match () {
                () if is_wide => 12.,
                () if is_tight => 8.,
                () => 10.,
            },
            bar: if is_wide { 7. } else { 2. },
        }
    }
}

/// What a card is of, how it stands with that, and a bar for how far it is.
fn standing(
    name: SharedString,
    now: SharedString,
    color: Hsla,
    bar: Option<Div>,
    shape: Shape,
) -> Div {
    let name = text(name).style(Type::of(15., 610, 22.)).ellipsis();
    let now = text(now)
        .style(Type::of(13., 400, 18.))
        .tabular()
        .color(color);
    let whole = div().flex().flex_col().flex_1().min_w_0();
    match shape.under {
        Some(gap) => whole
            .gap(px(gap))
            .child(name)
            .child(now.wrap())
            .children(bar.map(|bar| bar.mt(px(shape.bar - gap)))),
        None => whole
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(name))
                    .child(div().max_w(gpui::relative(0.7)).child(now.wrap())),
            )
            .children(bar),
    }
}

/// What else there is to know of one that is through.
fn fact(job: &Job, cx: &App) -> Option<(SharedString, Hsla)> {
    let p = cx.colors();
    match job.status {
        Status::Done if job.left > 0 => {
            let stayed = words::stayed(job.left, &job.languages.0, cx);
            Some((stayed, p.warn))
        }
        Status::Done if job.shared => Some((words::UPLOADED.say(cx), p.ok)),
        Status::Done if job.way == Some(MapWay::Pack) => {
            Some((words::RESOURCE_PACK.say(cx), p.fg_2))
        }
        _ => None,
    }
}

fn row_height(window: &Window) -> f32 {
    lists::height(48., 46., window)
}

impl Render for Jobs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = Breadth::Whole.of(window).is_some();
        if is_wide != self.is_wide {
            self.is_wide = is_wide;
            self.lay_out(cx);
        }
        let cards = self.cards(window, cx);
        let more = self.on_cards().1.iter();
        let count = self.order.len() + more.filter(|id| self.at(id).is_some()).count();
        if cards.is_none() && count == 0 {
            return match self.desk.read(cx).knows_past() {
                true => self.empty(cx),
                false => lists::waiting().into_any_element(),
            };
        }
        let is_alone = cards.is_none();
        let list = (count > 0).then(|| self.list(count, is_alone, window, cx));
        match (cards, list) {
            (Some(cards), Some(list)) if is_wide => {
                let side = |share: f32| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .flex_grow(share)
                        .flex_basis(px(0.))
                        .h_full()
                        .min_w_0()
                };
                lists::page(1630., Breadth::Whole, window)
                    .flex_row()
                    .gap(px(32.))
                    .child(side(1.).child(cards))
                    .child(side(2.).child(list))
            }
            (cards, list) => lists::page(1630., Breadth::Table, window)
                .children(cards)
                .children(list),
        }
        .into_any_element()
    }
}
