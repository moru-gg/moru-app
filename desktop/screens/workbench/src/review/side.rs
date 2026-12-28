//! What helps beside the lines: the terms that are in one, what the job's reviewers put right, and what was changed.

use std::{collections::HashSet, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, prelude::FluentBuilder, px,
};
use moru_frame::{Word, words as common};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Mood, Touch, Type, button, icon, icon_button, pill, pressable,
    rows, scroll, text,
};

use super::{
    Cx, Reviewing, View,
    index::{Ix, Sheet},
    parts::{self, Diff},
    text::shown,
    words as say,
};
use crate::{
    data::{
        Act, Fault,
        review::{Batch, Review, Term},
    },
    figures::count,
    words::{counted, reason_of_fix},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    Terms,
    Fixes,
    History,
}

/// Which terms are in the line that is looked at, and the first of the others.
struct Found {
    of: (Option<Ix>, String, Arc<[Term]>),
    here: Vec<usize>,
    others: Vec<usize>,
}

/// So many of the other terms are shown. Who wants another one looks for it.
const OTHERS: usize = 60;

pub struct Side {
    shows: Shows,
    /// It stands open over the page.
    pub open: bool,
    search: Entity<Field>,
    found: Option<Found>,
    folded: HashSet<Fault>,
    scroll: ScrollHandle,
}

impl Side {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let hint = say::FIND_TERM.say(cx);
        let search = cx.new(|cx| Field::new("side-terms", hint, window, cx).search());
        cx.subscribe(&search, |_, _, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                cx.notify()
            }
        })
        .detach();
        Self {
            shows: Shows::Terms,
            open: false,
            search,
            found: None,
            folded: HashSet::new(),
            scroll: ScrollHandle::new(),
        }
    }
}

/// The terms a line has, and others that have the words looked for.
fn find(terms: &[Term], source: Option<&str>, query: &str) -> (Vec<usize>, Vec<usize>) {
    let source = source.map(str::to_lowercase);
    let query = query.trim().to_lowercase();
    let (mut here, mut others) = (Vec::new(), Vec::new());
    for (ix, term) in terms.iter().enumerate() {
        let name = term.source.to_lowercase();
        if !query.is_empty()
            && !name.contains(&query)
            && !term.target.to_lowercase().contains(&query)
        {
            continue;
        }
        match &source {
            Some(source) if source.contains(&name) => here.push(ix),
            _ if others.len() < OTHERS => others.push(ix),
            _ => {}
        }
    }
    (here, others)
}

impl Reviewing {
    pub(super) fn show_beside(&mut self, shows: Shows, cx: &mut Context<Self>) {
        self.side.shows = shows;
        self.side.scroll.set_offset(Default::default());
        cx.notify();
    }

    pub(super) fn open_side(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.side.open = open;
        let to = match open {
            true => self.side.search.focus_handle(cx),
            false => self.focus.clone(),
        };
        window.focus(&to, cx);
        cx.notify();
    }

    /// Finds the terms of the line in view, once for each line.
    fn follow_terms(&mut self, review: &Review, lines: &Sheet, cx: &App) {
        let row = match self.view {
            View::One => self.one.row,
            _ => self.table.row(),
        };
        let query = self.side.search.read(cx).words();
        let same = self.side.found.as_ref().is_some_and(|found| {
            let (of, words, terms) = &found.of;
            *of == row && words == query && Arc::ptr_eq(terms, &review.terms)
        });
        if !same {
            let source = row.map(|row| lines.row(row).source.clone());
            let (here, others) = find(&review.terms, source.as_deref(), query);
            self.side.found = Some(Found {
                of: (row, query.to_owned(), review.terms.clone()),
                here,
                others,
            });
        }
    }
}

/// The tabs and what is under the one that is on, in a drawer.
pub fn body(
    screen: &mut Reviewing,
    review: &Arc<Review>,
    lines: &Arc<Sheet>,
    window: &mut Window,
    cx: &mut Cx,
) -> gpui::Div {
    let shows = screen.side.shows;
    let fixes: usize = lines.corrected.iter().map(|(_, rows)| rows.len()).sum();
    let tabs = [
        (
            Shows::Terms,
            "side-terms-tab",
            say::TERMS,
            None,
            review.terms.len(),
        ),
        (Shows::Fixes, "side-fixes-tab", say::FIXES, None, fixes),
        (
            Shows::History,
            "side-history-tab",
            say::HISTORY,
            Some(Icon::History),
            review.batches.len(),
        ),
    ];
    let mut row = Vec::new();
    for (of, id, word, mark, number) in tabs {
        row.push(
            tab(id, word, mark, number, shows == of, window, cx)
                .on_click(cx.listener(move |review, _, _, cx| review.show_beside(of, cx))),
        );
    }
    let close = div().flex().items_center().px(px(6.)).child(
        icon_button("side-close", Icon::X, common::CLOSE.say(cx))
            .small()
            .on_click(cx.listener(|review, _, window, cx| review.open_side(false, window, cx))),
    );
    let p = cx.colors();
    let head = div()
        .id("side-tabs")
        .role(Role::TabList)
        .flex()
        .flex_none()
        .bg(p.bg_deep)
        .border_b_1()
        .border_color(p.line_soft)
        .children(row)
        .child(close);
    let content = match shows {
        Shows::Terms => terms(screen, review, lines, cx),
        Shows::Fixes => fixes_of(screen, lines, cx),
        Shows::History => history(review, cx),
    };
    let body = scroll("side", &screen.side.scroll).snug().child(content);
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .max_h_full()
        .child(head)
        .child(body)
}

fn tab(
    id: &'static str,
    word: Word,
    mark: Option<Icon>,
    number: usize,
    on: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> gpui::Stateful<gpui::Div> {
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    let color = if on {
        p.fg
    } else {
        touch.shade(p.fg_muted, p.fg)
    };
    let name = word.say(cx);
    pressable(id, name.clone(), &touch, cx)
        .role(Role::Tab)
        .aria_selected(on)
        .relative()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .h(px(38.))
        .px(px(8.))
        .when(on, |tab| {
            tab.bg(p.surface).child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(-1.))
                    .h(px(2.))
                    .bg(p.cream),
            )
        })
        .children(mark.map(|mark| icon(mark, 14., color)))
        .child(text(name).style(Type::NOTE).semibold().color(color))
        .when(number > 0, |tab| {
            tab.child(
                text(count(number))
                    .style(Type::NOTE)
                    .semibold()
                    .tabular()
                    .color(p.fg_subtle),
            )
        })
        .children(touch.ring(4., cx))
}

fn quiet(words: SharedString, cx: &App) -> AnyElement {
    text(words)
        .size(12.5)
        .color(cx.colors().fg_muted)
        .into_any_element()
}

fn stack(gap: f32) -> gpui::Div {
    div().flex().flex_col().gap(px(gap)).p(px(12.))
}

/// Names with one translation each: those of the line first.
fn terms(screen: &mut Reviewing, review: &Review, lines: &Sheet, cx: &mut Cx) -> AnyElement {
    if review.terms.is_empty() {
        return stack(0.)
            .child(quiet(say::NO_TERMS.say(cx), cx))
            .into_any_element();
    }
    screen.follow_terms(review, lines, cx);
    let Some(found) = &screen.side.found else {
        return div().into_any_element();
    };
    let p = cx.colors();
    let list = |title: Word, terms: &[usize]| {
        if terms.is_empty() {
            return None;
        }
        let rows = terms.iter().enumerate().map(|(ix, term)| {
            let term = &review.terms[*term];
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(10.))
                .px(px(11.))
                .py(px(7.))
                .when(ix > 0, |row| row.border_t_1().border_color(p.line_soft))
                .child(
                    text(term.source.clone())
                        .style(Type::NOTE)
                        .semibold()
                        .wrap()
                        .color(p.fg),
                )
                .child(
                    text(term.target.clone())
                        .style(Type::NOTE)
                        .wrap()
                        .end()
                        .color(p.cream),
                )
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    text(title.say(cx))
                        .style(Type::NOTE)
                        .semibold()
                        .color(p.fg_muted),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.line_soft)
                        .children(rows),
                ),
        )
    };
    let (here, others) = (
        list(say::MATCHED_TERMS, &found.here),
        list(say::GLOSSARY, &found.others),
    );
    let none = (here.is_none() && others.is_none()).then(|| quiet(say::NO_TERMS.say(cx), cx));
    stack(12.)
        .child(screen.side.search.clone())
        .children(here)
        .children(others)
        .children(none)
        .into_any_element()
}

/// One line of the reviewers' work: the head of a kind, or a line under it.
#[derive(Clone, Copy)]
enum Item {
    Fault(usize),
    Row(usize, Ix),
}

/// What the job's reviewers put right, by what was wrong with it.
fn fixes_of(screen: &mut Reviewing, lines: &Arc<Sheet>, cx: &mut Cx) -> AnyElement {
    if lines.corrected.is_empty() {
        return stack(0.)
            .child(quiet(say::NO_FIXES.say(cx), cx))
            .into_any_element();
    }
    let folded = &screen.side.folded;
    let mut items = Vec::new();
    for (ix, (fault, rows)) in lines.corrected.iter().enumerate() {
        items.push(Item::Fault(ix));
        if !folded.contains(fault) {
            items.extend(rows.iter().map(|row| Item::Row(ix, *row)));
        }
    }
    let (view, of) = (cx.entity(), lines.clone());
    let count = items.len();
    let high = {
        let items = items.clone();
        move |ix: usize| match items[ix] {
            Item::Fault(_) => px(35.),
            Item::Row(..) => px(104.),
        }
    };
    let build = move |ix: usize, window: &mut Window, cx: &mut App| {
        view.update(cx, |review, cx| match items[ix] {
            Item::Fault(fault) => fault_head(review, &of, fault, ix, window, cx),
            Item::Row(fault, row) => fixed(&of, fault, row, window, cx),
        })
    };
    // Folding and other lines both change how many there are.
    let order = lines.review.revision.wrapping_mul(1 << 20) + count as u64;
    rows("fix", count, order, high, build).into_any_element()
}

fn fault_head(
    screen: &mut Reviewing,
    lines: &Sheet,
    ix: usize,
    at: usize,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let (fault, rows) = &lines.corrected[ix];
    let fault = *fault;
    let open = !screen.side.folded.contains(&fault);
    let id = SharedString::from(format!("fault-{ix}"));
    let touch = Touch::on(id.clone(), window, cx);
    let p = cx.colors();
    let name = say::fault(fault).say(cx);
    let mark = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    pressable(id, name.clone(), &touch, cx)
        .aria_expanded(open)
        .relative()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(35.))
        .px(px(12.))
        .bg(touch.shade(p.surface, p.surface_2))
        .when(at > 0, |head| head.border_t_1())
        .border_color(p.line_soft)
        .on_click(cx.listener(move |review, _, _, cx| {
            if !review.side.folded.remove(&fault) {
                review.side.folded.insert(fault);
            }
            cx.notify();
        }))
        .child(icon(mark, 14., p.fg_muted))
        .child(text(name).style(Type::NOTE).semibold().color(p.fg))
        .child(
            text(count(rows.len()))
                .style(Type::NOTE)
                .tabular()
                .color(p.fg_muted),
        )
        .children(touch.ring(4., cx))
        .into_any_element()
}

/// How a line was and how it is, which opens it in the table.
fn fixed(lines: &Sheet, fault: usize, ix: Ix, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let row = lines.row(ix);
    let Some(fix) = &row.corrected else {
        return div().into_any_element();
    };
    let id = SharedString::from(format!("fixed-{ix}"));
    let touch = Touch::on(id.clone(), window, cx);
    let p = cx.colors();
    let key = touch.shade(p.fg_muted, p.fg);
    let (line, ground, said) = (p.line_soft, touch.shade(p.surface, p.surface_2), p.fg_2);
    let kind = say::fault(lines.corrected[fault].0).say(cx);
    let why = reason_of_fix(fix, &kind);
    let after = shown(row).unwrap_or_default();
    pressable(id, row.id.key.clone(), &touch, cx)
        .relative()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(12.))
        .py(px(8.))
        .bg(ground)
        .border_t_1()
        .border_color(line)
        .on_click(cx.listener(move |review, _, window, cx| {
            review.side.open = false;
            review.open_row(ix, window, cx)
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(parts::key_name(&row.id.name(), key))
                .child(icon(Icon::Pencil, 13., key)),
        )
        .child(parts::difference(
            Diff {
                before: fix.before.as_deref(),
                after: &after,
                swap: None,
                stacked: true,
            },
            cx,
        ))
        .children(why.map(|why| text(why).style(Type::NOTE).wrap().color(said)))
        .children(touch.ring(4., cx))
        .into_any_element()
}

/// What was changed so far, the last first, each to be taken back.
fn history(review: &Review, cx: &mut Cx) -> AnyElement {
    if review.batches.is_empty() {
        return stack(0.)
            .child(quiet(say::NO_HISTORY.say(cx), cx))
            .into_any_element();
    }
    let busy = review.busy.is_some();
    let batches: Vec<Batch> = review.batches.iter().rev().cloned().collect();
    let line = |batch: Batch, cx: &mut Cx| {
        let p = cx.colors();
        let (fg, deep, edge) = (p.fg, p.bg_deep, p.line_soft);
        let about = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                text(format!("#{}", count(batch.id as usize)))
                    .style(Type::NOTE)
                    .bold()
                    .tabular()
                    .color(fg),
            )
            .child(
                text(counted(say::ROWS, "n", batch.rows, cx))
                    .size(12.5)
                    .tabular()
                    .color(p.fg_muted),
            );
        let id = batch.id;
        let end = match batch.undone {
            true => pill(say::UNDONE.say(cx), Mood::Plain).into_any_element(),
            false => button(("undo", id as usize), common::UNDO.say(cx))
                .small()
                .icon(Icon::Undo)
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| {
                    review.close_tool(cx);
                    review.act(Act::UndoBatch(id), cx)
                }))
                .into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .min_h(px(46.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(10.))
            .bg(deep)
            .border_1()
            .border_color(edge)
            .child(about)
            .child(end)
    };
    let lines: Vec<_> = batches.into_iter().map(|batch| line(batch, cx)).collect();
    stack(8.).children(lines).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terms_of_a_line_come_first() {
        let term = |source: &'static str, target: &'static str| Term {
            source: source.into(),
            target: target.into(),
            scope: Vec::new(),
        };
        let terms = [
            term("Arcane Table", "비전 탁자"),
            term("Ember Core", "잔불 코어"),
            term("Pale Blade", "창백한 검"),
        ];
        let source = Some("Bring the EMBER CORE to the Pale Blade");
        assert_eq!(find(&terms, source, ""), (vec![1, 2], vec![0]));
        assert_eq!(find(&terms, source, "검"), (vec![2], vec![]));
        assert_eq!(find(&terms, None, "a"), (vec![], vec![0, 2]));
    }
}
