//! What more than one part of the settings is made of.

use gpui::{App, ElementId, IntoElement, SharedString, Styled, px};
use moru_ui::{Button, Colors, Family, Type, button, fitted, text, toggle};

use crate::{Cx, data::Act, with, words};

/// A button beside or under something that can be set.
pub fn small(id: impl Into<ElementId>, words: SharedString) -> Button {
    button(id, words).in_row().raised()
}

/// On or off, and what a press on it does.
pub fn on_off(
    id: &'static str,
    words: SharedString,
    on: bool,
    turn: Act,
    cx: &Cx,
) -> impl IntoElement + use<> {
    let word = if on { words::ON } else { words::OFF };
    let turn = with(move |()| turn.clone(), cx);
    toggle(id, words, on)
        .says(word.say(cx))
        .on_click(move |_, window, cx| turn((), window, cx))
}

const PATH: Type = Type {
    family: Family::Mono,
    ..Type::of(13., 400, 20.)
};
/// How wide one of its letters is.
const LETTER: f32 = 7.8;

/// Where something is, without its middle where there is no room for all of it.
pub fn path(path: &str, is_muted: bool) -> impl IntoElement + use<> {
    let path = path.to_owned();
    fitted(move |room, _, cx: &mut App| {
        let p = cx.colors();
        let color = if is_muted { p.fg_muted } else { p.fg_2 };
        let most = (f32::from(room.width) / LETTER) as usize;
        text(shortened(&path, most))
            .style(PATH)
            .ellipsis()
            .color(color)
            .into_any_element()
    })
    .w_full()
    .h(px(20.))
}

/// 「C:\Program Files\…\jdk-21.0.4」: as many of its first folders as there is room for, and its last one.
fn shortened(path: &str, most: usize) -> String {
    let long = |part: &str| part.chars().count();
    let sign = if path.contains('\\') { '\\' } else { '/' };
    let Some((before, last)) = path.rsplit_once(sign).filter(|_| long(path) > most) else {
        return path.to_owned();
    };
    let ends = before.match_indices(sign).map(|(at, _)| at);
    let first = ends
        .take_while(|at| long(&before[..*at]) + long(last) + 3 <= most)
        .last();
    format!("{}{sign}…{sign}{last}", &before[..first.unwrap_or(0)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_path_loses_its_middle() {
        assert_eq!(shortened("/opt/jdk-21", 20), "/opt/jdk-21");
        let gamma = r"C:\Users\Moru\AppData\Local\Packages\Mojang\runtime\java-runtime-gamma";
        assert_eq!(shortened(gamma, 80), gamma);
        assert_eq!(shortened(gamma, 40), r"C:\Users\Moru\…\java-runtime-gamma");
        let zulu = "/home/moru/.local/share/ModrinthApp/meta/java_versions/zulu21.38.21";
        assert_eq!(shortened(zulu, 30), "/home/moru/…/zulu21.38.21");
        // However little room there is, its last folder says which one it is.
        assert_eq!(shortened(zulu, 3), "/…/zulu21.38.21");
    }
}
