//! What a form of two columns is made of: at the left what can be set, at the right what comes of it.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, prelude::FluentBuilder, px,
};

use crate::{
    button::Button,
    choice::{checkbox, toggled},
    choose::ring,
    color::{Colors, clear},
    page::{Breadth, Margins, Room},
    sticky::sticky,
    text::{Type, text},
    touch::{Click, Touch, click},
};

/// The two columns: how far they are apart, what the right one takes of the room for both, and the least it is wide.
struct Columns {
    gap: f32,
    share: f32,
    least: f32,
}

impl Columns {
    fn of(room: Room) -> Self {
        match room.is_compact() {
            true => Self {
                gap: 12.,
                share: 1. / 2.63,
                least: 274.,
            },
            false => Self {
                gap: 18.,
                share: 1. / 2.7,
                least: 325.,
            },
        }
    }
}

/// The button is in sight in a small window, too.
#[derive(IntoElement)]
pub struct Form {
    parts: Vec<AnyElement>,
    outcome: AnyElement,
    breadth: Option<Breadth>,
}

/// What is set comes as children; `outcome` stays in sight while they scroll by.
pub fn form(outcome: impl IntoElement) -> Form {
    Form {
        parts: Vec::new(),
        outcome: outcome.into_any_element(),
        breadth: None,
    }
}

impl Form {
    /// The same as of the page it stands on.
    pub fn broad(mut self, breadth: Breadth) -> Self {
        self.breadth = Some(breadth);
        self
    }
}

impl ParentElement for Form {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Form {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let room = Room::of(window);
        let Columns { gap, share, least } = Columns::of(room);
        let (all, gap) = match self.breadth.and_then(|breadth| breadth.of(window)) {
            Some((_, width)) => (width, 24.),
            None => (Margins::page(room).width(window).into(), gap),
        };
        let width = ((all - gap) * share).max(least);
        let parts = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(14.))
            .children(self.parts);
        div()
            .flex()
            .gap(px(gap))
            .child(parts)
            .child(sticky(gap, self.outcome).w(px(width)).flex_none())
    }
}

/// A box with a name, for what belongs together.
#[derive(IntoElement)]
pub struct Boxed {
    title: Option<SharedString>,
    beside: Option<AnyElement>,
    parts: Vec<AnyElement>,
}

pub fn boxed() -> Boxed {
    Boxed {
        title: None,
        beside: None,
        parts: Vec::new(),
    }
}

impl Boxed {
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
    /// At the other end of its name.
    pub fn beside(mut self, beside: impl IntoElement) -> Self {
        self.beside = Some(beside.into_any_element());
        self
    }
}

impl ParentElement for Boxed {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

/// What a box and a part of one are called.
pub fn box_title(title: impl Into<SharedString>) -> impl IntoElement {
    let title = text(title).style(Type {
        tracking: -0.025,
        ..Type::of(17., 640, 24.)
    });
    title.wrap()
}

impl RenderOnce for Boxed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.colors();
        let pad = if Room::of(window).is_compact() {
            13.
        } else {
            16.
        };
        div()
            .flex()
            .flex_col()
            .p(px(pad))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .rounded(px(8.))
            .children(self.title.map(|title| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(box_title(title))
                    .children(self.beside)
            }))
            .children(self.parts)
    }
}

/// What will come of a form, with its button last.
#[derive(IntoElement)]
pub struct Outcome {
    title: SharedString,
    parts: Vec<AnyElement>,
}

pub fn outcome(title: impl Into<SharedString>) -> Outcome {
    Outcome {
        title: title.into(),
        parts: Vec::new(),
    }
}

impl ParentElement for Outcome {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Outcome {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut parts = self.parts;
        let last = parts.pop();
        boxed()
            .title(self.title)
            .children(parts)
            .children(last.map(|last| div().mt(px(14.)).child(last)))
    }
}

/// One line of [`facts`].
pub struct Fact {
    name: SharedString,
    value: SharedString,
    color: Option<Hsla>,
}

pub fn fact(name: impl Into<SharedString>, value: impl Into<SharedString>) -> Fact {
    Fact {
        name: name.into(),
        value: value.into(),
        color: None,
    }
}

impl Fact {
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

/// What things are called at the left, and what they are at the right.
#[derive(IntoElement)]
pub struct Facts(Vec<Fact>);

pub fn facts(facts: Vec<Fact>) -> Facts {
    Facts(facts)
}

impl RenderOnce for Facts {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.colors();
        let words = |words: SharedString, weight| text(words).style(Type::of(14., weight, 22.));
        let lines = self.0.into_iter().map(|fact| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .min_h(px(41.))
                .py(px(8.))
                .border_b_1()
                .border_color(p.line)
                .child(div().flex_none().child(words(fact.name, 400).color(p.fg_2)))
                .child(
                    div().min_w_0().child(
                        words(fact.value, 580)
                            .tabular()
                            .wrap()
                            .end()
                            .color(fact.color.unwrap_or(p.fg)),
                    ),
                )
        });
        div().flex().flex_col().children(lines)
    }
}

/// A button on a page with two columns that isn't what the page is for.
pub fn page_button(button: Button, window: &Window) -> Button {
    match Room::of(window).is_compact() {
        true => button.small().sides(8.),
        false => button.in_row(),
    }
    .tall(32.)
}

/// The one that a page with two columns is for, at the end of what comes of it.
pub fn page_main(button: Button, window: &Window) -> Button {
    let button = button.large().wide();
    match Room::of(window).is_compact() {
        true => button.lettering(13.),
        false => button,
    }
}

/// How many there are, behind what they are called.
pub fn how_many(count: impl Into<SharedString>, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(p.surface_2)
        .child(
            text(count)
                .style(Type::of(13., 500, 18.))
                .tabular()
                .color(p.fg_2),
        )
}

/// One of several things of which any number can be chosen.
#[derive(IntoElement)]
pub struct Tick {
    id: ElementId,
    name: SharedString,
    note: Option<SharedString>,
    /// The room at its sides, for one that is a line of a list.
    sides: Option<f32>,
    on: bool,
    click: Option<Click>,
}

/// It has a frame of its own, so that it can stand beside others.
pub fn tick(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool) -> Tick {
    Tick {
        id: id.into(),
        name: name.into(),
        note: None,
        sides: None,
        on,
        click: None,
    }
}

impl Tick {
    /// How high one is that is a line.
    pub const LINE: f32 = 43.;

    /// At its far end.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
    /// A line of a list, as wide as that, with so much room at its sides.
    pub fn line(mut self, sides: f32) -> Self {
        self.sides = Some(sides);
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

impl RenderOnce for Tick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let radius = if self.sides.is_some() { 4. } else { 6. };
        let tick = div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .gap(px(7.))
            .map(|tick| match self.sides {
                Some(sides) => tick
                    .w_full()
                    .h(px(Self::LINE))
                    .px(px(sides))
                    .border_b_1()
                    .border_color(p.line_soft)
                    .bg(touch.shade(clear(), p.surface_2)),
                None => tick
                    .flex_none()
                    .px(px(9.))
                    .py(px(6.))
                    .rounded(px(radius))
                    .border_1()
                    .border_color(touch.shade(p.line_strong, p.fg_muted)),
            })
            .child(checkbox("box", self.name.clone(), self.on).bold().still())
            .child(
                div().min_w_0().child(
                    text(self.name.clone())
                        .style(Type::of(14., 550, 22.))
                        .ellipsis()
                        .color(p.fg),
                ),
            )
            .children(self.note.map(|note| {
                div().flex_none().ml_auto().child(
                    text(note)
                        .style(Type::of(13., 500, 18.))
                        .tabular()
                        .color(p.fg_muted),
                )
            }))
            .children(touch.ring(radius, cx));
        touch
            .follow(tick, self.name, Role::CheckBox, self.click, cx)
            .aria_toggled(toggled(self.on))
    }
}

/// One of two or more ways to do the same.
#[derive(IntoElement)]
pub struct Way {
    id: ElementId,
    title: SharedString,
    mark: Option<AnyElement>,
    note: Option<SharedString>,
    on: bool,
    click: Option<Click>,
}

pub fn way(id: impl Into<ElementId>, title: impl Into<SharedString>, on: bool) -> Way {
    Way {
        id: id.into(),
        title: title.into(),
        mark: None,
        note: None,
        on,
        click: None,
    }
}

impl Way {
    /// At the right end of the title.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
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

impl RenderOnce for Way {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let (ground, edge) = match self.on {
            true => (p.sage_soft, p.sage),
            false => (
                touch.shade(p.surface, p.surface_2),
                touch.shade(p.line, p.line_strong),
            ),
        };
        let card = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .min_w_0()
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(8.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .child(ring(self.on, false, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div().min_w_0().child(
                                    text(self.title.clone())
                                        .style(Type::of(15., 660, 24.))
                                        .wrap()
                                        .color(p.fg),
                                ),
                            )
                            .children(self.mark),
                    )
                    .children(self.note.map(|note| {
                        let note = text(note).style(Type::of(14., 450, 21.));
                        note.tabular().wrap().color(p.fg_2)
                    })),
            )
            .children(touch.ring(8., cx));
        touch
            .follow(card, self.title, Role::RadioButton, self.click, cx)
            .aria_selected(self.on)
    }
}

/// Beside each other, or `stacked` where there is no room for what they say.
pub fn ways(ways: Vec<Way>, stacked: bool) -> impl IntoElement {
    div()
        .flex()
        .when(stacked, |row| row.flex_col())
        .gap(px(12.))
        .children(ways)
}
