//! Rows that a decision is made on: one of several with what each means and costs, and what is decided already with a way to
//! decide it anew.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};

use crate::{
    choice::checkbox,
    color::Colors,
    icon::{Icon, icon},
    page::is_short,
    text::{Type, text},
    touch::{Click, Touch, click},
};

/// 「추천」 and the like, behind what it is said of.
pub fn praise(words: impl Into<SharedString>, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(p.sage_soft)
        .child(text(words).style(Type::of(13., 570, 18.)).color(p.ok))
}

/// How much room each of several has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    Plain,
    Counts,
    Tight,
    Small,
}

/// Around what is in a row, and between it and the circle before it.
struct Shape {
    sides: f32,
    ends: f32,
    gap: f32,
    title: Type,
    note: Type,
    price: Type,
    /// Between its title and what it means.
    lines: f32,
}

impl Size {
    fn shape(self, is_short: bool) -> Shape {
        let shape = |[sides, ends, gap, lines]: [f32; 4], title, note| Shape {
            sides,
            ends,
            gap,
            title,
            note,
            price: Type::of(if self == Self::Counts { 16. } else { 15. }, 660, 24.),
            lines,
        };
        let (large, note) = (Type::of(17., 660, 24.), Type::of(14., 450, 21.));
        let small = Type::of(15., 630, 21.);
        match (self, is_short) {
            (Self::Plain, false) => shape([20., 17., 16., 4.], large, note),
            (Self::Plain, true) => shape([16., 10., 16., 1.], large, note),
            (Self::Counts, false) => shape([20., 16., 16., 4.], large, note),
            (Self::Counts, true) => shape([16., 9., 16., 1.], large, note),
            (Self::Tight, false) => shape([20., 10., 16., 1.], large, note),
            (Self::Tight, true) => {
                let note = Type::of(14., 450, 18.);
                shape([16., 5., 16., 1.], Type::of(15., 660, 21.), note)
            }
            (Self::Small, false) => shape([13., 10., 12., 2.], small, note),
            (Self::Small, true) => shape([10., 7., 12., 2.], small, Type::of(13., 450, 18.)),
        }
    }
}

/// One of several of which one is chosen.
#[derive(IntoElement)]
pub struct Choice {
    id: ElementId,
    title: SharedString,
    praise: Option<SharedString>,
    note: Option<SharedString>,
    price: Option<(SharedString, SharedString)>,
    stands: Option<(SharedString, Icon, bool)>,
    more: Vec<AnyElement>,
    on: bool,
    is_off: bool,
    size: Size,
    click: Option<Click>,
}

pub fn choice(id: impl Into<ElementId>, title: impl Into<SharedString>, on: bool) -> Choice {
    Choice {
        id: id.into(),
        title: title.into(),
        praise: None,
        note: None,
        price: None,
        stands: None,
        more: Vec::new(),
        on,
        is_off: false,
        size: Size::Plain,
        click: None,
    }
}

impl Choice {
    pub fn praise(mut self, words: impl Into<SharedString>) -> Self {
        self.praise = Some(words.into());
        self
    }
    /// What it means, under its title.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
    /// What it costs, and under that how long it takes, if there is anything to say of that.
    pub fn price(mut self, price: impl Into<SharedString>, under: impl Into<SharedString>) -> Self {
        self.price = Some((price.into(), under.into()));
        self
    }
    /// Under that, or alone at the end: how it stands, or where it leads.
    pub fn stands(mut self, words: impl Into<SharedString>, sign: Icon, is_well: bool) -> Self {
        self.stands = Some((words.into(), sign, is_well));
        self
    }
    /// More about it, under that.
    pub fn more(mut self, more: impl IntoElement) -> Self {
        self.more.push(more.into_any_element());
        self
    }
    pub fn disabled(mut self, is_off: bool) -> Self {
        self.is_off = is_off;
        self
    }
    /// What stands at its end is a number of lines, which says as much as its title.
    pub fn counts(mut self) -> Self {
        self.size = Size::Counts;
        self
    }
    /// Lower, for one of many.
    pub fn tight(mut self) -> Self {
        self.size = Size::Tight;
        self
    }
    /// With smaller letters too, in a window that asks something.
    pub fn small(mut self) -> Self {
        self.size = Size::Small;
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

impl RenderOnce for Choice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let is_short = is_short(window);
        let shape = self.size.shape(is_short);
        let p = cx.colors();
        let (ground, edge) = match (self.on, self.is_off) {
            (true, _) => (p.sage_soft, p.sage),
            (false, true) => (p.surface.opacity(0.), p.line),
            (false, false) => (
                touch.shade(p.surface, p.surface_2),
                touch.shade(p.line, p.line_strong),
            ),
        };
        let (ink, faint) = match self.is_off {
            true => (p.fg_muted, p.fg_muted),
            false => (p.fg, p.fg_2),
        };
        let row = div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .gap(px(shape.gap))
            .px(px(shape.sides))
            .py(px(shape.ends))
            .rounded(px(8.))
            .bg(ground)
            .border_1()
            .when(self.is_off, |row| row.border_dashed())
            .border_color(edge)
            .child(ring(self.on, self.is_off, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(shape.lines))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                text(self.title.clone())
                                    .style(shape.title)
                                    .tabular()
                                    .wrap()
                                    .color(ink),
                            )
                            .children(self.praise.map(|words| praise(words, cx))),
                    )
                    .children(
                        self.note
                            .map(|note| text(note).style(shape.note).tabular().wrap().color(faint)),
                    )
                    .children(self.more),
            )
            .when(self.price.is_some() || self.stands.is_some(), |row| {
                let gap = if is_short { 1. } else { 4. };
                let price = self.price.map(|(price, under)| {
                    let price = text(price).style(shape.price);
                    let under = (!under.is_empty()).then(|| {
                        let under = text(under).style(Type::of(14., 450, 21.));
                        under.tabular().wrap().end().color(faint)
                    });
                    let all = div().flex().flex_col().items_end().gap(px(gap));
                    all.child(price.tabular().wrap().end().color(ink))
                        .children(under)
                });
                let stands = self.stands.map(|(words, sign, is_well)| {
                    let color = if is_well { p.ok } else { faint };
                    let words = text(words).style(Type::of(13., 560, 21.)).color(color);
                    let line = div().flex().items_center().gap(px(3.));
                    line.child(words).child(icon(sign, 14., color))
                });
                row.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .items_end()
                        .max_w(px(218.))
                        .gap(px(gap))
                        .children(price)
                        .children(stands),
                )
            });
        if self.is_off {
            return row
                .cursor_not_allowed()
                .role(Role::RadioButton)
                .aria_label(self.title)
                .aria_disabled(true);
        }
        let row = row.children(touch.ring(8., cx));
        touch
            .follow(row, self.title, Role::RadioButton, self.click, cx)
            .aria_selected(self.on)
    }
}

/// The circle in front of a choice, with a dot in the one that is chosen and a bar in one that can't be.
pub(crate) fn ring(on: bool, is_off: bool, cx: &App) -> Div {
    let p = cx.colors();
    let edge = match (on, is_off) {
        (true, _) => p.sage,
        (false, true) => p.line_strong,
        (false, false) => p.fg_muted,
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded_full()
        .border_1()
        .border_color(edge)
        .when(on, |ring| {
            ring.child(div().size(px(10.)).rounded_full().bg(p.sage))
        })
        .when(is_off, |ring| {
            ring.child(div().w(px(8.)).h(px(1.)).bg(p.fg_muted))
        })
}

/// Under each other, as far apart as they are drawn.
pub fn choices(all: Vec<Choice>, window: &Window) -> Div {
    let is_tight = all.iter().any(|one| one.size == Size::Tight);
    let (above, gap) = match (is_short(window), is_tight) {
        (false, _) => (22., 10.),
        (true, false) => (14., 7.),
        (true, true) => (14., 5.),
    };
    div()
        .flex()
        .flex_col()
        .mt(px(above))
        .gap(px(gap))
        .children(all)
}

/// Something that is decided already.
pub struct Decided {
    id: ElementId,
    name: SharedString,
    note: Option<SharedString>,
    value: SharedString,
    under: Option<SharedString>,
    praise: Option<SharedString>,
    end: Option<AnyElement>,
    turns: Option<bool>,
    is_fixed: bool,
    click: Option<Click>,
}

/// What is decided, and how.
pub fn decided(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Decided {
    Decided {
        id: id.into(),
        name: name.into(),
        note: None,
        value: value.into(),
        under: None,
        praise: None,
        end: None,
        turns: None,
        is_fixed: false,
        click: None,
    }
}

impl Decided {
    /// What that means, under what is decided.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
    pub fn praise(mut self, words: impl Into<SharedString>) -> Self {
        self.praise = Some(words.into());
        self
    }
    /// It is a file, and this stands small under its name.
    pub fn under(mut self, words: impl Into<SharedString>) -> Self {
        self.under = Some(words.into());
        self
    }
    /// What can be done about it right there.
    pub fn end(mut self, end: impl IntoElement) -> Self {
        self.end = Some(end.into_any_element());
        self
    }
    /// Pressing it only turns it on or off.
    pub fn turns(mut self, on: bool) -> Self {
        self.turns = Some(on);
        self
    }
    /// There is nothing else to choose this time.
    pub fn fixed(mut self) -> Self {
        self.is_fixed = true;
        self
    }
    /// Leads to where it is decided anew, which an arrow says.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = click(handler);
        self
    }
}

/// How it is decided. A file has a smaller name, with what there is to say of it below.
fn value(
    words: SharedString,
    under: Option<SharedString>,
    color: Hsla,
    is_short: bool,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let Some(under) = under else {
        let words = text(words).style(Type::of(16., 630, 22.)).tabular();
        return div().min_w_0().child(words.wrap().end().color(color));
    };
    let line = if is_short { 16. } else { 18. };
    let name = text(words).style(Type::of(15., 620, 22.)).ellipsis();
    let under = (!under.is_empty()).then(|| {
        let under = text(under).style(Type::of(13., 480, line)).tabular();
        under.end().color(p.fg_muted)
    });
    div()
        .flex()
        .flex_col()
        .items_end()
        .min_w_0()
        .gap(px(2.))
        .child(div().max_w_full().child(name.color(p.fg)))
        .children(under)
}

/// All that is decided, under each other on one plate.
#[derive(IntoElement)]
pub struct Decisions {
    all: Vec<Decided>,
    least: Option<f32>,
}

pub fn decisions(all: Vec<Decided>) -> Decisions {
    Decisions { all, least: None }
}

impl Decisions {
    /// How high a row is in a small window at least, on a page that has more to say than others.
    pub fn at_least(mut self, height: f32) -> Self {
        self.least = Some(height);
        self
    }
}

impl RenderOnce for Decisions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_short = is_short(window);
        let (least, sides, ends) = match (is_short, self.least) {
            (false, _) => (62., 20., 6.),
            (true, None) => (52., 20., 6.),
            (true, Some(least)) => (least, 16., 3.),
        };
        let last = self.all.len().saturating_sub(1);
        let rows: Vec<_> = self
            .all
            .into_iter()
            .enumerate()
            .map(|(ix, one)| {
                let touch = Touch::on(one.id.clone(), window, cx);
                let leads = one.click.is_some();
                let p = cx.colors();
                let over = if leads { touch.over } else { 0. };
                let row = div()
                    .id(one.id)
                    .relative()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(20.))
                    .min_h(px(least))
                    .px(px(sides))
                    .py(px(ends))
                    .when(ix == 0, |row| row.rounded_t(px(9.)))
                    .when(ix == last, |row| row.rounded_b(px(9.)))
                    .bg(p.surface_2.opacity(over))
                    .when(ix > 0, |row| {
                        let line = div().absolute().top_0().left(px(20.)).right(px(20.));
                        row.child(line.h(px(1.)).bg(p.line))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(110.))
                            .gap(px(2.))
                            .child(
                                text(one.name.clone())
                                    .style(Type::of(15., 510, 22.))
                                    .wrap()
                                    .color(p.fg_2),
                            )
                            .children(one.note.map(|note| {
                                let line = if is_short { 16. } else { 18. };
                                text(note)
                                    .style(Type::of(13., 480, line))
                                    .wrap()
                                    .color(p.fg_muted)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .min_w_0()
                            .gap(px(if one.end.is_some() { 8. } else { 10. }))
                            .children((!one.value.is_empty()).then(|| {
                                let color = if one.is_fixed { p.fg_muted } else { p.fg };
                                value(one.value.clone(), one.under, color, is_short, cx)
                            }))
                            .children(one.praise.map(|words| praise(words, cx)))
                            .children(one.turns.map(|on| checkbox("box", "", on).large().still()))
                            .children(one.end)
                            .when(leads && one.turns.is_none(), |end| {
                                let arrow = icon(Icon::ChevronRight, 18., p.fg_muted);
                                end.child(div().flex_none().ml(px(4.)).child(arrow))
                            }),
                    );
                if !leads {
                    return row;
                }
                let row = row.children(touch.ring_inside(9., cx));
                let name = format!("{}: {}", one.name, one.value);
                let role = match one.turns {
                    Some(_) => Role::CheckBox,
                    None => Role::Button,
                };
                let row = touch.follow(row, name.into(), role, one.click, cx);
                match one.turns {
                    Some(true) => row.aria_toggled(Toggled::True),
                    Some(false) => row.aria_toggled(Toggled::False),
                    None => row,
                }
            })
            .collect();
        let p = cx.colors();
        div()
            .flex()
            .flex_col()
            .mt(px(if is_short { 14. } else { 24. }))
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .children(rows)
    }
}
