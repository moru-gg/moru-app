//! How thorough it is, and whether it may take its time for half the price.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};
use moru_frame::{Word, words::language};
use moru_ui::{
    Breadth, Choice, Colors, Touch, Type, choice, choices, is_short, praise, pressable, question,
    text, toggle,
};

use super::{find, offer, page, quote};
use crate::{
    Workbench,
    data::{Act, Blocked, Cost, Offer, PayerKind, Preset, Reads, Slow, Span, Start},
    figures, words,
};

pub fn name(preset: Preset) -> Word {
    match preset {
        Preset::Quick => words::QUICK,
        Preset::Balanced => words::BALANCED,
        Preset::Best => words::BEST,
    }
}

/// What it does, whoever does it.
pub fn does(preset: Preset) -> Word {
    match preset {
        Preset::Quick => words::QUICK_DOES,
        Preset::Balanced => words::BALANCED_DOES,
        Preset::Best => words::BEST_DOES,
    }
}

/// The same by the names of those who do it.
fn done_by(offer: &Offer, cx: &App) -> SharedString {
    let by = words::with(&offer.model, cx);
    match &offer.reads {
        Reads::Odd => words::fill(words::QUICK_BY, &[("by", &by)], cx),
        Reads::All(Some(review)) if *review == offer.model => {
            words::fill(words::ALL_BY, &[("by", &by)], cx)
        }
        Reads::All(Some(review)) => {
            let review = words::with(review, cx);
            words::fill(words::TWO_BY, &[("by", &by), ("review", &review)], cx)
        }
        Reads::All(None) => does(offer.preset).say(cx),
    }
}

/// What it costs and how long it takes, for the end of a row.
pub fn takes(cost: &Cost, minutes: Option<Span>, cx: &App) -> (SharedString, SharedString) {
    let time = minutes.map(|minutes| figures::duration(minutes, language(cx)).into());
    let price = match (cost.payer.kind, cost.usd) {
        _ if cost.unpriced.is_some() => words::NO_PRICE.say(cx),
        (PayerKind::Free, _) => {
            let depends = || words::TIME_DEPENDS.say(cx);
            return (words::FREE.say(cx), time.unwrap_or_else(depends));
        }
        (PayerKind::Plan, _) => words::NOTHING_EXTRA.say(cx),
        (_, Some(usd)) => figures::about(usd, language(cx)).into(),
        (_, None) => words::NO_ESTIMATE.say(cx),
    };
    (price, time.unwrap_or_default())
}

pub fn view(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let all = [Preset::Quick, Preset::Balanced, Preset::Best];
    let rows = all.map(|preset| row(start, preset, cx)).into();
    let slow = offer(start).and_then(|offer| offer.slow.as_ref());
    let slow = slow.map(|slow| slowly(slow, start.slow, window, cx));
    page(
        "start-care",
        screen,
        start,
        Breadth::Question,
        684.,
        window,
        cx,
    )
    .child(question(words::CARE_TITLE.say(cx), window))
    .child(choices(rows, window))
    .children(slow)
    .into_any_element()
}

fn row(start: &Start, preset: Preset, cx: &mut Context<Workbench>) -> Choice {
    let is_counting = start.blocked == Some(Blocked::Counting);
    let on = preset == start.chosen;
    let id = match preset {
        Preset::Quick => "quick",
        Preset::Balanced => "balanced",
        Preset::Best => "best",
    };
    let offer = find(start, preset);
    let note = offer.map_or_else(|| does(preset).say(cx), |offer| done_by(offer, cx));
    let row = choice(id, name(preset).say(cx), on)
        .note(note)
        .on_click(cx.listener(move |screen, _, window, cx| {
            if !on {
                screen.act(Act::Choose(preset), cx)
            }
            screen.step_back_from_page(window, cx);
        }));
    let row = match preset {
        Preset::Balanced => row.praise(words::RECOMMENDED.say(cx)),
        _ => row,
    };
    match offer.filter(|_| !is_counting) {
        Some(offer) => {
            let (cost, minutes) = quote(offer, start.slow);
            let (price, time) = takes(cost, minutes, cx);
            row.price(price, time)
        }
        None => row,
    }
}

/// In the batches of whoever runs the AI, for whatever is chosen above.
fn slowly(
    slow: &Slow,
    on: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> impl IntoElement + use<> {
    let touch = Touch::on("slow", window, cx);
    let is_short = is_short(window);
    let (price, time) = takes(&slow.cost, slow.minutes, cx);
    let p = cx.colors();
    let (ground, edge) = match on {
        true => (p.sage_soft, p.sage),
        false => (
            touch.shade(p.surface, p.surface_2),
            touch.shade(p.line, p.line_strong),
        ),
    };
    let (sides, ends, above, gap) = match is_short {
        true => (16., 8., 9., 1.),
        false => (20., 14., 18., 4.),
    };
    let column = || div().flex().flex_col().gap(px(gap));
    let title = text(words::SLOW.say(cx)).style(Type::of(17., 660, 24.));
    let small = Type::of(14., 450, 21.);
    let toggled = if on { Toggled::True } else { Toggled::False };
    let state = if on { words::ON } else { words::OFF };
    pressable("slow", words::SLOW.say(cx), &touch, cx)
        .role(Role::Switch)
        .aria_toggled(toggled)
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(Act::SetSlow(!on), cx)))
        .relative()
        .flex()
        .items_center()
        .gap(px(16.))
        .mt(px(above))
        .px(px(sides))
        .py(px(ends))
        .rounded(px(8.))
        .bg(ground)
        .border_1()
        .border_color(edge)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(title)
                        .child(praise(words::HALF_PRICE.say(cx), cx)),
                )
                .child(
                    text(words::SLOW_IS.say(cx))
                        .style(small)
                        .wrap()
                        .color(p.fg_2),
                ),
        )
        .child(
            column()
                .flex_none()
                .items_end()
                .child(text(price).style(Type::of(15., 660, 24.)).tabular())
                .when(!time.is_empty(), |end| {
                    end.child(text(time).style(small).tabular().color(p.fg_2))
                }),
        )
        .child(
            toggle("slow-toggle", words::SLOW.say(cx), on)
                .says(state.say(cx))
                .still(),
        )
        .children(touch.ring(8., cx))
}
