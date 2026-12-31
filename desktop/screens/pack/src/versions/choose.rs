//! 「버전 고르기」: all versions a pack has, and what the maker of the one that is picked writes about it.

use gpui::{
    AnyElement, App, Bounds, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, accesskit::Role, canvas,
    div, point, prelude::FluentBuilder, px, size,
};
use moru_frame::words as common;
use moru_ui::{
    Colors, Icon, Mood, Type, boxed, button, is_short, notice, page_button, page_main, rows,
    scroll, stuck, text, waits,
};

use super::{
    GROUP, VersionsScreen,
    change::take_back,
    data::{Channel, Dropped, State, Version, Versions},
    parts::{Cx, beside, head, strip},
    words,
};
use crate::{
    data::{Act, Languages, Pack},
    parts::{by_file, nothing},
    words::translated,
};

pub fn choose(
    screen: &mut VersionsScreen,
    pack: &Pack,
    versions: &Versions,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let (offered, at) = screen.offered(versions, pack);
    let all: Vec<Version> = offered.into_iter().cloned().collect();
    let head = head(
        words::CHOOSE.say(cx),
        cx.listener(|screen, _, window, cx| screen.leave(window, cx)),
        betas(screen, versions, window, cx),
        cx,
    );
    let about = words::present(pack, cx);
    let way_back = versions.way_back.as_ref();
    let way_back = way_back.map(|way| take_back(&way.to, window, cx).into_any_element());
    let strip = strip(pack, about, way_back, window, cx);
    let file = about_file(versions.file.as_ref(), cx);
    let by_file = by_file(
        GROUP,
        words::FROM_FILE.say(cx),
        page_button(pick_file("pick-version-file", cx), window).icon(Icon::Folder),
        cx,
    );
    let body = match (all.get(at).cloned(), versions.state) {
        (None, State::Looking) => super::review::looking(words::FETCHING, cx),
        (None, State::Failed) => {
            super::review::no_answer(versions.unanswered, Act::FindVersions, cx)
        }
        (None, State::Here) => div()
            .child(nothing(Icon::Package, words::NO_VERSIONS.say(cx), cx))
            .child(by_file.mt(px(12.)))
            .into_any_element(),
        (Some(picked), _) => {
            let newest = versions.newer_than(&pack.version);
            let list = List {
                all,
                at,
                present: pack.version.clone(),
                newest: newest.map(|newest| newest.name.clone()),
                minecraft: pack.minecraft.clone(),
                languages: pack.languages.clone(),
                percent: pack.percent(),
                is_ringed: screen.rings(window),
                is_short: is_short(window),
            };
            screen.look_into(&picked.name, cx);
            let details = details(screen, &picked, pack, file.is_some(), window, cx);
            let list = div()
                .child(table(screen, list, cx))
                .child(by_file.mt(px(12.)));
            beside(list, details).into_any_element()
        }
    };
    let above = [Some(head), Some(strip), file];
    let above = above
        .into_iter()
        .flatten()
        .map(IntoElement::into_any_element);
    above.chain([body]).collect()
}

/// Whether betas are among them. Nothing where the pack has none.
fn betas(
    screen: &VersionsScreen,
    versions: &Versions,
    window: &Window,
    cx: &mut Cx,
) -> Option<AnyElement> {
    let mut all = versions.list.iter();
    let has_some = all.any(|version| version.channel == Channel::Beta);
    let are_shown = screen.betas;
    has_some.then(|| {
        page_button(button("betas", words::BETAS.say(cx)), window)
            .icon(if are_shown { Icon::Check } else { Icon::Plus })
            .on(are_shown)
            .on_click(cx.listener(move |screen, _, _, cx| screen.show_betas(!are_shown, cx)))
            .into_any_element()
    })
}

/// What a file is that was dropped, as long as it isn't known to be a pack.
fn about_file(file: Option<&Dropped>, cx: &mut Cx) -> Option<Div> {
    let about: AnyElement = match file? {
        Dropped::Looking { file } => {
            let name = text(file.clone()).style(Type::KEY).ellipsis();
            let body = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(waits("looking-at-file"))
                .child(text(words::LOOKING_AT_FILE.say(cx)).style(Type::BODY))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name.color(cx.colors().fg_muted)),
                );
            notice(Mood::Plain).child(body).into_any_element()
        }
        Dropped::Unknown { file } => stuck("not-a-pack", Icon::Alert, words::NOT_A_PACK.say(cx))
            .says(file.clone())
            .in_line()
            .action(pick_file("another-file", cx))
            .into_any_element(),
        Dropped::NoAnswer { file, why, from } => {
            let (words, does) = match why.may_answer() {
                true => {
                    let again = Act::LookAtFile(from.clone());
                    let again = button("file-again", common::RETRY.say(cx))
                        .icon(Icon::Refresh)
                        .on_click(cx.listener(move |screen, _, _, cx| {
                            screen.act(again.clone(), cx);
                        }));
                    (why.say(cx), again)
                }
                false => (words::NO_ZIP.say(cx), pick_file("another-file", cx)),
            };
            stuck("no-answer", Icon::Alert, words)
                .says(file.clone())
                .in_line()
                .action(does)
                .into_any_element()
        }
        Dropped::Version { .. } | Dropped::Other(_) => return None,
    };
    Some(div().child(about))
}

fn pick_file(id: &'static str, cx: &mut Cx) -> moru_ui::Button {
    button(id, words::PICK_FILE.say(cx))
        .on_click(cx.listener(|screen, _, _, cx| screen.pick_file(cx)))
}

/// What is to be seen of all versions, one of which is picked.
struct List {
    all: Vec<Version>,
    at: usize,
    /// The one the pack is at now, and the one it could go to.
    present: SharedString,
    newest: Option<SharedString>,
    minecraft: SharedString,
    languages: Languages,
    /// How much of the pack as it is now can be read.
    percent: Option<u8>,
    is_ringed: bool,
    is_short: bool,
}

/// How high a row is: its two lines and what is around them.
fn row_height(is_short: bool) -> f32 {
    let ends = if is_short { 8. } else { 12. };
    ends * 2. + 22. + 4. + 18.
}

/// `.version-list`. For the keyboard they are one stop, as there may be hundreds.
fn table(screen: &VersionsScreen, list: List, cx: &mut Cx) -> impl IntoElement + use<> {
    let (at, count, high) = (list.at, list.all.len(), row_height(list.is_short));
    let names: Vec<_> = list
        .all
        .iter()
        .map(|version| version.name.clone())
        .collect();
    let view = cx.entity();
    let rows = rows(
        "versions-list",
        count,
        u64::from(screen.betas),
        move |_| px(high),
        move |ix, _, cx| {
            let (view, name) = (view.clone(), list.all[ix].name.clone());
            row(&list, ix, cx)
                .on_click(move |_, window, cx| {
                    view.update(cx, |screen, cx| {
                        window.focus(&screen.list, cx);
                        screen.pick(name.clone(), cx)
                    })
                })
                .into_any_element()
        },
    );
    let reveal = screen.reveal.clone();
    let mark = canvas(
        move |bounds, window, _| {
            if reveal.take() {
                window.request_autoscroll(Bounds {
                    origin: point(bounds.left(), bounds.top() + px(at as f32 * high)),
                    size: size(bounds.size.width, px(high)),
                });
            }
        },
        |_, _, _, _| {},
    );
    let keys = cx.listener(move |screen, event: &KeyDownEvent, _, cx| {
        let to = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return,
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(count - 1),
            "home" => 0,
            "end" => count - 1,
            "enter" | "space" => {
                if names[at] != screen.desk.read(cx).pack(&screen.id).version {
                    screen.review(names[at].clone(), cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        screen.pick(names[to].clone(), cx);
        screen.reveal.set(true);
        cx.stop_propagation();
    });
    let p = cx.colors();
    div()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .id("versions")
                .relative()
                .role(Role::ListBox)
                .aria_label(words::CHOOSE.say(cx))
                .track_focus(&screen.list.clone().tab_stop(true))
                .on_key_down(keys)
                .child(rows)
                .child(mark.absolute().inset_0()),
        )
}

/// `.version-row`
fn row(list: &List, ix: usize, cx: &App) -> Stateful<Div> {
    let version = &list.all[ix];
    let is_present = version.name == list.present;
    let mark = match version.channel {
        _ if is_present => Some(words::NOW),
        _ if list.newest.as_ref() == Some(&version.name) => Some(words::NEW),
        Channel::Beta => Some(words::channel(Channel::Beta)),
        Channel::Release => None,
    };
    let name = match mark {
        Some(mark) => format!("{} {}", version.name, mark.say(cx)).into(),
        None => version.name.clone(),
    };
    let p = cx.colors();
    let large = |words: SharedString| {
        let words = text(words).style(Type::of(15., 620, 22.)).tabular();
        words.ellipsis().color(p.fg)
    };
    let small = |words: SharedString| {
        let words = text(words).style(Type::of(13., 500, 18.)).tabular();
        let words = words.ellipsis().color(p.fg_muted);
        div().mt(px(4.)).child(words)
    };
    let percent = match is_present {
        true => list.percent.or(version.translated),
        false => version.translated,
    };
    let percent = percent.map(|percent| large(translated(percent, &list.languages, cx)));
    let difference = version.difference.filter(|_| !is_present);
    let difference = match difference {
        Some(difference) => Some(small(words::difference(difference, cx))),
        // Its line, until somebody knows, where there is one above it.
        None => (percent.is_some() && !is_present).then(|| small(" ".into())),
    };
    let is_picked = ix == list.at;
    let (is_first, is_last) = (ix == 0, ix + 1 == list.all.len());
    let over = p.surface_2;
    div()
        .id(version.name.clone())
        .role(Role::ListBoxOption)
        .aria_label(version.name.clone())
        .aria_selected(is_picked)
        .cursor_pointer()
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(row_height(list.is_short)))
        .px(px(if list.is_short { 12. } else { 16. }))
        // The list's own round corners don't cut off what is in it.
        .when(is_first, |row| row.rounded_t(px(7.)))
        .when(is_last, |row| row.rounded_b(px(7.)))
        .map(|row| match is_picked {
            true => row.bg(p.surface_3),
            false => row.hover(move |row| row.bg(over)),
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(large(name))
                .child(small(words::facts(version, &list.minecraft, cx))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_end()
                .children(percent)
                .children(difference),
        )
        .when(is_picked, |row| {
            row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.))
                    .when(is_first, |bar| bar.top(px(3.)).rounded_tl(px(3.)))
                    .when(is_last, |bar| bar.bottom(px(3.)).rounded_bl(px(3.)))
                    .bg(p.cream),
            )
        })
        .when(is_picked && list.is_ringed, |row| {
            row.child(
                div()
                    .absolute()
                    .inset(px(3.))
                    .border_2()
                    .border_color(p.cream)
                    .rounded(px(5.)),
            )
        })
}

/// How high the place is for what the maker writes: as high as leaves the button in sight, below a notice as well, and never
/// so high that it stands far from the version that was picked.
fn room_for_notes(is_noticed: bool, window: &Window) -> f32 {
    let (others, least) = match (is_short(window), is_noticed) {
        (true, true) => (476., 44.),
        (true, false) => (454., 66.),
        (false, _) => (600., 100.),
    };
    (f32::from(window.viewport_size().height) - others).clamp(least, 240.)
}

/// What its maker writes about the picked version, what it changes, and the button to go there. That stands where it is
/// whether there is much to read or nothing, and before anybody knows.
fn details(
    screen: &VersionsScreen,
    version: &Version,
    pack: &Pack,
    is_noticed: bool,
    window: &Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let is_present = version.name == pack.version;
    let does = match is_present {
        true => button("back", common::BACK.say(cx))
            .on_click(cx.listener(|screen, _, window, cx| screen.leave(window, cx))),
        false => {
            let name = version.name.clone();
            // What another launcher keeps isn't changed: that version gets a pack of its own.
            let (goes, icon) = match pack.launcher.is_some() {
                true => (words::copy_do(&version.name, cx), Icon::Copy),
                false => (words::go_to(&version.name, cx), Icon::Refresh),
            };
            button("go", goes)
                .primary()
                .icon(icon)
                .on_click(cx.listener(move |screen, _, _, cx| screen.review(name.clone(), cx)))
        }
    };
    let p = cx.colors();
    let said = |words: SharedString| text(words).style(Type::BODY).tabular().wrap().color(p.fg_2);
    let is_short = is_short(window);
    // In a low window its row has to say that alone.
    let difference = (!is_present && !is_short).then(|| match version.difference {
        Some(difference) => words::difference(difference, cx),
        // An empty line, until somebody knows.
        None => " ".into(),
    });
    let notes = match (version.notes.is_empty(), version.read) {
        (false, _) => Some(notes(screen, version, cx).into_any_element()),
        (true, State::Looking) => Some(waits("notes-come").into_any_element()),
        (true, State::Here | State::Failed) => None,
    };
    let (now, to) = (pack.percent(), &pack.languages);
    let coverage = match is_present {
        true => now.map(|percent| translated(percent, to, cx)),
        false => Some(words::coverage(now, version.translated, to, cx)),
    };
    let coverage = coverage.filter(|_| !(is_short && is_noticed));
    let coverage = coverage.map(|words| said(words).weight(620).color(p.cream));
    let below = |above: f32| div().mt(px(above));
    let place = below(15.)
        .flex()
        .flex_col()
        .h(px(room_for_notes(is_noticed, window)));
    boxed()
        .title(words::changes(&version.name, cx))
        .child(below(12.).child(said(words::loader_and_size(version))))
        .children(difference.map(|words| below(15.).child(said(words))))
        .child(place.children(notes))
        .children(coverage.map(|coverage| below(15.).child(coverage)))
        .child(below(if is_short { 15. } else { 29. }).child(page_main(does, window)))
}

fn notes(screen: &VersionsScreen, version: &Version, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let said = |line: &SharedString| {
        let line = text(line.clone()).style(Type::BODY).wrap();
        div().flex_1().min_w_0().child(line.color(p.fg_2))
    };
    let notes = version.notes.iter().map(|note| {
        let title = text(note.title.clone()).style(Type::of(15., 600, 22.));
        // One line is a sentence, several are a list.
        let is_list = note.lines.len() > 1;
        let lines = note.lines.iter().map(|line| {
            let dot = div().flex_none().mt(px(9.)).size(px(4.)).rounded_full();
            div()
                .flex()
                .gap(px(9.))
                .when(is_list, |row| row.child(dot.bg(p.fg_2)))
                .child(said(line))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(!note.title.is_empty(), |note| {
                note.child(title.wrap().color(p.fg))
            })
            .children(lines)
    });
    let notes = div().flex().flex_col().gap(px(14.)).children(notes);
    scroll("notes", &screen.notes).snug().child(notes)
}
