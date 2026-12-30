//! A file that was dropped and holds another pack: this one stays as it is, and that one can be its own.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use moru_frame::{
    Place,
    parts::{stat, stats},
};
use moru_ui::{Colors, Icon, Mood, Type, box_title, button, fact, line_icon, notice, text};

use super::{
    data::Other,
    parts::{Cx, beside, cancel, does, emblem, head, is_whole},
    review::back,
    words,
};
use crate::data::{Act, Pack};

pub fn other(pack: &Pack, other: &Other, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let head = head(words::DROPPED.say(cx), back(cx), None, cx);
    let go = button("make-new", words::MAKE_NEW.say(cx))
        .primary()
        .icon(Icon::Plus)
        .on_click(cx.listener(|screen, _, window, cx| {
            screen.act(Act::InstallFile, cx);
            screen.go(Place::Home, window, cx);
        }));
    let cancel = cancel(cx);
    let p = cx.colors();
    let says = notice(Mood::Warn)
        .centered()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(line_icon(Icon::Alert, 16., p.warn, Type::BODY))
                .child(
                    div().flex_1().min_w_0().child(
                        text(words::another_pack(pack, cx))
                            .style(Type::of(15., 600, 22.))
                            .wrap(),
                    ),
                ),
        )
        .action(text(other.file.clone()).style(Type::KEY).color(p.fg_muted));
    let translated = match other.translated {
        Some(percent) => format!("{percent}%"),
        None => "—".into(),
    };
    let color = match other.translated {
        Some(percent) if is_whole(percent) => p.ok,
        Some(_) => p.warn,
        None => p.fg,
    };
    let numbers = stats(
        vec![
            stat(words::MODS.say(cx), words::mods(other.mods, cx)).sized(16.),
            stat(words::TRANSLATION.say(cx), translated)
                .sized(16.)
                .colored(color),
            stat(words::SIZE.say(cx), format!("{}MB", other.size_mb)).sized(16.),
        ],
        3,
        cx,
    );
    let game = words::minecraft(&other.minecraft, cx);
    let left = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(16.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .children(other.icon.clone().map(|icon| emblem(icon, 52.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(box_title(other.name.clone()))
                        .child(
                            div().mt(px(3.)).child(
                                text(format!("{} ({}), {game}", other.version, other.loader))
                                    .style(Type::NOTE)
                                    .tabular()
                                    .wrap()
                                    .color(p.fg_muted),
                            ),
                        ),
                ),
        )
        .child(numbers);
    let rows = vec![
        fact(
            words::THIS_PACK.say(cx),
            words::stays_beside(&pack.name, cx),
        ),
        fact(words::JAVA.say(cx), words::java(other.java, cx)),
    ];
    let right = does(words::AS_NEW.say(cx), rows, go, cancel, window);
    vec![
        head.into_any_element(),
        says.into_any_element(),
        beside(left, right).into_any_element(),
    ]
}
