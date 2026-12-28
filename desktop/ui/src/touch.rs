//! What a pointer and the keyboard do to one element: hovered, held down, in focus. Everything that can be pressed
//! starts with [`Touch::on`].

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, Entity, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, canvas, div, prelude::FluentBuilder, px,
};

use crate::{
    color::{Colors, mix},
    motion::{Curve, FAST, Moving, PRESS, RELEASE},
};

pub(crate) type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct State {
    over: Moving,
    down: Moving,
    focus: FocusHandle,
    /// Whether it had the focus in the last frame.
    was_focused: bool,
    /// Whether it was given the focus when it came.
    was_first: bool,
    #[cfg(feature = "shots")]
    drawn: u64,
}

/// An element's state for this frame.
pub struct Touch {
    state: Entity<State>,
    /// From 0, away from it, to 1, over it.
    pub over: f32,
    /// From 0 to 1, held down.
    pub down: f32,
    /// Whether the focus came by keyboard and wants its ring.
    pub ringed: bool,
    /// Whether that is new, and it should be brought into sight.
    arrived: bool,
    /// Whether the tab key stops at it.
    stops: bool,
}

impl Touch {
    pub fn on(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Self {
        let id = id.into();
        #[cfg(feature = "shots")]
        let name = id.clone();
        let state = window.use_keyed_state(id, cx, |_, cx| State {
            over: Moving::at(0., FAST, Curve::Ease),
            down: Moving::at(0., PRESS, Curve::Out),
            focus: cx.focus_handle(),
            was_focused: false,
            was_first: false,
            #[cfg(feature = "shots")]
            drawn: 0,
        });
        #[cfg(feature = "shots")]
        state.update(cx, |state, _| {
            crate::mistakes::control(&name, &mut state.drawn)
        });
        let read = state.read(cx);
        let focused = read.focus.is_focused(window);
        let ringed = focused && window.last_input_was_keyboard();
        let arrived = ringed && !read.was_focused;
        let (over, down) = (read.over.frame(window, cx), read.down.frame(window, cx));
        if read.was_focused != focused {
            state.update(cx, |state, _| state.was_focused = focused);
        }
        Self {
            state,
            over,
            down,
            ringed,
            arrived,
            stops: true,
        }
    }

    /// The tab key passes it by.
    pub fn passed(mut self) -> Self {
        self.stops = false;
        self
    }

    /// Has the focus from when it comes: Enter does this before anybody has gone anywhere.
    pub fn come_first(&self, window: &mut Window, cx: &mut App) {
        let focus = self.state.update(cx, |state, _| {
            (!std::mem::replace(&mut state.was_first, true)).then(|| state.focus.clone())
        });
        if let Some(focus) = focus {
            // Not before this frame is there, as what isn't on the screen can't have the keyboard.
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
    }

    /// Whether it has the focus, however that came.
    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.state.read(cx).focus.is_focused(window)
    }

    /// Whether it or something in it has the focus.
    pub fn holds_focus(&self, window: &Window, cx: &App) -> bool {
        self.state.read(cx).focus.contains_focused(window, cx)
    }

    /// A colour between how the element is alone and how it is under the pointer.
    pub fn shade(&self, alone: Hsla, over: Hsla) -> Hsla {
        mix(over, self.over, alone)
    }

    /// How large a pressed element is drawn: 1 down to 0.98, in steps, as each size of a letter is a picture of its own.
    pub fn squeeze(&self) -> f32 {
        1. - (self.down * 2.).round() / 100.
    }

    /// Follows the pointer and takes the focus; `click` comes from the mouse as well as from Enter and the space bar.
    pub fn follow(
        &self,
        element: Stateful<Div>,
        name: SharedString,
        role: Role,
        click: Option<Click>,
        cx: &App,
    ) -> Stateful<Div> {
        let (hover, press, release, lost) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        let element = element
            .when(self.arrived, |element| element.child(in_sight()))
            .role(role)
            .aria_label(name)
            .track_focus(&self.state.read(cx).focus.clone().tab_stop(self.stops))
            .cursor_pointer()
            .on_hover(move |over, _, cx| {
                turn(&hover, |state, cx| state.over.go(f32::from(*over), cx), cx)
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                turn(&press, |state, cx| state.down.go_in(1., PRESS, cx), cx)
            })
            // Before the click, which stops here: nobody would hear of the release after it.
            .capture_any_mouse_up(move |_, _, cx| {
                turn(&release, |state, cx| state.down.go_in(0., RELEASE, cx), cx)
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                turn(&lost, |state, cx| state.down.go_in(0., RELEASE, cx), cx)
            });
        match click {
            Some(click) => element.on_click(move |event, window, cx| {
                cx.stop_propagation();
                click(event, window, cx);
            }),
            None => element,
        }
    }

    /// The ring around what the keyboard is on: 2 px, 2 px away from it.
    pub fn ring(&self, radius: f32, cx: &App) -> Option<impl IntoElement + use<>> {
        self.ring_at(-5., radius + 4., cx)
    }

    /// The same on the inside, for a row between others, which has no room around it.
    pub fn ring_inside(&self, radius: f32, cx: &App) -> Option<impl IntoElement + use<>> {
        self.ring_at(1., (radius - 1.).max(0.), cx)
    }

    fn ring_at(&self, inset: f32, radius: f32, cx: &App) -> Option<Div> {
        self.ringed.then(|| {
            div()
                .absolute()
                .inset(px(inset))
                .border_2()
                .border_color(cx.colors().cream)
                .rounded(px(radius))
        })
    }
}

/// As a part of something, it has what scrolls around it bring that into sight.
pub(crate) fn in_sight() -> impl IntoElement {
    canvas(
        |bounds, window, _| window.request_autoscroll(bounds),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn turn(state: &Entity<State>, change: impl FnOnce(&mut State, &App), cx: &mut App) {
    state.update(cx, |state, cx| {
        change(state, cx);
        cx.notify();
    });
}

/// What a click does, for elements that are built and thrown away with every frame.
pub(crate) fn click(
    handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Click> {
    Some(Rc::new(handler))
}

/// Lets something small on top of what can be pressed too be pressed by itself.
pub(crate) struct Press {
    pub id: ElementId,
    pub click: Click,
    /// The tab key stops at it.
    pub stops: bool,
}

impl Press {
    /// `face` gets how much it is under the pointer, from 0 to 1.
    pub fn on(
        self,
        name: SharedString,
        radius: f32,
        window: &mut Window,
        cx: &mut App,
        face: impl FnOnce(f32, &App) -> Div,
    ) -> Stateful<Div> {
        let touch = Touch::on(self.id.clone(), window, cx);
        let touch = if self.stops { touch } else { touch.passed() };
        let click = self.click;
        pressable(self.id, name, &touch, cx)
            .relative()
            .flex_none()
            .child(face(touch.over, cx))
            .children(touch.ring(radius, cx))
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                click(event, window, cx);
            })
    }
}

/// An element that stands for nothing by itself but can be pressed: a row, a card, a thumbnail.
pub fn pressable(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    touch: &Touch,
    cx: &App,
) -> Stateful<Div> {
    touch.follow(div().id(id), name.into(), Role::Button, None, cx)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Modifiers, Render, TestAppContext, point};

    use super::*;
    use crate::color::Tone;

    struct Pressed(Option<Entity<State>>);

    impl Render for Pressed {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let touch = Touch::on("go", window, cx);
            self.0 = Some(touch.state.clone());
            pressable("go", "Go", &touch, cx)
                .on_click(|_, _, cx| cx.stop_propagation())
                .size(px(40.))
        }
    }

    #[gpui::test]
    fn it_comes_up_again_after_its_click(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(Tone::Dark, cx).unwrap());
        let (view, mut cx) = cx.add_window_view(|_, _| Pressed(None));
        let state = view.read_with(&cx, |view, _| view.0.clone()).unwrap();
        let (at, none) = (point(px(20.), px(20.)), Modifiers::none());
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        assert_eq!(state.read_with(&cx, |state, _| state.down.target()), 1.);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        assert_eq!(state.read_with(&cx, |state, _| state.down.target()), 0.);
    }
}
