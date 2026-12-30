//! A number between two others, on a bar that can be taken hold of, and under it the numbers one mostly wants.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, HitboxBehavior, InteractiveElement,
    IntoElement, KeyBinding, MouseButton, ParentElement, Pixels, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, actions, canvas, div, fill, point,
    prelude::FluentBuilder, px, quad, relative, size,
};

use crate::{
    color::{Colors, mix},
    page::is_short,
    text::{Type, text},
    touch::{Touch, pressable},
};

actions!(range, [Less, More, Least, Most]);

const CONTEXT: &str = "Range";

pub(crate) fn init(cx: &mut App) {
    let on = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Less, on),
        KeyBinding::new("down", Less, on),
        KeyBinding::new("right", More, on),
        KeyBinding::new("up", More, on),
        KeyBinding::new("home", Least, on),
        KeyBinding::new("end", Most, on),
    ]);
}

type Change = Rc<dyn Fn(u32, &mut Window, &mut App)>;

/// The numbers it can stand at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scale {
    least: u32,
    most: u32,
    step: u32,
}

impl Scale {
    fn at(self, along: f32) -> u32 {
        let steps = (self.most - self.least) / self.step;
        self.least + (along.clamp(0., 1.) * steps as f32).round() as u32 * self.step
    }

    fn along(self, value: u32) -> f32 {
        let value = value.clamp(self.least, self.most);
        (value - self.least) as f32 / (self.most - self.least).max(1) as f32
    }
}

#[derive(IntoElement)]
pub struct Range {
    id: ElementId,
    name: SharedString,
    value: u32,
    scale: Scale,
    wide: bool,
    enough: Option<u32>,
    by_itself: Option<(u32, u32)>,
    marks: Vec<(u32, SharedString)>,
    says: Option<(SharedString, SharedString)>,
    drag: Option<Change>,
    change: Option<Change>,
}

/// From `least` to `most` in steps of `step`; `name` is what a screen reader says.
pub fn range(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: u32,
    (least, most, step): (u32, u32, u32),
) -> Range {
    Range {
        id: id.into(),
        name: name.into(),
        value,
        scale: Scale {
            least,
            most: most.max(least),
            step: step.max(1),
        },
        wide: false,
        enough: None,
        by_itself: None,
        marks: Vec::new(),
        says: None,
        drag: None,
        change: None,
    }
}

impl Range {
    /// As wide as the room it is in.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    /// More than this is more than is good, which a line across the bar says.
    pub fn enough(mut self, enough: u32) -> Self {
        self.enough = Some(enough);
        self
    }
    /// Numbers under the bar that one press sets, each with what a screen reader says of it.
    pub fn marks(mut self, marks: Vec<(u32, SharedString)>) -> Self {
        self.marks = marks;
        self
    }
    /// Under those: what the line across the bar means, and how much there is in all.
    pub fn says(
        mut self,
        enough: impl Into<SharedString>,
        in_all: impl Into<SharedString>,
    ) -> Self {
        self.says = Some((enough.into(), in_all.into()));
        self
    }
    /// Nobody has set it: only the stretch is shown in which it comes to lie by itself. The first press sets it.
    pub fn by_itself(mut self, least: u32, most: u32) -> Self {
        self.by_itself = Some((least, most));
        self
    }
    /// Called with every number it comes to under the pointer, for what else shows it. The bar goes along by itself.
    pub fn on_drag(mut self, drag: impl Fn(u32, &mut Window, &mut App) + 'static) -> Self {
        self.drag = Some(Rc::new(drag));
        self
    }
    /// Called with the number it is let go of at, and with each that a key or a press on a mark brings it to.
    pub fn on_change(mut self, change: impl Fn(u32, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

const WIDTH: f32 = 160.;
const HEIGHT: f32 = 26.;
/// The thumb stands with its middle on its number, so half of it is beside the track at both ends.
const THUMB: f32 = 18.;
const TRACK: f32 = 8.;

/// Where the pointer has it.
struct Held(Option<u32>);

impl RenderOnce for Range {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            name,
            value,
            scale,
            wide,
            enough,
            by_itself,
            marks,
            says,
            drag,
            change,
        } = self;
        let touch = Touch::on(id.clone(), window, cx);
        let held =
            window.use_keyed_state(ElementId::from((id.clone(), "held")), cx, |_, _| Held(None));
        let dragged = held.read(cx).0;
        let value = dragged.unwrap_or(value);
        let by_itself = by_itself.filter(|_| dragged.is_none());
        let to = {
            let change = change.clone();
            move |wanted: u32, window: &mut Window, cx: &mut App| {
                let is_new = wanted != value || by_itself.is_some();
                if let Some(change) = change.as_ref().filter(|_| is_new) {
                    change(wanted, window, cx);
                }
            }
        };
        let step = |to_value: u32| {
            let to = to.clone();
            move |window: &mut Window, cx: &mut App| to(to_value, window, cx)
        };
        let (less, more) = (
            step(value.saturating_sub(scale.step).max(scale.least)),
            step((value + scale.step).min(scale.most)),
        );
        let (least, most) = (step(scale.least), step(scale.most));
        let on = |mark: u32| match by_itself {
            Some((least, most)) => mark == least || mark == most,
            None => mark == value,
        };
        let marks: Vec<_> = marks
            .into_iter()
            .map(|(mark, name)| {
                let press = Mark {
                    id: ElementId::from((id.clone(), format!("mark {mark}"))),
                    number: mark,
                    name,
                    along: scale.along(mark),
                    on: on(mark),
                };
                press.draw(step(mark), window, cx)
            })
            .collect();
        let under = says.map(|(means, in_all)| {
            under(
                means,
                in_all,
                enough.map_or(1., |enough| scale.along(enough)),
                cx,
            )
        });

        let p = cx.colors();
        let accent = mix(p.sage_strong, touch.over, p.sage);
        let (empty, edge, limit, around) = (p.bg_deep, p.line_strong, p.warn, p.surface);
        let slider = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let middle = bounds.top() + bounds.size.height / 2.;
                let track = Bounds {
                    origin: point(bounds.left() + px(THUMB / 2.), middle - px(TRACK / 2.)),
                    size: size(bounds.size.width - px(THUMB), px(TRACK)),
                };
                let place = |value: u32| track.left() + track.size.width * scale.along(value);
                let round = px(TRACK / 2.);
                window.paint_quad(quad(
                    track,
                    round,
                    empty,
                    px(1.),
                    edge,
                    gpui::BorderStyle::Solid,
                ));
                let (begins, ends) = match by_itself {
                    // A single number has to be seen as well.
                    Some((least, most)) if least == most => {
                        let half = px(TRACK / 2.);
                        (place(least) - half, place(most) + half)
                    }
                    Some((least, most)) => (place(least), place(most)),
                    None => (track.left(), place(value)),
                };
                let used = Bounds {
                    origin: point(begins, track.top()),
                    size: size((ends - begins).max(px(0.)), track.size.height),
                };
                window.paint_quad(fill(used, accent).corner_radii(round));
                if let Some(at) = enough.map(place) {
                    let line = Bounds {
                        origin: point(at - px(1.), middle - px(10.)),
                        size: size(px(2.), px(20.)),
                    };
                    window.paint_quad(fill(line, limit));
                }
                if by_itself.is_none() {
                    // A ring of its colour, one of the ground, and the knob itself.
                    for (side, color) in [(THUMB + 2., accent), (THUMB, around), (12., accent)] {
                        let knob = Bounds {
                            origin: point(place(value) - px(side / 2.), middle - px(side / 2.)),
                            size: size(px(side), px(side)),
                        };
                        window.paint_quad(fill(knob, color).corner_radii(px(side / 2.)));
                    }
                }

                // What it scrolls in may cover a part of it. Only while it is painted can that be asked.
                let at = move |x: Pixels| scale.at((x - track.left()) / track.size.width);
                let go = {
                    let held = held.clone();
                    move |x: Pixels, window: &mut Window, cx: &mut App| {
                        let to = Some(at(x));
                        if held.read(cx).0 == to {
                            return;
                        }
                        held.update(cx, |held, cx| {
                            held.0 = to;
                            cx.notify();
                        });
                        if let (Some(drag), Some(to)) = (&drag, to) {
                            drag(to, window, cx);
                        }
                    }
                };
                let press = go.clone();
                window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
                    let pressed = event.button == MouseButton::Left && hitbox.is_hovered(window);
                    if phase.bubble() && pressed {
                        press(event.position.x, window, cx);
                    }
                });
                let hold = held.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, window, cx| {
                    if hold.read(cx).0.is_some() {
                        go(event.position.x, window, cx);
                    }
                });
                window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, window, cx| {
                    let Some(to) = held.read(cx).0 else { return };
                    held.update(cx, |held, cx: &mut Context<Held>| {
                        held.0 = None;
                        cx.notify();
                    });
                    if let Some(change) = &change {
                        change(to, window, cx);
                    }
                });
            },
        )
        .size_full();
        let element = div()
            .id(id)
            .key_context(CONTEXT)
            .relative()
            .flex_none()
            .w_full()
            .h(px(HEIGHT))
            .on_action(move |_: &Less, window, cx| less(window, cx))
            .on_action(move |_: &More, window, cx| more(window, cx))
            .on_action(move |_: &Least, window, cx| least(window, cx))
            .on_action(move |_: &Most, window, cx| most(window, cx))
            .child(slider)
            .children(touch.ring(4., cx));
        let slider = touch
            .follow(element, name, Role::Slider, None, cx)
            .aria_numeric_value(value.into())
            .aria_min_numeric_value(scale.least.into())
            .aria_max_numeric_value(scale.most.into())
            .aria_numeric_value_step(scale.step.into());
        let high = if is_short(window) { 29. } else { 34. };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .map(|all| match wide {
                true => all.w_full(),
                false => all.w(px(WIDTH)),
            })
            .child(slider)
            .when(!marks.is_empty(), |all| {
                let marks = div()
                    .relative()
                    .h(px(high))
                    .mx(px(THUMB / 2.))
                    .children(marks);
                all.child(marks)
            })
            .children(under)
    }
}

/// One of the numbers under the bar.
struct Mark {
    id: ElementId,
    number: u32,
    name: SharedString,
    along: f32,
    on: bool,
}

impl Mark {
    fn draw(
        self,
        set: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        const WIDTH: f32 = 32.;
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let style = Type::of(14., if self.on { 730 } else { 450 }, 20.);
        let words = text(self.number.to_string()).style(style).tabular();
        let words = match self.on {
            true => words.underlined().color(p.ok),
            false => words.color(touch.shade(p.fg_2, p.fg)),
        };
        let line = div().absolute().top(px(-2.)).left(px(WIDTH / 2.));
        pressable(self.id, self.name, &touch, cx)
            .absolute()
            .left(relative(self.along))
            .ml(px(-WIDTH / 2.))
            .w(px(WIDTH))
            .h(px(29.))
            .pt(px(5.))
            .flex()
            .justify_center()
            .child(line.w(px(1.)).h(px(5.)).bg(p.fg_muted))
            .child(words)
            .children(touch.ring_inside(4., cx))
            .on_click(move |_, window, cx| set(window, cx))
            .into_any_element()
    }
}

/// `means` stands under the line across the bar, which is `along` it.
fn under(means: SharedString, in_all: SharedString, along: f32, cx: &App) -> Div {
    /// More than what it says is wide.
    const WIDTH: f32 = 300.;
    let p = cx.colors();
    let style = Type::of(13., 590, 19.);
    div()
        .relative()
        .h(px(19.))
        .mx(px(THUMB / 2.))
        .child(
            div()
                .absolute()
                .left(relative(along))
                .ml(px(-WIDTH / 2.))
                .w(px(WIDTH))
                .flex()
                .justify_center()
                .child(text(means).style(style).tabular().color(p.warn)),
        )
        .child(
            div()
                .absolute()
                .right_0()
                .child(text(in_all).style(Type::SMALL).tabular().color(p.fg_muted)),
        )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Modifiers, Render, TestAppContext};

    use super::*;
    use crate::color::Tone;

    /// The lower half of the bar lies under the edge of what it is in.
    struct Shows(Rc<Cell<u32>>);

    impl Render for Shows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (number, view) = (self.0.clone(), cx.entity());
            div()
                .w(px(WIDTH))
                .h(px(HEIGHT / 2.))
                .overflow_hidden()
                .child(
                    range("memory", "Memory", number.get(), (4, 16, 2)).on_change(
                        move |to, _, cx| {
                            number.set(to);
                            view.update(cx, |_, cx| cx.notify())
                        },
                    ),
                )
        }
    }

    #[gpui::test]
    fn a_mark_sets_its_number(cx: &mut TestAppContext) {
        struct Marked(Rc<Cell<u32>>);

        impl Render for Marked {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let number = self.0.clone();
                let marks = [4, 8, 16].map(|mark| (mark, SharedString::default()));
                let bar = range("memory", "Memory", number.get(), (4, 16, 1)).marks(marks.into());
                bar.on_change(move |to, _, _| number.set(to))
            }
        }
        cx.update(|cx| crate::init(Tone::Dark, cx).unwrap());
        let number = Rc::new(Cell::new(4));
        let shown = number.clone();
        let (_, mut cx) = cx.add_window_view(|_, _| Marked(shown));
        // A third of the way along the track.
        let at = THUMB / 2. + (WIDTH - THUMB) / 3.;
        cx.simulate_click(point(px(at), px(HEIGHT + 12.)), Modifiers::none());
        assert_eq!(number.get(), 8);
    }

    #[gpui::test]
    fn a_press_moves_it_where_it_can_be_seen(cx: &mut TestAppContext) {
        cx.update(|cx| crate::init(Tone::Dark, cx).unwrap());
        let number = Rc::new(Cell::new(4));
        let shown = number.clone();
        let (_, mut cx) = cx.add_window_view(|_, _| Shows(shown));
        let mut press = |down: f32| {
            cx.simulate_click(point(px(WIDTH - 1.), px(HEIGHT * down)), Modifiers::none());
            number.get()
        };
        assert_eq!(press(0.75), 4);
        assert_eq!(press(0.25), 16);
    }

    #[test]
    fn it_stands_only_at_its_steps() {
        let scale = Scale {
            least: 4,
            most: 16,
            step: 2,
        };
        assert_eq!(
            [-1., 0., 0.32, 0.45, 0.99, 3.].map(|along| scale.at(along)),
            [4, 4, 8, 10, 16, 16]
        );
        assert!((scale.along(8) - 1. / 3.).abs() < 0.001);
        // What was set elsewhere may lie outside of it.
        assert_eq!((scale.along(2), scale.along(32)), (0., 1.));
    }

    #[test]
    fn one_number_leaves_nothing_to_choose() {
        let scale = Scale {
            least: 4,
            most: 4,
            step: 2,
        };
        assert_eq!((scale.at(0.7), scale.along(4)), (4, 0.));
    }
}
