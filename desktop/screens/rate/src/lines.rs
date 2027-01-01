//! The lines of one mod, each beside its translation. They have the page to themselves.

use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Toggled, div, px, relative,
};
use moru_ui::{
    Colors, Icon, Text, Touch, Type, button, checkbox, pressable, spinner, sticky, text,
};

use crate::{
    Rates,
    data::{Act, Languages, Line, Lines, Now, Part, Stands},
    kinds::{Sizes, share},
    words,
};

/// More at once is nothing anybody reads.
pub const ON_A_PAGE: usize = 50;

/// `.mod-content`
pub fn page(
    screen: &Rates,
    part: &Part,
    languages: &Languages,
    now: Now,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Context<Rates>,
) -> impl IntoElement + use<> {
    let below = match &screen.lines {
        Lines::Looking => instead(spinner(18., cx.colors().fg_muted, cx).into_any_element()),
        Lines::Failed => {
            let again = button("read-again", words::AGAIN.say(cx)).icon(Icon::Refresh);
            let again = again.on_click(cx.listener(|rates, _, _, cx| {
                if let Some(part) = rates.open.clone() {
                    rates.act(Act::Open(part.of), cx);
                }
            }));
            let words = text(words::NOT_READ.say(cx)).style(Type::BODY);
            instead(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(words.color(cx.colors().fg_2))
                    .child(again)
                    .into_any_element(),
            )
        }
        Lines::Here(lines) => found(screen, lines, languages, cx),
    };
    div()
        .flex()
        .flex_col()
        .child(head(part, now, sizes, cx))
        .child(tools(screen, languages, sizes, window, cx))
        .child(below)
}

/// Whose they are, how many are left, and what can be done about it.
fn head(part: &Part, now: Now, sizes: Sizes, cx: &mut Context<Rates>) -> Div {
    let p = cx.colors();
    let style = Type {
        tracking: -0.025,
        ..match sizes.is_narrow || sizes.is_short {
            true => Type::of(22., 710, 30.),
            false => Type::of(25., 710, 34.),
        }
    };
    let name = text(part.name.clone()).style(style).ellipsis().color(p.fg);
    let left = text(words::left(part.count.left(), cx)).style(Type::BODY);
    let left = left.tabular().color(p.fg_muted);
    let back = button("back-to-mods", words::BACK.say(cx))
        .ghost()
        .icon(Icon::ArrowLeft)
        .on_click(cx.listener(|rates, _, _, cx| {
            rates.leave(cx);
        }));
    let next = match now {
        Now::Translating(_) => Some(
            button("see-progress", words::PROGRESS.say(cx))
                .icon(Icon::Jobs)
                .on_click(cx.listener(|rates, _, window, cx| rates.go(window, cx))),
        ),
        Now::Whole => None,
        Now::Nothing | Now::Changing => Some(
            button("translate-one", words::ONLY_THIS.say(cx))
                .icon(Icon::Languages)
                .disabled(now == Now::Changing || part.count.left() == 0)
                .on_click(cx.listener(|rates, _, window, cx| {
                    if let Some(part) = rates.open.clone() {
                        rates.translate_one(part.of, window, cx);
                    }
                })),
        ),
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(36.))
        .mb(px(18.))
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(16.))
                .min_w_0()
                .child(div().flex_none().child(back))
                .child(div().min_w_0().child(name))
                .child(div().flex_none().child(left)),
        )
        .children(next.map(|next| div().flex_none().child(next.primary())))
}

/// `.line-tools`
fn tools(
    screen: &Rates,
    languages: &Languages,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Context<Rates>,
) -> Div {
    let hint = words::find(languages, cx);
    screen
        .search
        .update(cx, |field, cx| field.set_hint(hint, cx));
    let only = screen.only_left;
    let words = words::only_left(languages, cx);
    let touch = Touch::on("only-left", window, cx);
    let turn = cx.listener(move |rates, _, _, cx| rates.show_only_left(!only, cx));
    let check = pressable("only-left", words.clone(), &touch, cx)
        .aria_toggled(match only {
            true => Toggled::True,
            false => Toggled::False,
        })
        .on_click(turn)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(36.))
        .child(
            checkbox("only-left-box", words.clone(), only)
                .large()
                .still(),
        )
        .child(text(words).style(Type::BODY).color(cx.colors().fg))
        .children(touch.ring(6., cx));
    div()
        .flex()
        .items_center()
        .gap(px(20.))
        .min_h(px(if sizes.is_short { 36. } else { 43. }))
        .child(
            div()
                .w(relative(0.46))
                .max_w(px(400.))
                .child(screen.search.clone()),
        )
        .child(check)
}

/// In place of lines.
fn instead(what: AnyElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(96.))
        .child(what)
}

/// A page of those that were found.
fn found(screen: &Rates, lines: &[Line], languages: &Languages, cx: &mut Context<Rates>) -> Div {
    let all = screen.found.len();
    if all == 0 {
        let none = text(words::NONE_LIKE_IT.say(cx)).style(Type::BODY);
        let none = none.color(cx.colors().fg_2);
        let show = button("show-all", words::SHOW_ALL.say(cx)).icon(Icon::Refresh);
        let show = show.on_click(cx.listener(|rates, _, _, cx| rates.show_all(cx)));
        return div()
            .flex()
            .items_center()
            .justify_between()
            .mt(px(8.))
            .min_h(px(38.))
            .child(none)
            .child(show);
    }
    let first = screen.page * ON_A_PAGE;
    let last = all.min(first + ON_A_PAGE);
    let range = text(words::out_of(first + 1, last, all, cx)).style(Type::of(13., 500, 18.));
    let rows: Vec<_> = screen.found[first..last]
        .iter()
        .map(|ix| line(*ix, &lines[*ix], languages, cx))
        .collect();
    let has_more = all > ON_A_PAGE;
    let turns = |place: &'static str, cx: &mut Context<Rates>| {
        let page = screen.page;
        let turn = |id: &'static str, words: SharedString, to: Option<usize>| {
            button((id, usize::from(place == "below")), words)
                .small()
                .disabled(to.is_none())
                .on_click(cx.listener(move |rates, _, _, cx| {
                    if let Some(to) = to {
                        rates.turn_to(to, cx);
                    }
                }))
        };
        let before = turn("lines-before", words::BEFORE.say(cx), page.checked_sub(1));
        let after = turn(
            "lines-after",
            words::AFTER.say(cx),
            (last < all).then_some(page + 1),
        );
        div()
            .flex()
            .gap(px(8.))
            .child(before.icon(Icon::ChevronLeft))
            .child(after.after(Icon::ChevronRight))
    };
    let above = has_more.then(|| turns("above", cx));
    let below = has_more.then(|| turns("below", cx));
    // It stays below the tabs while the lines go by, and lies over them.
    let titles = div()
        .absolute()
        .inset_0()
        .child(sticky(0., titles(languages, cx)).size_full());
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .my(px(8.))
                .min_h(px(30.))
                .child(range.tabular().color(cx.colors().fg_muted))
                .children(above),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .pt(px(TITLES))
                .children(rows)
                .child(titles),
        )
        .children(below.map(|below| div().flex().justify_end().py(px(12.)).child(below)))
}

/// How high the titles of the columns are, which lie over the lines.
const TITLES: f32 = 41.;

/// `.bilingual`
fn columns(what: Text, source: Text, translation: Text) -> Div {
    div()
        .flex()
        .gap(px(24.))
        .px(px(16.))
        .py(px(9.))
        .child(div().flex_none().w(px(95.)).child(what))
        .child(share(1.4).min_w_0().child(source))
        .child(share(1.).min_w_0().child(translation))
}

fn titles(languages: &Languages, cx: &App) -> Div {
    let p = cx.colors();
    let title = |words| {
        let words = text(words).style(Type::of(13., 400, 22.));
        words.color(p.fg_muted)
    };
    let titles = columns(
        title(words::KIND.say(cx)),
        title(words::ORIGINAL.say(cx)),
        title(words::now_in(languages, cx)),
    );
    // What goes by under its corners isn't to be seen there.
    div()
        .w_full()
        .bg(p.bg)
        .child(titles.h(px(TITLES)).bg(p.surface).rounded(px(6.)))
}

fn line(ix: usize, line: &Line, languages: &Languages, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let what = text(words::what(line.what).say(cx)).style(Type::of(13., 500, 22.));
    let muted = |words| {
        let words = text(words).style(Type::of(14., 400, 22.));
        words.wrap().color(p.fg_muted)
    };
    let translation = match (&line.translation, line.stands) {
        (Some(words), Stands::There) => {
            let words = text(words.clone()).style(Type::of(15., 600, 22.));
            words.wrap().color(p.fg)
        }
        (None, Stands::There) => muted(words::on_its_page(languages, cx)),
        (_, Stands::Offered) => muted(words::TO_PUT_IN.say(cx)),
        (_, Stands::Open) => muted(words::not_yet(languages, cx)),
    };
    let source = text(line.source.clone()).style(Type::BODY).wrap();
    let over = p.surface;
    columns(what.color(p.fg_muted), source.color(p.fg), translation)
        .id(("line", ix))
        .border_b_1()
        .border_color(p.line_soft)
        .hover(move |row| row.bg(over))
}
