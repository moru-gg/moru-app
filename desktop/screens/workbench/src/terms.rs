//! 「용어집」: what somebody wants things to be called, and what earlier translations call them. A new name is written above
//! the list, and one that is there in its own row.

pub mod data;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div, px,
};
use moru_frame::{Desk, Shell, say, words as common};
use moru_ui::{
    Breadth, Colors, Field, FieldEvent, Icon, Select, Touch, Type, blank, button, icon,
    icon_button, pressable, rows, scroll, select, single, stuck, text,
};

use crate::{
    Close,
    lists::{self, Order},
    words::lists as words,
};
use data::{Act, Source, Term, Terms};

pub struct Glossary {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    /// Has the keyboard once nothing in the list has it any more.
    focus: FocusHandle,
    search: Entity<Field>,
    /// The two names of a new one, and the pack it is for. Without that it is for all of them.
    source: Entity<Field>,
    target: Entity<Field>,
    pack: Option<SharedString>,
    terms: Option<Arc<Terms>>,
    /// What each of them goes by, in the same order.
    pub(crate) keys: Vec<SharedString>,
    choices: Vec<Choice>,
    order: Order,
    /// Where among the terms the one in each line is. None where one is gone.
    lines: Vec<Option<usize>>,
    /// Goes up when a number stands for another line.
    turn: u64,
    /// The new one, until it is saved.
    adds: Option<Term>,
    edit: Option<Edit>,
    /// Somebody is about to write the first one.
    begins: bool,
    scroll: ScrollHandle,
    _watch: [Subscription; 5],
}

/// What a term can be for.
struct Choice {
    /// None for all packs.
    pack: Option<SharedString>,
    name: SharedString,
}

/// One that gets another name.
struct Edit {
    key: SharedString,
    term: Term,
    target: Entity<Field>,
    pack: Option<SharedString>,
    /// What it is to be from now on, until that is saved.
    saves: Option<Term>,
    _watch: Subscription,
}

/// How wide the parts of a row are.
#[derive(Clone, Copy)]
struct Columns {
    word: f32,
    pack: f32,
    origin: f32,
}

impl Columns {
    fn of(window: &Window) -> Self {
        let width = f32::from(window.viewport_size().width);
        match Breadth::Table.of(window) {
            Some(_) => Self {
                word: (width * 0.24).min(420.),
                pack: 280.,
                origin: 135.,
            },
            None => {
                // Keep the names in place when a row becomes an editor.
                let inner = lists::page_width(1080., Breadth::Table, window) - 30.;
                let pack = (inner - 115. - 182. - 32. - 40.) / 2.85;
                Self {
                    word: (pack * 1.85 - 36.) / 2.,
                    pack,
                    origin: 115.,
                }
            }
        }
    }

    fn name(&self) -> Div {
        div().flex_none().w(px(self.word)).min_w_0()
    }
}

const NAME: Type = Type::of(15., 400, 20.);

fn arrow(cx: &App) -> Div {
    let color = cx.colors().fg_muted;
    div()
        .flex()
        .flex_none()
        .w(px(16.))
        .child(icon(Icon::ArrowRight, 16., color))
}

impl Glossary {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::bind_keys(cx);
        let search = cx.new(|cx| lists::search("find-terms", window, cx));
        let new = |id, hint: SharedString, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| Field::new(id, hint, window, cx).sunk().lettering(NAME))
        };
        let source = new("new-source", words::ORIGINAL_NAME.say(cx), window, cx);
        let target = new("new-target", SharedString::default(), window, cx);
        let adds = |screen: &mut Self,
                    _: &Entity<Field>,
                    event: &FieldEvent,
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            if matches!(event, FieldEvent::Submitted) {
                screen.add(window, cx)
            }
        };
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.follow(window, cx)
            }),
            say(&desk, &shell, cx),
            cx.subscribe(&search, |screen, _, event: &FieldEvent, cx| {
                if matches!(event, FieldEvent::Changed) {
                    screen.edit = None;
                    screen.lay_out(cx);
                }
            }),
            cx.subscribe_in(&source, window, adds),
            cx.subscribe_in(&target, window, adds),
        ];
        let mut screen = Self {
            desk,
            shell,
            focus: cx.focus_handle(),
            search,
            source,
            target,
            pack: None,
            terms: None,
            keys: Vec::new(),
            choices: Vec::new(),
            order: Order::default(),
            lines: Vec::new(),
            turn: 0,
            adds: None,
            edit: None,
            begins: false,
            scroll: ScrollHandle::new(),
            _watch: watch,
        };
        screen.act(Act::Come, cx);
        let terms = screen.desk.read(cx).terms();
        screen.take(terms, cx);
        screen
    }

    fn act(&self, act: Act, cx: &mut Context<Self>) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let terms = self.desk.read(cx).terms();
        let is_same = match (&terms, &self.terms) {
            (Some(now), Some(before)) => Arc::ptr_eq(now, before),
            (now, before) => now.is_none() && before.is_none(),
        };
        if is_same {
            return cx.notify();
        }
        let has = |term: &Term| {
            let mut list = terms.iter().flat_map(|terms| &terms.list);
            list.any(|known| !known.found && known.target == term.target && known.is_same(term))
        };
        // Its row stays where it is, also when it is for another pack now.
        let saved = self.edit.as_ref().and_then(|edit| edit.saves.as_ref());
        let saved = saved.filter(|term| has(term)).map(Term::key);
        if let (Some(now), Some(edit)) = (saved, &self.edit) {
            self.order.call(&edit.key, now);
            self.end_edit(window, cx);
        }
        if let Some(added) = self.adds.take_if(|term| has(term)) {
            // What was written since is for the next one.
            for (field, words) in [(&self.source, added.source), (&self.target, added.target)] {
                if words == field.read(cx).words().trim() {
                    field.update(cx, |field, cx| field.set_words("", cx));
                }
            }
            window.focus(&self.source.focus_handle(cx), cx);
        }
        self.take(terms, cx);
    }

    fn take(&mut self, terms: Option<Arc<Terms>>, cx: &mut Context<Self>) {
        self.terms = terms;
        let Some(terms) = &self.terms else {
            return cx.notify();
        };
        let everywhere = words::ALL_PACKS.say(cx);
        let hint = words::name_in(&terms.languages.1, cx);
        self.target.update(cx, |field, cx| field.set_hint(hint, cx));
        self.keys = terms.list.iter().map(Term::key).collect();
        let named = terms.list.iter().zip(&self.keys).enumerate();
        let named = named.map(|(at, (term, key))| {
            let pack = term.pack.as_ref().map(|pack| terms.name_of(pack));
            let pack = pack.unwrap_or(&everywhere);
            let name = format!("{}\n{}\n{pack}", term.source, term.target);
            (at, key.clone(), name.into())
        });
        self.order.follow(named);
        self.choices = choices(terms, everywhere.clone());
        self.begins &= terms.list.is_empty();
        self.lay_out(cx);
    }

    fn lay_out(&mut self, cx: &mut Context<Self>) {
        let wanted = lists::wanted(&self.search, cx);
        let lines: Vec<_> = self.order.with(&wanted).map(|slot| slot.at).collect();
        if lines != self.lines {
            self.lines = lines;
            self.turn += 1;
        }
        cx.notify();
    }

    fn at(&self, key: &str) -> Option<&Term> {
        let at = self.keys.iter().position(|known| *known == *key)?;
        self.terms.as_ref()?.list.get(at)
    }

    fn refuse(&self, cx: &mut Context<Self>) {
        let words = words::SAME_TERM.say(cx);
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    /// Saves what stands above the list as a new one.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in [&self.source, &self.target] {
            if field.read(cx).words().trim().is_empty() {
                return window.focus(&field.focus_handle(cx), cx);
            }
        }
        let words = |field: &Entity<Field>| SharedString::from(field.read(cx).words().trim());
        let term = Term {
            source: words(&self.source),
            target: words(&self.target),
            pack: self.pack.clone(),
            ..Term::default()
        };
        if self.at(&term.key()).is_some() {
            return self.refuse(cx);
        }
        self.adds = Some(term.clone());
        self.act(Act::Set(term, None), cx);
        cx.notify();
    }

    /// Has another name written for one, beginning with the one it has or with `other`.
    pub(crate) fn begin_edit(
        &mut self,
        key: &SharedString,
        other: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(term), Some(terms)) = (self.at(key).cloned(), &self.terms) else {
            return;
        };
        let hint = words::name_in(&terms.languages.1, cx);
        let words = other.unwrap_or_else(|| term.target.clone());
        let target = cx.new(|cx| {
            let mut field = Field::new("edit-target", hint, window, cx)
                .sunk()
                .lettering(NAME);
            field.set_words(words, cx);
            field
        });
        target.update(cx, |field, cx| field.take_all(window, cx));
        let watch = cx.subscribe_in(&target, window, |screen, _, event, window, cx| {
            if matches!(event, FieldEvent::Submitted) {
                screen.save(window, cx)
            }
        });
        self.edit = Some(Edit {
            key: key.clone(),
            pack: term.pack.clone(),
            term,
            target,
            saves: None,
            _watch: watch,
        });
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.edit else { return };
        let target = SharedString::from(edit.target.read(cx).words().trim());
        if target.is_empty() {
            return;
        }
        let term = Term {
            target,
            pack: edit.pack.clone(),
            found: false,
            ..edit.term.clone()
        };
        if term == edit.term {
            return self.end_edit(window, cx);
        }
        let key = term.key();
        if key != edit.key && self.at(&key).is_some() {
            return self.refuse(cx);
        }
        let act = Act::Set(term.clone(), Some(edit.term.clone()));
        if let Some(edit) = &mut self.edit {
            edit.saves = Some(term);
        }
        self.act(act, cx);
        cx.notify();
    }

    fn end_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn is_saving(&self, cx: &App) -> bool {
        self.desk.read(cx).is_saving()
    }

    fn packs(
        &self,
        id: &'static str,
        chosen: Option<&SharedString>,
        columns: Columns,
        cx: &App,
    ) -> Select {
        let names = self.choices.iter().map(|choice| choice.name.clone());
        let mut choices = self.choices.iter();
        let chosen = choices.position(|choice| choice.pack.as_ref() == chosen);
        select(id, words::USE_IN.say(cx), names.collect(), chosen).width(columns.pack)
    }

    /// Where a new one is written.
    fn adding(&self, columns: Columns, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choose = cx.processor(|screen, at: usize, _, cx| {
            screen.pack = screen.choices.get(at).and_then(|of| of.pack.clone());
            cx.notify();
        });
        let packs = self
            .packs("new-pack", self.pack.as_ref(), columns, cx)
            .on_choose(choose);
        let add = button("add-term", words::ADD_TERM.say(cx))
            .icon(Icon::Plus)
            .in_row()
            .busy(self.adds.is_some() && self.is_saving(cx))
            .on_click(cx.listener(|screen, _, window, cx| screen.add(window, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .py(px(10.))
            .border_b_1()
            .border_color(cx.colors().line)
            .child(columns.name().child(self.source.clone()))
            .child(arrow(cx))
            .child(columns.name().child(self.target.clone()))
            .child(packs)
            .child(div().flex_1())
            .child(match self.edit {
                None => add.primary(),
                Some(_) => add,
            })
    }

    fn row(&self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let height = lists::height(45., 41., window);
        let at = self.lines.get(ix).copied().flatten();
        let term = at.and_then(|at| {
            let terms = self.terms.as_ref()?;
            Some((terms, terms.list.get(at)?, self.keys.get(at)?))
        });
        let Some((terms, term, key)) = term else {
            return lists::gap(height, cx).into_any_element();
        };
        let columns = Columns::of(window);
        if let Some(edit) = self.edit.as_ref().filter(|edit| edit.key == *key) {
            return self.editing(edit, height, columns, cx).into_any_element();
        }
        let id = SharedString::from(format!("open-{key}"));
        let touch = Touch::on(id.clone(), window, cx);
        let p = cx.colors();
        let small = |weight| Type::of(13., weight, 18.);
        let pack = match &term.pack {
            Some(pack) => terms.name_of(pack).clone(),
            None => words::ALL_PACKS.say(cx),
        };
        let source = text(term.source.clone()).style(NAME).color(p.fg_2);
        // Two of the same name are for different texts, which only their keys tell.
        let source = match term.scope.is_empty() {
            true => source,
            false => source.span(
                format!("  {}", term.scope.join(", ")),
                None,
                Some(p.fg_muted),
            ),
        };
        let target = text(term.target.clone())
            .style(Type::of(15., 590, 20.))
            .color(p.fg);
        let pair = div().flex_none().w(px(columns.word * 2. + 36.));
        let origin = match term.found {
            true => words::FOUND,
            false => words::YOURS,
        };
        let edit = {
            let key = key.clone();
            cx.listener(move |screen, _: &ClickEvent, window, cx| {
                screen.begin_edit(&key, None, window, cx)
            })
        };
        let name = format!(
            "{}: {} → {}",
            words::EDIT_NAME.say(cx),
            term.source,
            term.target
        );
        let open = pressable(id, name, &touch, cx)
            .on_click(edit)
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(10.))
            .h_full()
            .min_w_0()
            .child(
                pair.flex()
                    .items_center()
                    .gap(px(10.))
                    .child(columns.name().child(source.ellipsis()))
                    .child(arrow(cx))
                    .child(columns.name().child(target.ellipsis())),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(columns.pack))
                    .child(text(pack).style(small(500)).ellipsis().color(p.fg_muted)),
            )
            .child(
                div().flex().flex_1().justify_end().child(
                    div()
                        .flex_none()
                        .w(px(columns.origin))
                        .child(text(origin.say(cx)).style(small(430)).color(p.fg_2)),
                ),
            )
            .children(touch.ring_inside(6., cx));
        let other = term.other().map(|other| self.other(key, other, window, cx));
        let drop = {
            let term = term.clone();
            let name = format!("{}: {}", words::REMOVE.say(cx), term.source);
            icon_button(SharedString::from(format!("drop-{key}")), Icon::Trash, name)
                .danger()
                .on_click(
                    cx.listener(move |screen, _, _, cx| screen.act(Act::Drop(term.clone()), cx)),
                )
        };
        lists::row(key, height, 14., cx)
            .gap(px(10.))
            .child(open)
            .child(div().flex_none().w(px(182.)).children(other))
            .child(drop)
            .into_any_element()
    }

    /// What moru.gg calls it, to be taken from there.
    fn other(
        &self,
        key: &SharedString,
        other: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = SharedString::from(format!("use-{key}"));
        let touch = Touch::on(id.clone(), window, cx);
        let p = cx.colors();
        let words = text(words::on_site(other, cx))
            .style(Type::of(13., 450, 18.))
            .color(touch.shade(p.fg_2, p.fg));
        let words = match touch.over > 0. {
            true => words.underlined(),
            false => words,
        };
        let name = format!("{}: {other}", words::USE_THIS_NAME.say(cx));
        let (key, other) = (key.clone(), other.clone());
        pressable(id, name, &touch, cx)
            .on_click(cx.listener(move |screen, _, window, cx| {
                screen.begin_edit(&key, Some(other.clone()), window, cx)
            }))
            .relative()
            .py(px(6.))
            .child(words.end().ellipsis())
            .children(touch.ring(4., cx))
    }

    fn editing(
        &self,
        edit: &Edit,
        height: f32,
        columns: Columns,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = cx.colors();
        let source = text(edit.term.source.clone()).style(NAME).ellipsis();
        let choose = cx.processor(|screen, at: usize, _, cx| {
            let pack = screen.choices.get(at).and_then(|of| of.pack.clone());
            if let Some(edit) = &mut screen.edit {
                edit.pack = pack;
            }
            cx.notify();
        });
        let packs = self
            .packs("edit-pack", edit.pack.as_ref(), columns, cx)
            .on_choose(choose);
        let save = button("save-term", words::SAVE_NAME.say(cx))
            .small()
            .primary()
            .busy(edit.saves.is_some() && self.is_saving(cx))
            .on_click(cx.listener(|screen, _, window, cx| screen.save(window, cx)));
        let close = button("end-edit", common::CLOSE.say(cx))
            .small()
            .ghost()
            .on_click(cx.listener(|screen, _, window, cx| screen.end_edit(window, cx)));
        div()
            .key_context("TermEdit")
            .flex()
            .items_center()
            .w_full()
            .h(px(height))
            .gap(px(10.))
            .px(px(14.))
            .bg(p.surface_2)
            .border_b_1()
            .border_color(p.line_soft)
            .child(columns.name().child(source.color(p.fg_2)))
            .child(arrow(cx))
            .child(columns.name().child(edit.target.clone()))
            .child(packs)
            .child(div().flex_1())
            .child(save)
            .child(close)
    }

    /// The first one of all, once somebody wants to write it.
    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begins = true;
        window.focus(&self.source.focus_handle(cx), cx);
        cx.notify();
    }

    fn list(&self, terms: Option<&Terms>, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let number = terms.map(|terms| terms.list.len());
        let head = lists::head(
            common::TERMS.say(cx),
            number,
            Some(words::TERMS_ARE.say(cx)),
            &self.search,
            window,
            cx,
        );
        let columns = Columns::of(window);
        let rows = match terms {
            None => lists::waiting().into_any_element(),
            Some(_) if self.lines.is_empty() && !self.search.read(cx).words().is_empty() => {
                let clear = cx.listener(|screen, _: &ClickEvent, window, cx| {
                    lists::clear(&screen.search, window, cx)
                });
                lists::nothing(&self.search, false, clear, window, cx).into_any_element()
            }
            Some(_) => {
                let screen = cx.entity();
                let height = lists::height(45., 41., window);
                rows(
                    "terms",
                    self.lines.len(),
                    self.turn,
                    move |_| px(height),
                    move |ix, window, cx| {
                        screen.update(cx, |screen, cx| screen.row(ix, window, cx))
                    },
                )
                .into_any_element()
            }
        };
        lists::shell(cx)
            .child(head)
            .child(self.adding(columns, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll("all-terms", &self.scroll).child(rows)),
            )
    }
}

/// All packs, those that are here, and those some term is for that aren't.
fn choices(terms: &Terms, everywhere: SharedString) -> Vec<Choice> {
    let mut choices = vec![Choice {
        pack: None,
        name: everywhere,
    }];
    let here = terms.packs.iter().map(|pack| (&pack.key, &pack.name));
    let named = terms.list.iter().filter_map(|term| term.pack.as_ref());
    for (key, name) in here.chain(named.map(|key| (key, key))) {
        if choices.iter().all(|known| known.pack.as_ref() != Some(key)) {
            choices.push(Choice {
                pack: Some(key.clone()),
                name: name.clone(),
            });
        }
    }
    choices
}

impl Render for Glossary {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let terms = self.terms.clone();
        let is_unreadable = self.desk.read(cx).is_unreadable();
        let page = match &terms {
            None if is_unreadable => {
                let again = button("again", common::RETRY.say(cx))
                    .icon(Icon::Refresh)
                    .primary()
                    .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Come, cx)));
                let blank = stuck("unreadable", Icon::Alert, words::UNREADABLE.say(cx));
                let blank = blank.action(again);
                single("no-glossary", &self.scroll)
                    .most(560.)
                    .child(blank)
                    .into_any_element()
            }
            Some(terms) if terms.list.is_empty() && !self.begins => {
                let begin = button("begin", words::ADD_TERM.say(cx))
                    .icon(Icon::Plus)
                    .primary()
                    .on_click(cx.listener(|screen, _, window, cx| screen.begin(window, cx)));
                let blank = blank("no-terms", Icon::Book, words::NO_TERMS.say(cx))
                    .says(words::no_terms_are(&terms.languages.1, cx))
                    .action(begin);
                single("empty-terms", &self.scroll)
                    .most(560.)
                    .child(blank)
                    .into_any_element()
            }
            terms => lists::page(1080., Breadth::Table, window)
                .child(self.list(terms.as_deref(), window, cx))
                .into_any_element(),
        };
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|screen, _: &Close, window, cx| screen.end_edit(window, cx)))
            .size_full()
            .child(page)
    }
}
