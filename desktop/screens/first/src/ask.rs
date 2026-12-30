//! 「무엇을 하러 오셨나요?」: the two things moru is for, and what each looks like.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::Side;
use moru_ui::{
    Breadth, Colors, Icon, Touch, Type, icon, is_short, pressable, scroll, text, turning,
};

use crate::{First, words};

/// Between the two cards.
const BETWEEN: f32 = 18.;
/// Between the edge of a card and its picture.
const AROUND: f32 = 16.;
/// How wide the example is at most.
const EXAMPLE: f32 = 348.;

/// Rooms that a low window has less of.
struct Rooms {
    above: f32,
    below: f32,
    /// Between the question, the cards and the way past them.
    gap: f32,
    /// How high the upper part of a card is.
    art: f32,
    /// How high the lower one is at least, and how far its words stay from its edges.
    least: f32,
    sides: f32,
    ends: f32,
    /// Over what moru has found out.
    note: f32,
}

impl Rooms {
    fn of(window: &Window) -> Self {
        if is_short(window) {
            return Self {
                above: 12.,
                below: 16.,
                gap: 16.,
                art: 198.,
                least: 106.,
                sides: 16.,
                ends: 12.,
                note: 8.,
            };
        }
        // In a wide window the cards are wider, and their pictures as much higher.
        let art = Breadth::Question.of(window);
        Self {
            above: 20.,
            below: 42.,
            gap: 24.,
            art: art.map_or(214., |(_, question)| question * 0.32),
            least: 124.,
            sides: 20.,
            ends: 18.,
            note: 14.,
        }
    }
}

struct Way {
    id: &'static str,
    side: Side,
    title: SharedString,
    about: SharedString,
    /// What moru has found out about it by itself.
    note: Option<SharedString>,
    art: AnyElement,
}

/// How wide both cards are together.
fn width(window: &Window) -> f32 {
    let whole = f32::from(window.viewport_size().width);
    let wide = Breadth::First.of(window);
    wide.map_or_else(|| (whole - 60.).min(860.), |(_, width)| width)
}

pub fn ask(first: &First, window: &mut Window, cx: &mut Context<First>) -> AnyElement {
    let rooms = Rooms::of(window);
    let card = (width(window) - BETWEEN) / 2.;
    // Without the lines at its edges.
    let inside = card - 2. - AROUND * 2.;
    let (library, here) = (first.library(cx), first.here(cx));
    let count = library.packs.len();
    let note = (count > 0 && !library.looking).then(|| words::found(count, cx));
    let ways = [
        Way {
            id: "to-play",
            side: Side::Play,
            title: words::PLAY.say(cx),
            about: words::play(here.language.as_ref(), cx),
            note,
            art: first.tiles.draw(inside, window, cx).into_any_element(),
        },
        Way {
            id: "to-translate",
            side: Side::Translate,
            title: words::TRANSLATE.say(cx),
            about: words::translate(here.language.as_ref(), cx),
            note: here.has_translated.then(|| words::BEFORE.say(cx)),
            art: example(cx).into_any_element(),
        },
    ];
    let front = first.front(cx);
    let ways = ways.map(|way| {
        let is_front = way.side == front;
        card_of(way, is_front, card, &rooms, window, cx)
    });
    let (seen, aside) = match first.turn {
        Some(turn) => turning("question", turn, window, cx),
        None => (1., px(0.)),
    };
    let title = text(words::TITLE.say(cx)).style(Type {
        tracking: -0.025,
        ..Type::of(28., 700, 35.)
    });
    let content = div()
        .relative()
        .left(aside)
        .opacity(seen)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(rooms.gap))
        .child(title.balanced().centered().color(cx.colors().fg))
        .child(div().flex().gap(px(BETWEEN)).children(ways))
        .child(first.later(cx));
    scroll("question", &first.scroll)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .w_full()
                .min_h_full()
                .pt(px(rooms.above))
                .pb(px(rooms.below))
                .child(content),
        )
        .into_any_element()
}

fn card_of(
    way: Way,
    is_front: bool,
    width: f32,
    rooms: &Rooms,
    window: &mut Window,
    cx: &mut Context<First>,
) -> impl IntoElement + use<> {
    const RADIUS: f32 = 10.;
    let touch = Touch::on(way.id, window, cx);
    if is_front {
        touch.come_first(window, cx);
    }
    let p = cx.colors();
    let (edge, ground) = match is_front {
        true => (p.sage, touch.shade(p.surface, p.surface_2)),
        false => (touch.shade(p.line, p.sage), p.surface),
    };
    let side = way.side;
    let art = div()
        .flex()
        .flex_col()
        .justify_center()
        .h(px(rooms.art))
        .px(px(AROUND))
        .rounded_t(px(RADIUS - 1.))
        .bg(p.bg_deep)
        .border_b_1()
        .border_color(p.line_soft)
        .child(way.art);
    let go = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.))
        .rounded_full()
        .map(|go| match is_front {
            true => go.bg(p.sage).child(icon(Icon::ArrowRight, 16., p.on_sage)),
            false => {
                go.border_1()
                    .border_color(p.line_strong)
                    .child(icon(Icon::ArrowRight, 16., p.fg))
            }
        });
    let title = text(way.title.clone()).style(Type {
        tracking: -0.025,
        ..Type::of(20., 700, 26.)
    });
    let about = text(way.about.clone()).style(Type::of(15., 460, 22.));
    let body = div()
        .flex()
        .flex_col()
        .min_h(px(rooms.least))
        .px(px(rooms.sides))
        .py(px(rooms.ends))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(title.color(p.fg))
                .child(go),
        )
        .child(div().mt(px(2.)).child(about.wrap().color(p.fg_2)))
        .children(way.note.map(|note| {
            let note = text(note).style(Type::of(14., 500, 18.));
            div().mt(px(rooms.note)).child(note.wrap().color(p.ok))
        }));
    pressable(way.id, format!("{}: {}", way.title, way.about), &touch, cx)
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(width))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(edge)
        .bg(ground)
        .child(art)
        .child(body)
        .children(touch.ring(RADIUS, cx))
        .on_click(cx.listener(move |first, _, window, cx| first.choose(side, window, cx)))
}

/// Something in the game, before it is translated and after.
fn example(cx: &Context<First>) -> Div {
    let [before, after] = words::EXAMPLE;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .w_full()
        .max_w(px(EXAMPLE))
        .mx_auto()
        .child(tip(before, false, cx))
        .child(icon(Icon::Sort, 16., cx.colors().cream))
        .child(tip(after, true, cx))
}

/// What the game shows of a thing under the pointer.
fn tip([name, says, adds]: [&'static str; 3], is_after: bool, cx: &Context<First>) -> Div {
    let p = cx.colors();
    let (edge, words, last) = match is_after {
        true => (p.cream, p.fg, p.ok),
        false => (p.line, p.fg_2, p.fg_muted),
    };
    let line = |words, color| text(words).style(Type::GAME).ellipsis().color(color);
    let sign = div()
        .flex_none()
        .p(px(4.))
        .size(px(28.))
        .bg(p.bg_deep)
        .child(icon(Icon::Ward, 20., p.cream));
    div()
        .flex()
        .items_start()
        .gap(px(10.))
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(2.))
        .border_2()
        .border_color(edge)
        .bg(p.surface)
        .child(sign)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(line(name, words))
                .child(line(says, words))
                .child(line(adds, last)),
        )
}
