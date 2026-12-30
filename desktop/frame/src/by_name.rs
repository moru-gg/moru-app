//! Asking for a pack that is on no site, or that doesn't say so: moru.gg hears its name only once somebody wants that.

use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use moru_ui::{Colors, Icon, Touch, Type, icon, pressable, text};

use crate::Word;

const FIND: Word = Word(
    "이 이름으로 moru.gg에서 무료 번역 찾기",
    "Find a free translation on moru.gg using this name",
);
const FINDS: Word = Word("moru.gg에서 찾는 중", "Searching moru.gg");
const NOTHING: Word = Word(
    "moru.gg에 아직 번역이 없어요",
    "No translation on moru.gg yet",
);
const UNANSWERED: Word = Word("moru.gg가 답하지 않아요", "moru.gg isn’t responding");
const FIND_AGAIN: Word = Word("다시 찾기", "Try again");

/// What has come of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByName {
    Unasked,
    Asking,
    /// It has none.
    Nothing,
    Unanswered,
}

/// The line for that, `.name-lookup`, below what is said of the pack. As high whatever has come of it, so that nothing
/// below it moves.
pub fn by_name(
    asked: ByName,
    ask: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let line = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .mt(px(5.))
        .h(px(24.));
    let says = |word: Word, cx: &App| {
        text(word.say(cx))
            .style(Type::of(14., 400, 22.))
            .color(cx.colors().fg_2)
    };
    let line = match asked {
        ByName::Unasked => line.child(to_press(Some(Icon::Search), FIND.say(cx), ask, window, cx)),
        ByName::Asking => line.child(says(FINDS, cx)),
        ByName::Nothing => line.child(says(NOTHING, cx)),
        ByName::Unanswered => line.child(says(UNANSWERED, cx)).child(to_press(
            None,
            FIND_AGAIN.say(cx),
            ask,
            window,
            cx,
        )),
    };
    line.into_any_element()
}

/// Words that can be pressed. Where no sign stands in front of them a line below them says so.
fn to_press(
    sign: Option<Icon>,
    words: SharedString,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    const FIND_BY_NAME: &str = "find-by-name";
    let touch = Touch::on(FIND_BY_NAME, window, cx);
    let p = cx.colors();
    let color = if sign.is_some() { p.fg_2 } else { p.fg };
    let name = text(words.clone())
        .style(Type::of(14., 570, 22.))
        .ellipsis();
    let name = match sign.is_none() || touch.over > 0. {
        true => name.underlined(),
        false => name,
    };
    pressable(FIND_BY_NAME, words, &touch, cx)
        .on_click(press)
        .relative()
        .flex()
        .items_center()
        .gap(px(7.))
        .min_w_0()
        .h(px(24.))
        .children(sign.map(|sign| icon(sign, 15., color)))
        .child(name.color(color))
        .children(touch.ring(4., cx))
        .into_any_element()
}
