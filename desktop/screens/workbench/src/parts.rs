//! What more than one stage of a translation is made of.

use gpui::{
    AnyElement, App, AvailableSpace, Context, Div, ElementId, FocusHandle, Hsla,
    InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, canvas, div, point,
    prelude::FluentBuilder, px, size,
};
use moru_frame::words::{self as common, language};
use moru_ui::{
    Colors, Curve, Icon, Mood, Moving, Notice, Room, Touch, Type, icon, notice, picture, pressable,
    shadow, text,
};

use crate::{
    Workbench,
    data::{Act, Cost, Pack, PayerKind, Problem, Span},
    figures, words,
};

/// Whether things stand closer together, because the window is a small one.
pub fn is_small(window: &Window) -> bool {
    let height = f32::from(window.viewport_size().height);
    Room::of(window).is_compact() || height <= 620.
}

/// How far something that has just come is there, and how far it is still below its place.
pub fn arriving(
    id: impl Into<ElementId>,
    from: f32,
    window: &mut Window,
    cx: &mut App,
) -> (f32, f32) {
    let along = window.use_keyed_state(ElementId::from((id.into(), "arriving")), cx, |_, cx| {
        let mut along = Moving::at(0., moru_ui::BASE, Curve::Out);
        along.go(1., cx);
        along
    });
    let along = along.read(cx).frame(window, cx);
    (along, from * (1. - along))
}

/// Draws the view again once a second for as long as this is asked for, where something tells the time.
pub fn each_second(window: &mut Window, cx: &mut App) {
    struct Ticks(
        #[expect(dead_code, reason = "it ticks for as long as it is kept")] gpui::Task<()>,
    );
    let view = window.current_view();
    window.use_keyed_state("each-second", cx, |_, cx| {
        Ticks(cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                cx.update(|cx| cx.notify(view));
            }
        }))
    });
}

/// The picture of a pack, or the first letters of its name.
pub fn emblem(pack: &Pack, size: f32, cx: &App) -> AnyElement {
    let p = cx.colors();
    let round = (size * 0.2).round().min(9.);
    if let Some(path) = &pack.icon {
        return picture(path.clone())
            .round(round)
            .size(px(size))
            .flex_none()
            .into_any_element();
    }
    let frame = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(round))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line);
    if pack.map {
        return frame
            .child(icon(Icon::Map, (size * 0.46).round().max(12.), p.cream))
            .into_any_element();
    }
    let letters: String = pack
        .name
        .split(|letter: char| !letter.is_alphanumeric())
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    frame
        .child(
            text(letters)
                .size(match size {
                    ..22. => 9.,
                    ..30. => 12.,
                    _ => 14.5,
                })
                .bold()
                .tracking(-0.03)
                .color(p.cream),
        )
        .into_any_element()
}

/// The buttons of a stage.
pub fn actions() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .mt(px(4.))
}

/// A notice with an icon at its start.
pub fn told(mood: Mood, mark: Icon, body: Vec<AnyElement>, cx: &App) -> Notice {
    let color = mood.color(cx.colors());
    notice(mood).child(
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .child(div().mt(px(1.)).child(icon(mark, 16., color)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.))
                    .min_w_0()
                    .children(body),
            ),
    )
}

pub fn told_title(words: SharedString) -> AnyElement {
    text(words)
        .style(Type::SMALL)
        .bold()
        .wrap()
        .into_any_element()
}

pub fn told_more(words: SharedString, cx: &App) -> AnyElement {
    text(words)
        .style(Type::NOTE)
        .wrap()
        .color(cx.colors().fg_2)
        .into_any_element()
}

/// What went wrong, with the raw reason folded under it.
pub fn went_wrong<Screen: Folds>(
    id: &'static str,
    problem: &Problem,
    screen: &Screen,
    cx: &mut Context<Screen>,
) -> AnyElement {
    went_wrong_with(id, words::problem(problem, cx), &problem.detail, screen, cx)
        .into_any_element()
}

pub fn went_wrong_with<Screen: Folds>(
    id: &'static str,
    words: SharedString,
    detail: &SharedString,
    screen: &Screen,
    cx: &mut Context<Screen>,
) -> Notice {
    let mut body = vec![told_title(words)];
    body.extend(raw(id, detail, screen, cx));
    told(Mood::Danger, Icon::Alert, body, cx)
}

/// Who knows what is unfolded on it.
pub trait Folds: 'static + Sized {
    fn is_unfolded(&self, id: &str) -> bool;
    fn unfold(&mut self, id: &'static str, cx: &mut Context<Self>);
}

/// The raw reason of something that went wrong, folded until it is asked for.
pub fn raw<Screen: Folds>(
    id: &'static str,
    detail: &SharedString,
    screen: &Screen,
    cx: &mut Context<Screen>,
) -> Option<AnyElement> {
    if detail.is_empty() {
        return None;
    }
    let open = screen.is_unfolded(id);
    Some(
        fold(id, common::DETAILS.say(cx), open, cx)
            .when(open, |fold| fold.child(as_said(detail, cx)))
            .into_any_element(),
    )
}

/// That reason, under what unfolded it.
pub fn as_said(detail: &SharedString, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .mt(px(8.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(6.))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line_soft)
        .child(
            text(detail.clone())
                .style(Type::KEY)
                .leading(1.5)
                .wrap()
                .color(p.fg_2),
        )
}

/// A line that unfolds what stands behind it.
pub fn fold<Screen: Folds>(
    id: &'static str,
    label: SharedString,
    open: bool,
    cx: &mut Context<Screen>,
) -> Div {
    let p = cx.colors();
    let mark = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let turn =
        cx.listener(move |screen: &mut Screen, _: &gpui::ClickEvent, _, cx| screen.unfold(id, cx));
    div().flex().flex_col().mt(px(2.)).child(
        div().flex().child(
            quiet(id, label.clone(), turn, cx)
                .flex()
                .items_center()
                .gap(px(4.))
                .child(icon(mark, 11., p.fg_muted))
                .child(text(label).style(Type::NOTE).semibold().color(p.fg_muted)),
        ),
    )
}

/// Words that can be pressed. The keyboard gets to them as to a button.
pub fn quiet(
    id: impl Into<ElementId>,
    name: SharedString,
    press: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let ring = cx.colors().cream;
    div()
        .id(id)
        .role(gpui::accesskit::Role::Button)
        .aria_label(name)
        .tab_index(0)
        .rounded(px(4.))
        .focus_visible(move |words| words.shadow(focus_ring(ring)))
        .cursor_pointer()
        .on_click(press)
}

/// The ring of what is too small for one of its own around it.
fn focus_ring(color: Hsla) -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow::new(px(0.), px(0.), color).spread_radius(px(2.))]
}

/// Where a map's resource pack is chosen: what opens it goes inside, and the two ways hang under that.
pub fn pack_menu(screen: &Workbench, window: &mut Window, cx: &mut Context<Workbench>) -> Div {
    let holder = div().relative().flex();
    let Some(menu) = screen.pack_menu() else {
        return holder;
    };
    let p = cx.colors();
    let (over, ring) = (p.surface_2, p.cream);
    let [zip, folder] = &menu.options;
    let option = |id: &'static str,
                  zip: bool,
                  title: SharedString,
                  about: SharedString,
                  at: &FocusHandle| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(title.clone())
            .track_focus(&at.clone().tab_stop(true))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.))
            .min_h(px(44.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |option| option.bg(over))
            .focus_visible(move |option| option.shadow(focus_ring(ring)))
            .on_click(cx.listener(move |screen, _, window, cx| {
                screen.close_pack_menu(window, cx);
                screen.act(Act::ChooseMapPack { zip }, cx);
            }))
            .child(text(title).style(Type::SMALL).bold())
            .child(text(about).style(Type::NOTE).color(p.fg_muted))
    };
    let options = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(option(
            "zip",
            true,
            "ZIP".into(),
            words::PACK_ZIP_IS.say(cx),
            zip,
        ))
        .child(option(
            "folder",
            false,
            words::PACK_FOLDER.say(cx),
            words::PACK_FOLDER_IS.say(cx),
            folder,
        ));
    let (seen, _) = arriving("map-pack-menu", 0., window, cx);
    let away = cx.weak_entity();
    let menu = div()
        .id("map-pack-menu")
        .role(Role::Menu)
        .aria_label(words::PACK_PICK.say(cx))
        .key_context("WorkbenchMenu")
        .on_action(
            cx.listener(|screen, _: &crate::Close, window, cx| screen.close_pack_menu(window, cx)),
        )
        .on_action(|_: &crate::Down, window, cx| window.focus_next(cx))
        .on_action(|_: &crate::Up, window, cx| window.focus_prev(cx))
        .opacity(seen)
        .child(options);
    holder.child(hanging(240., menu, move |_, cx| {
        away.update(cx, |screen, cx| screen.drop_pack_menu(cx)).ok();
    }))
}

/// A small window under what it is put into, over everything else. A press elsewhere is `away`.
fn hanging(
    width: f32,
    content: impl IntoElement,
    away: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    const GAP: f32 = 6.;
    let content = content.into_any_element();
    canvas(
        move |over, window, cx| {
            let p = cx.colors();
            let mut card = div()
                .w(px(width))
                .p(px(GAP - 1.))
                .rounded(px(10.))
                .bg(p.surface)
                .border_1()
                .border_color(p.line)
                .shadow(shadow(p))
                .occlude()
                .on_mouse_down_out(move |event, window, cx| {
                    // A press on what it hangs from closes it by the click that becomes.
                    if !over.contains(&event.position) {
                        away(window, cx)
                    }
                })
                .child(content)
                .into_any_element();
            let room = size(
                AvailableSpace::Definite(px(width)),
                AvailableSpace::MaxContent,
            );
            let taken = card.layout_as_root(room, window, cx);
            let whole = window.viewport_size();
            let under = over.bottom() + px(GAP);
            let top = match under + taken.height <= whole.height {
                true => under,
                false => over.top() - px(GAP) - taken.height,
            };
            let left = over.left().min(whole.width - taken.width - px(GAP));
            window.defer_draw(card, point(left, top), 1, None);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

// --- What it costs ---

/// What an offer comes to, in a word, and how much of a plan's limit that is.
pub fn price(cost: &Cost, cx: &App) -> (SharedString, Option<SharedString>) {
    if cost.unpriced.is_some() {
        return (words::PRICE_UNKNOWN.say(cx), None);
    }
    let percent = |share: f64| ((share * 100.).round().max(1.) as usize).to_string();
    match (cost.payer.kind, cost.usd) {
        (PayerKind::Free, _) => (words::FREE.say(cx), None),
        (PayerKind::Plan, _) => (
            words::NO_EXTRA_COST.say(cx),
            cost.share.map(|Span(low, high)| {
                words::fill(
                    words::PLAN_SHARE,
                    &[("low", &percent(low)), ("high", &percent(high))],
                    cx,
                )
            }),
        ),
        (_, Some(usd)) => (figures::about(usd, language(cx)).into(), None),
        (_, None) => (words::PRICE_UNKNOWN.say(cx), None),
    }
}

/// Who pays, and up to what.
pub fn cap(cost: &Cost, cx: &App) -> Option<SharedString> {
    if let Some(model) = &cost.unpriced {
        return Some(words::fill(words::CAP_UNPRICED, &[("model", model)], cx));
    }
    match (cost.payer.kind, cost.cap) {
        (PayerKind::Free, _) => Some(words::CAP_FREE.say(cx)),
        (PayerKind::Plan, _) => Some(words::CAP_PLAN.say(cx)),
        (_, None) => None,
        (kind, Some(cap)) => {
            let cap = figures::at_most(cap, language(cx));
            Some(match (&cost.payer.account, kind) {
                (Some(account), PayerKind::Organization) => words::fill(
                    words::CAP_ORGANIZATION,
                    &[("cap", &cap), ("org", account)],
                    cx,
                ),
                _ => words::fill(
                    words::CAP_PAID,
                    &[("cap", &cap), ("payer", &cost.payer.provider)],
                    cx,
                ),
            })
        }
    }
}

/// What a button that asks an AI comes to, for right beside it.
pub fn price_note(cost: &Cost, cx: &App) -> SharedString {
    let (price, _) = price(cost, cx);
    match cap(cost, cx) {
        Some(cap) if cost.usd.is_some() => format!("{price}, {cap}").into(),
        Some(cap) => cap,
        None => price,
    }
}

/// A word in a line of others that leads to more, with a sign of some size behind it. One that stands for itself is as
/// bright as text.
pub fn small_link(
    id: &'static str,
    words: SharedString,
    (sign, size): (Icon, f32),
    style: Type,
    press: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    let is_quiet = style.weight < 600;
    let color = touch.shade(if is_quiet { p.fg_2 } else { p.fg }, p.fg);
    pressable(id, words.clone(), &touch, cx)
        .on_click(press)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .px(px(6.))
        .py(px(5.))
        .rounded(px(6.))
        .child(text(words).style(style).color(color))
        .child(icon(sign, size, color))
        .children(touch.ring(6., cx))
}
