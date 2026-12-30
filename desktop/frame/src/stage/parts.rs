//! What lies on the picture: a name, its mark, and the buttons beside the large one.

use gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, Hsla, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px, relative, size,
};
use moru_ui::{
    Colors, Icon, Room, Tone, Touch, Type, clear, icon, picture, pressable, text, toggle,
};
use serde::Deserialize;

/// The picture a pack is known by.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Mark {
    pub path: SharedString,
    /// One can see through parts of it, so it needs a ground of its own.
    #[serde(default)]
    pub clear: bool,
}

/// Where a name and the buttons under it stand: at the lower left, as far from the sides on every screen.
pub fn lockup(parts: impl IntoIterator<Item = AnyElement>, room: Room) -> Div {
    div().absolute().left_0().right_0().bottom_0().child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .w_full()
            .max_w(px(1520.))
            .mx_auto()
            .px(px(room.pick(18., 36., 48.)))
            .pb(px(room.pick(16., 26., 34.)))
            .gap(px(room.pick(10., 14., 16.)))
            .children(parts),
    )
}

/// Large, and to be read on whatever lies behind it.
pub fn title(words: SharedString, room: Room, cx: &App) -> impl IntoElement + use<> {
    let style = Type {
        size: room.pick(24., 32., 38.),
        weight: 700,
        leading: 1.14,
        tracking: -0.025,
        ..Type::BODY
    };
    let p = cx.colors();
    // `text-shadow`, which GPUI hasn't: as much of it as there is of the letters, behind the line they stand on.
    let (haze, down, blur) = match cx.tone() {
        Tone::Dark => (p.shadow.alpha(0.215), 2., 9.),
        Tone::Light => (p.bg.alpha(0.5), 1., 8.),
    };
    let shadow = BoxShadow::new(px(0.), px(down), haze).blur_radius(px(blur));
    div()
        .relative()
        // A line that is a part of a pixel too low would come out a whole one lower than its neighbours.
        .min_h(px((style.size * style.leading).ceil()))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(relative(0.34))
                .bottom(relative(0.2))
                .shadow(vec![shadow]),
        )
        .child(text(words).style(style).wrap().color(p.fg))
}

/// `.st-logo`
pub fn logo(mark: &Mark, room: Room, cx: &App) -> impl IntoElement + use<> {
    let (side, radius) = (room.pick(44., 56., 64.), room.pick(9., 12., 12.));
    let p = cx.colors();
    let light = cx.tone() == Tone::Light;
    let shadow = match light {
        false => BoxShadow::new(px(0.), px(10.), p.shadow.alpha(0.36)).blur_radius(px(13.)),
        true => BoxShadow::new(px(0.), px(8.), p.shadow.alpha(0.16)).blur_radius(px(10.)),
    };
    let ground = match (mark.clear, light) {
        (false, _) => p.bg_deep,
        (true, false) => p.bg_deep.alpha(0.78),
        (true, true) => p.surface.alpha(0.92),
    };
    // Its edge, and more of its ground around one that has holes.
    let inset = if mark.clear { 6. } else { 1. };
    let inner = side - inset * 2.;
    div()
        .flex_none()
        .size(px(side))
        .p(px(inset - 1.))
        .rounded(px(radius))
        .bg(ground)
        .border_1()
        .border_color(p.shadow_ring.alpha(if light { 0.12 } else { 0.16 }))
        .shadow(vec![shadow])
        .child(
            picture(mark.path.clone())
                .made_for(size(px(inner), px(inner)))
                .round((radius - inset).max(0.))
                .size_full(),
        )
}

type Click = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// What stands beside the large button, as high as it is and in the colours of what lies on a picture: `.st-world-btn`,
/// and without a ground `.st-ghost-btn`.
#[derive(IntoElement)]
pub struct Deed {
    id: ElementId,
    label: SharedString,
    sign: Sign,
    /// Without a ground until it is open.
    bare: Option<bool>,
    click: Option<Click>,
}

/// What it has beside its name.
#[derive(Clone, Copy)]
enum Sign {
    Icon(Icon),
    /// It turns something on and off.
    Switch(bool),
}

pub fn deed(id: impl Into<ElementId>, label: SharedString, icon: Icon) -> Deed {
    Deed {
        id: id.into(),
        label,
        sign: Sign::Icon(icon),
        bare: None,
        click: None,
    }
}

/// One that says whether something will be done, and changes that.
pub fn deed_switch(id: impl Into<ElementId>, label: SharedString, on: bool) -> Deed {
    Deed {
        sign: Sign::Switch(on),
        ..deed(id, label, Icon::Check)
    }
}

impl Deed {
    /// Without a ground until it is open.
    pub fn bare(mut self, open: bool) -> Self {
        self.bare = Some(open);
        self
    }
    pub fn on_click(
        mut self,
        click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Box::new(click));
        self
    }
}

impl RenderOnce for Deed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let shade = |alone, over| touch.shade(alone, over);
        let near = match self.sign {
            Sign::Icon(_) => 7.,
            Sign::Switch(_) => 10.,
        };
        let (ground, edge, color, pad, gap): (Hsla, _, _, _, _) = match (self.bare, cx.tone()) {
            (Some(true), _) => (p.surface_2, None, p.fg, 12., 6.),
            (Some(false), _) => (
                shade(clear(), p.surface_2),
                None,
                shade(p.fg_2, p.fg),
                12.,
                6.,
            ),
            (None, Tone::Dark) => (
                shade(p.scrim.alpha(0.58), p.bg.alpha(0.86)),
                Some(p.shadow_ring.alpha(0.16)),
                p.fg,
                15.,
                near,
            ),
            (None, Tone::Light) => (
                shade(p.surface.alpha(0.9), p.surface),
                Some(p.line),
                p.fg,
                15.,
                near,
            ),
        };
        // Drawn smaller while it is held down, without its place changing.
        let face = |scale: f32| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(gap * scale))
                .px(px(pad * scale))
                .rounded(px(8. * scale))
                .bg(ground)
                .when_some(edge, |face, edge| face.border_1().border_color(edge))
                .children(match self.sign {
                    Sign::Icon(mark) => Some(icon(mark, 16. * scale, color)),
                    Sign::Switch(_) => None,
                })
                .child(
                    text(self.label.clone())
                        .style(Type::SMALL)
                        .semibold()
                        .scaled(scale)
                        .color(color),
                )
        };
        let switch = match self.sign {
            Sign::Icon(_) => None,
            Sign::Switch(on) => Some(on),
        };
        let id = ElementId::from((self.id.clone(), "switch"));
        let knob = switch.map(|on| toggle(id, self.label.clone(), on).still());
        // A switch says enough by moving.
        let scale = if switch.is_some() {
            1.
        } else {
            touch.squeeze()
        };
        let inset = relative((1. - scale) / 2.);
        let element = pressable(self.id, self.label.clone(), &touch, cx)
            .when_some(switch, |element, on| {
                let toggled = if on { Toggled::True } else { Toggled::False };
                element.role(Role::Switch).aria_toggled(toggled)
            })
            .relative()
            .flex_none()
            .child(
                face(1.)
                    .h(px(44.))
                    .children(knob)
                    .when(scale < 1., |face| face.invisible()),
            )
            .when(scale < 1., |element| {
                element.child(
                    face(scale)
                        .absolute()
                        .top(inset)
                        .bottom(inset)
                        .left(inset)
                        .right(inset),
                )
            })
            .children(touch.ring(8., cx));
        match self.click {
            Some(click) => element.on_click(move |event, window, cx| {
                cx.stop_propagation();
                click(event, window, cx)
            }),
            None => element,
        }
    }
}
