//! Buttons, as the design's `.btn` and what stands beside it.

use gpui::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px, relative,
};

use crate::{
    color::{Colors, Tone, art, clear, mix},
    icon::{Icon, icon},
    page::{Room, is_short},
    spinner::spinner,
    text::{Type, text},
    touch::{Click, Touch, click},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// The one thing a view is for. One in a view.
    Primary,
    /// The other thing a view is for, as heavy as the first.
    Cream,
    #[default]
    Secondary,
    Ghost,
    Danger,
    Warn,
    /// On artwork.
    Art,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    Link,
    Small,
    InRow,
    Medium,
    Large,
    Submit,
}

struct Shape {
    height: f32,
    pad: f32,
    radius: f32,
    style: Type,
    icon: f32,
}

impl Size {
    fn shape(self, kind: Kind, window: &Window) -> Shape {
        let shape = |height, pad, radius, style, icon| Shape {
            height,
            pad,
            radius,
            style,
            icon,
        };
        let is_quiet = matches!(kind, Kind::Ghost | Kind::Art);
        match self {
            Self::Link => shape(32., 6., 6., Type::of(14., 550, 22.), 16.),
            Self::Small => shape(30., 11., 6., Type::of(13., 620, 16.), 14.),
            Self::InRow => {
                let size = match Room::of(window).is_compact() {
                    true => 13.,
                    false => 14.,
                };
                shape(34., 12., 6., Type::of(size, 620, 17.), 15.)
            }
            Self::Medium => {
                let pad = if is_quiet { 12. } else { 16. };
                shape(38., pad, 6., Type::of(15., 620, 18.), 16.)
            }
            Self::Large => shape(44., 20., 8., Type::of(15., 620, 18.), 17.),
            Self::Submit => {
                let height = if is_short(window) { 46. } else { 52. };
                shape(height, 20., 8., Type::of(17., 680, 20.), 16.)
            }
        }
    }
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    name: Option<SharedString>,
    kind: Kind,
    size: Size,
    icon: Option<Icon>,
    after: Option<Icon>,
    keys: Option<SharedString>,
    count: Option<SharedString>,
    only_icon: bool,
    busy: bool,
    on: Option<bool>,
    disabled: bool,
    wide: bool,
    start: bool,
    tabular: bool,
    first: bool,
    roomy: bool,
    sides: Option<f32>,
    raised: bool,
    quiet_icon: bool,
    alone: Option<f32>,
    height: Option<f32>,
    lettering: Option<f32>,
    accent: Option<(Hsla, Hsla)>,
    click: Option<Click>,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: label.into(),
        name: None,
        kind: Kind::default(),
        size: Size::Medium,
        icon: None,
        after: None,
        keys: None,
        count: None,
        only_icon: false,
        busy: false,
        on: None,
        disabled: false,
        wide: false,
        start: false,
        tabular: false,
        first: false,
        roomy: false,
        sides: None,
        raised: false,
        quiet_icon: false,
        alone: None,
        height: None,
        lettering: None,
        accent: None,
        click: None,
    }
}

impl Button {
    pub(crate) fn id(&self) -> &ElementId {
        &self.id
    }
    pub(crate) fn is_primary(&self) -> bool {
        self.kind == Kind::Primary
    }
    pub(crate) fn is_first(&self) -> bool {
        self.first
    }
    /// Wider at its sides, as the only thing there is to do.
    pub(crate) fn roomy(mut self) -> Self {
        self.roomy = true;
        self
    }

    /// Other room at its sides than its size has, such as less where several stand beside each other.
    pub fn sides(mut self, sides: f32) -> Self {
        self.sides = Some(sides);
        self
    }

    /// Only its icon, on a ground of this size. Its label is what a screen reader says.
    pub fn alone(mut self, width: f32, height: f32) -> Self {
        self.only_icon = true;
        self.alone = Some(width);
        self.height = Some(height);
        self
    }

    /// Lighter than the plate it stands on, where many settings have one each.
    pub fn raised(mut self) -> Self {
        self.raised = true;
        self
    }

    /// Its icon as large and as quiet as the arrows of the rows it stands among.
    pub fn quiet_icon(mut self) -> Self {
        self.quiet_icon = true;
        self
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn primary(self) -> Self {
        self.kind(Kind::Primary)
    }
    pub fn cream(self) -> Self {
        self.kind(Kind::Cream)
    }
    pub fn ghost(self) -> Self {
        self.kind(Kind::Ghost)
    }
    pub fn danger(self) -> Self {
        self.kind(Kind::Danger)
    }
    /// A word that can be pressed, for more of something or for a way out.
    pub fn link(mut self) -> Self {
        self.size = Size::Link;
        self.ghost()
    }
    /// In a table or a list.
    pub fn small(mut self) -> Self {
        self.size = Size::Small;
        self
    }
    /// At the end of a line that says what it is for: on a plate, beside a field.
    pub fn in_row(mut self) -> Self {
        self.size = Size::InRow;
        self
    }
    pub fn large(mut self) -> Self {
        self.size = Size::Large;
        self
    }
    /// What a whole page was filled in for: at its end and as wide as it.
    pub fn submit(mut self) -> Self {
        self.size = Size::Submit;
        self.wide = true;
        self.primary()
    }
    /// Another height than its size has, with letters of that size.
    pub fn tall(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    /// Has the keyboard from when it comes: Enter does this before anybody has gone anywhere.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }
    /// What a screen reader says, for one with only an icon on it or a label that many share.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// An icon behind the label.
    pub fn after(mut self, icon: Icon) -> Self {
        self.after = Some(icon);
        self
    }
    /// The keys that do the same, behind the label.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }
    /// How many there are of what it is for, behind the label.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }
    /// It opens something, and whether that is open now.
    pub fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }
    /// Nothing but its icon to see, where there is no room; a screen reader still says the label.
    pub fn only_icon(mut self, only_icon: bool) -> Self {
        self.only_icon = only_icon;
        self
    }
    /// Something is on its way because of it: where its icon is, one turns.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// As wide as the room it is in.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    /// Its label at the left of a wide one, for buttons that stand under each other.
    pub fn start(mut self) -> Self {
        self.start = true;
        self
    }
    /// Figures as wide as each other, for a label that counts: what stands beside it stays where it is.
    pub fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }
    /// Letters of another size than its own has.
    pub fn lettering(mut self, size: f32) -> Self {
        self.lettering = Some(size);
        self
    }
    /// Its own colours for label and edge.
    pub fn accent(mut self, label: Hsla, edge: Hsla) -> Self {
        self.accent = Some((label, edge));
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = click(handler);
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut shape = self.size.shape(self.kind, window);
        shape.height = self.height.unwrap_or(shape.height);
        if self.roomy {
            shape.pad = 20.;
        }
        shape.pad = self.sides.unwrap_or(shape.pad);
        if self.alone.is_some() {
            shape.pad = 0.;
        }
        shape.style.size = self.lettering.unwrap_or(shape.style.size);
        let touch = Touch::on(self.id.clone(), window, cx);
        if self.first && !self.disabled {
            touch.come_first(window, cx);
        }
        let p = cx.colors();
        let same = |color| (color, color);
        // Alone and under the pointer: ground, edge, label.
        let (ground, edge, label) = match self.kind {
            Kind::Primary => ((p.sage, p.sage_strong), None, same(p.on_sage)),
            // What is cream in the dark is a dark brown in the light, which vanishes on a picture.
            Kind::Cream => match cx.tone() {
                Tone::Dark => ((p.cream, p.cream_strong), None, same(p.on_cream)),
                Tone::Light => ((p.cream_soft, art::fg()), None, same(p.fg)),
            },
            Kind::Secondary if self.raised => (
                same(p.surface_2),
                Some((p.line_strong, p.fg_muted)),
                same(p.fg),
            ),
            Kind::Secondary => (
                (p.surface, p.surface_2),
                Some((p.line_strong, p.fg_muted)),
                same(p.fg),
            ),
            Kind::Ghost => ((clear(), p.surface_2), None, (p.fg_2, p.fg)),
            // Filled, it would be seen before the answer that keeps everything.
            Kind::Danger => (
                (p.surface, p.danger_hover),
                Some((p.line_strong, p.danger_edge)),
                same(p.danger),
            ),
            Kind::Warn => (
                (p.warn_soft, p.warn_hover),
                Some(same(p.warn_edge)),
                same(p.warn),
            ),
            Kind::Art => (
                (art::button(), art::button_hover()),
                Some((art::button_edge(), art::button_edge_hover())),
                same(art::fg()),
            ),
        };
        let (label, edge) = match self.accent {
            Some((label, edge)) => (same(label), Some((edge, p.line_strong))),
            None => (label, edge),
        };
        let is_open = self.on == Some(true) && self.size != Size::Link;
        let over = if is_open { 1. } else { touch.over };
        let shade = |(alone, over_it): (Hsla, Hsla)| mix(over_it, over, alone);
        // One that can't be pressed loses its colours, but what it says can still be read.
        let (ground, edge, label) = match (self.disabled, self.kind) {
            (false, _) => (shade(ground), edge.map(shade), shade(label)),
            // Its ground hides the picture, on which nothing muted could be read.
            (true, Kind::Art) => match cx.tone() {
                Tone::Dark => (p.bg_deep, Some(p.line_strong), p.fg_muted),
                Tone::Light => (p.surface_2, Some(p.line_strong), p.fg_muted),
            },
            (true, Kind::Ghost) => (clear(), None, p.fg_muted),
            (true, Kind::Secondary) => (p.surface, Some(p.line), p.fg_muted),
            (true, _) => (p.surface_2, edge.map(|_| p.line), p.fg_muted),
        };

        // Drawn `scale` as large, without its place in the layout changing.
        let face = |scale: f32| {
            let mark = |of: Icon| match self.quiet_icon {
                true => icon(of, 18. * scale, p.fg_muted).ml(px(4. * scale)),
                false => icon(of, shape.icon * scale, label).ml_0(),
            };
            div()
                .flex()
                .items_center()
                .when(!self.start, |face| face.justify_center())
                .gap(px(7. * scale))
                .px(px(shape.pad * scale))
                .rounded(px(shape.radius * scale))
                .bg(ground)
                .when_some(edge, |face, edge| face.border_1().border_color(edge))
                .map(|face| match self.busy {
                    true => face.child(spinner(shape.icon * scale, label, cx)),
                    false => face.children(self.icon.map(mark)),
                })
                .when(!self.label.is_empty() && !self.only_icon, |face| {
                    face.child(
                        text(self.label.clone())
                            .style(shape.style)
                            .when(self.tabular, |text| text.tabular())
                            .scaled(scale)
                            .color(label),
                    )
                })
                .children(self.after.map(mark))
                .children(self.count.clone().map(|count| {
                    div()
                        .px(px(6. * scale))
                        .rounded(px(5. * scale))
                        .bg(p.surface_3)
                        .child(
                            text(count)
                                .style(Type::TINY)
                                .semibold()
                                .tabular()
                                .scaled(scale)
                                .color(label),
                        )
                }))
                .children(self.keys.clone().map(|keys| {
                    let (ground, edge, letters) = match self.kind {
                        Kind::Primary => (label.opacity(0.16), label.opacity(0.26), label),
                        _ => (p.surface_2, p.line, p.fg_2),
                    };
                    div()
                        .px(px(5. * scale))
                        .rounded(px(4. * scale))
                        .bg(ground)
                        .border_1()
                        .border_color(edge)
                        .child(text(keys).style(Type::KEY).scaled(scale).color(letters))
                }))
        };
        let scale = if self.disabled { 1. } else { touch.squeeze() };
        let inset = relative((1. - scale) / 2.);
        let element = div()
            .id(self.id)
            .relative()
            .flex_none()
            .when(self.wide, |element| element.w_full())
            .child(
                face(1.)
                    .h(px(shape.height))
                    .when_some(self.alone, |face, width| face.w(px(width)))
                    .when(self.wide, |face| face.w_full())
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
            .children(touch.ring(shape.radius, cx));
        let name = self.name.unwrap_or(self.label);
        if self.disabled {
            element
                .cursor_not_allowed()
                .role(Role::Button)
                .aria_label(name)
                .aria_disabled(true)
        } else {
            touch
                .follow(element, name, Role::Button, self.click, cx)
                .when_some(self.on, |element, on| element.aria_expanded(on))
        }
    }
}

/// A button that is only an icon.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Icon,
    name: SharedString,
    small: bool,
    narrow: bool,
    danger: bool,
    disabled: bool,
    passed: bool,
    click: Option<Click>,
}

/// `name` is what a screen reader says.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    name: impl Into<SharedString>,
) -> IconButton {
    IconButton {
        id: id.into(),
        icon,
        name: name.into(),
        small: false,
        narrow: false,
        danger: false,
        disabled: false,
        passed: false,
        click: None,
    }
}

impl IconButton {
    /// The keyboard doesn't stop here: in a long list there is a key for what it does.
    pub fn passed(mut self) -> Self {
        self.passed = true;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// At the end of a row, beside what it is for.
    pub fn narrow(mut self) -> Self {
        self.narrow = true;
        self
    }
    /// Turns red under the pointer.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = click(handler);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut touch = Touch::on(self.id.clone(), window, cx);
        if self.passed {
            touch = touch.passed();
        }
        let p = cx.colors();
        let over = !self.disabled && touch.over > 0.;
        // Without a transition, as in the design.
        let (ground, color) = match (over, self.danger) {
            (true, true) => (p.danger_soft, p.danger),
            (true, false) => (p.surface, p.fg),
            (false, _) => (clear(), p.fg_muted),
        };
        let (width, height, mark) = match (self.small, self.narrow) {
            (true, _) => (28., 28., 14.),
            (false, true) => (27., 30., 16.),
            (false, false) => (32., 32., 16.),
        };
        let element = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(width))
            .h(px(height))
            .rounded(px(6.))
            .bg(ground)
            .child(icon(self.icon, mark, color))
            .children(touch.ring(6., cx));
        if self.disabled {
            element
                .opacity(0.48)
                .cursor_not_allowed()
                .role(Role::Button)
                .aria_label(self.name)
                .aria_disabled(true)
        } else {
            touch.follow(element, self.name, Role::Button, self.click, cx)
        }
    }
}
