//! A row of a long list of which some can be picked out, to do something with all of them.

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};

use crate::{
    choice::checkbox,
    color::Colors,
    page::is_short,
    touch::{Click, Touch, click},
};

#[derive(IntoElement)]
pub struct PickRow {
    id: ElementId,
    name: SharedString,
    on: bool,
    height: Option<f32>,
    parts: Vec<AnyElement>,
    tool: Option<AnyElement>,
    pick: Option<Click>,
    click: Option<Click>,
}

/// `name` is what a screen reader calls it. What is in it stands behind its box, each part as wide as it says.
pub fn pick_row(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool) -> PickRow {
    PickRow {
        id: id.into(),
        name: name.into(),
        on,
        height: None,
        parts: Vec::new(),
        tool: None,
        pick: None,
        click: None,
    }
}

impl PickRow {
    /// Another height than most have. A list that draws only what is seen has to say the same.
    pub fn tall(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    /// How high a row is that says nothing else.
    pub fn height(window: &Window) -> f32 {
        if is_short(window) { 35. } else { 40. }
    }
    /// At its right end, and only seen while the pointer or the keyboard is in the row.
    pub fn tool(mut self, tool: impl IntoElement) -> Self {
        self.tool = Some(tool.into_any_element());
        self
    }
    /// The box in front of it was pressed.
    pub fn on_pick(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.pick = click(handler);
        self
    }
    /// The rest of it was.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = click(handler);
        self
    }
}

impl ParentElement for PickRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for PickRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let leads = self.click.is_some();
        let touch = Touch::on(self.id.clone(), window, cx);
        let touch = if leads { touch } else { touch.passed() };
        let is_near = touch.over > 0. || touch.holds_focus(window, cx);
        let p = cx.colors();
        let ground = match (self.on, is_near) {
            (true, _) => p.cream_soft,
            (false, true) => p.surface,
            (false, false) => p.surface.opacity(0.),
        };
        let tick = checkbox(
            ElementId::from((self.id.clone(), "tick")),
            self.name.clone(),
            self.on,
        );
        let pick = self.pick.clone();
        let around = div()
            .id(ElementId::from((self.id.clone(), "around")))
            .flex()
            .flex_none()
            .items_center()
            .w(px(26.))
            .h(px(32.))
            .cursor_pointer()
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                if let Some(pick) = &pick {
                    pick(event, window, cx)
                }
            })
            .child(match self.pick {
                Some(pick) => tick.on_click(move |event, window, cx| pick(event, window, cx)),
                None => tick,
            });
        let row = div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .h(px(self.height.unwrap_or_else(|| Self::height(window))))
            .px(px(21.))
            .bg(ground)
            .border_b_1()
            .border_color(p.line_soft)
            .child(around)
            .children(self.parts)
            .children(self.tool.map(|tool| {
                div()
                    .flex_none()
                    .ml_auto()
                    .when(!is_near, |place| place.opacity(0.))
                    .child(tool)
            }));
        let row = row.children(touch.ring_inside(0., cx));
        touch
            .follow(row, self.name, Role::Row, self.click, cx)
            .when(!leads, |row| row.cursor_default())
            .aria_selected(self.on)
    }
}
