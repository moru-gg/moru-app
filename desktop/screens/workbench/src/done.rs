//! A translation that is through: how much came of it, the one thing that comes next, and small what else can be done.

mod map;
mod more;
mod share;

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{
    Place,
    words::{self as common, language},
};
use moru_ui::{
    Breadth, Button, Colors, Curve, Icon, Kind as Look, Moving, Single, Turn, Type, button, icon,
    is_short, picture, question, saying, scrim_bottom, single, text,
};

use crate::{
    Beside, Workbench, bar,
    data::{Act, Done, Follow, Game, Hold, MapDone, PayerKind, Problem, Quality, Remedy, Stage},
    figures,
    parts::{self, Folds, small_link},
    words,
};

/// The tick on the picture of the pack comes once, and slower than anything else.
const TICK: Duration = Duration::from_millis(230);
/// What is folded away under the title. Only one of them is open.
const DETAILS: &str = "result";
const MORE: &str = "more";

/// What the page is for as things stand. That button alone is green.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum First {
    Play,
    ToGame,
    WatchStart,
    PutIn,
    PutInAgain,
    /// Nobody but the person can tell that the game is closed.
    SayClosed,
    SendFixes,
    FindFolder,
    OpenFolder,
}

impl First {
    fn of(done: &Done) -> Option<Self> {
        if is_file(done) {
            return Some(Self::OpenFolder);
        }
        Some(match done.place {
            Follow::Waiting { hold: Hold::Folder } => Self::FindFolder,
            Follow::Waiting {
                hold: Hold::GameUnsure,
            } => Self::SayClosed,
            // It goes on by itself, and nobody can do anything about that.
            Follow::Waiting { .. } | Follow::Doing => return None,
            Follow::Failed { .. } => Self::PutInAgain,
            Follow::Off if done.taken_out => Self::PutInAgain,
            Follow::Off => Self::PutIn,
            Follow::Done if done.behind.place => Self::SendFixes,
            Follow::Done => match done.game {
                Some(Game::Off) => Self::Play,
                Some(Game::Starting) => Self::WatchStart,
                Some(Game::Running) => Self::ToGame,
                None => Self::OpenFolder,
            },
        })
    }

    fn button(self, cx: &mut Context<Workbench>) -> Button {
        let (word, sign) = match self {
            Self::Play => (common::PLAY, Icon::Play),
            Self::ToGame => (words::TO_GAME, Icon::Play),
            Self::WatchStart => (words::WATCH_START, Icon::Play),
            Self::PutIn => (words::PUT_IN, Icon::Download),
            Self::PutInAgain => (words::PUT_IN_AGAIN, Icon::Download),
            Self::SayClosed => (words::GAME_IS_CLOSED, Icon::Download),
            Self::SendFixes => (words::SEND_FIXES, Icon::Download),
            Self::FindFolder => (words::remedy(Remedy::FindFolder), Icon::Folder),
            Self::OpenFolder => (words::OPEN_OUTPUT, Icon::Folder),
        };
        button("first", word.say(cx))
            .icon(sign)
            .on_click(cx.listener(move |screen, _, window, cx| {
                let act = match self {
                    Self::Play | Self::ToGame | Self::WatchStart => {
                        return screen.play(self == Self::Play, window, cx);
                    }
                    Self::PutIn | Self::PutInAgain => Act::PutIn { closed: false },
                    Self::SayClosed => Act::PutIn { closed: true },
                    Self::SendFixes => Act::SendFixes,
                    Self::FindFolder => Act::FindFolder,
                    Self::OpenFolder => Act::OpenFolder,
                };
                screen.act(act, cx)
            }))
    }
}

/// It came in one file, and goes into the game by hand.
fn is_file(done: &Done) -> bool {
    done.pack.missing_mods.is_some()
}

/// Something is being done with it, and the next thing waits.
fn is_busy(done: &Done) -> bool {
    matches!(done.place, Follow::Doing) || matches!(done.share, Follow::Doing)
}

pub fn view(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    if screen.is_sharing {
        return share::view(screen, done, window, cx);
    }
    if let Some(map) = &done.map {
        return map::view(screen, done, map, window, cx);
    }
    if is_file(done) {
        return files(screen, done, window, cx).into_any_element();
    }
    match done.place {
        Follow::Waiting { .. } | Follow::Failed { .. } => {
            apart(screen, done, window, cx).into_any_element()
        }
        Follow::Off if done.taken_out => apart(screen, done, window, cx).into_any_element(),
        _ => whole(screen, done, window, cx).into_any_element(),
    }
}

/// One column with the way back at its top, as wide as a question.
fn page(
    id: &'static str,
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let line = bar::line(&done.pack, window, cx);
    column(id, screen, window).child(line)
}

fn column(id: &'static str, screen: &Workbench, window: &Window) -> Single {
    let width = Breadth::Question
        .of(window)
        .map_or(620., |(_, width)| width);
    let page = single(id, &screen.scroll).most(width);
    match screen.turn {
        Some(turn) => page.turned(turn),
        None => page,
    }
}

/// `shape`: how large it is. Under something that is open beside it nothing on the page is green.
fn first_button(
    screen: &Workbench,
    done: &Done,
    shape: fn(Button) -> Button,
    cx: &mut Context<Workbench>,
) -> Option<Button> {
    let first = First::of(done)?;
    let puts_in = matches!(
        first,
        First::PutIn | First::PutInAgain | First::SayClosed | First::SendFixes
    );
    let button = shape(first.button(cx)).disabled(puts_in && is_busy(done));
    Some(match screen.beside {
        Some(_) => button.kind(Look::Secondary),
        None => button,
    })
}

// --- In the game, or saved for it ---

fn whole(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let short = is_short(window);
    let shows_details = screen.is_unfolded(DETAILS);
    let shows_more = screen.is_unfolded(MORE) && more::has_any(done);
    let title = match (done.gained.filter(|lines| *lines > 0), &done.taken_from) {
        (_, Some(_)) => words::TAKEN.say(cx),
        (Some(lines), None) => words::became(lines, &done.languages.1, cx),
        (None, None) => words::DONE_TITLE.say(cx),
    };
    let (size, line) = if short { (25., 32.) } else { (29., 39.) };
    let title = text(title).style(Type {
        tracking: -0.03,
        ..Type::of(size, 720, line)
    });
    let above = match (shows_more, short) {
        (true, true) => 10.,
        (true, false) => 16.,
        (false, true) => 14.,
        (false, false) => 25.,
    };
    let fg = cx.colors().fg;
    let failed = done
        .problem
        .as_ref()
        .map(|problem| parts::went_wrong("done", problem, screen, cx));
    let first = first_button(screen, done, Button::submit, cx);
    let first = first.map(|first| div().mt(px(above)).child(first));
    page("done", screen, done, window, cx)
        .children(cover(screen, done, shows_more, window, cx))
        .child(title.balanced().color(fg))
        .child(summary(done, shows_details, window, cx))
        .children(asides(done, window, cx))
        .children(unshared(done, window, cx))
        .children(shows_details.then(|| details(done, cx)))
        .children(more::line(done, shows_more, window, cx))
        .children(shows_more.then(|| more::list(done, window, cx)))
        .children(failed.map(|failed| div().mt(px(12.)).child(failed)))
        .children(first)
        .child(below(done, window, cx))
}

/// The pack, with the sign that all of it is there. It gives way to what an AI could still do.
fn cover(
    screen: &Workbench,
    done: &Done,
    shows_more: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Option<Div> {
    let wide = Breadth::Question.of(window).map(|(_, width)| width * 0.225);
    let (height, above, below) = match (shows_more, is_short(window)) {
        (true, true) => return None,
        (true, false) => (88., 2., 16.),
        (false, true) => (98., 0., 14.),
        (false, false) => (wide.unwrap_or(138.), 2., 24.),
    };
    let art = done.art.clone().map(|path| {
        let picture = picture(path).focus(50., 59.).round(10.);
        div()
            .absolute()
            .inset_0()
            .child(picture.absolute().size_full())
            .child(scrim_bottom().round(10.))
    });
    // Whoever comes back to it later has seen that it is there.
    let along = match screen.was_at_work {
        false => 1.,
        true => {
            let grows = window.use_keyed_state("tick", cx, |_, cx| {
                let mut grows = Moving::at(0., TICK, Curve::Out);
                grows.go(1., cx);
                grows
            });
            grows.read(cx).frame(window, cx)
        }
    };
    let p = cx.colors();
    let scale = 0.85 + 0.15 * along;
    let tick = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(42. * scale))
        .rounded_full()
        .bg(p.sage)
        .opacity(0.4 + 0.6 * along)
        .child(icon(Icon::Check, 24. * scale, p.on_sage));
    Some(
        div()
            .relative()
            .flex_none()
            .h(px(height))
            .mt(px(above))
            .mb(px(below))
            .rounded(px(10.))
            .bg(p.surface)
            .children(art)
            .child(
                div()
                    .absolute()
                    .left(px(20.))
                    .bottom(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(42.))
                    .child(tick),
            ),
    )
}

/// What it cost, or why it cost nothing.
fn cost(done: &Done, cx: &App) -> Option<SharedString> {
    Some(match done.payer.kind {
        _ if done.taken_from.is_some() => return None,
        PayerKind::Free => words::FREE.say(cx),
        PayerKind::Plan => words::NOTHING_EXTRA.say(cx),
        _ if done.spent <= 0. => return None,
        _ => {
            let amount = figures::paid(done.spent, language(cx));
            words::fill(words::SPENT_IN_ALL, &[("amount", &amount)], cx)
        }
    })
}

/// Where it is and what it took, in one line with the way to the rest.
fn summary(done: &Done, is_open: bool, window: &mut Window, cx: &mut Context<Workbench>) -> Div {
    let is_in = matches!(done.place, Follow::Done);
    let by_mod = done
        .applied
        .as_ref()
        .and_then(|state| state.by_mod.as_ref());
    let status = match by_mod {
        _ if !is_in => words::IS_SAVED.say(cx),
        Some((seen, to)) => seen.say(&to.say(cx), cx),
        None => words::IS_IN_GAME.say(cx),
    };
    let rate = done.rate.filter(|_| is_in).map(|(before, now)| {
        let to = done.languages.1.say(cx);
        let values = [
            ("to", &*to),
            ("before", &*before.to_string()),
            ("now", &*now.to_string()),
        ];
        words::fill(words::RATE_ROSE, &values, cx)
    });
    let took = done.minutes.map(|minutes| {
        let time = figures::whole_time(minutes.round().max(1.) as u32, language(cx));
        words::fill(words::TOOK, &[("time", &time)], cx)
    });
    let color = cx.colors().fg_2;
    let facts = [Some(status), rate, took, cost(done, cx)];
    let facts = facts.into_iter().flatten().map(|fact| {
        text(fact)
            .style(Type::of(14., 400, 22.))
            .tabular()
            .color(color)
    });
    let (label, sign) = match is_open {
        true => (common::LESS, Icon::ChevronUp),
        false => (common::DETAILS, Icon::ChevronDown),
    };
    let turn = cx.listener(|screen, _: &gpui::ClickEvent, _, cx| screen.turn_fold(DETAILS, cx));
    let style = Type::of(14., 550, 22.);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .mt(px(if is_short(window) { 4. } else { 8. }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(14.))
                .gap_y(px(6.))
                .min_w_0()
                .children(facts.collect::<Vec<_>>()),
        )
        .child(
            small_link(
                "details",
                label.say(cx),
                (sign, 17.),
                style,
                turn,
                window,
                cx,
            )
            .aria_expanded(is_open),
        )
}

/// A small line under the others.
fn rest(words: SharedString, above: f32, cx: &App) -> Div {
    let words = text(words).style(Type::of(14., 400, 21.)).wrap();
    div()
        .mt(px(above))
        .child(words.tabular().color(cx.colors().fg_2))
}

/// The same with the way to more about it.
fn rest_with(
    words: SharedString,
    more: Option<impl IntoElement>,
    window: &Window,
    cx: &App,
) -> Div {
    let above = if is_short(window) { 2. } else { 6. };
    let more = more.map(|more| div().flex_none().mt(px(above)).child(more));
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(rest(words, above, cx).min_w_0())
        .children(more)
}

/// Whoever has them shared by themselves would think that this one is there.
fn unshared(done: &Done, window: &mut Window, cx: &mut Context<Workbench>) -> Option<Div> {
    if !done.asks_first {
        return None;
    }
    let words = words::LOOK_AT_UPLOAD.say(cx);
    let open = cx.listener(|screen, _: &gpui::ClickEvent, window, cx| {
        screen.open_sharing(window, cx);
    });
    let sign = (Icon::ArrowRight, 14.);
    let style = Type::of(14., 600, 21.);
    let look = small_link("look-at-upload", words, sign, style, open, window, cx).gap(px(5.));
    Some(rest_with(words::NOT_SHARED.say(cx), Some(look), window, cx))
}

/// What somebody may miss in the game, and why.
fn asides(done: &Done, window: &Window, cx: &App) -> Vec<Div> {
    let (apart, above) = if is_short(window) {
        (2., 2.)
    } else {
        (12., 6.)
    };
    let mut all = Vec::new();
    if let Some(only) = done.only_mod.as_ref().filter(|only| only.lines > 0) {
        let words = words::counted(words::ONLY_WITH_MOD, "n", only.lines, cx);
        all.push(rest(words, apart, cx));
    }
    if done
        .applied
        .as_ref()
        .is_some_and(|applied| applied.manual_datapack)
    {
        all.push(rest(words::MANUAL_DATAPACK.say(cx), apart, cx));
    }
    if done.behind.place && matches!(done.place, Follow::Done) {
        all.push(rest(words::WERE_CHANGED.say(cx), above, cx));
    }
    all
}

/// What came of it by numbers, and who did it. One nobody counted isn't there.
fn details(done: &Done, cx: &App) -> Div {
    let some = |number: usize, word| (number > 0).then(|| words::counted(word, "n", number, cx));
    let quality = done.quality.as_ref();
    let translated = quality.map_or(0, |quality| quality.lines.saturating_sub(quality.left));
    let of = |what: fn(&Quality) -> usize| quality.map_or(0, what);
    let known = [
        (words::STAT_LINES, some(translated, words::N_LINES)),
        (words::STAT_PICTURES, some(done.pictures, words::N_PICTURES)),
        (
            words::STAT_REVIEWED,
            some(of(|quality| quality.reviewed), words::N_LINES),
        ),
        (
            words::STAT_CORRECTED,
            some(of(|quality| quality.corrected), words::N_FIXES),
        ),
        (words::CARE, done.care.map(|care| words::care(care).say(cx))),
        (
            words::WHO,
            (!done.model.is_empty()).then(|| done.model.clone()),
        ),
    ];
    let p = cx.colors();
    let rows = known.into_iter().filter_map(|(word, value)| {
        let line = |words: SharedString, weight| text(words).style(Type::of(14., weight, 22.));
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .min_h(px(30.))
                .child(line(word.say(cx), 400).color(p.fg_muted))
                .child(line(value?, 560).tabular().color(p.fg)),
        )
    });
    div()
        .mt(px(10.))
        .py(px(7.))
        .border_t_1()
        .border_b_1()
        .border_color(p.line)
        .children(rows.collect::<Vec<_>>())
}

/// What else can be done with it, small and beside each other.
fn below(done: &Done, window: &Window, cx: &mut Context<Workbench>) -> Div {
    // English says more letters of the same.
    let (letters, sides) = match common::is_korean(cx) {
        true => (14., 10.),
        false => (13., 7.),
    };
    let quiet = |id: &'static str, word: moru_frame::Word, sign: Icon, cx: &App| {
        button(id, word.say(cx))
            .ghost()
            .icon(sign)
            .lettering(letters)
            .sides(sides)
    };
    let is_in = matches!(done.place, Follow::Done);
    let undo = is_in.then(|| {
        quiet("take-out", words::TAKE_OUT, Icon::Undo, cx)
            .disabled(is_busy(done))
            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::TakeOut, cx)))
    });
    let is_ours = done.taken_from.is_none();
    let edit = is_ours.then(|| {
        quiet("review", words::OPEN_REVIEW, Icon::Book, cx)
            .on_click(cx.listener(|screen, _, window, cx| screen.open_review(window, cx)))
    });
    let export = quiet("export", words::EXPORT, Icon::Download, cx)
        .on_click(cx.listener(|screen, _, _, cx| screen.open_export(cx)));
    let share = match is_ours {
        true => share_button(done, letters, sides, cx),
        false => Some(
            quiet("open-site", words::OPEN_SITE, Icon::ArrowUpRight, cx)
                .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::OpenSite, cx))),
        ),
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(2.))
        .mx(px(-10.))
        .mt(px(if is_short(window) { 4. } else { 10. }))
        .children(undo)
        .children(edit)
        .child(export)
        .children(share)
}

/// The way to moru.gg: to the question first, or to what has come of it.
fn share_button(
    done: &Done,
    letters: f32,
    sides: f32,
    cx: &mut Context<Workbench>,
) -> Option<Button> {
    let is_there = matches!(done.share, Follow::Done) && done.url.is_some();
    if !is_there && !done.shares {
        return None;
    }
    let word = if is_there {
        words::UPLOADED
    } else {
        words::UPLOAD
    };
    Some(
        button("share", word.say(cx))
            .ghost()
            .icon(Icon::Upload)
            .lettering(letters)
            .sides(sides)
            .on_click(cx.listener(|screen, _, window, cx| screen.open_sharing(window, cx))),
    )
}

// --- Not in the game ---

fn why_not_in(problem: &Problem, cx: &App) -> SharedString {
    let why = match &*problem.code {
        "game-running" => words::GAME_IS_OPEN.say(cx),
        _ => words::problem(problem, cx),
    };
    format!("{why} {}", words::IS_ON_COMPUTER.say(cx)).into()
}

/// It isn't in the game: why, where it is, and what there is to do.
fn apart(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let on_computer = || words::IS_ON_COMPUTER.say(cx);
    let (title, says, detail) = match &done.place {
        Follow::Failed { problem } => (
            words::NOT_IN_GAME,
            vec![why_not_in(problem, cx)],
            Some(problem.detail.clone()),
        ),
        Follow::Waiting { hold } => match hold {
            Hold::Folder => (words::FOLDER_IS_GONE, vec![on_computer()], None),
            Hold::GameUnsure => (
                words::IS_GAME_CLOSED,
                vec![words::IS_GAME_CLOSED_SAYS.say(cx)],
                None,
            ),
            _ => (words::IS_IN_USE, vec![words::IS_IN_USE_SAYS.say(cx)], None),
        },
        _ if done.kept > 0 => (
            words::TAKEN_OUT_IN_PART,
            vec![words::kept_files(done.kept, cx), on_computer()],
            None,
        ),
        _ => (words::TAKEN_OUT, vec![on_computer()], None),
    };
    let detail = detail.and_then(|detail| parts::raw("place", &detail, screen, cx));
    let failed = done
        .problem
        .as_ref()
        .map(|problem| parts::went_wrong("done", problem, screen, cx));
    let shape = |button: Button| button.primary().wide().tall(48.);
    let first = first_button(screen, done, shape, cx).unwrap_or_else(|| home(cx));
    let fg = cx.colors().fg;
    page("apart", screen, done, window, cx)
        .child(question(title.say(cx), window).color(fg))
        .children(says.into_iter().enumerate().map(|(ix, words)| match ix {
            0 => saying(words, window, cx),
            _ => saying(words, window, cx).mt_0(),
        }))
        .children(detail)
        .children(failed.map(|failed| div().mt(px(12.)).child(failed)))
        .child(div().flex().mt(px(28.)).child(first))
}

fn home(cx: &mut Context<Workbench>) -> Button {
    button("packs", words::TO_PACKS.say(cx))
        .icon(Icon::Grid)
        .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Home, window, cx)))
}

// --- Files to put in by hand ---

fn files(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let short = is_short(window);
    let (size, line) = if short { (25., 32.) } else { (29., 39.) };
    let title = match done.files.len() {
        1 => words::ONE_FILE,
        2 => words::TWO_FILES,
        _ => words::DONE_TITLE,
    };
    let title = text(title.say(cx)).style(Type {
        tracking: -0.03,
        ..Type::of(size, 720, line)
    });
    let p = cx.colors();
    let row = |(ix, (name, into_pack)): (usize, &(SharedString, bool))| {
        let (sign, word) = match into_pack {
            true => (Icon::Folder, words::INTO_GAME_FOLDER),
            false => (Icon::Package, words::INTO_RESOURCE_PACKS),
        };
        let name = text(name.clone()).style(Type::of(15., 570, 22.));
        let note = text(word.say(cx)).style(Type::of(13., 500, 18.));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(2.))
            .py(px(if short { 6. } else { 9. }))
            .when(ix > 0, |row| row.border_t_1().border_color(p.line_soft))
            .child(div().flex_none().child(icon(sign, 17., p.fg_muted)))
            .child(
                div()
                    .min_w_0()
                    .child(name.wrap().color(p.fg))
                    .child(div().mt(px(2.)).child(note.wrap().color(p.fg_muted))),
            )
    };
    let list = (!done.files.is_empty()).then(|| {
        div()
            .mt(px(if short { 10. } else { 15. }))
            .border_t_1()
            .border_b_1()
            .border_color(p.line)
            .children(done.files.iter().enumerate().map(row).collect::<Vec<_>>())
    });
    let (fg, above) = (p.fg, if short { 14. } else { 25. });
    let paid = cost(done, cx).map(|paid| {
        let paid = text(paid).style(Type::BODY).tabular();
        div()
            .mt(px(if short { 4. } else { 8. }))
            .child(paid.color(cx.colors().fg_2))
    });
    let failed = done
        .problem
        .as_ref()
        .map(|problem| parts::went_wrong("done", problem, screen, cx));
    let first = first_button(screen, done, Button::submit, cx);
    let share = share_button(done, 14., 10., cx);
    page("files", screen, done, window, cx)
        .child(title.balanced().color(fg))
        .children(paid)
        .children(unshared(done, window, cx))
        .children(list)
        .children(failed.map(|failed| div().mt(px(12.)).child(failed)))
        .children(first.map(|first| div().mt(px(above)).child(first)))
        .children(share.map(|share| {
            div()
                .flex()
                .justify_end()
                .mx(px(-10.))
                .mt(px(if short { 4. } else { 10. }))
                .child(share)
        }))
}

impl Workbench {
    /// Unfolds one of the two under the title, and folds the other.
    fn turn_fold(&mut self, fold: &'static str, cx: &mut Context<Self>) {
        let was_open = self.unfolded.remove(fold);
        self.unfolded
            .remove(if fold == MORE { DETAILS } else { MORE });
        if !was_open {
            self.unfolded.insert(fold);
        }
        cx.notify();
    }

    /// Lays out what an AI could still do.
    #[cfg(feature = "shots")]
    pub(crate) fn show_more(&mut self, cx: &mut Context<Self>) {
        self.turn_fold(MORE, cx);
    }

    /// Sees what has come of something that went on beside the page.
    pub(crate) fn notice(&mut self, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let saves = desk.output(&self.pack).saves;
        let stage = desk.stage(&self.pack);
        if !matches!(stage, Stage::Work(_)) {
            // The next one is another one.
            (self.came, self.stream) = (None, None);
            if matches!(self.beside, Some(Beside::Inspect | Beside::Ais)) {
                self.beside = None;
            }
        }
        let done = match stage {
            Stage::Done(done) => Some(done),
            _ => None,
        };
        let is_done = done.is_some();
        let map = done.as_ref().and_then(|done| done.map.as_ref());
        if !map.is_some_and(MapDone::asks_how_much) {
            // The next time it is asked anew.
            self.unfolded.remove(map::EARLIER);
        }
        if !is_done {
            self.is_sharing = false;
            self.close_export();
        }
        let is_shared = done
            .as_ref()
            .is_some_and(|done| matches!(done.share, Follow::Done) && done.url.is_some());
        // It got through while somebody was watching.
        if is_done && self.was_at_work && self.turn.is_none() {
            self.turn = Some(Turn::On);
        }
        if saves > std::mem::replace(&mut self.saves, saves) {
            self.close_export();
        }
        self.lay_note_out(done.as_deref(), cx);
        let retry = done.map(|done| done.retry.clone());
        let is_retrying = retry.as_ref().is_some_and(|retry| retry.running.is_some());
        let was_retrying = std::mem::replace(&mut self.is_retrying, is_retrying);
        if was_retrying && let Some(fixed) = retry.and_then(|retry| retry.fixed) {
            let words = match fixed {
                0 => words::RETRIED_NONE.say(cx),
                _ => words::counted(words::RETRIED, "n", fixed, cx),
            };
            self.say(words, cx);
        }
        let was_shared = self.is_shared.replace(is_shared);
        let is_seen = || {
            let shell = self.shell.upgrade();
            self.is_sharing && shell.is_some_and(|shell| shell.read(cx).shows(cx))
        };
        if is_shared && was_shared == Some(false) && !is_seen() {
            self.say(words::IS_SHARED.say(cx), cx);
        }
    }

    /// Comes to another page of what is done: there is a way to it.
    fn turn_to(&mut self, turn: Turn, cx: &mut Context<Self>) {
        self.turn = Some(turn);
        self.scroll.set_offset(Default::default());
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn at(name: &str) -> Done {
        match sample::state(name) {
            Stage::Done(done) => Done::clone(&done),
            _ => panic!("{name} isn't done"),
        }
    }

    #[test]
    fn what_comes_first_is_what_the_page_is_for() {
        use First::*;
        for (name, first) in [
            ("done", Some(Play)),
            ("done-playing", Some(ToGame)),
            ("done-mangchi", Some(Play)),
            ("done-mangchi-playing", Some(ToGame)),
            ("done-mangchi-restart", Some(ToGame)),
            // Lines that are left cost money to do again: that never comes before playing.
            ("done-left", Some(Play)),
            ("done-unread", Some(Play)),
            ("done-older", Some(Play)),
            ("done-saved", Some(PutIn)),
            ("done-not-in", Some(PutInAgain)),
            ("done-taken-out", Some(PutInAgain)),
            ("done-taken-out-kept", Some(PutInAgain)),
            ("done-unsure", Some(SayClosed)),
            ("done-folder", Some(FindFolder)),
            ("done-in-use", None),
            ("done-edited", Some(SendFixes)),
            ("done-file", Some(OpenFolder)),
            ("done-elsewhere", Some(OpenFolder)),
        ] {
            assert_eq!(First::of(&at(name)), first, "{name}");
        }
        let mut starting = at("done");
        starting.game = Some(Game::Starting);
        assert_eq!(First::of(&starting), Some(WatchStart));
    }
}
