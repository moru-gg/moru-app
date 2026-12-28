//! Before there are any packs.

use gpui::{AnyElement, ClickEvent, Context, IntoElement, ParentElement};
use moru_frame::{Place, Side};
use moru_ui::{Icon, blank, button, reading, single};

use crate::{Home, data::Library, words};

const MOST: f32 = 560.;

pub fn empty(home: &Home, library: &Library, cx: &mut Context<Home>) -> AnyElement {
    if library.looking && !home.passes_by {
        let pass = button("later", words::LATER.say(cx))
            .ghost()
            .on_click(cx.listener(|home, _, _, cx| {
                home.passes_by = true;
                cx.notify();
            }));
        return single("looking", &home.scroll)
            .most(MOST)
            .child(reading("looking-for", words::LOOKING.say(cx)).action(pass))
            .into_any_element();
    }
    let to = |place: Place| {
        cx.listener(move |home: &mut Home, _: &ClickEvent, window, cx| {
            home.go(place.clone(), window, cx)
        })
    };
    let import = button("import", words::IMPORT.say(cx))
        .icon(Icon::Folder)
        .on_click(to(Place::Import));
    let browse = button("browse", words::BROWSE.say(cx))
        .icon(Icon::Compass)
        .on_click(to(Place::Browse));
    let title = words::NONE.say(cx);
    let blank = match home.side(cx) {
        Side::Translate => blank("empty", Icon::Package, title)
            .says(words::NONE_TO_TRANSLATE.say(cx))
            .action(import.primary())
            .action(browse),
        Side::Play => blank("empty", Icon::Compass, title)
            .says(words::none_to_play(&library.language, cx))
            .action(browse.primary())
            .action(import),
    };
    single("empty", &home.scroll)
        .most(MOST)
        .child(blank)
        .into_any_element()
}
