//! What is chosen from: chips, the switch between kinds, tabs, the small two-way switch, toggles and checkboxes.

use gpui::{
    App, ClickEvent, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};

use crate::{
    color::{Colors, clear, mix},
    icon::{Icon, icon},
    motion::{Curve, Moving, SNAP},
    page::{Room, is_short},
    text::{Text, Type, text},
    touch::{Click, Touch, click},
};

macro_rules! clickable {
    ($name:ident) => {
        impl $name {
            pub fn on_click(
                mut self,
                handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
            ) -> Self {
                self.click = click(handler);
                self
            }
        }
    };
}

/// A filter that is on or off, `.c-chip`.
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    count: Option<SharedString>,
    note: Option<SharedString>,
    on: bool,
    icon: Option<Icon>,
    mark: Option<Hsla>,
    click: Option<Click>,
}

pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Chip {
    Chip {
        id: id.into(),
        label: label.into(),
        count: None,
        note: None,
        on,
        icon: None,
        mark: None,
        click: None,
    }
}

impl Chip {
    pub fn icon(mut self, icon: Option<Icon>) -> Self {
        self.icon = icon;
        self
    }
    /// The colour of its icon, where that means something by itself.
    pub fn mark(mut self, color: Hsla) -> Self {
        self.mark = Some(color);
        self
    }
    /// How many there are of it, set as the label is.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }
    /// Something small and pale behind the label.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }
}
clickable!(Chip);

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let over = touch.over > 0.;
        let (ground, edge, color) = match (self.on, over) {
            (true, _) => (p.cream_soft, p.cream, p.cream),
            (false, true) => (p.surface_2, p.line_soft, p.fg),
            (false, false) => (p.surface, p.line_soft, p.fg_muted),
        };
        let words = |words: SharedString| {
            text(words)
                .style(Type::NOTE)
                .tabular()
                .weight(if self.on { 600 } else { 500 })
                .color(color)
        };
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .h(px(30.))
            .px(px(10.))
            .rounded(px(6.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .children(
                self.icon
                    .map(|mark| icon(mark, 13., self.mark.unwrap_or(color))),
            )
            .child(words(self.label.clone()))
            .children(self.count.map(words))
            .children(self.note.map(|note| {
                text(note)
                    .style(Type::SMALL)
                    .tabular()
                    .weight(if self.on { 600 } else { 500 })
                    .color(p.fg_muted)
            }))
            .children(touch.ring(6., cx));
        touch
            .follow(element, self.label, Role::Button, self.click, cx)
            .aria_toggled(toggled(self.on))
    }
}

pub(crate) fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

/// One of the kinds side by side in a [`switch`], `.c-kind-tab`.
#[derive(IntoElement)]
pub struct SwitchTab {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    count: SharedString,
    on: bool,
    click: Option<Click>,
}

pub fn switch_tab(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
    count: usize,
    on: bool,
) -> SwitchTab {
    SwitchTab {
        id: id.into(),
        icon,
        label: label.into(),
        count: count.to_string().into(),
        on,
        click: None,
    }
}
clickable!(SwitchTab);

impl RenderOnce for SwitchTab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let color = if self.on || touch.over > 0. {
            p.fg
        } else {
            p.fg_muted
        };
        let style = Type {
            weight: if self.on { 600 } else { 500 },
            tabular: true,
            ..Type::NOTE
        };
        // The space between the word and its number is one of the line's own gaps.
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(30.))
            .px(px(11.))
            .rounded(px(6.))
            .when(self.on, |element| element.bg(p.surface_2))
            .child(icon(self.icon, 14., color))
            .child(text(self.label.clone()).style(style).color(color))
            .child(text(self.count).style(style).color(p.fg_muted))
            .children(touch.ring(6., cx));
        touch
            .follow(element, self.label, Role::Tab, self.click, cx)
            .aria_selected(self.on)
    }
}

/// What holds the kinds, `.c-kind-tabs`.
pub fn switch(tabs: Vec<SwitchTab>, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line_soft)
        .children(tabs)
}

/// A tab with a line under it, `.c-tab`.
#[derive(IntoElement)]
pub struct Tab {
    id: ElementId,
    label: SharedString,
    note: Option<gpui::AnyElement>,
    /// How much of its end has nothing in it yet.
    empty: Pixels,
    on: bool,
    tight: bool,
    disabled: bool,
    click: Option<Click>,
}

/// Between the word of a tab and what stands behind it.
const BESIDE: Pixels = px(8.);

pub fn tab(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Tab {
    Tab {
        id: id.into(),
        label: label.into(),
        note: None,
        empty: px(0.),
        on,
        tight: false,
        disabled: false,
        click: None,
    }
}

fn number(count: usize) -> Text {
    let words = text(count.to_string());
    words.style(Type::NOTE).tabular().weight(500)
}

impl Tab {
    /// Closer to its neighbours where there is little room, for a language with longer words.
    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }
    /// What it leads to isn't there yet. The one that is open stays readable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// What stands behind the word: a number, a pill.
    pub fn note(mut self, note: impl IntoElement) -> Self {
        self.note = Some(note.into_any_element());
        self
    }
    /// How many there are.
    pub fn count(self, count: usize, cx: &App) -> Self {
        self.note(number(count).color(cx.colors().fg_muted))
    }
    /// The same where nobody has known that from the start. The place for it is there before it, so that the next tab stays
    /// where it is.
    pub fn counted_later(mut self, count: Option<usize>, window: &Window, cx: &App) -> Self {
        let place = number(100).width(window);
        let count = count.map(number);
        self.empty = match &count {
            Some(count) => (place - count.width(window)).max(px(0.)),
            None => place + BESIDE,
        };
        let count = count.map(|count| count.color(cx.colors().fg_muted));
        self.note(div().min_w(place).children(count))
    }
}
clickable!(Tab);

impl RenderOnce for Tab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let color = if self.on || (touch.over > 0. && !self.disabled) {
            p.fg
        } else {
            p.fg_muted
        };
        let sides = match Room::of(window).is_compact() {
            true if self.tight => 6.,
            true => 8.,
            false => 11.,
        };
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(BESIDE)
            .h(px(if is_short(window) { 36. } else { 38. }))
            .px(px(sides))
            .child(
                text(self.label.clone())
                    .style(Type::of(13., if self.on { 650 } else { 510 }, 22.))
                    .color(color),
            )
            .children(self.note)
            .when(self.on, |element| {
                element.child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .right(px(8.) + self.empty)
                        .bottom_0()
                        .h(px(2.))
                        .rounded(px(2.))
                        .bg(p.cream),
                )
            })
            .children(touch.ring(4., cx));
        let element = match self.disabled {
            true => element
                .role(Role::Tab)
                .aria_label(self.label)
                .aria_disabled(true),
            false => touch.follow(element, self.label, Role::Tab, self.click, cx),
        };
        element.aria_selected(self.on)
    }
}

/// One side of the small switch over a picture, `.c-seg button`.
#[derive(IntoElement)]
pub struct Side {
    id: ElementId,
    label: SharedString,
    count: Option<SharedString>,
    room_for: Option<SharedString>,
    on: bool,
    good: bool,
    click: Option<Click>,
}

/// `good`: green while it is on, as what has been put right.
pub fn side(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    good: bool,
) -> Side {
    Side {
        id: id.into(),
        label: label.into(),
        count: None,
        room_for: None,
        on,
        good,
        click: None,
    }
}
clickable!(Side);

impl Side {
    /// How many there are of it, behind the word.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }
    /// Never narrower than with these words, which may come later.
    pub fn room_for(mut self, words: impl Into<SharedString>) -> Self {
        self.room_for = Some(words.into());
        self
    }
}

impl RenderOnce for Side {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let (ground, color) = match (self.on, self.good) {
            (true, true) => (p.sage_soft, p.ok),
            (true, false) => (p.surface_3, p.fg),
            (false, _) => (clear(), p.fg_muted),
        };
        let sides = if Room::of(window).is_compact() {
            7.
        } else {
            10.
        };
        let style = Type::of(14., if self.on { 640 } else { 500 }, 20.);
        let room = self.room_for.map(|words| {
            let words = text(words).style(style).tabular();
            words.width(window) + px(2. * sides)
        });
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .when_some(room, |element, room| element.min_w(room))
            .h(px(27.))
            .px(px(sides))
            .gap(px(6.))
            .rounded(px(4.))
            .bg(ground)
            .child(text(self.label.clone()).style(style).tabular().color(color))
            .children(
                self.count
                    .map(|count| text(count).style(style).tabular().color(p.fg_muted)),
            )
            .children(touch.ring(4., cx));
        touch
            .follow(element, self.label, Role::Tab, self.click, cx)
            .aria_selected(self.on)
    }
}

pub fn sides(sides: Vec<Side>, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_none()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(6.))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line_soft)
        .children(sides)
}

/// A switch, `.toggle`.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    name: SharedString,
    on: bool,
    says: Option<SharedString>,
    small: bool,
    still: bool,
    click: Option<Click>,
}

/// `name` is what a screen reader says.
pub fn toggle(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool) -> Toggle {
    Toggle {
        id: id.into(),
        name: name.into(),
        on,
        says: None,
        small: false,
        still: false,
        click: None,
    }
}

impl Toggle {
    /// How it stands, in a word that is on it.
    pub fn says(mut self, word: impl Into<SharedString>) -> Self {
        self.says = Some(word.into());
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// Only shows whether something is on, as a part of what is pressed for it.
    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }
}
clickable!(Toggle);

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let on = f32::from(self.on);
        let slide =
            window.use_keyed_state(ElementId::from((self.id.clone(), "knob")), cx, |_, _| {
                Moving::at(on, SNAP, Curve::Out)
            });
        if slide.read(cx).target() != on {
            slide.update(cx, |slide, cx| slide.go(on, cx));
        }
        let along = slide.read(cx).frame(window, cx);
        let p = cx.colors();
        let (width, height, knob) = match (&self.says, self.small) {
            (Some(_), _) => (63., 27., 13.),
            (None, true) => (28., 16., 12.),
            (None, false) => (36., 20., 16.),
        };
        let element = div()
            .id(self.id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded_full();
        // The one with a word has an edge, and what is in it begins within that.
        let edges = if self.says.is_some() { 2. } else { 0. };
        let knob_at = |side: f32| {
            div()
                .absolute()
                .top(px((height - edges - knob) / 2.))
                .left(px(side + (width - edges - knob - side * 2.) * along))
                .size(px(knob))
                .rounded_full()
        };
        let element = match self.says {
            // The word keeps to the side the knob has left.
            Some(word) => {
                let color = if self.on { p.ok } else { p.fg_2 };
                element
                    .bg(mix(p.sage_soft, along, p.bg_deep))
                    .border_1()
                    .border_color(mix(p.sage, along, p.line_strong))
                    .child(
                        knob_at(5.)
                            .bg(color)
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.on, |knob| knob.child(icon(Icon::Check, 9., p.on_sage))),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .px(px(6.))
                            .when(!self.on, |place| place.justify_end())
                            .child(text(word).style(Type::SMALL).medium().color(color)),
                    )
            }
            None => element
                .bg(mix(p.sage, along, p.line_strong))
                .child(knob_at(2.).bg(mix(p.on_sage, along, p.fg))),
        };
        if self.still {
            return element;
        }
        let element = element.children(touch.ring(height / 2., cx));
        touch
            .follow(element, self.name, Role::Switch, self.click, cx)
            .aria_toggled(toggled(self.on))
    }
}

/// A box with a tick in it, or without.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    name: SharedString,
    on: bool,
    mixed: bool,
    large: bool,
    small: bool,
    bold: bool,
    still: bool,
    click: Option<Click>,
}

/// `name` is what a screen reader says.
pub fn checkbox(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool) -> Checkbox {
    Checkbox {
        id: id.into(),
        name: name.into(),
        on,
        mixed: false,
        large: false,
        small: false,
        bold: false,
        still: false,
        click: None,
    }
}

impl Checkbox {
    /// Beside a line that is chosen as a whole, not in front of a row of a table.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
    /// Among small letters, as a part of a line of them.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// With an edge that is seen at once, where it is all that says that something can be chosen.
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    /// It stands for several, and only some of them are on.
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
    /// Only shows whether something is on, as a part of what is pressed for it.
    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }
}
clickable!(Checkbox);

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let (side, mark, edge) = match self.large {
            true => (18., 15., p.fg_muted),
            false if self.small => (15., 13., p.fg_muted),
            false if self.bold => (16., 13., p.fg_muted),
            false => (16., 13., p.line_strong),
        };
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(side))
            .rounded(px(4.))
            .map(|element| match self.on || self.mixed {
                true => {
                    let sign = if self.mixed { Icon::Minus } else { Icon::Check };
                    element.bg(p.cream).child(icon(sign, mark, p.on_cream))
                }
                false => element.border_1().border_color(touch.shade(edge, p.fg_2)),
            });
        if self.still {
            return element;
        }
        let element = element.children(touch.ring(4., cx));
        touch
            .follow(element, self.name, Role::CheckBox, self.click, cx)
            .aria_toggled(match self.mixed {
                true => Toggled::Mixed,
                false => toggled(self.on),
            })
    }
}
