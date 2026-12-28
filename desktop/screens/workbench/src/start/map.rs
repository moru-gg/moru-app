//! What is asked of a map beside what is asked of any pack: which resource pack goes with it, and what comes out of it.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Hsla, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::words::language;
use moru_ui::{
    Breadth, Button, Choice, Colors, Decided, Icon, IconButton, Touch, Type, button, choice,
    choices, decided, icon, is_short, one_of, pressable, question, saying, text, waits,
};

use super::{ask::least, is_blind, page, wants_pictures};
use crate::{
    Workbench,
    data::{
        Act, Blocked, Form, MapFacts, MapWay, Pack, PackFrom, Purpose, Scope, Start, Usually, Way,
        WayBlocked,
    },
    figures::{self, count},
    parts::Folds,
    start::{Asks, care},
    words,
};

/// So many kinds of text are named, and the rest is counted together.
const NAMED: usize = 5;

fn way(start: &Start) -> MapWay {
    start.scope.way.unwrap_or_default()
}

fn from(start: &Start, cx: &App) -> SharedString {
    words::game_language(&start.source, cx)
}

fn size(bytes: u64, cx: &App) -> String {
    figures::bytes(bytes, language(cx))
}

/// The words on its walls are translated too.
fn reads_pictures(start: &Start) -> bool {
    wants_pictures(start) && !is_blind(start)
}

pub fn asked(start: &Start, cx: &App) -> SharedString {
    let (n, images) = (count(start.lines), count(start.pictures));
    let word = match start.lines {
        0 if reads_pictures(start) => words::ASK_PICTURES,
        _ if start.is_rest => words::ASK_MORE,
        _ if reads_pictures(start) => words::ASK_WITH_PICTURES,
        _ => words::ASK,
    };
    words::fill(word, &[("n", &n), ("images", &images)], cx)
}

/// What of it that is, and what stays as it is.
pub fn under(start: &Start, map: &MapFacts, cx: &App) -> SharedString {
    let thing = start.pack.thing;
    let bytes = thing.and_then(|thing| thing.bytes);
    let bytes = bytes.map(|bytes| size(bytes, cx));
    let (inside, pack) = map.lines;
    match (map.alone, way(start)) {
        _ if start.is_rest => words::counted(words::REUSED, "n", start.kept, cx),
        (true, _) => {
            let to = words::game_language(&start.target, cx);
            words::fill(words::PACK_ALONE, &[("to", &to)], cx)
        }
        (_, MapWay::Pack) => match &bytes {
            Some(bytes) => words::fill(words::MAP_UNTOUCHED, &[("size", bytes)], cx),
            None => words::MAP_STAYS.say(cx),
        },
        _ if start.pictures > 0 => {
            let is_zip = thing.is_some_and(|thing| thing.form == Form::Zip);
            let n = count(start.pictures);
            match bytes.filter(|_| is_zip) {
                Some(bytes) => {
                    words::fill(words::PICTURES_IN_ZIP, &[("size", &bytes), ("n", &n)], cx)
                }
                None => words::fill(words::PICTURES_IN_WORLD, &[("n", &n)], cx),
            }
        }
        _ if inside > 0 && pack > 0 => {
            let lines = [("map", &*count(inside)), ("pack", &*count(pack))];
            words::fill(words::TOGETHER, &lines, cx)
        }
        _ if inside > 0 => words::ONLY_MAP.say(cx),
        _ => words::MAP_STAYS.say(cx),
    }
}

/// Over a map with pictures its size stands under the question.
pub fn named(start: &Start) -> Pack {
    let is_said = start.pictures > 0 && !start.is_rest;
    let thing = start.pack.thing.filter(|_| !is_said);
    Pack {
        thing,
        ..Pack::clone(&start.pack)
    }
}

// --- What is decided ---

type Press = fn(&mut Workbench, &ClickEvent, &mut Window, &mut Context<Workbench>);

/// A button in a row, or only its sign with the words for whoever can't see it.
fn small(
    id: &'static str,
    words: SharedString,
    sign: Icon,
    does: Press,
    cx: &Context<Workbench>,
) -> Button {
    let button = button(id, words)
        .icon(sign)
        .quiet_icon()
        .raised()
        .tall(32.)
        .lettering(14.)
        .sides(11.);
    button.on_click(cx.listener(does))
}

fn sign(
    id: &'static str,
    words: SharedString,
    sign: Icon,
    does: Press,
    cx: &Context<Workbench>,
) -> IconButton {
    let button = moru_ui::icon_button(id, sign, words).narrow();
    button.on_click(cx.listener(does))
}

/// What goes along with the map, and what it all becomes.
pub fn decided_so_far(start: &Start, map: &MapFacts, cx: &mut Context<Workbench>) -> Vec<Decided> {
    let first = match () {
        () if start.is_rest => None,
        () if map.looking => {
            let name = if map.alone {
                words::MAP
            } else {
                words::RESOURCE_PACK
            };
            let row = decided("goes-along", name.say(cx), words::READING_IT.say(cx));
            Some(row.end(waits("reads-it")))
        }
        () if map.alone => Some(with_map(cx)),
        () if start.pictures > 0 && map.pack.is_none() => {
            (!is_blind(start)).then(|| pictures(start, cx))
        }
        () => Some(resource_pack(map, cx)),
    };
    let comes_out = (!map.alone).then(|| comes_out(start, map, cx));
    first.into_iter().chain(comes_out).collect()
}

/// A resource pack alone could have its map with it.
fn with_map(cx: &mut Context<Workbench>) -> Decided {
    let choose = small(
        "choose-map",
        words::ADD_MAP.say(cx),
        Icon::Plus,
        |screen, _, _, cx| screen.act(Act::ChooseMap { zip: true }, cx),
        cx,
    );
    let folder = sign(
        "choose-world",
        words::CHOOSE_WORLD.say(cx),
        Icon::Folder,
        |screen, _, _, cx| screen.act(Act::ChooseMap { zip: false }, cx),
        cx,
    );
    let both = div().flex().items_center().gap(px(8.));
    decided("map", words::MAP.say(cx), "").end(both.child(choose).child(folder))
}

fn resource_pack(map: &MapFacts, cx: &mut Context<Workbench>) -> Decided {
    let name = words::RESOURCE_PACK.say(cx);
    let lines = |lines| words::counted(words::N_LINES, "n", lines, cx);
    if let Some(pack) = &map.pack {
        let said = match pack.bytes.filter(|_| pack.from != PackFrom::Map) {
            Some(bytes) => {
                let all = [("size", &*size(bytes, cx)), ("lines", &*lines(map.lines.1))];
                words::fill(words::SIZE_AND_LINES, &all, cx)
            }
            None => lines(map.lines.1),
        };
        let row = decided("pack", name, pack.name.clone()).under(said);
        let leave = sign(
            "leave-pack",
            words::LEAVE_PACK.say(cx),
            Icon::X,
            |screen, _, _, cx| screen.act(Act::ClearMapPack, cx),
            cx,
        );
        return match pack.from {
            // Nobody can take it out of there.
            PackFrom::Map => row.note(words::FOUND_INSIDE.say(cx)),
            PackFrom::Installed => row.note(words::FOUND_IN_PACK.say(cx)).end(leave),
            PackFrom::Given => row.end(leave),
        };
    }
    if let Some(offered) = &map.offered {
        let include = small(
            "include",
            words::INCLUDE.say(cx),
            Icon::Plus,
            |screen, _, _, cx| screen.act(Act::TakeOffered, cx),
            cx,
        );
        return decided("pack", name, offered.name.clone())
            .note(words::FOUND_BESIDE.say(cx))
            .under(size(offered.bytes, cx))
            .end(include);
    }
    let choose = small(
        "choose-pack",
        words::INCLUDE.say(cx),
        Icon::Plus,
        |screen, _, _, cx| screen.act(Act::ChooseMapPack { zip: true }, cx),
        cx,
    );
    let folder = sign(
        "choose-pack-folder",
        words::CHOOSE_PACK_FOLDER.say(cx),
        Icon::Folder,
        |screen, _, _, cx| screen.act(Act::ChooseMapPack { zip: false }, cx),
        cx,
    );
    let both = div().flex().items_center().gap(px(8.));
    decided("pack", name, "").end(both.child(choose).child(folder))
}

fn pictures(start: &Start, cx: &mut Context<Workbench>) -> Decided {
    let on = wants_pictures(start);
    let mut scope = start.scope.clone();
    scope
        .purposes
        .retain(|purpose| *purpose != Purpose::Pictures);
    if on {
        scope.purposes.push(Purpose::Pictures);
    }
    let to = words::game_language(&start.target, cx);
    let n = words::counted(words::SO_MANY_PICTURES, "n", start.pictures, cx);
    decided("pictures", words::WALL_PICTURES.say(cx), n)
        .note(words::fill(words::WALL_PICTURES_TOO, &[("to", &to)], cx))
        .turns(on)
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(Act::SetScope(scope.clone()), cx)))
}

fn called(way: MapWay, in_place: Option<bool>) -> moru_frame::Word {
    match (way, in_place) {
        (MapWay::Overwrite, Some(false)) => words::COPY_MAP,
        (MapWay::Overwrite, _) => words::OVERWRITE,
        (MapWay::Pack, _) => words::PACK_ONLY,
        (MapWay::Both, _) => words::BOTH,
    }
}

/// What becomes of the original.
fn of_original(way: MapWay, in_place: Option<bool>) -> moru_frame::Word {
    match (way, in_place) {
        (MapWay::Pack, _) => words::ONE_PACK,
        (_, None) => words::NEW_ZIP,
        (_, Some(false)) => words::NEW_COPY,
        (_, Some(true)) => words::ORIGINAL_KEPT,
    }
}

fn comes_out(start: &Start, map: &MapFacts, cx: &mut Context<Workbench>) -> Decided {
    let way = way(start);
    let named = called(way, map.in_place).say(cx);
    let row = decided("comes-out", words::SAVE_AS.say(cx), named)
        .note(of_original(way, map.in_place).say(cx));
    match start.is_rest {
        true => row,
        false => {
            row.on_click(cx.listener(|screen, _, window, cx| screen.ask(Asks::Way, window, cx)))
        }
    }
}

// --- What to know about it ---

fn line(sign: Icon, words: SharedString, color: Hsla, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .min_h(px(24.))
        .child(icon(sign, 16., p.fg_muted))
        .child(
            div().min_w_0().child(
                text(words)
                    .style(Type::of(14., 470, 22.))
                    .tabular()
                    .wrap()
                    .color(color),
            ),
        )
}

/// What keeps the chosen way from being taken: that the disk is too full for it.
fn no_room(start: &Start, cx: &App) -> Option<SharedString> {
    let chosen = start.ways.iter().find(|way| way.way == self::way(start));
    match chosen?.blocked? {
        WayBlocked::NoRoom { needs, free } => {
            let room = [("needs", &*size(needs, cx)), ("free", &*size(free, cx))];
            Some(words::fill(words::NO_ROOM, &room, cx))
        }
        _ => None,
    }
}

/// What stays in the old language in it, and why.
pub fn notes(
    screen: &Workbench,
    start: &Start,
    map: &MapFacts,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Vec<AnyElement> {
    let from = from(start, cx);
    let said =
        |word, n: usize, cx: &App| words::fill(word, &[("n", &count(n)), ("from", &from)], cx);
    let least = least(start, window);
    let line = |sign, words, cx: &App| {
        let line = line(sign, words, cx.colors().fg_2, cx);
        line.min_h(px(least)).into_any_element()
    };
    let mut all = Vec::new();
    if let Some(needs) = no_room(start, cx) {
        all.push(line(Icon::Alert, needs, cx));
    }
    let pack_way = start.ways.iter().find(|way| way.way == MapWay::Pack);
    let stays = pack_way.filter(|way| !way.stays.is_empty() && self::way(start) == MapWay::Pack);
    if let Some(stays) = stays.filter(|_| !map.alone) {
        let left = left_in_map(screen, stays, &from, least, window, cx);
        all.push(left.into_any_element());
    }
    // The pack that lies beside the map may have some.
    let is_empty =
        map.offered.is_none() && pack_way.is_some_and(|way| way.blocked == Some(WayBlocked::Empty));
    if is_empty && !is_blind(start) && !map.alone {
        all.push(line(Icon::Info, words::NOT_IN_PACK.say(cx), cx));
    }
    for (word, n) in [
        (words::NAMES_STAY, map.names),
        (words::DRAWN_STAY, map.drawn),
        (words::CHUNKS_STAY, map.unreadable_chunks),
    ] {
        if n > 0 {
            all.push(line(Icon::Info, said(word, n, cx), cx));
        }
    }
    let settled = match () {
        () if start.is_rest => Some(words::REUSED_FREE),
        () if self::way(start) == MapWay::Both => Some(words::EACH_ONCE),
        () => None,
    };
    all.extend(settled.map(|word| line(Icon::Check, word.say(cx), cx)));
    all
}

/// How many lines the map keeps, and once it is unfolded what those are.
fn left_in_map(
    screen: &Workbench,
    way: &Way,
    from: &str,
    least: f32,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    const LEFT: &str = "left-in-map";
    let label = lines_stay(way, from, cx);
    let open = screen.is_unfolded(LEFT);
    let touch = Touch::on(LEFT, window, cx);
    let p = cx.colors();
    let sign = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let turn = cx.listener(|screen: &mut Workbench, _: &ClickEvent, _, cx| screen.unfold(LEFT, cx));
    let words = text(label.clone()).style(Type::of(14., 530, 22.)).tabular();
    let head = pressable(LEFT, label, &touch, cx)
        .aria_expanded(open)
        .on_click(turn)
        .relative()
        .flex()
        .items_center()
        .gap(px(9.))
        .min_h(px(least))
        .child(icon(Icon::Info, 16., p.fg_muted))
        .child(div().min_w_0().child(words.wrap().color(p.fg_2)))
        .child(icon(sign, 16., p.fg_muted))
        .children(touch.ring(4., cx));
    div()
        .flex()
        .flex_col()
        .items_start()
        .child(head)
        .when(open, |lines| {
            lines.child(div().ml(px(25.)).my(px(3.)).child(kinds(way, cx)))
        })
}

fn lines_stay(way: &Way, from: &str, cx: &App) -> SharedString {
    let lines: usize = way.stays.iter().map(|(_, lines)| lines).sum();
    words::fill(
        words::LINES_STAY,
        &[("n", &count(lines)), ("from", from)],
        cx,
    )
}

/// What a resource pack leaves, the most first: those with a name, and the others together.
fn sorted(stays: &[(SharedString, usize)], cx: &App) -> Vec<(SharedString, usize)> {
    let mut named: Vec<(SharedString, usize)> = Vec::new();
    for (list, lines) in stays {
        let name = match &**list {
            "commands" | "functions" => words::COMMANDS.say(cx),
            list => words::stays_name(list, cx),
        };
        match named.iter_mut().find(|(known, _)| *known == name) {
            Some((_, all)) => *all += lines,
            None => named.push((name, *lines)),
        }
    }
    named.sort_by_key(|(_, lines)| std::cmp::Reverse(*lines));
    // One alone can as well be called by its name.
    if named.len() > NAMED + 1 {
        let others = named.split_off(NAMED);
        let others = others.iter().map(|(_, lines)| lines).sum();
        named.push((words::OTHERS.say(cx), others));
    }
    named
}

/// 「표지판 2,432  명령 2,312」
fn kinds(way: &Way, cx: &App) -> Div {
    let p = cx.colors();
    let small = |words: SharedString, weight| text(words).style(Type::of(13., weight, 19.));
    let all = sorted(&way.stays, cx).into_iter().map(|(name, lines)| {
        div()
            .flex()
            .gap(px(4.))
            .child(small(name, 450).color(p.fg_muted))
            .child(small(count(lines).into(), 570).tabular().color(p.fg_2))
    });
    let row = div().flex().flex_wrap().gap_x(px(13.)).gap_y(px(3.));
    row.children(all.collect::<Vec<_>>())
}

// --- What it can come out as ---

pub fn ways(
    screen: &Workbench,
    start: &Start,
    map: &MapFacts,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let is_short = is_short(window);
    let rows = start
        .ways
        .iter()
        .map(|way| row(start, map, way, is_short, cx))
        .collect();
    let kept = of_original(MapWay::Overwrite, map.in_place).say(cx);
    let is_asked = map.usually != Usually::OnlyInCopy;
    let kept = match map.in_place.filter(|_| is_asked) {
        None => saying(kept, window, cx),
        Some(in_place) => place(in_place, map.usually, kept, is_short, cx),
    };
    let from = from(start, cx);
    let names = (map.names > 0).then(|| {
        let names = [("n", &*count(map.names)), ("from", &*from)];
        let names = words::fill(words::NAMES_STAY, &names, cx);
        let above = if is_short { 12. } else { 16. };
        let names = line(Icon::Info, names, cx.colors().fg_muted, cx);
        div().mt(px(above)).child(names)
    });
    page(
        "start-way",
        screen,
        start,
        Breadth::Question,
        684.,
        window,
        cx,
    )
    .child(question(words::HOW_TITLE.say(cx), window))
    .child(kept)
    .child(choices(rows, window))
    .children(names)
    .into_any_element()
}

/// Whether the world itself is changed or a copy of it, and what that does to the original.
fn place(
    in_place: bool,
    usually: Usually,
    kept: SharedString,
    is_short: bool,
    cx: &mut Context<Workbench>,
) -> Div {
    let screen = cx.entity();
    let mut both = vec![
        (true, words::IN_WORLD.say(cx)),
        (false, words::IN_COPY.say(cx)),
    ];
    let mut label = words::WHERE;
    if usually == Usually::InCopy {
        both.reverse();
        label = words::WHERE_TO;
    }
    let choose = move |here: bool, _: &mut Window, cx: &mut App| {
        screen.update(cx, |screen, cx| screen.act(Act::SetInPlace(here), cx))
    };
    let p = cx.colors();
    let label = text(label.say(cx)).style(Type::of(15., 400, 22.));
    div()
        .mt(px(if is_short { 8. } else { 19. }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(label.color(p.fg))
                .child(one_of("place", both, in_place, choose, cx)),
        )
        .child(
            text(kept)
                .style(Type::of(14., 400, if is_short { 22. } else { 24. }))
                .wrap()
                .color(p.fg_muted),
        )
}

fn row(
    start: &Start,
    map: &MapFacts,
    way: &Way,
    is_short: bool,
    cx: &mut Context<Workbench>,
) -> Choice {
    let (id, does) = match way.way {
        MapWay::Overwrite if map.lines.1 > 0 => ("overwrite", words::CHANGES_BOTH),
        MapWay::Overwrite => ("overwrite", words::CHANGES_MAP),
        MapWay::Pack => ("pack-only", words::ONE_PACK),
        MapWay::Both if map.in_place == Some(false) => ("both", words::COPIES_BOTH),
        MapWay::Both => ("both", words::MAKES_BOTH),
    };
    let note = match way.blocked {
        None => does.say(cx),
        Some(WayBlocked::Empty) if map.offered.is_some() => words::FIRST_ADD_PACK.say(cx),
        Some(WayBlocked::Empty) if way.way == MapWay::Both => words::NO_PACK_TO_MAKE.say(cx),
        Some(WayBlocked::Empty) => words::NOT_IN_PACK.say(cx),
        Some(WayBlocked::NoMap) => words::MAP_STAYS.say(cx),
        Some(WayBlocked::NoRoom { needs, free }) => {
            let room = [("needs", &*size(needs, cx)), ("free", &*size(free, cx))];
            words::fill(words::NO_ROOM, &room, cx)
        }
    };
    let on = self::way(start) == way.way;
    let scope = Scope {
        way: Some(way.way),
        ..start.scope.clone()
    };
    let choice = choice(id, called(way.way, map.in_place).say(cx), on)
        .note(note)
        .counts()
        .disabled(way.blocked.is_some())
        .on_click(cx.listener(move |screen, _, window, cx| {
            if !on {
                screen.act(Act::SetScope(scope.clone()), cx)
            }
            screen.step_back_from_page(window, cx);
        }));
    let lines = words::counted(words::N_LINES, "n", way.lines, cx);
    if way.blocked.is_some() {
        let nothing = way.blocked == Some(WayBlocked::Empty);
        let lines = if nothing {
            words::counted(words::N_LINES, "n", 0, cx)
        } else {
            lines
        };
        return choice.price(lines, "");
    }
    let has_pictures = way.pictures > 0 && reads_pictures(start);
    let lines = match has_pictures {
        true => {
            let both = [("lines", &*lines), ("n", &*count(way.pictures))];
            words::fill(words::LINES_AND_PICTURES, &both, cx)
        }
        false => lines,
    };
    let is_counting = start.blocked == Some(Blocked::Counting);
    let cost = way.cost.as_ref().filter(|_| !is_counting);
    let cost = cost.map(|cost| care::takes(cost, None, cx).0);
    let choice = choice.price(lines, cost.unwrap_or_default());
    match way.way {
        MapWay::Both => {
            let once = text(words::EACH_ONCE.say(cx)).style(Type::of(14., 450, 21.));
            choice.more(once.wrap().color(cx.colors().fg_2))
        }
        MapWay::Pack if !way.stays.is_empty() => {
            let stays = lines_stay(way, &from(start, cx), cx);
            let stays = text(stays).style(Type::of(14., 560, 21.)).tabular();
            let above = if is_short { 2. } else { 6. };
            choice
                .more(
                    div()
                        .mt(px(above))
                        .child(stays.wrap().color(cx.colors().fg)),
                )
                .more(kinds(way, cx))
        }
        _ => choice,
    }
}
