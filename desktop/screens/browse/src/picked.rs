//! The pack somebody looks at, and what getting it brings.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use moru_frame::{Place, Tab, words as common};
use moru_ui::{
    Button, Colors, Icon, Room, Type, box_title, boxed, button, fact, facts, page_main, text,
};

use crate::{Browse, data::Pack, words};

pub fn picked(
    front: Option<AnyElement>,
    pack: &Pack,
    window: &Window,
    cx: &mut Context<Browse>,
) -> impl IntoElement + use<> {
    let is_compact = Room::of(window).is_compact();
    let does = page_main(does(pack, cx), window);
    let (what, how_much) = words::besides(pack, cx);
    // All of them from the start: what comes to be known moves nothing under the pointer.
    let parts = vec![
        fact(common::MODS.say(cx), words::mods(pack, cx)),
        fact(what, how_much),
        fact(
            common::TRANSLATION.say(cx),
            words::has_translation(pack, cx),
        ),
        fact(words::SIZE.say(cx), words::whole(pack, cx)),
    ];
    let p = cx.colors();
    boxed()
        .child(
            div()
                .flex_none()
                .h(px(if is_compact { 104. } else { 170. }))
                .mb(px(16.))
                .rounded(px(6.))
                .bg(p.bg_deep)
                .children(front),
        )
        .child(box_title(pack.name.clone()))
        .child(
            div().mt(px(12.)).mb(px(15.)).child(
                text(words::version_and_author(pack))
                    .style(Type::of(15., 400, 22.))
                    .wrap()
                    .color(p.fg_2),
            ),
        )
        .child(facts(parts))
        .child(div().mt(px(14.)).child(does))
}

fn does(pack: &Pack, cx: &mut Context<Browse>) -> Button {
    if pack.coming {
        return button("coming", common::DOWNLOADS.say(cx))
            .icon(Icon::Download)
            .on_click(cx.listener(|browse, _, window, cx| browse.show_downloads(window, cx)));
    }
    if let Some(here) = pack.installed.clone() {
        // Whoever looks for packs is here to play.
        let place = Place::Pack(here, Tab::Worlds);
        return button("open", words::OPEN.say(cx))
            .icon(Icon::Folder)
            .primary()
            .on_click(
                cx.listener(move |browse, _, window, cx| browse.go(place.clone(), window, cx)),
            );
    }
    let id = pack.id.clone();
    button("get", words::GET.say(cx))
        .icon(Icon::Download)
        .primary()
        .on_click(cx.listener(move |browse, _, window, cx| browse.get(id.clone(), window, cx)))
}
