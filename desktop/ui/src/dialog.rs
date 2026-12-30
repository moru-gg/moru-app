//! A question in a small window over everything else, which has to be answered before anything goes on. Whoever shows it
//! darkens what lies behind and puts it in the middle.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, prelude::FluentBuilder, px, relative,
};

use crate::{
    button::{Button, icon_button},
    color::Colors,
    drawer::covers,
    hold::{Hold, Leave, Leaving},
    icon::Icon,
    motion::appearing,
    text::{Type, text},
};

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    width: f32,
    parts: Vec<AnyElement>,
    answers: Vec<Button>,
    close: Option<(SharedString, Leaving)>,
    escape: Option<Leaving>,
    is_laid_out: bool,
    is_snug: bool,
}

/// `title` is what it asks.
pub fn dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Dialog {
    Dialog {
        id: id.into(),
        title: title.into(),
        width: 480.,
        parts: Vec::new(),
        answers: Vec::new(),
        close: None,
        escape: None,
        is_laid_out: false,
        is_snug: false,
    }
}

impl Dialog {
    /// What has to be known to answer it, each time in a paragraph of its own.
    pub fn says(mut self, words: impl Into<SharedString>) -> Self {
        let words = text(words).style(Type::of(15., 400, 24.)).wrap();
        self.parts.push(words.into_any_element());
        self
    }
    /// For more in it than a question.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    /// For more than a few sentences: the parts in it bring the room between them along.
    pub fn laid_out(mut self) -> Self {
        self.is_laid_out = true;
        self
    }
    /// With little room around everything, for a lot in a low window.
    pub fn snug(mut self, is_snug: bool) -> Self {
        self.is_snug = is_snug;
        self
    }
    /// One after the other from the left. The keyboard is on the one that comes `first`, or else on the primary one.
    pub fn answer(mut self, button: Button) -> Self {
        self.answers.push(button);
        self
    }
    /// What Escape does, and the cross, which a screen reader calls `name`.
    pub fn on_close(
        mut self,
        name: impl Into<SharedString>,
        handler: impl Fn(&Leave, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.close = Some((name.into(), Rc::new(handler)));
        self
    }
    /// What Escape does in one without a cross.
    pub fn on_escape(mut self, handler: impl Fn(&Leave, &mut Window, &mut App) + 'static) -> Self {
        self.escape = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hold = Hold::on(&self.id, window, cx);
        hold.update(cx, |hold, cx| hold.follow(true, true, None, window, cx));
        let place = hold.read(cx).place.clone();
        let seen = appearing(self.id.clone(), window, cx);
        let says_first = self.answers.iter().any(Button::is_first);
        let answers: Vec<_> = self
            .answers
            .into_iter()
            .map(|button| {
                let button = match !says_first && button.is_primary() {
                    true => button.first(),
                    false => button,
                };
                button.tall(42.)
            })
            .collect();
        let (above, gap) = match (self.is_snug, self.is_laid_out) {
            (true, _) => (9., 0.),
            (false, true) => (16., 0.),
            (false, false) => (10., 8.),
        };
        let (ends, sides, below) = match self.is_snug {
            true => (16., 20., 9.),
            false => (26., 26., 26.),
        };
        let p = cx.colors();
        let close = self.close.as_ref().map(|(_, close)| close.clone());
        let escape = self.escape.or(close);
        let cross = self.close.map(|(name, close)| {
            icon_button("close", Icon::X, name)
                .on_click(move |_, window, cx| close(&Leave, window, cx))
        });
        div()
            .id(self.id)
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .track_focus(&place)
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    if let Some(close) = &escape {
                        close(&Leave, window, cx);
                    }
                    // What lies behind is out of reach for it, too.
                    cx.stop_propagation();
                }
            })
            .relative()
            .flex()
            .flex_col()
            .w(px(self.width))
            .max_w(relative(0.94))
            .px(px(sides))
            .py(px(ends))
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_strong)
            .opacity(seen)
            .occlude()
            .children(covers())
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div().flex_1().min_w_0().child(
                            text(self.title)
                                .style(Type {
                                    tracking: -0.02,
                                    ..Type::of(22., 680, 30.)
                                })
                                .balanced()
                                .color(p.fg),
                        ),
                    )
                    .children(
                        cross.map(|cross| div().flex_none().mt(px(-3.)).mr(px(-5.)).child(cross)),
                    ),
            )
            .when(!self.parts.is_empty(), |dialog| {
                dialog.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(gap))
                        .mt(px(above))
                        .text_color(p.fg_2)
                        .children(self.parts),
                )
            })
            .when(!answers.is_empty(), |dialog| {
                dialog.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap(px(10.))
                        .mt(px(below))
                        .children(answers),
                )
            })
    }
}

type Build = dyn Fn(&mut Window, &mut App) -> Dialog;

/// A dialog as a view of its own, for whoever has only the words and what the answers do.
pub struct Asking {
    build: Box<Build>,
}

/// `build` is asked for it with every frame, so that what it says is as things are then.
pub fn asking(
    cx: &mut App,
    build: impl Fn(&mut Window, &mut App) -> Dialog + 'static,
) -> Entity<Asking> {
    cx.new(|_| Asking {
        build: Box::new(build),
    })
}

impl Render for Asking {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.build)(window, cx)
    }
}
