//! 「월드와 서버」: what there is to say of the game, how long it has been played, one's own worlds and the servers one plays on,
//! and beside them the pictures taken there.

use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Place, Tab, parts::log, words as common};
use moru_ui::{
    Breadth, Button, Colors, Icon, Item, Mood, Room, Touch, Type, button, icon, is_short,
    line_icon, menu_button, notice, pressable, spinner, text,
};

use crate::{
    PackScreen, backups,
    data::{Act, Can, Game, Mode, Pack, Players, Server, State, World, WorldWork},
    game,
    parts::{columns, panes},
    screenshots, words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

fn ask(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

/// How close everything stands.
#[derive(Clone, Copy)]
struct Fit {
    is_compact: bool,
    is_short: bool,
    /// How much room there is in a wide window.
    whole: Option<f32>,
}

impl Fit {
    fn of(window: &Window) -> Self {
        Self {
            is_compact: Room::of(window).is_compact(),
            is_short: is_short(window),
            whole: Breadth::Whole.of(window).map(|(_, width)| width),
        }
    }

    fn above_worlds(self) -> f32 {
        if self.is_short { 10. } else { 18. }
    }

    /// How high the row of a world is at least.
    fn row(self) -> f32 {
        if self.is_short { 65. } else { 84. }
    }

    fn above_list(self) -> f32 {
        if self.is_short { 4. } else { 8. }
    }

    /// Those of what is said below a name.
    fn small_letters(self) -> f32 {
        if self.is_compact { 13. } else { 14. }
    }
}

pub fn worlds(screen: &PackScreen, pack: &Pack, can: Can, window: &mut Window, cx: &mut Cx) -> Div {
    let fit = Fit::of(window);
    let said = game::said(screen, pack, window, cx);
    let above_history = match (said.is_empty(), fit.is_short) {
        (true, _) => 0.,
        (false, true) => 6.,
        (false, false) => 12.,
    };
    let said = said.into_iter().enumerate();
    let said = said.map(|(ix, one)| div().when(ix > 0, |place| place.mt(px(12.))).child(one));
    let said: Vec<_> = said.collect();
    let left = div()
        .flex()
        .flex_col()
        .gap(px(if fit.is_short { 12. } else { 22. }))
        .child(own_worlds(screen, pack, can, fit, window, cx))
        .children(servers(pack, fit, window, cx));
    let places = match (screenshots::beside(screen, pack, window, cx), fit.whole) {
        (Some(right), Some(width)) => {
            let (pane, gap) = panes(width);
            div()
                .flex()
                .items_start()
                .gap(px(gap))
                .child(left.flex_none().w(px(pane)))
                .child(right.flex_1().min_w_0())
        }
        (Some(right), None) if fit.is_compact => columns(left, right, (1.34, 1.), 0., 20.),
        (Some(right), None) => columns(left, right, (1.42, 1.), 0., 32.),
        (None, _) => {
            let most = Breadth::Progress.of(window);
            left.max_w(px(most.map_or(840., |(_, width)| width)))
        }
    };
    div()
        .flex()
        .flex_col()
        .children(said)
        .child(
            div()
                .mt(px(above_history))
                .child(history(pack, fit, window, cx)),
        )
        .child(div().mt(px(fit.above_worlds())).child(places))
}

/// How long it has been played, and how its translation stands, for whom that matters more.
fn history(pack: &Pack, fit: Fit, window: &mut Window, cx: &mut Cx) -> Div {
    let played = pack
        .played_for
        .map(|minutes| words::played_for(minutes, cx));
    let last = pack.last_played.map(|when| words::played_last(when, cx));
    let translation = matches!(pack.game, Game::Off)
        .then(|| words::translation_in_short(pack, cx))
        .flatten();
    let translation = translation.map(|words| {
        let touch = Touch::on("to-translation", window, cx);
        let p = cx.colors();
        pressable("to-translation", words.clone(), &touch, cx)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .px(px(6.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(touch.shade(moru_ui::clear(), p.surface_2))
            .child(icon(Icon::Languages, 16., p.fg))
            .child(
                text(words)
                    .style(Type::of(14., 550, 22.))
                    .tabular()
                    .color(p.fg),
            )
            .child(icon(Icon::ChevronRight, 14., p.fg))
            .children(touch.ring(4., cx))
            .on_click(cx.listener(|screen, _, _, cx| screen.open_tab(Tab::Translation, cx)))
    });
    let p = cx.colors();
    let letters = if fit.is_compact { 14. } else { 15. };
    let facts: Vec<_> = played.into_iter().chain(last).collect();
    let facts = (!facts.is_empty()).then(|| {
        let facts = facts.into_iter().enumerate().map(|(ix, fact)| {
            let fact = text(fact).style(Type::of(letters, 400, 15.)).tabular();
            div()
                .when(ix > 0, |fact| {
                    fact.ml(px(6.))
                        .pl(px(14.))
                        .border_l_1()
                        .border_color(p.line_strong)
                })
                .child(fact.color(p.fg_2))
        });
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon(Icon::Clock, 16., p.fg_2))
            .children(facts)
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .min_h(px(32.))
        .child(div().children(facts))
        .children(translation)
}

/// A title with how many there are and what can be added, over all of them.
fn group(
    title: SharedString,
    count: usize,
    end: Option<Button>,
    above_list: Vec<AnyElement>,
    rows: Vec<AnyElement>,
    fit: Fit,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let style = Type {
        tracking: -0.025,
        ..Type::of(18., 660, 26.)
    };
    let count = (count > 0).then(|| {
        let count = text(count.to_string()).style(Type::SMALL).medium();
        div()
            .flex_none()
            .px(px(6.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(p.surface_2)
            .child(count.tabular().color(p.fg_2))
    });
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .h(px(32.))
                .child(text(title).style(style).color(p.fg))
                .children(count)
                .children(end.map(|end| div().ml_auto().child(end))),
        )
        .children(above_list)
        .child(
            div()
                .flex()
                .flex_col()
                .mt(px(fit.above_list()))
                .rounded(px(10.))
                .bg(p.surface)
                .border_1()
                .border_color(p.line)
                .children(rows),
        )
}

fn own_worlds(
    screen: &PackScreen,
    pack: &Pack,
    can: Can,
    fit: Fit,
    window: &mut Window,
    cx: &mut Cx,
) -> Div {
    let is_free = is_free(pack);
    let count = pack.worlds.len();
    let rows = match (count, pack.reading.worlds) {
        // As high as the first one will be.
        (0, State::Looking) => {
            let turning = spinner(20., cx.colors().fg_subtle, cx);
            let row = div().flex().items_center().justify_center();
            vec![row.h(px(fit.row())).child(turning).into_any_element()]
        }
        (0, state) => {
            let words = match state {
                State::Failed => words::UNREAD,
                _ => words::NO_WORLD_YET,
            };
            let words = text(words.say(cx)).style(Type::BODY).wrap();
            let words = div().p(px(20.)).child(words.color(cx.colors().fg_2));
            vec![words.into_any_element()]
        }
        _ => {
            let worlds = pack.worlds.iter().enumerate();
            let rows = worlds.map(|(ix, one)| {
                let place = world(one, pack, can, fit, window, cx);
                row(place, (ix, count), is_free, fit, window, cx)
            });
            rows.collect()
        }
    };
    let import = is_free.then(|| {
        button("import", words::IMPORT_WORLD.say(cx))
            .ghost()
            .tall(30.)
            .lettering(14.)
            .icon(Icon::Folder)
            .on_click(cx.listener(|screen, _, _, cx| screen.pick_world(cx)))
    });
    let removed = pack.removed_world.as_ref();
    let removed = removed.map(|world| removed_world(world, cx).into_any_element());
    let refused = match &pack.world_work {
        WorldWork::NotAWorld { details } => Some(not_a_world(screen, details, cx)),
        _ => None,
    };
    let news = refused.into_iter().chain(removed);
    let news = news.map(|one| div().mt(px(6.)).child(one).into_any_element());
    let news = news.collect();
    group(words::SINGLE.say(cx), count, import, news, rows, fit, cx)
}

/// None as long as one has been on none.
fn servers(pack: &Pack, fit: Fit, window: &mut Window, cx: &mut Cx) -> Option<Div> {
    let count = pack.servers.len();
    let is_free = is_free(pack);
    let rows = pack.servers.iter().enumerate().map(|(ix, one)| {
        let place = server(one, cx);
        row(place, (ix, count), is_free, fit, window, cx)
    });
    let rows: Vec<_> = rows.collect();
    (count > 0).then(|| group(words::MULTI.say(cx), count, None, Vec::new(), rows, fit, cx))
}

/// Whether one can go into a world: while a game is under way there is nothing to be done with them.
fn is_free(pack: &Pack) -> bool {
    pack.coming.is_none() && matches!(pack.game, Game::Off)
}

/// A world or a server, as a row shows it.
struct Shown {
    id: SharedString,
    mark: Icon,
    name: SharedString,
    /// What kind it is, or whether it answers.
    tag: Option<SharedString>,
    is_there: bool,
    map: Option<SharedString>,
    facts: Vec<SharedString>,
    /// How many backups there are, behind the facts.
    backups: Option<AnyElement>,
    enter: SharedString,
    /// What else can be done with it.
    menu: Option<AnyElement>,
}

fn world(
    world: &World,
    pack: &Pack,
    can: Can,
    fit: Fit,
    window: &mut Window,
    cx: &mut Cx,
) -> Shown {
    let mark = match world.mode {
        Mode::Creative => Icon::Package,
        _ => Icon::Map,
    };
    let map = match (world.map_lines, world.map_translated) {
        (None | Some(0), _) => None,
        (_, true) => Some(words::MAP_TRANSLATED.say(cx)),
        (Some(lines), false) => Some(words::map_lines(lines, cx)),
    };
    Shown {
        id: world.id.clone(),
        mark,
        name: world.name.clone(),
        tag: Some(words::mode(world.mode).say(cx)),
        is_there: false,
        map,
        facts: words::about_world(world, cx),
        // Nothing is done to worlds while the files around them are changed.
        backups: pack.coming.is_none().then(|| {
            let id = world.id.clone();
            backups::link(id, world.backups, fit.small_letters(), window, cx)
        }),
        enter: words::ENTER.say(cx),
        menu: is_free(pack).then(|| menu(world, pack, can, cx)),
    }
}

fn server(server: &Server, cx: &App) -> Shown {
    let tag = match (server.players, server.is_asked) {
        (Some(Players(on, room)), _) => Some(words::playing_there(on, room, cx)),
        (None, true) => None,
        (None, false) => Some(words::NO_ANSWER_THERE.say(cx)),
    };
    let last = server.last_played.map(|when| words::ago(when, cx));
    Shown {
        id: server.id.clone(),
        mark: Icon::Wifi,
        name: server.name.clone(),
        tag,
        is_there: server.players.is_some(),
        map: None,
        facts: [server.address.clone()].into_iter().chain(last).collect(),
        backups: None,
        enter: words::JOIN.say(cx),
        menu: None,
    }
}

/// All of it leads into the world, but for what can be done with the world itself.
fn row(
    mut place: Shown,
    (ix, count): (usize, usize),
    is_free: bool,
    fit: Fit,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let id = SharedString::from(format!("enter-{}", place.id));
    let touch = Touch::on(id.clone(), window, cx);
    let inside = inside(&mut place, is_free.then_some(&touch), fit, cx);
    let (above, sides) = match (fit.is_short, fit.is_compact) {
        (false, false) => (12., 16.),
        (false, true) => (12., 11.),
        (true, false) => (8., 16.),
        (true, true) => (8., 11.),
    };
    let p = cx.colors();
    let row = div()
        .flex()
        .items_center()
        .gap(px(if fit.is_compact { 4. } else { 14. }))
        .w_full()
        .min_h(px(fit.row()))
        .px(px(sides))
        .py(px(above))
        .when(ix > 0, |row| row.border_t_1().border_color(p.line));
    if !is_free {
        return row.child(inside.flex_1().min_w_0()).into_any_element();
    }
    let which = place.id.clone();
    let name = format!("{}: {}", place.enter, place.name);
    let main = pressable(id, name, &touch, cx)
        .relative()
        .flex_1()
        .min_w_0()
        .rounded(px(6.))
        .child(inside)
        .children(touch.ring(6., cx))
        .on_click(ask(Act::PlayIn(which), cx));
    let last = ix + 1 == count;
    row.when(ix == 0, |row| row.rounded_t(px(9.)))
        .when(last, |row| row.rounded_b(px(9.)))
        .bg(touch.shade(moru_ui::clear(), p.surface_2))
        .child(main)
        .children(place.menu)
        .into_any_element()
}

/// `touch`: that of the row, where it leads anywhere.
fn inside(place: &mut Shown, touch: Option<&Touch>, fit: Fit, cx: &App) -> Div {
    let p = cx.colors();
    let side = if fit.is_compact { 36. } else { 46. };
    let small = |words: SharedString, is_there: bool| {
        let words = text(words).style(Type::SMALL).medium().tabular();
        div()
            .flex_none()
            .child(words.color(if is_there { p.ok } else { p.fg_muted }))
    };
    let (letters, apart) = (fit.small_letters(), if fit.is_compact { 7. } else { 10. });
    let facts = place.facts.iter().enumerate().map(|(ix, fact)| {
        let fact = text(fact.clone()).style(Type::of(letters, 450, 15.));
        div()
            .flex_none()
            .when(ix > 0, |fact| {
                fact.ml(px(apart))
                    .pl(px(apart))
                    .border_l_1()
                    .border_color(p.line_strong)
            })
            .child(fact.tabular().color(p.fg_muted))
    });
    let name = Type::of(if fit.is_compact { 15. } else { 16. }, 630, 22.);
    let enter = touch.map(|touch| {
        let (letters, sides) = if fit.is_compact {
            (13., 9.)
        } else {
            (14., 12.)
        };
        let words = text(place.enter.clone()).style(Type::of(letters, 620, 17.));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .h(px(34.))
            .px(px(sides))
            .rounded(px(6.))
            .bg(touch.shade(p.surface, p.surface_3))
            .border_1()
            .border_color(p.line_strong)
            .child(icon(Icon::Play, 15., p.fg))
            .child(words.color(p.fg))
    });
    div()
        .flex()
        .items_center()
        .gap(px(if fit.is_compact { 10. } else { 14. }))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(side))
                .rounded(px(6.))
                .bg(p.bg_deep)
                .child(icon(place.mark, 21., p.cream)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(if fit.is_compact { 4. } else { 8. }))
                        .gap_y(px(3.))
                        .child(
                            div()
                                .min_w_0()
                                .child(text(place.name.clone()).style(name).ellipsis().color(p.fg)),
                        )
                        .children(place.tag.clone().map(|tag| small(tag, place.is_there)))
                        .children(place.map.clone().map(|map| small(map, false))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_y(px(5.))
                        .children(facts)
                        .children(place.backups.take()),
                ),
        )
        .children(enter)
}

/// What can be done with a world but to go into it.
fn menu(world: &World, pack: &Pack, can: Can, cx: &mut Cx) -> AnyElement {
    let opener = button(
        SharedString::from(format!("more-{}", world.id)),
        words::WORLD_TOOLS.say(cx),
    )
    .named(format!("{}: {}", words::WORLD_TOOLS.say(cx), world.name))
    .ghost()
    .alone(28., 32.)
    .icon(Icon::More);
    let screen = cx.weak_entity();
    let (world, translate) = (world.id.clone(), Place::Translate(pack.id.clone()));
    let menu = menu_button(opener, move |_, cx| {
        let to_backups = {
            let (screen, world) = (screen.clone(), world.clone());
            move |_: &mut Window, cx: &mut App| {
                let open =
                    |screen: &mut PackScreen, cx: &mut Cx| screen.open_backups(world.clone(), cx);
                screen.update(cx, open).ok();
            }
        };
        let on = |act: fn(SharedString) -> Act| {
            let (screen, world): (WeakEntity<PackScreen>, _) = (screen.clone(), world.clone());
            move |_: &mut Window, cx: &mut App| {
                let act = act(world.clone());
                screen.update(cx, |screen, cx| screen.act(act, cx)).ok();
            }
        };
        let to_translate = {
            let (screen, world, place) = (screen.clone(), world.clone(), translate.clone());
            move |window: &mut Window, cx: &mut App| {
                let go = |screen: &mut PackScreen, cx: &mut Cx| {
                    screen.act(Act::TranslateMap(world.clone()), cx);
                    screen.go(place.clone(), window, cx);
                };
                screen.update(cx, go).ok();
            }
        };
        let mut items = Vec::new();
        if can.translate_map {
            let item = Item::new(words::TRANSLATE_WORLD.say(cx), to_translate);
            items.push(item.icon(Icon::Languages));
        }
        items.extend([
            Item::new(words::BACK_UP.say(cx), on(Act::BackUp)).icon(Icon::Download),
            Item::new(words::RESTORE_BACKUP.say(cx), to_backups).icon(Icon::Undo),
            Item::new(words::DUPLICATE_WORLD.say(cx), on(Act::DuplicateWorld)).icon(Icon::Copy),
            Item::line(),
            Item::new(words::REMOVE_WORLD.say(cx), on(Act::RemoveWorld))
                .icon(Icon::Trash)
                .danger(),
        ]);
        items
    });
    menu.into_any_element()
}

/// Why what was picked didn't become a world.
fn not_a_world(screen: &PackScreen, details: &SharedString, cx: &mut Cx) -> AnyElement {
    let again = button("import-again", words::ANOTHER_FILE.say(cx))
        .in_row()
        .on_click(cx.listener(|screen, _, _, cx| screen.pick_world(cx)));
    let p = cx.colors();
    notice(Mood::Warn)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(line_icon(Icon::Alert, 16., p.warn, Type::ROW))
                .child(text(words::NOT_A_WORLD.say(cx)).style(Type::ROW).wrap()),
        )
        .child(log(
            "why-no-world",
            details.clone(),
            screen.details,
            cx.listener(|screen, _, _, cx| screen.turn_details(cx)),
            cx,
        ))
        .action(again)
        .into_any_element()
}

/// A world that was thrown away, until something else is done.
fn removed_world(world: &World, cx: &mut Cx) -> impl IntoElement + use<> {
    let undo = button("undo-remove", common::UNDO.say(cx))
        .in_row()
        .icon(Icon::Undo)
        .on_click(ask(Act::UndoRemoveWorld, cx));
    let said = words::removed(&world.name, cx);
    notice(Mood::Plain)
        .centered()
        .child(text(said).style(Type::BODY).wrap())
        .action(undo)
}
