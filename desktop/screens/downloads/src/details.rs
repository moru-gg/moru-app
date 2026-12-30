//! 「자세히」: how fast it comes, everything it goes through, and the files it consists of.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Hsla, IntoElement, ParentElement, PathBuilder, Pixels,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder, px, size,
};
use moru_frame::clock;
use moru_ui::{Colors, Icon, Touch, Type, grouped, icon, pressable, progress, text};

use crate::{
    Downloads, Fit,
    data::{Download, File, Files, Is, Passage, State},
    summary::color,
    words,
};

/// The smallest letters there are, and most of what stands here.
const SMALL: Type = Type {
    tabular: true,
    ..Type::of(13., 400, 22.)
};
/// How many seconds the line is long, and how many files are named of each list.
const SECONDS: usize = 60;
const NAMED: usize = 5;

/// Which of its files are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Now,
    Done,
    Again,
    Stuck,
}

impl List {
    /// The one that has something in it, as long as nobody has asked for another.
    fn first(files: &Files) -> Self {
        match files.now.is_empty() && files.done > 0 {
            true => Self::Done,
            false => Self::Now,
        }
    }
}

pub fn details(
    download: &Download,
    list: Option<List>,
    fit: Fit,
    window: &mut Window,
    cx: &mut Context<Downloads>,
) -> Div {
    let color = color(download, cx);
    let line = cx.colors().line;
    let part = |above: f32, below: f32| {
        let part = div().flex().flex_col().flex_none().px(px(20.));
        let part = part.pt(px(above)).pb(px(below));
        part.border_t_1().border_color(line)
    };
    let steps = download.steps.iter();
    let steps: Vec<_> = steps
        .map(|passage| step(passage, &download.state, color, cx))
        .collect();
    let said = download.says.as_deref().unwrap_or_default();
    let has_files = !download.files.now.is_empty() || download.files.done > 0;
    // A game that loads has a log, and nothing comes any more.
    let inside = match (has_files || !download.is_start(), said.is_empty()) {
        (true, _) => {
            let files = &download.files;
            let list = list.unwrap_or_else(|| List::first(files));
            Some(part(1., 6.).child(self::files(files, list, color, fit, window, cx)))
        }
        (false, false) => Some(part(12., 12.).child(log(said, cx))),
        (false, true) => None,
    };
    let has_source = download.free_mb.is_some() || !download.files.hosts.is_empty();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .when(!download.speeds.is_empty(), |details| {
            let speeds = speeds(download.speeds.clone(), color, cx);
            details.child(part(6., 6.).child(speeds))
        })
        .child(part(6., 6.).children(steps))
        .children(inside)
        .when(has_source, |details| {
            details.child(part(6., 6.).child(source(download, cx)))
        })
}

/// The last a game that loads has said.
fn log(said: &[SharedString], cx: &App) -> Div {
    let p = cx.colors();
    let title = text(words::LOG.say(cx)).style(SMALL).bold();
    let said = text(said.join("\n")).style(Type::of(13., 400, 20.)).mono();
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(title.color(p.fg))
        .child(said.wrap().color(p.fg_2))
}

/// The last minute as a line, the latest second at its right end.
fn speeds(speeds: Arc<[f32]>, color: Hsla, cx: &App) -> Div {
    let p = cx.colors();
    let most = speeds.iter().copied().fold(0., f32::max);
    let said = |words: SharedString| {
        let words = text(words).style(Type::SMALL).tabular();
        words.color(p.fg_muted)
    };
    let graph = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| draw(&speeds, most, color, bounds, window),
    );
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(16.))
                .child(said(words::LAST_MINUTE.say(cx)))
                .child(said(words::most(most, cx))),
        )
        .child(
            div()
                .h(px(30.))
                .mt(px(3.))
                .border_b_1()
                .border_color(p.line_soft)
                .child(graph.size_full()),
        )
}

fn draw(speeds: &[f32], most: f32, color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    // With room for the line's own width.
    let (top, floor) = (bounds.top() + px(3.), bounds.bottom() - px(1.));
    let end = bounds.right() - px(2.);
    let second = (end - bounds.left()) / (SECONDS - 1) as f32;
    let at = |ix: usize| {
        let share = speeds[ix] / most.max(f32::MIN_POSITIVE);
        point(
            end - second * (speeds.len() - 1 - ix) as f32,
            floor - (floor - top) * share,
        )
    };
    let (first, last) = (at(0), at(speeds.len() - 1));
    let line = |path: &mut PathBuilder| (1..speeds.len()).for_each(|ix| path.line_to(at(ix)));
    let mut under = PathBuilder::fill();
    under.move_to(point(first.x, floor));
    under.line_to(first);
    line(&mut under);
    under.line_to(point(last.x, floor));
    under.close();
    if let Ok(under) = under.build() {
        window.paint_path(under, color.opacity(0.09));
    }
    let mut stroke = PathBuilder::stroke(px(1.6));
    stroke.move_to(first);
    line(&mut stroke);
    if let Ok(stroke) = stroke.build() {
        window.paint_path(stroke, color);
    }
    let round = Bounds::centered_at(last, size(px(4.), px(4.)));
    window.paint_quad(fill(round, color).corner_radii(px(2.)));
}

/// One step: whether it is through, what is counted in it, and its time.
fn step(passage: &Passage, state: &State, color: Hsla, cx: &App) -> Div {
    let p = cx.colors();
    let is_now = passage.is == Is::UnderWay;
    let mark = match (passage.is, state) {
        (Is::Done | Is::Here, _) => icon(Icon::Check, 14., p.ok).into_any_element(),
        (Is::Ahead, _) => div()
            .size(px(7.))
            .rounded_full()
            .border_1()
            .border_color(p.fg_muted)
            .into_any_element(),
        (Is::UnderWay, State::Paused) => icon(Icon::Pause, 14., color).into_any_element(),
        (Is::UnderWay, State::Offline { .. }) => icon(Icon::Clock, 14., color).into_any_element(),
        (Is::UnderWay, _) => icon(Icon::ArrowRight, 14., color).into_any_element(),
    };
    let (weight, name, numbers) = match passage.is {
        Is::UnderWay => (580, p.fg, p.fg),
        Is::Done | Is::Here => (530, p.fg_2, p.fg_muted),
        Is::Ahead => (530, p.fg_muted, p.fg_muted),
    };
    let style = Type {
        tabular: true,
        ..Type::of(13., 400, 19.)
    };
    let time = passage.seconds.filter(|_| passage.is != Is::Ahead);
    let time = time.map(clock).unwrap_or_default();
    let label = text(words::step(&passage.step, cx)).style(style);
    let counted = text(words::numbers(passage, cx)).style(style);
    let counted = counted.weight(if is_now { 580 } else { 400 });
    let row = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(if is_now { 21. } else { 23. }))
        .child(
            div()
                .flex()
                .flex_none()
                .w(px(16.))
                .items_center()
                .justify_center()
                .child(mark),
        )
        .child(div().flex_none().child(label.weight(weight).color(name)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(counted.ellipsis().end().color(numbers)),
        )
        .child(
            div()
                .flex_none()
                .w(px(38.))
                .child(text(time).style(style).end().color(p.fg_muted)),
        );
    let step = div().flex().flex_col().flex_none().child(row);
    match is_now {
        true => {
            let bar = progress(passage.done(), color, cx).h(px(3.));
            step.child(div().pt(px(1.)).pb(px(4.)).pl(px(24.)).child(bar))
        }
        false => step,
    }
}

fn files(
    files: &Files,
    list: List,
    color: Hsla,
    fit: Fit,
    window: &mut Window,
    cx: &mut Context<Downloads>,
) -> Div {
    let lists = [
        (List::Now, words::NOW, files.now.len()),
        (List::Done, words::DONE, files.done as usize),
        (List::Again, words::AGAIN, files.again.len()),
        (List::Stuck, words::STUCK, files.stuck.len()),
    ];
    let all = lists.iter().find(|(which, ..)| *which == list);
    let all = all.map_or(0, |(_, _, count)| *count);
    let tabs = lists.map(|(which, word, count)| {
        let is_trouble = which == List::Stuck && count > 0;
        let (label, is_on) = (word.say(cx), which == list);
        tab(which, label, count, is_on, is_trouble, window, cx).into_any_element()
    });
    let p = cx.colors();
    let rows: Vec<AnyElement> = match list {
        List::Now => {
            let named = files.now.iter().take(NAMED);
            named.map(|file| coming(file, color, cx)).collect()
        }
        List::Done => {
            let named = files.arrived.iter().take(NAMED);
            named.map(|file| arrived(file, cx)).collect()
        }
        List::Again => {
            let named = files.again.iter().take(NAMED);
            let said = named.map(|one| issue(&one.name, words::came_again(one, cx), cx));
            said.collect()
        }
        List::Stuck => {
            let named = files.stuck.iter().take(NAMED);
            let said = named.map(|one| issue(&one.name, words::is_stuck(one, cx), cx));
            said.collect()
        }
    };
    let more = all.saturating_sub(rows.len());
    let note = match (all, more) {
        (0, _) => Some((words::NO_FILES.say(cx), 400)),
        (_, 0) => None,
        _ => Some((words::more(more, cx), 500)),
    };
    let note = note.map(|(words, weight)| {
        let words = text(words).style(SMALL).weight(weight);
        words.color(p.fg_muted)
    });
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .gap(px(if fit.is_narrow { 10. } else { 15. }))
                .mb(px(3.))
                .border_b_1()
                .border_color(p.line)
                .children(tabs),
        )
        .children(rows)
        .children(note)
}

fn tab(
    which: List,
    label: SharedString,
    count: usize,
    is_on: bool,
    is_trouble: bool,
    window: &mut Window,
    cx: &mut Context<Downloads>,
) -> impl IntoElement + use<> {
    let id = ("files", which as usize);
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    let color = match (is_trouble, is_on) {
        (true, _) => p.warn,
        (false, true) => p.fg,
        (false, false) => touch.shade(p.fg_muted, p.fg),
    };
    let count = grouped(count as u64);
    pressable(id, format!("{label} {count}"), &touch, cx)
        .aria_selected(is_on)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(34.))
        .child(text(label).style(SMALL).weight(550).color(color))
        .child(text(count).style(SMALL).weight(500).color(color))
        .when(is_on, |tab| {
            let line = div().absolute().left_0().right_0().bottom_0();
            tab.child(line.h(px(2.)).bg(p.cream))
        })
        .children(touch.ring_inside(0., cx))
        .on_click(cx.listener(move |drawer, _, _, cx| drawer.list(which, cx)))
}

/// A file with what is to say of it at the right.
fn file(name: SharedString, said: SharedString, end: impl IntoElement, cx: &App) -> AnyElement {
    let p = cx.colors();
    let name = text(name).style(SMALL).ellipsis().color(p.fg_2);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.))
        .h(px(22.))
        .child(div().flex_1().min_w_0().child(name))
        .child(
            div()
                .flex_none()
                .child(text(said).style(SMALL).color(p.fg_muted)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(48.))
                .items_end()
                .child(end),
        )
        .into_any_element()
}

/// One that comes, and how much of it is here.
fn coming(of: &File, color: Hsla, cx: &App) -> AnyElement {
    let done = of.bytes as f32 / of.of_bytes.max(1) as f32;
    let bar = progress(done, color, cx).w_full().h(px(3.));
    let said = words::so_far(of.bytes, of.of_bytes, cx);
    file(of.name.clone(), said, bar, cx)
}

fn arrived(of: &File, cx: &App) -> AnyElement {
    let mark = icon(Icon::Check, 16., cx.colors().ok);
    let said = words::so_far(of.bytes, of.of_bytes, cx);
    file(of.name.clone(), said, mark, cx)
}

/// One that didn't come at once, and why.
fn issue(name: &SharedString, why: SharedString, cx: &App) -> AnyElement {
    let p = cx.colors();
    let name = text(name.clone()).style(SMALL).weight(550);
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(3.))
        .py(px(7.))
        .child(name.ellipsis().color(p.fg))
        .child(text(why).style(SMALL).wrap().color(p.fg_muted))
        .into_any_element()
}

/// Where it comes from, and how much room there still is where it goes.
fn source(download: &Download, cx: &App) -> Div {
    let p = cx.colors();
    let style = Type {
        tabular: true,
        ..Type::of(13., 400, 20.)
    };
    let hosts = SharedString::from(download.files.hosts.join(", "));
    let room = download.free_mb.map(|free| words::room(free, cx));
    div()
        .flex()
        .flex_col()
        .when(!hosts.is_empty(), |source| {
            let from = text(words::SOURCE.say(cx)).style(style);
            let hosts = text(hosts).style(style).wrap();
            source.child(
                div()
                    .flex()
                    .gap(px(9.))
                    .child(div().flex_none().child(from.color(p.fg_muted)))
                    .child(div().flex_1().min_w_0().child(hosts.color(p.fg_2))),
            )
        })
        .children(room.map(|room| text(room).style(style).color(p.fg_muted)))
}
