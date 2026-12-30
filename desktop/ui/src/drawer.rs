//! What slides in over a page from the right, what everything has that floats, and the line that says what was just done.

use std::rc::Rc;

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, ElementId, FocusHandle, InteractiveElement,
    IntoElement, MouseButton, ParentElement, RenderOnce, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
    relative,
};

use crate::{
    button::icon_button,
    color::{Colors, Palette},
    hold::{Hold, Leave, Leaving},
    icon::{Icon, icon},
    motion::{BASE, Curve, Moving, appearing},
    page::{is_short, scroll},
    text::{Type, text},
    touch::{Click, Touch, click, pressable},
};

/// The shadow of what floats, and the hairline it has instead of an edge.
pub fn shadow(p: &Palette) -> Vec<BoxShadow> {
    vec![
        // `0 20px 52px -20px`: GPUI blurs by half of what CSS calls the radius.
        BoxShadow::new(px(0.), px(20.), p.shadow)
            .blur_radius(px(26.))
            .spread_radius(px(-20.)),
        BoxShadow::new(px(0.), px(0.), p.shadow_ring).spread_radius(px(1.)),
    ]
}

/// The first thing in what floats. The words it lies over are not there to be read, which has to be known where pictures
/// are looked through for words that are written over others.
#[cfg(feature = "shots")]
pub fn covers() -> Option<impl IntoElement> {
    let cover = gpui::canvas(|_, _, _| {}, |place, _, _, _| crate::mistakes::cover(place));
    Some(cover.absolute().inset_0())
}

#[cfg(not(feature = "shots"))]
pub fn covers() -> Option<gpui::Empty> {
    None
}

/// Lies over a page from the right.
#[derive(IntoElement)]
pub struct Drawer {
    id: ElementId,
    open: bool,
    width: f32,
    raised: bool,
    beside: bool,
    title: Option<(SharedString, SharedString)>,
    note: Option<SharedString>,
    foot: Vec<AnyElement>,
    close: Option<Leaving>,
    first: Option<FocusHandle>,
    parts: Vec<AnyElement>,
}

/// Give it what is in it even when it is closing; closed, it takes no room.
pub fn drawer(id: impl Into<ElementId>, width: f32, open: bool) -> Drawer {
    Drawer {
        id: id.into(),
        open,
        width,
        raised: false,
        beside: false,
        title: None,
        note: None,
        foot: Vec::new(),
        close: None,
        first: None,
        parts: Vec::new(),
    }
}

impl Drawer {
    /// What Escape does in it, and a press beside it. One with this has the page behind a curtain, and the keyboard from
    /// when it opens until it closes. The bar of the window stays as it is: whoever wants to go elsewhere doesn't have to
    /// close it first.
    pub fn on_close(mut self, handler: impl Fn(&Leave, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(handler));
        self
    }
    /// What in it has the keyboard then, such as the field one opens it for.
    pub fn first(mut self, focus: FocusHandle) -> Self {
        self.first = Some(focus);
        self
    }
    /// The page has given way and goes on beside it: there is no curtain, and the keyboard goes from one to the other.
    pub fn beside(mut self, beside: bool) -> Self {
        self.beside = beside;
        self
    }
    /// On the ground a plate has.
    pub fn raised(mut self) -> Self {
        self.raised = true;
        self
    }
    /// With a line at its top that says what it is, and a cross called `close`. What is in it scrolls under that.
    pub fn titled(
        mut self,
        title: impl Into<SharedString>,
        close: impl Into<SharedString>,
    ) -> Self {
        self.title = Some((title.into(), close.into()));
        self
    }
    /// Under its title, whose it is.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
    /// Under what scrolls in one with a title: what is done about all of it, at the right.
    pub fn foot(mut self, foot: impl IntoElement) -> Self {
        self.foot.push(foot.into_any_element());
        self
    }
}

impl ParentElement for Drawer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Drawer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let goal = f32::from(self.open);
        let slide =
            window.use_keyed_state(ElementId::from((self.id.clone(), "slide")), cx, |_, _| {
                Moving::at(0., BASE, Curve::Out)
            });
        if slide.read(cx).target() != goal {
            slide.update(cx, |slide, cx| slide.go(goal, cx));
        }
        let along = slide.read(cx).frame(window, cx);
        let over = self.close.clone().filter(|_| !self.beside);
        let held = over.map(|close| {
            let hold = Hold::on(&self.id, window, cx);
            hold.update(cx, |hold, cx| {
                hold.follow(self.open, along > 0., self.first, window, cx)
            });
            (hold.read(cx).place.clone(), close)
        });
        let id = ElementId::from((self.id.clone(), "inside"));
        let handle = window.use_keyed_state(id.clone(), cx, |_, _| ScrollHandle::new());
        let handle = handle.read(cx).clone();
        let p = cx.colors();
        let width = px(self.width).min(window.viewport_size().width * 0.94);
        let is_short = is_short(window);
        let (sides, above, below) = match is_short {
            true => (15., 10., 10.),
            false => (18., 16., 22.),
        };
        let (foot_sides, foot_ends) = if is_short { (16., 10.) } else { (18., 13.) };
        let inside = |panel: gpui::Stateful<gpui::Div>| match self.title {
            None => panel.children(self.parts),
            Some((title, name)) => panel
                .child(head(title, self.note, name, self.close, p))
                .child(
                    div().flex_1().min_h_0().child(
                        scroll(id, &handle).child(
                            div()
                                .flex()
                                .flex_col()
                                .px(px(sides))
                                .pt(px(above))
                                .pb(px(below))
                                .children(self.parts),
                        ),
                    ),
                )
                .when(!self.foot.is_empty(), |panel| {
                    panel.child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_end()
                            .gap(px(10.))
                            .px(px(foot_sides))
                            .py(px(foot_ends))
                            .border_t_1()
                            .border_color(p.line)
                            .children(self.foot),
                    )
                }),
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .when(along > 0., |layer| {
                let layer = match &held {
                    Some((_, close)) => {
                        let shade = if self.raised { 0.68 } else { 0.72 };
                        layer.child(curtain(close.clone(), shade * along, p))
                    }
                    None => layer,
                };
                let panel = div()
                    .id(self.id)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(-width * (1. - along))
                    .w(width)
                    .opacity(along)
                    .occlude()
                    .flex()
                    .flex_col()
                    .bg(if self.raised { p.surface } else { p.bg })
                    .border_l_1()
                    .border_color(p.line)
                    .children(covers())
                    .when_some(held, |panel, (place, close)| {
                        panel.role(Role::Dialog).track_focus(&place).on_key_down(
                            move |event, window, cx| {
                                if event.keystroke.key == "escape" {
                                    close(&Leave, window, cx);
                                    cx.stop_propagation();
                                }
                            },
                        )
                    });
                layer.child(inside(panel))
            })
    }
}

fn head(
    title: SharedString,
    note: Option<SharedString>,
    name: SharedString,
    close: Option<Leaving>,
    p: &Palette,
) -> impl IntoElement + use<> {
    let cross = icon_button("close", Icon::X, name);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .min_h(px(58.))
        .pl(px(18.))
        .pr(px(13.))
        .py(px(if note.is_some() { 14. } else { 10. }))
        .border_b_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    text(title)
                        .style(Type {
                            tracking: -0.02,
                            ..Type::of(19., 680, 26.)
                        })
                        .wrap()
                        .color(p.fg),
                )
                .children(note.map(|note| {
                    let line = text(note).style(Type::of(13., 400, 18.));
                    line.ellipsis().color(p.fg_2)
                })),
        )
        .children(close.map(|close| cross.on_click(move |_, window, cx| close(&Leave, window, cx))))
}

/// Over the page while something is open on top of it.
fn curtain(close: Leaving, shade: f32, p: &Palette) -> impl IntoElement + use<> {
    div()
        .id("curtain")
        .absolute()
        .inset_0()
        .occlude()
        .bg(p.bg_deep.opacity(shade))
        .children(covers())
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            close(&Leave, window, cx)
        })
}

/// Says in a few words what was done, and goes by itself.
#[derive(IntoElement)]
pub struct Toast {
    words: SharedString,
    undo: Option<(SharedString, Click)>,
}

pub fn toast(words: impl Into<SharedString>) -> Toast {
    Toast {
        words: words.into(),
        undo: None,
    }
}

impl Toast {
    /// With a word behind it that takes back what was done.
    pub fn undo(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.undo = click(handler).map(|act| (label.into(), act));
        self
    }
}

impl RenderOnce for Toast {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let seen = appearing(self.words.clone(), window, cx);
        let undo = self.undo.map(|(label, act)| {
            let touch = Touch::on("undo-toast", window, cx);
            let ink = cx.colors().on_cream;
            pressable("undo-toast", label.clone(), &touch, cx)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .child(icon(Icon::Undo, 16., ink))
                .child(
                    text(label)
                        .style(Type::of(14., 550, 22.))
                        .underlined()
                        .color(ink),
                )
                .children(touch.ring(4., cx))
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    act(event, window, cx)
                })
        });
        let p = cx.colors();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(24.))
            .flex()
            .justify_center()
            .opacity(seen)
            .child(
                div()
                    .id("toast")
                    .role(Role::Status)
                    .aria_label(self.words.clone())
                    .relative()
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .max_w(relative(0.86))
                    .px(px(16.))
                    .py(px(10.))
                    .rounded(px(8.))
                    .bg(p.cream)
                    .border_1()
                    .border_color(p.line_strong)
                    .shadow(shadow(p))
                    .children(covers())
                    .child(
                        div().min_w_0().child(
                            text(self.words)
                                .style(Type::of(15., 600, 22.))
                                .wrap()
                                .color(p.on_cream),
                        ),
                    )
                    .children(undo),
            )
    }
}
