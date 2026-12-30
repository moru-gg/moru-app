//! What settings have in common wherever they are: whose one is, and that it is kept as soon as it is changed.

use gpui::{
    App, ClickEvent, Div, ElementId, ParentElement, StatefulInteractiveElement as _, Styled,
    WeakEntity, Window, div, px,
};
use moru_ui::{Colors, Icon, Touch, Type, icon, mix, pressable, text};

use crate::{Shell, words};

/// Later, as somebody may be in the middle of telling the shell something.
pub fn say_it_is_kept(shell: &WeakEntity<Shell>, cx: &mut App) {
    let shell = shell.clone();
    cx.defer(move |cx| {
        let words = words::KEPT.say(cx);
        shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    });
}

/// Stands behind a setting's name in one pack. Its own can be given up again.
pub fn scope(
    id: impl Into<ElementId>,
    is_own: bool,
    give_up: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let style = Type::of(13., 500, 18.);
    let says = if is_own {
        words::OWN_HERE
    } else {
        words::AS_USUAL
    };
    let color = cx.colors().fg_2;
    let whose = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .child(text(says.say(cx)).style(style).color(color));
    if !is_own {
        return whose;
    }
    let id = id.into();
    let touch = Touch::on(id.clone(), window, cx);
    let p = cx.colors();
    let words = words::BACK_TO_USUAL.say(cx);
    let back = pressable(id, words.clone(), &touch, cx)
        .on_click(give_up)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .px(px(7.))
        .py(px(2.))
        .rounded(px(6.))
        .bg(p.cream_soft)
        .border_1()
        .border_color(mix(p.cream, touch.over, p.line_strong))
        .child(icon(Icon::Undo, 13., p.cream_strong))
        .child(text(words).style(style).color(p.cream_strong))
        .children(touch.ring(6., cx));
    whose.child(back)
}
