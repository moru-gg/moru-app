//! What lies beside the page while something is chosen: which of the shared translations goes in, into which language the pack is
//! translated, and which backup a world goes back to.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};
use moru_frame::words as common;
use moru_ui::{
    Colors, Icon, Touch, Type, button, checkbox, choice, choices, drawer, icon, plate, pressable,
    text,
};

use crate::{
    PackScreen, backups,
    data::{Act, Gift, Language, Pack, Translation},
    summary::Sizes,
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawer {
    #[default]
    Shared,
    Languages,
    Backups,
}

/// As wide as the design has them; a window that has less room gives what it has.
fn width(drawer: Drawer, window: &Window) -> f32 {
    let is_narrow = f32::from(window.viewport_size().width) <= 1000.;
    match drawer {
        Drawer::Backups if is_narrow => 455.,
        _ => 500.,
    }
}

pub fn drawer_of(screen: &PackScreen, pack: &Pack, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let is_open = screen.drawer_is_open;
    let close = common::CLOSE.say(cx);
    let (title, note, inside, foot) = match screen.drawer {
        Drawer::Shared => (
            words::PICK,
            pack.name.clone(),
            shared(screen, pack, window, cx),
            Some(put(screen, pack, cx)),
        ),
        Drawer::Languages => (
            words::ANOTHER_LANGUAGE,
            words::from_into(&pack.languages, cx),
            languages(pack, window, cx),
            None,
        ),
        Drawer::Backups => backups::beside(pack, window, cx),
    };
    let drawer = drawer("pack-drawer", width(screen.drawer, window), is_open)
        .titled(title.say(cx), close)
        .note(note)
        .on_close(cx.listener(|screen, _, _, cx| screen.close_drawer(cx)))
        .child(inside);
    match foot {
        Some(foot) => drawer.foot(foot).into_any_element(),
        None => drawer.into_any_element(),
    }
}

/// The one that is chosen here, or would go in by itself: the best, which comes first.
fn picked<'a>(screen: &PackScreen, pack: &'a Pack) -> Option<&'a Translation> {
    let wanted = screen.picked.as_ref().or(pack.chosen.as_ref());
    let wanted = wanted.and_then(|id| pack.translations.iter().find(|one| one.id == *id));
    wanted.or(pack.translations.first())
}

fn shared(screen: &PackScreen, pack: &Pack, window: &Window, cx: &mut Cx) -> AnyElement {
    let picked = picked(screen, pack).map(|one| one.id.clone());
    let one = |translation: &Translation, cx: &mut Cx| {
        let id = translation.id.clone();
        let is_on = picked.as_ref() == Some(&id);
        let version = words::for_version(&translation.version, cx);
        // Two that nobody has put a name to are told apart by how much is in them.
        let (title, note) = match (&translation.by, translation.lines) {
            (Some(by), _) => (by.clone(), version),
            (None, Some(lines)) => (version, words::lines_in_file(lines, cx)),
            (None, None) => (version, SharedString::default()),
        };
        let row =
            choice(id.clone(), title, is_on).on_click(cx.listener(move |screen, _, _, cx| {
                screen.picked = Some(id.clone());
                cx.notify();
            }));
        if note.is_empty() { row } else { row.note(note) }
    };
    let all: Vec<_> = pack.translations.iter().map(|each| one(each, cx)).collect();
    let both = pack.side_by_side.map(|on| {
        let on = screen.side_by_side.unwrap_or(on);
        let name = words::SIDE_BY_SIDE.say(cx);
        let turn = cx.listener(move |screen: &mut PackScreen, _, _, cx| {
            screen.side_by_side = Some(!on);
            cx.notify();
        });
        let p = cx.colors();
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .mt(px(14.))
                    .h(px(38.))
                    .child(
                        checkbox("side-by-side", name.clone(), on)
                            .large()
                            .on_click(turn),
                    )
                    .child(text(name).style(Type::of(15., 500, 22.)).color(p.fg)),
            )
            .child(
                text(words::SIDE_BY_SIDE_MEANS.say(cx))
                    .style(Type::BODY)
                    .wrap()
                    .color(p.fg_2),
            )
    });
    div()
        .child(choices(all, window))
        .children(both)
        .into_any_element()
}

/// What is chosen goes in, and the drawer away.
fn put(screen: &PackScreen, pack: &Pack, cx: &mut Cx) -> AnyElement {
    let picked = picked(screen, pack).map(|one| one.id.clone());
    let is_in = matches!(pack.gift, Some(Gift::In { .. })) && picked == pack.chosen;
    button("put-picked-in", words::ADD.say(cx))
        .primary()
        .icon(Icon::Download)
        .disabled(picked.is_none() || is_in)
        .on_click(cx.listener(move |screen, _, _, cx| {
            if let Some(both) = screen.side_by_side.take() {
                screen.act(Act::SideBySide(both), cx);
            }
            if let Some(id) = picked.clone() {
                screen.act(Act::Choose(id), cx);
            }
            screen.close_drawer(cx);
        }))
        .into_any_element()
}

fn languages(pack: &Pack, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let sizes = Sizes::of(window);
    let count = pack.languages.others.len();
    let rows: Vec<_> = pack
        .languages
        .others
        .iter()
        .enumerate()
        .map(|(ix, language)| row(language, ix, count, sizes, window, cx))
        .collect();
    let p = cx.colors();
    let words = text(words::PICK_LANGUAGE.say(cx)).style(Type::BODY).wrap();
    div()
        .pt(px(4.))
        .child(words.color(p.fg_2))
        .child(plate(cx).mt(px(16.)).flex().flex_col().children(rows))
        .into_any_element()
}

/// One press leads to what translating into it would take.
fn row(
    language: &Language,
    ix: usize,
    count: usize,
    sizes: Sizes,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let (id, name) = (language.id.clone(), language.name.say(cx));
    let touch = Touch::on(id.clone(), window, cx);
    let go = cx.listener({
        let id = id.clone();
        move |screen: &mut PackScreen, _, window: &mut Window, cx| {
            screen.translate_into(id.clone(), window, cx)
        }
    });
    let p = cx.colors();
    pressable(id, name.clone(), &touch, cx)
        .on_click(go)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .h(px(sizes.pick(40., 46.)))
        .px(px(16.))
        .when(ix > 0, |row| row.border_t_1().border_color(p.line_soft))
        .when(ix == 0, |row| row.rounded_t(px(9.)))
        .when(ix + 1 == count, |row| row.rounded_b(px(9.)))
        .bg(touch.shade(p.surface.opacity(0.), p.surface_2))
        .child(text(name).style(Type::of(15., 500, 22.)).color(p.fg))
        .child(icon(Icon::ChevronRight, 16., p.fg_muted))
        .children(touch.ring(8., cx))
        .into_any_element()
}

/// How a shared translation's file and what it changes differ, over everything else.
pub fn file_facts(lines: u32, cx: &App) -> [SharedString; 2] {
    [words::lines_in_file(lines, cx), words::FILE_MEANS.say(cx)]
}
