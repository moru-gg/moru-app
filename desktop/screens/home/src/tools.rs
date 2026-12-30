//! The line above the packs: what finds one among them, how to get more, in which order they come, which are shown and how
//! large.

use gpui::{
    App, ClickEvent, Context, Div, Hsla, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};
use moru_frame::{Place, Side, Word};
use moru_ui::{Colors, Icon, Item, Touch, Type, button, clear, icon, pressable, text};

use crate::{
    Home,
    data::{Act, By, CardSize, Library},
    grid::{Fit, Laid},
    group,
    menu::{Of, Tool},
    words,
};

pub fn tools(
    home: &mut Home,
    library: &Library,
    laid: &Laid,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let (fit, side) = (laid.fit, home.side(cx));
    let groups = group::filter(home, library, fit, window, cx);
    let has_groups = groups.is_some();
    let sides = match fit {
        Fit::Wide | Fit::Snug => None,
        Fit::Tight | Fit::Narrow | Fit::Slim => Some(10.),
        Fit::Bare | Fit::Least => Some(7.),
    };
    let is_bare = fit == Fit::Least;
    home.search
        .update(cx, |field, cx| field.set_room(sides, is_bare, cx));
    let find = div().child(home.search.clone());
    let find = match fit {
        Fit::Wide => find.flex_none().w(px(200.)),
        Fit::Snug => find.flex_none().w(px(176.)),
        Fit::Tight | Fit::Narrow => find.flex_none().w(px(148.)),
        Fit::Slim | Fit::Bare => find.flex_1().min_w(px(92.)),
        Fit::Least => find.flex_1().min_w_0(),
    };
    let more = |id: &'static str, label: Word, sign: Icon, place: Place| {
        button(id, label.say(cx))
            .in_row()
            .when(fit >= Fit::Snug, |button| {
                button.sides(if fit >= Fit::Bare { 7. } else { 8. })
            })
            .when(fit >= Fit::Narrow, |button| button.lettering(13.))
            .when(fit < Fit::Bare, |button| button.icon(sign))
            .on_click(cx.listener(move |home, _: &ClickEvent, window, cx| {
                home.go(place.clone(), window, cx)
            }))
    };
    let import = more("import", words::IMPORT, Icon::Folder, Place::Import);
    let create = more("create", words::CREATE, Icon::Plus, Place::Create);
    let has_drop = match fit {
        Fit::Least => false,
        Fit::Bare => !has_groups,
        _ => true,
    };
    let drop = (side == Side::Translate && has_drop).then(|| {
        // What is said, and the room at its sides.
        let says = match fit {
            Fit::Snug if has_groups => Some((words::DROP_SHORT, 7.)),
            Fit::Wide | Fit::Snug => Some((words::DROP_HERE, 12.)),
            Fit::Tight | Fit::Narrow => Some((words::DROP_SHORT, 7.)),
            Fit::Slim | Fit::Bare | Fit::Least => None,
        };
        drop_here(says, window, cx).into_any_element()
    });
    let are_behind = fit >= Fit::Narrow || has_groups && fit >= Fit::Tight;
    let orders = match are_behind {
        true => {
            let has_words = !has_groups && fit < Fit::Slim;
            order_button(home, library.orders.on(side), has_words, window, cx).into_any_element()
        }
        false => orders(library.orders.on(side), side, fit, window, cx).into_any_element(),
    };
    let sizes = size_button(home, fit, window, cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(match fit {
            Fit::Wide => 10.,
            Fit::Snug | Fit::Tight | Fit::Narrow => 7.,
            Fit::Slim | Fit::Bare => 6.,
            Fit::Least => 4.,
        }))
        .h(px(laid.line))
        .child(find)
        .child(import)
        .children(drop)
        .child(div().flex_none().ml_auto().child(orders))
        .children(groups)
        .child(create)
        .child(sizes)
}

/// A button that opens a menu below it, without what stands on it.
pub(crate) fn opener(
    home: &Home,
    tool: Tool,
    name: impl Into<SharedString>,
    edge: Hsla,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> Stateful<Div> {
    let id = match tool {
        Tool::Groups => "group",
        Tool::Orders => "orders",
        Tool::Sizes => "card-size",
    };
    let is_open = home.has_open(&Of::Tool(tool));
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    let edge = match is_open {
        true => p.cream,
        false => touch.shade(edge, p.fg_muted),
    };
    let view = cx.entity();
    let place = canvas(
        move |bounds, _, cx| view.update(cx, |home, _| home.tools[tool as usize] = bounds),
        |_, _, _, _| {},
    );
    pressable(id, name, &touch, cx)
        .aria_expanded(is_open)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .h(px(34.))
        .rounded(px(6.))
        .bg(touch.shade(p.surface, p.surface_2))
        .border_1()
        .border_color(edge)
        .on_click(cx.listener(move |home, _, window, cx| home.turn(tool, window, cx)))
        .child(place.absolute().inset_0())
        .children(touch.ring(6., cx))
}

/// The orders where there is no room for all of them.
fn order_button(
    home: &Home,
    now: By,
    has_words: bool,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let now = words::by(now).say(cx);
    let name = format!("{}: {now}", words::ORDER.say(cx));
    let p = cx.colors();
    let button = opener(home, Tool::Orders, name, p.line, window, cx);
    if !has_words {
        return button.w(px(34.)).child(icon(Icon::SortList, 16., p.fg_2));
    }
    let label = text(now).style(Type::of(13., 550, 17.));
    button
        .px(px(7.))
        .child(label.color(p.fg))
        .child(icon(Icon::ChevronDown, 14., p.fg_2))
}

fn size_button(
    home: &Home,
    fit: Fit,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let name = words::size_now(home.size, cx);
    let p = cx.colors();
    let button = opener(home, Tool::Sizes, name, p.line, window, cx);
    let sign = icon(Icon::Grid, 16., p.fg_2);
    if fit >= Fit::Slim {
        return button.w(px(34.)).child(sign);
    }
    let label = text(words::size(home.size).say(cx)).style(Type::of(13., 620, 17.));
    button
        .px(px(if fit >= Fit::Snug { 8. } else { 10. }))
        .child(sign)
        .child(label.color(p.fg))
        .child(icon(Icon::ChevronDown, 14., p.fg_2))
}

/// Files can be dropped anywhere in the window. This says so, and a press on it picks some.
fn drop_here(
    says: Option<(Word, f32)>,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let touch = Touch::on("drop-here", window, cx);
    let p = cx.colors();
    let here = pressable("drop-here", words::DROP_HERE.say(cx), &touch, cx);
    let here = match says {
        Some((_, sides)) => here.flex_1().min_w_0().max_w(px(450.)).px(px(sides)),
        None => here.flex_none().w(px(34.)),
    };
    here.relative()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .h(px(34.))
        .rounded(px(6.))
        .bg(touch.shade(clear(), p.surface_2))
        .border_1()
        .border_dashed()
        .border_color(p.line_strong)
        .on_click(cx.listener(|home, _, window, cx| home.pick_files(window, cx)))
        .child(icon(Icon::Upload, 16., p.fg_muted))
        .children(says.map(|(says, _)| {
            text(says.say(cx))
                .style(Type::of(14., 470, 22.))
                .ellipsis()
                .color(touch.shade(p.fg_muted, p.fg))
        }))
        .children(touch.ring(6., cx))
}

/// Pressed once more, an order puts the packs in it as they are now.
fn orders(
    now: By,
    side: Side,
    fit: Fit,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let sides = if fit >= Fit::Snug { 8. } else { 11. };
    let each = By::on(side).map(|by| {
        let is_on = by == now;
        let touch = Touch::on(("order", by as usize), window, cx);
        let p = cx.colors();
        let label = words::by(by).say(cx);
        let (ground, color) = match is_on {
            true => (p.surface_3, p.fg),
            false => (
                touch.shade(clear(), p.surface_2),
                touch.shade(p.fg_muted, p.fg),
            ),
        };
        pressable(("order", by as usize), label.clone(), &touch, cx)
            .aria_selected(is_on)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .px(px(sides))
            .rounded(px(6.))
            .bg(ground)
            .on_click(cx.listener(move |home, _, _, cx| home.order_by(by, cx)))
            .child(
                text(label)
                    .style(Type::of(13., if is_on { 640 } else { 550 }, 22.))
                    .color(color),
            )
            .children(touch.ring(6., cx))
    });
    div()
        .flex()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(6.))
        .bg(cx.colors().surface)
        .children(each)
}

impl Home {
    pub(crate) fn order_by(&mut self, by: By, cx: &mut Context<Self>) {
        let side = self.side(cx);
        self.act(Act::Order(side, by), cx);
        self.put_in_order(by, cx);
    }

    pub(crate) fn orders(&self, cx: &mut Context<Self>) -> Vec<Item> {
        let side = self.side(cx);
        let now = self.library(cx).orders.on(side);
        let orders = By::on(side).map(|by| {
            let view = cx.entity();
            let order = move |_: &mut Window, cx: &mut App| {
                view.update(cx, |home, cx| home.order_by(by, cx))
            };
            Item::new(words::by(by).say(cx), order).marked(by == now)
        });
        orders.into()
    }

    pub(crate) fn sizes(&self, cx: &mut Context<Self>) -> Vec<Item> {
        let title = Item::says(words::CARD_SIZE.say(cx));
        let sizes = CardSize::ALL.map(|size| {
            let view = cx.entity();
            let choose = move |_: &mut Window, cx: &mut App| {
                view.update(cx, |home, cx| home.choose_size(size, cx))
            };
            Item::new(words::size(size).say(cx), choose).marked(size == self.size)
        });
        [title].into_iter().chain(sizes).collect()
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.pick_to_import(window, cx))
            .ok();
    }
}
