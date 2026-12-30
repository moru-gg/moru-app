//! Going over a finished translation: one line after the other, all of them in a table, as a map shows them, and on its
//! pictures.

mod boards;
mod drawn;
mod fonts;
mod index;
mod look;
mod names;
mod one;
mod pair;
mod parts;
mod pictures;
#[cfg(feature = "shots")]
pub mod poses;
mod scenes;
pub mod side;
mod table;
pub mod text;
pub mod tools;
mod typed;
mod words;

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyBinding, KeyDownEvent, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, actions, div, px,
};
use moru_frame::{Desk, Language, words::language};
use moru_ui::{
    Breadth, Button, Colors, Field, Icon, Margins, Room, Type, button, drawer, icon_button,
    is_short, one_of, plate, scroll, text,
};

use self::{
    fonts::Fonts,
    index::{Ix, Sheet},
    one::One,
    pictures::Pictures,
    scenes::Scenes,
    side::Side,
    table::Table,
    tools::Tools,
    typed::Typed,
    words as say,
};
use crate::{
    data::{
        Act, Kind, Pack, PayerKind, Source,
        review::{Busy, MapWaits, Refused, Review, RowId, Tool},
    },
    figures::count,
    parts::{Folds, is_small},
};

actions!(review, [TakeBack, ChooseAll, Find]);

pub(crate) fn bind_keys(cx: &mut App) {
    let on = Some("Review");
    let [back, all, find] = match cfg!(target_os = "macos") {
        true => ["cmd-z", "cmd-a", "cmd-f"],
        false => ["ctrl-z", "ctrl-a", "ctrl-f"],
    };
    cx.bind_keys([
        KeyBinding::new(back, TakeBack, on),
        KeyBinding::new(all, ChooseAll, on),
        KeyBinding::new(find, Find, on),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    One,
    All,
    Scenes,
    Pictures,
}

/// Up to this many lines nobody has to wait for what is worked out from them.
const AT_ONCE: usize = 1_500;

/// How long somebody stays before what it would cost is asked for. Who only passes by asks for nothing.
const LINGER: std::time::Duration = std::time::Duration::from_millis(250);

/// Which state of the lines something was worked out from.
type State = (u64, u64, Language);

pub struct Reviewing {
    desk: Entity<Desk<dyn Source>>,
    pack: SharedString,
    /// Out of the lines, to where one came from.
    leave: Leave,
    focus: FocusHandle,
    view: View,
    lines: Option<Arc<Sheet>>,
    from: Option<State>,
    working: Option<Task<()>>,
    scroll: ScrollHandle,
    unfolded: HashSet<&'static str>,
    one: One,
    table: Table,
    tools: Tools,
    side: Side,
    scenes: Scenes,
    wall: Pictures,
    typed: Typed,
    fonts: Fonts,
    /// What was asked for of each line's look, and which state of each picture.
    looks: HashMap<Ix, look::Asked>,
    /// The same of those that are seen in the game's letters.
    plain_looks: HashMap<Ix, look::Asked>,
    seen: HashMap<Ix, look::Seen>,
    pictures: HashMap<SharedString, u64>,
    /// Why the lines saved last were not taken.
    refused: Option<Refused>,
    heard: Option<Refused>,
    /// The lines whose price is being asked for, or was.
    asked: Vec<RowId>,
    asking: Option<Task<()>>,
    /// They go as soon as it is known that they cost nothing more.
    going: bool,
    _watch: Subscription,
}

type Cx<'a> = Context<'a, Reviewing>;
type Leave = Rc<dyn Fn(&mut Window, &mut App)>;

impl Folds for Reviewing {
    fn is_unfolded(&self, id: &str) -> bool {
        self.unfolded.contains(id)
    }

    fn unfold(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id);
        }
        cx.notify();
    }
}

impl Reviewing {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        pack: SharedString,
        leave: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = cx.observe_in(&desk, window, |review, _, window, cx| {
            review.follow(window, cx)
        });
        let mut review = Self {
            one: One::new(window, cx),
            table: Table::new(window, cx),
            tools: Tools::new(window, cx),
            side: Side::new(window, cx),
            scenes: Scenes::new(window, cx),
            wall: Pictures::new(window, cx),
            typed: Typed::default(),
            fonts: Fonts::default(),
            looks: HashMap::new(),
            plain_looks: HashMap::new(),
            seen: HashMap::new(),
            pictures: HashMap::new(),
            desk,
            pack,
            leave: Rc::new(leave),
            focus: cx.focus_handle(),
            view: View::One,
            lines: None,
            from: None,
            working: None,
            scroll: ScrollHandle::new(),
            unfolded: HashSet::new(),
            refused: None,
            heard: None,
            asked: Vec::new(),
            asking: None,
            going: false,
            _watch: watch,
        };
        window.focus(&review.focus, cx);
        review.follow(window, cx);
        review
    }

    fn review(&self, cx: &App) -> Option<Arc<Review>> {
        self.desk.read(cx).review(&self.pack)
    }

    fn of(&self, cx: &App) -> Arc<Pack> {
        self.desk.read(cx).stage(&self.pack).pack().clone()
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        let pack = self.pack.clone();
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(&pack, act)));
    }

    fn is_busy(&self, cx: &App) -> bool {
        self.review(cx).is_some_and(|review| review.busy.is_some())
    }

    /// Takes in what the lines are now.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(review) = self.review(cx) else {
            (self.lines, self.from) = (None, None);
            return;
        };
        self.tools.follow(&review);
        if review.refused != self.heard {
            self.heard = review.refused.clone();
            self.refused = review.refused.clone();
            self.one.shown = 2 * u8::from(self.refused.is_some());
        }
        self.follow_price(&review, cx);
        self.follow_fonts(&review);
        if self.fonts.is_behind(&review) {
            self.ask(cx);
        }
        // A look that has come may put lines together that stand on the same sign.
        self.lay_out_scenes(cx);
        let language = language(cx);
        let state = (review.reading, review.revision, language);
        if self.from == Some(state) {
            return;
        }
        if self
            .from
            .is_some_and(|(reading, ..)| reading != review.reading)
        {
            // Other lines: nothing that was chosen stands for anything any more.
            self.table.forget();
            self.typed.forget();
            self.one.forget();
            self.forget_looks();
        }
        self.from = Some(state);
        if review.rows.len() <= AT_ONCE {
            self.working = None;
            return self.take(Arc::new(Sheet::of(review, language)), window, cx);
        }
        let work = cx
            .background_executor()
            .spawn(async move { Arc::new(Sheet::of(review, language)) });
        self.working = Some(cx.spawn_in(window, async move |review, cx| {
            let lines = work.await;
            review
                .update_in(cx, |review, window, cx| review.take(lines, window, cx))
                .ok();
        }));
    }

    fn take(&mut self, lines: Arc<Sheet>, window: &mut Window, cx: &mut Context<Self>) {
        let any = !lines.review.rows.is_empty();
        if self.lines.is_none() && any && lines.open.is_empty() && self.view == View::One {
            self.view = View::All;
        }
        self.lines = any.then_some(lines);
        if let Some(review) = self.review(cx) {
            self.follow_fonts(&review);
        }
        self.follow_one(window, cx);
        self.follow_table(window, cx);
        self.typed.follow(self.lines.as_deref(), cx);
        self.sift(cx);
        self.lay_out_scenes(cx);
        self.ask(cx);
        cx.notify();
    }

    pub fn show(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        self.view = view;
        self.refused = None;
        self.scroll.set_offset(Default::default());
        window.focus(&self.focus, cx);
        self.lay_out_scenes(cx);
        self.ask(cx);
        cx.notify();
    }

    /// Gives a field its focus back while the list is on the way to it: one that isn't drawn yet loses it to the window.
    fn write_on(&self, field: &Entity<Field>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.contains_focused(window, cx) {
            let focus = field.focus_handle(cx);
            cx.defer_in(window, move |_, window, cx| window.focus(&focus, cx));
        }
    }

    /// Asks for what the line in view needs: its price, and how it looks.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let row = match self.view {
            View::One => self.one.row,
            View::All => self.table.open,
            _ => None,
        };
        if let Some(row) = row {
            self.look_at(row, cx);
        }
        let rows = match (self.view, self.tools.is_retranslating()) {
            (View::All, true) => self.chosen_ids(),
            _ => row
                .and_then(|row| Some(vec![self.lines.as_ref()?.row(row).id.clone()]))
                .unwrap_or_default(),
        };
        if rows != self.asked {
            self.going = false;
            self.asked = rows;
            self.asking = (!self.asked.is_empty()).then(|| {
                cx.spawn(async move |review, cx| {
                    cx.background_executor().timer(LINGER).await;
                    review.update(cx, |review, cx| review.ask_price(cx)).ok();
                })
            });
        }
    }

    fn ask_price(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        let known = |review: Arc<Review>| {
            review
                .price
                .as_ref()
                .is_some_and(|(rows, _)| *rows == self.asked)
        };
        if !self.asked.is_empty() && !self.review(cx).is_some_and(known) {
            self.act(Act::AskPrice(self.asked.clone()), cx)
        }
    }

    /// Translates these again. What somebody gets a bill for shows its price first, and the next press sends them.
    fn retranslate(&mut self, rows: Vec<RowId>, cx: &mut Context<Self>) {
        let review = self.review(cx);
        let price = review.as_ref().and_then(|review| review.price.as_ref());
        match price {
            Some((of, asked)) if *of == rows && asked.cost.is_some() => {
                self.act(Act::Prepare(Tool::Retranslate(rows)), cx)
            }
            _ => {
                self.asked = rows;
                self.ask_price(cx);
                self.going = true;
                if let Some(review) = self.review(cx) {
                    self.follow_price(&review, cx)
                }
            }
        }
    }

    fn follow_price(&mut self, review: &Review, cx: &mut Context<Self>) {
        let known = review
            .price
            .as_ref()
            .filter(|(rows, _)| *rows == self.asked);
        let Some((_, asked)) = known.filter(|_| self.going) else {
            return;
        };
        let Some(cost) = &asked.cost else {
            self.going = asked.problem.is_none();
            return;
        };
        self.going = false;
        if matches!(cost.payer.kind, PayerKind::Free | PayerKind::Plan) {
            self.act(Act::Prepare(Tool::Retranslate(self.asked.clone())), cx)
        }
    }

    /// Saves these as they are now, unless something speaks against it.
    fn save(&mut self, rows: Vec<(RowId, SharedString)>, cx: &mut Context<Self>) {
        if rows.is_empty() || self.is_busy(cx) {
            return;
        }
        (self.refused, self.heard) = (None, None);
        self.act(Act::Save(rows), cx)
    }

    /// Takes back what was saved last.
    fn take_back(&mut self, cx: &mut Context<Self>) {
        let review = self.review(cx).filter(|review| review.busy.is_none());
        let last = review.and_then(|review| last_batch(&review));
        if let Some(id) = last {
            self.close_tool(cx);
            self.act(Act::UndoBatch(id), cx)
        }
    }

    /// To where one looks for lines: of the table, unless what is seen has a search of its own.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == View::One {
            self.show(View::All, window, cx)
        }
        let search = match self.view {
            View::Scenes => &self.scenes.search,
            View::Pictures => &self.wall.search,
            _ => &self.table.search,
        };
        window.focus(&search.focus_handle(cx), cx);
        cx.notify();
    }

    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.close_tool(cx);
        self.forget_looks();
        self.act(Act::ReadAgain, cx)
    }

    /// All of them are asked for anew.
    fn forget_looks(&mut self) {
        self.looks.clear();
        self.plain_looks.clear();
        self.pictures.clear();
        self.seen.clear();
    }

    /// Closes one thing that lies over another; `false` when there is none.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let closed = match self.view {
            View::One if self.one.editing => {
                self.leave_one(window, cx);
                true
            }
            View::All if self.table.open.is_some() => {
                self.close_row(window, cx);
                true
            }
            View::Scenes | View::Pictures => {
                self.typed.drop_focused(self.lines.as_deref(), window, cx)
            }
            _ => false,
        };
        if closed {
            return true;
        }
        if self.side.open {
            self.open_side(false, window, cx);
            return true;
        }
        let has_tool = self.tools.kind.is_some() || self.tools.draft.is_some();
        if has_tool {
            self.close_tool(cx);
            window.focus(&self.focus, cx);
        }
        has_tool
    }

    /// Letters and arrows, while nothing is being written.
    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let writes =
            |context: &gpui::KeyContext| context.contains("Field") || context.contains("Select");
        let with = event.keystroke.modifiers;
        // No letter, so it goes on from line to line while one is being written.
        if event.keystroke.key == "f3" && self.view == View::All {
            self.go_to_boxed(with.shift, window, cx);
            return cx.stop_propagation();
        }
        if with.alt && matches!(event.keystroke.key.as_str(), "left" | "right") {
            if self.turn_place(event.keystroke.key == "left", cx) {
                cx.stop_propagation()
            }
            return;
        }
        let taken = with.control || with.alt || with.platform || with.function;
        if taken || window.context_stack().iter().any(writes) {
            return;
        }
        // The same key while a Korean keyboard is on.
        if matches!(event.keystroke.key.as_str(), "v" | "ㅍ") && self.turn_side(cx) {
            return cx.stop_propagation();
        }
        let done = match self.view {
            View::One => self.press_one(event, window, cx),
            View::All => self.press_table(event, window, cx),
            View::Scenes | View::Pictures => false,
        };
        if done {
            cx.stop_propagation()
        }
    }
}

fn last_batch(review: &Review) -> Option<u64> {
    let last = review.batches.iter().rev().find(|batch| !batch.undone)?;
    Some(last.id)
}

/// Why nothing can be pressed right now, if that is so.
fn doing(review: &Review, cx: &App) -> Option<SharedString> {
    match review.busy? {
        Busy::Reading => Some(say::READING.say(cx)),
        Busy::Preparing => Some(say::PREPARING.say(cx)),
        Busy::Saving => Some(say::SAVING.say(cx)),
        // That has a line of its own.
        Busy::Retranslating => None,
    }
}

/// What has to end before anything of the map is seen, if that is so.
fn before_map(review: &Review, cx: &App) -> Option<SharedString> {
    Some(match review.map_waits? {
        MapWaits::Reading(None) => say::READING_MAP.say(cx),
        MapWaits::Reading(Some(percent)) => {
            format!("{} {percent}%", say::READING_MAP.say(cx)).into()
        }
        MapWaits::OtherWork => say::PICTURE_BUSY.say(cx),
    })
}

impl Render for Reviewing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.from.is_some_and(|(.., of)| of != language(cx)) {
            self.follow(window, cx)
        }
        let review = self.review(cx);
        let small = is_small(window);
        let room = if small {
            Room::Compact
        } else {
            Room::of(window)
        };
        let head = self.head(review.as_deref(), cx).into_any_element();
        // Before they were read for the first time there are none, which is not the same as nothing to go over.
        let read =
            |review: &Arc<Review>| !review.rows.is_empty() || review.busy != Some(Busy::Reading);
        let ready = review.clone().filter(read).zip(self.lines.clone());
        // What is worked with stands still, and what there is to read scrolls beside or above it.
        let stands = match self.view {
            View::One => !self.has_tool(),
            View::All => !table::scrolls_whole(self, room, window, cx),
            _ => false,
        };
        let page = match ready {
            Some((review, lines)) if stands => {
                let mut parts = vec![head];
                match self.view {
                    View::All => parts.extend(table::view(self, &review, &lines, room, window, cx)),
                    _ => {
                        parts.extend(parts::trouble(self, &review, cx));
                        parts.extend(doing(&review, cx).map(|words| parts::doing(words, cx)));
                        let line = self.single(&review, &lines, room, window, cx);
                        // As high as it is itself, and never higher than the page.
                        let line = div().flex_1().min_h_0().child(line);
                        parts.push(line.into_any_element());
                    }
                }
                frame(window).h_full().children(parts).into_any_element()
            }
            ready => {
                let mut parts = vec![head];
                match &ready {
                    Some((review, lines)) if self.view == View::All => {
                        parts.extend(table::view(self, review, lines, room, window, cx))
                    }
                    Some((review, lines)) => {
                        parts.extend(parts::trouble(self, review, cx));
                        let now = doing(review, cx).or_else(|| match self.view {
                            View::Scenes => before_map(review, cx),
                            _ => None,
                        });
                        parts.extend(now.map(|words| parts::doing(words, cx)));
                        parts.push(match self.view {
                            View::Scenes => scenes::view(self, review, lines, room, window, cx),
                            View::Pictures => pictures::view(self, review, lines, room, cx),
                            _ => self
                                .single(review, lines, room, window, cx)
                                .into_any_element(),
                        });
                    }
                    None => {
                        let busy = review.as_ref().is_none_or(|review| review.busy.is_some());
                        let trouble = |review| parts::trouble(self, review, cx);
                        parts.extend(review.as_deref().and_then(trouble));
                        parts.push(reading(busy || self.working.is_some(), cx))
                    }
                }
                scroll("review", &self.scroll)
                    .child(frame(window).children(parts))
                    .into_any_element()
            }
        };
        let has_side = matches!(self.view, View::One | View::All);
        let side = has_side
            .then(|| review.zip(self.lines.clone()))
            .flatten()
            .map(|(review, lines)| {
                let body = side::body(self, &review, &lines, window, cx);
                drawer("review-side", 340., self.side.open).child(body)
            });
        div()
            .track_focus(&self.focus)
            .key_context("Review")
            .on_key_down(cx.listener(|review, event: &KeyDownEvent, window, cx| {
                review.press(event, window, cx)
            }))
            .on_action(cx.listener(|review, _: &TakeBack, _, cx| review.take_back(cx)))
            .on_action(cx.listener(|review, _: &ChooseAll, _, cx| review.choose_all(cx)))
            .on_action(cx.listener(|review, _: &Find, window, cx| review.find(window, cx)))
            .on_action(cx.listener(|review, _: &crate::Close, window, cx| {
                if !review.step_back(window, cx) {
                    cx.propagate()
                }
            }))
            .relative()
            .size_full()
            .child(page)
            .children(side)
    }
}

impl Reviewing {
    /// What the look of a line waits for. Among all the scenes that is said once, above them.
    fn awaited(&self, cx: &App) -> Option<SharedString> {
        if self.view == View::Scenes {
            return None;
        }
        let review = self.review(cx);
        let first = review.and_then(|review| before_map(&review, cx));
        Some(first.unwrap_or_else(|| say::LOOK_LOADING.say(cx)))
    }

    /// One is open, or what it has prepared is looked over.
    fn has_tool(&self) -> bool {
        self.tools.kind.is_some() || self.tools.draft.is_some()
    }

    /// The way out, which pack it is, and at the right what can be seen of it.
    fn head(&self, review: Option<&Review>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = cx.colors();
        let of = self.of(cx);
        let leave = self.leave.clone();
        let leave = icon_button("leave", Icon::ArrowLeft, crate::words::BACK.say(cx))
            .on_click(move |_, window, cx| leave(window, cx));
        let free = say::EDITS_ARE_FREE.say(cx);
        let about = review.map_or(free.clone(), |review| {
            let (source, target) = &review.languages;
            let languages = crate::words::from_into(source, target, cx);
            format!("{languages} / {free}").into()
        });
        let lines = self.lines.as_deref();
        let named = |word: moru_frame::Word, of: fn(&Sheet) -> usize| {
            let word = word.say(cx);
            match lines.map(of) {
                None | Some(0) => word,
                Some(number) => format!("{word} {}", count(number)).into(),
            }
        };
        let shows_world = of.map
            || lines.is_some_and(|lines| lines.kinds.iter().any(|(kind, _)| *kind == Kind::World));
        let shows_pictures = lines.is_some_and(|lines| !lines.pictures.is_empty());
        let mut views = vec![
            (View::One, named(say::ATTENTION, |lines| lines.open.len())),
            (
                View::All,
                named(say::ALL_LINES, |lines| lines.review.rows.len()),
            ),
        ];
        if shows_world {
            views.push((View::Scenes, say::MAP_SCENES.say(cx)));
        }
        if shows_pictures {
            views.push((
                View::Pictures,
                named(say::PICTURES, |lines| lines.pictures.len()),
            ));
        }
        let show = cx.processor(|review, view, window, cx| review.show(view, window, cx));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .pb(px(4.))
            .child(leave)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(3.))
                    .min_w_0()
                    .child(
                        text(of.name.clone())
                            .style(Type {
                                tracking: -0.02,
                                ..Type::of(21., 680, 28.)
                            })
                            .ellipsis()
                            .color(p.fg),
                    )
                    .child(
                        text(about)
                            .style(Type::of(13., 400, 18.))
                            .ellipsis()
                            .color(p.fg_muted),
                    ),
            )
            .child(
                one_of("view", views, self.view, show, cx)
                    .id("views")
                    .role(gpui::accesskit::Role::TabList)
                    .aria_label(say::REVIEW.say(cx)),
            )
    }

    /// The line that is looked at, under the tool that is being used.
    fn single(
        &mut self,
        review: &Arc<Review>,
        lines: &Arc<Sheet>,
        room: Room,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let tool = tools::view(self, review, lines, 0., window, cx);
        let card = one::view(self, review, lines, room, window, cx);
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .max_h_full()
            .gap(px(12.))
            .children(tool)
            .child(card)
    }

    /// Opens what was changed, beside the terms and what the AI put right.
    fn history_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        button(id, say::UNDO_HISTORY.say(cx))
            .icon(Icon::Undo)
            .on_click(cx.listener(|review, _, window, cx| {
                let shows = side::Shows::History;
                if !review.side.open {
                    review.show_beside(shows, cx);
                }
                review.open_side(!review.side.open, window, cx)
            }))
    }
}

/// How wide the lines are.
fn width(window: &Window) -> f32 {
    match Breadth::Table.of(window) {
        Some((_, width)) => width,
        None => Margins::page(Room::of(window)).width(window).into(),
    }
}

/// The page they are on, as high as what is in it.
fn frame(window: &Window) -> gpui::Div {
    let margins = Margins::page(Room::of(window));
    let (above, gap, below) = match is_short(window) {
        true => (margins.top.min(12.), 6., 12.),
        false => (margins.top, 10., 16.),
    };
    let page = div()
        .flex()
        .flex_col()
        .gap(px(gap))
        .pt(px(above))
        .pb(px(below));
    match Breadth::Table.of(window) {
        Some((left, width)) => page.ml(px(left)).w(px(width)),
        None => page
            .w_full()
            .max_w(px(margins.most))
            .mx_auto()
            .px(px(margins.sides)),
    }
}

/// While the lines are read; and what reads them again when that didn't work.
fn reading(busy: bool, cx: &mut Context<Reviewing>) -> AnyElement {
    let p = cx.colors();
    let frame = plate(cx)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(36.));
    match busy {
        true => frame
            .child(moru_ui::spinner(15., p.fg_muted, cx))
            .child(
                text(say::READING.say(cx))
                    .style(Type::SMALL)
                    .color(p.fg_muted),
            )
            .into_any_element(),
        false => frame
            .child(
                button("read-again", say::READ_AGAIN.say(cx))
                    .icon(Icon::Refresh)
                    .on_click(cx.listener(|review, _, _, cx| review.read_again(cx))),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, EntityInputHandler as _, TestAppContext, VisualTestContext};
    use moru_ui::Tone;

    use super::*;
    use crate::{data::review::RowStatus, sample::Sample};

    fn going_over(
        cx: &mut TestAppContext,
        lines: impl FnOnce(&mut Sample),
    ) -> (Entity<Reviewing>, VisualTestContext) {
        let mut sample = Sample::default();
        lines(&mut sample);
        cx.update(|cx| {
            moru_ui::init(Tone::Dark, cx).unwrap();
            moru_frame::words::init(Language::Korean, cx);
            bind_keys(cx);
            cx.bind_keys([KeyBinding::new("escape", crate::Close, Some("Review"))]);
        });
        let desk = cx.new(|_| Desk::new(Box::new(sample) as Box<dyn Source>));
        let (review, mut cx) = cx.add_window_view(|window, cx| {
            Reviewing::new(desk, "pack".into(), |_, _| {}, window, cx)
        });
        settle(&mut cx);
        (review, cx)
    }

    /// Lets what goes on away from the main thread arrive, and draws it.
    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }

    fn press(keys: &str, cx: &mut VisualTestContext) {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            settle(cx);
        }
    }

    /// The key of the line that is looked at, how many are left, and whether it is written in.
    fn at(review: &Entity<Reviewing>, cx: &VisualTestContext) -> (String, usize, bool) {
        review.read_with(cx, |review, _| {
            let lines = review.lines.as_ref().unwrap();
            let row = lines.row(review.one.row.unwrap());
            (row.id.key.to_string(), lines.open.len(), review.one.editing)
        })
    }

    #[gpui::test]
    fn a_line_is_corrected_with_a_korean_input_method(cx: &mut TestAppContext) {
        let (review, mut cx) = going_over(cx, |sample| sample.go_over("pack"));
        assert_eq!(at(&review, &cx), ("quest.12.desc".into(), 12, false));
        // K does nothing here: words that lack a placeholder can't be left as they are.
        press("k", &mut cx);
        assert_eq!(at(&review, &cx).1, 12);

        press("e ctrl-a", &mut cx);
        let field = review.read_with(&cx, |review, _| review.one.field.clone());
        let compose = |words: &str, cx: &mut VisualTestContext| {
            field.update_in(cx, |field, window, cx| {
                field.replace_and_mark_text_in_range(None, words, None, window, cx)
            });
            settle(cx);
        };
        for syllable in ["ㅋ", "코", "콩"] {
            compose(syllable, &mut cx);
        }
        // The keys that move and save are for the input method while a syllable is being made.
        press("ctrl-enter", &mut cx);
        assert_eq!(at(&review, &cx), ("quest.12.desc".into(), 12, true));
        field.update_in(&mut cx, |field, window, cx| {
            field.replace_text_in_range(None, "콩", window, cx)
        });
        settle(&mut cx);
        // Without its placeholder it isn't taken, and stays open.
        press("ctrl-enter", &mut cx);
        assert_eq!(at(&review, &cx), ("quest.12.desc".into(), 12, true));
        assert!(review.read_with(&cx, |review, _| review.refused.is_some()));

        cx.simulate_input(" %s");
        press("ctrl-enter", &mut cx);
        let (key, left, editing) = at(&review, &cx);
        assert_eq!((left, editing), (11, false));
        assert_ne!(key, "quest.12.desc");
        let saved = |cx: &VisualTestContext| {
            review.read_with(cx, |review, _| {
                let lines = review.lines.as_ref().unwrap();
                let row = lines
                    .review
                    .rows
                    .iter()
                    .find(|row| *row.id.key == *"quest.12.desc");
                row.unwrap().text.clone().unwrap()
            })
        };
        assert_eq!(saved(&cx), "콩 %s");
        press("ctrl-z", &mut cx);
        assert_eq!(at(&review, &cx).1, 12);
        assert_ne!(saved(&cx), "콩 %s");
    }

    #[gpui::test]
    fn the_keyboard_goes_through_what_is_left(cx: &mut TestAppContext) {
        let (review, mut cx) = going_over(cx, |sample| sample.go_over("pack"));
        press("right", &mut cx);
        let second = at(&review, &cx).0;
        press("left left", &mut cx);
        let last = at(&review, &cx).0;
        assert_ne!(second, last);
        // Kept as it is, it is settled, and the one before it is looked at next.
        press("k", &mut cx);
        assert_eq!(at(&review, &cx).1, 11);
        press("e escape", &mut cx);
        assert!(!at(&review, &cx).2);
        press("right", &mut cx);
        assert_eq!(at(&review, &cx).0, "quest.12.desc");
    }

    #[gpui::test]
    fn the_table_is_walked_chosen_from_and_written_in(cx: &mut TestAppContext) {
        let (review, mut cx) = going_over(cx, |sample| sample.go_over("pack"));
        review.update_in(&mut cx, |review, window, cx| {
            review.show(View::All, window, cx)
        });
        settle(&mut cx);
        // The head of the first file, then its lines.
        press("down down space down space", &mut cx);
        assert_eq!(review.read_with(&cx, |review, _| review.chosen()), [0, 1]);
        press("enter", &mut cx);
        let open = |cx: &VisualTestContext| review.read_with(cx, |review, _| review.table.open);
        assert_eq!(open(&cx), Some(1));
        press("escape", &mut cx);
        assert_eq!(open(&cx), None);
        // The keys are back in the list, and folding takes the lines of a file away.
        press("home left", &mut cx);
        let shown =
            |cx: &VisualTestContext| review.read_with(cx, |review, _| review.table.items.len());
        let folded = shown(&cx);
        press("right", &mut cx);
        assert_eq!(shown(&cx), folded + 3);
    }

    #[gpui::test]
    fn what_is_replaced_is_looked_at_before_it_is_saved(cx: &mut TestAppContext) {
        let (review, mut cx) = going_over(cx, |sample| sample.go_over("pack"));
        review.update_in(&mut cx, |review, window, cx| {
            review.show(View::All, window, cx);
            review.turn_tool(tools::Doing::Replace, window, cx);
        });
        settle(&mut cx);
        cx.simulate_input("유물 검");
        settle(&mut cx);
        press("enter", &mut cx);
        let changes = |cx: &VisualTestContext| {
            review.read_with(cx, |review, _| {
                review.tools.draft.as_ref().map(|draft| draft.changes.len())
            })
        };
        assert_eq!(changes(&cx), Some(160));
        press("escape", &mut cx);
        assert_eq!(changes(&cx), None);
    }

    #[gpui::test]
    fn twenty_thousand_lines_are_searched_and_only_a_few_built(cx: &mut TestAppContext) {
        let (review, mut cx) = going_over(cx, |sample| sample.go_over_many(20_000));
        review.update_in(&mut cx, |review, window, cx| {
            review.show(View::All, window, cx)
        });
        settle(&mut cx);
        let state = |cx: &VisualTestContext| {
            review.read_with(cx, |review, _| {
                let lines = review.lines.as_ref().unwrap();
                let rows = review.table.items.iter();
                let rows = rows
                    .filter(|item| matches!(item, index::Item::Row(_)))
                    .count();
                (lines.review.rows.len(), rows)
            })
        };
        assert_eq!(state(&cx), (20_000, 20_000));
        press("end", &mut cx);
        let last = review.read_with(&cx, |review, _| review.table.row());
        assert_eq!(last, Some(19_999));

        let began = std::time::Instant::now();
        let lines = review.read_with(&cx, |review, _| review.lines.clone().unwrap());
        let sieve = index::Sieve {
            words: "태엽 골렘 1999".into(),
            ..index::Sieve::default()
        };
        let groups = index::sift(&lines, &sieve, false);
        let sifted = began.elapsed();
        let found: usize = groups.iter().map(|group| group.rows.len()).sum();
        assert!(found > 0 && found < 20, "{found}");
        let began = std::time::Instant::now();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        println!(
            "20,000 lines: searched in {sifted:?}, drawn in {:?}",
            began.elapsed()
        );

        let failed = lines
            .review
            .rows
            .iter()
            .filter(|row| row.status == RowStatus::Failed);
        assert_eq!(failed.count(), lines.failed);
    }
}
