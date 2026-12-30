//! A page with one thing on it: the way back, a question or what has become of something, and under it what is done about
//! that, halfway down the window.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, IntoElement, ParentElement, RenderOnce,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    color::Colors,
    icon::{Icon, icon},
    motion::{Turn, turning},
    page::{is_short, scroll},
    text::{Text, Type, text},
    touch::{Click, Touch, click, pressable},
};

#[derive(IntoElement)]
pub struct Single {
    id: ElementId,
    handle: ScrollHandle,
    most: f32,
    turn: Option<Turn>,
    parts: Vec<AnyElement>,
}

/// As wide as a question. Where several of them follow each other each needs an id of its own.
pub fn single(id: impl Into<ElementId>, handle: &ScrollHandle) -> Single {
    Single {
        id: id.into(),
        handle: handle.clone(),
        most: 620.,
        turn: None,
        parts: Vec::new(),
    }
}

impl Single {
    /// At most this wide, for what needs another width than a question does.
    pub fn most(mut self, most: f32) -> Self {
        self.most = most;
        self
    }
    /// Comes from the side it lies on.
    pub fn turned(mut self, turn: Turn) -> Self {
        self.turn = Some(turn);
        self
    }
}

impl ParentElement for Single {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Single {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (top, bottom) = if is_short(window) {
            (15., 22.)
        } else {
            (32., 56.)
        };
        let (seen, aside) = match self.turn {
            Some(turn) => turning(self.id.clone(), turn, window, cx),
            None => (1., px(0.)),
        };
        const SIDES: f32 = 32.;
        scroll(self.id, &self.handle).child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .w_full()
                .min_h_full()
                .max_w(px(self.most + SIDES * 2.))
                .mx_auto()
                .px(px(SIDES))
                .pt(px(top))
                .pb(px(bottom))
                .child(
                    div()
                        .relative()
                        .left(aside)
                        .opacity(seen)
                        .flex()
                        .flex_col()
                        .children(self.parts),
                ),
        )
    }
}

/// What a page asks, or what has become of what was done.
pub fn question(words: impl Into<SharedString>, window: &Window) -> Text {
    let style = match is_short(window) {
        true => Type {
            tracking: Type::DISPLAY.tracking,
            ..Type::of(28., 720, 36.)
        },
        false => Type::DISPLAY,
    };
    text(words).style(style).tabular().balanced()
}

/// What has to be known to answer a question, under it.
pub fn saying(words: impl Into<SharedString>, window: &Window, cx: &App) -> Div {
    let (above, line) = if is_short(window) {
        (4., 22.)
    } else {
        (7., 24.)
    };
    div().mt(px(above)).child(
        text(words)
            .style(Type::of(15., 400, line))
            .tabular()
            .wrap()
            .color(cx.colors().fg_2),
    )
}

/// The way back, which is what the page is about: an arrow, its picture and its name.
#[derive(IntoElement)]
pub struct Crumb {
    id: ElementId,
    name: SharedString,
    mark: Option<AnyElement>,
    height: Option<f32>,
    note: Option<SharedString>,
    beside: Option<AnyElement>,
    click: Option<Click>,
}

pub fn crumb(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Crumb {
    Crumb {
        id: id.into(),
        name: name.into(),
        mark: None,
        height: None,
        note: None,
        beside: None,
        click: None,
    }
}

impl Crumb {
    /// Its picture, 28 px wide and high.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }
    /// As high as a picture that is larger than that.
    pub fn tall(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    /// Behind the name: which version it is, or where something goes.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
    /// At the other end of the line.
    pub fn beside(mut self, beside: impl IntoElement) -> Self {
        self.beside = Some(beside.into_any_element());
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = click(handler);
        self
    }
}

impl RenderOnce for Crumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let (height, below) = if is_short(window) {
            (32., 10.)
        } else {
            (36., 20.)
        };
        let height = self.height.unwrap_or(height);
        let p = cx.colors();
        let color = touch.shade(p.fg_2, p.fg);
        let ground = touch.shade(p.surface_2.opacity(0.), p.surface_2);
        let click = self.click;
        let back =
            pressable(self.id, self.name.clone(), &touch, cx)
                .relative()
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(9.))
                .h(px(height))
                .ml(px(-5.))
                .pr(px(8.))
                .rounded(px(6.))
                .bg(ground)
                .child(div().flex_none().ml(px(4.)).mr(px(3.)).child(icon(
                    Icon::ArrowLeft,
                    19.,
                    color,
                )))
                .children(self.mark.map(|mark| div().flex_none().child(mark)))
                .child(
                    div().min_w_0().child(
                        text(self.name)
                            .style(Type::of(15., 550, 22.))
                            .ellipsis()
                            .color(color),
                    ),
                )
                .children(self.note.map(|note| {
                    div().flex_none().child(
                        text(note)
                            .style(Type::of(13., 500, 18.))
                            .tabular()
                            .color(p.fg_muted),
                    )
                }))
                .children(touch.ring(6., cx))
                .on_click(move |event, window, cx| {
                    if let Some(click) = &click {
                        click(event, window, cx)
                    }
                });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .mb(px(below))
            .child(back)
            .children(self.beside.map(|beside| div().flex_none().child(beside)))
    }
}
