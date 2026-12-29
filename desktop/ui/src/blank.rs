//! What stands where there is nothing yet, where something went wrong and while something is read: what it is, what is still
//! all right, and the one thing to do about it.

use gpui::{
    App, Div, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    button::{Button, button},
    color::Colors,
    icon::{Icon, icon},
    mark::Mood,
    page::is_short,
    text::{Text, Type, text},
    waits::waits,
};

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// The only thing on a page.
    Page,
    /// Where a list would be that has nothing in it.
    Middle,
    /// Over other things that go on.
    Line,
}

#[derive(IntoElement)]
pub struct Blank {
    id: ElementId,
    sign: Option<Icon>,
    mood: Mood,
    shape: Shape,
    title: SharedString,
    says: Option<SharedString>,
    adds: Option<SharedString>,
    actions: Vec<Button>,
    cause: Option<Cause>,
}

struct Cause {
    label: SharedString,
    words: SharedString,
    is_raw: bool,
}

fn new(id: ElementId, sign: Option<Icon>, mood: Mood, title: SharedString) -> Blank {
    Blank {
        id,
        sign,
        mood,
        shape: Shape::Page,
        title,
        says: None,
        adds: None,
        actions: Vec::new(),
        cause: None,
    }
}

/// There is nothing here yet.
pub fn blank(id: impl Into<ElementId>, sign: Icon, title: impl Into<SharedString>) -> Blank {
    new(id.into(), Some(sign), Mood::Cream, title.into())
}

/// Something went wrong.
pub fn stuck(id: impl Into<ElementId>, sign: Icon, title: impl Into<SharedString>) -> Blank {
    new(id.into(), Some(sign), Mood::Warn, title.into())
}

/// Something is being read, and nothing of it is there to show.
pub fn reading(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Blank {
    let blank = new(id.into(), None, Mood::Cream, title.into());
    Blank {
        shape: Shape::Middle,
        ..blank
    }
}

impl Blank {
    /// What is still all right, or what one could do here.
    pub fn says(mut self, words: impl Into<SharedString>) -> Self {
        self.says = Some(words.into());
        self
    }
    /// A small line more.
    pub fn adds(mut self, words: impl Into<SharedString>) -> Self {
        self.adds = Some(words.into());
        self
    }
    /// The first is what there is to do; a second one is another way.
    pub fn action(mut self, button: Button) -> Self {
        self.actions.push(button);
        self
    }
    /// Why, behind a word that unfolds it.
    pub fn cause(mut self, label: impl Into<SharedString>, words: impl Into<SharedString>) -> Self {
        self.cause = Some(Cause {
            label: label.into(),
            words: words.into(),
            is_raw: false,
        });
        self
    }
    /// The same as a program or a server said it.
    pub fn raw_cause(
        mut self,
        label: impl Into<SharedString>,
        words: impl Into<SharedString>,
    ) -> Self {
        self = self.cause(label, words);
        if let Some(cause) = &mut self.cause {
            cause.is_raw = true;
        }
        self
    }
    /// In the middle of where a list would be.
    pub fn in_middle(mut self) -> Self {
        self.shape = Shape::Middle;
        self
    }
    /// One line over what goes on without it.
    pub fn in_line(mut self) -> Self {
        self.shape = Shape::Line;
        self
    }

    fn page(self, folds: Folds, window: &Window, cx: &App) -> Div {
        let short = is_short(window);
        let p = cx.colors();
        let is_middle = self.shape == Shape::Middle;
        let is_reading = self.sign.is_none();
        let title = match (is_middle, short) {
            (true, _) => Type::of(21., 650, 30.),
            (false, true) => Type::of(24., 690, 31.),
            (false, false) => Type::of(28., 690, 37.),
        };
        let words = |words: Text| match is_middle {
            true => words.centered(),
            false => words,
        };
        let sign = match self.sign {
            Some(sign) => icon(sign, 35., self.mood.color(p)).into_any_element(),
            None => div()
                .flex()
                .items_center()
                .h(px(28.))
                .child(waits((self.id, "waits")))
                .into_any_element(),
        };
        let height = 43.;
        let actions = self
            .actions
            .into_iter()
            .map(|button| button.tall(height).roomy());
        div()
            .flex()
            .flex_col()
            .when(is_middle, |blank| {
                blank.items_center().max_w(px(620.)).mx_auto().w_full()
            })
            .child(div().flex().child(sign))
            .child(
                div()
                    .mt(px(if is_reading { 11. } else { 18. }))
                    .child(words(
                        text(self.title)
                            .style(Type {
                                tracking: -0.02,
                                ..title
                            })
                            .balanced()
                            .color(p.fg),
                    )),
            )
            .children(self.says.map(|says| {
                div().mt(px(7.)).child(words(
                    text(says)
                        .style(Type::of(15., 400, 23.))
                        .wrap()
                        .color(p.fg_2),
                ))
            }))
            .children(self.adds.map(|adds| {
                div()
                    .mt(px(6.))
                    .child(words(text(adds).style(Type::SMALL).wrap().color(p.fg_2)))
            }))
            .when(actions.len() > 0, |blank| {
                blank.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .mt(px(match (is_reading, is_middle) {
                            (true, _) => 27.,
                            (false, true) => 18.,
                            (false, false) => 24.,
                        }))
                        .children(actions),
                )
            })
            .when_some(folds.handle, |blank, handle| {
                blank.child(div().flex().ml(px(-6.)).mt(px(12.)).child(handle))
            })
            .children(folds.inside)
    }

    fn line(self, folds: Folds, cx: &App) -> Div {
        let p = cx.colors();
        div()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .bg(self.mood.ground(p))
            .border_1()
            .border_color(p.line_strong)
            .px(px(16.))
            .py(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(13.))
                    .children(
                        self.sign
                            .map(|sign| icon(sign, 22., self.mood.color(p)).into_any_element()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                text(self.title)
                                    .style(Type::of(17., 690, 24.))
                                    .balanced()
                                    .color(p.fg),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_x(px(8.))
                                    .children(self.says.map(|says| {
                                        text(says)
                                            .style(Type::of(14., 400, 23.))
                                            .wrap()
                                            .color(p.fg_2)
                                    }))
                                    .children(folds.handle),
                            ),
                    )
                    .children(self.actions),
            )
            .children(folds.inside)
    }
}

/// The word that unfolds a cause, and the cause while it is unfolded.
struct Folds {
    handle: Option<Button>,
    inside: Option<Div>,
}

impl Folds {
    fn of(id: &ElementId, cause: Option<Cause>, window: &mut Window, cx: &mut App) -> Self {
        let Some(cause) = cause else {
            return Self {
                handle: None,
                inside: None,
            };
        };
        let id = ElementId::from((id.clone(), "cause"));
        let open = window.use_keyed_state(ElementId::from((id.clone(), "open")), cx, |_, _| false);
        let is_open = *open.read(cx);
        let sign = if is_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        let handle = button(id, cause.label)
            .link()
            .after(sign)
            .on(is_open)
            .on_click(move |_, _, cx| {
                open.update(cx, |open, cx| {
                    *open = !*open;
                    cx.notify();
                })
            });
        let p = cx.colors();
        let inside = is_open.then(|| {
            let words = text(cause.words).style(Type::of(14., 400, 22.));
            let words = match cause.is_raw {
                true => words.style(Type::KEY),
                false => words,
            };
            div()
                .mt(px(8.))
                .px(px(13.))
                .py(px(10.))
                .rounded(px(6.))
                .bg(p.surface)
                .child(words.wrap().color(p.fg_2))
        });
        Self {
            handle: Some(handle),
            inside,
        }
    }
}

impl RenderOnce for Blank {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let folds = Folds::of(&self.id, self.cause.take(), window, cx);
        match self.shape {
            Shape::Line => self.line(folds, cx),
            Shape::Page | Shape::Middle => self.page(folds, window, cx),
        }
    }
}
