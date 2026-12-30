//! The packs of this computer, to begin with one of them. Where there are none, one that many play.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{Both, Word, parts::emblem, words as common};
use moru_home::data::{Library, Pack};
use moru_ui::{
    Button, Colors, Icon, Kind, Type, button, is_short, question, reading, saying, text, waits,
};

use crate::{First, data::Offered, words};

/// How many are seen at once.
const PER_LEAF: usize = 5;

/// All of them, the one played last first and those that never were at the end.
pub(crate) fn in_order(library: &Library) -> Vec<&Pack> {
    let mut packs: Vec<_> = library.packs.iter().collect();
    packs.sort_by_key(|pack| pack.played.unwrap_or(u32::MAX));
    packs
}

/// Which of so many packs are on a leaf of the list. There may be fewer than when somebody turned to it.
fn on_leaf(leaf: usize, count: usize) -> Range<usize> {
    let last = count.saturating_sub(1) / PER_LEAF;
    let from = leaf.min(last) * PER_LEAF;
    from..(from + PER_LEAF).min(count)
}

/// The packs that are seen, by their ids, whose lines nobody has counted yet.
pub(crate) fn uncounted(leaf: usize, library: &Library) -> Vec<SharedString> {
    let packs = in_order(library);
    let seen = packs[on_leaf(leaf, packs.len())].iter();
    seen.filter(|pack| pack.is_here() && pack.spoken.is_none())
        .map(|pack| pack.id.clone())
        .collect()
}

/// How many are in each launcher, and at the end how many in none of them.
fn launchers(library: &Library, cx: &Context<First>) -> Vec<(SharedString, usize)> {
    let packs = library.packs.iter();
    let from = packs.filter_map(|pack| Some(pack.theirs.as_ref()?.launcher.clone()));
    let mut from: Vec<_> = from.collect();
    from.sort();
    let ours = library.packs.len() - from.len();
    let same = from.chunk_by(|one, other| one == other);
    let theirs = same.map(|same| (same[0].clone(), same.len()));
    let ours = (ours > 0).then(|| (words::OURS.say(cx), ours));
    theirs.chain(ours).collect()
}

/// Which pack somebody wants to play.
pub fn packs(first: &First, window: &mut Window, cx: &mut Context<First>) -> AnyElement {
    let library = first.library(cx);
    if library.looking {
        let looking = reading("looking-for", words::LOOKING.say(cx));
        return first.around([looking.into_any_element()], window, cx);
    }
    if library.packs.is_empty() {
        return none(first, window, cx);
    }
    let packs = in_order(&library);
    let seen = on_leaf(first.leaf, packs.len());
    let here = first.here(cx);
    let about = match here.has_official && first.plays_officially(cx) {
        true => words::STAY_OFFICIAL,
        false => words::STAY,
    };
    let short = is_short(window);
    let (above, height) = if short { (10., 230.) } else { (20., 322.) };
    let language = here.language.as_ref();
    let rows = packs[seen.clone()].iter().enumerate();
    let rows: Vec<_> = rows
        .map(|(ix, pack)| {
            let row = Row {
                name: &pack.name,
                icon: pack.icon.as_ref().map(|icon| &icon.path),
                says: says(pack, language, cx),
            };
            let play = play(first, pack, ix == 0, cx);
            row.draw(play, ix > 0, window, cx)
        })
        .collect();
    let p = cx.colors();
    let list = div()
        .mt(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        // The last leaf is as high as the others, so that what is under it stays where it is.
        .when(packs.len() > PER_LEAF, |list| list.h(px(height)))
        .children(rows);
    let all = button("all", words::see_all(packs.len(), cx))
        .icon(Icon::Grid)
        .on_click(cx.listener(|first, _, window, cx| first.go_on(window, cx)));
    let ways = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .mt(px(above))
        .child(pick_folder(cx).ghost())
        .child(all);
    let title = words::WHICH.say(cx);
    let parts = [
        question(title, window).into_any_element(),
        saying(about.say(cx), window, cx).into_any_element(),
        tools(&library, seen, window, cx).into_any_element(),
        list.into_any_element(),
        ways.into_any_element(),
    ];
    first.around(parts, window, cx)
}

/// Where the packs are from, and the way to those that aren't seen.
fn tools(
    library: &Library,
    seen: Range<usize>,
    window: &Window,
    cx: &mut Context<First>,
) -> impl IntoElement + use<> {
    let count = library.packs.len();
    let p = cx.colors();
    let from = launchers(library, cx).into_iter().map(|(name, count)| {
        let style = Type::of(14., 400, 22.);
        div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .child(text(name).style(style).color(p.fg_muted))
            .child(text(count.to_string()).style(style).weight(620).color(p.fg))
    });
    let from = div()
        .flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .gap_x(px(22.))
        .children(from);
    let turn = |id, label: Word, sign, to: Option<usize>, cx: &mut Context<First>| {
        let button = button(id, label.say(cx)).icon(sign).alone(28., 28.);
        match to {
            Some(to) => {
                button.on_click(cx.listener(move |first, _, _, cx| first.show_leaf(to, cx)))
            }
            // Without an edge it doesn't look like a way to anywhere.
            None => button.kind(Kind::Ghost).disabled(true),
        }
    };
    let leaves = (count > PER_LEAF).then(|| {
        let place = words::leaf(seen.start + 1, seen.end, count, cx);
        let place = text(place).style(Type::of(13., 400, 22.));
        let leaf = seen.start / PER_LEAF;
        let after = (seen.end < count).then_some(leaf + 1);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .child(turn(
                "before",
                words::PREVIOUS,
                Icon::ArrowLeft,
                leaf.checked_sub(1),
                cx,
            ))
            .child(place.color(p.fg_muted))
            .child(turn("after", words::NEXT, Icon::ChevronRight, after, cx))
    });
    div()
        .flex()
        .items_center()
        .gap(px(22.))
        .min_h(px(28.))
        .mt(px(if is_short(window) { 6. } else { 20. }))
        .child(from)
        .children(leaves)
}

/// 「CurseForge / 한국어 44% / 다른 사람이 올린 무료 번역이 있어요」
fn says(pack: &Pack, language: Option<&Both>, cx: &Context<First>) -> SharedString {
    let from = pack.theirs.as_ref().map(|theirs| theirs.launcher.clone());
    let read = language.zip(pack.spoken);
    let read = read.map(|(to, spoken)| words::read(to, spoken.percent, cx));
    let offer = pack.offer.is_some().then(|| words::OFFERED.say(cx));
    let all: Vec<_> = [from, read, offer].into_iter().flatten().collect();
    all.join(" / ").into()
}

fn play(first: &First, pack: &Pack, is_first: bool, cx: &mut Context<First>) -> Button {
    let key = pack.key().clone();
    let words = common::PLAY.say(cx);
    let named = format!("{}: {words}", pack.name);
    let play = button(format!("play-{key}"), words)
        .named(named)
        .icon(Icon::Play);
    let play = play.on_click(cx.listener(move |first, _, window, cx| first.play(&key, window, cx)));
    let play = if is_first { play.primary() } else { play };
    // Who turns the leaves with the keyboard would start a game with the next press.
    match is_first && !first.has_leafed {
        true => play.first(),
        false => play,
    }
}

fn pick_folder(cx: &mut Context<First>) -> Button {
    let pick = cx.listener(|first: &mut First, _, window, cx| first.pick_folder(window, cx));
    button("pick-folder", words::PICK_FOLDER.say(cx))
        .icon(Icon::Folder)
        .on_click(pick)
}

/// There are no packs here.
fn none(first: &First, window: &mut Window, cx: &mut Context<First>) -> AnyElement {
    let here = first.here(cx);
    let title = question(words::NONE.say(cx), window).into_any_element();
    if here.offered == Offered::Nothing {
        // Then this is all there is to do.
        let pick = pick_folder(cx).wide().primary().first();
        let pick = div()
            .mt(px(if is_short(window) { 14. } else { 24. }))
            .child(pick);
        return first.around([title, pick.into_any_element()], window, cx);
    }
    let popular = match &here.offered {
        Offered::One(popular) => Some(popular),
        Offered::Looking | Offered::Nothing => None,
    };
    let is_translated = popular.is_none_or(|popular| popular.is_translated);
    let heading = match here.language.as_ref().filter(|_| is_translated) {
        Some(language) => words::popular_in(language, cx),
        None => words::POPULAR.say(cx),
    };
    let offered = match popular {
        Some(popular) => {
            let get = button("get", words::GET.say(cx))
                .icon(Icon::Download)
                .primary()
                .first()
                .on_click(cx.listener(|first, _, window, cx| first.get(window, cx)));
            let about = match popular.is_translated {
                true => words::SHARED.say(cx),
                false => popular.author.clone(),
            };
            let row = Row {
                name: &popular.name,
                icon: popular.icon.as_ref(),
                says: about,
            };
            row.draw(get, false, window, cx)
        }
        None => lines(false, window, cx).child(waits("offering")),
    };
    let p = cx.colors();
    let (above, sheet) = (20., if is_short(window) { 14. } else { 24. });
    let heading = text(heading).style(Type::of(15., 400, 22.)).color(p.fg);
    let offered = div()
        .mt(px(sheet))
        .rounded(px(10.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface)
        .child(offered);
    let pick = div().mt(px(15.)).child(pick_folder(cx).wide());
    let parts = [
        title,
        div().mt(px(above)).child(heading).into_any_element(),
        offered.into_any_element(),
        pick.into_any_element(),
    ];
    first.around(parts, window, cx)
}

/// A line of a list, with room for a picture, two lines of words and a button.
fn lines(has_line: bool, window: &Window, cx: &Context<First>) -> Div {
    let height = if is_short(window) { 45. } else { 64. };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(height))
        .px(px(14.))
        .when(has_line, |line| {
            line.border_t_1().border_color(cx.colors().line_soft)
        })
}

/// A pack in a list, and under its name what is known of it.
struct Row<'p> {
    name: &'p SharedString,
    icon: Option<&'p SharedString>,
    says: SharedString,
}

impl Row<'_> {
    fn draw(self, does: Button, has_line: bool, window: &Window, cx: &Context<First>) -> Div {
        let (side, line, height) = match is_short(window) {
            true => (33., 19., 31.),
            false => (38., 22., 34.),
        };
        let p = cx.colors();
        let name = text(self.name.clone()).style(Type::of(15., 610, line));
        let says = text(self.says).style(Type::of(13., 500, 18.));
        let does = does.tall(height).lettering(14.).wide();
        lines(has_line, window, cx)
            .child(emblem(self.name, self.icon, side, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(name.ellipsis().color(p.fg))
                    .child(says.ellipsis().color(p.fg_muted)),
            )
            .child(div().flex_none().min_w(px(98.)).child(does))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_leaf_has_what_is_left() {
        assert_eq!(on_leaf(0, 27), 0..5);
        assert_eq!(on_leaf(5, 27), 25..27);
        assert_eq!(on_leaf(0, 3), 0..3);
        // Two packs have gone while somebody looked at the last ones.
        assert_eq!(on_leaf(5, 25), 20..25);
        assert_eq!(on_leaf(0, 0), 0..0);
    }

    #[test]
    fn those_played_last_come_first() {
        let pack = |id: &'static str, played| Pack {
            id: id.into(),
            played,
            ..Pack::default()
        };
        let library = Library {
            packs: vec![
                pack("never", None),
                pack("old", Some(90)),
                pack("new", Some(3)),
            ],
            ..Library::default()
        };
        let ids: Vec<_> = in_order(&library).iter().map(|pack| &*pack.id).collect();
        assert_eq!(ids, ["new", "old", "never"]);
    }
}
