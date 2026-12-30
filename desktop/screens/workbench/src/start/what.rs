//! What of a pack is translated: the kinds of text beside its mods. Nothing is decided before somebody says so.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, WeakEntity, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use moru_frame::Desk;
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Touch, Type, button, checkbox, icon, is_short, plate,
    pressable, question, rows, saying, scroll, text, waits,
};

use super::{ais, offer, quote};
use crate::{
    Workbench,
    data::{Act, Blocked, Cost, Purpose, Scope, Source, Stage, Start},
    figures::count,
    scope::{self, KindRow, UnitRow},
    words,
};

pub struct What {
    desk: Entity<Desk<dyn Source>>,
    screen: WeakEntity<Workbench>,
    pack: SharedString,
    start: Option<Arc<Start>>,
    /// What would be left out.
    draft: Scope,
    kinds: Vec<KindRow>,
    units: Vec<UnitRow>,
    /// Their names, small, for the search.
    names: Vec<String>,
    /// Places among the units, as the search leaves them.
    found: Vec<usize>,
    /// Goes up when another row may stand at a place.
    turn: u64,
    search: Entity<Field>,
    scroll: ScrollHandle,
    _watch: [Subscription; 2],
}

/// Whether something is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    In,
    Out,
    /// Out because of something else, and pressing it changes nothing.
    Held,
}

type Cx<'a> = Context<'a, What>;

impl What {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        screen: WeakEntity<Workbench>,
        pack: SharedString,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let hint = words::FIND_MOD.say(cx);
        let search = cx.new(|cx| {
            let field = Field::new("find-mod", hint, window, cx);
            field.search().high(42.).set_in()
        });
        let watch = [
            cx.observe(&desk, |what, _, cx| what.follow(cx)),
            cx.subscribe(&search, |what, _, event, cx| {
                if matches!(event, FieldEvent::Changed) {
                    what.scroll.set_offset(Default::default());
                    what.find(cx)
                }
            }),
        ];
        let mut what = Self {
            desk,
            screen,
            pack,
            start: None,
            draft: Scope::default(),
            kinds: Vec::new(),
            units: Vec::new(),
            names: Vec::new(),
            found: Vec::new(),
            turn: 0,
            search,
            scroll: ScrollHandle::new(),
            _watch: watch,
        };
        what.follow(cx);
        if let Some(start) = &what.start {
            what.draft = start.scope.clone();
        }
        what.sort(cx);
        what
    }

    /// Takes over what the desk has now. What somebody has chosen here stays.
    fn follow(&mut self, cx: &mut Cx) {
        let start = match self.desk.read(cx).stage(&self.pack) {
            Stage::Start(start) => Some(start),
            _ => None,
        };
        let units = |start: &Option<Arc<Start>>| start.as_ref().map(|start| start.units.clone());
        let is_same = match (units(&self.start), units(&start)) {
            (Some(old), Some(new)) => Arc::ptr_eq(&old, &new),
            (None, None) => true,
            _ => false,
        };
        self.start = start;
        if is_same {
            return cx.notify();
        }
        let units = self.start.iter().flat_map(|start| start.units.iter());
        self.names = units
            .map(|unit| {
                let name = scope::unit_name(unit, cx);
                let ids = unit.ids.iter().map(|id| id.as_ref());
                let names: Vec<&str> = std::iter::once(name.as_ref()).chain(ids).collect();
                names.join("\n").to_lowercase()
            })
            .collect();
        self.sort(cx);
    }

    /// What the choice makes of every row.
    fn sort(&mut self, cx: &mut Cx) {
        if let Some(start) = &self.start {
            self.kinds = scope::kind_rows(&start.units, start.pictures, &self.draft);
            self.units = scope::unit_rows(&start.units, &self.draft);
            // A place that is no mod has text of one kind, and is chosen by that.
            let is_mod = |row: &UnitRow| !start.units[row.unit].ids.is_empty();
            if self.units.iter().any(is_mod) {
                self.units.retain(is_mod);
            }
        }
        self.find(cx);
    }

    fn find(&mut self, cx: &mut Cx) {
        let wanted = self.search.read(cx).words().trim().to_lowercase();
        let names = &self.names;
        self.found = (0..self.units.len())
            .filter(|ix| names[self.units[*ix].unit].contains(&wanted))
            .collect();
        self.turn += 1;
        cx.notify();
    }

    fn change(&mut self, draft: Scope, cx: &mut Cx) {
        self.draft = draft.clone();
        self.sort(cx);
        self.act(Act::PriceScope(draft), cx);
    }

    fn turn_kinds(&mut self, which: &[Purpose], out: bool, cx: &mut Cx) {
        let draft = scope::with_purposes(&self.draft, which, out);
        self.change(draft, cx);
    }

    fn turn_units(&mut self, which: &[usize], out: bool, cx: &mut Cx) {
        if let Some(start) = &self.start {
            let draft = scope::with_units(&start.units, &self.draft, which, out);
            self.change(draft, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.screen
            .update(cx, |screen, cx| screen.act(act, cx))
            .ok();
    }

    fn take(&mut self, window: &mut Window, cx: &mut Cx) {
        let draft = self.draft.clone();
        let changes = self
            .start
            .as_ref()
            .is_some_and(|start| start.scope != draft);
        let take = |screen: &mut Workbench, cx: &mut Context<Workbench>| {
            if changes {
                screen.act(Act::SetScope(draft), cx)
            }
            screen.step_back_from_page(window, cx);
        };
        self.screen.update(cx, take).ok();
    }

    /// What that would come to. The desk works it out for whatever was asked about last.
    fn cost<'a>(&self, start: &'a Start) -> Option<&'a Cost> {
        if self.draft == start.scope {
            let offer = offer(start).filter(|_| start.blocked != Some(Blocked::Counting))?;
            return Some(quote(offer, start.slow).0);
        }
        let draft = start.draft.as_ref();
        draft
            .filter(|draft| draft.scope == self.draft)?
            .cost
            .as_ref()
    }

    fn kind_list(&self, is_short: bool, window: &mut Window, cx: &mut Cx) -> Div {
        let last = self.kinds.len().saturating_sub(1);
        let kinds = self.kinds.clone();
        let lines: Vec<_> = kinds
            .into_iter()
            .enumerate()
            .map(|(ix, row)| {
                let purpose = row.purpose;
                let note = match purpose {
                    Purpose::Pictures => SharedString::default(),
                    _ => words::counted(words::LINES, "n", row.lines, cx),
                };
                let is = if row.out { Is::Out } else { Is::In };
                let line = Line {
                    id: format!("kind-{purpose:?}"),
                    name: words::purpose(purpose).say(cx),
                    note,
                    is,
                    height: if is_short { 35. } else { 43. },
                    is_first: ix == 0,
                    is_last: ix == last,
                };
                line.draw(
                    move |what, cx| what.turn_kinds(&[purpose], is == Is::In, cx),
                    window,
                    cx,
                )
            })
            .collect();
        plate(cx)
            .border_color(cx.colors().line)
            .flex()
            .flex_col()
            .children(lines)
    }

    fn unit_list(&self, is_short: bool, cx: &mut Cx) -> Div {
        let (high, row_high) = if is_short { (168., 33.) } else { (215., 36.) };
        let what = cx.entity();
        let count = self.found.len();
        let list = rows(
            "units",
            count,
            self.turn,
            move |_| px(row_high),
            move |ix, window, cx| {
                what.update(cx, |what, cx| what.unit_line(ix, row_high, window, cx))
            },
        );
        let nothing = (count == 0).then(|| {
            text(words::NO_SUCH_MOD.say(cx))
                .style(Type::of(14., 400, 21.))
                .color(cx.colors().fg_muted)
        });
        let edge = cx.colors().line;
        let inside = plate(cx).border_color(edge).child(self.search.clone());
        inside.child(
            div()
                .h(px(high))
                .border_t_1()
                .border_color(edge)
                .child(match nothing {
                    Some(nothing) => div().px(px(16.)).py(px(12.)).child(nothing),
                    None => div()
                        .size_full()
                        .child(scroll("units-scroll", &self.scroll).child(list)),
                }),
        )
    }

    fn unit_line(&self, ix: usize, height: f32, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let row = self.found.get(ix).and_then(|at| self.units.get(*at));
        let (Some(start), Some(row)) = (&self.start, row) else {
            return div().into_any_element();
        };
        let unit = row.unit;
        let is = match (row.out, row.held) {
            (false, _) => Is::In,
            (true, false) => Is::Out,
            (true, true) => Is::Held,
        };
        let line = Line {
            id: format!("unit-{unit}"),
            name: scope::unit_name(&start.units[unit], cx),
            note: words::counted(words::LINES, "n", row.lines, cx),
            is,
            height,
            is_first: ix == 0,
            is_last: false,
        };
        line.draw(
            move |what, cx| what.turn_units(&[unit], is == Is::In, cx),
            window,
            cx,
        )
    }

    /// The AI, how much is in, and what that would cost.
    fn total(&self, start: &Start, lines: usize, pictures: usize, is_short: bool, cx: &App) -> Div {
        let p = cx.colors();
        let line = |weight| Type::of(if is_short { 14. } else { 15. }, weight, 24.);
        let plain = |words: SharedString| text(words).style(line(400)).tabular().color(p.fg_2);
        let strong = |words: SharedString| text(words).style(line(640)).tabular().color(p.fg);
        let ai = start.ais.iter().find(|one| one.ai.in_use).map(|one| {
            let model = offer(start).map(|offer| &offer.model);
            let model = model.or(one.ai.model.as_ref()).map(|model| &**model);
            plain(ais::called(&one.ai, model, cx))
        });
        let chosen = strong(words::counted(words::LINES_CHOSEN, "n", lines, cx));
        let pictures = (pictures > 0).then(|| {
            let pictures = words::counted(words::SO_MANY_PICTURES, "n", pictures, cx);
            plain(format!("+ {pictures}").into())
        });
        let price = self.cost(start).map(|cost| match (lines, cost.usd) {
            (0, None) => words::PICTURES_COST.say(cx),
            _ => super::care::takes(cost, None, cx).0,
        });
        let end = match price {
            Some(price) => strong(price).into_any_element(),
            None => waits("price").into_any_element(),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(if is_short { 8. } else { 12. }))
            .mt(px(if is_short { 6. } else { 20. }))
            .children(ai)
            .child(chosen)
            .children(pictures)
            .when(lines + pictures_of(start, &self.draft) > 0, |line| {
                line.child(div().ml_auto().child(end))
            })
    }
}

/// How many pictures are read for their words.
fn pictures_of(start: &Start, scope: &Scope) -> usize {
    match scope.purposes.contains(&Purpose::Pictures) {
        true => 0,
        false => start.pictures,
    }
}

/// A row of either list: a box, what it is, and how many lines.
struct Line {
    id: String,
    name: SharedString,
    note: SharedString,
    is: Is,
    height: f32,
    is_first: bool,
    is_last: bool,
}

impl Line {
    fn draw(
        self,
        turn: impl Fn(&mut What, &mut Cx) + 'static,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let touch = Touch::on(self.id.clone(), window, cx);
        let p = cx.colors();
        let is_held = self.is == Is::Held;
        let ground = touch.shade(p.surface, if is_held { p.surface } else { p.surface_2 });
        let row = pressable(self.id.clone(), self.name.clone(), &touch, cx)
            .role(Role::CheckBox)
            .aria_toggled(match self.is {
                Is::In => Toggled::True,
                Is::Out | Is::Held => Toggled::False,
            })
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .w_full()
            .h(px(self.height))
            .px(px(16.))
            .bg(ground)
            .debug_selector({
                let id = self.id.clone();
                move || id
            })
            .when(!self.is_first, |row| {
                row.border_t_1().border_color(p.line_soft)
            })
            .when(self.is_first, |row| row.rounded_t(px(9.)))
            .when(self.is_last, |row| row.rounded_b(px(9.)));
        let row = match is_held {
            true => row.opacity(0.48).cursor_not_allowed(),
            false => row.on_click(cx.listener(move |what, _: &ClickEvent, _, cx| turn(what, cx))),
        };
        row.child(
            checkbox("box", self.name.clone(), self.is == Is::In)
                .large()
                .still(),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(self.name).style(Type::of(15., 400, 22.)).ellipsis()),
        )
        .child(
            text(self.note)
                .style(Type::of(14., 500, 18.))
                .tabular()
                .color(p.fg_muted),
        )
        .children(touch.ring_inside(6., cx))
        .into_any_element()
    }
}

/// The name of a list, and what turns all of it.
fn head(
    id: &'static str,
    title: SharedString,
    all_in: Option<bool>,
    is_short: bool,
    turn: impl Fn(&mut What, bool, &mut Cx) + 'static,
    cx: &mut Cx,
) -> Div {
    let turns = all_in.map(|all_in| {
        let word = if all_in {
            words::ALL_OUT
        } else {
            words::ALL_IN
        };
        button(id, word.say(cx))
            .link()
            .on_click(cx.listener(move |what, _, _, cx| turn(what, all_in, cx)))
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .h(px(if is_short { 32. } else { 38. }))
        .child(
            div()
                .min_w_0()
                .child(text(title).style(Type::of(16., 640, 22.)).ellipsis()),
        )
        .children(turns)
}

fn hint(sign: Icon, words: SharedString, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(sign, 16., p.fg_muted))
        .child(
            div().min_w_0().child(
                text(words)
                    .style(Type::of(14., 400, 21.))
                    .tabular()
                    .wrap()
                    .color(p.fg_muted),
            ),
        )
}

impl Render for What {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let Some(start) = self.start.clone() else {
            return div();
        };
        let is_short = is_short(window);
        let page = div()
            .flex()
            .flex_col()
            .child(question(words::WHAT_TITLE.say(cx), window))
            .child(saying(words::WHAT_HOW.say(cx), window, cx));
        if start.units.is_empty() {
            return page.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(280.))
                    .child(waits("units")),
            );
        }
        let lines = scope::lines_in(&start.units, &self.draft);
        let pictures = pictures_of(&start, &self.draft);
        let kinds_in = (!self.kinds.is_empty()).then(|| self.kinds.iter().all(|row| !row.out));
        let kinds_head = head(
            "all-kinds",
            words::KIND.say(cx),
            kinds_in,
            is_short,
            |what, out, cx| {
                let all: Vec<_> = what.kinds.iter().map(|row| row.purpose).collect();
                what.turn_kinds(&all, out, cx)
            },
            cx,
        );
        let mut found = self.found.iter().map(|at| &self.units[*at]);
        let units_in = (!self.found.is_empty()).then(|| found.all(|row| !row.out));
        let from = words::game_language(&start.source, cx);
        let units_head = head(
            "all-mods",
            words::fill(words::MODS_WITH_MOST, &[("from", &from)], cx),
            units_in,
            is_short,
            |what, out, cx| {
                let all: Vec<_> = what.found.iter().map(|at| what.units[*at].unit).collect();
                what.turn_units(&all, out, cx)
            },
            cx,
        );
        let pictures_hint = (start.pictures > 0).then(|| {
            let words = match start.all_pictures {
                Some(all) => words::fill(
                    words::PICTURES_OF,
                    &[("all", &*count(all)), ("n", &*count(start.pictures))],
                    cx,
                ),
                None => words::counted(words::SO_MANY_PICTURES, "n", start.pictures, cx),
            };
            hint(Icon::Image, words, cx).mt(px(10.))
        });
        let unseen = (start.unseen > 0).then(|| {
            hint(
                Icon::Info,
                words::counted(words::UNSEEN, "n", start.unseen, cx),
                cx,
            )
        });
        let column = |share: f32| {
            let column = div().flex().flex_col().flex_basis(relative(0.)).min_w_0();
            column.flex_grow(share)
        };
        let (above, below) = if is_short { (8., 10.) } else { (20., 16.) };
        let is_empty = lines + pictures == 0;
        let word = match is_empty {
            true => words::NOTHING_CHOSEN,
            false => words::USE_CHOSEN,
        };
        page.child(
            div()
                .flex()
                .items_start()
                .gap(px(28.))
                .mt(px(above))
                .mb(px(below))
                .child(
                    column(1.)
                        .child(kinds_head)
                        .child(self.kind_list(is_short, window, cx))
                        .children(pictures_hint),
                )
                .child(
                    column(1.15)
                        .child(units_head)
                        .child(self.unit_list(is_short, cx)),
                ),
        )
        .children(unseen)
        .child(self.total(&start, lines, pictures, is_short, cx))
        .child(
            div().mt(px(if is_short { 7. } else { 12. })).child(
                button("take", word.say(cx))
                    .submit()
                    .disabled(is_empty)
                    .on_click(cx.listener(|what, _, window, cx| what.take(window, cx))),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use moru_frame::Language;
    use moru_ui::Tone;

    use super::*;
    use crate::sample::Sample;

    /// Where it stands is known once it was drawn there.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..2 {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_kind_is_left_out_and_comes_back_and_nothing_is_decided_by_that(cx: &mut TestAppContext) {
        cx.update(|cx| {
            moru_ui::init(Tone::Dark, cx).unwrap();
            moru_frame::words::init(Language::Korean, cx);
        });
        let mut sample = Sample::default();
        sample.show("start");
        let desk = cx.new(|_| Desk::new(Box::new(sample) as Box<dyn Source>));
        let mut whole = None;
        let (what, mut cx) = cx.add_window_view(|window, cx| {
            let screen = crate::sample::screen(desk.clone(), window, cx);
            let what = What::new(desk.clone(), screen.downgrade(), "pack".into(), window, cx);
            whole = Some(screen);
            what
        });
        let cx = &mut cx;
        let lines = |cx: &VisualTestContext| {
            what.read_with(cx, |what, _| {
                scope::lines_in(&what.start.as_ref().unwrap().units, &what.draft)
            })
        };
        let all = lines(cx);
        let press = |cx: &mut VisualTestContext| {
            settle(cx);
            let row = cx.debug_bounds("kind-Books").unwrap();
            cx.simulate_click(
                point(row.origin.x + px(30.), row.center().y),
                Modifiers::none(),
            );
            cx.run_until_parked();
            lines(cx)
        };
        assert!(press(cx) < all);
        assert_eq!(press(cx), all);
        press(cx);
        let stage = desk.read_with(cx, |desk, _| desk.stage("pack"));
        assert!(matches!(stage, Stage::Start(start) if start.scope == Scope::default()));
        drop(whole);
    }
}
