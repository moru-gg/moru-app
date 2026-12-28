//! A number that goes up and down one by one, for one where a slider would be too coarse.

use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, KeyBinding, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role, actions, div,
    prelude::FluentBuilder, px,
};

use crate::{
    color::Colors,
    icon::{Icon, icon},
    text::{Type, text},
    touch::Touch,
};

actions!(stepper, [Less, More, MuchLess, MuchMore, Least, Most]);

const CONTEXT: &str = "Stepper";
/// What page up and page down come to.
const MUCH: u32 = 10;

pub(crate) fn init(cx: &mut App) {
    let on = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", Less, on),
        KeyBinding::new("left", Less, on),
        KeyBinding::new("up", More, on),
        KeyBinding::new("right", More, on),
        KeyBinding::new("pagedown", MuchLess, on),
        KeyBinding::new("pageup", MuchMore, on),
        KeyBinding::new("home", Least, on),
        KeyBinding::new("end", Most, on),
    ]);
}

type Change = Rc<dyn Fn(u32, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    name: SharedString,
    value: u32,
    ends: (u32, u32),
    change: Option<Change>,
}

/// From the first of `ends` to the second; `name` is what a screen reader says.
pub fn stepper(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: u32,
    ends: (u32, u32),
) -> Stepper {
    Stepper {
        id: id.into(),
        name: name.into(),
        value,
        ends,
        change: None,
    }
}

impl Stepper {
    /// Called with the number it is to have. Without this it only shows one.
    pub fn on_change(mut self, change: impl Fn(u32, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            name,
            value,
            ends: (least, most),
            change,
        } = self;
        let touch = Touch::on(id.clone(), window, cx);
        let stands = change.is_none();
        let to = |wanted: u32| {
            let (change, wanted) = (change.clone(), wanted.clamp(least, most));
            move |window: &mut Window, cx: &mut App| {
                if let Some(change) = change.as_ref().filter(|_| wanted != value) {
                    change(wanted, window, cx)
                }
            }
        };
        let (less, more) = (value.saturating_sub(1), value.saturating_add(1));
        let p = cx.colors();
        let (over, on, off) = (p.surface_2, p.fg_2, p.fg_faint);
        // The keys do the same, so that the tab key stops here once.
        let end = |id: &'static str, mark: Icon, stuck: bool, wanted: u32| {
            let press = to(wanted);
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(32.))
                .h_full()
                .rounded(px(5.))
                .child(icon(mark, 13., if stuck { off } else { on }))
                .when(!stuck, |end| {
                    end.cursor_pointer()
                        .hover(move |end| end.bg(over))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            press(window, cx)
                        })
                })
        };
        let element = div()
            .id(id)
            .key_context(CONTEXT)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(34.))
            .rounded(px(6.))
            .bg(p.bg_deep)
            .border_1()
            .border_color(p.line_strong)
            .when(stands, |stepper| stepper.opacity(0.48))
            .child(end("less", Icon::Minus, stands || value <= least, less))
            .child(
                div().flex().justify_center().min_w(px(28.)).child(
                    text(value.to_string())
                        .style(Type::of(14., 550, 20.))
                        .tabular(),
                ),
            )
            .child(end("more", Icon::Plus, stands || value >= most, more))
            .children(touch.ring(6., cx));
        let press = |wanted: u32| {
            let press = to(wanted);
            move |window: &mut Window, cx: &mut App| press(window, cx)
        };
        let [less, more, much_less, much_more, to_least, to_most] = [
            less,
            more,
            value.saturating_sub(MUCH),
            value.saturating_add(MUCH),
            least,
            most,
        ]
        .map(press);
        touch
            .follow(element, name, Role::SpinButton, None, cx)
            .cursor_default()
            .on_action(move |_: &Less, window, cx| less(window, cx))
            .on_action(move |_: &More, window, cx| more(window, cx))
            .on_action(move |_: &MuchLess, window, cx| much_less(window, cx))
            .on_action(move |_: &MuchMore, window, cx| much_more(window, cx))
            .on_action(move |_: &Least, window, cx| to_least(window, cx))
            .on_action(move |_: &Most, window, cx| to_most(window, cx))
            .aria_numeric_value(value.into())
            .aria_min_numeric_value(least.into())
            .aria_max_numeric_value(most.into())
            .aria_numeric_value_step(1.)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::color::Tone;

    struct Shows(Rc<Cell<u32>>);

    impl Render for Shows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (number, view) = (self.0.clone(), cx.entity());
            div().size_full().child(
                stepper("at-once", "At once", number.get(), (1, 32)).on_change(move |to, _, cx| {
                    number.set(to);
                    view.update(cx, |_, cx| cx.notify())
                }),
            )
        }
    }

    #[gpui::test]
    fn the_keys_go_up_and_down_and_stop_at_the_ends(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(Tone::Dark, cx).unwrap());
        let number = Rc::new(Cell::new(15));
        let shown = number.clone();
        let (_, mut cx) = cx.add_window_view(|_, _| Shows(shown));
        cx.update(|window, cx| window.focus_next(cx));
        let mut press = |keys: &str| {
            for key in keys.split(' ') {
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
            }
            number.get()
        };
        assert_eq!(press("up up down"), 16);
        assert_eq!(press("pageup pageup"), 32);
        assert_eq!(press("up"), 32);
        assert_eq!(press("home down"), 1);
    }
}
