//! While a check runs: the screens taken so far, the one looked at with its lines marked, and what was found in it.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative,
};
use moru_frame::{parts::change, words as common};
use moru_ui::{
    Colors, Icon, Margins, Mood, Room, Touch, Type, button, column, dot, picture, pill, pressable,
    progress, row, scroll, side, sides, table, text,
};

use super::{CheckScreen, canvas, words};
use crate::data::{Act, Check, Line, LineState, Look, Screen};

type Cx<'a> = gpui::Context<'a, CheckScreen>;

pub fn running(
    screen: &CheckScreen,
    check: &Check,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let margins = Margins::fixed(room);
    let shown = screen.shown(check);
    let line = screen.selected(shown);
    let rail = rail(screen, check, shown, window, cx).into_any_element();
    let picture = looked_at(screen, shown, line, cx).into_any_element();
    let lines = lines(screen, shown, line, margins.width(window) - px(2.), cx).into_any_element();
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .size_full()
        .max_w(px(margins.most))
        .mx_auto()
        .px(px(margins.sides))
        .pt(px(margins.top))
        .pb(px(margins.bottom))
        .gap(px(10.))
        .child(state(check, room, cx))
        .child(
            div()
                .flex()
                .flex_grow(1.38)
                .flex_shrink(1.)
                .flex_basis(relative(0.))
                .min_h_0()
                .gap(px(10.))
                .child(
                    div()
                        .flex_none()
                        .w(px(room.pick(124., 164., 184.)))
                        .h_full()
                        .child(rail),
                )
                .child(div().flex_1().min_w_0().h_full().child(picture)),
        )
        .child(
            div()
                .flex_grow(0.92)
                .flex_shrink(1.)
                .flex_basis(relative(0.))
                .min_h(px(175.))
                .rounded(px(8.))
                .bg(p.surface)
                .border_1()
                .border_color(p.line)
                .overflow_hidden()
                .child(lines),
        )
}

/// `.c-agent-bar`
fn state(check: &Check, room: Room, cx: &mut Cx) -> impl IntoElement + use<> {
    let act = |act: Act| {
        cx.listener(
            move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                screen.act(act.clone(), cx)
            },
        )
    };
    let compact = room.is_compact();
    let p = cx.colors();
    let style = Type {
        size: if compact { 11. } else { 12. },
        ..Type::NOTE
    };
    let quiet = |words: SharedString| text(words).style(style).tabular().color(p.fg_2);
    let count = |word: common::Word, count: u32, color: gpui::Hsla| {
        text(format!("{} ", word.say(cx)))
            .style(style)
            .tabular()
            .color(color)
            .span(count.to_string(), Some(700), None)
    };
    div()
        .flex()
        .flex_none()
        .when(!compact, |bar| bar.flex_wrap())
        .items_center()
        .justify_between()
        .gap(px(if compact { 8. } else { 10. }))
        .px(px(if compact { 10. } else { 14. }))
        .py(px(if compact { 6. } else { 8. }))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(dot(if check.paused { p.warn } else { p.ok }))
                .child(
                    picture(check.icon.clone())
                        .round(4.)
                        .size(px(20.))
                        .flex_none(),
                )
                .child(text(check.pack.clone()).size(13.5).bold())
                .child(
                    text(format!(
                        "{} · {}",
                        check.version,
                        common::mod_count(check.mods, cx)
                    ))
                    .style(style)
                    .tabular()
                    .color(p.fg_muted),
                )
                .when(!compact, |left| {
                    left.child(pill(words::TEMPORARY.say(cx), Mood::Plain))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .when(!compact, |left| {
                            let done = (check.done as f32 / check.total.max(1) as f32 * 100.)
                                .round()
                                / 100.;
                            left.child(progress(done, p.sage, cx).w(px(60.)))
                        })
                        .child(
                            text(format!("{}/{}", check.done, check.total))
                                .style(style)
                                .bold()
                                .tabular(),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .when(!compact, |middle| {
                    middle.child(count(words::CHECKED, check.checked, p.fg_2))
                })
                .child(count(words::FIXED, check.fixed, p.ok))
                .child(count(words::DOUBTFUL, check.doubtful, p.warn))
                .child(quiet(check.elapsed.say(cx)))
                .when(!compact, |middle| middle.child(quiet(check.cost.say(cx)))),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(6.))
                .child(match check.paused {
                    true => button("pause", words::RESUME.say(cx))
                        .small()
                        .icon(Icon::Play)
                        .on_click(act(Act::Pause)),
                    false => button("pause", words::PAUSE.say(cx))
                        .small()
                        .icon(Icon::Pause)
                        .on_click(act(Act::Pause)),
                })
                .child(
                    button("end", words::END.say(cx))
                        .danger()
                        .small()
                        .icon(Icon::Square)
                        .on_click(act(Act::Stop)),
                ),
        )
}

/// `.c-frame-rail`: the screens taken so far.
fn rail(
    screen: &CheckScreen,
    check: &Check,
    shown: &Screen,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let thumbs: Vec<_> = check
        .screens
        .iter()
        .map(|taken| {
            let touch = Touch::on(taken.id.clone(), window, cx);
            let open = cx.listener({
                let id = taken.id.clone();
                move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                    screen.show(id.clone(), cx)
                }
            });
            let fixed = taken
                .lines
                .iter()
                .filter(|line| line.state == LineState::Fixed)
                .count();
            let title = format!("{} {}", taken.number, taken.kind.say(cx));
            let label = |words: String| text(words).style(Type::TINY).semibold();
            let p = cx.colors();
            let on = taken.id == shown.id;
            pressable(taken.id.clone(), title.clone(), &touch, cx)
                .on_click(open)
                .relative()
                .flex()
                .flex_none()
                .flex_col()
                .gap(px(3.))
                .w_full()
                .p(px(4.))
                .rounded(px(5.))
                .bg(if on { p.sage_soft } else { p.bg })
                .border_1()
                .border_color(match (on, touch.over > 0.) {
                    (true, _) => p.sage,
                    (false, true) => p.line_strong,
                    (false, false) => p.line_soft,
                })
                .child(
                    picture(taken.picture.clone())
                        .round(3.)
                        .w_full()
                        .aspect_ratio(16. / 9.),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(label(title).color(p.fg_2))
                        .child(label(format!("+{fixed}")).color(p.ok)),
                )
                .children(touch.ring(5., cx))
        })
        .collect();
    let p = cx.colors();
    div()
        .size_full()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line_soft)
        .overflow_hidden()
        .child(
            scroll("rail", screen.rail_scroll()).child(
                div()
                    .flex()
                    .flex_col()
                    .p(px(6.))
                    .gap(px(6.))
                    .children(thumbs),
            ),
        )
}

/// `.c-canvas-box`: the screen that is looked at.
fn looked_at(
    screen: &CheckScreen,
    shown: &Screen,
    line: &Line,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let after = screen.shows_after();
    let look = |after: bool| {
        cx.listener(
            move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                screen.show_after(after, cx)
            },
        )
    };
    let views = vec![
        side("view-before", words::BEFORE.say(cx), !after, false).on_click(look(false)),
        side("view-after", words::AFTER.say(cx), after, true).on_click(look(true)),
    ];
    let zoom = button("zoom", words::CLOSER.say(cx))
        .small()
        .icon(Icon::Zoom)
        .on_click(cx.listener(|screen, _, _, cx| screen.turn_zoom(cx)));
    let zoom = if screen.is_zoomed() {
        zoom.primary()
    } else {
        zoom
    };
    let stage = canvas::canvas(screen, shown, line, cx);
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .size_full()
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .px(px(12.))
                .py(px(6.))
                .rounded_t(px(7.))
                .bg(p.bg_deep)
                .border_b_1()
                .border_color(p.line_soft)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(pill(shown.number.clone(), Mood::Cream))
                        .child(text(shown.title.say(cx)).size(12.5).bold())
                        .child(
                            div().flex_1().min_w_0().child(
                                text(line.key.clone())
                                    .style(Type::KEY)
                                    .ellipsis()
                                    .color(p.fg_subtle),
                            ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .child(sides(views, cx))
                        .child(zoom),
                ),
        )
        .child(stage)
}

/// `.c-agent-table-wrap`: what was found in it, line by line.
fn lines(
    screen: &CheckScreen,
    shown: &Screen,
    selected: &Line,
    width: gpui::Pixels,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let rows = shown
        .lines
        .iter()
        .map(|line| {
            let choose = cx.listener({
                let id = line.id.clone();
                move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                    screen.select(id.clone(), cx)
                }
            });
            let p = cx.colors();
            let over = p.surface_2;
            let ground = div()
                .id(line.id.clone())
                .size_full()
                .cursor_pointer()
                .hover(move |style| style.bg(over))
                .when(line.id == selected.id, |ground| {
                    ground
                        .bg(p.surface_2)
                        .child(div().w(px(3.)).h_full().bg(p.cream))
                })
                .on_click(choose);
            row(vec![
                number(line),
                finding(line, cx),
                words_of(line, cx),
                reason(line, cx),
                action(line, cx),
            ])
            .ground(ground)
        })
        .collect();
    let columns = vec![
        column("#", moru_ui::Width::Fixed(42.)),
        column(words::FINDING.say(cx), moru_ui::Width::Fixed(116.)),
        column(words::CHANGE.say(cx), moru_ui::Width::Content),
        column(words::REASON.say(cx), moru_ui::Width::Content),
        column(words::ACTION.say(cx), moru_ui::Width::Fixed(128.)).end(),
    ];
    scroll("lines", screen.lines_scroll()).child(table(width, columns, rows))
}

pub fn mood(look: Look) -> Mood {
    match look {
        Look::Ok => Mood::Good,
        Look::Warn => Mood::Warn,
        Look::Danger => Mood::Danger,
    }
}

fn number(line: &Line) -> AnyElement {
    div()
        .flex()
        .child(pill(line.number.to_string(), mood(line.look)).pad(6., 1.))
        .into_any_element()
}

fn finding(line: &Line, cx: &gpui::App) -> AnyElement {
    let p = cx.colors();
    let (word, color) = match line.state {
        LineState::Fixed => (words::APPLIED, p.ok),
        LineState::Reverted => (words::REVERTED, p.fg_subtle),
        LineState::Doubt => (words::REVIEW, p.warn),
        LineState::Ok => (words::FINE, p.fg_subtle),
    };
    div()
        .flex()
        .flex_col()
        .child(
            text(line.finding.say(cx))
                .style(Type::NOTE)
                .semibold()
                .wrap(),
        )
        .child(text(word.say(cx)).size(10.5).wrap().color(color))
        .into_any_element()
}

fn words_of(line: &Line, cx: &gpui::App) -> AnyElement {
    let after = (line.before != line.after).then(|| line.after.clone());
    change(line.before.clone(), after, true, cx).into_any_element()
}

fn reason(line: &Line, cx: &gpui::App) -> AnyElement {
    let p = cx.colors();
    let key = format!("{} · {}", line.mod_name, line.key);
    div()
        .flex()
        .flex_col()
        .child(
            text(line.reason.say(cx))
                .style(Type::NOTE)
                .wrap()
                .color(p.fg_2),
        )
        .child(
            div().mt(px(2.)).child(
                text(key)
                    .style(Type::KEY)
                    .size(10.5)
                    .wrap()
                    .color(p.fg_subtle),
            ),
        )
        .into_any_element()
}

fn action(line: &Line, cx: &mut Cx) -> AnyElement {
    let act = |act: Act| {
        cx.listener(
            move |screen: &mut CheckScreen, _: &gpui::ClickEvent, _, cx| {
                screen.act(act.clone(), cx)
            },
        )
    };
    let id = line.id.clone();
    let named = |what: &str| SharedString::from(format!("{what}-{id}"));
    let p = cx.colors();
    match line.state {
        LineState::Fixed => button(named("revert"), common::UNDO.say(cx))
            .small()
            .icon(Icon::Undo)
            .on_click(act(Act::Revert(id.clone())))
            .into_any_element(),
        LineState::Doubt | LineState::Reverted => button(named("apply"), words::APPLY.say(cx))
            .small()
            .icon(Icon::Check)
            .accent(p.ok, moru_ui::mix(p.ok, 0.4, p.line))
            .on_click(act(Act::Apply(id.clone())))
            .into_any_element(),
        LineState::Ok => text(words::PASSED.say(cx))
            .style(Type::TINY)
            .color(p.fg_subtle)
            .into_any_element(),
    }
}
