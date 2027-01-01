//! The question: what is translated now, a line for everything that is decided already, and what it takes.

use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};
use moru_accounts::data::{Ai, AiKind, Stands};
use moru_frame::{
    Place, Section, Seen, Word, by_name,
    words::{self as common, Language, language},
};
use moru_ui::{
    Breadth, Button, Colors, Crumb, Decided, Icon, Touch, Type, button, checkbox, decided,
    decisions, icon, is_short, pressable, question, saying, scroll, stuck, text, waits,
};

use super::{
    Asks, Does, ais, bare, care, does, is_a_choice, is_blind, is_priced, map, offer, only_new,
    quote, wants_pictures,
};
use crate::{
    Workbench, bar,
    data::{Act, Blocked, Cost, Ends, Lost, PayerKind, Preset, Purpose, Start},
    figures::{self, count},
    parts::{Folds, small_link},
    words,
};

/// A map, or the file of a pack. What is said of those needs more room than a small window has for a pack.
fn is_of_file(start: &Start) -> bool {
    start.map.is_some() || start.pack.missing_mods.is_some()
}

pub fn view(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let problem = start.problem.as_ref().map(|problem| {
        let trouble = stuck("trouble", Icon::Alert, words::problem(problem, cx)).in_line();
        let trouble = match problem.detail.is_empty() {
            true => trouble,
            false => trouble.raw_cause(common::DETAILS.say(cx), problem.detail.clone()),
        };
        div().mt(px(14.)).child(trouble)
    });
    let (asked, under, notes) = match &start.map {
        Some(map) => {
            let under = saying(map::under(start, map, cx), window, cx);
            let notes = map::notes(screen, start, map, window, cx);
            (map::asked(start, cx), Some(under), notes)
        }
        None => {
            let lost = lost(screen, start, window, cx).map(Div::into_any_element);
            let note = note(start, window, cx).into_any_element();
            let notes = std::iter::once(note).chain(lost).collect();
            let under = under(start, window, cx);
            (asked(start, cx), under, notes)
        }
    };
    let (is_of_file, is_short) = (is_of_file(start), is_short(window));
    let (above, between) = match (is_short, is_of_file) {
        (false, _) => (16., 6.),
        (true, false) => (12., 3.),
        (true, true) => (8., 3.),
    };
    let decided = decisions(decided_so_far(start, cx));
    let decided = match (is_of_file, offers_plan(start).is_some()) {
        (false, _) => decided,
        (true, false) => decided.at_least(49.),
        (true, true) => decided.at_least(46.),
    };
    let notes = (!notes.is_empty()).then(|| {
        let notes = div().flex().flex_col().items_start().children(notes);
        notes.mt(px(above)).gap(px(between))
    });
    bare("start", screen, Breadth::Question, 620., window)
        .child(head(start, window, cx))
        .child(question(asked, window))
        .children(under)
        .children(start.by_name.map(|asked| {
            let ask = cx.listener(|screen, _, _, cx| screen.act(Act::FindByName, cx));
            by_name(asked, ask, window, cx)
        }))
        .child(decided)
        .children(blind(start, window, cx))
        .children(notes)
        .children(problem)
        .children(missing_roles(start, cx))
        .child(bill(start, window, cx))
        .into_any_element()
}

fn missing_roles(start: &Start, cx: &mut Context<Workbench>) -> Option<Div> {
    if start.blocked != Some(Blocked::RoleAccount) {
        return None;
    }
    let mut missing = offer(start)?.crew.iter().filter(|member| member.missing);
    let first = missing.next()?;
    let model = first.id.clone();
    let rows = std::iter::once(first).chain(missing).map(|member| {
        text(format!(
            "{} · {} · {}",
            member.role.say(cx),
            member.ai.say(cx),
            Word("연결 끊김", "Disconnected").say(cx)
        ))
        .style(Type::of(14., 500, 22.))
        .wrap()
        .color(cx.colors().warn)
    });
    Some(
        div()
            .mt(px(14.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().children(rows))
            .child(
                button("reconnect-role", Word("다시 연결하기", "Reconnect").say(cx))
                    .in_row()
                    .on_click(cx.listener(move |screen, _, window, cx| {
                        screen.act(Act::ReconnectModel(model.clone()), cx);
                        screen.go(Place::Settings(Section::Ais), window, cx);
                    })),
            ),
    )
}

/// The pack, and at the other end what is set for this one translation.
fn head(start: &Start, window: &Window, cx: &mut Context<Workbench>) -> Crumb {
    let languages = bar::languages(&start.source, &start.target, cx)
        .on_click(cx.listener(|screen, _, _, cx| screen.open_details(true, cx)));
    let edge = cx.colors().line_strong;
    // What comes of a pack that isn't here is shown in this place.
    let is_file = start.pack.missing_mods.is_some();
    let free = start.free.then(|| {
        button("free", words::PUT_FREE.say(cx))
            .icon(Icon::Download)
            .tall(34.)
            .lettering(14.)
            .sides(12.)
            .accent(cx.colors().ok, edge)
            .on_click(cx.listener(move |screen, _, window, cx| {
                screen.act(Act::TakeShared, cx);
                if !is_file {
                    screen.go_back(false, window, cx)
                }
            }))
    });
    let beside = div().flex().items_center().gap(px(16.));
    let line = match start.map.is_some() {
        true => bar::line(&map::named(start), window, cx),
        false => bar::line(&start.pack, window, cx),
    };
    line.beside(beside.children(free).child(languages))
}

/// The one thing it is all for, where everything else is left out.
fn only(start: &Start) -> Option<Purpose> {
    let scope = &start.scope;
    if !scope.mods.is_empty() || !scope.files.is_empty() {
        return None;
    }
    let mut left = start
        .units
        .iter()
        .flat_map(|unit| &unit.files)
        .filter(|file| file.lines > 0 && !scope.purposes.contains(&file.purpose))
        .map(|file| file.purpose);
    let one = left.next()?;
    left.all(|other| other == one).then_some(one)
}

/// Somebody has picked what it is for.
fn is_picked(start: &Start) -> bool {
    is_a_choice(&start.scope) && !start.is_rest
}

fn asked(start: &Start, cx: &App) -> SharedString {
    let word = match start.lines {
        0 if wants_pictures(start) && !is_blind(start) => words::ASK_PICTURES,
        0 if start.kept > 0 && !start.is_rest => {
            return words::counted(words::ASK_KEPT, "n", start.kept, cx);
        }
        0 => words::NOTHING_CHOSEN,
        _ if is_picked(start) && only(start) == Some(Purpose::Quests) => words::ASK_QUESTS,
        _ if only_new(start) => words::ASK_NEW,
        _ if start.pack.missing_mods.is_some() && is_quests_and_menus(start) => words::ASK_FILE,
        _ if is_a_choice(&start.scope) => words::ASK_CHOSEN,
        _ if start.existing + start.kept > 0 => words::ASK_REST,
        _ => words::ASK,
    };
    words::counted(word, "n", start.lines, cx)
}

fn is_quests_and_menus(start: &Start) -> bool {
    let mut files = start.units.iter().flat_map(|unit| &unit.files);
    files.all(|file| matches!(file.purpose, Purpose::Quests | Purpose::Menus))
}

/// Whether the lines that another translation has are kept is for whoever starts a new one to say.
fn turn_over(
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Option<impl IntoElement + use<>> {
    let (word, sign, act) = match (start.anew, start.kept + start.shown) {
        _ if start.is_rest || start.runs => return None,
        (true, _) => (words::KEEP_TRANSLATED, Icon::Undo, Act::TranslateRest),
        (false, 1..) => (words::ALL_ANEW, Icon::Refresh, Act::TranslateAnyway),
        (false, 0) => return None,
    };
    let turn = cx.listener(move |screen: &mut Workbench, _: &gpui::ClickEvent, _, cx| {
        screen.act(act.clone(), cx)
    });
    let style = Type::of(14., 600, 22.);
    let link = small_link("anew", word.say(cx), (sign, 14.), style, turn, window, cx);
    Some(link.py_0().gap(px(5.)))
}

/// What stays as it is, and where else the pack could get its translation.
fn under(start: &Start, window: &mut Window, cx: &mut Context<Workbench>) -> Option<Div> {
    // Where nothing is left, the question itself says how many are kept.
    let kept = start.mended + if start.anew { 0 } else { start.kept };
    let words = if start.is_rest {
        Some(words::STAYS_FROM_BEFORE.say(cx))
    } else if kept > 0 && start.lines > 0 {
        Some(words::counted(words::REUSED, "n", kept, cx))
    } else if start.pack.missing_mods.is_some() && is_quests_and_menus(start) {
        None
    } else if is_a_choice(&start.scope) && wants_pictures(start) && !is_blind(start) {
        Some(words::PICTURES_LATER.say(cx))
    } else {
        (start.existing > 0).then(|| {
            let to = words::game_language(&start.target, cx);
            let all = [("n", &*count(start.existing)), ("to", &to)];
            words::fill(words::STAYS_AS_IT_IS, &all, cx)
        })
    };
    let turn = turn_over(start, window, cx);
    if words.is_none() && turn.is_none() && !start.free {
        return None;
    }
    let free = start.free.then(|| {
        text(words::FREE_ONE.say(cx))
            .style(Type::of(14., 400, 22.))
            .color(cx.colors().fg_2)
    });
    Some(
        div()
            .flex()
            .items_end()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_wrap()
                    .items_end()
                    .gap_x(px(8.))
                    .min_w_0()
                    .children(words.map(|words| saying(words, window, cx)))
                    .children(turn),
            )
            .children(free.map(|free| div().flex_none().child(free))),
    )
}

// --- What is decided ---

fn decided_so_far(start: &Start, cx: &mut Context<Workbench>) -> Vec<Decided> {
    let ask = |asks| {
        move |screen: &mut Workbench,
              _: &gpui::ClickEvent,
              window: &mut Window,
              cx: &mut Context<Workbench>| screen.ask(asks, window, cx)
    };
    let what = decided("what", words::WHAT.say(cx), what(start, cx));
    let what = match start.is_rest || start.only_whole {
        // There is nothing to choose.
        true => what.fixed(),
        false => what.on_click(cx.listener(ask(Asks::What))),
    };
    let does = match start.slow {
        true => words::SLOW_DOES,
        false => care::does(start.chosen),
    };
    let care = decided(
        "care",
        words::CARE.say(cx),
        care::name(start.chosen).say(cx),
    )
    .note(does.say(cx))
    .on_click(cx.listener(ask(Asks::Care)));
    let care = match start.chosen {
        Preset::Balanced => care.praise(words::RECOMMENDED.say(cx)),
        _ => care,
    };
    let mut all = match &start.map {
        Some(map) => map::decided_so_far(start, map, cx),
        None if start.pack.missing_mods.is_none() => vec![what],
        // Of a file there is only so much, and nothing to choose from.
        None => Vec::new(),
    };
    all.push(care);
    if let Some(ai) = used(start) {
        let model = offer(start).map(|offer| &offer.model).or(ai.model.as_ref());
        all.push(
            decided(
                "who",
                words::WHO.say(cx),
                ais::called(ai, model.map(|model| &**model), cx),
            )
            .note(ais::pays(ai, cx))
            .on_click(cx.listener(ask(Asks::Who))),
        );
    }
    all
}

fn used(start: &Start) -> Option<&Ai> {
    start.ais.iter().map(|one| &one.ai).find(|ai| ai.in_use)
}

fn what(start: &Start, cx: &App) -> SharedString {
    let picked = is_picked(start).then(|| match only(start) {
        Some(purpose) => Some(words::purpose(purpose).say(cx)),
        None => few_mods(start, cx),
    });
    if let Some(picked) = picked.flatten() {
        return picked;
    }
    let word = match () {
        () if only_new(start) => words::NEW_ONLY,
        () if is_a_choice(&start.scope) => words::CHOSEN_ONLY,
        () if start.pictures == 0 => words::EVERYTHING,
        () if wants_pictures(start) && !is_blind(start) => words::WITH_PICTURES,
        () => words::BUT_PICTURES,
    };
    word.say(cx)
}

/// The mod it is for, or how many those are, where only a few are in.
fn few_mods(start: &Start, cx: &App) -> Option<SharedString> {
    let scope = &start.scope;
    if scope.mods.is_empty() || !scope.files.is_empty() {
        return None;
    }
    let is_out = |id: &SharedString| scope.mods.contains(id);
    let with_text = start.units.iter().filter(|unit| {
        let is_there = |file: &crate::data::ScopeFile| file.lines > 0;
        !unit.ids.is_empty() && unit.files.iter().any(is_there)
    });
    let (out, taken): (Vec<_>, Vec<_>) = with_text.partition(|unit| unit.ids.iter().any(is_out));
    match &taken[..] {
        [one] => Some(crate::scope::unit_name(one, cx)),
        some if some.len() < out.len() => {
            Some(words::counted(words::MODS_CHOSEN, "n", some.len(), cx))
        }
        _ => None,
    }
}

/// It leaves the words in pictures as they are, though somebody wants them.
fn blind(start: &Start, window: &mut Window, cx: &mut Context<Workbench>) -> Option<Div> {
    if !is_blind(start) || !wants_pictures(start) {
        return None;
    }
    let from = words::game_language(&start.source, cx);
    let p = cx.colors();
    let sees = small_link(
        "sees",
        words::ONE_THAT_SEES.say(cx),
        (Icon::ChevronRight, 14.),
        Type::of(14., 600, 22.),
        cx.listener(|screen, _: &gpui::ClickEvent, window, cx| screen.ask(Asks::Who, window, cx)),
        window,
        cx,
    )
    .gap(px(3.));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .mt(px(if is_short(window) { 8. } else { 14. }))
            .child(icon(Icon::Image, 16., p.warn))
            .child(
                div().flex_1().min_w_0().child(
                    text(words::fill(words::BLIND, &[("from", &from)], cx))
                        .style(Type::of(14., 400, 21.))
                        .wrap()
                        .color(p.fg_2),
                ),
            )
            .child(sees),
    )
}

// --- What becomes of it ---

/// Where the translation goes, or when the game shows it.
fn becomes(start: &Start, cx: &App) -> (Icon, SharedString) {
    let to = words::game_language(&start.target, cx);
    let once = start.instead_of.as_ref();
    let before = once.map(|once| words::game_language(&once.language, cx));
    let fill = |word| {
        let before = before.clone().unwrap_or_default();
        words::fill(word, &[("to", &to), ("before", &before)], cx)
    };
    if start.pack.missing_mods.is_some() {
        return (Icon::Folder, words::FILES_FOR_GAME.say(cx));
    }
    match (start.ends, once) {
        (Ends::Saved, Some(_)) => (Icon::Folder, fill(words::ONCE_SAVES)),
        (Ends::Saved, None) => (Icon::Folder, words::SAVES.say(cx)),
        (Ends::PutIn, Some(once)) if once.is_in => (Icon::Undo, fill(words::ONCE_PUTS_IN)),
        (Ends::PutIn, Some(_)) => (Icon::Undo, fill(words::ONCE)),
        (Ends::PutIn, None) => (Icon::Undo, words::PUTS_IN.say(cx)),
        (Ends::Shown(Seen::OnceChosen), Some(_)) => (Icon::Monitor, fill(words::ONCE_SHOWN)),
        (Ends::Shown(seen), _) => {
            let words = match seen {
                Seen::AtOnce => words::SHOWN_AS_IT_COMES.say(cx),
                Seen::Unknown => words::SAVED_AS_IT_COMES.say(cx),
                seen => seen.say(&to, cx),
            };
            (Icon::Monitor, words)
        }
    }
}

/// How high a line under what is decided is at least.
pub fn least(start: &Start, window: &Window) -> f32 {
    match is_of_file(start) && is_short(window) {
        true => 22.,
        false => 24.,
    }
}

fn note(start: &Start, window: &Window, cx: &App) -> Div {
    let p = cx.colors();
    let (sign, words) = becomes(start, cx);
    div()
        .flex()
        .w_full()
        .items_center()
        .gap(px(9.))
        .min_h(px(least(start, window)))
        .child(icon(sign, 16., p.fg_muted))
        .child(
            div().flex_1().min_w_0().child(
                text(words)
                    .style(Type::of(14., 470, 22.))
                    .wrap()
                    .color(p.fg_muted),
            ),
        )
}

fn lost_of(lost: &Lost, start: &Start, cx: &App) -> SharedString {
    let word = match lost.purpose {
        Purpose::Books => words::BOOKS_LOST,
        Purpose::Quests => words::QUESTS_LOST,
        Purpose::Menus => words::MENUS_LOST,
        _ => words::SOME_LOST,
    };
    let from = words::game_language(&start.source, cx);
    words::fill(word, &[("name", &lost.name), ("from", &from)], cx)
}

/// What somebody will read in the old language in the game, because nobody can read it here.
fn lost(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Option<Div> {
    const LOST: &str = "lost";
    let first = start.lost.first()?;
    let more = start.lost.len() - 1;
    let label = match more {
        0 => lost_of(first, start, cx),
        more => {
            let from = words::game_language(&start.source, cx);
            let all = [
                ("name", &*first.name),
                ("n", &*count(more)),
                ("from", &from),
            ];
            words::fill(words::MORE_LOST, &all, cx)
        }
    };
    let open = screen.is_unfolded(LOST);
    let touch = Touch::on(LOST, window, cx);
    let p = cx.colors();
    let sign = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let turn =
        cx.listener(|screen: &mut Workbench, _: &gpui::ClickEvent, _, cx| screen.unfold(LOST, cx));
    let line = pressable(LOST, label.clone(), &touch, cx)
        .aria_expanded(open)
        .on_click(turn)
        .relative()
        .flex()
        .items_center()
        .gap(px(9.))
        .min_h(px(24.))
        .child(icon(Icon::Info, 16., p.fg_muted))
        .child(
            div().min_w_0().child(
                text(label)
                    .style(Type::of(14., 470, 22.))
                    .wrap()
                    .color(p.fg_2),
            ),
        )
        .child(icon(sign, 16., p.fg_2))
        .children(touch.ring(4., cx));
    let said = |words: SharedString| {
        text(words)
            .style(Type::of(14., 470, 22.))
            .wrap()
            .color(p.fg_2)
    };
    let inside: Vec<_> = match (open, more) {
        (false, _) => Vec::new(),
        (true, 0) => vec![said(words::LOST_IS.say(cx))],
        (true, _) => {
            let all = start.lost.iter();
            all.map(|lost| said(lost_of(lost, start, cx))).collect()
        }
    };
    let high = (inside.len() as f32 * 22.).min(96.);
    Some(
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(line)
            .when(open, |lines| {
                lines.child(
                    div()
                        .w_full()
                        .h(px(high))
                        .mt(px(5.))
                        .ml(px(8.))
                        .border_l_2()
                        .border_color(p.line_strong)
                        .child(
                            scroll("lost-lines", &screen.files_scroll)
                                .child(div().flex().flex_col().pl(px(13.)).children(inside)),
                        ),
                )
            }),
    )
}

// --- What it takes, and the button ---

fn bill(start: &Start, window: &mut Window, cx: &mut Context<Workbench>) -> Div {
    let is_short = is_short(window);
    let offers_plan = offers_plan(start);
    // What it costs stands over how it could cost less.
    let has_two_lines = offer(start).is_some_and(|offer| offer.slow.is_some());
    let above = match (is_short, offers_plan.is_some(), is_of_file(start)) {
        (false, true, _) => 23.,
        (false, false, true) => 26.,
        (false, false, false) => 34.,
        (true, true, true) => 7.,
        (true, true, false) => 12.,
        (true, false, true) if has_two_lines => 9.,
        (true, false, true) => 13.,
        (true, false, false) => 18.,
    };
    let does = does(start);
    let bill = div().flex().flex_col().mt(px(above));
    let bill = match does {
        Does::ChooseWhat => bill,
        _ => bill.child(estimate(start, offers_plan, window, cx).mb(px(if is_short {
            9.
        } else {
            13.
        }))),
    };
    let bill = if offer(start).is_some_and(|offer| offer.custom_roles && !offer.crew.is_empty()) {
        bill.child(
            div().flex().justify_center().mb(px(8.)).child(
                button(
                    "estimate-models",
                    Word("모델과 추론 강도", "Models & reasoning").say(cx),
                )
                .in_row()
                .ghost()
                .lettering(13.)
                .tall(28.)
                .on_click(cx.listener(|screen, _, _, cx| screen.open_details(true, cx))),
            ),
        )
    } else {
        bill
    };
    bill.child(go(start, does, is_short, cx))
}

/// A subscription makes it free for whom has one, which nobody finds out who has only pasted a key.
fn offers_plan(start: &Start) -> Option<&Ai> {
    if offer(start).is_some_and(|offer| offer.custom_roles) {
        return None;
    }
    let connected = || start.ais.iter().filter(|one| one.ai.is_connected());
    let has_only_keys =
        connected().next().is_some() && connected().all(|one| is_priced(one.ai.kind));
    let mut plans = start.ais.iter().map(|one| &one.ai);
    let plan = plans.find(|ai| ai.kind == AiKind::Plan && ai.stands == Stands::Away)?;
    let costs = offer(start).is_none_or(|offer| !is_nothing(quote(offer, start.slow).0));
    (has_only_keys && costs).then_some(plan)
}

/// All of it is there already, so there is no limit to say and no way to have it for less.
fn is_nothing(cost: &Cost) -> bool {
    cost.usd.is_some_and(|usd| usd.1 <= 0.)
}

/// With what one spends for this model, what nobody can say of it, or that it is still being found out.
fn estimate(
    start: &Start,
    plan: Option<&Ai>,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    let is_short = is_short(window);
    let p = cx.colors();
    let plan = plan.map(|plan| sign_in(plan, window, cx));
    let column = div().flex().flex_col().items_center();
    let is_counting = start.blocked == Some(Blocked::Counting) && offer(start).is_some();
    let line = || {
        let line = div().flex().flex_wrap().items_center().justify_center();
        line.gap_x(px(20.))
            .min_h(px(24.))
            .children(is_counting.then(|| waits("prices")))
    };
    let plain = |words: SharedString| {
        text(words)
            .style(Type::of(15., 400, 24.))
            .tabular()
            .color(p.fg_2)
    };
    let strong = |words: SharedString| {
        let style = Type::of(15., 630, 24.);
        text(words).style(style).tabular().color(p.fg)
    };
    let with = |sign: Icon, color: gpui::Hsla, size: f32, words: AnyElement| {
        let part = div().flex().items_center().gap(px(7.));
        part.child(icon(sign, size, color)).child(words)
    };
    let Some(offer) = offer(start) else {
        let line = line()
            .child(waits("prices"))
            .child(plain(words::ESTIMATING.say(cx)));
        return column
            .gap(px(if is_short { 3. } else { 5. }))
            .child(line)
            .children(plan);
    };
    let (cost, minutes) = quote(offer, start.slow);
    let duration = minutes.map(|minutes| figures::duration(minutes, language(cx)));
    let time = |size: f32, style: Type| {
        let words = text(duration.clone()?);
        let words = words.style(style).tabular().color(p.fg);
        Some(with(
            Icon::Clock,
            p.fg_muted,
            size,
            words.into_any_element(),
        ))
    };
    if cost.unpriced.is_some() {
        let words = strong(words::NO_PRICE.say(cx)).wrap().into_any_element();
        return column.child(line().child(with(Icon::Alert, p.warn, 16., words)));
    }
    let bold = Type::of(15., 630, 24.);
    match cost.payer.kind {
        PayerKind::Free => {
            let depends = plain(words::TIME_DEPENDS.say(cx)).into_any_element();
            let depends = with(Icon::Clock, p.fg_muted, 16., depends);
            let time = time(16., bold).unwrap_or(depends);
            let free = strong(words::FREE.say(cx)).into_any_element();
            let free = with(Icon::Wallet, p.fg_muted, 16., free);
            return column.child(line().child(time).child(free));
        }
        PayerKind::Plan => {
            let nothing = strong(words::NOTHING_EXTRA.say(cx)).into_any_element();
            let nothing = with(Icon::Wallet, p.fg_muted, 16., nothing);
            let word = match start.goes_on {
                true => words::PLAN_GOES_ON,
                false => words::PLAN_WAITS,
            };
            let limit = Type::of(if is_short { 13. } else { 14. }, 400, 21.);
            let limit = text(word.say(cx)).style(limit).wrap().centered();
            return column
                .gap(px(if is_short { 3. } else { 7. }))
                .child(line().children(time(16., bold)).child(nothing))
                .child(limit.color(p.fg_2));
        }
        PayerKind::Key | PayerKind::Organization => {}
    }
    let Some(usd) = cost.usd else {
        let word = match start.lines {
            0 => words::PICTURES_COST,
            _ => words::NO_ESTIMATE,
        };
        let line = line().child(plain(word.say(cx)));
        return column.gap(px(5.)).child(line).children(plan);
    };
    let price = figures::about(usd, language(cx));
    let Some(slow) = offer.slow.as_ref().filter(|_| !is_nothing(cost)) else {
        let cap = cap(cost, start, 14., window, cx);
        let price = with(
            Icon::Wallet,
            p.fg_muted,
            16.,
            strong(price.into()).into_any_element(),
        );
        let line = line().children(time(16., bold)).child(price).children(cap);
        return column.gap(px(5.)).child(line).children(plan);
    };
    let large = Type::of(if is_short { 16. } else { 17. }, 670, 24.);
    let price = text(price).style(large).tabular().color(p.fg);
    let price = with(Icon::Wallet, p.fg_2, 18., price.into_any_element());
    let between = match (is_short, plan.is_some()) {
        (false, false) => 7.,
        (false, true) => 5.,
        (true, false) => 4.,
        (true, true) => 3.,
    };
    let cap = cap(cost, start, 13., window, cx);
    let instead = (!start.slow)
        .then_some(slow.cost.usd)
        .flatten()
        .map(|usd| figures::about(usd, language(cx)).into());
    column
        .gap(px(between))
        .child(
            line()
                .gap_x(px(22.))
                .children(time(18., large))
                .child(price),
        )
        .children(plan)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_x(px(22.))
                .child(slowly(start.slow, instead, window, cx))
                .children(cap),
        )
}

/// 「ChatGPT 구독이 있으면 추가 요금 없이 할 수 있어요 ChatGPT로 로그인 ›」
fn sign_in(plan: &Ai, window: &mut Window, cx: &mut Context<Workbench>) -> AnyElement {
    const SIGN_IN: &str = "sign-in";
    let touch = Touch::on(SIGN_IN, window, cx);
    let (id, kind) = (plan.id.clone(), plan.kind);
    let signs_in = words::fill(words::SIGN_IN_WITH, &[("name", &plan.name)], cx);
    let (height, size) = if is_short(window) {
        (23., 13.)
    } else {
        (26., 14.)
    };
    let p = cx.colors();
    let words = text(words::HAVE_A_PLAN.say(cx))
        .style(Type::of(size, 460, 21.))
        .wrap()
        .color(p.fg_2);
    let leads = text(signs_in.clone())
        .style(Type::of(size, 600, 21.))
        .when(touch.over > 0., |words| words.underlined())
        .color(p.fg);
    pressable(SIGN_IN, signs_in, &touch, cx)
        .on_click(
            cx.listener(move |screen, _, window, cx| screen.connect(id.clone(), kind, window, cx)),
        )
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .min_h(px(height))
        .child(div().min_w_0().child(words))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(3.))
                .child(leads)
                .child(icon(Icon::ChevronRight, 14., p.fg_muted)),
        )
        .children(touch.ring(4., cx))
        .into_any_element()
}

/// The box that makes it take hours for about half of it. Once it is on, what stands over it is that already.
fn slowly(
    on: bool,
    instead: Option<SharedString>,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    const SLOW: &str = "slow";
    let touch = Touch::on(SLOW, window, cx);
    let p = cx.colors();
    let color = if on { p.fg } else { touch.shade(p.fg_2, p.fg) };
    let label = words::SLOW_FOR_HALF.say(cx);
    let toggled = if on { Toggled::True } else { Toggled::False };
    pressable(SLOW, label.clone(), &touch, cx)
        .role(Role::CheckBox)
        .aria_toggled(toggled)
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(Act::SetSlow(!on), cx)))
        .relative()
        .flex()
        .items_center()
        .gap(px(6.))
        .min_h(px(24.))
        .child(checkbox("slow-box", "", on).small().still())
        .child(text(label).style(Type::of(14., 550, 24.)).color(color))
        .children(instead.map(|price| {
            text(price)
                .style(Type::of(14., 480, 24.))
                .tabular()
                .color(p.fg_2)
        }))
        .children(touch.ring(4., cx))
        .into_any_element()
}

/// The most it can come to. What somebody has typed himself is said as he did.
pub fn most(cost: &Cost, limit: Option<f64>, cx: &App) -> Option<String> {
    let cap = cost.cap?;
    let is_own = limit.is_some_and(|limit| limit <= cap);
    let typed = || count(figures::typed(cap, language(cx)) as usize);
    Some(match (is_own, language(cx)) {
        (false, language) => figures::at_most(cap, language),
        (true, Language::Korean) => format!("{}원", typed()),
        (true, Language::English) => format!("${}", typed()),
    })
}

fn cap(
    cost: &Cost,
    start: &Start,
    size: f32,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Option<AnyElement> {
    const CAP: &str = "cap";
    let most = most(cost, start.limit, cx).filter(|_| !is_nothing(cost));
    let most: SharedString = most?.into();
    let label = words::fill(words::STOPS_BEFORE, &[("cap", &most)], cx);
    let pays = used(start).map(|ai| ai.maker.clone()).unwrap_or_default();
    let touch = Touch::on(CAP, window, cx);
    let p = cx.colors();
    let color = touch.shade(p.fg_muted, p.fg);
    let words = text(label.clone())
        .style(Type::of(size, 550, 24.))
        .tabular()
        .when(touch.over > 0., |words| words.underlined())
        .color(color);
    Some(
        pressable(CAP, label, &touch, cx)
            .on_click(cx.listener(move |screen, _, window, cx| {
                screen.explain_limit(most.clone(), pays.clone(), window, cx)
            }))
            .relative()
            .flex()
            .items_center()
            .gap(px(4.))
            .min_h(px(24.))
            .child(words)
            .child(icon(Icon::Info, 15., color))
            .children(touch.ring(4., cx))
            .into_any_element(),
    )
}

/// The one thing the page is for.
fn go(start: &Start, does: Does, is_short: bool, cx: &mut Context<Workbench>) -> AnyElement {
    let label = match start.queues {
        true => words::BEGIN_NEXT,
        false => words::BEGIN,
    };
    let is_starting = start.blocked == Some(Blocked::Starting);
    // What it says is what one agrees to, so that goes along.
    let agreed = offer(start).map(|offer| quote(offer, start.slow).0.clone());
    let begin = cx.listener(move |screen: &mut Workbench, _: &gpui::ClickEvent, _, cx| {
        if let Some(cost) = agreed.clone() {
            screen.act(Act::Begin(cost), cx)
        }
    });
    match does {
        Does::Begin | Does::Wait => button("begin", label.say(cx))
            .submit()
            .busy(is_starting)
            .disabled(does == Does::Wait)
            .on_click(begin)
            .into_any_element(),
        Does::Show => button("begin", words::SEE_PROGRESS.say(cx))
            .submit()
            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Watch, cx)))
            .into_any_element(),
        Does::ChooseWhat => button("begin", words::WHAT_TITLE.say(cx))
            .submit()
            .on_click(cx.listener(|screen, _, window, cx| screen.ask(Asks::What, window, cx)))
            .into_any_element(),
        Does::BeginUnlimited => {
            let half = |button: Button| {
                let button = button.tall(if is_short { 46. } else { 52. });
                div().flex_1().min_w_0().child(button.lettering(16.).wide())
            };
            let other = button("other-ai", words::OTHER_AI.say(cx))
                .primary()
                .first()
                .on_click(cx.listener(|screen, _, window, cx| screen.ask(Asks::Who, window, cx)));
            let unlimited = button("begin", words::BEGIN_UNLIMITED.say(cx)).on_click(begin);
            div()
                .flex()
                .gap(px(12.))
                .child(half(unlimited))
                .child(half(other))
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Stage, sample};

    #[test]
    fn nobody_is_told_how_to_have_it_for_less_than_nothing() {
        for (name, costs) in [("start-kept", true), ("start-all-kept", false)] {
            let Stage::Start(start) = sample::state(name) else {
                panic!("{name} is no pack before it begins");
            };
            let (cost, _) = quote(offer(&start).unwrap(), start.slow);
            assert_eq!(is_nothing(cost), !costs, "{name}");
            assert_eq!(offers_plan(&start).is_some(), costs, "{name}");
        }
    }
}
