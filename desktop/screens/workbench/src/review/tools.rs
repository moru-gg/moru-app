//! What is done to many lines at once: finding and replacing, a term, one spelling for a name, translating again. All
//! of it is looked at before it is saved.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::SystemTime,
};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, IntoElement, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task, Window, accesskit::Role,
    div, prelude::FluentBuilder, px,
};
use moru_frame::{Word, words as common};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Mood, Touch, Type, button, checkbox, icon_button, plate,
    pressable, rows, scroll, select, side, sides, spinner, text,
};

use super::{
    AT_ONCE, Cx, Reviewing,
    index::{Ix, Sheet},
    names::Name,
    parts::{self, Diff},
    text::{against, reasons, shown},
    words as say,
};
use crate::{
    data::{
        Act,
        review::{
            Change, Draft, Refused, Retranslating, Review, Row, RowId, RowStatus, Term, Tool,
        },
    },
    figures::{self, count},
    words::counted,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Replace,
    Term,
    Unify,
    Again,
}

/// How often the words looked for are there, and the first lines they are in.
#[derive(Default)]
struct Matches {
    count: usize,
    first: Vec<Ix>,
}

/// How many of what was prepared are shown at first, and with each press more.
const FEW: usize = 12;
const MORE: usize = 20;

pub struct Tools {
    pub kind: Option<Doing>,
    pub draft: Option<Arc<Draft>>,
    /// What of it is to be saved.
    taken: HashSet<RowId>,
    changes: usize,
    failures: usize,
    /// It is being saved, and the tool is done with that.
    saving: bool,
    pub find: Entity<Field>,
    pub with: Entity<Field>,
    terms: Entity<Field>,
    pub term: Option<Term>,
    only_chosen: bool,
    /// The spelling each name gets; `None` lets it be. Without a word about it, the most frequent.
    picks: HashMap<SharedString, Option<SharedString>>,
    matches: Matches,
    matching: Option<Task<()>>,
    scroll: ScrollHandle,
}

impl Tools {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let mut field = |id: &'static str, word: Word, cx: &mut Cx| {
            let hint = word.say(cx);
            cx.new(|cx| Field::new(id, hint, window, cx))
        };
        let find = field("find", say::FIND, cx);
        let with = field("replace-with", say::REPLACE, cx);
        let terms = field("find-term", say::FIND_TERM, cx);
        for field in [&find, &with] {
            cx.subscribe(field, |review, _, event: &FieldEvent, cx| match event {
                FieldEvent::Changed => {
                    review.drop_draft(cx);
                    review.count_matches(cx);
                }
                FieldEvent::Submitted => review.prepare_tool(cx),
            })
            .detach();
        }
        cx.subscribe(&terms, |review, _, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                review.tools.term = None;
                review.drop_draft(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            kind: None,
            draft: None,
            taken: HashSet::new(),
            changes: FEW,
            failures: FEW,
            saving: false,
            find,
            with,
            terms,
            term: None,
            only_chosen: false,
            picks: HashMap::new(),
            matches: Matches::default(),
            matching: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn is_retranslating(&self) -> bool {
        self.kind == Some(Doing::Again)
    }

    pub fn follow_choice(&mut self, any: bool) {
        self.only_chosen &= any;
        if !any && self.is_retranslating() {
            self.kind = None
        }
    }

    /// Takes in what was prepared. What a person has put aside stays aside.
    pub fn follow(&mut self, review: &Review) {
        let same = match (&self.draft, &review.draft) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (None, None) => true,
            _ => false,
        };
        if same {
            self.saving &= review.draft.is_some();
            return;
        }
        let before = std::mem::replace(&mut self.draft, review.draft.clone());
        let Some(draft) = &self.draft else {
            self.taken.clear();
            if std::mem::take(&mut self.saving) {
                self.kind = None
            }
            return;
        };
        let known: HashMap<&RowId, &Change> = before
            .iter()
            .flat_map(|draft| &draft.changes)
            .map(|change| (&change.id, change))
            .collect();
        self.taken = draft
            .changes
            .iter()
            .filter(|change| match known.get(&change.id) {
                Some(known) if known.after == change.after => self.taken.contains(&change.id),
                _ => !change.is_blocked(),
            })
            .map(|change| change.id.clone())
            .collect();
        (self.changes, self.failures) = (FEW, FEW);
        self.saving = false;
    }

    /// The spelling a name gets.
    fn pick<'a>(&'a self, name: &'a Name) -> Option<&'a SharedString> {
        match self.picks.get(&name.source) {
            Some(pick) => pick.as_ref(),
            None => name.variants.first().map(|known| &known.head),
        }
    }

    fn unified(&self, lines: &Sheet) -> Vec<(RowId, SharedString)> {
        let names = lines.uneven.iter();
        names
            .filter_map(|name| Some(name.unified(self.pick(name)?, &lines.review.rows)))
            .flatten()
            .collect()
    }
}

/// How often `find` is in the translations of these lines, or of all.
fn matches(lines: &Sheet, of: Option<&[Ix]>, find: &str) -> Matches {
    let mut found = Matches::default();
    let mut look = |ix: Ix| {
        let Some(text) = &lines.row(ix).text else {
            return;
        };
        let here = text.matches(find).count();
        if here > 0 && found.first.len() < 3 {
            found.first.push(ix)
        }
        found.count += here;
    };
    match of {
        Some(rows) => rows.iter().copied().for_each(&mut look),
        None => (0..lines.review.rows.len() as Ix).for_each(look),
    }
    found
}

impl Reviewing {
    pub(super) fn prepare(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.refused = None;
        self.act(Act::Prepare(tool), cx)
    }

    pub(super) fn drop_draft(&mut self, cx: &mut Context<Self>) {
        if self.tools.draft.is_some() {
            self.act(Act::DropDraft, cx)
        }
    }

    pub(super) fn close_tool(&mut self, cx: &mut Context<Self>) {
        self.tools.kind = None;
        self.drop_draft(cx);
        self.ask(cx);
        cx.notify();
    }

    pub(super) fn turn_tool(&mut self, tool: Doing, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_draft(cx);
        self.going = false;
        if self.tools.kind == Some(tool) {
            return self.close_tool(cx);
        }
        self.tools.kind = Some(tool);
        self.tools.only_chosen = !self.table.chosen.is_empty();
        self.tools.term = None;
        for field in [&self.tools.find, &self.tools.with, &self.tools.terms] {
            field.update(cx, |field, cx| field.set_words("", cx));
        }
        self.tools.matches = Matches::default();
        let first = match tool {
            Doing::Replace => Some(&self.tools.find),
            Doing::Term => Some(&self.tools.terms),
            Doing::Unify | Doing::Again => None,
        };
        if let Some(field) = first {
            window.focus(&field.focus_handle(cx), cx)
        }
        self.ask(cx);
        cx.notify();
    }

    fn only_chosen(&mut self, only: bool, cx: &mut Context<Self>) {
        self.tools.only_chosen = only;
        self.drop_draft(cx);
        self.count_matches(cx);
        cx.notify();
    }

    fn count_matches(&mut self, cx: &mut Context<Self>) {
        let (find, with) = (
            self.tools.find.read(cx).words().to_owned(),
            self.tools.with.read(cx).words().to_owned(),
        );
        self.tools.matching = None;
        cx.notify();
        let lines = self.lines.clone();
        let Some(lines) = lines.filter(|_| !find.is_empty() && find != with) else {
            self.tools.matches = Matches::default();
            return;
        };
        let of = self.tools.only_chosen.then(|| self.chosen());
        if lines.review.rows.len() <= AT_ONCE {
            self.tools.matches = matches(&lines, of.as_deref(), &find);
            return;
        }
        let work = cx
            .background_executor()
            .spawn(async move { matches(&lines, of.as_deref(), &find) });
        self.tools.matching = Some(cx.spawn(async move |review, cx| {
            let found = work.await;
            review
                .update(cx, |review, cx| {
                    review.tools.matches = found;
                    cx.notify();
                })
                .ok();
        }));
    }

    /// Whether what the tool needs is there.
    fn is_set(&self, cx: &App) -> bool {
        let tools = &self.tools;
        let find = tools.find.read(cx).words();
        match tools.kind {
            Some(Doing::Replace) => tools.matches.count > 0,
            Some(Doing::Term) => {
                let term = tools.term.as_ref();
                !find.is_empty() && term.is_some_and(|term| term.target != *find)
            }
            Some(Doing::Unify | Doing::Again) => true,
            None => false,
        }
    }

    pub(super) fn prepare_tool(&mut self, cx: &mut Context<Self>) {
        if self.is_busy(cx) || self.tools.draft.is_some() || !self.is_set(cx) {
            return;
        }
        let words = |field: &Entity<Field>| SharedString::from(field.read(cx).words().to_owned());
        let find = words(&self.tools.find);
        let rows = self.tools.only_chosen.then(|| self.chosen_ids());
        let tool = match (self.tools.kind, &self.tools.term, &self.lines) {
            (Some(Doing::Replace), ..) => Tool::Replace {
                with: words(&self.tools.with),
                find,
                rows,
            },
            (Some(Doing::Term), Some(term), _) => Tool::Term {
                term: term.clone(),
                find,
                rows,
            },
            (Some(Doing::Unify), _, Some(lines)) => Tool::Edit(self.tools.unified(lines)),
            _ => return,
        };
        self.prepare(tool, cx)
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.tools.draft else {
            return;
        };
        let taken = |change: &&Change| self.tools.taken.contains(&change.id);
        let rows: Vec<_> = draft
            .changes
            .iter()
            .filter(taken)
            .map(|change| change.id.clone())
            .collect();
        if !rows.is_empty() {
            self.tools.saving = true;
            self.table.chosen.clear();
            window.focus(&self.focus, cx);
            self.act(Act::Apply(rows), cx)
        }
    }

    fn take_change(&mut self, id: &RowId, cx: &mut Context<Self>) {
        if !self.tools.taken.remove(id) {
            self.tools.taken.insert(id.clone());
        }
        cx.notify();
    }
}

/// The tool that is open and what it prepared, no higher than `most` unless that is 0.
pub fn view(
    screen: &mut Reviewing,
    review: &Arc<Review>,
    lines: &Arc<Sheet>,
    most: f32,
    window: &mut Window,
    cx: &mut Cx,
) -> Option<AnyElement> {
    let content = match &screen.tools.draft {
        Some(draft) => {
            let mut parts = Vec::new();
            // While a term or a word is looked for, that stays in sight.
            if matches!(screen.tools.kind, Some(Doing::Replace | Doing::Term)) {
                parts.push(finding(screen, review, lines, cx).into_any_element());
            }
            parts.push(prepared(screen, review, lines, &draft.clone(), cx).into_any_element());
            parts
        }
        None => vec![match (screen.tools.kind?, &review.retranslating) {
            (Doing::Again, Some(run)) => running(run, window, cx).into_any_element(),
            (Doing::Again, None) => again(screen, review, cx).into_any_element(),
            (Doing::Replace | Doing::Term, _) => {
                finding(screen, review, lines, cx).into_any_element()
            }
            (Doing::Unify, _) => {
                return Some(unify(screen, review, lines, most, cx).into_any_element());
            }
        }],
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(16.))
        .py(px(12.))
        .children(content);
    let frame = plate(cx).flex().flex_col().flex_none();
    Some(match most > 0. {
        true => frame
            .max_h(px(most))
            .child(scroll("tool", &screen.tools.scroll).snug().child(body))
            .into_any_element(),
        false => frame.child(body).into_any_element(),
    })
}

fn fields() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(px(8.))
}

fn label(words: SharedString, cx: &App) -> impl IntoElement + use<> {
    text(words).style(Type::NOTE).color(cx.colors().fg_muted)
}

fn at_end(content: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .ml_auto()
        .child(content)
}

/// What to look for and what to put in its place, or a term of the glossary.
fn finding(
    screen: &Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let tools = &screen.tools;
    let busy = review.busy.is_some();
    let field = |word: Word, field: &Entity<Field>, cx: &App| {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(label(word.say(cx), cx))
            .child(div().w(px(150.)).child(field.clone()))
    };
    let is_term = tools.kind == Some(Doing::Term);
    let glossary = is_term.then(|| {
        let query = tools.terms.read(cx).words().trim().to_lowercase();
        let fits = |term: &&Term| {
            query.is_empty()
                || term.source.to_lowercase().contains(&query)
                || term.target.to_lowercase().contains(&query)
        };
        let found: Vec<Term> = review.terms.iter().filter(fits).take(60).cloned().collect();
        let line = fields().child(field(say::GLOSSARY, &tools.terms, cx));
        if found.is_empty() {
            return line.child(label(say::NO_TERMS.say(cx), cx));
        }
        let names = found.iter().map(|term| {
            let scope = match term.scope.is_empty() {
                true => String::new(),
                false => format!(" · {}", term.scope.join(", ")),
            };
            format!("{} → {}{scope}", term.source, term.target).into()
        });
        let at = tools.term.as_ref();
        let at = at.and_then(|at| found.iter().position(|term| term == at));
        let hint = say::PICK_TERM.say(cx);
        let names = names.collect();
        let view = cx.weak_entity();
        line.child(
            select("term", hint.clone(), names, at)
                .hint(hint)
                .disabled(busy)
                .on_choose(move |ix, _, cx| {
                    let term = found[ix].clone();
                    view.update(cx, |review, cx| {
                        review.tools.term = Some(term);
                        review.drop_draft(cx);
                        cx.notify();
                    })
                    .ok();
                }),
        )
    });
    let chosen = screen.table.chosen.len();
    let only = tools.only_chosen;
    let whole = side("in-all", say::EVERYWHERE.say(cx), !only, false)
        .on_click(cx.listener(|review, _, _, cx| review.only_chosen(false, cx)));
    let some = side("in-chosen", say::SELECTED.say(cx), only, false)
        .count(count(chosen))
        .on_click(cx.listener(|review, _, _, cx| {
            if !review.table.chosen.is_empty() {
                review.only_chosen(true, cx)
            }
        }));
    let scope = sides(vec![whole, some], cx);
    let p = cx.colors();
    let ready = !busy && screen.is_set(cx);
    let line = fields()
        .child(field(say::FIND, &tools.find, cx))
        .map(|line| match (&tools.term, is_term) {
            (_, false) => line.child(field(say::REPLACE, &tools.with, cx)),
            (Some(term), true) => line.child(
                text(format!("→ {}", term.target))
                    .style(Type::NOTE)
                    .semibold()
                    .color(p.ok),
            ),
            (None, true) => line,
        })
        .child(scope)
        .when(tools.draft.is_none(), |line| {
            let found = format!("{} {}", say::MATCHES.say(cx), count(tools.matches.count));
            let prepare = button("prepare", say::PREPARE.say(cx))
                .small()
                .disabled(!ready)
                .on_click(cx.listener(|review, _, _, cx| review.prepare_tool(cx)));
            line.child(
                at_end(div())
                    .when(!is_term, |end| {
                        end.child(
                            text(found)
                                .style(Type::NOTE)
                                .tabular()
                                .color(cx.colors().fg_muted),
                        )
                    })
                    .child(prepare),
            )
        });
    let examples = (tools.draft.is_none() && !is_term).then(|| {
        let find = tools.find.read(cx).words().to_owned();
        let with = tools.with.read(cx).words().to_owned();
        let first = tools.matches.first.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(first.into_iter().map(|ix| {
                let row = lines.row(ix);
                let before = row.text.clone().unwrap_or_default();
                let after = before.replace(&find, &with);
                example(
                    &row.id,
                    Diff {
                        before: Some(&before),
                        after: &after,
                        swap: Some((&find, &with)),
                        stacked: false,
                    },
                    cx,
                )
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(glossary)
        .child(line)
        .children(examples)
}

fn example(id: &RowId, diff: Diff, cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(parts::key_name(&id.name(), cx.colors().fg_muted))
        .child(parts::difference(diff, cx))
}

/// Before the chosen lines go out again: with what, and for how much.
fn again(screen: &Reviewing, review: &Review, cx: &mut Cx) -> impl IntoElement + use<> {
    let p = cx.colors();
    let rows = screen.chosen_ids();
    let busy = review.busy.is_some();
    let title = format!(
        "{} · {}",
        say::RETRANSLATE.say(cx),
        counted(say::ROWS, "n", rows.len(), cx)
    );
    let model = review.model.clone();
    let ready = !busy && model.is_some() && !rows.is_empty();
    fields()
        .child(text(title).style(Type::NOTE).semibold().tabular())
        .child(
            text(model.unwrap_or_else(|| say::NO_MODEL.say(cx)))
                .style(Type::NOTE)
                .color(p.fg_muted),
        )
        .children(parts::price(review, &rows, cx))
        .child(
            at_end(
                button("again", say::RETRANSLATE.say(cx))
                    .small()
                    .primary()
                    .busy(screen.going)
                    .disabled(!ready)
                    .on_click(
                        cx.listener(move |review, _, _, cx| review.retranslate(rows.clone(), cx)),
                    ),
            )
            .child(
                button("again-not", common::CLOSE.say(cx))
                    .small()
                    .ghost()
                    .disabled(busy)
                    .on_click(cx.listener(|review, _, _, cx| review.close_tool(cx))),
            ),
        )
}

/// While they are out.
fn running(run: &Retranslating, window: &mut Window, cx: &mut Cx) -> impl IntoElement + use<> {
    // The seconds go on by themselves.
    crate::parts::each_second(window, cx);
    let p = cx.colors();
    let rows = counted(say::ROWS, "n", run.rows, cx);
    let rows = match run.done {
        Some(done) => format!("{} / {rows}", count(done)),
        None => rows.to_string(),
    };
    let since = figures::clock(run.began, SystemTime::now());
    let (word, stopping) = match run.stopping {
        true => (say::STOPPING, true),
        false => (say::STOP, false),
    };
    fields()
        .child(spinner(13., p.fg_2, cx))
        .child(
            text(format!("{} · {rows}", say::RETRANSLATING.say(cx)))
                .style(Type::NOTE)
                .semibold()
                .tabular(),
        )
        .children(run.switched.as_ref().map(|model| switched(model, cx)))
        .child(
            at_end(
                text(format!("{} {since}", say::ELAPSED.say(cx)))
                    .style(Type::NOTE)
                    .tabular()
                    .color(p.fg_muted),
            )
            .child(
                button("again-stop", word.say(cx))
                    .small()
                    .icon(Icon::X)
                    .disabled(stopping)
                    .on_click(
                        cx.listener(|review, _, _, cx| review.act(Act::StopRetranslating, cx)),
                    ),
            ),
        )
}

/// Another model took over.
fn switched(model: &SharedString, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    div().pl(px(6.)).border_l_2().border_color(p.info).child(
        text(format!("{} · ", say::MODEL_SWITCHED.say(cx)))
            .style(Type::NOTE)
            .span(model.as_ref(), Some(600), None)
            .color(p.fg_2),
    )
}

/// Names that are spelled in more than one way, each with its spellings to choose from.
fn unify(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    most: f32,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let frame = plate(cx)
        .flex()
        .flex_col()
        .flex_none()
        .when(most > 0., |frame| frame.max_h(px(most)));
    if lines.uneven.is_empty() {
        return frame
            .px(px(16.))
            .py(px(12.))
            .child(label(say::NO_NAMES.say(cx), cx));
    }
    let edits = screen.tools.unified(lines).len();
    let busy = review.busy.is_some();
    let title = format!("{} · {}", say::UNIFY.say(cx), count(lines.uneven.len()));
    let head = fields()
        .flex_none()
        .px(px(16.))
        .py(px(9.))
        .child(text(title).style(Type::NOTE).semibold().tabular())
        .child(
            at_end(
                text(counted(say::ROWS, "n", edits, cx))
                    .style(Type::NOTE)
                    .tabular()
                    .color(p.fg_muted),
            )
            .child(
                button("prepare", say::PREPARE.say(cx))
                    .small()
                    .disabled(busy || edits == 0)
                    .on_click(cx.listener(|review, _, _, cx| review.prepare_tool(cx))),
            ),
        );
    let (view, count) = (cx.entity(), lines.uneven.len());
    let names = rows(
        "name",
        count,
        lines.review.reading,
        |_| px(43.),
        move |ix, window, cx| view.update(cx, |review, cx| name(review, ix, window, cx)),
    );
    frame
        .child(head)
        .child(scroll("names", &screen.tools.scroll).snug().child(names))
}

fn name(screen: &mut Reviewing, ix: usize, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let Some(lines) = screen.lines.clone() else {
        return div().into_any_element();
    };
    let Some(name) = lines.uneven.get(ix) else {
        return div().into_any_element();
    };
    let picked = screen.tools.pick(name).cloned();
    let p = cx.colors();
    let (line, fg, muted) = (p.line_soft, p.fg, p.fg_muted);
    let source = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .w(px(150.))
        .child(
            text(name.source.clone())
                .style(Type::NOTE)
                .semibold()
                .ellipsis()
                .color(fg),
        )
        .child(
            text(count(name.rows()))
                .style(Type::NOTE)
                .tabular()
                .color(muted),
        );
    let spellings = name
        .variants
        .iter()
        .map(|known| {
            (
                Some(known.head.clone()),
                known.head.clone(),
                Some(known.rows),
            )
        })
        .chain([(None, say::KEEP.say(cx), None)]);
    let options: Vec<_> = spellings
        .enumerate()
        .map(|(at, (head, words, rows))| {
            let id = SharedString::from(format!("spelling-{ix}-{at}"));
            let touch = Touch::on(id.clone(), window, cx);
            let on = head == picked;
            let p = cx.colors();
            let (ground, edge, color) = match on {
                true => (p.cream_soft, p.cream, p.fg),
                false => (touch.shade(p.surface, p.surface_2), p.line, p.fg_2),
            };
            let of = name.source.clone();
            pressable(id, words.clone(), &touch, cx)
                .role(Role::RadioButton)
                .aria_selected(on)
                .relative()
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(30.))
                .px(px(10.))
                .rounded(px(6.))
                .bg(ground)
                .border_1()
                .border_color(edge)
                .on_click(cx.listener(move |review, _, _, cx| {
                    review.tools.picks.insert(of.clone(), head.clone());
                    cx.notify();
                }))
                .child(text(words).style(Type::NOTE).color(color))
                .children(rows.map(|rows| {
                    text(count(rows))
                        .style(Type::TINY)
                        .tabular()
                        .color(p.fg_muted)
                }))
                .children(touch.ring(6., cx))
        })
        .collect();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .px(px(16.))
        .py(px(6.))
        .border_t_1()
        .border_color(line)
        .child(source)
        .children(options)
        .into_any_element()
}

/// What was prepared, to be looked at: what can't be saved last.
fn prepared(
    screen: &Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    draft: &Draft,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let (danger, muted) = (p.danger, p.fg_muted);
    let busy = review.busy.is_some();
    let tools = &screen.tools;
    let blocked = draft
        .changes
        .iter()
        .filter(|change| change.is_blocked())
        .count();
    let title = match draft.changes.len() {
        0 => say::PREVIEW.say(cx).to_string(),
        number => format!(
            "{} · {}",
            say::PREVIEW.say(cx),
            counted(say::ROWS, "n", number, cx)
        ),
    };
    let taken = tools.taken.len();
    let close = icon_button("draft-close", Icon::X, common::CLOSE.say(cx))
        .small()
        .disabled(busy)
        .on_click(cx.listener(|review, _, window, cx| {
            review.drop_draft(cx);
            window.focus(&review.focus, cx);
        }));
    let head = fields()
        .child(text(title).style(Type::SMALL).bold().tabular())
        .when(blocked > 0, |head| {
            head.child(
                text(format!("{} {}", say::BLOCKED.say(cx), count(blocked)))
                    .style(Type::NOTE)
                    .tabular()
                    .color(danger),
            )
        })
        .children(draft.switched.as_ref().map(|model| switched(model, cx)))
        .child(
            at_end(div())
                .when(taken > 0, |end| {
                    end.child(
                        button(
                            "draft-apply",
                            format!("{} · {}", say::APPLY.say(cx), count(taken)),
                        )
                        .small()
                        .primary()
                        .tabular()
                        .icon(Icon::Check)
                        .disabled(busy)
                        .on_click(cx.listener(|review, _, window, cx| review.apply(window, cx))),
                    )
                })
                .child(close),
        );

    let keepable: Vec<RowId> = draft
        .failures
        .iter()
        .filter(|failure| {
            lines
                .find(&failure.id)
                .is_some_and(|ix| is_unusable(lines.row(ix)))
        })
        .map(|failure| failure.id.clone())
        .collect();
    let failures = (!draft.failures.is_empty()).then(|| {
        let number = draft.failures.len();
        let more = number.saturating_sub(tools.failures);
        let all = (keepable.len() > 1).then(|| {
            let rows = keepable.clone();
            let words = format!("{} · {}", say::KEEP_SOURCE.say(cx), count(rows.len()));
            button("keep-all", words)
                .small()
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| review.keep_sources(&rows, cx)))
        });
        let title = text(format!("{} · {}", say::NOT_RENEWED.say(cx), count(number)))
            .style(Type::NOTE)
            .semibold()
            .tabular()
            .color(danger);
        let shown = draft.failures.iter().take(tools.failures).enumerate();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(fields().child(title).children(all))
            .children(shown.map(|(at, failure)| {
                let row = lines.find(&failure.id);
                failed(at, failure, row.map(|ix| (ix, lines.row(ix))), busy, cx)
            }))
            .when(more > 0, |list| {
                list.child(more_button("more-failures", more, cx).on_click(cx.listener(
                    |review, _, _, cx| {
                        review.tools.failures += MORE;
                        cx.notify();
                    },
                )))
            })
    });

    let find = tools.find.read(cx).words().to_owned();
    let with = match (&tools.term, tools.kind) {
        (Some(term), Some(Doing::Term)) => term.target.to_string(),
        _ => tools.with.read(cx).words().to_owned(),
    };
    let swaps = matches!(tools.kind, Some(Doing::Replace | Doing::Term));
    let more = draft.changes.len().saturating_sub(tools.changes);
    let (free, stuck): (Vec<_>, Vec<_>) = draft
        .changes
        .iter()
        .partition(|change| !change.is_blocked());
    let shown = free
        .into_iter()
        .chain(stuck)
        .take(tools.changes)
        .enumerate();
    let changes: Vec<_> = shown
        .map(|(at, change)| {
            let row = lines.find(&change.id).map(|ix| lines.row(ix));
            let swap = swaps.then_some((find.as_str(), with.as_str()));
            changed(
                at,
                change,
                row,
                swap,
                tools.taken.contains(&change.id),
                busy,
                cx,
            )
        })
        .collect();
    let nothing = (draft.changes.is_empty() && draft.failures.is_empty())
        .then(|| text(say::NO_CHANGES.say(cx)).style(Type::NOTE).color(muted));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(head)
        .children(failures)
        .children(changes)
        .when(more > 0, |list| {
            list.child(more_button("more-changes", more, cx).on_click(cx.listener(
                |review, _, _, cx| {
                    review.tools.changes += MORE;
                    cx.notify();
                },
            )))
        })
        .children(nothing)
}

/// Keeping the source only means something for a line without a translation that can be used.
fn is_unusable(row: &Row) -> bool {
    row.status == RowStatus::Failed || row.text.is_none()
}

fn more_button(id: &'static str, more: usize, cx: &App) -> moru_ui::Button {
    button(id, format!("{} · {}", say::MORE.say(cx), count(more)))
        .small()
        .ghost()
}

fn changed(
    at: usize,
    change: &Change,
    row: Option<&Row>,
    swap: Option<(&str, &str)>,
    taken: bool,
    busy: bool,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let blocked = change.is_blocked();
    let id = change.id.clone();
    let pick = checkbox(("take", at), change.id.key.clone(), taken);
    let pick = match blocked || busy {
        true => div().flex_none().opacity(0.48).child(pick.still()),
        false => div()
            .flex_none()
            .child(pick.on_click(cx.listener(move |review, _, _, cx| review.take_change(&id, cx)))),
    };
    let p = cx.colors();
    let source = row.map(|row| row.source.clone()).unwrap_or_default();
    // What was saved with the model's tokens in it is shown as the list shows it.
    let before = match row {
        Some(row) if row.text == change.before => shown(row),
        _ => change.before.clone(),
    };
    let why = against(change);
    let (word, mood) = match blocked {
        true => (say::NOT_SAVED, Mood::Danger),
        false => (say::WARNING, Mood::Warn),
    };
    let color = mood.color(p);
    let why = match why.is_empty() {
        true => Vec::new(),
        false => reasons(&why, &source, word.say(cx), cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(pick)
                .child(parts::key_name(&change.id.name(), p.fg_muted)),
        )
        .child(parts::difference(
            Diff {
                before: before.as_deref(),
                after: &change.after,
                swap,
                stacked: false,
            },
            cx,
        ))
        .children(
            why.into_iter()
                .map(|why| text(why).style(Type::NOTE).wrap().color(color)),
        )
}

/// A line that has no new translation, and what to do about it instead.
fn failed(
    at: usize,
    failure: &Refused,
    row: Option<(Ix, &Row)>,
    busy: bool,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let (muted, faint, danger) = (p.fg_muted, p.fg_2, p.danger);
    let source = row.map(|(_, row)| row.source.clone()).unwrap_or_default();
    let why = reasons(&failure.messages, &source, say::NOT_RENEWED.say(cx), cx);
    let words = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(3.))
        .min_w_0()
        .child(parts::key_name(&failure.id.name(), muted))
        .when(!source.is_empty(), |words| {
            words.child(parts::marked(&source, Type::NOTE, faint, cx))
        })
        .children(
            why.into_iter()
                .map(|why| text(why).style(Type::NOTE).wrap().color(danger)),
        );
    let actions = row.map(|(ix, row)| {
        let id = failure.id.clone();
        let keep = is_unusable(row).then(|| {
            button(("keep", at), say::KEEP_SOURCE.say(cx))
                .small()
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| {
                    review.keep_sources(std::slice::from_ref(&id), cx)
                }))
        });
        fields().flex_none().children(keep).child(
            button(("type", at), say::TYPE_IT.say(cx))
                .small()
                .disabled(busy)
                .on_click(
                    cx.listener(move |review, _, window, cx| review.open_row(ix, window, cx)),
                ),
        )
    });
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .child(words)
        .children(actions)
}

impl Reviewing {
    /// The game shows the source of these, as the person decided.
    fn keep_sources(&mut self, rows: &[RowId], cx: &mut Context<Self>) {
        let Some(lines) = &self.lines else { return };
        let source = |id: &RowId| {
            let row = lines.row(lines.find(id)?);
            Some((id.clone(), row.source.clone()))
        };
        let edits = rows.iter().filter_map(source).collect();
        self.prepare(Tool::Edit(edits), cx)
    }
}
