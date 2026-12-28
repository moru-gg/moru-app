//! What stands at the top of a pack's page: one sentence that says how things are with its translation, how much of it can be
//! read, and what comes next.

use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, Div, Hsla, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative,
};
use moru_frame::{Going, Need, Place, Wait, by_name, words as common};
use moru_ui::{
    Button, Colors, Curve, Icon, Moving, Room, Text, Touch, Type, appearing, button, icon,
    is_short, plate, pressable, text, waits,
};

use crate::{
    PackScreen,
    data::{Act, Counted, Gift, Given, Pack},
    standing::{Standing, is_closed},
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

/// The tick beside what has just gone in comes once, and slower than anything else.
const TICK: Duration = Duration::from_millis(230);

/// What differs with the window: by its width, and by its height.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub is_narrow: bool,
    is_short: bool,
}

impl Sizes {
    pub fn of(window: &Window) -> Self {
        Self {
            is_narrow: Room::of(window).is_compact(),
            is_short: is_short(window),
        }
    }

    pub fn pick(self, short: f32, normal: f32) -> f32 {
        if self.is_short { short } else { normal }
    }
}

/// The sentence.
fn says(standing: Standing, pack: &Pack, cx: &App) -> SharedString {
    let languages = &pack.languages;
    let words = match standing {
        Standing::Coming(_) => words::AFTER_IT_CAME,
        Standing::GoesIn(_) => words::GOES_IN,
        Standing::ComesOut(_) => words::COMES_OUT,
        Standing::Translating(under_way) => return under_way.say(cx),
        Standing::NotPut(_) => words::NOT_PUT,
        Standing::IsIn { lines, .. } => match lines {
            Some(lines) if lines > 0 => return words::became(lines, languages, cx),
            _ => words::IS_IN,
        },
        Standing::Offered(given) if given.fits => return words::offered(pack, cx),
        Standing::Offered(_) => words::FOR_ANOTHER,
        Standing::Reading | Standing::Counting => return words::counts_in(pack.mods.len(), cx),
        Standing::CountingAgain(_) => words::COUNTS_AGAIN,
        Standing::Unknown => words::TO_SEE_WHAT,
        Standing::Whole(_) => return words::all_of_it(languages, cx),
        Standing::Nothing(_) => return words::nothing_yet(languages, cx),
        Standing::Alone(_) => words::WHEN_ONLINE,
        Standing::Partly(lines) => return words::so_many_left(lines.left(), cx),
    };
    words.say(cx)
}

fn said(words: SharedString, cx: &App) -> Text {
    text(words)
        .style(Type::BODY)
        .tabular()
        .color(cx.colors().fg_2)
}

fn hint(words: SharedString, cx: &App) -> Div {
    let words = text(words).style(Type::of(14., 400, 22.)).wrap();
    div().mt(px(5.)).child(words.color(cx.colors().fg_2))
}

/// `.job-note`: what is still to do before anybody sees it.
fn to_do(words: SharedString, sizes: Sizes, cx: &App) -> Div {
    let style = match sizes.is_short {
        true => Type::of(15., 400, 21.),
        false => Type::of(16., 400, 24.),
    };
    let words = text(words).style(style).wrap().color(cx.colors().fg_2);
    div().mt(px(sizes.pick(3., 6.))).child(words)
}

/// A sign in a line of words that can be pressed, lower than any button is.
fn in_line(
    (id, sign, size): (&'static str, Icon, f32),
    name: SharedString,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    pressable(id, name, &touch, cx)
        .on_click(press)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(24.))
        .h(px(22.))
        .ml(px(-8.))
        .rounded(px(6.))
        .child(icon(sign, size, touch.shade(p.fg_2, p.fg)))
        .children(touch.ring(6., cx))
        .into_any_element()
}

/// `.share-meta`: which file of moru.gg's it is about. `picks`: another one can be taken from here.
fn about(given: &Given, picks: bool, sizes: Sizes, window: &mut Window, cx: &mut Cx) -> Div {
    let p = cx.colors();
    let version = said(words::for_version(&given.version, cx), cx);
    let version = (!given.version.is_empty()).then(|| version.weight(620).color(p.fg));
    let by = given.by.as_ref().map(|by| said(words::made_by(by, cx), cx));
    let line = p.line_strong;
    let facts = given.lines.map(|lines| {
        let show = cx.listener(move |screen: &mut PackScreen, _, window: &mut Window, cx| {
            screen.show_file_facts(lines, window, cx)
        });
        let name = words::FILE_FACTS.say(cx);
        in_line(("file-facts", Icon::Info, 17.), name, show, window, cx)
    });
    let pick = picks.then(|| {
        let pick =
            cx.listener(|screen: &mut PackScreen, _, _: &mut Window, cx| screen.open_picker(cx));
        let name = words::PICK.say(cx);
        in_line(
            ("pick-translation", Icon::ChevronDown, 14.),
            name,
            pick,
            window,
            cx,
        )
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .mt(px(sizes.pick(2., 6.)))
        .child(said(words::FROM_MORU.say(cx), cx))
        .children(version)
        .children(by.map(|by| div().pl(px(14.)).border_l_1().border_color(line).child(by)))
        .children(facts)
        .children(pick)
}

fn big(words: String, style: Type, color: Hsla) -> Text {
    let style = Type {
        tracking: -0.02,
        tabular: true,
        ..style
    };
    text(words).style(style).color(color)
}

fn in_it(pack: &Pack, cx: &App) -> Text {
    let words = text(words::in_it(&pack.languages, cx)).style(Type::of(15., 630, 22.));
    words.color(cx.colors().fg)
}

/// `.stat`: 「전체 77,555줄 중 29,863줄  한국어 38%」
fn stat(lines: Counted, style: Type, pack: &Pack, cx: &App) -> Div {
    let p = cx.colors();
    let percent = lines.percent();
    let color = if percent == 0 { p.fg_2 } else { p.ok };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.))
        .child(said(words::so_many_of(lines, cx), cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(in_it(pack, cx))
                .child(big(format!("{percent}%"), style, color)),
        )
}

/// `.outcome`: 「한국어 44% → 98%」
fn outcome((before, after): (u8, u8), pack: &Pack, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .child(said(words::in_it(&pack.languages, cx), cx))
        .child(big(format!("{before}%"), Type::of(20., 580, 22.), p.fg_2))
        .child(icon(Icon::ArrowRight, 16., p.fg_2))
        .child(big(format!("{after}%"), Type::of(30., 730, 36.), p.ok))
}

/// `.result-rail`: what could be read before, and what came with the translation.
fn result((before, after): (u8, u8), lines: Counted, pack: &Pack, cx: &App) -> Div {
    let p = cx.colors();
    let part = |percent: u8| {
        let share = f32::from(percent.min(100)) / 100.;
        div().h_full().w(relative(share))
    };
    let rail = div()
        .flex()
        .gap(px(2.))
        .h(px(10.))
        .rounded_full()
        .bg(p.line)
        .child(part(before).rounded_l_full().bg(p.cream))
        .child(
            part(after.saturating_sub(before))
                .rounded_r_full()
                .bg(p.sage),
        );
    let left = said(words::still_left(lines.left(), cx), cx);
    div().flex().flex_col().gap(px(10.)).child(rail).child(
        div()
            .flex()
            .justify_between()
            .gap(px(20.))
            .child(said(words::so_many_in(lines, &pack.languages, cx), cx))
            .when(lines.left() > 0, |below| below.child(left)),
    )
}

/// `.progress`
fn progress(percent: u8, color: Hsla, sizes: Sizes, cx: &App) -> Div {
    let p = cx.colors();
    let words = text(words::this_job(percent, cx)).style(Type::of(15., 670, 22.));
    let share = f32::from(percent.min(100)) / 100.;
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .mt(px(sizes.pick(5., 11.)))
        .child(
            div()
                .flex_1()
                .h(px(10.))
                .rounded_full()
                .bg(p.line)
                .child(div().h_full().w(relative(share)).rounded_full().bg(color)),
        )
        .child(words.tabular().color(p.fg))
}

/// A line above what comes second.
fn second(sizes: Sizes, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(20.))
        .mt(px(sizes.pick(10., 18.)))
        .pt(px(sizes.pick(8., 14.)))
        .border_t_1()
        .border_color(cx.colors().line)
}

fn act(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

/// Whether it can't go in, or come out, before the game is over.
pub(crate) fn waits_for_the_game(given: &Given, pack: &Pack) -> bool {
    !given.by_mod && !is_closed(pack)
}

/// Beside the sentence: the one thing there is to do about it.
fn next(standing: Standing, pack: &Pack, is_first: bool, cx: &mut Cx) -> Option<Button> {
    let put = |id: &'static str, words: SharedString, given: &Given, cx: &mut Cx| {
        let put = button(id, words).icon(Icon::Download);
        let put = if is_first { put.primary() } else { put };
        put.disabled(waits_for_the_game(given, pack))
            .on_click(act(Act::Apply, cx))
    };
    Some(match standing {
        Standing::Offered(given) if given.fits => put("put-in", words::ADD.say(cx), given, cx),
        Standing::Offered(given) => put("put-in", words::ADD_THE_SAME.say(cx), given, cx),
        Standing::NotPut(given) => put("put-in-again", words::PUT_AGAIN.say(cx), given, cx),
        Standing::Coming(_) => button("see-coming", common::DETAILS.say(cx))
            .icon(Icon::ChevronDown)
            .on_click(cx.listener(|screen, _, window, cx| screen.show_downloads(window, cx))),
        Standing::Translating(under_way) => match under_way.now {
            Going::Running => button("pause-translation", words::PAUSE.say(cx))
                .icon(Icon::Pause)
                .on_click(act(Act::PauseTranslating, cx)),
            Going::Paused => {
                let place = Place::Translate(pack.id.clone());
                button("see-progress", words::PROGRESS.say(cx))
                    .icon(Icon::Jobs)
                    .on_click(cx.listener(move |screen, _, window, cx| {
                        screen.go(place.clone(), window, cx)
                    }))
            }
            Going::Needs(Need::SignIn) => button("sign-in-again", words::SIGN_IN_AGAIN.say(cx))
                .primary()
                .on_click(act(Act::SignInAgain, cx)),
            Going::Waiting(Wait::Limit) => {
                let other = pack.other_ai.as_ref()?;
                button("go-on-with", words::go_on_with(&other.name, cx))
                    .on_click(act(Act::GoOnWith(other.id.clone()), cx))
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// `.headline`, and what belongs to it. `is_first`: nothing else on the page is what one has come for.
pub fn summary(
    screen: &PackScreen,
    pack: &Pack,
    is_first: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> Div {
    let standing = Standing::of(pack);
    let sizes = Sizes::of(window);
    let words = says(standing, pack, cx);
    let seen = appearing(words.clone(), window, cx);
    let mark = mark(standing, window, cx);
    let p = cx.colors();
    let is_small = sizes.is_narrow || sizes.is_short;
    let is_for_another = matches!(standing, Standing::Offered(given) if !given.fits);
    let style = Type {
        tracking: -0.025,
        ..match (is_small, is_for_another) {
            (true, false) => Type::of(22., 710, 30.),
            (true, true) => Type::of(22., 690, 30.),
            (false, false) => Type::of(25., 710, 34.),
            (false, true) => Type::of(24., 690, 32.),
        }
    };
    let sentence = text(words).style(style).tabular().wrap().color(p.fg);
    let another = matches!(standing, Standing::Whole(_)).then(|| {
        let another = button("another-language", words::ANOTHER_LANGUAGE.say(cx)).link();
        another
            .icon(Icon::Languages)
            .on_click(cx.listener(|screen, _, _, cx| screen.open_languages(cx)))
    });
    let picks = pack.translations.len() > 1 || pack.side_by_side.is_some();
    let below: Vec<AnyElement> = match standing {
        Standing::Offered(given) if given.fits => {
            let word = match waits_for_the_game(given, pack) {
                true => words::AFTER_THE_GAME,
                false => words::CAN_BE_UNDONE,
            };
            let hint = hint(word.say(cx), cx);
            vec![
                about(given, picks, sizes, window, cx).into_any_element(),
                hint.into_any_element(),
            ]
        }
        Standing::Offered(given) => {
            let versions = words::two_versions(&pack.version, &given.version, cx);
            let versions = said(versions, cx).style(Type::of(15., 400, 24.)).tabular();
            let word = match waits_for_the_game(given, pack) {
                true => words::AFTER_THE_GAME,
                false => words::ONLY_THE_SAME,
            };
            let only = text(word.say(cx)).style(Type::of(14., 400, 20.));
            let line = |words: Text| {
                let apart = px(sizes.pick(5., 7.));
                div().mt(apart).child(words.wrap()).into_any_element()
            };
            vec![line(versions), line(only.color(p.fg_2))]
        }
        Standing::NotPut(given) => {
            let why = match &pack.gift {
                Some(Gift::Failed { why, .. }) => *why,
                _ => None,
            };
            let why = why.map(|why| hint(words::kept_out(why).say(cx), cx));
            let about = about(given, picks, sizes, window, cx).into_any_element();
            let why = why.map(IntoElement::into_any_element);
            [about].into_iter().chain(why).collect()
        }
        Standing::GoesIn(given) | Standing::ComesOut(given) => given
            .map(|given| about(given, false, sizes, window, cx).into_any_element())
            .into_iter()
            .collect(),
        Standing::Alone(lines) => {
            let left = said(words::still_left(lines.left(), cx), cx);
            let above = px(sizes.pick(5., 6.));
            vec![div().mt(above).child(left).into_any_element()]
        }
        Standing::Coming(far) => {
            let far = said(far.brief(cx), cx);
            vec![div().mt(px(5.)).child(far).into_any_element()]
        }
        // There from the start, so that it doesn't come between somebody and what is below it.
        Standing::Reading
        | Standing::Counting
        | Standing::CountingAgain(_)
        | Standing::Unknown
        | Standing::Partly(_)
            if pack.gift.is_none() =>
        {
            let asked = pack.by_name;
            let line = asked.map(|asked| by_name(asked, act(Act::FindByName, cx), window, cx));
            line.into_iter().collect()
        }
        // Every line is there, and still the game is in another language. The row of one that is in says so itself.
        Standing::Whole(_)
            if pack.by_mod
                && pack.seen.is_away()
                && !matches!(pack.gift, Some(Gift::In { .. })) =>
        {
            let words = pack.seen.say(&pack.languages.to.say(cx), cx);
            vec![to_do(words, sizes, cx).into_any_element()]
        }
        _ => Vec::new(),
    };
    let usual = Type::of(26., 730, 32.);
    let aside = match standing {
        Standing::CountingAgain(lines)
        | Standing::Whole(lines)
        | Standing::Nothing(lines)
        | Standing::Alone(lines)
        | Standing::Partly(lines) => Some(stat(lines, usual, pack, cx).into_any_element()),
        Standing::IsIn {
            change: Some(change),
            ..
        } => Some(outcome(change, pack, cx).into_any_element()),
        _ => next(standing, pack, is_first, cx).map(IntoElement::into_any_element),
    };
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(20.))
        .min_h(px(36.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(10.))
                        .gap_y(px(2.))
                        .children(mark)
                        .child(div().min_w_0().opacity(seen).child(sentence))
                        .children(another.map(|another| {
                            let high = px(sizes.pick(40., 44.));
                            let line = div().flex().items_center().h(high);
                            line.ml(px(6.)).child(another)
                        })),
                )
                .children(below),
        )
        .children(aside.map(|aside| div().flex_none().child(aside)));
    let bar = match standing {
        Standing::Translating(under_way) => under_way.percent.map(|percent| {
            let color = match under_way.now {
                Going::Running | Going::Placing => p.sage,
                Going::Waiting(_) | Going::Paused => p.cream,
                Going::Needs(_) => p.warn,
            };
            progress(percent, color, sizes, cx)
        }),
        _ => None,
    };
    // One that is offered stands beside the person's own, in a line of its own.
    let also = match (&standing, &pack.gift) {
        (Standing::Translating(_), Some(Gift::Offered(given))) if given.fits => {
            let about = about(given, false, sizes, window, cx).mt(px(0.));
            Some(second(sizes, cx).child(about))
        }
        _ => None,
    };
    let now = match standing {
        Standing::Offered(_) | Standing::NotPut(_) => pack.lines.map(|lines| {
            let words = text(words::IN_THE_GAME.say(cx)).style(Type::of(15., 580, 22.));
            second(sizes, cx).child(words.color(p.fg)).child(stat(
                lines,
                Type::of(21., 730, 32.),
                pack,
                cx,
            ))
        }),
        _ => None,
    };
    let change = match standing {
        Standing::IsIn { change, .. } => change.zip(pack.lines),
        _ => None,
    };
    let change = change.map(|(change, lines)| {
        let above = px(sizes.pick(10., 16.));
        result(change, lines, pack, cx).mt(above)
    });
    let kept = match &pack.gift {
        Some(Gift::In { given, .. }) if !matches!(standing, Standing::Translating(_)) => {
            Some(put_in(screen, given, pack, sizes, window, cx))
        }
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .child(head)
        .children(bar)
        .children(also)
        .children(change)
        .children(now)
        .children(kept)
}

/// In front of the sentence: something goes on, or has just been done, or went wrong.
fn mark(standing: Standing, window: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
    let sign = |sign, cx: &App| icon(sign, 23., cx.colors().cream).into_any_element();
    Some(match standing {
        Standing::GoesIn(_)
        | Standing::ComesOut(_)
        | Standing::Counting
        | Standing::CountingAgain(_) => waits("summary-waits").into_any_element(),
        Standing::Coming(_) => sign(Icon::Download, cx),
        Standing::NotPut(_) => sign(Icon::Alert, cx),
        Standing::IsIn { .. } => {
            let grows = window.use_keyed_state("it-is-in", cx, |_, cx| {
                let mut grows = Moving::at(0., TICK, Curve::Out);
                grows.go(1., cx);
                grows
            });
            let along = grows.read(cx).frame(window, cx);
            let tick = icon(
                Icon::CircleCheck,
                26. * (0.85 + 0.15 * along),
                cx.colors().ok,
            );
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.))
                .opacity(0.4 + 0.6 * along)
                .child(tick)
                .into_any_element()
        }
        _ => return None,
    })
}

/// `.installed-file`: the one that was put in, with the way back.
fn put_in(
    screen: &PackScreen,
    given: &Given,
    pack: &Pack,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Cx,
) -> Div {
    let title = match given.by_mod {
        true => pack.seen.say(&pack.languages.to.say(cx), cx),
        false => words::PUT_IN.say(cx),
    };
    let undo = button("take-out", common::UNDO.say(cx))
        .icon(Icon::Undo)
        .disabled(waits_for_the_game(given, pack))
        .on_click(act(Act::TakeOut, cx));
    let is_open = screen.shows_put_in;
    let chevron = match is_open {
        true => Icon::ChevronUp,
        false => Icon::ChevronDown,
    };
    let details = button("put-in-details", common::DETAILS.say(cx))
        .link()
        .after(chevron)
        .on(is_open)
        .on_click(cx.listener(|screen, _, _, cx| screen.turn_put_in(cx)));
    let line = cx.colors().line;
    let part = || {
        div()
            .mt(px(14.))
            .pt(px(12.))
            .border_t_1()
            .border_color(line)
    };
    let what = is_open.then(|| {
        let words = match given.fits {
            true => words::fitted(&pack.name, cx),
            false => words::ONLY_SAME_WENT_IN.say(cx),
        };
        part().child(said(words, cx).size(14.).wrap())
    });
    let worlds = (pack.has_new_worlds && !given.by_mod).then(|| {
        let again = button("put-into-worlds", words::PUT_AGAIN.say(cx))
            .primary()
            .icon(Icon::Download)
            .disabled(!is_closed(pack))
            .on_click(act(Act::PutIntoWorlds, cx));
        let words = said(words::new_worlds(&pack.languages, cx), cx).size(14.);
        part()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.))
            .child(div().flex_1().min_w_0().child(words.wrap()))
            .child(again)
    });
    plate(cx)
        .mt(px(22.))
        .p(px(20.))
        .border_color(line)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(20.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(text(title).style(Type {
                            tracking: -0.02,
                            ..Type::of(17., 650, 22.)
                        }))
                        .child(about(given, false, sizes, window, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.))
                        .child(details)
                        .child(undo),
                ),
        )
        .children(what)
        .children(worlds)
}
