//! Things that can be set, on one plate: at the left what it is and what changing it is good for, at the right what changes
//! it, and under both what is wrong with it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    relative,
};

use crate::{
    button::Button,
    choice::{side, sides},
    color::Colors,
    icon::{Icon, icon},
    mark::Mood,
    page::{Room, is_short},
    text::{Type, text},
    touch::{Click, Touch, click, pressable},
};

pub struct Setting {
    mark: Option<AnyElement>,
    title: SharedString,
    whose: Option<AnyElement>,
    what_for: Option<SharedString>,
    control: Option<AnyElement>,
    is_wide: bool,
    below: Vec<AnyElement>,
    lines: Vec<AnyElement>,
    mood: Mood,
}

/// One thing that can be set.
pub fn setting(title: impl Into<SharedString>) -> Setting {
    Setting {
        mark: None,
        title: title.into(),
        whose: None,
        what_for: None,
        control: None,
        is_wide: false,
        below: Vec::new(),
        lines: Vec::new(),
        mood: Mood::Plain,
    }
}

impl Setting {
    /// Before its name: a face, or a sign.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }
    /// Behind its name: whether it goes for more than what is looked at.
    pub fn whose(mut self, whose: impl IntoElement) -> Self {
        self.whose = Some(whose.into_any_element());
        self
    }
    /// In one line, what gets better when somebody changes it.
    pub fn what_for(mut self, words: impl Into<SharedString>) -> Self {
        self.what_for = Some(words.into());
        self
    }
    /// At the right end.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
    /// The same for a field, which takes a good part of the row.
    pub fn field(mut self, field: impl IntoElement) -> Self {
        self.is_wide = true;
        self.control(field)
    }
    /// Under both, as wide as the plate.
    pub fn below(mut self, below: impl IntoElement) -> Self {
        self.below.push(below.into_any_element());
        self
    }
    /// In a row of its own after it, as wide as the plate: what belongs to it one by one.
    pub fn line(mut self, line: impl IntoElement) -> Self {
        self.lines.push(line.into_any_element());
        self
    }
    /// How it is, which its ground shows.
    pub fn mood(mut self, mood: Mood) -> Self {
        self.mood = mood;
        self
    }

    fn draw(
        self,
        is_first: bool,
        is_last: bool,
        in_drawer: bool,
        window: &Window,
        cx: &App,
    ) -> Div {
        let p = cx.colors();
        let is_short = is_short(window);
        let (least, ends) = match (in_drawer, is_short) {
            (true, _) => (56., 11.),
            (false, true) => (49., 7.),
            (false, false) => (60., 11.),
        };
        let note = match is_short {
            true => Type::of(13., 430, 18.),
            false => Type::of(14., 430, 20.),
        };
        let (sides, gap) = match in_drawer || Room::of(window).is_compact() {
            true => (14., 11.),
            false => (17., 18.),
        };
        let about = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(match (self.mark, self.whose) {
                (None, None) => text(self.title)
                    .style(Type::ROW)
                    .wrap()
                    .color(p.fg)
                    .into_any_element(),
                (mark, whose) => div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(if mark.is_some() { 9. } else { 8. }))
                    .children(mark)
                    .child(text(self.title).style(Type::ROW).color(p.fg))
                    .children(whose)
                    .into_any_element(),
            })
            .children(
                self.what_for
                    .map(|words| text(words).style(note).wrap().color(p.fg_2)),
            );
        let is_wide = self.is_wide;
        let control = self.control.map(|control| match is_wide {
            true => div().w(relative(0.43)).min_w(px(180.)).child(control),
            false => div().flex_none().child(control),
        });
        let lines = self.lines.into_iter().map(|line| {
            div()
                .flex()
                .flex_col()
                .justify_center()
                .min_h(px(45.))
                .px(px(sides))
                .py(px(5.))
                .border_t_1()
                .border_color(p.line)
                .child(line)
        });
        // What the row has at the least is there for its first line, and what stands below comes on top of it.
        let head = least - ends * 2.;
        div()
            .flex()
            .flex_col()
            .when(self.mood != Mood::Plain, |row| row.bg(self.mood.ground(p)))
            .when(!is_first, |row| row.border_t_1().border_color(p.line))
            .when(is_first, |row| row.rounded_t(px(9.)))
            .when(is_last, |row| row.rounded_b(px(9.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .px(px(sides))
                    .py(px(ends))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(gap))
                            .min_h(px(head))
                            .child(about)
                            .children(control),
                    )
                    .children(self.below),
            )
            .children(lines)
    }
}

/// Under each other on one plate, with a line between them.
#[derive(IntoElement)]
pub struct Settings {
    all: Vec<Setting>,
    in_drawer: bool,
}

pub fn settings(all: Vec<Setting>) -> Settings {
    Settings {
        all,
        in_drawer: false,
    }
}

impl Settings {
    /// In a drawer, which is as narrow in a large window as in a small one, and as roomy.
    pub fn in_drawer(mut self) -> Self {
        self.in_drawer = true;
        self
    }
}

impl RenderOnce for Settings {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let last = self.all.len().saturating_sub(1);
        let rows = self.all.into_iter().enumerate();
        let rows: Vec<_> = rows
            .map(|(ix, one)| one.draw(ix == 0, ix == last, self.in_drawer, window, cx))
            .collect();
        let p = cx.colors();
        div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .children(rows)
    }
}

/// A plate that is only its first line until that is pressed: what most people never need.
#[derive(IntoElement)]
pub struct Unfolding {
    id: ElementId,
    title: SharedString,
    what_for: SharedString,
    is_open: bool,
    all: Vec<Setting>,
    click: Option<Click>,
}

pub fn unfolding(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    what_for: impl Into<SharedString>,
    is_open: bool,
) -> Unfolding {
    Unfolding {
        id: id.into(),
        title: title.into(),
        what_for: what_for.into(),
        is_open,
        all: Vec::new(),
        click: None,
    }
}

impl Unfolding {
    /// What is in it, for when it is open.
    pub fn settings(mut self, all: Vec<Setting>) -> Self {
        self.all = all;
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

impl RenderOnce for Unfolding {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_open = self.is_open && !self.all.is_empty();
        let last = self.all.len().saturating_sub(1);
        let rows: Vec<_> = match is_open {
            true => self
                .all
                .into_iter()
                .enumerate()
                .map(|(ix, one)| one.draw(false, ix == last, false, window, cx))
                .collect(),
            false => Vec::new(),
        };
        let touch = Touch::on(self.id.clone(), window, cx);
        let (ends, size, height) = match is_short(window) {
            true => (7., 13., 18.),
            false => (11., 14., 20.),
        };
        let sides = if Room::of(window).is_compact() {
            14.
        } else {
            17.
        };
        let mark = if self.is_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        let p = cx.colors();
        let head = pressable(self.id, self.title.clone(), &touch, cx)
            .aria_expanded(self.is_open)
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(18.))
            .min_h(px(if is_short(window) { 49. } else { 62. }))
            .px(px(sides))
            .py(px(ends))
            .rounded_t(px(9.))
            .when(!is_open, |head| head.rounded_b(px(9.)))
            .bg(touch.shade(p.surface, p.surface_2))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(text(self.title).style(Type::ROW).wrap().color(p.fg))
                    .child(
                        text(self.what_for)
                            .style(Type::of(size, 430, height))
                            .wrap()
                            .color(p.fg_2),
                    ),
            )
            .child(icon(mark, 18., p.fg_2))
            .children(touch.ring_inside(9., cx))
            .when_some(self.click, |head, click| {
                head.on_click(move |event, window, cx| click(event, window, cx))
            });
        div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .child(head)
            .children(rows)
    }
}

/// Over plates that belong together, and how many things they are about.
pub fn heading(title: impl Into<SharedString>, count: Option<usize>, cx: &App) -> Div {
    let style = Type::of(16., 640, 24.);
    let muted = cx.colors().fg_muted;
    div()
        .flex()
        .items_baseline()
        .gap(px(9.))
        .mt(px(10.))
        // What it stands over comes closer than the gap between two plates.
        .mb(px(-5.))
        .child(text(title).style(style))
        .children(count.map(|count| {
            text(count.to_string())
                .style(Type::of(14., 450, 20.))
                .tabular()
                .color(muted)
        }))
}

/// What is wrong, in a line of its own, with what puts it right.
pub fn trouble(mood: Mood, words: SharedString, help: Option<Button>, cx: &App) -> Div {
    let color = mood.color(cx.colors());
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(7.))
                .child(icon(Icon::Alert, 16., color))
                .child(
                    div().flex_1().min_w_0().child(
                        text(words)
                            .style(Type::of(14., 500, 20.))
                            .wrap()
                            .color(color),
                    ),
                ),
        )
        .children(help)
}

/// One of a few, side by side.
pub fn one_of<Choice: Copy + PartialEq + 'static>(
    id: &'static str,
    choices: Vec<(Choice, SharedString)>,
    chosen: Choice,
    choose: impl Fn(Choice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let choose = Rc::new(choose);
    let choices = choices.into_iter().enumerate();
    let choices = choices
        .map(|(ix, (choice, words))| {
            let choose = choose.clone();
            side((id, ix), words, choice == chosen, false)
                .on_click(move |_, window, cx| choose(choice, window, cx))
        })
        .collect();
    sides(choices, cx)
}
