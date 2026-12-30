//! One line after the other: what speaks against it, what stands around it, and what can be done with it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, IntoElement, KeyDownEvent,
    ParentElement, ScrollHandle, SharedString, Styled, Window, canvas, div, prelude::FluentBuilder,
    px,
};
use moru_frame::words as common;
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Mood, Room, Type, button, icon, icon_button, pill, plate,
    scroll, text,
};

use super::{
    Cx, Reviewing, View,
    index::{Ix, Sheet},
    look::{self, Fits},
    parts,
    text::{plain, shown},
    words as say,
};
use crate::{
    data::review::{Review, RowStatus},
    figures::count,
    parts::{Folds, as_said, fold, told, told_title},
};

pub struct One {
    scroll: ScrollHandle,
    /// Which of those that are left.
    at: usize,
    pub row: Option<Ix>,
    pub editing: bool,
    pub field: Entity<Field>,
    /// For how many more frames the words are brought into sight.
    pub shown: u8,
}

impl One {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let hint = say::EDIT.say(cx);
        let field = cx.new(|cx| {
            Field::new("one-line", hint, window, cx)
                .tall(70.)
                .lettering(Type::BODY)
        });
        cx.subscribe(&field, |review, _, event: &FieldEvent, cx| match event {
            FieldEvent::Submitted => review.save_one(cx),
            FieldEvent::Changed => review.write_one(cx),
        })
        .detach();
        Self {
            scroll: ScrollHandle::new(),
            at: 0,
            row: None,
            editing: false,
            field,
            shown: 0,
        }
    }

    pub fn forget(&mut self) {
        (self.at, self.row, self.editing) = (0, None, false);
    }
}

impl Reviewing {
    /// Stays with its line, or takes the one that is in its place now.
    pub(super) fn follow_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lines) = &self.lines else { return };
        let open = &lines.open;
        if let Some(at) = self.one.row.and_then(|row| open.binary_search(&row).ok()) {
            self.one.at = at;
            return;
        }
        let (at, row) = (self.one.at.min(open.len().saturating_sub(1)), self.one.row);
        self.one.at = at;
        self.one.row = open.get(at).copied();
        if row.is_some() && self.view == View::One {
            // It is settled, and the next one stands where it was.
            self.refused = None;
            self.unfolded.remove("why");
            self.leave_one(window, cx);
            self.scroll.set_offset(Default::default());
            self.one.scroll.set_offset(Default::default());
        }
    }

    /// To the one after it or before it, round and round.
    fn go_on(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let left = lines.open.len();
        if left < 2 {
            return;
        }
        self.leave_one(window, cx);
        self.one.at = (self.one.at as isize + by).rem_euclid(left as isize) as usize;
        self.one.row = Some(lines.open[self.one.at]);
        self.one.scroll.set_offset(Default::default());
        self.unfolded.remove("why");
        self.ask(cx);
        cx.notify();
    }

    pub fn edit_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(row), Some(lines)) = (self.one.row, &self.lines) else {
            return;
        };
        let words = shown(lines.row(row)).unwrap_or_default();
        self.refused = None;
        self.one.editing = true;
        self.one
            .field
            .update(cx, |field, cx| field.set_words(words, cx));
        window.focus(&self.one.field.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn leave_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.one.editing) {
            window.focus(&self.focus, cx);
        }
        self.refused = None;
        cx.notify();
    }

    fn write_one(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.one.row.filter(|_| self.one.editing) {
            self.show_written(row);
            self.look_at(row, cx);
        }
        cx.notify();
    }

    /// What is written there now, if it is something else than what is saved.
    pub(super) fn written_one(&self, row: Ix, cx: &App) -> Option<SharedString> {
        let editing = self.view == View::One && self.one.editing && self.one.row == Some(row);
        let lines = self.lines.as_ref().filter(|_| editing)?;
        let words = self.one.field.read(cx).words();
        let saved = shown(lines.row(row)).unwrap_or_default();
        (*saved != *words).then(|| words.to_owned().into())
    }

    pub(super) fn save_one(&mut self, cx: &mut Context<Self>) {
        if self.one.row.is_some_and(|row| self.has_no_place(row, cx)) {
            return;
        }
        let words = self.one.field.read(cx).words().to_owned();
        self.settle(words.into(), cx)
    }

    /// Settles the line with these words; what comes next follows by itself.
    fn settle(&mut self, words: SharedString, cx: &mut Context<Self>) {
        if let (Some(row), Some(lines)) = (self.one.row, &self.lines) {
            let id = lines.row(row).id.clone();
            self.save(vec![(id, words)], cx)
        }
    }

    /// As it is, which nobody says of a line that couldn't be used.
    fn kept(&self) -> Option<SharedString> {
        let row = self.lines.as_ref()?.row(self.one.row?);
        shown(row).filter(|_| row.status != RowStatus::Failed)
    }

    pub(super) fn press_one(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let alone = self.focus.is_focused(window);
        match event.keystroke.key.as_str() {
            "left" => self.go_on(-1, window, cx),
            "right" => self.go_on(1, window, cx),
            _ if event.is_held || self.is_busy(cx) || self.one.row.is_none() => return false,
            "enter" if alone => self.edit_one(window, cx),
            // The same keys while a Korean keyboard is on.
            "e" | "ㄷ" => self.edit_one(window, cx),
            "k" | "ㅏ" => match self.kept() {
                Some(words) => self.settle(words, cx),
                None => return false,
            },
            "r" | "ㄱ" => self.retranslate_one(cx),
            _ => return false,
        }
        true
    }

    fn retranslate_one(&mut self, cx: &mut Context<Self>) {
        if let (Some(row), Some(lines)) = (self.one.row, &self.lines) {
            let id = lines.row(row).id.clone();
            self.retranslate(vec![id], cx)
        }
    }
}

pub fn view(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let Some(ix) = screen.one.row else {
        return all_checked(review, cx);
    };
    let small = room.is_compact();
    let sides = 16.;
    let p = cx.colors();
    let row = lines.row(ix);
    let left = lines.open.len();
    let alone = left < 2 || review.busy.is_some();
    let place = look::title(ix, lines, cx);
    // A sign or a picture is known by where it is, any other line by its own name in its file.
    let name = match screen.of(cx).map || lines.picture(ix).is_some() {
        true => text(place),
        false => text(row.id.name()).span(format!("  {place}"), Some(400), Some(p.fg_muted)),
    };
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .px(px(sides))
        .pt(px(if small { 8. } else { 12. }))
        .child(
            div()
                .min_w_0()
                .child(name.style(Type::of(15., 640, 22.)).ellipsis().color(p.fg)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .child(
                    icon_button("one-before", Icon::ArrowLeft, say::PREVIOUS.say(cx))
                        .disabled(alone)
                        .on_click(
                            cx.listener(|review, _, window, cx| review.go_on(-1, window, cx)),
                        ),
                )
                .child(
                    div().min_w(px(52.)).flex().justify_center().child(
                        text(format!("{} / {}", count(screen.one.at + 1), count(left)))
                            .style(Type::of(15., 400, 22.))
                            .tabular()
                            .color(p.fg_2),
                    ),
                )
                .child(
                    icon_button("one-after", Icon::ChevronRight, say::NEXT.say(cx))
                        .disabled(alone)
                        .on_click(cx.listener(|review, _, window, cx| review.go_on(1, window, cx))),
                ),
        );

    let mood = parts::mood(row.status);
    let mark = match row.status {
        RowStatus::Failed => Icon::CircleX,
        _ if row.is_left_drawn() => Icon::Image,
        _ => Icon::Alert,
    };
    let said = row.messages.join("\n").into();
    let why = parts::against(row, cx);
    let why = against((mark, mood), why, said, small, screen, cx);
    let (before, after) = lines.beside(ix);
    let around = |ix: Option<Ix>| {
        let row = lines.row(ix?);
        let words = shown(row).unwrap_or(row.source.clone());
        Some(neighbour(words, cx))
    };
    let (before, after) = (around(before), around(after));

    let gap = sides;
    let inside = super::width(window) - 2. - sides * 2.;
    let spread = screen.is_spread(ix, lines, room, cx);
    let fits = match spread {
        true => Fits {
            width: inside,
            height: look::boards_height(window),
            small: false,
        },
        false => {
            let words = (inside - gap) * 0.88 / 2.26;
            Fits {
                width: inside - gap - words.max(220.),
                height: if small { 130. } else { 340. },
                small: false,
            }
        }
    };
    let look = look::beside(screen, ix, lines, fits, window, cx);
    // Why it was not taken needs room, which may not cost the words themselves.
    let shows = screen.one.shown > 0;
    if shows {
        screen.one.shown -= 1;
        window.request_animation_frame();
    }
    let fields = fields(screen, lines, ix, look.as_ref(), (shows, spread, small), cx);
    let stays = look.as_ref().is_some_and(|look| look.stays);
    let is_long = look.as_ref().is_some_and(|look| look.is_long);
    let content = match look {
        Some(look) if spread => div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(look.element)
            .children(look.note)
            .child(fields),
        Some(look) => div()
            .flex()
            .items_start()
            .gap(px(gap))
            .child(div().flex_none().w(px(fits.width)).child(look.element))
            .child(fields.flex_1().children(look.font)),
        None => fields,
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(px(if small { 6. } else { 10. }))
        .px(px(sides))
        .pt(px(if small { 6. } else { 10. }))
        .child(why)
        .children(before)
        .child(content)
        .children(after);
    let foot = div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(sides))
        .pt(px(if small { 6. } else { 14. }))
        .pb(px(if small { 8. } else { 12. }))
        .children(actions(screen, review, lines, (ix, stays, is_long), cx));
    let refused = screen
        .refused
        .as_ref()
        .filter(|refused| refused.id == row.id);
    let refused = refused.map(|refused| {
        let why = parts::refusals(refused, &row.source, cx);
        div()
            .flex_none()
            .px(px(sides))
            .pt(px(10.))
            .child(parts::strip(Mood::Danger, Icon::Alert, why, cx))
    });
    // What can be done with the line stays in sight however much there is to it, and why it was not taken.
    plate(cx)
        .flex()
        .flex_col()
        .min_h_0()
        .child(head)
        .child(scroll("one", &screen.one.scroll).snug().child(body))
        .children(refused)
        .child(foot)
        .into_any_element()
}

/// What speaks against it, and behind the word at the end what the checks said themselves.
fn against(
    (mark, mood): (Icon, Mood),
    why: Vec<SharedString>,
    said: SharedString,
    small: bool,
    screen: &Reviewing,
    cx: &mut Cx,
) -> gpui::Div {
    const LINE: f32 = 22.;
    let is_open = screen.is_unfolded("why");
    let beside = || div().flex().flex_none().items_center().h(px(LINE));
    let more = (!said.is_empty()).then(|| {
        let more = fold("why", common::DETAILS.say(cx), is_open, cx);
        beside().child(more.mt(px(0.)))
    });
    let p = cx.colors();
    let color = mood.color(p);
    let words = |why| {
        text(why)
            .style(Type::of(15., 470, LINE))
            .wrap()
            .color(color)
    };
    div()
        .flex_none()
        .px(px(if small { 12. } else { 14. }))
        .py(px(if small { 8. } else { 12. }))
        .rounded(px(6.))
        .bg(mood.ground(p))
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(beside().child(icon(mark, 16., color)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .children(why.into_iter().map(words)),
                )
                .children(more),
        )
        .when(is_open && !said.is_empty(), |strip| {
            strip.child(as_said(&said, cx))
        })
}

/// What stands before or after it in its file.
fn neighbour(words: SharedString, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    div()
        .flex_none()
        .px(px(14.))
        .py(px(6.))
        .rounded(px(6.))
        .bg(p.bg_deep)
        .child(
            text(plain(&words).replace('\n', " "))
                .style(Type::of(14., 400, 22.))
                .ellipsis()
                .color(p.fg_muted),
        )
}

/// The source, and the translation or what is written for it. `shows`: that is brought into sight. `spread`: they stand
/// beside each other. `small`: in a small window.
fn fields(
    screen: &Reviewing,
    lines: &Arc<Sheet>,
    ix: Ix,
    look: Option<&look::Beside>,
    (shows, spread, small): (bool, bool, bool),
    cx: &mut Cx,
) -> gpui::Div {
    let p = cx.colors();
    let row = lines.row(ix);
    let label = |word: moru_frame::Word| {
        text(word.say(cx))
            .style(Type::of(13., 400, 22.))
            .color(p.fg_2)
    };
    let meta = || {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .min_w_0()
    };
    let block = || {
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .min_w_0()
            .px(px(if small { 12. } else { 14. }))
            .py(px(if small { 8. } else { 12. }))
            .rounded(px(6.))
            .bg(p.bg)
            .border_1()
    };
    let gap = px(if small { 6. } else { 10. });
    let style = Type::of(16., 400, 24.);
    let of_map = screen.of(cx).map;
    let source = block()
        .border_color(p.line)
        .child(
            meta()
                .child(label(say::SOURCE))
                // Its place in the map stands above, instead of its name.
                .children(of_map.then(|| parts::key_name(&row.id.name(), p.fg_subtle))),
        )
        .child(parts::marked(&row.source, style, p.fg, cx));
    // A sign says at each line what has no room.
    let over = look.filter(|look| !look.is_pair);
    let over = over.and_then(|look| look.over.as_ref());
    let edge = match over {
        Some(over) if over.mood == Mood::Danger => Mood::Danger.color(p).opacity(0.55),
        _ => p.line,
    };
    let target = block()
        .border_color(edge)
        .child(
            meta()
                .child(label(say::TARGET))
                .children(over.map(|over| pill(over.words.clone(), over.mood))),
        )
        .when(shows, |target| {
            target.relative().child(
                canvas(
                    |bounds, window, _| window.request_autoscroll(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
        })
        .child(match screen.one.editing {
            true => screen.one.field.clone().into_any_element(),
            false => parts::marked(&parts::translation(row), style, p.fg, cx),
        });
    let undrawn = look.and_then(|look| look.undrawn(row, cx)).map(|why| {
        told(
            Mood::Warn,
            Icon::Alert,
            vec![
                told_title(say::NOT_ON_PICTURE.say(cx)),
                crate::parts::told_more(why, cx),
            ],
            cx,
        )
    });
    let both = div().flex().gap(gap).min_w_0();
    let both = match spread {
        true => both.child(source.flex_1()).child(target.flex_1()),
        false => both.flex_col().child(source).child(target),
    };
    div()
        .flex()
        .flex_col()
        .gap(gap)
        .min_w_0()
        .children(undrawn)
        .child(both)
}

/// `stays` and `is_long` as with [`look::Beside`].
fn actions(
    screen: &Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    (ix, stays, is_long): (Ix, bool, bool),
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let busy = review.busy.is_some();
    let row = lines.row(ix);
    let at_end = |last: moru_ui::Button| div().ml_auto().child(last).into_any_element();
    if screen.one.editing {
        let source = row.source.clone();
        return vec![
            button("one-save", say::SAVE_NEXT.say(cx))
                .primary()
                .icon(Icon::Check)
                .keys("Ctrl+↵")
                .disabled(busy || stays)
                .on_click(cx.listener(|review, _, _, cx| review.save_one(cx)))
                .into_any_element(),
            button("one-cancel", common::CLOSE.say(cx))
                .disabled(busy)
                .on_click(cx.listener(|review, _, window, cx| review.leave_one(window, cx)))
                .into_any_element(),
            at_end(
                button("one-source", say::KEEP_SOURCE.say(cx))
                    .ghost()
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |review, _, _, cx| review.settle(source.clone(), cx)),
                    ),
            ),
        ];
    }
    // What was left alone on purpose is most likely right.
    let stays = row.is_left_drawn();
    let edit = button("one-edit", say::EDIT_LINE.say(cx))
        .when(!stays, |edit| edit.primary())
        .in_row()
        .tall(37.)
        .icon(Icon::Pencil)
        .disabled(busy)
        .on_click(cx.listener(|review, _, window, cx| review.edit_one(window, cx)));
    let again = review.busy == Some(crate::data::review::Busy::Retranslating) || screen.going;
    let again = button("one-again", parts::again(row, is_long).say(cx))
        .ghost()
        .in_row()
        .icon(Icon::Refresh)
        .busy(again)
        .disabled(busy && !again)
        .on_click(cx.listener(|review, _, _, cx| review.retranslate_one(cx)));
    let mut all = vec![
        edit.into_any_element(),
        screen
            .history_button("one-history", cx)
            .ghost()
            .in_row()
            .into_any_element(),
        again.into_any_element(),
    ];
    all.extend(parts::price(review, std::slice::from_ref(&row.id), cx));
    let next = match screen.kept() {
        Some(words) => button("one-keep", say::KEEP_AS_IS.say(cx))
            .on_click(cx.listener(move |review, _, _, cx| review.settle(words.clone(), cx))),
        // Nobody says of one that has no translation that it is all right.
        None if lines.open.len() < 2 => return all,
        None => button("one-skip", say::SKIP.say(cx))
            .on_click(cx.listener(|review, _, window, cx| review.go_on(1, window, cx))),
    };
    let next = next.in_row().icon(Icon::ChevronRight).disabled(busy);
    all.push(at_end(if stays { next.primary() } else { next.ghost() }));
    all
}

/// Nothing is left to look at.
fn all_checked(review: &Review, cx: &mut Cx) -> AnyElement {
    let p = cx.colors();
    let busy = review.busy.is_some();
    let back = super::last_batch(review).map(|_| {
        button("one-back", common::UNDO.say(cx))
            .ghost()
            .icon(Icon::Undo)
            .disabled(busy)
            .on_click(cx.listener(|review, _, _, cx| review.take_back(cx)))
    });
    plate(cx)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .px(px(24.))
        .py(px(40.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded_full()
                .bg(p.sage_soft)
                .child(icon(Icon::Check, 22., p.ok)),
        )
        .child(text(say::ALL_CHECKED.say(cx)).style(Type::SECTION))
        .child(
            text(say::ALL_CHECKED_MORE.say(cx))
                .size(12.5)
                .color(p.fg_muted),
        )
        .child(
            crate::parts::actions()
                .child(button("one-all", say::ALL_LINES.say(cx)).on_click(
                    cx.listener(|review, _, window, cx| review.show(View::All, window, cx)),
                ))
                .children(back),
        )
        .into_any_element()
}
