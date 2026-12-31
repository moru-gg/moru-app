//! What the pages about a pack's versions share.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::news::heading;
use moru_ui::{
    Breadth, Button, Colors, Fact, Icon, Mood, Text, Touch, Type, button, facts, form, icon,
    is_short, mix, outcome, page_main, picture, pill, pressable, text, waits,
};

use super::{VersionsScreen, words};
use crate::data::Pack;

pub type Cx<'a> = Context<'a, VersionsScreen>;

/// The way back, what the page is called, and at its end what belongs to it.
pub fn head(
    title: SharedString,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    end: Option<AnyElement>,
    cx: &App,
) -> Div {
    heading(title, back, cx).children(end.map(|end| div().flex_none().child(end)))
}

/// `.file-identity`: which pack this is about.
pub fn strip(
    pack: &Pack,
    about: SharedString,
    end: Option<AnyElement>,
    window: &Window,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let name = text(pack.name.clone()).style(Type::of(15., 600, 22.));
    let about = text(about).style(Type::of(14., 500, 18.)).tabular();
    div()
        // In a low window it stands nearer to the heading.
        .when(is_short(window), |strip| strip.mt(px(-6.)))
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(18.))
        .py(px(16.))
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .children(pack.icon.clone().map(|icon| emblem(icon, 38.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name.ellipsis())
                .child(div().mt(px(3.)).child(about.wrap().color(p.fg_muted))),
        )
        .children(end.map(|end| div().flex_none().child(end)))
}

pub fn emblem(art: SharedString, size: f32) -> impl IntoElement {
    picture(art).round(6.).size(px(size)).flex_none()
}

/// What there is at the left, and the button that does something about it at the right.
pub fn beside(left: Div, right: impl IntoElement) -> impl IntoElement {
    form(right).broad(Breadth::Table).child(left)
}

pub fn stack() -> Div {
    div().flex().flex_col().gap(px(12.))
}

/// `.u-calm-card`: first what nobody has to worry about, then what does change, in sentences.
pub fn calm(
    first: Option<SharedString>,
    rows: Vec<(SharedString, SharedString, Option<SharedString>)>,
    is_narrow: bool,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let sides = if is_narrow { 13. } else { 16. };
    let hero = first.map(|words| {
        let words = text(words).style(Type::of(16., 640, 24.)).wrap();
        div()
            .flex()
            .gap(px(10.))
            .px(px(sides))
            .py(px(if is_narrow { 11. } else { 14. }))
            .rounded_t(px(7.))
            .bg(p.sage_soft)
            .border_b_1()
            .border_color(mix(p.sage, 0.28, p.line_soft))
            .child(
                div()
                    .flex_none()
                    .mt(px(3.))
                    .child(icon(Icon::Check, 18., p.ok)),
            )
            .child(div().flex_1().min_w_0().child(words))
    });
    let rows = rows.into_iter().enumerate();
    let rows = rows.map(|(ix, (name, value, besides))| {
        let name = text(name).style(Type::of(14., 500, 22.)).wrap();
        let value = text(value).style(Type::BODY).tabular().wrap();
        let besides = besides.map(|words| {
            let words = text(words).style(Type::of(13., 500, 18.)).wrap();
            div().mt(px(2.)).child(words.color(p.fg_muted))
        });
        div()
            .flex()
            .gap(px(if is_narrow { 10. } else { 14. }))
            .px(px(sides))
            .py(px(if is_narrow { 9. } else { 11. }))
            .when(ix > 0, |row| row.border_t_1().border_color(p.line_soft))
            .child(
                div()
                    .flex_none()
                    .w(px(if is_narrow { 86. } else { 104. }))
                    .child(name.color(p.fg_muted)),
            )
            .child(div().flex_1().min_w_0().child(value).children(besides))
    });
    div()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .children(hero)
        .children(rows)
}

/// The last few in a hundred are names and leftovers; with less than this one notices what is missing.
pub fn is_whole(percent: u8) -> bool {
    percent >= 94
}

/// How much of it will be translated, and one's own AI for the rest.
pub fn translation(
    before: Option<u8>,
    after: u8,
    new_lines: u32,
    besides: Option<SharedString>,
    ai: Option<AnyElement>,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let big = |percent: u8| {
        let style = Type {
            tracking: -0.02,
            tabular: true,
            ..Type::of(20., 700, 28.)
        };
        let color = if is_whole(percent) { p.ok } else { p.warn };
        text(format!("{percent}%")).style(style).color(color)
    };
    let besides = besides.map(|words| {
        let words = text(words).style(Type::of(13., 500, 18.)).wrap();
        div().mt(px(2.)).child(words.color(p.fg_muted))
    });
    let numbers = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .children(before.map(big))
        .when(before.is_some(), |line| {
            line.child(icon(Icon::ArrowRight, 16., p.fg_muted))
        })
        .child(big(after))
        .when(new_lines > 0, |line| {
            let left = small(words::untranslated(new_lines, cx));
            line.child(left.color(p.fg_2))
        });
    let said = about_translation(cx).child(numbers).children(besides);
    // As long as nothing is done yet, one line more or less may still come.
    let said = said.when(before.is_some(), |said| said.min_h(px(SAID)));
    translation_plate(said, cx).children(ai)
}

/// How high all is that there can be to say about the translation before anything is done. What stands around it doesn't move
/// when it comes.
const SAID: f32 = 70.;

/// Its place, as long as nobody has counted that or if nobody can.
pub fn uncounted(waits_for_it: bool, cx: &App) -> Div {
    let line = div().flex().items_center().h(px(28.));
    let line = match waits_for_it {
        true => line.child(waits("counts")),
        false => line.child(small(words::UNCOUNTED.say(cx)).color(cx.colors().fg_2)),
    };
    translation_plate(about_translation(cx).min_h(px(SAID)).child(line), cx)
}

fn small(words: SharedString) -> Text {
    text(words).style(Type::of(14., 500, 22.)).tabular()
}

fn about_translation(cx: &App) -> Div {
    let title = small(words::TRANSLATION.say(cx)).color(cx.colors().fg_muted);
    div().min_w_0().child(title)
}

fn translation_plate(said: Div, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .px(px(16.))
        .py(px(14.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(said)
}

/// A list one can unfold.
pub fn fold(
    id: &'static str,
    title: SharedString,
    mark: Option<(SharedString, Mood)>,
    rows: Option<Vec<AnyElement>>,
    turn: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let touch = Touch::on(ElementId::from((ElementId::from(id), "fold")), window, cx);
    let p = cx.colors();
    let open = rows.is_some();
    let arrow = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let ground = if open { p.bg_deep } else { p.surface };
    let name = text(title.clone()).style(Type::of(14., 600, 20.)).wrap();
    let summary = pressable(id, title, &touch, cx)
        .aria_expanded(open)
        .on_click(turn)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(11.))
        .rounded_t(px(7.))
        .when(!open, |summary| summary.rounded_b(px(7.)))
        .bg(touch.shade(ground, p.surface_2))
        .when(open, |summary| {
            summary.border_b_1().border_color(p.line_soft)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(icon(arrow, 15., p.fg_muted))
                .child(name),
        )
        .children(mark.map(|(words, mood)| pill(words, mood)))
        .children(touch.ring(7., cx));
    div()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(summary)
        .children(rows.into_iter().flatten())
}

/// What the rows below it have in common.
pub fn group(
    name: SharedString,
    color: gpui::Hsla,
    right: SharedString,
    first: bool,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let style = Type::of(13., 600, 18.);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(7.))
        .bg(p.bg_deep)
        .when(!first, |head| head.border_t_1().border_color(p.line_soft))
        .child(text(name).style(style).color(color))
        .child(text(right).style(style).color(p.fg_muted))
}

/// One row of a list; `first` stands right under the summary, `last` in the round corners of its list.
pub fn line(
    left: impl IntoElement,
    right: impl IntoElement,
    first: bool,
    last: bool,
    cx: &App,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(8.))
        .when(!first, |row| {
            row.border_t_1().border_color(cx.colors().line_soft)
        })
        .when(last, |row| row.rounded_b(px(7.)))
        .child(div().min_w_0().child(left))
        .child(div().flex_none().child(right))
}

/// What comes of it, and the button that does it.
pub fn does(
    title: SharedString,
    rows: Vec<Fact>,
    go: Button,
    cancel: Button,
    window: &Window,
) -> impl IntoElement + use<> {
    let buttons = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(page_main(go, window))
        .child(cancel.ghost().in_row().wide());
    outcome(title).child(facts(rows)).child(buttons)
}

/// `v4.2.0 → v4.3.0`, at the end of a heading.
pub fn from_to(from: &SharedString, to: &SharedString, color: gpui::Hsla, cx: &App) -> Div {
    let version = |name: &SharedString| {
        let name = text(name.clone()).style(Type::of(14., 600, 22.));
        name.tabular()
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .child(version(from))
        .child(icon(Icon::ArrowRight, 16., cx.colors().fg_2))
        .child(version(to).color(color))
}

pub fn cancel(cx: &mut Cx) -> Button {
    button("cancel-review", moru_frame::words::CLOSE.say(cx))
        .on_click(cx.listener(|screen, _, _, cx| screen.choose_again(cx)))
}
