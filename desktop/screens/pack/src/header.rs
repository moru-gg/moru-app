//! The head of a pack's page: a band with its picture, its name and what to do with it, and the tabs. Neither moves while what is
//! below them scrolls or changes.

use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
    Window, canvas, div, linear_color_stop, linear_gradient, prelude::FluentBuilder, px,
};
use moru_frame::{
    Folder, Going, Place, Side, Tab,
    pack_menu::{self, About, Deed},
    words as common,
};
use moru_ui::{
    Breadth, Button, Colors, Icon, Item, Kind as Look, Margins, Type, art, button, hex, hexa,
    menu_button, picture, scrim_side, shade_right, tab, text,
};

use crate::{
    PackScreen,
    data::{Act, Can, Game, Kind, Pack},
    game,
    parts::beside,
    standing::{First, Standing, is_busy},
    summary::{Sizes, waits_for_the_game},
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

/// What a button does that only asks for something.
fn ask(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

/// The margins of all that is on the page.
pub fn margins(tab: Tab, sizes: Sizes) -> Margins {
    let sides = if sizes.is_narrow { 17. } else { 28. };
    Margins {
        most: 1240. + 2. * sides,
        sides,
        top: match tab {
            Tab::Translation | Tab::Mods => sizes.pick(16., 24.),
            Tab::Worlds => sizes.pick(14., 24.),
            Tab::Settings => sizes.pick(12., 20.),
        },
        bottom: 30.,
        gap: 14.,
    }
}

/// As wide as the page's content, in something as wide as the window.
fn inside(sizes: Sizes, window: &Window) -> Div {
    let margins = margins(Tab::Translation, sizes);
    let line = div().flex().items_center();
    match Breadth::Whole.of(window) {
        Some((left, width)) => line.ml(px(left)).w(px(width)),
        None => line
            .w_full()
            .max_w(px(margins.most))
            .mx_auto()
            .px(px(margins.sides)),
    }
}

/// Behind the name of a pack that has no picture; dark in either tone, as pictures are.
fn plain_cover() -> Div {
    div().bg(linear_gradient(
        135.,
        linear_color_stop(hex(0x2a342c), 0.),
        linear_color_stop(hex(0x1c1f1c), 1.),
    ))
}

/// What there is to say of it in one line: 「Minecraft 1.20.1 | Fabric | v4.3.0 | ElocinDev」.
fn facts(pack: &Pack, cx: &App) -> Vec<SharedString> {
    let version = match pack.own {
        true => common::MADE_BY_YOU.say(cx),
        // Another name for the same version would push away what stands behind it.
        false => pack.version_read.as_ref().unwrap_or(&pack.version).clone(),
    };
    let game = match pack.minecraft.is_empty() {
        true => SharedString::default(),
        false => format!("Minecraft {}", pack.minecraft).into(),
    };
    let facts = [game, pack.loader_name.clone(), version, pack.author.clone()];
    let facts = facts.into_iter().filter(|fact| !fact.is_empty());
    facts.collect()
}

/// A button on the band. In a narrow window it is as high and as large, with less at its sides.
pub fn fitted(button: Button, sizes: Sizes) -> Button {
    match sizes.is_narrow {
        true => button.in_row().tall(38.).lettering(15.),
        false => button,
    }
}

/// A button of the band, never narrower than this, so that another word on it moves nothing.
pub fn wide(least: f32, sizes: Sizes, button: Button) -> Div {
    let button = fitted(button, sizes);
    div()
        .flex()
        .flex_none()
        .min_w(px(least))
        .child(div().flex_1().child(button.wide()))
}

/// Where the button beside 「플레이」 leads.
enum To {
    /// It is only there so that nothing moves when it can be pressed again.
    Nowhere,
    /// To what translating it would take, or how that is going.
    Translation,
    /// To what came of it.
    Result,
    /// On with one that was paused.
    On,
    /// To what is offered for it.
    Offer,
    /// That goes right into the pack, unless it `waits` for the game to end.
    In { waits: bool },
}

/// What it says, and where it leads. None where there is nothing left to translate.
fn next(screen: &PackScreen, pack: &Pack, cx: &App) -> Option<(SharedString, Icon, To)> {
    // Whoever has watched it get through finds what came of it in the same place.
    if screen.saw_it_end && pack.translating.is_none() {
        return Some((words::RESULT.say(cx), Icon::CircleCheck, To::Result));
    }
    if pack.has_nothing() {
        return None;
    }
    let standing = Standing::of(pack);
    // Something of it is chosen below, and has a button there.
    let chooses = screen.tab == Tab::Translation && screen.rates.read(cx).has_first();
    let (words, icon, to) = match standing {
        Standing::Coming(_) | Standing::GoesIn(_) | Standing::ComesOut(_) => {
            (words::TRANSLATE, Icon::Languages, To::Nowhere)
        }
        Standing::Reading => return None,
        Standing::Counting | Standing::CountingAgain(_) => {
            (words::COUNTING, Icon::Languages, To::Nowhere)
        }
        Standing::Translating(under_way) => match under_way.now {
            Going::Paused => (words::GO_ON, Icon::Play, To::On),
            _ => (words::PROGRESS, Icon::Jobs, To::Translation),
        },
        Standing::Whole(_) => return None,
        Standing::IsIn { change, .. } => {
            let left = pack.lines.map(|lines| lines.left());
            match (change, left) {
                (Some(_), Some(0)) => return None,
                (Some(_), Some(left)) => {
                    let words = words::translate_rest(left, cx);
                    return Some((words, Icon::Languages, To::Translation));
                }
                _ => (words::COUNTING, Icon::Languages, To::Nowhere),
            }
        }
        _ if chooses => (words::ALL_OF_IT, Icon::Languages, To::Translation),
        Standing::Offered(given) if given.fits && screen.tab == Tab::Worlds => {
            let waits = waits_for_the_game(given, pack);
            (words::ADD, Icon::Download, To::In { waits })
        }
        Standing::Offered(_) | Standing::NotPut(_)
            if matches!(screen.tab, Tab::Worlds | Tab::Settings) =>
        {
            (words::TRANSLATE, Icon::Languages, To::Offer)
        }
        Standing::Offered(_) | Standing::NotPut(_) => {
            (words::WITH_MY_AI, Icon::Languages, To::Translation)
        }
        Standing::Alone(_) => (words::ON_THIS_COMPUTER, Icon::Languages, To::Translation),
        Standing::Unknown | Standing::Nothing(_) | Standing::Partly(_) => {
            (words::TRANSLATE, Icon::Languages, To::Translation)
        }
    };
    Some((words.say(cx), icon, to))
}

/// How wide the button for the translation is at least.
fn least(sizes: Sizes) -> f32 {
    if sizes.is_narrow { 112. } else { 136. }
}

fn translating(
    screen: &PackScreen,
    pack: &Pack,
    first: First,
    sizes: Sizes,
    cx: &mut Cx,
) -> Option<AnyElement> {
    let (words, icon, to) = next(screen, pack, cx)?;
    let is_off = matches!(to, To::Nowhere);
    let waits = matches!(to, To::In { waits: true });
    let is_first = match to {
        To::In { .. } | To::Offer => matches!(first, First::PutIn | First::Translate),
        _ => first == First::Translate,
    };
    let place = Place::Translate(pack.id.clone());
    let button = button("translate", words)
        .kind(match (is_off, is_first) {
            (true, _) => Look::Art,
            (false, true) => Look::Primary,
            (false, false) => Look::Cream,
        })
        .disabled(is_off || waits)
        .icon(icon)
        .tabular()
        .on_click(cx.listener(move |screen, _, window, cx| match to {
            To::Nowhere => {}
            To::Offer => screen.open_tab(Tab::Translation, cx),
            To::In { .. } => {
                screen.act(Act::Apply, cx);
                // How that goes stands there.
                screen.open_tab(Tab::Translation, cx);
            }
            To::Result => {
                screen.act(Act::ShowResult, cx);
                screen.go(place.clone(), window, cx);
            }
            To::On => {
                screen.act(Act::GoOnTranslating, cx);
                screen.go(place.clone(), window, cx);
            }
            To::Translation => screen.go(place.clone(), window, cx),
        }));
    let least = least(sizes);
    let is_under_way = pack.translating.is_some();
    let slot = screen.slot.clone();
    // As wide as it was while the translation went on, for as long as one stays here.
    let least = match slot.get() {
        Some(width) if screen.saw_it_end => least.max(f32::from(width)),
        _ => least,
    };
    let measure = is_under_way.then(|| {
        let keep = move |bounds: gpui::Bounds<gpui::Pixels>, _: &mut Window, _: &mut App| {
            slot.set(Some(bounds.size.width));
        };
        canvas(keep, |_, _, _, _| {}).absolute().inset_0()
    });
    let button = wide(least, sizes, button).relative().children(measure);
    if !waits {
        return Some(button.into_any_element());
    }
    let until = text(words::AFTER_THE_GAME.say(cx)).style(Type::of(13., 500, 18.));
    let button = div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .child(button)
        .child(until.color(art::fg()));
    Some(button.into_any_element())
}

fn game_folder(cx: &mut Cx) -> impl IntoElement + use<> {
    button("folder", words::GAME_FOLDER.say(cx))
        .kind(Look::Art)
        .alone(36., 36.)
        .icon(Icon::Folder)
        .on_click(ask(Act::OpenFolder(Folder::Game), cx))
}

/// What is done to the pack as a whole.
fn more(pack: &Pack, can: Can, cx: &mut Cx) -> impl IntoElement + use<> {
    let opener = button("more", words::MORE.say(cx))
        .kind(Look::Art)
        .alone(36., 36.)
        .icon(Icon::More);
    let screen = cx.weak_entity();
    let is_coming = pack.coming.is_some();
    let id = pack.id.clone();
    let about = About {
        launcher: pack.launcher.clone(),
        is_busy: is_busy(pack),
    };
    let can_count = pack.lines.is_some() && !pack.counts_again;
    let is_done = pack.lines.is_some_and(|lines| lines.left() == 0);
    let takes_another = pack.translating.is_some() || is_done;
    menu_button(opener, move |_, cx| {
        let on = |act: fn(&mut PackScreen, &SharedString, &mut Window, &mut Cx)| {
            let (screen, id): (WeakEntity<PackScreen>, _) = (screen.clone(), id.clone());
            move |window: &mut Window, cx: &mut App| {
                screen
                    .update(cx, |screen, cx| act(screen, &id, window, cx))
                    .ok();
            }
        };
        let own = [
            can_count.then(|| {
                let count = on(|screen, _, _, cx| screen.act(Act::CountAgain, cx));
                Item::new(words::COUNT_AGAIN.say(cx), count).icon(Icon::Refresh)
            }),
            can.check.then(|| {
                let check = on(|screen, _, window, cx| {
                    screen.act(Act::PrepareCheck, cx);
                    screen.go(Place::Check, window, cx);
                });
                Item::new(words::CHECK.say(cx), check).icon(Icon::Eye)
            }),
            takes_another.then(|| {
                let another = on(|screen, _, _, cx| screen.open_languages(cx));
                Item::new(words::ANOTHER_LANGUAGE.say(cx), another).icon(Icon::Languages)
            }),
        ];
        let screen = screen.clone();
        let act = move |deed: Deed, window: &mut Window, cx: &mut App| {
            screen
                .update(cx, |screen, cx| screen.on_whole(deed, window, cx))
                .ok();
        };
        // Nobody can take a copy of one that isn't here yet.
        let rest = pack_menu::rest(&about, act, cx).into_iter();
        let rest = rest.map(|item| item.disabled(is_coming));
        let mut items: Vec<_> = own.into_iter().flatten().collect();
        // It begins with a line, which parts it from what is above.
        let is_first = items.is_empty();
        items.extend(rest.skip(usize::from(is_first)));
        items
    })
}

/// `.p-band`
pub fn band(
    screen: &PackScreen,
    pack: &Pack,
    can: Can,
    first: First,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let back = button("back", words::BACK.say(cx))
        .kind(Look::Art)
        .alone(32., 32.)
        .icon(Icon::ArrowLeft)
        .on_click(cx.listener(|screen, _, window, cx| screen.back(window, cx)));
    let icon = pack.icon.clone().map(|icon| {
        div()
            .flex_none()
            .size(px(48.))
            .child(picture(icon).round(8.).size_full())
    });
    let size = if sizes.is_narrow { 18. } else { 20. };
    let name = text(pack.name.clone())
        .style(Type {
            tracking: -0.02,
            ..Type::of(size, 700, 25.)
        })
        .ellipsis()
        .color(art::fg());
    let facts = facts(pack, cx).into_iter().map(|fact| {
        let fact = text(fact).style(Type::of(13., 530, 18.)).tabular();
        div().child(fact.color(art::muted()))
    });
    let apart = if sizes.is_narrow { 6. } else { 10. };
    // What doesn't fit goes as a whole, the last one first: half a version reads like another. The empty one at the end takes
    // what a width is off from what it was measured to be, so that nothing goes that would fit.
    let facts = beside(facts.collect(), hexa(0xffffff, 0.24), apart)
        .child(div())
        .flex_wrap()
        .h(px(18.))
        .overflow_hidden();
    // With something to say of the game below, the band has only what belongs to that, and what may go in while it runs.
    let is_quiet = screen.tab != Tab::Worlds
        || match &pack.game {
            Game::Off => true,
            Game::Running { .. } => {
                matches!(Standing::of(pack), Standing::Offered(given) if given.fits)
            }
            _ => false,
        };
    let reads = Standing::of(pack) == Standing::Reading;
    let translate = is_quiet
        .then(|| translating(screen, pack, first, sizes, cx))
        .flatten();
    // Whatever comes of it, the one beside it stays where it is.
    let held = &screen.held.translation;
    held.set(held.get() || translate.is_some() || is_quiet && reads);
    let translate = translate.or_else(|| {
        let place = div().flex_none().w(px(least(sizes)));
        (is_quiet && held.get()).then(|| place.into_any_element())
    });
    let actions = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(if sizes.is_narrow { 6. } else { 8. }))
        .children(game::control(
            screen,
            pack,
            first == First::Play,
            window,
            cx,
        ))
        .children(translate)
        .child(game_folder(cx))
        .child(more(pack, can, cx));
    let p = cx.colors();
    let cover = match &pack.art {
        Some(art) => picture(art.clone())
            .focus(50., 53.)
            .begins_with_its_card()
            .absolute()
            .inset_0()
            .into_any_element(),
        None => plain_cover().absolute().inset_0().into_any_element(),
    };
    // What to do stands at the right, where a cover is brightest.
    let clear = p.scrim.opacity(0.);
    let right = [(0., clear), (0.51, clear), (0.85, p.scrim), (1., p.scrim)];
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(sizes.pick(92., 108.)))
        .overflow_hidden()
        .bg(p.bg_deep)
        .child(cover)
        .when(pack.art.is_some(), |band| {
            band.child(scrim_side().absolute().inset_0())
                .child(shade_right(&right).absolute().inset_0())
        })
        .child(
            inside(sizes, window)
                .relative()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .gap(px(if sizes.is_narrow { 10. } else { 12. }))
                        .min_w_0()
                        .child(back)
                        .children(icon)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(name)
                                .child(facts.mt(px(4.))),
                        ),
                )
                .child(actions),
        )
}

/// `.p-tabs`: each side begins with what one is there for.
pub fn tabs(
    screen: &PackScreen,
    pack: &Pack,
    side: Side,
    sizes: Sizes,
    window: &Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let is_long = !common::is_korean(cx);
    let one = |id: &'static str, tab_of: Tab, label: SharedString, cx: &mut Cx| {
        tab(id, label, screen.tab == tab_of)
            .tight(is_long)
            .on_click(cx.listener(move |screen, _, _, cx| screen.open_tab(tab_of, cx)))
    };
    let translation = one(
        "tab-translation",
        Tab::Translation,
        words::TRANSLATION.say(cx),
        cx,
    );
    let mods = one("tab-mods", Tab::Mods, common::MODS.say(cx), cx);
    let count = pack.total(Kind::Mods);
    if count.is_none() {
        screen.held.count.set(true);
    }
    let count = count.filter(|count| *count > 0);
    let mods = match (screen.held.count.get(), count) {
        (true, count) => mods.counted_later(count, window, cx),
        (false, Some(count)) => mods.count(count, cx),
        (false, None) => mods,
    };
    // A world is written into just now, or there is none yet.
    let is_taken = pack.coming.is_some() || Standing::of(pack).writes_files(pack);
    let worlds = one("tab-worlds", Tab::Worlds, words::WORLDS.say(cx), cx).disabled(is_taken);
    // They have a window of their own, over whatever is open.
    let screenshots = tab("tab-screenshots", words::SCREENSHOTS.say(cx), false)
        .tight(is_long)
        .disabled(pack.screenshots.is_empty())
        .on_click(cx.listener(|screen, _, window, cx| screen.show_photos(window, cx)));
    let settings = one("tab-settings", Tab::Settings, words::SETTINGS.say(cx), cx);
    let (view, place) = (cx.entity(), Place::Versions(pack.id.clone(), None));
    let to_versions = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        view.update(cx, |screen, cx| screen.go(place.clone(), window, cx))
    };
    let versions = tab("tab-versions", words::OTHER_VERSIONS.say(cx), false)
        .tight(is_long)
        .on_click(to_versions.clone());
    let newer = pack.newer.as_ref().map(|newer| {
        button("versions", format!("{} → {newer}", pack.version))
            .small()
            .tall(28.)
            .icon(Icon::Refresh)
            .on_click(to_versions)
    });
    let own = match side {
        Side::Play => [worlds, mods, screenshots, translation],
        Side::Translate => [translation, mods, worlds, screenshots],
    };
    // Before the tabs, as the line under the open one lies over it.
    let line = div().absolute().left_0().right_0().bottom_0().h(px(1.));
    div()
        .relative()
        .flex_none()
        .h(px(sizes.pick(36., 38.)))
        .child(line.bg(cx.colors().line_soft))
        .child(
            inside(sizes, window)
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .children(own)
                        // A pack somebody has put together has no other versions.
                        .children((!pack.own).then_some(versions))
                        .child(settings),
                )
                .children(newer),
        )
}
