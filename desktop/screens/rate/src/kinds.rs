//! The kinds of lines there are, each with a bar.

use gpui::{
    App, Context, Div, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative,
};
use moru_frame::{Seen, words as common};
use moru_ui::{
    Colors, Dialog, Icon, Text, Touch, Type, asking, button, dialog, icon, is_short, pressable,
    text,
};

use crate::{
    Rates,
    data::{Act, Count, Kind, Languages, Now, Pictures, Purpose, Rate},
    words,
};

/// What differs with the window: by its width, and by its height.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub is_narrow: bool,
    pub is_short: bool,
    /// The kinds and the mods stand beside each other.
    pub is_split: bool,
    /// Between columns.
    pub gap: Pixels,
    /// How wide the columns are with what can be read, and with what can't yet.
    pub numbers: [Pixels; 2],
    /// How wide the names of mods are, before an example of each, and the room at both ends of such a row.
    pub name: Pixels,
    pub sides: [Pixels; 2],
    /// Between the kinds and the mods, the titles above those and each of their rows.
    pub apart: Pixels,
    pub titles: Pixels,
    pub part: Pixels,
}

impl Sizes {
    pub fn of(window: &Window) -> Self {
        let size = window.viewport_size();
        let (is_narrow, is_short) = (size.width <= px(1060.), is_short(window));
        let (gap, number, name) = match is_narrow {
            true => (16., 108., px(180.)),
            false => (24., 122., (size.width * 0.23).clamp(px(180.), px(300.))),
        };
        let (titles, part) = if is_short { (30., 35.) } else { (34., 40.) };
        Self {
            is_narrow,
            is_short,
            is_split: false,
            gap: px(gap),
            numbers: [px(number); 2],
            name,
            sides: [px(21.); 2],
            apart: px(18.),
            titles: px(titles),
            part: px(part),
        }
    }

    /// Of the kinds, where the mods stand beside them.
    pub fn of_kinds(window: &Window) -> Self {
        Self {
            is_split: true,
            gap: px(14.),
            numbers: [px(96.), px(108.)],
            ..Self::of(window)
        }
    }

    /// Of the mods, where they stand beside the kinds.
    pub fn of_mods(window: &Window) -> Self {
        let name = window.viewport_size().width * 0.13;
        Self {
            is_split: true,
            gap: px(14.),
            numbers: [px(108.), px(116.)],
            name: name.clamp(px(180.), px(300.)),
            sides: [px(4.), px(14.)],
            ..Self::of(window)
        }
    }

    /// The name of a kind has its share of the room, or as much as the longest needs.
    fn kind(self) -> Div {
        match (self.is_split, self.is_narrow) {
            (true, _) => div().flex_none().w(px(166.)),
            (false, true) => div().flex_none().w(px(164.)),
            (false, false) => share(1.).min_w(px(170.)),
        }
    }
}

pub fn share(share: f32) -> Div {
    div().flex_grow(share).flex_shrink(1.).flex_basis(px(0.))
}

/// A number at the end of a row, under its title.
pub fn number(what: impl IntoElement, width: Pixels) -> Div {
    div().flex().flex_none().justify_end().w(width).child(what)
}

/// So many lines, those that can be read or those that can't.
pub fn count(lines: SharedString, is_left: bool, cx: &App) -> Text {
    let p = cx.colors();
    let (weight, color) = if is_left { (630, p.fg) } else { (400, p.fg_2) };
    let words = text(lines).style(Type::of(15., weight, 22.));
    words.tabular().color(color)
}

/// What stands over a column.
pub fn title(words: SharedString, cx: &App) -> Text {
    let words = text(words).style(Type::of(13., 540, 18.));
    words.color(cx.colors().fg_muted)
}

fn mark(purpose: Purpose) -> Icon {
    match purpose {
        Purpose::Things => Icon::Package,
        Purpose::Menus => Icon::Message,
        Purpose::Books => Icon::Book,
        Purpose::Quests => Icon::Flag,
        Purpose::Scripts => Icon::Code,
        Purpose::Code => Icon::Terminal,
    }
}

/// `.breakdown`
pub fn kinds(
    rate: &Rate,
    now: Now,
    read: Pictures,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Context<Rates>,
) -> impl IntoElement + use<> {
    let (above, row) = if sizes.is_short {
        (6., 30.)
    } else {
        (10., 36.)
    };
    let line = |height: f32| div().flex().items_center().gap(sizes.gap).min_h(px(height));
    let kinds: Vec<_> = rate
        .kinds
        .iter()
        .map(|kind| self::kind(kind, &rate.languages, now, row, sizes, window, cx))
        .collect();
    let p = cx.colors();
    let hidden = (rate.needs_mangchi > 0).then(|| {
        let says = text(words::with_mangchi(rate.needs_mangchi, cx)).style(Type::of(14., 400, 22.));
        let put = button("put-mangchi", words::PUT_MANGCHI.say(cx))
            .small()
            .on_click(cx.listener(|rates, _, _, cx| rates.act(Act::PutMangchi, cx)));
        line(row)
            .child(
                share(1.)
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(icon(Icon::Hammer, 16., p.fg_muted))
                    .child(div().min_w_0().child(says.ellipsis().color(p.fg_2))),
            )
            .child(div().flex_none().child(put))
    });
    let [done, left] = sizes.numbers;
    let pictures = (rate.pictures > 0).then(|| {
        let read = match read {
            Pictures::Unread => words::UNREAD.say(cx),
            Pictures::Reading => words::READING.say(cx),
            Pictures::ReadNow(count) => words::read(count, cx),
            Pictures::Read => words::ALL_READ.say(cx),
        };
        let read = text(read).style(Type::of(14., 400, 22.));
        line(row)
            .child(name(
                Icon::Image,
                words::pictures(rate.pictures, cx),
                sizes,
                cx,
            ))
            .child(
                share(2.7)
                    .min_w_0()
                    .child(read.ellipsis().color(p.fg_muted)),
            )
            // As wide as the numbers of the other rows, so that it begins where their bars do.
            .child(div().flex_none().w(done + left + sizes.gap))
    });
    let head = match now {
        Now::Translating(under_way) => {
            let size = if sizes.is_narrow { 14. } else { 15. };
            let (what, note) = match under_way.by_mod {
                None => (words::IN_THE_GAME, words::WHEN_ADDED.say(cx)),
                Some(Seen::AtOnce) => (words::IN_THE_GAME, words::BY_MOD.say(cx)),
                Some(Seen::Unknown) => (words::KIND, words::ONE_BY_ONE.say(cx)),
                Some(seen) => (words::KIND, seen.say(&rate.languages.to.say(cx), cx)),
            };
            let what = text(what.say(cx)).style(Type::of(size, 640, 22.));
            let note = text(note).style(Type::of(13., 450, 18.));
            div()
                .flex()
                .items_baseline()
                .gap(px(if sizes.is_narrow { 8. } else { 12. }))
                .min_w_0()
                .child(div().flex_none().child(what.color(p.fg)))
                .child(div().min_w_0().child(note.ellipsis().color(p.fg_muted)))
        }
        Now::Nothing | Now::Whole | Now::Changing => div().child(title(words::KIND.say(cx), cx)),
    };
    div()
        .flex()
        .flex_col()
        .px(px(20.))
        .pt(px(above))
        .pb(px(above + 2.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line_soft)
        .rounded(px(10.))
        .child(
            line(28.)
                .child(head.flex_1())
                .child(number(title(words::in_it(&rate.languages, cx), cx), done))
                .child(number(title(words::still(&rate.languages, cx), cx), left)),
        )
        .children(kinds)
        .children(hidden)
        .children(pictures)
}

fn name(mark: Icon, words: SharedString, sizes: Sizes, cx: &App) -> Div {
    let p = cx.colors();
    let words = text(words).style(Type::of(15., 530, 22.));
    sizes
        .kind()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(icon(mark, 16., p.fg_muted))
        .child(words.color(p.fg))
}

/// Pressed, it says more of itself.
fn kind(
    kind: &Kind,
    languages: &Languages,
    now: Now,
    height: f32,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Context<Rates>,
) -> impl IntoElement + use<> {
    let id = ("kind", kind.purpose as usize);
    let words = words::purpose(kind.purpose).say(cx);
    let (count, left) = (kind.count, kind.count.left());
    let touch = Touch::on(id, window, cx);
    let show = {
        let (kind, languages) = (kind.clone(), languages.clone());
        cx.listener(move |rates, _, window, cx| {
            rates.show_kind(&kind, &languages, now, window, cx);
        })
    };
    pressable(id, words.clone(), &touch, cx)
        .on_click(show)
        .relative()
        .flex()
        .items_center()
        .gap(sizes.gap)
        .h(px(height))
        .rounded(px(6.))
        .child(name(mark(kind.purpose), words, sizes, cx))
        .child(rail(count, cx))
        .child(number(
            self::count(words::lines(count.done, cx), false, cx),
            sizes.numbers[0],
        ))
        .child(number(
            self::count(words::lines(left, cx), true, cx),
            sizes.numbers[1],
        ))
        .children(touch.ring_inside(6., cx))
}

/// `.rail`
fn rail(count: Count, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    share(2.7).h(px(7.)).rounded_full().bg(p.line).child(
        div()
            .h_full()
            .w(relative(count.share()))
            .rounded_full()
            .bg(p.cream),
    )
}

impl Rates {
    /// A small window that says of a kind what there still is to translate.
    pub fn show_kind(
        &mut self,
        kind: &Kind,
        languages: &Languages,
        now: Now,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = kind.count.left();
        let (purpose, example) = (kind.purpose, kind.example.clone());
        let example = example.filter(|_| left > 0);
        let is_offered = left > 0 && now == Now::Nothing;
        let hidden = self.rate.as_ref().map_or(0, |rate| rate.needs_mangchi);
        let (languages, shell, rates) = (languages.clone(), self.shell.clone(), cx.weak_entity());
        let asked = asking(cx, move |_, cx| {
            let close = {
                let shell = shell.clone();
                move |window: &mut Window, cx: &mut App| {
                    shell
                        .update(cx, |shell, cx| shell.ask(None, window, cx))
                        .ok();
                }
            };
            let says = match left {
                0 if purpose == Purpose::Code && hidden > 0 => words::with_mangchi(hidden, cx),
                0 => words::all_of_it(&languages, cx),
                _ => words::so_many_still(left, &languages, cx),
            };
            let name = common::CLOSE.say(cx);
            let done = button("close-kind", name.clone()).on_click({
                let close = close.clone();
                move |_, window, cx| close(window, cx)
            });
            let only = is_offered.then(|| {
                let (rates, close) = (rates.clone(), close.clone());
                button("only-this-kind", words::ONLY_THIS_KIND.say(cx))
                    .primary()
                    .icon(Icon::Languages)
                    .on_click(move |_, window, cx| {
                        close(window, cx);
                        let go = |rates: &mut Self, cx: &mut Context<Self>| {
                            rates.translate_kind(purpose, window, cx);
                        };
                        rates.update(cx, go).ok();
                    })
            });
            dialog("kind-window", words::purpose(purpose).say(cx))
                .says(says)
                .when_some(example.clone(), |window: Dialog, example| {
                    window.child(self::example(example, &languages, cx))
                })
                .when(purpose == Purpose::Scripts, |window| {
                    window.says(words::WHAT_SCRIPTS_SAY.say(cx))
                })
                .map(|window| match only {
                    Some(only) => window.answer(done.ghost()).answer(only),
                    None => window.answer(done.first()),
                })
                .on_close(name, move |_, window, cx| close(window, cx))
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(asked.into()), window, cx))
            .ok();
    }
}

/// 「영어로 남은 글의 예: Gem of the Samurai」
fn example(line: SharedString, languages: &Languages, cx: &App) -> impl IntoElement + use<> {
    let what = words::example(languages, cx);
    text(format!("{what}: "))
        .style(Type::of(15., 400, 24.))
        .span(line, Some(650), None)
        .wrap()
}
