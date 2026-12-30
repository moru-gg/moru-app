//! What only says something: pills, dots, progress, notices, plates.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px, relative,
};

use crate::{
    color::{Colors, Palette, mix},
    icon::{Icon, icon},
    text::{Text, Type, text},
    touch::Press,
};

/// What a mark means; its colours follow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    #[default]
    Plain,
    Good,
    Cream,
    Warn,
    Danger,
    Info,
}

impl Mood {
    /// The colour of text and icons.
    pub fn color(self, p: &Palette) -> Hsla {
        match self {
            Self::Plain => p.fg_2,
            Self::Good => p.ok,
            Self::Cream => p.cream,
            Self::Warn => p.warn,
            Self::Danger => p.danger,
            Self::Info => p.info,
        }
    }

    pub fn ground(self, p: &Palette) -> Hsla {
        match self {
            Self::Plain => p.surface_2,
            Self::Good => p.sage_soft,
            Self::Cream => p.cream_soft,
            Self::Warn => p.warn_soft,
            Self::Danger => p.danger_soft,
            Self::Info => p.info_soft,
        }
    }

    fn edge(self, p: &Palette) -> Hsla {
        match self {
            Self::Plain | Self::Cream => p.line,
            Self::Good => p.notice_ok,
            Self::Warn => p.notice_warn,
            Self::Danger => p.notice_danger,
            Self::Info => p.notice_info,
        }
    }
}

/// `.pill`
#[derive(IntoElement)]
pub struct Pill {
    label: SharedString,
    mood: Mood,
    icon: Option<Icon>,
    color: Option<Hsla>,
    pad: (f32, f32),
    size: f32,
    press: Option<Press>,
}

pub fn pill(label: impl Into<SharedString>, mood: Mood) -> Pill {
    Pill {
        label: label.into(),
        mood,
        icon: None,
        color: None,
        pad: (8., 2.),
        size: Type::NOTE.size,
        press: None,
    }
}

impl Pill {
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn pad(mut self, sides: f32, ends: f32) -> Self {
        self.pad = (sides, ends);
        self
    }
    /// Letters of another size than most have.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    /// It leads to more of what it says.
    pub fn on_click(
        mut self,
        id: impl Into<ElementId>,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.press = Some(Press {
            id: id.into(),
            click: Rc::new(click),
            stops: true,
        });
        self
    }
}

impl RenderOnce for Pill {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let press = self.press.take();
        let (name, leads) = (self.label.clone(), press.is_some());
        let face = move |over: f32, cx: &App| {
            let p = cx.colors();
            let color = self.color.unwrap_or_else(|| self.mood.color(p));
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.))
                .px(px(self.pad.0))
                .py(px(self.pad.1))
                .rounded(px(6.))
                .bg(mix(color, over * 0.16, self.mood.ground(p)))
                .children(self.icon.map(|mark| icon(mark, 12., color)))
                .child(
                    text(self.label)
                        .style(Type {
                            size: self.size,
                            weight: 600,
                            leading: 1.4,
                            tabular: true,
                            ..Type::NOTE
                        })
                        .color(color),
                )
                .when(leads, |pill| {
                    pill.child(icon(Icon::ChevronRight, 12., color))
                })
        };
        match press {
            Some(press) => press.on(name, 6., window, cx, face).into_any_element(),
            None => face(0., cx).into_any_element(),
        }
    }
}

/// `.dot`
pub fn dot(color: Hsla) -> Div {
    div().flex_none().size(px(7.)).rounded_full().bg(color)
}

/// `.c-prog`: how far something is, from 0 to 1.
pub fn progress(done: f32, color: Hsla, cx: &App) -> Div {
    div().h(px(4.)).rounded_full().bg(cx.colors().line).child(
        div()
            .h_full()
            .w(relative(done.clamp(0., 1.)))
            .rounded_full()
            .bg(color),
    )
}

/// `.plate`: a surface with a hairline around it.
pub fn plate(cx: &App) -> Div {
    let p = cx.colors();
    div()
        .bg(p.surface)
        .border_1()
        .border_color(p.line_soft)
        .rounded(px(10.))
}

/// `.c-notice`: something happened, is happening or went wrong.
#[derive(IntoElement)]
pub struct Notice {
    mood: Mood,
    body: Vec<AnyElement>,
    action: Option<AnyElement>,
    centered: bool,
    pad: (f32, f32),
}

pub fn notice(mood: Mood) -> Notice {
    Notice {
        mood,
        body: Vec::new(),
        action: None,
        centered: false,
        pad: (16., 12.),
    }
}

impl Notice {
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
    /// For a small window, where every line counts.
    pub fn tight(mut self) -> Self {
        self.pad = (12., 8.);
        self
    }
}

impl ParentElement for Notice {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.colors();
        div()
            .flex()
            .items_start()
            .when(self.centered, |notice| notice.items_center())
            .justify_between()
            .gap(px(14.))
            .px(px(self.pad.0))
            .py(px(self.pad.1))
            .rounded(px(10.))
            .border_1()
            .border_color(self.mood.edge(p))
            .bg(self.mood.ground(p))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .children(self.body),
            )
            .children(self.action)
    }
}

/// `.c-diff-chip`: words as they stand in the game.
pub fn game_chip(words: impl Into<SharedString>, better: bool) -> Div {
    let (color, edge) = match better {
        true => (
            crate::color::hex(0xcde8a2),
            Some(crate::color::hexa(0xa6c875, 0.35)),
        ),
        false => (crate::color::hex(0xf0eee6), None),
    };
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(crate::color::hex(0x141316))
        .when_some(edge, |chip, edge| chip.border_1().border_color(edge))
        .child(game_words(words).color(color).wrap())
}

fn game_words(words: impl Into<SharedString>) -> Text {
    text(words).style(Type::GAME)
}
