//! What more than one screen shows, made of the ground's own pieces.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{Colors, Icon, Type, game_chip, icon, picture, text};

use crate::words;

/// The small picture of a pack, or the first letters of its name.
pub fn emblem(name: &str, icon: Option<&SharedString>, size: f32, cx: &App) -> AnyElement {
    if let Some(path) = icon {
        return picture(path.clone())
            .round(6.)
            .size(px(size))
            .flex_none()
            .into_any_element();
    }
    let words = name.split(|letter: char| !letter.is_alphanumeric());
    let first = words.filter_map(|word| word.chars().next()).take(2);
    let letters: String = first.flat_map(char::to_uppercase).collect();
    let p = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(6.))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line)
        .child(text(letters).style(Type::of(13., 700, 16.)).color(p.cream))
        .into_any_element()
}

/// 「자세히」: the raw reason of something that went wrong, folded until it is asked for, `.c-log-details`.
pub fn log(
    id: impl Into<ElementId>,
    reason: SharedString,
    open: bool,
    turn: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let id = id.into();
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .mt(px(8.))
        .child(
            div().flex().child(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .on_click(turn)
                    .child(icon(
                        if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        11.,
                        p.fg_muted,
                    ))
                    .child(
                        text(words::DETAILS.say(cx))
                            .style(Type::NOTE)
                            .semibold()
                            .color(p.fg_muted),
                    ),
            ),
        )
        .when(open, |log| {
            log.child(
                div()
                    .mt(px(8.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(6.))
                    .bg(p.bg_deep)
                    .border_1()
                    .border_color(p.line_soft)
                    .overflow_hidden()
                    .child(text(reason).style(Type::KEY).leading(1.5).color(p.fg_2)),
            )
        })
}

/// One figure among [`stats`], `.c-stat-cell`.
pub struct Stat {
    label: SharedString,
    figure: SharedString,
    size: f32,
    color: Option<Hsla>,
}

pub fn stat(label: SharedString, figure: impl Into<SharedString>) -> Stat {
    Stat {
        label,
        figure: figure.into(),
        size: Type::FIGURE.size,
        color: None,
    }
}

impl Stat {
    pub fn sized(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    pub fn colored(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

/// Figures side by side with a hairline between them, so many to a line.
pub fn stats(stats: Vec<Stat>, columns: usize, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let lines = stats.len().div_ceil(columns);
    let mut stats = stats.into_iter().enumerate();
    let line = |at: usize| {
        let cells: Vec<_> = stats.by_ref().take(columns).collect();
        div()
            .flex()
            .gap(px(1.))
            .children(cells.into_iter().map(|(ix, stat)| {
                let (first, last) = (ix % columns == 0, ix % columns + 1 == columns);
                let round = |here: bool| if here { px(9.) } else { px(0.) };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.))
                    .min_w_0()
                    .px(px(14.))
                    .py(px(11.))
                    .bg(p.surface)
                    .rounded_tl(round(at == 0 && first))
                    .rounded_tr(round(at == 0 && last))
                    .rounded_bl(round(at + 1 == lines && first))
                    .rounded_br(round(at + 1 == lines && last))
                    .child(text(stat.label).style(Type::NOTE).color(p.fg_muted))
                    .child(
                        text(stat.figure)
                            .style(Type::FIGURE)
                            .size(stat.size)
                            .color(stat.color.unwrap_or(p.fg)),
                    )
            }))
    };
    div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(px(1.))
        .rounded(px(10.))
        .bg(p.line_soft)
        .border_1()
        .border_color(p.line_soft)
        .children((0..lines).map(line).collect::<Vec<_>>())
}

/// `before → after`, as the words stand in the game. `better` is false once a correction was taken back.
pub fn change(
    before: impl Into<SharedString>,
    after: Option<impl Into<SharedString>>,
    better: bool,
    cx: &App,
) -> Div {
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(5.))
        .child(game_chip(before, false));
    match after {
        Some(after) => line
            .child(text("→").style(Type::NOTE).color(cx.colors().fg_subtle))
            .child(game_chip(after, better)),
        None => line,
    }
}
