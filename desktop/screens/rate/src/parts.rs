//! The mods and packs that still have lines to translate, the most of them first.

use std::{collections::BTreeSet, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Icon, Touch, Type, button, checkbox, icon, icon_button, pressable, rows, scroll, text,
    waits,
};

use crate::{
    Rates,
    data::{Now, Of, Part, Price, Rate},
    kinds::{Sizes, count, number, title},
    words,
};

/// What holds for all rows of the list.
#[derive(Clone)]
struct List {
    screen: Entity<Rates>,
    picked: Rc<BTreeSet<Of>>,
    /// Whether some can be picked, or translated by themselves.
    can_pick: bool,
    /// They are counted again, and the numbers of before contradict what stands above.
    recounts: bool,
    sizes: Sizes,
}

/// `.mods`. Beside the kinds they are as high as what they stand in, and scroll there by themselves.
pub fn parts(
    screen: &Rates,
    rate: &Arc<Rate>,
    now: Now,
    sizes: Sizes,
    _: &mut Window,
    cx: &mut Context<Rates>,
) -> impl IntoElement + use<> {
    let recounts = matches!(now, Now::Translating(under_way) if under_way.recounts);
    let list = List {
        screen: cx.entity(),
        picked: screen.picked.clone(),
        can_pick: now == Now::Nothing,
        recounts,
        sizes,
    };
    let above = match list.picked.is_empty() {
        true => {
            let p = cx.colors();
            let note = recounts.then(|| {
                let note = text(words::RECOUNTS.say(cx)).style(Type::of(13., 450, 26.));
                note.color(p.fg_muted)
            });
            div()
                .flex()
                .gap(px(12.))
                .child(headline(words::most(&rate.languages, cx), cx))
                .children(note)
        }
        // No more room than the title had: the rows stay under the pointer.
        false if sizes.is_split => bar(screen, rate, cx),
        false => bar(screen, rate, cx).mt(px(-8.)).mb(px(-2.)),
    };
    let p = cx.colors();
    let has_examples = rate.parts.iter().any(|part| part.example.is_some());
    // Under where the names begin, behind the boxes.
    let caption = div()
        .flex()
        .flex_1()
        .min_w_0()
        .gap(px(8.))
        .when(list.can_pick, |caption| caption.pl(px(30.)))
        .child(
            div()
                .flex_none()
                .w(sizes.name)
                .child(title(words::MOD.say(cx), cx)),
        )
        .children(has_examples.then(|| {
            let example = title(words::example(&rate.languages, cx), cx);
            div().flex_1().min_w_0().child(example)
        }));
    let ([done, left], [before, behind]) = (sizes.numbers, sizes.sides);
    let titles = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(sizes.gap)
        .h(sizes.titles)
        .pl(before)
        .pr(behind)
        .border_b_1()
        .border_color(p.line)
        .child(caption)
        .child(number(title(words::in_it(&rate.languages, cx), cx), done))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .gap(px(4.))
                .w(left)
                .child(title(words::still(&rate.languages, cx), cx))
                .child(icon(Icon::Sort, 14., p.fg_muted)),
        );
    let rate = rate.clone();
    let rows = rows(
        "parts",
        rate.parts.len(),
        screen.revision,
        move |_| sizes.part,
        move |row, window, cx| part(&rate.parts[row], &list, window, cx),
    );
    let all = div().flex().flex_col();
    if !sizes.is_split {
        return all.child(above).child(titles).child(rows);
    }
    let above = div().flex_1().min_w_0().child(above);
    let rows = scroll("mods-beside", &screen.beside).child(div().pb(px(16.)).child(rows));
    all.h_full()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(36.))
                .child(above),
        )
        .child(titles)
        .child(div().flex_1().min_h_0().child(rows))
}

fn headline(words: SharedString, cx: &App) -> Div {
    let style = Type {
        tracking: -0.015,
        ..Type::of(18., 660, 26.)
    };
    let words = text(words).style(style).tabular().color(cx.colors().fg);
    div().flex_none().child(words)
}

/// `.picked-summary`: what is picked, what that would take, and the way there.
fn bar(screen: &Rates, rate: &Rate, cx: &mut Context<Rates>) -> Div {
    let picked = rate.parts.iter();
    let picked = picked.filter(|part| screen.picked.contains(&part.of));
    let lines = picked.map(|part| part.count.left()).sum();
    let price = screen.desk.read(cx).price(&screen.pack, &screen.picked);
    let said = |words: SharedString, cx: &App| {
        let words = text(words).style(Type::BODY).tabular();
        words.color(cx.colors().fg_2)
    };
    let price = match price {
        Price::Counting => Some(waits("price-of-picked").into_any_element()),
        Price::Unknown => None,
        Price::Known { cost, to } => {
            let cost = cost.say(cx);
            let cost = match to {
                Some(to) => words::costs(&cost, &to, cx),
                None => cost,
            };
            let cost = said(cost, cx).ellipsis();
            Some(div().min_w_0().child(cost).into_any_element())
        }
    };
    let go = button("translate-picked", words::TO_THE_PRICE.say(cx))
        .primary()
        .icon(Icon::Languages)
        .tall(34.)
        .lettering(14.)
        .on_click(cx.listener(|rates, _, window, cx| rates.translate_picked(window, cx)));
    let clear = icon_button("clear-picked", Icon::X, words::CLEAR.say(cx))
        .on_click(cx.listener(|rates, _, _, cx| rates.clear(cx)));
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .h(px(36.))
        .child(headline(words::chosen(screen.picked.len(), cx), cx))
        .child(div().flex_none().child(said(words::lines(lines, cx), cx)))
        .children(price)
        .child(div().flex_1())
        .child(div().flex_none().child(go))
        .child(clear)
}

fn part(part: &Part, list: &List, window: &mut Window, cx: &mut App) -> AnyElement {
    let (sizes, file) = (list.sizes, part.of.file().clone());
    let is_picked = list.picked.contains(&part.of);
    let touch = Touch::on(file.clone(), window, cx);
    let is_held = touch.holds_focus(window, cx) && window.last_input_was_keyboard();
    let on = {
        let (screen, part) = (list.screen.clone(), part.clone());
        move |act: fn(&mut Rates, &Part, &mut Window, &mut Context<Rates>)| {
            let (screen, part) = (screen.clone(), part.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                screen.update(cx, |screen, cx| act(screen, &part, window, cx));
            }
        }
    };
    let check = list.can_pick.then(|| {
        let id = SharedString::from(format!("pick {file}"));
        div()
            .id(SharedString::from(format!("room {file}")))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(26.))
            .h(px(32.))
            .ml(px(-4.))
            .cursor_pointer()
            // The room around the box is a part of it.
            .on_click({
                let pick = on(|screen, part, _, cx| screen.pick(&part.of, cx));
                move |event, window, cx| {
                    cx.stop_propagation();
                    pick(event, window, cx);
                }
            })
            .child(
                checkbox(id, part.name.clone(), is_picked)
                    .bold()
                    .on_click(on(|screen, part, _, cx| screen.pick(&part.of, cx))),
            )
    });
    let p = cx.colors();
    let name = text(part.name.clone()).style(Type::of(15., 550, 22.));
    let name = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .w(sizes.name)
        .child(div().min_w_0().child(name.ellipsis().color(p.fg)))
        .child(icon(Icon::ChevronRight, 14., p.fg_muted));
    let example = part.example.clone().map(|line| {
        let line = text(line).style(Type::of(14., 420, 22.));
        line.ellipsis().color(p.fg_2)
    });
    // It comes with the pointer. Where there is room, that is kept for it.
    let seen = if is_held { 1. } else { touch.over };
    let can_translate = list.can_pick && list.picked.is_empty();
    let only = can_translate.then(|| {
        let id = SharedString::from(format!("only {file}"));
        let only = button(id, words::ONLY_THIS.say(cx))
            .named(format!("{} {}", part.name, words::ONLY_THIS.say(cx)))
            .small()
            .tall(29.)
            .icon(Icon::Languages)
            .on_click(on(|screen, part, window, cx| {
                screen.translate_one(part.of.clone(), window, cx);
            }));
        div()
            .flex_none()
            .opacity(seen)
            .when(sizes.is_narrow, |only| only.absolute().right_0())
            .child(only)
    });
    let counted = |lines: u32| match list.recounts {
        true => SharedString::new_static("…"),
        false => words::lines(lines, cx),
    };
    let numbers = [
        (counted(part.count.done), false),
        (counted(part.count.left()), true),
    ];
    let numbers = numbers.into_iter().zip(sizes.numbers);
    let numbers = numbers.map(|((lines, is_left), width)| {
        let lines = count(lines, is_left, cx);
        let lines = if is_left {
            lines
        } else {
            lines.color(p.fg_muted)
        };
        number(lines, width)
    });
    pressable(file, part.name.clone(), &touch, cx)
        .on_click(on(|screen, part, _, cx| screen.open(part, cx)))
        .relative()
        .flex()
        .items_center()
        .gap(sizes.gap)
        .h(sizes.part)
        .pl(sizes.sides[0])
        .pr(sizes.sides[1])
        .border_b_1()
        .border_color(p.line_soft)
        .map(|row| match is_picked {
            true => row.bg(p.cream_soft),
            false => row.when(seen > 0., |row| row.bg(p.surface.opacity(seen))),
        })
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(10.))
                .min_w_0()
                .children(check)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(name)
                        .child(div().flex_1().min_w_0().children(example)),
                )
                .children(only),
        )
        .children(numbers)
        .children(touch.ring_inside(4., cx))
        .into_any_element()
}
