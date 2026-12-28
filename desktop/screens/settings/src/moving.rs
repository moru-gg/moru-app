//! Lies over everything while the folder with the packs is on its way.

use gpui::{
    Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div, prelude::FluentBuilder, px, relative,
};
use moru_frame::Desk;
use moru_ui::{Colors, Family, Type, button, dialog, text};

use crate::{
    data::{Act, Source},
    words,
};

pub struct Moves {
    desk: Entity<Desk<dyn Source>>,
    focus: FocusHandle,
    _watch: Subscription,
}

impl Moves {
    pub fn new(desk: Entity<Desk<dyn Source>>, cx: &mut Context<Self>) -> Self {
        let watch = cx.observe(&desk, |_, _, cx| cx.notify());
        Self {
            desk,
            focus: cx.focus_handle(),
            _watch: watch,
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(Act::StopMoving))
        });
    }
}

impl Focusable for Moves {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Moves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = self.desk.read(cx).settings();
        let moving = known.files.moving.as_ref();
        let done = moving.and_then(|moving| moving.done);
        let to = moving.map(|moving| {
            let style = Type {
                family: Family::Mono,
                ..Type::of(15., 400, 24.)
            };
            text(moving.to.clone()).style(style).ellipsis()
        });
        let stop = cx.listener(|moves, _: &gpui::ClickEvent, _, cx| moves.stop(cx));
        // To leave it is to stop it: until it is through nothing else can be done.
        let leave = cx.weak_entity();
        let p = cx.colors();
        let bar = div().flex_1().h(px(8.)).rounded_full().bg(p.line).child(
            div()
                .h_full()
                .w(relative(f32::from(done.unwrap_or_default()) / 100.))
                .rounded_full()
                .bg(p.sage),
        );
        let far = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .py(px(8.))
            .child(bar)
            .when_some(done, |far, done| {
                let done = text(format!("{done}%")).style(Type::of(15., 640, 24.));
                far.child(done.tabular().color(p.fg))
            });
        let place = div().track_focus(&self.focus).w_full().flex();
        place.justify_center().child(
            dialog("moves", words::MOVING.say(cx))
                .children(to)
                .child(far)
                .says(words::MOVING_IS.say(cx))
                .answer(button("stop-moving", words::STOP.say(cx)).on_click(stop))
                .on_close(words::STOP.say(cx), move |_, _, cx| {
                    leave.update(cx, |moves, cx| moves.stop(cx)).ok();
                }),
        )
    }
}
