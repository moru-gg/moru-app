//! The one word on a cover, readable on any picture, `.h-badge`.

use std::rc::Rc;

use gpui::{
    App, BoxShadow, ClickEvent, Div, ElementId, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    color::{Colors, Tone, hex, hexa, mix},
    icon::{Icon, icon},
    mark::{Mood, dot},
    text::{Type, text},
    touch::Press,
};

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    mood: Mood,
    icon: Option<Icon>,
    dot: bool,
    scale: f32,
    press: Option<Press>,
}

pub fn badge(label: impl Into<SharedString>, mood: Mood) -> Badge {
    Badge {
        label: label.into(),
        mood,
        icon: None,
        dot: false,
        scale: 1.,
        press: None,
    }
}

impl Badge {
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// With the light of something that is going on.
    pub fn dot(mut self) -> Self {
        self.dot = true;
        self
    }
    /// So many times as large, on a cover that grows.
    pub fn scaled(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
    /// It leads to more of what it says. The tab key passes it by: there is one on every cover.
    pub fn on_click(
        mut self,
        id: impl Into<ElementId>,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.press = Some(Press {
            id: id.into(),
            click: Rc::new(click),
            stops: false,
        });
        self
    }
}

impl RenderOnce for Badge {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let press = self.press.take();
        let name = self.label.clone();
        let face = move |over: f32, cx: &App| self.face(over, cx);
        match press {
            Some(press) => press.on(name, 99., window, cx, face).into_any_element(),
            None => face(0., cx).into_any_element(),
        }
    }
}

impl Badge {
    fn face(self, over: f32, cx: &App) -> Div {
        let light = cx.tone() == Tone::Light;
        let ground = match (self.mood, light) {
            (Mood::Danger, false) => hexa(0xa43422, 0.9),
            (Mood::Danger, true) => hex(0xb53b29),
            (_, false) => hexa(0x141311, 0.78),
            (_, true) => hexa(0xfdfcf9, 0.9),
        };
        let color = match (self.mood, light) {
            (Mood::Plain, false) => hexa(0xf3f0e7, 0.78),
            (Mood::Plain, true) => hex(0x605d53),
            (Mood::Good, false) => hex(0xc7e69b),
            (Mood::Good, true) => hex(0x365d18),
            (Mood::Cream, false) => hex(0xf3f0e7),
            (Mood::Cream, true) => hex(0x1d1c19),
            (Mood::Warn, false) => hex(0xf0cf88),
            (Mood::Warn, true) => hex(0x8c5908),
            (Mood::Danger, false) => hex(0xfff6f4),
            (Mood::Danger, true) => hex(0xffffff),
            (Mood::Info, false) => hex(0xb9d7f5),
            (Mood::Info, true) => hex(0x245385),
        };
        let scale = self.scale;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5. * scale))
            .px(px(8. * scale))
            .py(px(3. * scale))
            .rounded_full()
            .bg(mix(color, over * 0.22, ground))
            .when(light, |badge| {
                let shadow = BoxShadow::new(px(0.), px(2. * scale), hexa(0x1d1c19, 0.12));
                badge.shadow(vec![shadow.blur_radius(px(4. * scale))])
            })
            .when(self.dot, |badge| {
                badge.child(dot(cx.colors().ok).size(px(7. * scale)))
            })
            .children(self.icon.map(|mark| icon(mark, 12. * scale, color)))
            .child(
                text(self.label)
                    .style(Type {
                        weight: 600,
                        leading: 1.3,
                        tabular: true,
                        ..Type::TINY
                    })
                    .scaled(scale)
                    .color(color),
            )
    }
}
