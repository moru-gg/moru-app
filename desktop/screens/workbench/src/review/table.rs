//! All lines, under the file, the picture or the scene they stand in.

use std::{collections::HashSet, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, div, point,
    prelude::FluentBuilder, px,
};
use moru_frame::words as common;
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Mood, Room, Type, button, checkbox, icon, icon_button,
    is_short, mix, one_of, plate, rows, scroll, select, text,
};

use super::{
    AT_ONCE, Cx, Reviewing, View, fonts,
    index::{Group, Head, Item, Ix, Sheet, Sieve, sift, unfolded},
    look::{self, Fits},
    parts,
    text::{plain, reason, shown},
    tools::{self, Doing},
    words as say,
};
use crate::{
    data::{
        Reason,
        review::{Busy, Review, RowId, RowStatus, Tool},
    },
    figures::count,
    parts::raw,
    words::{self, counted},
};

/// Where the keys are in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Head(Head),
    Row(Ix),
}

pub struct Table {
    sieve: Sieve,
    groups: Arc<Vec<Group>>,
    folded: HashSet<Head>,
    pub items: Arc<Vec<Item>>,
    /// Goes up whenever other lines are in the list.
    order: u64,
    at: Option<Spot>,
    /// For how many more frames the list goes to where the keys are. More than one, as a line far away has the height
    /// it is expected to have until it is seen.
    going: u8,
    /// The line whose words are being corrected.
    pub open: Option<Ix>,
    /// That line, once there is seen how it looks: it is higher then.
    looked_at: Option<Ix>,
    /// The one that is opened once that is saved.
    next: Option<Ix>,
    /// As it was when that began.
    revision: u64,
    pub chosen: HashSet<Ix>,
    /// Where a choice of many begins.
    anchor: Option<Ix>,
    pub field: Entity<Field>,
    pub search: Entity<Field>,
    pub scroll: ScrollHandle,
    focus: FocusHandle,
    sifting: Option<Task<()>>,
}

impl Table {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let (hint, find) = (say::EDIT.say(cx), say::SEARCH.say(cx));
        let field = cx.new(|cx| Field::new("line", hint, window, cx).tall(68.));
        let search = cx.new(|cx| Field::new("search-lines", find, window, cx).search());
        cx.subscribe(&field, |review, _, event: &FieldEvent, cx| match event {
            FieldEvent::Submitted => review.settle_row(cx),
            FieldEvent::Changed => review.write_row(cx),
        })
        .detach();
        cx.subscribe(&search, |review, field, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                let words = field.read(cx).words().to_owned();
                review.look_for(|sieve| sieve.words = words, cx);
            }
        })
        .detach();
        Self {
            sieve: Sieve::default(),
            groups: Arc::default(),
            folded: HashSet::new(),
            items: Arc::default(),
            order: 0,
            at: None,
            going: 0,
            looked_at: None,
            open: None,
            next: None,
            revision: 0,
            chosen: HashSet::new(),
            anchor: None,
            field,
            search,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            sifting: None,
        }
    }

    /// Other lines are there, and none of them is one that was here.
    pub fn forget(&mut self) {
        self.groups = Arc::default();
        self.items = Arc::default();
        self.order += 1;
        (self.at, self.open, self.next, self.anchor) = (None, None, None, None);
        self.chosen.clear();
        self.folded.clear();
    }

    fn put(&mut self, groups: Vec<Group>) {
        self.groups = Arc::new(groups);
        self.lay_out()
    }

    fn lay_out(&mut self) {
        let items = unfolded(&self.groups, |head| self.folded.contains(&head));
        if items != *self.items {
            self.items = Arc::new(items);
            self.order += 1;
        }
    }

    fn spot(&self, item: Item) -> Spot {
        match item {
            Item::Head(group) => Spot::Head(self.groups[group].of),
            Item::Row(ix) => Spot::Row(ix),
        }
    }

    fn place(&self) -> Option<usize> {
        let at = self.at?;
        self.items.iter().position(|item| self.spot(*item) == at)
    }

    /// The line under `ix`.
    fn after(&self, ix: Ix) -> Option<Ix> {
        let at = self.items.iter().position(|item| *item == Item::Row(ix))?;
        self.items[at + 1..].iter().find_map(|item| match item {
            Item::Row(ix) => Some(*ix),
            Item::Head(_) => None,
        })
    }

    /// The line the keys are at, or the first one.
    pub fn row(&self) -> Option<Ix> {
        let first = || {
            self.items.iter().find_map(|item| match item {
                Item::Row(ix) => Some(*ix),
                Item::Head(_) => None,
            })
        };
        self.open.or(match self.at {
            Some(Spot::Row(ix)) => Some(ix),
            Some(Spot::Head(_)) => None,
            None => first(),
        })
    }

    /// The line that is open, or the one the keys are at.
    pub fn here(&self) -> Option<Ix> {
        self.open.or(match self.at? {
            Spot::Row(ix) => Some(ix),
            Spot::Head(_) => None,
        })
    }

    /// All lines that are in the list, those that are folded away included.
    fn listed(&self) -> impl Iterator<Item = Ix> {
        self.groups
            .iter()
            .flat_map(|group| group.rows.iter().copied())
    }

    fn go(&mut self, spot: Spot) {
        self.at = Some(spot);
        self.going = 3;
    }
}

impl Reviewing {
    /// Goes through the lines once more, away from the main thread when there are many.
    pub(super) fn sift(&mut self, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let (sieve, by_scene) = (self.table.sieve.clone(), self.of(cx).map);
        if lines.review.rows.len() <= AT_ONCE {
            self.table.sifting = None;
            return self.table.put(sift(&lines, &sieve, by_scene));
        }
        let work = cx
            .background_executor()
            .spawn(async move { sift(&lines, &sieve, by_scene) });
        self.table.sifting = Some(cx.spawn(async move |review, cx| {
            let groups = work.await;
            review
                .update(cx, |review, cx| {
                    review.table.put(groups);
                    cx.notify();
                })
                .ok();
        }));
    }

    /// Looks for something else, from the top.
    fn look_for(&mut self, change: impl FnOnce(&mut Sieve), cx: &mut Context<Self>) {
        let mut sieve = self.table.sieve.clone();
        change(&mut sieve);
        if sieve == self.table.sieve {
            return;
        }
        self.table.sieve = sieve;
        self.table.at = None;
        self.table.scroll.set_offset(point(px(0.), px(0.)));
        self.close_tool(cx);
        self.sift(cx);
        cx.notify();
    }

    /// The line that was open is another one now that it was saved.
    pub(super) fn follow_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(ix), Some(lines)) = (self.table.open, self.lines.clone()) else {
            return;
        };
        let row = lines.row(ix);
        if row.revision == self.table.revision {
            return;
        }
        match lines.picture(ix) {
            // Its picture is drawn anew beside it, which is what one wants to see.
            Some(_) => {
                self.table.revision = row.revision;
                let words = shown(row).unwrap_or_default();
                self.table
                    .field
                    .update(cx, |field, cx| field.set_words(words, cx));
            }
            None => match self.table.next.take() {
                Some(next) => self.open_row(next, window, cx),
                None => self.close_row(window, cx),
            },
        }
    }

    /// Opens a line for its words to be corrected. From beside the table it may not be in the list right now.
    pub(super) fn open_row(&mut self, ix: Ix, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        self.view = View::All;
        if !self.table.listed().any(|listed| listed == ix) {
            self.table.sieve = Sieve::default();
            self.table
                .search
                .update(cx, |field, cx| field.set_words("", cx));
            self.sift(cx);
        }
        let group = self
            .table
            .groups
            .iter()
            .find(|group| group.rows.contains(&ix));
        if let Some(of) = group.map(|group| group.of)
            && self.table.folded.remove(&of)
        {
            self.table.lay_out();
        }
        let row = lines.row(ix);
        self.refused = None;
        self.fonts.close();
        self.seen.remove(&ix);
        self.unfolded.remove("line-why");
        self.table.revision = row.revision;
        (self.table.open, self.table.next) = (Some(ix), None);
        self.table.looked_at = None;
        self.table.go(Spot::Row(ix));
        let words = shown(row).unwrap_or_default();
        self.table
            .field
            .update(cx, |field, cx| field.set_words(words, cx));
        window.focus(&self.table.field.focus_handle(cx), cx);
        self.ask(cx);
        cx.notify();
    }

    pub(super) fn close_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.table.open, self.table.next) = (None, None);
        self.refused = None;
        self.fonts.close();
        window.focus(&self.table.focus, cx);
        cx.notify();
    }

    fn write_row(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.table.open {
            self.show_written(row);
            self.look_at(row, cx);
        }
        cx.notify();
    }

    /// What is written there now, if it is something else than what is saved.
    pub(super) fn written_row(&self, row: Ix, cx: &App) -> Option<SharedString> {
        let editing = self.view == View::All && self.table.open == Some(row);
        let lines = self.lines.as_ref().filter(|_| editing)?;
        let words = self.table.field.read(cx).words();
        let saved = shown(lines.row(row)).unwrap_or_default();
        (*saved != *words).then(|| words.to_owned().into())
    }

    /// The words are done: on a picture they are saved to be seen there, elsewhere they are compared first.
    fn settle_row(&mut self, cx: &mut Context<Self>) {
        let (Some(ix), Some(lines)) = (self.table.open, self.lines.clone()) else {
            return;
        };
        if self.is_busy(cx) {
            return;
        }
        let words: SharedString = self.table.field.read(cx).words().to_owned().into();
        let edit = vec![(lines.row(ix).id.clone(), words.clone())];
        match lines.picture(ix) {
            Some(_) => self.save(edit, cx),
            // How it looks is seen right there, so nothing is left to compare.
            None if self.of(cx).map => {
                if !words.trim().is_empty() && !self.has_no_place(ix, cx) {
                    self.save_and_go(ix, words, cx)
                }
            }
            None => {
                self.table.open = None;
                self.prepare(Tool::Edit(edit), cx)
            }
        }
    }

    /// Saves these words for the line that is open, and opens the one after it once that is done.
    fn save_and_go(&mut self, ix: Ix, words: SharedString, cx: &mut Context<Self>) {
        let Some(lines) = &self.lines else {
            return;
        };
        let id = lines.row(ix).id.clone();
        self.table.next = self.table.after(ix);
        self.save(vec![(id, words)], cx)
    }

    fn choose(&mut self, ix: Ix, reach: bool, cx: &mut Context<Self>) {
        let on = !self.table.chosen.contains(&ix);
        let from = self.table.anchor.filter(|anchor| reach && *anchor != ix);
        let between: Vec<Ix> = match from {
            Some(from) => {
                let mut inside = 0;
                let ends = |row: Ix| row == ix || row == from;
                self.table
                    .listed()
                    .filter(|row| {
                        let edge = ends(*row);
                        inside += usize::from(edge);
                        inside == 1 || inside == 2 && edge
                    })
                    .collect()
            }
            None => vec![ix],
        };
        match on {
            true => self.table.chosen.extend(between),
            false => between.iter().for_each(|row| {
                self.table.chosen.remove(row);
            }),
        }
        self.table.anchor = Some(ix);
        self.after_choice(cx)
    }

    fn after_choice(&mut self, cx: &mut Context<Self>) {
        self.drop_draft(cx);
        self.tools.follow_choice(!self.table.chosen.is_empty());
        self.ask(cx);
        cx.notify();
    }

    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        if self.view == View::All {
            let all: Vec<_> = self.table.listed().collect();
            self.table.chosen.extend(all);
            self.after_choice(cx)
        }
    }

    pub(super) fn choose_none(&mut self, cx: &mut Context<Self>) {
        self.table.chosen.clear();
        self.close_tool(cx);
        self.after_choice(cx)
    }

    /// What is chosen, in the order of the pack.
    pub(super) fn chosen(&self) -> Vec<Ix> {
        let mut rows: Vec<_> = self.table.chosen.iter().copied().collect();
        rows.sort_unstable();
        rows
    }

    pub(super) fn chosen_ids(&self) -> Vec<RowId> {
        let Some(lines) = &self.lines else {
            return Vec::new();
        };
        let rows = self.chosen().into_iter();
        rows.map(|ix| lines.row(ix).id.clone()).collect()
    }

    /// Says that what is chosen is good as it is, which can be looked at first as any other change.
    fn approve(&mut self, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let edits: Vec<_> = self
            .chosen()
            .into_iter()
            .filter_map(|ix| {
                let row = lines.row(ix);
                Some((row.id.clone(), shown(row)?))
            })
            .collect();
        if !edits.is_empty() {
            self.close_tool(cx);
            self.prepare(Tool::Edit(edits), cx)
        }
    }

    fn fold(&mut self, head: Head, fold: bool, cx: &mut Context<Self>) {
        match fold {
            true => self.table.folded.insert(head),
            false => self.table.folded.remove(&head),
        };
        self.table.lay_out();
        cx.notify();
    }

    pub(super) fn press_table(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let table = &self.table;
        if table.items.is_empty() {
            return false;
        }
        let last = table.items.len() - 1;
        let at = table.place();
        let page = 8;
        let to = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| at + 1),
            "up" => at.map_or(0, |at| at.saturating_sub(1)),
            "pagedown" => at.unwrap_or(0) + page,
            "pageup" => at.unwrap_or(0).saturating_sub(page),
            "home" => 0,
            "end" => last,
            // What has the focus is pressed by these, unless that is the list itself.
            key => {
                let alone = self.focus.is_focused(window) || table.focus.is_focused(window);
                let spot = at.map(|at| table.spot(table.items[at]));
                match (key, spot) {
                    _ if !alone || event.is_held => return false,
                    ("enter", Some(Spot::Row(ix))) => self.open_row(ix, window, cx),
                    ("space", Some(Spot::Row(ix))) => {
                        self.choose(ix, event.keystroke.modifiers.shift, cx)
                    }
                    ("enter" | "space", Some(Spot::Head(head))) => {
                        self.fold(head, !self.table.folded.contains(&head), cx)
                    }
                    ("left" | "right", Some(Spot::Head(head))) => {
                        self.fold(head, key == "left", cx)
                    }
                    _ => return false,
                }
                return true;
            }
        };
        let spot = table.spot(table.items[to.min(last)]);
        if event.keystroke.modifiers.shift
            && let Spot::Row(ix) = spot
        {
            let from = match self.table.at {
                Some(Spot::Row(from)) => from,
                _ => ix,
            };
            self.table.anchor.get_or_insert(from);
            self.table.chosen.insert(from);
            self.table.chosen.insert(ix);
            self.after_choice(cx);
        }
        self.table.go(spot);
        self.table.open = None;
        window.focus(&self.table.focus, cx);
        cx.notify();
        true
    }
}

/// What is under the head: what to look for, what can be done, and the lines with what helps beside them.
pub fn view(
    screen: &mut Reviewing,
    review: &Arc<Review>,
    lines: &Arc<Sheet>,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let mut all = vec![
        filters(screen, review, lines, cx).into_any_element(),
        bulk(screen, review, lines, cx).into_any_element(),
    ];
    all.extend(parts::trouble(screen, review, cx));
    all.extend(super::doing(review, cx).map(|words| parts::doing(words, cx)));
    let most = match room.is_compact() {
        true => 0.,
        false => f32::from(window.viewport_size().height) * 0.42,
    };
    let tool = tools::view(screen, review, lines, most, window, cx);
    let list = list(screen, review, lines, room, window, cx);
    let main = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(12.))
        .children(tool)
        .child(list);
    if scrolls_whole(screen, room, window, cx) {
        all.push(main.into_any_element());
        return all;
    }
    all.push(main.flex_1().min_h_0().into_any_element());
    all
}

/// Which lines are listed, by how it stands with them.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    All,
    Warnings,
    Failed,
    Changed,
}

fn filters(
    screen: &Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let sieve = &screen.table.sieve;
    let of = match () {
        () if sieve.warnings => Of::Warnings,
        () if sieve.failed => Of::Failed,
        () if sieve.changed => Of::Changed,
        () => Of::All,
    };
    let numbered = |word: moru_frame::Word, number: usize| {
        SharedString::from(format!("{} {}", word.say(cx), count(number)))
    };
    let states = vec![
        (Of::All, numbered(say::ALL, review.rows.len())),
        (Of::Warnings, numbered(say::WARNING, lines.warnings)),
        (Of::Failed, numbered(say::FAILED, lines.failed)),
        (Of::Changed, numbered(say::EDITED, lines.changed)),
    ];
    let choose = cx.processor(|review, of, _, cx| {
        let choose = |sieve: &mut Sieve| {
            sieve.warnings = of == Of::Warnings;
            sieve.failed = of == Of::Failed;
            sieve.changed = of == Of::Changed;
        };
        review.look_for(choose, cx)
    });
    let states = one_of("state", states, of, choose, cx);
    let pick =
        |first: moru_frame::Word, names: Vec<(SharedString, usize)>| {
            [first.say(cx)]
                .into_iter()
                .chain(names.into_iter().map(|(name, number)| {
                    SharedString::from(format!("{name} ({})", count(number)))
                }))
                .collect::<Vec<_>>()
        };
    let screen_of = cx.weak_entity();
    let files = (lines.names.len() > 1).then(|| {
        let names = pick(say::ALL_FILES, lines.names.clone());
        let at = sieve.name.as_ref().map_or(0, |name| {
            let at = lines.names.iter().position(|(known, _)| known == name);
            at.map_or(0, |at| at + 1)
        });
        let (lines, screen) = (lines.clone(), screen_of.clone());
        select("file-filter", say::ALL_FILES.say(cx), names, Some(at)).on_choose(
            move |ix, _, cx| {
                let name = ix.checked_sub(1).map(|ix| lines.names[ix].0.clone());
                screen
                    .update(cx, |review, cx| {
                        review.look_for(|sieve| sieve.name = name, cx)
                    })
                    .ok();
            },
        )
    });
    let kinds = (lines.kinds.len() > 1).then(|| {
        let named = lines
            .kinds
            .iter()
            .map(|(kind, number)| (words::kind(*kind).say(cx), *number));
        let names = pick(say::ALL_KINDS, named.collect());
        let at = sieve.kind.map_or(0, |kind| {
            let at = lines.kinds.iter().position(|(known, _)| *known == kind);
            at.map_or(0, |at| at + 1)
        });
        let lines = lines.clone();
        select("kind-filter", say::ALL_KINDS.say(cx), names, Some(at)).on_choose(
            move |ix, _, cx| {
                let kind = ix.checked_sub(1).map(|ix| lines.kinds[ix].0);
                screen_of
                    .update(cx, |review, cx| {
                        review.look_for(|sieve| sieve.kind = kind, cx)
                    })
                    .ok();
            },
        )
    });
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(states)
        .child(
            div()
                .flex_1()
                .flex_basis(px(200.))
                .min_w(px(140.))
                .child(screen.table.search.clone()),
        )
        .children(files)
        .children(kinds)
}

/// What can be done to many lines, and to those that are chosen.
fn bulk(
    screen: &Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let chosen = screen.table.chosen.len();
    let busy = review.busy.is_some();
    let (ground, edge) = match chosen > 0 {
        true => (p.cream_soft, mix(p.cream, 0.45, p.line)),
        false => (p.surface, p.line),
    };
    let (ok, fg, muted) = (p.ok, p.fg, p.fg_muted);
    let none = busy || review.rows.is_empty();
    let tool = |id: &'static str, word: moru_frame::Word, mark: Icon, of: Doing, cx: &mut Cx| {
        button(id, word.say(cx))
            .small()
            .tall(32.)
            .sides(8.)
            .icon(mark)
            .on(screen.tools.kind == Some(of))
            .on_click(cx.listener(move |review, _, window, cx| review.turn_tool(of, window, cx)))
    };
    let bar = div()
        .id("many")
        .role(Role::Toolbar)
        .aria_label(say::SELECTED.say(cx))
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(5.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(8.))
        .bg(ground)
        .border_1()
        .border_color(edge)
        .when(chosen > 0, |bar| {
            bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(4.))
                    .child(icon(Icon::Check, 15., ok))
                    .child(
                        text(counted(say::ROWS, "n", chosen, cx))
                            .style(Type::SMALL)
                            .semibold()
                            .tabular()
                            .color(fg),
                    ),
            )
        })
        .child(
            tool(
                "tool-replace",
                say::REPLACE_ALL,
                Icon::Search,
                Doing::Replace,
                cx,
            )
            .disabled(none),
        )
        .child(tool("tool-term", say::REPLACE_TERM, Icon::Book, Doing::Term, cx).disabled(none))
        .child(
            tool("tool-unify", say::UNIFY, Icon::Languages, Doing::Unify, cx)
                .disabled(none)
                .when_some(
                    Some(lines.uneven.len()).filter(|names| *names > 0),
                    |tool, names| tool.count(count(names)),
                ),
        )
        .child(
            screen
                .history_button("tool-history", cx)
                .small()
                .tall(32.)
                .sides(8.),
        );
    let bar = bar.children(fonts::finder(screen, cx));
    let end = |part: AnyElement| div().flex().items_center().ml_auto().child(part);
    if chosen == 0 {
        let listed: usize = screen
            .table
            .groups
            .iter()
            .map(|group| group.rows.len())
            .sum();
        let mut words = counted(say::ROWS, "n", listed, cx).to_string();
        // What was saved last, or taken back.
        if let Some((rows, undone)) = review.receipt {
            let word = if undone { say::UNDONE } else { say::SAVED };
            words = format!("{} ({}), {words}", word.say(cx), count(rows));
        }
        let words = text(words).style(Type::of(13., 400, 22.)).tabular();
        return bar.child(end(words.color(muted).into_any_element()));
    }
    let usable = screen
        .table
        .chosen
        .iter()
        .any(|ix| lines.row(*ix).text.is_some());
    let clear = icon_button("choose-none", Icon::X, say::CLEAR.say(cx))
        .disabled(busy)
        .on_click(cx.listener(|review, _, _, cx| review.choose_none(cx)))
        .into_any_element();
    bar.child(
        tool(
            "tool-again",
            say::RETRANSLATE,
            Icon::Refresh,
            Doing::Again,
            cx,
        )
        .disabled(busy),
    )
    .child(
        button("approve", say::APPROVE.say(cx))
            .small()
            .primary()
            .icon(Icon::Check)
            .disabled(busy || !usable)
            .on_click(cx.listener(|review, _, _, cx| review.approve(cx))),
    )
    .child(end(clear))
}

const PICK: f32 = 50.;
const EDIT: f32 = 38.;
/// Between the source and the translation.
const COLUMNS: f32 = 12.;
const SIDES: f32 = 14.;
/// Between how a line looks and its words, in a small window.
const BETWEEN: f32 = 14.;
/// The letters of a line.
const WORDS: Type = Type::of(15., 470, 21.);
/// What a line is called, and the file it is in.
const NAMES: Type = Type::of(13., 400, 18.);
/// Above and below them.
const ENDS: f32 = 7.;

/// How high a line is at least, without the one that parts it from the next.
fn least(window: &Window) -> f32 {
    if is_short(window) { 52. } else { 57. }
}

/// How high a line likely is, from how long its words are.
fn expected(lines: &Sheet, ix: Ix, width: f32, least: f32) -> f32 {
    let room = (width - 2. - 2. * SIDES - PICK - EDIT - COLUMNS) / 2.;
    let row = lines.row(ix);
    let [source, target] = lines.lines(ix, [room, room], WORDS.size);
    let line = WORDS.size * WORDS.leading;
    let below = match row.messages.is_empty() && (row.reviewed || row.status == RowStatus::Passed) {
        true => 0.,
        false => 2. + 18.,
    };
    let left = 18. + 2. + source as f32 * line;
    let right = target as f32 * line + below;
    1. + (2. * ENDS + left.max(right)).max(least)
}

/// Whether all of the page scrolls, so that an open line has the whole of it. One of a map needs that in any window, with
/// the sign or the page it is on; any other only where what stands above the lines leaves too little.
pub(super) fn scrolls_whole(screen: &Reviewing, room: Room, window: &Window, cx: &App) -> bool {
    let is_low = f32::from(window.viewport_size().height) < 560.;
    screen.of(cx).map || room.is_compact() && (is_low || screen.has_tool())
}

fn list(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let (deep, muted) = (p.bg_deep, p.fg_2);
    if screen.table.going > 0 && screen.table.open.is_some() {
        screen.write_on(&screen.table.field, window, cx);
    }
    let table = &mut screen.table;
    let items = table.items.clone();
    let shows = match table.going {
        0 => None,
        going => {
            table.going = going - 1;
            window.request_animation_frame();
            table.place()
        }
    };
    let listed: usize = table.groups.iter().map(|group| group.rows.len()).sum();
    let picked = table
        .listed()
        .filter(|ix| table.chosen.contains(ix))
        .count();
    let all = checkbox(
        "pick-all",
        say::SELECT_SHOWN.say(cx),
        listed > 0 && picked == listed,
    )
    .mixed(picked > 0 && picked < listed)
    .on_click(cx.listener(|review, _, _, cx| {
        let table = &mut review.table;
        let listed: Vec<Ix> = table.listed().collect();
        match listed.iter().all(|ix| table.chosen.contains(ix)) {
            true => listed.iter().for_each(|ix| {
                table.chosen.remove(ix);
            }),
            false => table.chosen.extend(listed),
        }
        review.after_choice(cx)
    }));
    let title = |word: moru_frame::Word, language: &SharedString| {
        text(format!("{} / {language}", word.say(cx)))
            .style(Type::of(13., 540, 22.))
            .color(muted)
    };
    let (source, target) = &review.languages;
    let head = columns(
        div().child(all),
        title(say::SOURCE, source).into_any_element(),
        title(say::TARGET, target).into_any_element(),
        div(),
    )
    .items_center()
    .flex_none()
    .h(px(34.))
    .rounded_t(px(9.))
    .bg(deep);

    let (wide, least) = (super::width(window), least(window));
    let (view, sheet, of) = (cx.entity(), lines.clone(), items.clone());
    let high = move |ix: usize| {
        px(match of[ix] {
            Item::Head(_) => FILE,
            Item::Row(ix) => expected(&sheet, ix, wide, least),
        })
    };
    let build = move |ix: usize, window: &mut Window, cx: &mut App| {
        view.update(cx, |review, cx| match items.get(ix) {
            Some(Item::Head(group)) => head_of(review, *group, cx),
            Some(Item::Row(row)) => row_of(review, *row, window, cx),
            None => div().into_any_element(),
        })
    };
    let table = &screen.table;
    let ringed = table.focus.is_focused(window) && window.last_input_was_keyboard();
    let ring = ringed && table.at.is_none();
    let body = match table.items.is_empty() {
        true => div()
            .flex()
            .justify_center()
            .px(px(20.))
            .py(px(32.))
            .child(
                text(say::NOTHING_FITS.say(cx))
                    .style(Type::SMALL)
                    .color(muted),
            )
            .into_any_element(),
        false => {
            let list = rows("line", table.items.len(), table.order, high, build).show(shows);
            match scrolls_whole(screen, room, window, cx) {
                true => list.into_any_element(),
                false => scroll("lines", &table.scroll)
                    .snug()
                    .child(list)
                    .into_any_element(),
            }
        }
    };
    plate(cx)
        .id("table")
        .role(Role::Table)
        .aria_label(say::ALL_LINES.say(cx))
        .track_focus(&table.focus)
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(head)
        .child(body)
        .when(ring, |list| {
            list.child(
                div()
                    .absolute()
                    .inset(px(-4.))
                    .border_2()
                    .border_color(cx.colors().cream)
                    .rounded(px(14.)),
            )
        })
}

/// The columns every row of the list has.
fn columns(pick: gpui::Div, source: AnyElement, target: AnyElement, last: gpui::Div) -> gpui::Div {
    let column = |content: AnyElement| {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .child(content)
    };
    div()
        .flex()
        .px(px(SIDES))
        .child(pick.flex_none().w(px(PICK)))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .gap(px(COLUMNS))
                .child(column(source))
                .child(column(target).justify_center()),
        )
        .child(last.flex().flex_none().justify_end().w(px(EDIT)))
}

/// How high the line of a file is, with the one under it.
const FILE: f32 = 31.;

fn head_of(screen: &mut Reviewing, group: usize, cx: &mut Cx) -> AnyElement {
    let (Some(lines), Some(of)) = (screen.lines.clone(), screen.table.groups.get(group)) else {
        return div().into_any_element();
    };
    let p = cx.colors();
    let head = of.of;
    let open = !screen.table.folded.contains(&head);
    let first = of.rows[0];
    let file = lines.file(first);
    let place = look::place(head, &lines, cx);
    let mark = match head {
        Head::Picture(_) => Some(Icon::Image),
        Head::Scene(_) => Some(Icon::MapPin),
        Head::File(_) if place.of_map => Some(Icon::MapPin),
        Head::File(_) => None,
    };
    let more = match head {
        Head::Picture(_) => text(counted(say::ROWS, "n", of.rows.len(), cx))
            .style(NAMES)
            .tabular(),
        _ => text(file.path.clone()).style(NAMES).mono(),
    };
    // A file of a pack says itself where it belongs.
    let name = mark
        .is_some()
        .then(|| text(place.name.clone()).style(NAMES).bold());
    let ringed = screen.table.at == Some(Spot::Head(head));
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let (fg, cream, line, deep) = (p.fg, p.cream, p.line_soft, p.bg_deep);
    div()
        .id(("group", group))
        .role(Role::Button)
        .aria_label(place.name)
        .aria_expanded(open)
        .relative()
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(FILE))
        .px(px(SIDES))
        .bg(deep)
        .border_b_1()
        .border_color(line)
        .cursor_pointer()
        .on_click(cx.listener(move |review, _, _, cx| {
            review.table.at = Some(Spot::Head(head));
            review.fold(head, open, cx)
        }))
        .child(icon(chevron, 14., p.fg_muted))
        .children(mark.map(|mark| icon(mark, 14., cream)))
        .children(name.map(|name| name.color(fg)))
        .child(div().min_w_0().child(more.ellipsis().color(p.fg_2)))
        .when(ringed, |head| head.child(bar(cream)))
        .into_any_element()
}

/// The mark at the left of where the keys are.
fn bar(color: gpui::Hsla) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(px(3.))
        .bg(color)
}

fn row_of(screen: &mut Reviewing, ix: Ix, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let (Some(lines), Some(review)) = (screen.lines.clone(), screen.review(cx)) else {
        return div().into_any_element();
    };
    let row = lines.row(ix);
    let open = screen.table.open == Some(ix);
    let here = open || screen.table.at == Some(Spot::Row(ix));
    let chosen = screen.table.chosen.contains(&ix);
    let busy = review.busy.is_some();
    let p = cx.colors();
    let (muted, line, cream) = (p.fg_muted, p.line_soft, p.cream);
    let (picked, over) = (p.cream_soft, p.surface_2);

    let pick = div()
        .id(("pick", ix))
        .role(Role::CheckBox)
        .aria_label(row.id.key.clone())
        .flex()
        .items_center()
        .gap(px(8.))
        .h_full()
        .cursor_pointer()
        .when(!busy, |pick| {
            pick.on_click(cx.listener(move |review, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                review.choose(ix, event.modifiers().shift, cx)
            }))
        })
        .child(checkbox(("box", ix), "", chosen).still())
        .children(parts::status_icon(row, 14., cx));

    let name = text(row.id.name()).style(NAMES).mono();
    let source = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(name.ellipsis().color(muted))
        .child(parts::marked(&row.source, WORDS, p.fg, cx));
    let color = parts::mood(row.status).color(p);
    let on_map = open && screen.is_on_map(ix, &lines, cx);
    // What has no room is seen below, where it stands.
    let is_told = on_map
        && !row.messages.is_empty()
        && (row.messages.iter()).all(|why| reason([why.as_ref()]) == Reason::Length);
    let why = match (row.messages.is_empty(), row.reviewed) {
        _ if is_told => Vec::new(),
        (false, _) => {
            let all = parts::against(row, cx);
            // The rest is for who looks closer.
            let shown = if open { all.len() } else { 1 };
            let more = all.len() - shown;
            let mut why: Vec<_> = all
                .into_iter()
                .take(shown)
                .enumerate()
                .map(|(at, words)| {
                    let words = match (at + 1 == shown, more) {
                        (true, 1..) => format!("{words} · +{}", count(more)).into(),
                        _ => words,
                    };
                    text(words)
                        .style(NAMES)
                        .wrap()
                        .color(color)
                        .into_any_element()
                })
                .collect();
            if open {
                why.extend(raw("line-why", &row.messages.join("\n").into(), screen, cx));
            }
            why
        }
        // Its mark says the same.
        (true, true) => Vec::new(),
        (true, false) if row.status == RowStatus::Passed => Vec::new(),
        (true, false) => {
            let state = text(say::state(row).say(cx)).style(NAMES).color(muted);
            vec![state.into_any_element()]
        }
    };
    let small = Room::of(window).is_compact();
    let p = cx.colors();
    let target = div().flex().flex_col().gap(px(2.));
    let target = match on_map {
        // Written where it is read, with the sign below.
        true => target.child(screen.table.field.clone()),
        false => target.child(parts::marked(&parts::translation(row), WORDS, p.fg, cx)),
    }
    .children(why);
    let edit = icon_button(("edit", ix), Icon::Pencil, say::EDIT.say(cx))
        .passed()
        .disabled(busy)
        .on_click(cx.listener(
            move |review, _, window, cx| match review.table.open == Some(ix) {
                true => review.close_row(window, cx),
                false => review.open_row(ix, window, cx),
            },
        ));
    let line_of = columns(
        div().child(pick),
        source.into_any_element(),
        target.into_any_element(),
        div().child(edit),
    )
    .id(("words", ix))
    .role(Role::Row)
    .aria_label(row.id.key.clone())
    .items_center()
    .min_h(px(least(window)))
    .py(px(ENDS))
    .cursor_pointer()
    .when(!open && !busy, |line| {
        line.on_click(cx.listener(move |review, _, window, cx| review.open_row(ix, window, cx)))
    });
    // Beside each other there is only room for one of the two in a small window.
    let line_of = (!on_map || !small).then_some(line_of);
    let editor = open.then(|| match on_map {
        true => map_editor(screen, &review, &lines, ix, window, cx).into_any_element(),
        false => editor(screen, &review, &lines, ix, window, cx).into_any_element(),
    });
    div()
        .id(("row", ix))
        .relative()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(line)
        .when(chosen, |row| row.bg(picked))
        .when(!chosen && here, |row| row.bg(over))
        .when(!chosen, |row| row.hover(move |row| row.bg(over)))
        .children(line_of)
        .children(editor)
        .when(here, |row| row.child(bar(cream)))
        .into_any_element()
}

/// Under a line of a map that is open: how it looks there, and what can be done with it.
fn map_editor(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    ix: Ix,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let row = lines.row(ix);
    let busy = review.busy.is_some();
    let small = Room::of(window).is_compact();
    let inside = super::width(window) - 2. - 2. * SIDES;
    let width = match small {
        true => (inside - BETWEEN) * screen.share_of_look(ix, lines, cx),
        false => inside,
    };
    let fits = Fits {
        width,
        height: look::boards_height(window),
        small: true,
    };
    if screen.table.looked_at != Some(ix) && screen.has_look(ix, lines, cx) {
        // All of it comes into sight once more.
        screen.table.looked_at = Some(ix);
        screen.table.go(Spot::Row(ix));
        cx.notify();
    }
    let look = look::beside(screen, ix, lines, fits, window, cx);
    let stays = look.as_ref().is_some_and(|look| look.stays);
    let again_as = parts::again(row, look.as_ref().is_some_and(|look| look.is_long));
    let (element, over, note, font) = match look {
        Some(look) if look.is_pair => (Some(look.element), None, look.note, look.font),
        Some(look) => (Some(look.element), look.over, None, look.font),
        None => (None, None, None, None),
    };
    let refused = screen
        .refused
        .as_ref()
        .filter(|refused| refused.id == row.id);
    let refused = refused.map(|refused| {
        let why = parts::refusals(refused, &row.source, cx);
        parts::strip(Mood::Danger, Icon::Alert, why, cx)
    });
    let again = review.busy == Some(Busy::Retranslating) || screen.going;
    let changed = screen.written_row(ix, cx).is_some();
    let nothing = screen.table.field.read(cx).words().trim().is_empty();
    let id = row.id.clone();
    let (close, settle) = match changed {
        true => (say::DROP_EDITS, say::SAVE_NEXT),
        false => (common::CLOSE, say::KEEP_AS_IS),
    };
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .min_h(px(34.))
        .children(note)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .ml_auto()
                .child(
                    button("line-again", again_as.say(cx))
                        .small()
                        .ghost()
                        .icon(Icon::Refresh)
                        .busy(again)
                        .disabled(busy && !again)
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |review, _, _, cx| review.retranslate(vec![id.clone()], cx)
                        })),
                )
                .children(parts::price(review, std::slice::from_ref(&id), cx))
                .child(
                    button("line-cancel", close.say(cx))
                        .ghost()
                        .disabled(busy)
                        .on_click(
                            cx.listener(|review, _, window, cx| review.close_row(window, cx)),
                        ),
                )
                .when(stays, |actions| {
                    let source = row.source.clone();
                    actions.child(
                        button("line-source", say::KEEP_SOURCE.say(cx))
                            .disabled(busy)
                            .on_click(cx.listener(move |review, _, _, cx| {
                                review.save_and_go(ix, source.clone(), cx)
                            })),
                    )
                })
                .child(
                    button("line-apply", settle.say(cx))
                        .primary()
                        .keys("Ctrl+↵")
                        .disabled(busy || stays || nothing)
                        .on_click(cx.listener(|review, _, _, cx| review.settle_row(cx))),
                ),
        );
    let element = match small {
        false => element,
        // Its words are beside it, and not above.
        true => {
            let p = cx.colors();
            let (muted, soft) = (p.fg_muted, p.fg_2);
            let name = |word: moru_frame::Word, cx: &App| {
                text(word.say(cx)).style(Type::NOTE).semibold().color(muted)
            };
            let words = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(name(say::SOURCE, cx))
                .child(parts::marked(&row.source, WORDS, soft, cx))
                .child(div().pt(px(6.)).child(name(say::TARGET, cx)))
                .child(screen.table.field.clone())
                .children(font.map(|font| {
                    let font = font.mt(px(8.)).pt(px(12.));
                    font.border_t_1().border_color(cx.colors().line)
                }));
            let look = element.map(|element| div().flex_none().w(px(width)).child(element));
            let both = div()
                .flex()
                .items_start()
                .gap(px(BETWEEN))
                .children(look)
                .child(words);
            Some(both.into_any_element())
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(SIDES))
        .pt(px(if small { 10. } else { 4. }))
        .pb(px(10.))
        .children(element)
        .children(over.map(|over| over.strip(cx)))
        .children(refused)
        .child(actions)
}

/// Where the words of the open line are corrected, between the lines before and after it.
fn editor(
    screen: &mut Reviewing,
    review: &Review,
    lines: &Arc<Sheet>,
    ix: Ix,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let row = lines.row(ix);
    let busy = review.busy.is_some();
    let (before, after) = lines.beside(ix);
    let around = |word: moru_frame::Word, ix: Option<Ix>, cx: &App| {
        Some(neighbour(word.say(cx), lines.row(ix?), cx))
    };
    let (before, after) = (
        around(say::PREVIOUS_LINE, before, cx),
        around(say::NEXT_LINE, after, cx),
    );
    // Between the edges of the list, of the row and of what opens in it.
    let main = super::width(window);
    let inside = main - 2. - 2. * SIDES - 2. - 24. - COLUMNS;
    let words = (inside * 1.08 / 2.).max(280.);
    let fits = Fits {
        width: inside - words,
        height: 300.,
        small: true,
    };
    let look = look::beside(screen, ix, lines, fits, window, cx);
    let over = look
        .as_ref()
        .filter(|look| !look.is_pair)
        .and_then(|look| look.over.as_ref())
        .map(|over| over.strip(cx));
    let stays = look.as_ref().is_some_and(|look| look.stays);
    let undrawn = look
        .as_ref()
        .and_then(|look| look.undrawn(row, cx))
        .map(|why| {
            let why = format!("{} · {why}", say::NOT_ON_PICTURE.say(cx));
            parts::strip(Mood::Warn, Icon::Alert, [why.into()], cx)
        });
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
    let on_picture = lines.picture(ix).is_some();
    let on_map = !on_picture && screen.of(cx).map;
    let first = match (on_picture, on_map) {
        (true, _) => button("line-apply", say::APPLY_ONE.say(cx)).icon(Icon::Check),
        (false, true) => {
            let word = match screen.written_row(ix, cx).is_some() {
                true => say::SAVE_NEXT,
                false => say::KEEP_AS_IS,
            };
            button("line-apply", word.say(cx))
        }
        (false, false) => button("line-compare", say::PREVIEW.say(cx)),
    };
    let (id, source) = (row.id.clone(), row.source.clone());
    let again = review.busy == Some(Busy::Retranslating) || screen.going;
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(
            first
                .small()
                .primary()
                .disabled(busy || on_map && stays)
                .on_click(cx.listener(|review, _, _, cx| review.settle_row(cx))),
        )
        .child(
            button("line-again", parts::again(row, false).say(cx))
                .small()
                .icon(Icon::Refresh)
                .busy(again)
                .disabled(busy && !again)
                .on_click(cx.listener({
                    let id = id.clone();
                    move |review, _, _, cx| review.retranslate(vec![id.clone()], cx)
                })),
        )
        .children(parts::price(review, std::slice::from_ref(&id), cx))
        .child(
            button("line-source", say::KEEP_SOURCE.say(cx))
                .small()
                .ghost()
                .disabled(busy)
                .on_click(cx.listener(move |review, _, _, cx| {
                    let edit = vec![(id.clone(), source.clone())];
                    review.prepare(Tool::Edit(edit), cx)
                })),
        )
        .child(
            div().ml_auto().child(
                button("line-cancel", common::CLOSE.say(cx))
                    .small()
                    .ghost()
                    .disabled(busy)
                    .on_click(cx.listener(|review, _, window, cx| review.close_row(window, cx))),
            ),
        );
    let fields = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .min_w_0()
        .children(over)
        .children(undrawn)
        .child(screen.table.field.clone())
        .children(refused)
        .child(actions);
    let body = match look {
        Some(look) => div()
            .flex()
            .items_start()
            .gap(px(14.))
            .child(div().flex_none().w(px(fits.width)).child(look.element))
            .child(fields.children(look.note).flex_1()),
        None => fields,
    };
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .mx(px(SIDES))
        .mt(px(4.))
        .mb(px(8.))
        .p(px(12.))
        .rounded(px(10.))
        .bg(p.bg)
        .border_1()
        .border_color(p.line)
        .children(before)
        .child(body)
        .children(after)
}

fn neighbour(
    word: SharedString,
    row: &crate::data::review::Row,
    cx: &App,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let words = |words: &str| {
        div().flex_1().min_w_0().flex().child(
            text(plain(words).replace('\n', " "))
                .style(Type::NOTE)
                .ellipsis()
                .color(p.fg_subtle),
        )
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(4.))
        .bg(p.bg_deep)
        .child(
            div()
                .flex_none()
                .w(px(76.))
                .child(text(word).style(Type::NOTE).semibold().color(p.fg_muted)),
        )
        .child(words(&row.source))
        .child(words(&parts::translation(row)))
}
