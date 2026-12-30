//! What is being written into the lines of a scene or a picture. Each of them has a field of its own there, which is
//! made when it is first seen.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};
use moru_ui::{Colors, Field, FieldEvent, Icon, Mood, Type, button, icon, mix, text};

use super::{
    Cx, Reviewing,
    index::{Ix, Sheet},
    look::Over,
    parts,
    text::shown,
    words as say,
};
use crate::{
    data::review::{Review, RowStatus},
    parts::raw,
    words::counted,
};

#[derive(Default)]
pub struct Typed {
    fields: HashMap<Ix, Writing>,
}

struct Writing {
    field: Entity<Field>,
    /// The line as it was when its words were put into the field.
    revision: u64,
    _watch: Subscription,
}

/// The letters of such a line.
const WORDS: Type = Type {
    size: 12.5,
    ..Type::BODY
};

impl Typed {
    pub fn forget(&mut self) {
        self.fields.clear();
    }

    /// A line that was saved is written as it is now.
    pub fn follow(&mut self, lines: Option<&Sheet>, cx: &mut App) {
        let Some(lines) = lines else { return };
        for (ix, writing) in &mut self.fields {
            let row = lines.row(*ix);
            if row.revision != writing.revision {
                writing.revision = row.revision;
                let words = shown(row).unwrap_or_default();
                writing
                    .field
                    .update(cx, |field, cx| field.set_words(words, cx));
            }
        }
    }

    /// What is written there now, if it is something else than what is saved.
    pub fn written(&self, ix: Ix, lines: &Sheet, cx: &App) -> Option<SharedString> {
        let words = self.fields.get(&ix)?.field.read(cx).words();
        let saved = shown(lines.row(ix)).unwrap_or_default();
        (*saved != *words).then(|| words.to_owned().into())
    }

    pub fn field(&self, ix: Ix) -> Option<&Entity<Field>> {
        Some(&self.fields.get(&ix)?.field)
    }

    /// Which line is written in right now.
    pub fn focused(&self, window: &Window, cx: &App) -> Option<Ix> {
        let mut fields = self.fields.iter();
        let found = fields.find(|(_, writing)| writing.field.focus_handle(cx).is_focused(window));
        found.map(|(ix, _)| *ix)
    }

    /// Puts back what is saved.
    pub fn drop(&mut self, ix: Ix, lines: &Sheet, cx: &mut App) {
        if let Some(writing) = self.fields.get(&ix) {
            let words = shown(lines.row(ix)).unwrap_or_default();
            writing
                .field
                .update(cx, |field, cx| field.set_words(words, cx));
        }
    }

    pub fn drop_focused(
        &mut self,
        lines: Option<&Sheet>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let (Some(lines), Some(ix)) = (lines, self.focused(window, cx)) else {
            return false;
        };
        match self.written(ix, lines, cx) {
            Some(_) => self.drop(ix, lines, cx),
            None => window.blur(cx),
        }
        true
    }
}

impl Reviewing {
    fn field_of(
        &mut self,
        ix: Ix,
        lines: &Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Field> {
        if let Some(writing) = self.typed.fields.get(&ix) {
            return writing.field.clone();
        }
        let row = lines.row(ix);
        let words = shown(row).unwrap_or_default();
        // One line is done with enter, several want it for themselves.
        let one = !row.source.contains('\n') && !words.contains('\n');
        let hint = say::TYPE_TRANSLATION.say(cx);
        let field = cx.new(|cx| {
            let mut field = Field::new(("written", ix), hint, window, cx)
                .tall(34.)
                .sends(one)
                .lettering(WORDS);
            field.set_words(words, cx);
            field
        });
        let watch = cx.subscribe(
            &field,
            move |review, _, event: &FieldEvent, cx| match event {
                FieldEvent::Submitted => review.save_written(&[ix], cx),
                FieldEvent::Changed => {
                    if review.refused.as_ref().is_some_and(|refused| {
                        let lines = review.lines.as_ref();
                        lines.is_some_and(|lines| lines.row(ix).id == refused.id)
                    }) {
                        review.refused = None;
                    }
                    review.write_together(ix, cx);
                    cx.notify();
                }
            },
        );
        let writing = Writing {
            field: field.clone(),
            revision: row.revision,
            _watch: watch,
        };
        self.typed.fields.insert(ix, writing);
        field
    }

    /// Goes on with these words in the field of a line.
    pub(super) fn write_here(
        &mut self,
        ix: Ix,
        words: Option<SharedString>,
        lines: &Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.field_of(ix, lines, window, cx);
        if let Some(words) = words {
            field.update(cx, |field, cx| field.set_words(words, cx));
        }
        window.focus(&field.focus_handle(cx), cx);
    }

    /// Those of these lines whose words are others than what is saved.
    pub(super) fn unsaved(&self, rows: &[Ix], lines: &Sheet, cx: &App) -> Vec<Ix> {
        let rows = rows.iter().copied();
        rows.filter(|ix| self.typed.written(*ix, lines, cx).is_some())
            .collect()
    }

    pub(super) fn save_written(&mut self, rows: &[Ix], cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let edits = rows
            .iter()
            .filter_map(|ix| {
                Some((
                    lines.row(*ix).id.clone(),
                    self.typed.written(*ix, &lines, cx)?,
                ))
            })
            .collect();
        self.save(edits, cx)
    }

    fn drop_written(&mut self, rows: &[Ix], cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        for ix in rows {
            self.typed.drop(*ix, &lines, cx)
        }
        self.refused = None;
        cx.notify();
    }
}

/// What a line in a scene or on a picture has around its field.
pub struct About<'a> {
    pub ix: Ix,
    /// Its place among those it stands with.
    pub number: usize,
    /// What of it doesn't fit.
    pub over: Option<&'a Over>,
    /// Why it isn't on its picture.
    pub undrawn: Option<SharedString>,
    /// The ground says how it stands with it too, not only the edge.
    pub tinted: bool,
}

/// The source, the field for the translation, what speaks against it and what can be done.
pub fn line(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Sheet,
    about: About,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let About {
        ix,
        number,
        over,
        undrawn,
        tinted,
    } = about;
    let field = screen.field_of(ix, lines, window, cx);
    let row = lines.row(ix);
    let unsaved = screen.typed.written(ix, lines, cx).is_some();
    let busy = review.busy.is_some();
    let p = cx.colors();
    let bad = row.status == RowStatus::Failed || over.is_some_and(|over| over.mood == Mood::Danger);
    let warns = row.status == RowStatus::Warning || over.is_some() || undrawn.is_some();
    let (ground, edge) = match (unsaved, bad, warns) {
        (true, ..) if tinted => (p.cream_soft, p.cream),
        (true, ..) => (p.sage_soft, p.sage),
        (_, true, _) => (p.danger_soft, mix(p.danger, 0.45, p.line)),
        (_, _, true) => (p.warn_soft, mix(p.warn, 0.45, p.line)),
        _ => (p.bg_deep, p.line_soft),
    };
    let ground = if tinted || unsaved { ground } else { p.bg_deep };
    let settled = row.reviewed && !unsaved && !warns && !bad;
    let head = div()
        .flex()
        .items_start()
        .gap(px(8.))
        .min_w_0()
        .child(
            text(number.to_string())
                .style(Type::KEY)
                .size(12.)
                .color(p.fg_subtle),
        )
        .child(div().flex_1().min_w_0().child(parts::marked(
            &row.source,
            Type::NOTE,
            p.fg_muted,
            cx,
        )))
        .children(over.map(|over| moru_ui::pill(over.words.clone(), over.mood)))
        .when(settled, |head| head.child(icon(Icon::Check, 14., p.ok)));
    let color = parts::mood(row.status).color(p);
    let against = match over.is_some() || row.messages.is_empty() {
        true => Vec::new(),
        false => {
            let why = parts::against(row, cx).into_iter();
            let mut why: Vec<_> = why
                .map(|why| {
                    text(why)
                        .style(Type::NOTE)
                        .wrap()
                        .color(color)
                        .into_any_element()
                })
                .collect();
            if screen.typed.focused(window, cx) == Some(ix) {
                why.extend(raw("line-why", &row.messages.join("\n").into(), screen, cx));
            }
            why
        }
    };
    let refused = screen
        .refused
        .as_ref()
        .filter(|refused| refused.id == row.id);
    let refused = refused.map(|refused| {
        parts::strip(
            Mood::Danger,
            Icon::Alert,
            parts::refusals(refused, &row.source, cx),
            cx,
        )
    });
    let p = cx.colors();
    let undrawn = undrawn.map(|why| {
        div()
            .flex()
            .items_start()
            .gap(px(6.))
            .child(
                div()
                    .flex_none()
                    .mt(px(2.))
                    .child(icon(Icon::Alert, 13., p.warn)),
            )
            .child(text(why).style(Type::NOTE).wrap().color(p.fg_2))
    });
    let wants = matches!(row.status, RowStatus::Failed | RowStatus::Warning);
    let mut actions = Vec::new();
    if unsaved {
        actions.push(
            button(("apply", ix), say::APPLY_ONE.say(cx))
                .small()
                .primary()
                .icon(Icon::Check)
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| review.save_written(&[ix], cx))),
        );
        actions.push(
            button(("drop", ix), say::DROP_EDITS.say(cx))
                .small()
                .ghost()
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| review.drop_written(&[ix], cx))),
        );
    } else if wants || over.is_some() || undrawn.is_some() {
        let (id, source) = (row.id.clone(), row.source.clone());
        if row.text.as_ref() != Some(&source) {
            let id = id.clone();
            actions.push(
                button(("source", ix), say::KEEP_SOURCE.say(cx))
                    .small()
                    .ghost()
                    .disabled(busy)
                    .on_click(cx.listener(move |review, _, _, cx| {
                        review.save(vec![(id.clone(), source.clone())], cx)
                    })),
            );
        }
        if wants {
            actions.push(
                button(("again", ix), say::RETRANSLATE.say(cx))
                    .small()
                    .ghost()
                    .icon(Icon::Refresh)
                    .disabled(busy)
                    .on_click(cx.listener(move |review, _, _, cx| {
                        review.retranslate(vec![id.clone()], cx)
                    })),
            );
        }
    }
    let price = parts::price(review, std::slice::from_ref(&row.id), cx);
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(ground)
        .border_1()
        .border_color(edge)
        .child(head)
        .child(field)
        .children(undrawn)
        .children(against)
        .children(refused)
        .when(!actions.is_empty(), |line| {
            line.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .children(actions)
                    .children(price),
            )
        })
        .into_any_element()
}

/// What saves all that was written into lines that stand together, or drops it.
pub fn save_all(rows: Vec<Ix>, review: &Review, cx: &mut Cx) -> gpui::Div {
    let busy = review.busy.is_some();
    let words = match rows.len() {
        1 => say::APPLY_ONE.say(cx),
        number => counted(say::APPLY_LINES, "n", number, cx),
    };
    let first = rows.first().copied().unwrap_or_default();
    let dropped = rows.clone();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .child(
            button(("drop-all", first), say::DROP_EDITS.say(cx))
                .small()
                .ghost()
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| review.drop_written(&dropped, cx))),
        )
        .child(
            button(("apply-all", first), words)
                .small()
                .primary()
                .icon(Icon::Check)
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| review.save_written(&rows, cx))),
        )
}
