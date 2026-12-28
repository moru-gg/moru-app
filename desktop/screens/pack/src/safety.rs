//! What is said before something goes that worlds miss: which worlds these are, what they lose, and that they are backed up first.

use gpui::{
    AnyElement, App, Div, Entity, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
    Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Shell, Word, is_korean, words as common};
use moru_ui::{Colors, Icon, Text, Type, asking, button, dialog, icon, text, waits};

use crate::data::{Pack, Source, State, World};

const PROTECTS: Word = Word(
    "월드를 먼저 백업해요. 바뀌지 않은 월드는 다시 복사하지 않아요.",
    "Your worlds will be backed up first. Unchanged worlds won’t be copied again.",
);
const PROTECTS_IN_SHORT: Word = Word(
    "월드를 먼저 백업해요",
    "Your worlds will be backed up first",
);
const PROTECTED: Word = Word(
    "지금 월드는 이미 백업해 뒀어요",
    "Your current worlds are already backed up",
);

pub(crate) struct Question {
    pub title: SharedString,
    /// What speaks against it besides the worlds.
    pub why: Option<SharedString>,
    /// Whether they lose something, if there are any.
    pub harms_worlds: bool,
    /// What they lose.
    pub harm: SharedString,
    pub go: Word,
    /// The same with a backup before it.
    pub protect: Word,
    /// On the button for it, with a backup before it and without.
    pub signs: [Option<Icon>; 2],
}

/// 「첫 정착지, 보스 실험장 외 1개」
pub(crate) fn names<'n>(
    worlds: impl ExactSizeIterator<Item = &'n SharedString>,
    cx: &App,
) -> SharedString {
    const SHOWN: usize = 2;
    let count = worlds.len();
    let names: Vec<&str> = worlds.take(SHOWN).map(|name| &**name).collect();
    let names = names.join(", ");
    match (count.saturating_sub(SHOWN), is_korean(cx)) {
        (0, _) => names,
        (more, true) => format!("{names} 외 {more}개"),
        (more, false) => format!("{names} and {more} more"),
    }
    .into()
}

/// Whether something of these worlds would be nowhere else.
pub(crate) fn has_news(worlds: &[World]) -> bool {
    worlds.iter().any(|world| !world.is_kept)
}

/// The same of a pack's worlds, of which nobody may know yet which there are.
fn may_have_news(pack: &Pack) -> bool {
    pack.reading.worlds == State::Looking || has_news(&pack.worlds)
}

/// What happens to the worlds before a mod goes for a while.
pub(crate) fn in_short(pack: &Pack, cx: &App) -> SharedString {
    let word = if may_have_news(pack) {
        PROTECTS_IN_SHORT
    } else {
        PROTECTED
    };
    word.say(cx)
}

/// What there is to know, in a paragraph.
pub(crate) fn said(words: SharedString) -> Text {
    text(words).style(Type::BODY).wrap()
}

/// What happens to the worlds before anything else. `is_news`: something of them is in no backup.
pub(crate) fn note(is_news: bool, cx: &App) -> Div {
    let p = cx.colors();
    let word = if is_news { PROTECTS } else { PROTECTED };
    let words = text(word.say(cx)).style(Type::of(14., 400, 22.)).wrap();
    div()
        .flex()
        .items_start()
        .gap(px(9.))
        .child(
            div()
                .flex_none()
                .mt(px(2.))
                .child(icon(Icon::Info, 17., p.fg_muted)),
        )
        .child(div().min_w_0().child(words.color(p.fg_muted)))
}

fn affected(worlds: &[World], cx: &App) -> Div {
    let p = cx.colors();
    let names: AnyElement = match worlds.is_empty() {
        // Somebody is still looking which there are.
        true => waits("which-worlds").into_any_element(),
        false => {
            let names = names(worlds.iter().map(|world| &world.name), cx);
            let names = text(names).style(Type::of(15., 600, 22.)).wrap();
            names.color(p.fg).into_any_element()
        }
    };
    div()
        .flex()
        .items_start()
        .gap(px(9.))
        .mb(px(10.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(8.))
        .bg(p.surface_2)
        .child(
            div()
                .flex_none()
                .mt(px(2.))
                .child(icon(Icon::Map, 17., p.fg_2)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .min_h(px(22.))
                .child(names),
        )
}

/// Asks in a window of its own. `go` is what happens on yes. The worlds are those there are while it is asked.
pub(crate) fn ask(
    desk: &Entity<Desk<dyn Source>>,
    shell: &WeakEntity<Shell>,
    id: &SharedString,
    question: Question,
    go: impl Fn(&mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (desk, of, id) = (desk.clone(), shell.clone(), id.clone());
    let asks = asking(cx, move |_, cx| {
        let shut = {
            let shell = of.clone();
            move |window: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |shell, cx| shell.ask(None, window, cx))
                    .ok();
            }
        };
        let (leave, keep, gone) = (shut.clone(), shut.clone(), shut);
        let go = go.clone();
        let pack = desk.read(cx).pack(&id);
        let may_be = pack.reading.worlds == State::Looking || !pack.worlds.is_empty();
        let harms = question.harms_worlds && may_be;
        let is_news = may_have_news(&pack);
        let why = question.why.clone();
        let worlds = harms.then(|| {
            div()
                .when(why.is_some(), |worlds| worlds.mt(px(16.)))
                .child(affected(&pack.worlds, cx))
                .child(said(question.harm.clone()))
                .child(note(is_news, cx).mt(px(16.)))
        });
        let [with_backup, alone] = question.signs;
        let (word, sign) = match harms && is_news {
            true => (question.protect, with_backup),
            false => (question.go, alone),
        };
        let mut yes = button("go", word.say(cx)).primary();
        if let Some(sign) = sign {
            yes = yes.icon(sign);
        }
        dialog("protect-worlds", question.title.clone())
            .laid_out()
            .children(why.map(said))
            .children(worlds)
            .answer(
                button("keep", common::CLOSE.say(cx))
                    .first()
                    .on_click(move |_, window, cx| keep(window, cx)),
            )
            .answer(yes.on_click(move |_, window, cx| {
                gone(window, cx);
                go(window, cx)
            }))
            .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                leave(window, cx)
            })
    });
    shell
        .update(cx, |shell, cx| shell.ask(Some(asks.into()), window, cx))
        .ok();
}
