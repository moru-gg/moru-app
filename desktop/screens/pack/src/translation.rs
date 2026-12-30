//! 「번역」: how things stand with the pack's translation, and which of its lines can't be read yet.

use gpui::{
    AnyElement, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_ui::{Breadth, Icon, button, reading};

use crate::{
    PackScreen,
    data::Pack,
    standing::Standing,
    summary::{Sizes, summary},
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

/// The mods that still have lines to translate, for the other side of a wide window.
pub fn mods(
    screen: &PackScreen,
    pack: &Pack,
    window: &mut Window,
    cx: &mut Cx,
) -> Option<AnyElement> {
    Breadth::Whole.of(window)?;
    if !Standing::of(pack).has_lines() {
        return None;
    }
    let rates = screen.rates.clone();
    let mods = rates.update(cx, |rates, cx| rates.mods(window, cx));
    mods.map(IntoElement::into_any_element)
}

/// `is_first`: what stands in the summary is what one has come for. `is_split`: [`mods`] stand beside it.
pub fn translation(
    screen: &PackScreen,
    pack: &Pack,
    is_first: bool,
    is_split: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let (standing, sizes) = (Standing::of(pack), Sizes::of(window));
    if standing == Standing::Reading {
        let packs = button("see-packs", words::SEE_PACKS.say(cx))
            .link()
            .icon(Icon::Grid)
            .on_click(cx.listener(|screen, _, window, cx| screen.back(window, cx)));
        let blank = reading("reading-pack", words::READS_IT.say(cx)).action(packs);
        return div().pt(px(sizes.pick(30., 62.))).child(blank);
    }
    let rates = screen.rates.read(cx);
    // The lines of one mod take the page.
    let shows_one = rates.shows_one();
    let above = match standing {
        Standing::Offered(_) | Standing::NotPut(_) => 10.,
        Standing::Translating(_) => 19.,
        Standing::Alone(_) => sizes.pick(10., 17.),
        Standing::IsIn { .. } => 22.,
        _ => sizes.pick(10., 16.),
    };
    div()
        .flex()
        .flex_col()
        .when(!shows_one, |page| {
            page.child(summary(screen, pack, is_first, window, cx))
        })
        .when(standing.has_lines(), |page| {
            let above = div().mt(px(if shows_one { 0. } else { above }));
            page.child(match is_split {
                true => {
                    let rates = screen.rates.clone();
                    above.children(rates.update(cx, |rates, cx| rates.kinds(window, cx)))
                }
                false => above.child(screen.rates.clone()),
            })
        })
}
