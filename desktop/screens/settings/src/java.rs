//! 「자바」: which one runs which versions of the game, among all that are on this computer.

use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use moru_frame::{AmongSettings, Pick};
use moru_ui::{
    Colors, Icon, Mood, Room, Touch, Type, button, icon_button, plate, pressable, text, trouble,
};

use crate::{
    Cx, Settings, ask,
    data::{Act, Here, Java, Ours, Tried, Use},
    parts::path,
    words,
};

/// One that can be chosen.
struct Choice<'a> {
    /// What it is pressed by: its number and its place among those with the same one.
    id: SharedString,
    name: SharedString,
    /// Where it is, or why it isn't anywhere.
    place: Result<&'a SharedString, SharedString>,
    is_used: bool,
    /// Why it can't be chosen.
    refusal: Option<SharedString>,
    choose: Act,
    tried: Option<&'a Tried>,
    does: Vec<AnyElement>,
}

impl Settings {
    pub(crate) fn java(&self, java: &Java, window: &mut Window, cx: &mut Cx) -> AmongSettings {
        let add = cx.listener(|screen: &mut Settings, _, _, cx| {
            let shell = screen.shell.clone();
            Pick::File.then(&shell, cx, |screen: &mut Settings, file, cx| {
                screen.act(Act::PointOutJava(file), cx)
            });
        });
        let look = button(
            "look-again",
            if java.is_looking {
                words::LOOKING.say(cx)
            } else {
                words::LOOK_AGAIN.say(cx)
            },
        )
        .in_row()
        .icon(Icon::Refresh)
        .busy(java.is_looking)
        .disabled(java.is_looking)
        .on_click(ask(Act::LookForJavas, cx));
        let beside = div().flex().gap(px(8.)).child(look).child(
            button("add-java", words::ADD.say(cx))
                .in_row()
                .icon(Icon::Plus)
                .on_click(add),
        );
        let last = java.uses.len().saturating_sub(1);
        let groups: Vec<_> = java
            .uses
            .iter()
            .enumerate()
            .map(|(ix, of)| group(of, ix == 0, ix == last, window, cx).into_any_element())
            .collect();
        self.part(words::JAVA.say(cx), words::FOR_EACH.say(cx))
            .beside(beside)
            .child(plate(cx).border_color(cx.colors().line).children(groups))
    }
}

/// The versions that need one number, and all that run them.
fn group(of: &Use, is_first: bool, is_last: bool, window: &mut Window, cx: &mut Cx) -> Div {
    let width = match Room::of(window).is_compact() {
        true => 132.,
        false => 168.,
    };
    let all = of.others.iter().enumerate();
    let all: Vec<_> = ours(of, cx)
        .into_iter()
        .chain(all.map(|(ix, one)| other(of, ix, one, cx)))
        .collect();
    let end = all.len().saturating_sub(1);
    // Nothing is there to choose from, and moru gets it with the first pack that needs it.
    let missing = of.ours == Ours::Not && of.others.is_empty();
    let lines: Vec<_> = match missing {
        true => vec![none(of.number, cx)],
        false => all
            .into_iter()
            .enumerate()
            .map(|(ix, one)| {
                let rounds = (is_first && ix == 0, is_last && ix == end);
                line(one, ix == 0 && !of.is_gone, rounds, window, cx)
            })
            .collect(),
    };
    let gone = of.is_gone.then(|| {
        div()
            .px(px(18.))
            .py(px(9.))
            .child(trouble(Mood::Warn, words::GONE.say(cx), None, cx))
    });
    let p = cx.colors();
    div()
        .flex()
        .when(!is_first, |group| {
            group.border_t_1().border_color(p.line_strong)
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .justify_center()
                .gap(px(5.))
                .w(px(width))
                .px(px(15.))
                .py(px(12.))
                .bg(p.bg_deep)
                .border_r_1()
                .border_color(p.line)
                .when(is_first, |head| head.rounded_tl(px(9.)))
                .when(is_last, |head| head.rounded_bl(px(9.)))
                .child(
                    text(words::versions(&of.versions))
                        .style(Type::of(14., 640, 20.))
                        .tabular(),
                )
                .child(
                    text(words::java_of(of.number, cx))
                        .style(Type::of(13., 450, 18.))
                        .tabular()
                        .color(p.fg_muted),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .children(gone)
                .children(lines),
        )
}

/// Instead of the lines of a number that no Java here has.
fn none(number: u32, cx: &Cx) -> AnyElement {
    div()
        .flex()
        .flex_grow(1.)
        .items_center()
        .gap(px(9.))
        .min_h(px(56.))
        .pl(px(12.))
        .pr(px(12.))
        .py(px(9.))
        .child(
            div().flex_1().min_w_0().child(
                text(words::NOT_HERE.say(cx))
                    .style(Type::of(14., 430, 20.))
                    .wrap()
                    .color(cx.colors().fg_2),
            ),
        )
        .child(get(number, cx))
        .into_any_element()
}

fn get(number: u32, cx: &Cx) -> AnyElement {
    button(("get", number), words::GET.say(cx))
        .in_row()
        .icon(Icon::Download)
        .on_click(ask(Act::GetJava(number), cx))
        .into_any_element()
}

/// The one moru gets.
fn ours<'a>(of: &'a Use, cx: &Cx) -> Option<Choice<'a>> {
    let number = of.number;
    let choice = Choice {
        id: format!("java-{number}").into(),
        name: words::OURS.say(cx),
        place: Err(words::COMES.say(cx)),
        is_used: of.uses_ours,
        refusal: None,
        choose: Act::UseJava(number, None),
        tried: None,
        does: Vec::new(),
    };
    Some(match &of.ours {
        Ours::Not => Choice {
            does: vec![get(number, cx)],
            ..choice
        },
        Ours::Coming(percent) => Choice {
            place: Err(words::getting(*percent, cx)),
            does: vec![
                button(("stop", number), words::STOP.say(cx))
                    .in_row()
                    .ghost()
                    .on_click(ask(Act::StopGettingJava(number), cx))
                    .into_any_element(),
            ],
            ..choice
        },
        Ours::Here {
            program,
            version,
            tried,
        } => Choice {
            name: format!("{} {version}", choice.name).into(),
            place: Ok(program),
            tried: tried.as_ref(),
            does: vec![
                try_it(number.into(), program, tried.as_ref(), cx),
                icon_button(("remove", number), Icon::X, words::REMOVE.say(cx))
                    .on_click(ask(Act::RemoveJava(program.clone()), cx))
                    .into_any_element(),
            ],
            ..choice
        },
    })
}

fn other<'a>(of: &Use, ix: usize, one: &'a Here, cx: &Cx) -> Choice<'a> {
    // Hardly anybody has a hundred of them.
    let id = u64::from(of.number) * 100 + ix as u64;
    let mut does = Vec::new();
    if !one.is_narrow {
        does.push(try_it(id, &one.program, one.tried.as_ref(), cx));
    }
    if one.is_pointed_out {
        does.push(
            icon_button(("forget", id), Icon::X, words::FORGET.say(cx))
                .on_click(ask(Act::ForgetJava(one.program.clone()), cx))
                .into_any_element(),
        );
    }
    Choice {
        id: format!("java-{id}").into(),
        name: one.name.clone(),
        place: Ok(&one.program),
        is_used: one.is_used,
        refusal: one.is_narrow.then(|| words::NARROW.say(cx)),
        choose: Act::UseJava(of.number, Some(one.program.clone())),
        tried: one.tried.as_ref(),
        does,
    }
}

fn try_it(id: u64, program: &SharedString, tried: Option<&Tried>, cx: &Cx) -> AnyElement {
    let is_on = matches!(tried, Some(Tried::Now));
    let words = if is_on { words::TRYING } else { words::TRY };
    button(("try", id), words.say(cx))
        .in_row()
        .busy(is_on)
        .disabled(is_on)
        .on_click(ask(Act::TryJava(program.clone()), cx))
        .into_any_element()
}

fn line(
    of: Choice<'_>,
    is_first: bool,
    (rounds_top, rounds_bottom): (bool, bool),
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let touch = Touch::on(of.id.clone(), window, cx);
    let can = of.refusal.is_none() && !of.is_used;
    let p = cx.colors();
    let ground = match of.is_used {
        true => p.sage_soft,
        false if can => touch.shade(p.surface, p.surface_2),
        false => p.surface,
    };
    let (color, says) = match of.tried {
        Some(Tried::Runs(took)) => (p.ok, Some(words::runs(*took, cx))),
        Some(Tried::Fails(why)) => (p.danger, Some(words::fails(why, cx))),
        _ => (p.fg_2, None),
    };
    let small = Type::of(13., 450, 18.);
    let about = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(1.))
        .child(
            text(of.name.clone())
                .style(Type::of(14., 580, 20.))
                .tabular()
                .ellipsis()
                .color(if of.refusal.is_some() { p.fg_2 } else { p.fg }),
        )
        .child(match of.place {
            Ok(program) => path(&home_of(program), true).into_any_element(),
            Err(why) => text(why)
                .style(small)
                .tabular()
                .wrap()
                .color(p.fg_muted)
                .into_any_element(),
        })
        .children(says.map(|says| text(says).style(small).wrap().color(color)));
    let refusal = of.refusal.map(|why| {
        div()
            .flex_none()
            .max_w(gpui::relative(0.43))
            .child(text(why).style(small).wrap().color(p.warn))
    });
    let row = pressable(of.id, of.name, &touch, cx)
        .role(Role::RadioButton)
        .aria_selected(of.is_used)
        .relative()
        .flex()
        // One alone is as high as what stands beside it.
        .flex_grow(1.)
        .items_center()
        .gap(px(9.))
        .min_h(px(56.))
        .pl(px(18.))
        .pr(px(12.))
        .py(px(9.))
        .bg(ground)
        .when(!is_first, |row| row.border_t_1().border_color(p.line))
        .when(rounds_top, |row| row.rounded_tr(px(9.)))
        .when(rounds_bottom, |row| row.rounded_br(px(9.)))
        .when(!can, |row| row.cursor_default())
        .child(radio(of.is_used, cx))
        .child(about)
        .children(refusal)
        .child(div().flex().flex_none().gap(px(4.)).children(of.does))
        .children(touch.ring_inside(4., cx));
    match can {
        true => row.on_click(ask(of.choose, cx)).into_any_element(),
        false => row.into_any_element(),
    }
}

fn radio(on: bool, cx: &App) -> Div {
    let p = cx.colors();
    let circle = div().flex_none().size(px(16.)).rounded_full();
    match on {
        true => circle
            .flex()
            .items_center()
            .justify_center()
            .bg(p.sage)
            .child(div().size(px(6.)).rounded_full().bg(p.on_sage)),
        false => circle.bg(p.bg_deep).border_1().border_color(p.line_strong),
    }
}

/// The folder a Java is in, which people know it by, for the program in its `bin`.
fn home_of(program: &str) -> String {
    let sign = if program.contains('\\') { '\\' } else { '/' };
    let parts: Vec<_> = program.split(sign).collect();
    match parts.iter().rposition(|part| *part == "bin") {
        Some(bin) if bin > 0 => parts[..bin].join(&sign.to_string()),
        _ => program.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_java_is_where_its_folder_is() {
        assert_eq!(home_of("/opt/jdk-21/bin/java"), "/opt/jdk-21");
        assert_eq!(
            home_of(r"C:\Program Files\Java\jre1.8.0_421\bin\javaw.exe"),
            r"C:\Program Files\Java\jre1.8.0_421"
        );
        assert_eq!(home_of("/usr/java"), "/usr/java");
    }
}
