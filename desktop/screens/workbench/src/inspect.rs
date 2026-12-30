//! The work from close by, beside the page: how many requests go out at once, and how far each file is.

use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div,
    px,
};
use moru_frame::{
    Language, Word,
    words::{self as common, language},
};
use moru_ui::{Colors, Icon, Type, button, drawer, icon_button, progress, text};

use crate::{
    Beside, Workbench,
    data::{Act, FileAtWork, Status, Work},
    figures::count,
    names, parts, words,
    work::drawer_width,
};

/// No provider takes more at once than this.
const MOST: usize = 32;

pub(crate) fn beside(
    screen: &Workbench,
    work: &Work,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let is_open = screen.beside == Some(Beside::Inspect);
    let save = button("save-log", words::SAVE_LOG.say(cx))
        .icon(Icon::Download)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::SaveLog, cx)));
    let files: Vec<_> = work.files.iter().map(|file| row(file, cx)).collect();
    let nothing = files.is_empty().then(|| {
        let words = said(words::NO_FILE_YET.say(cx), cx);
        div().mt(px(7.)).child(words)
    });
    let what_keeps_it = work.need.as_ref().map(|need| &need.detail);
    let what_keeps_it = what_keeps_it.or(work.waiting.as_ref().map(|waiting| &waiting.detail));
    let raw = what_keeps_it.and_then(|detail| parts::raw("detail", detail, screen, cx));
    drawer("inspect", drawer_width(window), is_open)
        .titled(words::FILES_AT_WORK.say(cx), common::CLOSE.say(cx))
        .note(work.pack.name.clone())
        .on_close(cx.listener(|screen, _, _, cx| screen.look_beside(None, cx)))
        .children(requests(work, cx))
        .children(files)
        .children(nothing)
        .children(raw.map(|raw| div().mt(px(15.)).child(raw)))
        .foot(save)
        .into_any_element()
}

fn said(words: SharedString, cx: &App) -> impl IntoElement + use<> {
    let words = text(words).style(Type::BODY).wrap();
    words.color(cx.colors().fg_2)
}

/// Only a run that goes on can be told.
fn requests(work: &Work, cx: &mut Context<Workbench>) -> Option<Div> {
    if work.status != Status::Running {
        return None;
    }
    let number = work.at_once.clamp(1, MOST);
    let turn = |id: &'static str, sign: Icon, word: Word, to: usize| {
        icon_button(id, sign, word.say(cx))
            .disabled(to == number)
            .on_click(cx.listener(move |screen, _, _, cx| screen.act(Act::SetAtOnce(to), cx)))
    };
    let fewer = turn(
        "fewer-requests",
        Icon::Minus,
        words::FEWER_AT_ONCE,
        number.saturating_sub(1).max(1),
    );
    let more = turn(
        "more-requests",
        Icon::Plus,
        words::MORE_AT_ONCE,
        (number + 1).min(MOST),
    );
    let slowed = work
        .slowed
        .map(|requests| words::counted(words::SLOWED, "n", requests, cx));
    let fg = cx.colors().fg;
    let name = text(words::AT_ONCE.say(cx)).style(Type::of(15., 610, 22.));
    let number = text(number.to_string()).style(Type::of(15., 700, 22.));
    // As wide for one figure as for two, so that nothing moves away under the pointer.
    let number = div()
        .flex()
        .justify_center()
        .w(px(28.))
        .child(number.tabular().color(fg));
    let turns = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(3.))
        .mt(px(-3.))
        .mr(px(-5.))
        .child(fewer)
        .child(number)
        .child(more);
    Some(
        div()
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(16.))
                    .child(div().min_w_0().child(name.wrap().color(fg)))
                    .child(turns),
            )
            .child(
                div()
                    .mt(px(7.))
                    .child(said(words::AT_ONCE_SAYS.say(cx), cx)),
            )
            .children(slowed.map(|slowed| div().mt(px(4.)).child(said(slowed, cx)))),
    )
}

/// What has the text of a file, and which of its files that is. A place in a map is no file.
fn told(path: &str, language: Language) -> (SharedString, Option<String>) {
    let name = names::name_of(path, language);
    if names::map_list(path, language).is_some() {
        return (name, None);
    }
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = match name.split_once(" · ") {
        Some((name, last)) if file.starts_with(last) => name.to_owned().into(),
        _ => name,
    };
    let file = (*name != *file).then(|| file.to_owned());
    (name, file)
}

fn row(file: &FileAtWork, cx: &App) -> Div {
    let p = cx.colors();
    let (name, own) = told(&file.path, language(cx));
    let far = words::fill(
        words::DONE_OF,
        &[("done", &count(file.done)), ("total", &count(file.total))],
        cx,
    );
    let own = own.map(|own| {
        let own = text(own).style(Type::of(13., 400, 18.)).mono();
        div().mt(px(6.)).child(own.wrap().color(p.fg_muted))
    });
    div()
        .mt(px(15.))
        .py(px(14.))
        .border_t_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(
                    div().min_w_0().child(
                        text(name)
                            .style(Type::of(15., 610, 22.))
                            .ellipsis()
                            .color(p.fg),
                    ),
                )
                .child(
                    div().flex_none().child(
                        text(far)
                            .style(Type::of(14., 400, 22.))
                            .tabular()
                            .color(p.fg_2),
                    ),
                ),
        )
        .children(own)
        .child(
            progress(file.done as f32 / file.total.max(1) as f32, p.sage, cx)
                .h(px(7.))
                .mt(px(10.)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_apart_from_the_others_of_the_same_mod() {
        for (path, name, file) in [
            (
                "config/ftbquests/quests/chapters/pale_king.snbt",
                "FTB Quests",
                Some("pale_king.snbt"),
            ),
            (
                "mods/ars-2.1.jar!/data/ars/patchouli_books/notes/en_us/a.json",
                "ars · Patchouli",
                Some("a.json"),
            ),
            ("options.txt", "options.txt", None),
            ("level.dat!/signs/overworld", "표지판 · 오버월드", None),
        ] {
            let (said, own) = told(path, Language::Korean);
            assert_eq!((&*said, own.as_deref()), (name, file), "{path}");
        }
    }
}
