//! At work: how long it will still take and what it comes to, the lines as they come, and what can be done meanwhile.

mod map;
mod stream;

use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Hsla, IntoElement, ParentElement, SharedString,
    Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{
    Place, Seen, Shell, Tab, Word,
    words::{self as common, language, subject},
};
use moru_ui::{
    Asking, Breadth, Button, Colors, Icon, Kind as Look, Room, Type, art, asking, button, dialog,
    drawer, icon, is_short, picture, plate, progress, scrim_bottom, scroll, text,
};

pub(crate) use self::stream::Stream;
use crate::{
    Beside, Workbench, bar,
    data::{
        Act, Game, LastStep, MapWay, OtherAi, Part, PayerKind, Progress, Remedy, SaveTo, SignIn,
        Status, Stopping, Trouble, Wait, Work,
    },
    figures,
    parts::{self, small_link},
    words,
};

/// How long the last step may take without a word about how long that is already.
const WITHOUT_A_WORD: Duration = Duration::from_secs(30);

/// How it stands with it, as far as the page is another one then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Running,
    /// Its turn comes once another one is through.
    Turn,
    Waits(Wait),
    Paused,
    Stopped,
    Needs(Trouble),
    /// All of it is translated, and goes where it is used.
    Ending,
    /// Only the game that runs is in the way.
    Game,
}

impl Standing {
    fn of(work: &Work) -> Self {
        match (work.status, &work.need, &work.waiting) {
            (Status::Queued, ..) => Self::Turn,
            (Status::Running, ..) => Self::Running,
            (Status::Waiting, _, Some(waiting)) => Self::Waits(waiting.why),
            (Status::Waiting, _, None) => Self::Game,
            (Status::Needs, Some(need), _) => Self::Needs(need.what),
            (Status::Paused | Status::Needs, ..) => Self::Paused,
            (Status::Stopped, ..) => Self::Stopped,
            (Status::Finishing | Status::Done, ..) => Self::Ending,
        }
    }

    /// Somebody has to say yes to what the rest comes to.
    fn is_price(self) -> bool {
        matches!(self, Self::Needs(Trouble::Approval | Trouble::Budget))
    }

    /// The colour of its bar and of the part it is at.
    fn color(self, cx: &App) -> Hsla {
        let p = cx.colors();
        match self {
            Self::Running | Self::Ending => p.sage,
            Self::Needs(_) => p.warn,
            Self::Turn | Self::Waits(_) | Self::Paused | Self::Stopped | Self::Game => p.cream,
        }
    }
}

/// How far it is. A new one has nothing to show at first, and one that goes on stands where it was.
fn shown(work: &Work) -> Option<f32> {
    let far = work.progress.filter(|far| *far >= 0.01)?;
    let is_through =
        !work.parts.is_empty() && work.parts.iter().all(|part| part.state == Progress::Done);
    Some(far.min(if is_through { 1. } else { 0.99 }))
}

/// Something a button at the bottom does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// It goes on with an AI whose plan covers it.
    Switch,
    Browse,
    Play,
    /// Its files are being written, and no game may start on half of them.
    PlayLater,
    Home,
    /// The one thing that lets it go on.
    GoOn,
    CancelSignIn,
    /// The world stays as it is, and a copy of it is translated now.
    SaveCopy,
}

/// The buttons at the bottom, from the left. `turned`: what has come by itself stands at the other end, where nobody was
/// about to press something else.
#[derive(Debug, PartialEq, Eq)]
struct Foot {
    does: Vec<Does>,
    turned: bool,
}

/// `came`: how it stood when somebody came to the page, or did something on it last.
fn foot(work: &Work, came: Standing) -> Foot {
    let now = Standing::of(work);
    let has_changed = came != now;
    // Whoever saw how long it waits had no such button, and what is there now stays where it was.
    let browse = (came != Standing::Waits(Wait::Limit)).then_some(Does::Browse);
    let switch = || plan(work).map(|_| Does::Switch);
    let play = |button: Does| match work.game {
        Some(_) => browse.into_iter().chain([button]).collect(),
        None => vec![Does::Home],
    };
    let is_locked = work.goes_in && work.by_mod.is_none();
    let does: Vec<_> = match now {
        _ if waits_for_sign_in(work) => vec![Does::Home, Does::CancelSignIn],
        Standing::Needs(Trouble::Approval | Trouble::Budget | Trouble::Credit) => {
            switch().into_iter().chain([Does::GoOn]).collect()
        }
        Standing::Needs(Trouble::Nothing) => vec![Does::Home],
        Standing::Needs(_) | Standing::Paused | Standing::Stopped => vec![Does::Home, Does::GoOn],
        Standing::Waits(Wait::Network | Wait::Silent) => vec![Does::GoOn],
        Standing::Waits(Wait::Limit) => {
            let play = work.game.map(|_| Does::Play);
            switch().into_iter().chain(play).collect()
        }
        Standing::Game if work.pack.map => vec![Does::SaveCopy],
        Standing::Game => vec![Does::Play],
        Standing::Ending if is_locked && !has_changed => vec![Does::Home],
        Standing::Ending if is_locked => play(Does::PlayLater),
        // What it has so far is in the game with every kind of text, also while somebody plays.
        Standing::Running | Standing::Ending if work.by_mod.is_some() => vec![Does::Play],
        Standing::Running | Standing::Ending | Standing::Turn | Standing::Waits(Wait::Retry) => {
            play(Does::Play)
        }
    };
    Foot {
        does,
        turned: now.is_price() && has_changed,
    }
}

/// An AI that goes on with it for nothing more.
fn plan(work: &Work) -> Option<&OtherAi> {
    let mut others = work.others.iter();
    others.find(|other| other.cost.payer.kind == PayerKind::Plan)
}

/// What differs with the window.
#[derive(Clone, Copy)]
struct Sizes {
    is_narrow: bool,
    is_short: bool,
}

impl Sizes {
    fn of(window: &Window) -> Self {
        Self {
            is_narrow: Room::of(window).is_compact(),
            is_short: is_short(window),
        }
    }

    fn pick(self, short: f32, normal: f32) -> f32 {
        if self.is_short { short } else { normal }
    }
}

pub fn view(
    screen: &mut Workbench,
    work: &Work,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let standing = Standing::of(work);
    let came = *screen.came.get_or_insert(standing);
    screen.was_at_work = true;
    let sizes = Sizes::of(window);
    let width = match Breadth::Progress.of(window) {
        Some((_, width)) => width,
        None => {
            let sides = if sizes.is_narrow { 76. } else { 80. };
            (f32::from(window.viewport_size().width) - sides).min(960.)
        }
    };
    if tells_time(work, standing) {
        parts::each_second(window, cx);
    }
    let far = shown(work).filter(|_| standing != Standing::Game);
    let code = match work.sign_in {
        Some(SignIn::Code) => screen.ais.update(cx, |ais, cx| ais.only_code(cx)),
        _ => None,
    };
    let high = px(sizes.pick(235., 302.));
    let middle = match code {
        // In the place of what one only looks at, so that nothing else moves.
        Some(code) => code.min_h(high),
        None => div()
            .flex()
            .gap(px(if sizes.is_narrow { 20. } else { 36. }))
            .child(column(1.).child(steps(work, standing, sizes, cx).flex_1().min_h(high)))
            .child(
                column(if sizes.is_narrow { 1.82 } else { 1.72 })
                    .child(beside(screen, work, standing, window, cx)),
            ),
    };
    scroll("work", &screen.scroll)
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .min_h_full()
                .w(px(width))
                .mx_auto()
                .pt(px(sizes.pick(15., 28.)))
                .pb(px(sizes.pick(22., 36.)))
                .child(head(screen, work, standing, far.is_some(), window, cx))
                .children(far.map(|far| bar_of(far, standing, sizes, cx)))
                .child(about(work, standing, sizes, window, cx))
                .child(middle.my(px(sizes.pick(14., 28.))))
                .child(bottom(work, came, sizes, cx)),
        )
        .into_any_element()
}

fn column(share: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .flex_grow(share)
        .flex_basis(px(0.))
        .min_w_0()
}

/// Whether something on the page is another word a second later.
fn tells_time(work: &Work, standing: Standing) -> bool {
    match standing {
        Standing::Waits(Wait::Limit | Wait::Silent | Wait::Retry) => true,
        Standing::Running => work.live.is_empty(),
        Standing::Ending => work.last.is_some() && work.by_mod.is_none(),
        _ => false,
    }
}

// --- What it says at the top ---

/// Whole minutes until then, and never none.
fn minutes_until(then: SystemTime) -> u32 {
    let left = then.duration_since(SystemTime::now()).unwrap_or_default();
    left.as_secs().div_ceil(60).max(1) as u32
}

/// Its title, in which `{time}` stands where the time goes that comes with it.
fn title(work: &Work, standing: Standing, cx: &App) -> (SharedString, Option<SharedString>) {
    let time = |minutes| Some(figures::whole_time(minutes, language(cx)).into());
    let word = match standing {
        Standing::Running => match work.minutes_left {
            Some(left) => {
                return (words::TIME_LEFT.say(cx), time(left.1.ceil().max(1.) as u32));
            }
            None if work.payer == PayerKind::Free => words::AT_WORK_HERE,
            None => words::AT_WORK,
        },
        Standing::Turn => words::AT_QUEUE,
        Standing::Waits(Wait::Limit) => {
            let waiting = work.waiting.as_ref();
            let word = match waiting.is_some_and(|waiting| waiting.sure) {
                true => words::RESUMES_IN,
                false => words::CHECKS_IN,
            };
            let left = waiting.map(|waiting| minutes_until(waiting.until));
            return (word.say(cx), left.and_then(time));
        }
        Standing::Waits(Wait::Network) => words::WAITS_NETWORK,
        Standing::Waits(Wait::Silent) => words::WAITS_SILENT,
        Standing::Waits(Wait::Retry) => words::WAITS_RETRY,
        Standing::Paused => words::PAUSED,
        Standing::Stopped => words::STOPPED,
        Standing::Needs(_) if waits_for_sign_in(work) => words::IN_BROWSER,
        Standing::Needs(Trouble::SignIn) if is_key(work) => words::KEY_REFUSED,
        Standing::Needs(trouble) => words::trouble(trouble).0,
        Standing::Ending => match &work.by_mod {
            Some((Seen::AtOnce, _)) => words::SHOWS_FIXES,
            Some(_) => words::SAVES_FIXES,
            None if map::goes_into_world(work) => words::GOES_INTO_WORLD,
            None if work.goes_in && !work.pack.map => words::GOES_IN,
            None => words::SAVES_FILES,
        },
        Standing::Game if is_world_open(work) => words::WORLD_IS_OPEN,
        Standing::Game => words::WAITS_FOR_GAME,
    };
    (said_of(word, work, cx), None)
}

fn is_world_open(work: &Work) -> bool {
    work.map.is_some_and(|map| map.is_open)
}

/// Somebody is signing in to its AI, in the browser or with a code.
fn waits_for_sign_in(work: &Work) -> bool {
    matches!(work.sign_in, Some(SignIn::Browser | SignIn::Code))
}

/// A key was refused: with those nobody signs in.
fn is_key(work: &Work) -> bool {
    let need = work.need.as_ref();
    need.is_some_and(|need| need.what == Trouble::SignIn && need.remedy != Remedy::SignIn)
}

/// A word with whatever it has a place for: whose account it is on, and what it was not to cost more than.
fn said_of(word: Word, work: &Work, cx: &App) -> SharedString {
    let cost = work.cap.map(|cap| figures::at_most(cap, language(cx)));
    let lines = work
        .rest
        .as_ref()
        .map(|rest| figures::count(rest.lines))
        .unwrap_or_default();
    words::fill(
        word,
        &[
            ("name", &work.ai),
            ("subject", subject(&work.ai)),
            ("cost", &cost.unwrap_or_default()),
            ("lines", &lines),
        ],
        cx,
    )
}

/// What stands under the title: something that has gone on for a while, set apart, and the rest.
type Note = (Option<SharedString>, SharedString);

fn note(work: &Work, standing: Standing, cx: &App) -> Option<Note> {
    let word = match standing {
        Standing::Running => {
            return match (&work.by_mod, work.ready) {
                (Some((seen, _)), Some(kind)) => {
                    let word = match seen {
                        Seen::AtOnce => words::SEEN_IN_GAME,
                        _ => words::KIND_IS_DONE,
                    };
                    let kind = words::kind(kind).say(cx);
                    Some((None, words::fill(word, &[("kind", &kind)], cx)))
                }
                _ if work.live.is_empty() => since(work.since?, cx).map(|words| (None, words)),
                _ => None,
            };
        }
        Standing::Turn => return None,
        Standing::Waits(Wait::Limit) => words::LIMIT_SAYS,
        Standing::Waits(Wait::Network) => words::NETWORK_SAYS,
        Standing::Waits(Wait::Silent) => {
            let left = minutes_until(work.waiting.as_ref()?.until);
            let time = figures::whole_time(left, language(cx));
            return Some((None, words::fill(words::CHECKS_IN, &[("time", &time)], cx)));
        }
        Standing::Waits(Wait::Retry) => {
            let left = work.waiting.as_ref()?.until;
            let left = left.duration_since(SystemTime::now()).unwrap_or_default();
            let left = left.as_secs_f32().ceil().max(1.) as usize;
            let (word, left) = match left {
                ..=90 => (words::RETRY_SAYS, left),
                _ => (words::RETRY_SAYS_MINUTES, left.div_ceil(60)),
            };
            return Some((None, words::counted(word, "n", left, cx)));
        }
        Standing::Paused if work.paused_by_limit => words::PAUSED_AT_LIMIT,
        Standing::Paused | Standing::Stopped => words::PAUSED_SAYS,
        Standing::Needs(Trouble::SignIn) if is_key(work) => words::KEY_REFUSED_SAYS,
        Standing::Needs(Trouble::Disk) if work.disk.is_some() => {
            let (disk, free) = work.disk.as_ref()?;
            let disk = disk.clone().unwrap_or_else(|| words::THIS_DISK.say(cx));
            let free = figures::bytes(*free, language(cx));
            let values = [("disk", &*disk), ("free", &*free)];
            return Some((None, words::fill(words::DISK_LEFT, &values, cx)));
        }
        Standing::Needs(trouble) => words::trouble(trouble).1,
        Standing::Ending => match &work.by_mod {
            Some((Seen::AtOnce, _)) => words::NO_RESTART,
            Some((Seen::Unknown, _)) => words::GAME_STARTS,
            Some((seen, to)) => return Some((None, seen.say(&to.say(cx), cx))),
            None if !work.goes_in => words::ONLY_FILES,
            None => return Some(writes(work, cx)),
        },
        Standing::Game if is_world_open(work) => words::WORLD_IS_OPEN_SAYS,
        Standing::Game if map::goes_into_world(work) => words::GAME_IS_ON_SAYS,
        Standing::Game => words::GAME_SAYS,
    };
    let words = said_of(word, work, cx);
    (!words.is_empty()).then_some((None, words))
}

/// 「시작한 지 10초」
fn since(began: SystemTime, cx: &App) -> Option<SharedString> {
    let seconds = began.elapsed().ok()?.as_secs() as usize;
    Some(match seconds {
        ..60 => words::counted(words::STARTED, "n", seconds, cx),
        _ => words::counted(words::STARTED_MINUTES, "n", seconds / 60, cx),
    })
}

/// What is written at its end, and since when once that takes longer.
fn writes(work: &Work, cx: &App) -> Note {
    let step = work.last.as_ref();
    let word = match step.map(|now| now.step) {
        Some(LastStep::Share) => words::SHARES,
        _ if map::goes_into_world(work) => words::WRITES_WORLD,
        _ if work.pack.map => words::WRITES_COPY,
        Some(LastStep::Place) => words::WRITES_PACK,
        Some(LastStep::Files) | None => words::MAKES_PACK,
    };
    let took = step.and_then(|now| now.since.elapsed().ok());
    let took = took.filter(|took| *took >= WITHOUT_A_WORD).map(|took| {
        let time = figures::took(took, language(cx));
        words::fill(words::SO_FAR, &[("time", &time)], cx)
    });
    (took, word.say(cx))
}

fn head(
    screen: &Workbench,
    work: &Work,
    standing: Standing,
    has_bar: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    let sizes = Sizes::of(window);
    let (words, time) = title(work, standing, cx);
    let p = cx.colors();
    let (size, line) = if sizes.is_short {
        (15., 21.)
    } else {
        (16., 24.)
    };
    let note = match (sizes.is_short, &work.sign_in) {
        // The cause below already says how to go on; keep its button in view.
        (true, Some(SignIn::Failed { .. })) => None,
        _ => note(work, standing, cx),
    };
    let note = note.map(|(time, rest)| {
        let style = Type {
            tabular: true,
            ..Type::of(size, 400, line)
        };
        let words = match time {
            Some(time) => {
                text("")
                    .span(time, Some(600), Some(p.fg))
                    .span(format!(" {rest}"), None, None)
            }
            None => text(rest),
        };
        div()
            .mt(px(sizes.pick(3., 6.)))
            .child(words.style(style).wrap().color(p.fg_2))
    });
    // The raw text of what keeps it is with the files, for whoever wants it.
    let failed = match &work.sign_in {
        Some(SignIn::Failed { cause, detail }) => {
            let words = words::sign_in_failure(cause, cx);
            Some(
                parts::went_wrong_with("sign-in", words, detail, screen, cx)
                    .when(sizes.is_short, |notice| notice.tight())
                    .into_any_element(),
            )
        }
        _ => work
            .problem
            .as_ref()
            .map(|problem| parts::went_wrong("work", problem, screen, cx)),
    };
    let line = bar::line(&work.pack, window, cx);
    let row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(titled(words, time, sizes, cx)),
        )
        .children(controls(work, standing, cx));
    div()
        .flex()
        .flex_col()
        .when(!has_bar, |head| head.mb(px(sizes.pick(6., 12.))))
        // It stands a little closer here than over a question.
        .child(
            div()
                .when(!sizes.is_short, |line| line.mb(px(-3.)))
                .child(line),
        )
        .child(row)
        .children(note)
        .children(failed.map(|failed| div().mt(px(12.)).child(failed)))
}

/// The time in it is larger than the words around it, and stands on the same line.
fn titled(words: SharedString, time: Option<SharedString>, sizes: Sizes, cx: &App) -> AnyElement {
    let line = sizes.pick(38., 50.);
    let style = |size: f32, tracking: f32| Type {
        tracking,
        tabular: true,
        ..Type::of(size, 720, line)
    };
    let color = cx.colors().fg;
    let (Some(time), Some((before, after))) = (time, words.split_once("{time}")) else {
        let words = text(words).style(style(sizes.pick(30., 38.), -0.04));
        return words.balanced().color(color).into_any_element();
    };
    let (small, large) = match (sizes.is_short, sizes.is_narrow) {
        (true, _) => (29., 34.),
        (_, true) => (32., 38.),
        _ => (38., 46.),
    };
    // Letters of two sizes in lines of one height stand apart by this share of what they differ.
    let lower = (large - small) * 0.3555;
    let piece = |words: &str| {
        let words = text(words.to_owned()).style(style(small, -0.04));
        div().flex_none().mt(px(lower)).child(words.color(color))
    };
    div()
        .flex()
        .children((!before.is_empty()).then(|| piece(before)))
        .child(
            div()
                .flex_none()
                .child(text(time).style(style(large, -0.045)).color(color)),
        )
        .children((!after.is_empty()).then(|| piece(after)))
        .into_any_element()
}

/// What can be done with it at any time, at the end of the title's line.
fn controls(work: &Work, standing: Standing, cx: &mut Context<Workbench>) -> Option<Div> {
    if matches!(
        standing,
        Standing::Ending | Standing::Game | Standing::Stopped
    ) {
        return None;
    }
    let (pause, stop) = match work.stopping {
        Some(Stopping::Pause) => (words::PAUSING, words::STOP),
        Some(Stopping::Cancel) => (words::PAUSE, words::STOPPING),
        None => (words::PAUSE, words::STOP),
    };
    let is_stopping = work.stopping.is_some();
    let pause = (standing == Standing::Running).then(|| {
        button("pause", pause.say(cx))
            .icon(Icon::Pause)
            .busy(work.stopping == Some(Stopping::Pause))
            .disabled(is_stopping)
            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Pause, cx)))
    });
    let (was_paid, runs) = (work.spent > 0., standing == Standing::Running);
    let stop = button("stop", stop.say(cx))
        .ghost()
        .busy(work.stopping == Some(Stopping::Cancel))
        .disabled(is_stopping)
        .on_click(cx.listener(move |screen, _, window, cx| {
            screen.ask_to_stop(was_paid, runs, window, cx);
        }));
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .children(pause)
            .child(stop),
    )
}

fn bar_of(far: f32, standing: Standing, sizes: Sizes, cx: &App) -> Div {
    let percent = ((far * 100.) as usize).max(1);
    let words = words::counted(words::SO_FAR_DONE, "n", percent, cx);
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .mt(px(sizes.pick(6., 13.)))
        .child(
            progress(far, standing.color(cx), cx)
                .h(px(10.))
                .flex_1()
                .min_w_0(),
        )
        .child(
            div().flex_none().child(
                text(words)
                    .style(Type::of(16., 670, 22.))
                    .tabular()
                    .color(cx.colors().fg),
            ),
        )
}

/// Who translates, and what it cost so far.
fn about(
    work: &Work,
    standing: Standing,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    let runs = standing == Standing::Running;
    let is_new = runs && work.live.is_empty() && work.spent <= 0.;
    let paid: Option<SharedString> = match work.payer {
        _ if is_new || standing == Standing::Turn || standing.is_price() => None,
        PayerKind::Free => Some(words::FREE.say(cx)),
        PayerKind::Plan => Some(words::NOTHING_EXTRA.say(cx)),
        _ => (work.spent > 0.).then(|| figures::paid(work.spent, language(cx)).into()),
    };
    let pace = work.slow.then(|| match runs {
        true => words::NO_RUSH.say(cx),
        false => words::NO_RUSH_LATER.say(cx),
    });
    let p = cx.colors();
    let (quiet, plain) = (p.fg_muted, p.fg_2);
    let said = |words: SharedString, weight, color| {
        let words = text(words).style(Type::of(14., weight, 22.)).tabular();
        words.color(color)
    };
    let more = small_link(
        "inspect",
        common::DETAILS.say(cx),
        (Icon::ChevronRight, 13.),
        Type::of(13., 550, 22.),
        cx.listener(|screen, _: &ClickEvent, _, cx| screen.look_beside(Some(Beside::Inspect), cx)),
        window,
        cx,
    )
    .gap(px(3.))
    .py_0();
    let side = || div().flex().items_center().gap(px(10.));
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .mt(px(sizes.pick(2., 6.)))
        .child(
            side()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .child(said(work.model.clone(), 400, quiet).ellipsis()),
                )
                .children(pace.map(|pace| div().flex_none().child(said(pace, 580, plain))))
                .child(more),
        )
        .children(paid.map(|paid| {
            side()
                .flex_none()
                .child(said(words::SPENT.say(cx), 400, quiet))
                .child(said(paid, 580, plain))
        }))
}

// --- The parts of it ---

/// Its parts as the page names them, each with how it stands.
fn named_steps(work: &Work, standing: Standing) -> Vec<(Word, Progress)> {
    let reads_pictures = work.parts.iter().any(|part| part.part == Part::Pictures);
    // It is shared once it is through, which nobody waits for here.
    let known = work.parts.iter().filter(|part| part.part != Part::Share);
    let mut steps: Vec<_> = known
        .map(|part| {
            let word = match part.part {
                Part::Brief if work.pack.map => words::PART_MAP,
                Part::Place => match &work.by_mod {
                    Some((Seen::AtOnce, _)) if reads_pictures => words::PART_SHOWN,
                    Some((Seen::AtOnce, _)) => words::PART_SHOWN_WITHOUT_PICTURES,
                    Some(_) if reads_pictures => words::PART_SAVED,
                    Some(_) => words::PART_SAVED_WITHOUT_PICTURES,
                    None if work.pack.map => match work.way {
                        Some(MapWay::Pack) => words::PART_PACK,
                        _ if map::goes_into_world(work) => words::INTO_WORLD,
                        _ => words::PART_COPY,
                    },
                    None => words::part(Part::Place),
                },
                part => words::part(part),
            };
            (word, part.state)
        })
        .collect();
    let is_put = work.parts.iter().any(|part| part.part == Part::Place);
    if !is_put && !work.pack.map {
        let state = match standing {
            Standing::Ending => Progress::Doing,
            _ => Progress::Todo,
        };
        steps.push((words::PART_FILES, state));
    }
    steps
}

/// How wide the marks of the parts are.
const MARK: f32 = 21.;
/// The line between two of them begins and ends this far from their middles.
const APART: f32 = 13.;

fn steps(work: &Work, standing: Standing, sizes: Sizes, cx: &App) -> Div {
    let steps = named_steps(work, standing);
    let last = steps.len().saturating_sub(1);
    let p = cx.colors();
    let row = |(ix, (word, state)): (usize, (Word, Progress))| {
        let style = match state {
            Progress::Doing => Type::of(17., 680, 24.),
            _ => Type::of(15., 500, 22.),
        };
        let color = match state {
            Progress::Done => p.fg_2,
            Progress::Doing => p.fg,
            Progress::Todo => p.fg_muted,
        };
        let part = |is_drawn: bool| {
            div()
                .flex_1()
                .w(px(1.))
                .ml(px((MARK - 1.) / 2.))
                .when(is_drawn, |part| part.bg(p.line_strong))
        };
        let line = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .flex()
            .flex_col()
            .child(part(ix > 0))
            .child(div().flex_none().h(px(APART * 2.)))
            .child(part(ix < last));
        div()
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(14.))
            .min_h(px(sizes.pick(30., 32.)))
            .child(line)
            .child(mark(state, standing, cx))
            .child(
                div()
                    .min_w_0()
                    .child(text(word.say(cx)).style(style).wrap().color(color)),
            )
    };
    div()
        .flex()
        .flex_col()
        .py(px(sizes.pick(0., 6.)))
        .children(steps.into_iter().enumerate().map(row).collect::<Vec<_>>())
}

fn mark(state: Progress, standing: Standing, cx: &App) -> Div {
    let p = cx.colors();
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(MARK))
        .rounded_full();
    match state {
        Progress::Done => mark.child(icon(Icon::Check, 16., p.ok)),
        Progress::Todo => mark.child(
            div()
                .size(px(8.))
                .rounded_full()
                .border(px(1.5))
                .border_color(p.fg_muted),
        ),
        Progress::Doing => {
            let (sign, color) = match standing {
                Standing::Running | Standing::Ending => (Icon::ArrowRight, p.on_sage),
                Standing::Paused | Standing::Stopped => (Icon::Pause, p.on_cream),
                Standing::Turn | Standing::Waits(_) | Standing::Game => (Icon::Clock, p.on_cream),
                Standing::Needs(_) => (Icon::Alert, p.bg_deep),
            };
            mark.bg(standing.color(cx)).child(icon(sign, 14., color))
        }
    }
}

// --- Beside them ---

fn beside(
    screen: &mut Workbench,
    work: &Work,
    standing: Standing,
    window: &Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    if standing.is_price() {
        return money(work, cx).into_any_element();
    }
    if let (Standing::Game, Some(map)) = (standing, &work.map) {
        return map::translated(work, map, is_short(window), cx).into_any_element();
    }
    if work.live.is_empty() {
        return scenery(work, standing, cx).into_any_element();
    }
    let is_running = standing == Standing::Running;
    let stream = screen.stream.get_or_insert_with(|| {
        let (desk, pack) = (screen.desk.clone(), screen.pack.clone());
        Stream::open(desk, pack, cx)
    });
    stream.update(cx, |stream, _| stream.follow(work, is_running));
    let height = match Breadth::Question.of(window) {
        Some((_, question)) => question * 0.13,
        None if is_short(window) => 43.,
        None => 68.,
    };
    let title = match is_running {
        true => words::JUST_NOW,
        false => words::UNTIL_NOW,
    };
    let card = plate(cx)
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .border_color(cx.colors().line)
        .child(stream::head(title.say(cx), work.art.clone(), height, cx))
        .child(stream.clone());
    card.into_any_element()
}

/// The pack itself, as long as no line of it can be shown.
fn scenery(work: &Work, standing: Standing, cx: &App) -> Div {
    let word = match standing {
        Standing::Turn => words::QUEUE_SAYS,
        Standing::Running if work.pack.map && matches!(work.at, None | Some(Part::Brief)) => {
            words::BEGINS_MAP
        }
        Standing::Running => words::begins(work.at),
        _ if shown(work).is_none() => words::NO_LINE_YET,
        // How far it came stands above, and the lines are read once it goes on.
        _ => Word("", ""),
    };
    let words = word.say(cx);
    let Some(path) = &work.art else {
        let p = cx.colors();
        let mark = match &work.pack.icon {
            Some(path) if work.pack.map => picture(path.clone())
                .pixelated()
                .round(6.)
                .size(px(64.))
                .flex_none()
                .into_any_element(),
            _ => parts::emblem(&work.pack, 64., cx),
        };
        let words = if words.is_empty() {
            work.pack.name.clone()
        } else {
            words
        };
        let card = plate(cx)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(18.))
            .p(px(20.))
            .border_color(p.line)
            .child(mark)
            .child(
                div().flex_1().min_w_0().child(
                    text(words)
                        .style(Type::of(17., 620, 24.))
                        .balanced()
                        .color(p.fg),
                ),
            );
        // Keep the steps and footer still when the first translated line arrives.
        return div()
            .flex()
            .flex_col()
            .flex_1()
            .justify_center()
            .child(card);
    };
    let picture = picture(path.clone()).round(10.).absolute().size_full();
    div()
        .relative()
        .flex()
        .flex_1()
        .items_end()
        .rounded(px(10.))
        .bg(cx.colors().bg_deep)
        .child(picture)
        .child(scrim_bottom().round(10.))
        .children((!words.is_empty()).then(|| {
            let words = text(words).style(Type::of(18., 620, 26.)).balanced();
            div().relative().p(px(24.)).child(words.color(art::fg()))
        }))
}

/// What it cost, what the rest will come to, and the most that can be.
fn money(work: &Work, cx: &App) -> Div {
    let p = cx.colors();
    let language = language(cx);
    let more = work.rest.as_ref().and_then(|rest| rest.cost.usd);
    let more = match (more, &work.problem) {
        (Some(usd), _) => figures::about(usd, language).into(),
        (None, None) => words::COUNTS_PRICE.say(cx),
        (None, Some(_)) => words::PRICE_UNKNOWN.say(cx),
    };
    let row = |ix: usize, word: Word, value: SharedString, color: Hsla| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(66.))
            .when(ix > 0, |row| row.border_t_1().border_color(p.line))
            .child(text(word.say(cx)).style(Type::BODY).wrap().color(p.fg_2))
            .child(
                div().flex_none().child(
                    text(value)
                        .style(Type::of(17., 620, 24.))
                        .tabular()
                        .color(color),
                ),
            )
    };
    let paid = figures::paid(work.spent, language).into();
    let most = work.extra.map(|extra| figures::at_most(extra, language));
    div().flex().flex_col().flex_1().justify_center().child(
        plate(cx)
            .border_color(p.line)
            .px(px(22.))
            .py(px(4.))
            .child(row(0, words::SPENT, paid, p.fg))
            .child(row(1, words::TO_FINISH, more, p.fg))
            .children(most.map(|most| row(2, words::MORE_AT_MOST, most.into(), p.cream_strong))),
    )
}

// --- At the bottom ---

/// What there is to know about going on and going away.
fn says(work: &Work, standing: Standing, came: Standing, cx: &App) -> Vec<SharedString> {
    let both = |first: Word| vec![first.say(cx), words::CLOSING_STOPS.say(cx)];
    let goes_in = work.goes_in && work.game.is_some();
    match standing {
        _ if standing.is_price() => vec![match goes_in && work.by_mod.is_none() {
            true => words::FINISH_TO_ADD.say(cx),
            false => words::LINES_ARE_SAVED.say(cx),
        }],
        Standing::Game if map::goes_into_world(work) => vec![words::COPY_MEANWHILE.say(cx)],
        Standing::Needs(_) | Standing::Paused | Standing::Stopped | Standing::Game => Vec::new(),
        Standing::Waits(Wait::Network | Wait::Silent) => vec![words::CLOSING_STOPS.say(cx)],
        Standing::Waits(Wait::Limit) => {
            let fine = std::iter::once(words::CLOSING_IS_FINE.say(cx));
            let costs = plan(work)
                .map(|plan| words::fill(words::PLAN_COSTS_NOTHING, &[("name", &plan.name)], cx));
            fine.chain(costs).collect()
        }
        Standing::Turn | Standing::Waits(Wait::Retry) if work.game.is_some() => {
            both(words::ELSEWHERE_MEANWHILE)
        }
        Standing::Turn | Standing::Waits(Wait::Retry) => both(words::GOES_ON_ANYWHERE),
        Standing::Running | Standing::Ending => match &work.by_mod {
            Some((seen, to)) => {
                let kinds = by_kind(work, *seen, &to.say(cx), standing, cx);
                vec![kinds, words::CLOSING_STOPS.say(cx)]
            }
            None if standing == Standing::Ending && goes_in => match came == standing {
                true => Vec::new(),
                false => vec![words::PLAY_AFTER_THAT.say(cx)],
            },
            None if goes_in => both(words::GOES_ON_MEANWHILE),
            None => both(words::GOES_ON_ANYWHERE),
        },
    }
}

/// When the game has which part of it, as moru's own mod shows them.
fn by_kind(work: &Work, seen: Seen, to: &str, standing: Standing, cx: &App) -> SharedString {
    let reads_pictures = work.parts.iter().any(|part| part.part == Part::Pictures);
    if seen == Seen::AtOnce {
        return match reads_pictures {
            true => words::CHANGES_BY_KIND.say(cx),
            false => words::CHANGES_BY_KIND_WITHOUT_PICTURES.say(cx),
        };
    }
    let saved = words::SAVED_BY_KIND.say(cx);
    if standing == Standing::Ending {
        return saved;
    }
    let when = match seen {
        Seen::Unknown => saved,
        seen => seen.say(to, cx),
    };
    let last = match reads_pictures {
        true => words::SAVED_LAST.say(cx),
        false => words::FIXES_SAVED_LAST.say(cx),
    };
    format!("{when}. {last}.").into()
}

fn bottom(work: &Work, came: Standing, sizes: Sizes, cx: &mut Context<Workbench>) -> Div {
    let standing = Standing::of(work);
    let Foot { does, turned } = foot(work, came);
    let says = says(work, standing, came, cx);
    let p = cx.colors();
    let line = sizes.pick(20., 22.);
    let (first, second) = (p.fg_2, p.fg_muted);
    let has_words = !says.is_empty();
    let says = has_words.then(|| {
        let says = says.into_iter().enumerate().map(|(ix, words)| {
            let (style, color) = match ix {
                0 => (Type::of(15., 530, line), first),
                _ => (Type::of(14., 400, line), second),
            };
            div()
                .when(ix == 0, |says| says.mb(px(3.)))
                .child(text(words).style(style).wrap().color(color))
        });
        div().flex_1().min_w_0().children(says.collect::<Vec<_>>())
    });
    // One leads away and the other lets it go on: they stand at both ends.
    let is_apart = !has_words && does.len() > 1;
    let does: Vec<_> = does
        .into_iter()
        .map(|does| to_press(does, work, standing, sizes, cx))
        .collect();
    let row = |row: Div| match turned {
        true => row.flex_row_reverse(),
        false => row,
    };
    let buttons = row(div().flex().items_center().gap(px(8.))).children(does);
    row(div().flex())
        .items_center()
        .justify_between()
        .gap(px(sizes.pick(16., 30.)))
        .pt(px(sizes.pick(12., 20.)))
        .border_t_1()
        .border_color(p.line)
        .children(says)
        .child(match is_apart {
            true => buttons.flex_1().justify_between(),
            false => buttons.flex_none().when(!has_words, |all| all.ml_auto()),
        })
}

/// What lets it go on, and what that is called.
fn goes_on(work: &Work, standing: Standing, cx: &App) -> (SharedString, Option<Icon>) {
    let language = language(cx);
    let word = match standing {
        Standing::Waits(_) => return (words::CHECK_AGAIN.say(cx), Some(Icon::Refresh)),
        Standing::Needs(Trouble::Disk) => words::CHECK_AGAIN,
        Standing::Needs(Trouble::Approval | Trouble::Budget) => {
            return match (work.extra, &work.problem) {
                (Some(extra), _) => {
                    let cost = figures::at_most(extra, language);
                    let word = match standing {
                        Standing::Needs(Trouble::Budget) => words::ALLOW_MORE,
                        _ => words::GO_ON_FOR,
                    };
                    (words::fill(word, &[("cost", &cost)], cx), None)
                }
                (None, None) => (words::COUNTS_PRICE.say(cx), None),
                (None, Some(_)) => (words::PRICE_AGAIN.say(cx), None),
            };
        }
        Standing::Needs(_) => {
            let remedy = work.need.as_ref().map(|need| need.remedy);
            words::remedy(remedy.unwrap_or(Remedy::Resume))
        }
        _ => return (words::RESUME.say(cx), Some(Icon::Play)),
    };
    (word.say(cx), None)
}

fn to_press(
    does: Does,
    work: &Work,
    standing: Standing,
    sizes: Sizes,
    cx: &mut Context<Workbench>,
) -> Button {
    let press = |button: Button| button.tall(42.);
    match does {
        Does::Switch => {
            let (id, name) = match plan(work) {
                Some(plan) => (plan.id.clone(), plan.name.clone()),
                None => Default::default(),
            };
            let words = words::fill(words::GO_ON_WITH_PLAN, &[("name", &name)], cx);
            let small = sizes.is_narrow && standing.is_price();
            press(button("switch", words))
                .when(small, |button| button.lettering(14.).sides(11.))
                .on_click(cx.listener(move |screen, _, _, cx| {
                    screen.act_at_work(Act::ResumeWith(id.clone()), cx);
                }))
        }
        Does::Browse => press(button("browse", common::BROWSE.say(cx)))
            .ghost()
            .icon(Icon::Compass)
            .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Browse, window, cx))),
        Does::Home => {
            let is_all = standing == Standing::Needs(Trouble::Nothing);
            press(button("packs", words::TO_PACKS.say(cx)))
                .kind(if is_all { Look::Primary } else { Look::Ghost })
                .icon(Icon::Grid)
                .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Home, window, cx)))
        }
        Does::Play | Does::PlayLater => {
            let word = match work.game {
                Some(Game::Running) => words::TO_GAME,
                Some(Game::Starting) => words::WATCH_START,
                _ => words::PLAY_MEANWHILE,
            };
            let is_off = !matches!(work.game, Some(Game::Running | Game::Starting));
            let is_only = standing == Standing::Game;
            press(button("play", word.say(cx)))
                .kind(if is_only {
                    Look::Primary
                } else {
                    Look::Secondary
                })
                .icon(Icon::Play)
                .disabled(does == Does::PlayLater)
                .on_click(cx.listener(move |screen, _, window, cx| screen.play(is_off, window, cx)))
        }
        Does::GoOn => {
            let (words, sign) = goes_on(work, standing, cx);
            let waits = standing.is_price() && work.extra.is_none() && work.problem.is_none();
            let chooses = work.need.as_ref().map(|need| need.remedy) == Some(Remedy::ChooseAi);
            let has_others = !work.others.is_empty();
            let small = sizes.is_narrow && standing.is_price();
            let is_quiet = matches!(standing, Standing::Waits(_));
            press(button("go-on", words))
                .kind(if is_quiet {
                    Look::Secondary
                } else {
                    Look::Primary
                })
                .when(small, |button| button.lettering(14.).sides(11.))
                .when_some(sign, |button, sign| button.icon(sign))
                .disabled(waits)
                .on_click(cx.listener(move |screen, _, window, cx| match chooses {
                    true if has_others => screen.look_beside(Some(Beside::Ais), cx),
                    true => screen.connect_ai(window, cx),
                    false if is_quiet => screen.act_at_work(Act::Resume, cx),
                    false => screen.act_at_work(Act::Fix, cx),
                }))
        }
        Does::SaveCopy => {
            let (word, sign) = match map::goes_into_world(work) {
                true => (words::SAVE_COPY, Icon::Copy),
                false => (words::MAKE_IT, Icon::Download),
            };
            let act = Act::SaveMap(work.way.unwrap_or_default(), SaveTo::Folder);
            press(button("save-copy", word.say(cx)))
                .icon(sign)
                .busy(work.map.is_some_and(|map| map.saving))
                .on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx)))
        }
        Does::CancelSignIn => press(button("cancel-sign-in", words::CANCEL_SIGN_IN.say(cx)))
            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::CancelSignIn, cx))),
    }
}

impl Workbench {
    /// Does something that lets it go on. What the page turns to then is what somebody has asked for.
    fn act_at_work(&mut self, act: Act, cx: &mut Context<Self>) {
        self.came = None;
        self.act(act, cx);
    }

    /// Starts the game of this pack, or only goes to where one sees how it starts and runs.
    pub(crate) fn play(&mut self, is_off: bool, window: &mut Window, cx: &mut Context<Self>) {
        if is_off {
            self.act(Act::Play, cx);
        }
        self.go(Place::Pack(self.pack.clone(), Tab::Worlds), window, cx);
    }

    /// `runs`: a line is being translated right now, and not only what was there before is at stake.
    pub(crate) fn ask_to_stop(
        &mut self,
        was_paid: bool,
        runs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (screen, shell) = (cx.entity(), self.shell.clone());
        let question = asking(cx, move |_, cx| {
            let away = away(&shell);
            let (stops, keeps, closes) = (away.clone(), away.clone(), away);
            let screen = screen.clone();
            let stop = button("stop-it", words::STOP.say(cx)).on_click(move |_, window, cx| {
                stops(window, cx);
                screen.update(cx, |screen, cx| {
                    let map = screen.desk.read(cx).stage(&screen.pack).pack().map;
                    screen.act(Act::Stop, cx);
                    screen.go_back(map, window, cx);
                });
            });
            let keep = match runs {
                true => words::KEEP_GOING.say(cx),
                false => common::BACK.say(cx),
            };
            let keep = button("keep", keep)
                .primary()
                .on_click(move |_, window, cx| keeps(window, cx));
            let keeps = words::STOP_KEEPS.say(cx);
            let says = match was_paid {
                true => SharedString::from(format!("{keeps}\n{}", words::STOP_COSTS.say(cx))),
                false => keeps,
            };
            dialog("stop-translating", words::STOP_ASK.say(cx))
                .says(says)
                .answer(stop)
                .answer(keep)
                .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                    closes(window, cx)
                })
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    }
}

/// Takes the question away that is over the window.
pub(crate) fn away(shell: &WeakEntity<Shell>) -> impl Fn(&mut Window, &mut App) + Clone + use<> {
    let shell = shell.clone();
    move |window, cx| {
        shell
            .update(cx, |shell, cx| shell.ask(None, window, cx))
            .ok();
    }
}

/// Asked before the window is closed on a translation. `close` closes it all the same.
pub fn before_closing(
    shell: WeakEntity<Shell>,
    close: impl Fn(&mut Window, &mut App) + Clone + 'static,
    cx: &mut App,
) -> gpui::Entity<Asking> {
    asking(cx, move |_, cx| {
        let away = away(&shell);
        let (goes_on, stays) = (away.clone(), away);
        let close = close.clone();
        let close = button("close-window", words::CLOSE_WINDOW.say(cx))
            .ghost()
            .on_click(move |_, window, cx| close(window, cx));
        let minimize = button("minimize", words::MINIMIZE.say(cx))
            .primary()
            .icon(Icon::Minus)
            .on_click(move |_, window, cx| {
                goes_on(window, cx);
                window.minimize_window();
            });
        dialog("closing", words::CLOSE_ASK.say(cx))
            .says(words::CLOSE_SAYS.say(cx))
            .answer(close)
            .answer(minimize)
            .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                stays(window, cx)
            })
    })
}

/// The AIs that can go on with it, each with what that comes to.
pub(crate) fn others(
    work: &Work,
    is_open: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let all = work.others.iter().map(|other| {
        let id = other.id.clone();
        let (price, _) = parts::price(&other.cost, cx);
        let time = match other.minutes {
            Some(minutes) => figures::duration(minutes, language(cx)).into(),
            None => SharedString::default(),
        };
        let note = parts::cap(&other.cost, cx).unwrap_or_default();
        moru_ui::choice(id.clone(), other.name.clone(), false)
            .note(note)
            .price(price, time)
            .on_click(cx.listener(move |screen, _, _, cx| {
                screen.look_beside(None, cx);
                screen.act_at_work(Act::ResumeWith(id.clone()), cx);
            }))
    });
    let all: Vec<_> = all.collect();
    let connect = button("connect-ai", words::CONNECT_AI.say(cx))
        .icon(Icon::Plus)
        .on_click(cx.listener(|screen, _, window, cx| {
            screen.look_beside(None, cx);
            screen.connect_ai(window, cx);
        }));
    drawer("other-ais", drawer_width(window), is_open)
        .titled(words::OTHER_AIS.say(cx), common::CLOSE.say(cx))
        .note(work.pack.name.clone())
        .on_close(cx.listener(|screen, _, _, cx| screen.look_beside(None, cx)))
        .child(moru_ui::choices(all, window))
        .foot(connect)
        .into_any_element()
}

/// A narrow window has less room beside the page.
pub(crate) fn drawer_width(window: &Window) -> f32 {
    match f32::from(window.viewport_size().width) <= 1000. {
        true => 455.,
        false => 500.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Stage, sample};

    fn at(name: &str) -> Work {
        match sample::state(name) {
            Stage::Work(work) => Work::clone(&work),
            _ => panic!("{name} is no work"),
        }
    }

    /// Whoever has the page open sees the buttons where they were, and never has another one under his pointer.
    #[test]
    fn what_changes_by_itself_leaves_the_buttons_where_they_were() {
        use Does::*;
        let does = |name: &str, came: &str| foot(&at(name), Standing::of(&at(came)));
        let stays = |does: Vec<Does>| Foot {
            does,
            turned: false,
        };
        assert_eq!(does("work", "work"), stays(vec![Browse, Play]));
        assert_eq!(does("work-end", "work"), stays(vec![Browse, PlayLater]));
        assert_eq!(does("work-end", "work-end"), stays(vec![Home]));
        // The plan's button stood left of the one to play, where nothing else may come.
        assert_eq!(does("work-limit", "work-limit"), stays(vec![Switch, Play]));
        assert_eq!(does("work", "work-limit"), stays(vec![Play]));
        assert_eq!(does("work-end", "work-limit"), stays(vec![PlayLater]));
        assert_eq!(
            does("work-money", "work"),
            Foot {
                does: vec![Switch, GoOn],
                turned: true
            }
        );
        assert!(!does("work-money", "work-money").turned);
    }

    /// The code may come by itself, where the browser had no way back.
    #[test]
    fn a_sign_in_can_be_left_with_a_code_as_without() {
        for name in ["work-login-waiting", "work-login-code"] {
            let work = at(name);
            let does = foot(&work, Standing::of(&work)).does;
            assert_eq!(does, [Does::Home, Does::CancelSignIn], "{name}");
        }
    }

    #[test]
    fn a_game_can_only_not_start_while_its_files_are_written() {
        let does = |name: &str| foot(&at(name), Standing::Running).does;
        assert!(does("work-end").contains(&Does::PlayLater));
        for name in [
            "work-mangchi-end",
            "work-mangchi-end-restart",
            "work-end-files",
        ] {
            assert!(does(name).contains(&Does::Play), "{name}");
        }
        // A map is no pack that could be started.
        assert_eq!(does("work-pictures"), [Does::Home]);
    }

    #[test]
    fn one_that_goes_on_stands_where_it_was_while_it_gets_ready() {
        for name in ["work-first", "work-turn"] {
            let mut work = at(name);
            assert_eq!(shown(&work), None, "{name}");
            work.progress = Some(0.48);
            assert_eq!(shown(&work), Some(0.48), "{name}");
            // What a new one has counted by then is nothing to speak of.
            work.progress = Some(0.004);
            assert_eq!(shown(&work), None, "{name}");
        }
    }

    #[test]
    fn it_isnt_through_as_long_as_a_part_is_left() {
        let mut work = at("work-end");
        work.progress = Some(1.);
        assert_eq!(shown(&work), Some(0.99));
    }

    #[test]
    fn what_isnt_put_into_the_game_is_saved_at_the_end() {
        let last = |name: &str| {
            let work = at(name);
            let steps = named_steps(&work, Standing::of(&work));
            steps.last().map(|(word, state)| (word.0, *state))
        };
        assert_eq!(last("work-end"), Some(("게임에 넣기", Progress::Doing)));
        assert_eq!(
            last("work-end-files"),
            Some(("파일로 저장하기", Progress::Doing))
        );
    }
}
