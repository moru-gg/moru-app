//! The line above all packs: the one that somebody most likely comes for, and what there is to do about it.

use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative, size,
};
use moru_frame::words as common;
use moru_ui::{Colors, Icon, Touch, Type, button, how_many, icon, picture, pressable, text};

use crate::{
    Home,
    data::{Library, Pack},
    grid::{Fit, Laid},
    group::Group,
    menu::Of,
    status::{Deed, Lead},
};

const HIGH: f32 = 34.;

pub fn lead(
    home: &Home,
    library: &Library,
    laid: &Laid,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let fit = laid.fit;
    let (gap, sides) = match fit >= Fit::Narrow {
        true => (8., 9.),
        false => (14., 12.),
    };
    let line = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(gap))
        .h(px(laid.line))
        .px(px(sides))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line);
    let Some(pack) = home.leading(library) else {
        // Nothing to lead to: how many there are.
        let count = library.packs.len().to_string();
        let name = text(common::PACKS.say(cx)).style(Type::of(15., 700, 22.));
        let named = div().flex().items_center().gap(px(4.));
        return line.child(named.child(name.color(p.fg)).child(how_many(count, cx)));
    };
    let has_groups = home.group != Group::All || !crate::group::made(library).is_empty();
    let has_downloads = home.has_downloads(cx);
    let lead = Lead::of(pack, library, home.side(cx), home.group != Group::All, cx);
    // Under the pointer or the keyboard a card has the button that is first, and so has its menu.
    let menu = home.menu.as_ref().map(|menu| &menu.of);
    let is_at_card = home.over.is_some() || matches!(menu, Some(Of::Pack(_)));
    let is_led = !is_at_card && !home.has_ring(window) && !has_downloads;
    let deeds: Vec<_> = lead
        .deeds
        .iter()
        .enumerate()
        .map(|(ix, &(deed, is_first))| {
            // What is on its way is seen beside this already.
            let deed = match deed {
                Deed::Downloads if has_downloads => Deed::Details,
                deed => deed,
            };
            let key = pack.key().clone();
            let act = cx.listener(move |home, _: &ClickEvent, window, cx| {
                home.does(&key, deed, window, cx)
            });
            let button = button(("lead", ix), lead.label(deed, cx))
                .tall(if fit == Fit::Least { 23. } else { 36. })
                .lettering(if fit >= Fit::Narrow { 13. } else { 14. })
                .wide()
                .when(fit < Fit::Slim, |button| button.icon(deed.icon()))
                .when(fit >= Fit::Narrow, |button| {
                    button.sides(if fit >= Fit::Bare { 7. } else { 10. })
                })
                .when(is_first && is_led, |button| button.primary())
                .on_click(act);
            div()
                .flex_none()
                .when(is_first && fit < Fit::Narrow, |slot| slot.min_w(px(112.)))
                .child(button)
        })
        .collect();
    let to_page = |key: &SharedString| {
        let key = key.clone();
        cx.listener(move |home, _: &ClickEvent, window, cx| {
            home.does(&key, Deed::Details, window, cx)
        })
    };
    let (open, read) = (to_page(pack.key()), to_page(pack.key()));
    let name = name(pack, fit, has_groups, open, window, cx);
    let style = match fit {
        Fit::Slim | Fit::Bare | Fit::Least => Type::of(13., 400, 18.),
        Fit::Narrow => Type::of(14., 400, 22.),
        _ => Type::of(15., 400, 22.),
    };
    let touch = Touch::on("lead-words", window, cx).passed();
    let says = pressable("lead-words", lead.words.clone(), &touch, cx)
        .relative()
        .min_w_0()
        .on_click(read)
        .child(
            text(lead.words.clone())
                .style(style)
                .tabular()
                .ellipsis()
                .color(p.fg_2),
        )
        .when(touch.over > 0., |says| says.child(underline(cx)));
    let content = div().flex().flex_1().min_w_0();
    let content = match fit {
        Fit::Slim | Fit::Bare | Fit::Least => content.flex_col(),
        Fit::Narrow => content.items_center().gap(px(7.)),
        _ => content.items_center().gap(px(12.)),
    };
    let deeds = match fit {
        // One below the other, at the right.
        Fit::Least => div().flex_col().items_end().children(deeds),
        Fit::Bare => div().items_center().gap(px(5.)).children(deeds),
        _ => div().items_center().gap(px(8.)).children(deeds),
    };
    line.child(content.child(name).child(says))
        .child(deeds.flex().flex_none())
}

fn underline(cx: &Context<Home>) -> Div {
    let line = div().absolute().left_0().right_0().bottom(px(2.));
    line.h(px(1.)).bg(cx.colors().fg_2)
}

fn name(
    pack: &Pack,
    fit: Fit,
    has_groups: bool,
    open: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> AnyElement {
    let touch = Touch::on("lead-pack", window, cx);
    let p = cx.colors();
    let called = |size: f32, line: f32| {
        text(pack.name.clone())
            .style(Type {
                tracking: -0.01,
                ..Type::of(size, 670, line)
            })
            .ellipsis()
            .color(p.fg)
    };
    let link = pressable("lead-pack", pack.name.clone(), &touch, cx)
        .relative()
        .flex()
        .items_center()
        .min_w_0()
        .rounded(px(6.))
        .on_click(open)
        .children(touch.ring(6., cx));
    if fit >= Fit::Slim {
        let name = div().min_w_0().child(called(15., 18.));
        return link.child(name).into_any_element();
    }
    let mark: AnyElement = match &pack.icon {
        Some(mark) => picture(mark.path.clone())
            .made_for(size(px(HIGH), px(HIGH)))
            .round(6.)
            .size(px(HIGH))
            .into_any_element(),
        None => div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(HIGH))
            .rounded(px(6.))
            .bg(p.bg_deep)
            .child(icon(Icon::Package, 20., p.cream))
            .into_any_element(),
    };
    let (gap, size) = match fit {
        Fit::Narrow => (7., 15.),
        _ => (12., 16.),
    };
    link.gap(px(gap))
        .h(px(HIGH))
        // Where there is little room the name gives way before what is said of the pack.
        .map(|name| match has_groups && fit >= Fit::Snug {
            true => name.flex_none().max_w(relative(0.4)),
            false => name.max_w(relative(0.44)),
        })
        .child(div().flex_none().size(px(HIGH)).child(mark))
        .child(div().min_w_0().child(called(size, 22.)))
        .into_any_element()
}
