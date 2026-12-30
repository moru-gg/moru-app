//! The drawer that adds something: what a site has that fits this pack.

use gpui::{Focusable as _, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px};
use moru_frame::{NoCurseForge, is_korean, sites, words as common};
use moru_ui::{
    Colors, Drawer, Icon, Mood, Touch, Type, button, drawer, icon_button, pill, pressable, scroll,
    shortened, text,
};

use super::{Mods, item::emblem, words};
use crate::{
    data::{Act, Kind, Offer, Offers, Pack, Speech, State},
    parts::{looking, nothing, unread},
};

pub fn adding(
    mods: &Mods,
    pack: &Pack,
    offers: &Offers,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Mods>,
) -> Drawer {
    let (edge, line) = (cx.colors().line_soft, cx.colors().line);
    let kind = mods.kind();
    let choice = offers.has_choice.then(|| {
        let view = cx.entity();
        sites(offers.site, move |site, _, cx| {
            view.update(cx, |mods, cx| mods.find_on(site, cx))
        })
    });
    let title = match choice {
        Some(_) => words::find(kind).say(cx),
        None => words::find_on(offers.site, Some(kind), cx),
    };
    let head = div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(px(10.))
        .px(px(16.))
        .py(px(14.))
        .border_b_1()
        .border_color(edge)
        .child(
            div()
                .flex()
                .items_center()
                .when(offers.has_choice, |line| line.items_start())
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .when(offers.has_choice, |line| line.flex_wrap().min_w_0())
                        .items_center()
                        .gap(px(8.))
                        .child(text(title).size(15.).bold())
                        .children(choice)
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .gap(px(8.))
                                .child(pill(format!("MC {}", pack.minecraft), Mood::Cream))
                                .child(pill(pack.loader_name.clone(), Mood::Cream)),
                        ),
                )
                .child(
                    icon_button("close-add", Icon::X, common::CLOSE.say(cx))
                        .on_click(cx.listener(|mods, _, _, cx| mods.open_drawer(false, cx))),
                ),
        )
        .child(mods.offer_search().clone());
    let cards = offers
        .list
        .iter()
        .enumerate()
        .map(|(ix, offer)| card(kind, ix, offer, line, window, cx).into_any_element());
    let cards: Vec<_> = cards.collect();
    let instead = match (cards.is_empty(), offers.state) {
        (false, _) => None,
        (true, State::Looking) => Some(looking(cx)),
        (true, State::Failed) => {
            let why = offers.why.map_or(words::NO_ANSWER, NoCurseForge::word);
            Some(unread(why.say(cx), cx))
        }
        (true, State::Here) => Some(nothing(Icon::Search, words::NOTHING_FOUND.say(cx), cx)),
    };
    let body = scroll("offers", mods.offers_scroll()).child(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            // What answers the words before these.
            .when(offers.state == State::Looking, |list| list.opacity(0.55))
            .children(cards)
            .children(instead),
    );
    drawer("add", 500., mods.is_adding())
        .on_close(cx.listener(|mods, _, _, cx| mods.open_drawer(false, cx)))
        .first(mods.offer_search().focus_handle(cx))
        .child(head)
        .child(div().flex_1().min_h_0().child(body))
}

/// `.c-add-card`
fn card(
    kind: Kind,
    ix: usize,
    offer: &Offer,
    line: gpui::Hsla,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Mods>,
) -> impl IntoElement + use<> {
    let touch = Touch::on(offer.id.clone(), window, cx);
    let add = cx.listener({
        let id = offer.id.clone();
        move |mods: &mut Mods, _: &gpui::ClickEvent, _, cx| mods.act(Act::Add(kind, id.clone()), cx)
    });
    let speech = offer.speech.map(|speech| match speech {
        Speech::Translated(percent) => {
            pill(format!("{} {percent}%", words::READY.say(cx)), Mood::Good)
        }
        Speech::Untranslated => pill(words::UNTRANSLATED.say(cx), Mood::Warn),
        Speech::Wordless => pill(words::WORDLESS.say(cx), Mood::Plain),
    });
    let needs =
        (!offer.needs.is_empty()).then(|| pill(words::with_needed(&offer.needs, cx), Mood::Info));
    let action = match offer.installed {
        _ if offer.coming => button("add", words::COMING.say(cx)).small().disabled(true),
        true => button("add", words::INSTALLED.say(cx))
            .ghost()
            .small()
            .icon(Icon::Check)
            .disabled(true),
        false => {
            let action = button("add", words::ADD.say(cx))
                .small()
                .icon(Icon::Plus)
                .on_click(add);
            if ix == 0 { action.primary() } else { action }
        }
    };
    let p = cx.colors();
    pressable(offer.id.clone(), offer.name.clone(), &touch, cx)
        .cursor_default()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(12.))
        .px(px(13.))
        .py(px(12.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(if touch.over > 0. { line } else { p.line_soft })
        .child(
            div()
                .flex()
                .flex_1()
                .gap(px(11.))
                .min_w_0()
                .child(emblem(offer.icon.as_ref(), cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.))
                                .child(text(offer.name.clone()).style(Type::ROW).wrap().color(p.fg))
                                .child(
                                    text(shortened(offer.downloads, is_korean(cx)))
                                        .style(Type::TINY)
                                        .tabular()
                                        .color(p.fg_subtle),
                                ),
                        )
                        .child(
                            div().mt(px(2.)).child(
                                text(offer.about.say(cx))
                                    .style(Type::NOTE)
                                    .wrap()
                                    .color(p.fg_muted),
                            ),
                        )
                        .when(speech.is_some() || needs.is_some(), |about| {
                            about.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(5.))
                                    .mt(px(6.))
                                    .children(speech)
                                    .children(needs),
                            )
                        }),
                ),
        )
        .child(action)
}
