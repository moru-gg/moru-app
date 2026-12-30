//! A menu: what can be done with something. It opens where the pointer is or below a button, over all there is, and a line of it
//! can open another one beside it.

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, AppContext, AvailableSpace, Bounds, Context, Div, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Pixels, Point, Render, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, accesskit::Role, actions, anchored, canvas, deferred, div, point,
    prelude::FluentBuilder, px,
};

use crate::{
    button::{Button, button},
    color::Colors,
    drawer::{covers, shadow},
    field::{Field, FieldEvent},
    icon::{Icon, icon},
    motion::appearing,
    page::Room,
    text::{Type, text},
};

actions!(menu, [Up, Down, First, Last, Enter, Back, Take, Close]);

/// While somebody writes into a form of a menu, only what leaves it is for the menu.
const WRITING: &str = "MenuForm";

pub(crate) fn init(cx: &mut App) {
    let on = Some("Menu");
    cx.bind_keys([
        KeyBinding::new("up", Up, on),
        KeyBinding::new("down", Down, on),
        KeyBinding::new("home", First, on),
        KeyBinding::new("end", Last, on),
        KeyBinding::new("right", Enter, on),
        KeyBinding::new("left", Back, on),
        KeyBinding::new("enter", Take, on),
        KeyBinding::new("space", Take, on),
        KeyBinding::new("escape", Close, on),
        KeyBinding::new("tab", Close, on),
        KeyBinding::new("escape", Close, Some(WRITING)),
    ]);
}

const ROW: f32 = 32.;
/// Around the rows, without the edge.
const FRAME: f32 = 6.;
/// Between a menu and what it opens from: its button, or the line of another menu.
const APART: f32 = 5.;
/// How wide one is that opens beside another, and how high it gets before it scrolls.
const BESIDE: f32 = 208.;
const MOST: f32 = 340.;
/// It never touches the edge of the window.
const CLEAR: f32 = 8.;

type Act = Rc<dyn Fn(&mut Window, &mut App)>;
type Items = Rc<dyn Fn(&mut Window, &mut App) -> Vec<Item>>;

#[derive(Clone)]
enum What {
    Act(Act),
    More(Rc<[Item]>),
    Form(Form),
    Says,
    Line,
}

/// Something to write, and a button that takes it.
#[derive(Clone)]
struct Form {
    field: Entity<Field>,
    button: SharedString,
    act: Act,
}

/// One line of a menu.
#[derive(Clone)]
pub struct Item {
    label: SharedString,
    icon: Option<Icon>,
    behind: Option<SharedString>,
    checked: Option<bool>,
    is_marked: bool,
    is_first: bool,
    is_danger: bool,
    is_off: bool,
    what: What,
}

impl Item {
    fn of(label: impl Into<SharedString>, what: What) -> Self {
        Self {
            label: label.into(),
            icon: None,
            behind: None,
            checked: None,
            is_marked: false,
            is_first: false,
            is_danger: false,
            is_off: false,
            what,
        }
    }

    pub fn new(
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::of(label, What::Act(Rc::new(act)))
    }

    /// Opens another one beside it. In one that is beside already, it opens in its place.
    pub fn more(label: impl Into<SharedString>, items: Vec<Item>) -> Self {
        Self::of(label, What::More(items.into()))
    }

    /// Asks for something to be written: `label` says what, and the button says what becomes of it. Enter does the same.
    /// Alone in its menu it has the keyboard as soon as it is there.
    pub fn form(
        label: impl Into<SharedString>,
        field: Entity<Field>,
        button: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let form = Form {
            field,
            button: button.into(),
            act: Rc::new(act),
        };
        Self::of(label, What::Form(form))
    }

    /// Nothing to press: why something isn't here.
    pub fn says(words: impl Into<SharedString>) -> Self {
        Self::of(words, What::Says)
    }

    /// Between two groups of them.
    pub fn line() -> Self {
        Self::of(SharedString::default(), What::Line)
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The keys that do the same without the menu.
    pub fn keys(self, keys: impl Into<SharedString>) -> Self {
        self.value(keys)
    }

    /// How it stands now, at its end.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.behind = Some(value.into());
        self
    }

    /// One of several of which one is chosen, and whether it is that.
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    /// The same with the sign for it before the label, for a line that has something at its end. An icon in its place says that
    /// something is wrong there.
    pub fn marked(mut self, on: bool) -> Self {
        self.is_marked = true;
        self.checked(on)
    }

    /// The one thing somebody most likely wants.
    pub fn first(mut self) -> Self {
        self.is_first = true;
        self
    }

    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.is_off = disabled;
        self
    }

    fn can_be_taken(&self) -> bool {
        !self.is_off && !matches!(self.what, What::Line | What::Says)
    }

    fn inside(&self) -> Option<&Rc<[Item]>> {
        match &self.what {
            What::More(items) => Some(items),
            _ => None,
        }
    }
}

/// The forms in there and in everything it opens.
fn forms(items: &[Item]) -> Vec<Form> {
    let mut all = Vec::new();
    for item in items {
        match &item.what {
            What::Form(form) => all.push(form.clone()),
            What::More(items) => all.extend(forms(items)),
            _ => {}
        }
    }
    all
}

/// The next one that can be taken from the one at `at`, and around at the end.
fn next(items: &[Item], at: Option<usize>, is_down: bool) -> Option<usize> {
    let count = items.len();
    (1..=count)
        .map(|steps| match (at, is_down) {
            (Some(at), true) => (at + steps) % count,
            (Some(at), false) => (at + count - steps) % count,
            (None, true) => steps - 1,
            (None, false) => count - steps,
        })
        .find(|ix| items[*ix].can_be_taken())
}

/// It is no longer there, whether something was taken or not.
pub struct Closed;

#[derive(Clone, Copy)]
enum Place {
    Pointer(Point<Pixels>),
    Below(Bounds<Pixels>),
}

/// An open menu. Whoever opened it draws it and lets go of it when it says [`Closed`].
pub struct Menu {
    items: Rc<[Item]>,
    place: Place,
    /// Where it isn't as wide as most are.
    width: Option<f32>,
    /// It ends where its button does, though there is room beyond that.
    ends: bool,
    /// The line that the keys and the pointer are at.
    at: Option<usize>,
    /// Whether what is behind that line is open, and the line in there.
    inner: Option<Option<usize>>,
    /// Which line in there was gone into, so that what is behind that stands in its place.
    within: Option<usize>,
    /// Where that stands.
    beside: Bounds<Pixels>,
    focus: FocusHandle,
    before: Option<FocusHandle>,
    _watch: Vec<Subscription>,
}

impl EventEmitter<Closed> for Menu {}

impl Menu {
    pub fn open(
        at: Point<Pixels>,
        items: Vec<Item>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::opened(Place::Pointer(at), items, window, cx)
    }

    /// Below something that isn't a [`menu_button`]. A press on it while it is open shuts it, and is for whoever opened it.
    pub fn below(
        button: Bounds<Pixels>,
        items: Vec<Item>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::opened(Place::Below(button), items, window, cx)
    }

    fn opened(place: Place, items: Vec<Item>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let before = window.focused(cx);
        let by_keys = window.last_input_was_keyboard();
        let menu = cx.new(|cx| {
            let focus = cx.focus_handle();
            let forms = forms(&items).into_iter().map(|form| {
                let act = form.act;
                cx.subscribe_in(
                    &form.field,
                    window,
                    move |menu: &mut Self, _, event, window, cx| {
                        if *event == FieldEvent::Submitted {
                            menu.done(act.clone(), window, cx)
                        }
                    },
                )
            });
            let mut watch: Vec<_> = forms.collect();
            watch.push(cx.on_focus_out(&focus, window, |_, _, _, cx| cx.emit(Closed)));
            Self {
                at: by_keys.then(|| next(&items, None, true)).flatten(),
                items: items.into(),
                place,
                width: None,
                ends: false,
                inner: None,
                within: None,
                beside: Bounds::default(),
                before,
                focus,
                _watch: watch,
            }
        });
        let focus = menu.read(cx).focus.clone();
        window.focus(&focus, cx);
        menu
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = Some(width);
    }

    /// Lets it end where its button does, for a button at the right of what it belongs to.
    pub fn set_ends(&mut self, ends: bool) {
        self.ends = ends;
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_it = self.focus.contains_focused(window, cx);
        if let Some(before) = self.before.take().filter(|_| had_it) {
            window.focus(&before, cx);
        }
        cx.emit(Closed);
    }

    /// Something was taken.
    fn done(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        // What it does may well take this menu away.
        window.defer(cx, move |window, cx| act(window, cx));
    }

    /// Shuts what is open beside it, one after the other.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.within.take() {
            Some(ix) => self.inner = Some(Some(ix)),
            None => self.inner = None,
        }
        // From a form of it, if one was being filled in.
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// What is open behind the line it is at.
    fn inside(&self) -> Option<&Rc<[Item]>> {
        self.inner?;
        let beside = self.items.get(self.at?)?.inside()?;
        match self.within {
            Some(ix) => beside.get(ix)?.inside(),
            None => Some(beside),
        }
    }

    fn step(&mut self, is_down: bool, cx: &mut Context<Self>) {
        match (self.inside().cloned(), self.inner) {
            (Some(inside), Some(at @ Some(_))) => {
                self.inner = Some(next(&inside, at, is_down));
            }
            _ => {
                self.at = next(&self.items, self.at, is_down);
                (self.inner, self.within) = (None, None);
            }
        }
        cx.notify();
    }

    fn go_to_end(&mut self, is_last: bool, cx: &mut Context<Self>) {
        match (self.inside().cloned(), self.inner) {
            (Some(inside), Some(Some(_))) => self.inner = Some(next(&inside, None, !is_last)),
            _ => {
                self.at = next(&self.items, None, !is_last);
                (self.inner, self.within) = (None, None);
            }
        }
        cx.notify();
    }

    fn go_inside(&mut self, cx: &mut Context<Self>) {
        let inside = match self.inner {
            // Further in than beside there is nothing.
            Some(Some(ix)) if self.within.is_none() => {
                let inside = self.inside().and_then(|inside| inside[ix].inside());
                if inside.is_none() {
                    return;
                }
                self.within = Some(ix);
                self.inside()
            }
            Some(Some(_)) => return,
            _ => self.at.and_then(|at| self.items[at].inside()),
        };
        if let Some(first) = inside.map(|inside| next(inside, None, true)) {
            self.inner = Some(first);
            cx.notify();
        }
    }

    /// The pointer is at a line: `is_inner`, at one of those that opened beside it.
    fn point_at(&mut self, ix: usize, is_inner: bool, cx: &mut Context<Self>) {
        let seen = (self.at, self.inner);
        if is_inner {
            self.inner = Some(Some(ix));
        } else if self.within.is_none() {
            let item = &self.items[ix];
            let opens = item.can_be_taken() && item.inside().is_some();
            self.at = Some(ix);
            self.inner = opens.then_some(None);
        }
        if seen != (self.at, self.inner) {
            cx.notify();
        }
    }

    fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = match (self.inside(), self.inner) {
            (Some(inside), Some(Some(at))) => inside.get(at),
            _ => self.at.and_then(|at| self.items.get(at)),
        };
        let Some(line) = line.filter(|line| line.can_be_taken()) else {
            return;
        };
        match &line.what {
            What::Act(act) => {
                let act = act.clone();
                self.done(act, window, cx);
            }
            What::Form(form) => {
                let field = form.field.focus_handle(cx);
                window.focus(&field, cx);
            }
            What::More(_) => self.go_inside(cx),
            What::Says | What::Line => {}
        }
    }

    /// Whether somebody is filling in a form of it.
    fn is_writing(&self, window: &Window, cx: &App) -> bool {
        !self.focus.is_focused(window) && self.focus.contains_focused(window, cx)
    }

    fn panel(
        &self,
        items: &Rc<[Item]>,
        is_inner: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let at = match is_inner {
            true => self.inner.flatten(),
            false => self.at,
        };
        let is_alone = items.iter().filter(|item| item.can_be_taken()).count() == 1;
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(ix, item)| match &item.what {
                What::Line => {
                    let line = div().flex_none().h(px(1.)).my(px(4.));
                    line.bg(cx.colors().line).into_any_element()
                }
                What::Says => says(item, window, cx),
                What::Form(form) => self.form(ix, item, form, is_alone, window, cx),
                What::Act(_) | What::More(_) => {
                    self.row(ix, item, at == Some(ix), is_inner, window, cx)
                }
            })
            .collect();
        let (width, most) = match (is_inner, Room::of(window).is_compact()) {
            (true, _) => (BESIDE, px(MOST)),
            (false, true) => (210., window.viewport_size().height - px(CLEAR * 2.)),
            (false, false) => (230., window.viewport_size().height - px(CLEAR * 2.)),
        };
        let width = self.width.filter(|_| !is_inner).unwrap_or(width);
        let p = cx.colors();
        div()
            .w(px(width))
            .rounded(px(10.))
            .bg(p.surface)
            .text_color(p.fg)
            .border_1()
            .border_color(p.line_strong)
            .shadow(shadow(p))
            .occlude()
            .children(covers())
            .child(
                div()
                    .id(if is_inner { "inner" } else { "lines" })
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .max_h(most)
                    .p(px(FRAME))
                    .overflow_y_scroll()
                    .children(rows),
            )
    }

    fn form(
        &self,
        ix: usize,
        item: &Item,
        form: &Form,
        is_alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if is_alone {
            let is_new = window.use_keyed_state(("form", ix), cx, |_, _| true);
            if is_new.update(cx, |is_new, _| std::mem::take(is_new)) {
                let field = form.field.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&field, cx));
            }
        }
        let act = form.act.clone();
        let label = text(item.label.clone()).style(Type::of(14., 550, 20.));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .p(px(FRAME))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label.wrap())
                    .child(form.field.clone()),
            )
            .child(
                button(("take", ix), form.button.clone())
                    .in_row()
                    .wide()
                    .on_click(
                        cx.listener(move |menu, _, window, cx| menu.done(act.clone(), window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn row(
        &self,
        ix: usize,
        item: &Item,
        is_at: bool,
        is_inner: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // What stands open beside it hangs on its line.
        let beside = self.inside().filter(|_| is_at && !is_inner).cloned();
        let beside = beside.map(|inside| {
            let menu = cx.entity();
            let place = canvas(
                move |bounds, _, cx| menu.update(cx, |menu, _| menu.beside = bounds),
                |_, _, _, _| {},
            );
            let panel = self.panel(&inside, true, window, cx);
            panel.child(place.absolute().inset_0())
        });
        let p = cx.colors();
        let is_on = item.checked == Some(true);
        let color = match item {
            Item { is_off: true, .. } => p.fg_muted,
            Item { is_first: true, .. } => p.on_sage,
            Item {
                is_danger: true, ..
            } => p.danger,
            _ if is_on => p.ok,
            _ => p.fg,
        };
        let ground = match (item.is_first && !item.is_off, is_on, is_at && !item.is_off) {
            (true, _, true) => Some(p.sage_strong),
            (true, _, false) => Some(p.sage),
            (false, true, _) => Some(p.sage_soft),
            (false, false, true) => Some(p.surface_2),
            (false, false, false) => None,
        };
        let faint = if item.is_first { p.on_sage } else { p.fg_muted };
        // A narrow one has just enough room for a line that says how something stands and opens more of it.
        let is_narrow = Room::of(window).is_compact();
        let is_tight = is_narrow && item.behind.is_some() && item.inside().is_some();
        let end = match (item.inside(), is_on && !item.is_marked) {
            // What opens in the place of these isn't beside them.
            (Some(_), _) if is_inner => None,
            (Some(_), _) => {
                let ink = if item.is_first { p.on_sage } else { p.fg };
                let sign = div().flex_none().child(icon(Icon::ChevronRight, 16., ink));
                // Apart from what stands before it.
                let is_apart = item.behind.is_some() && !is_tight;
                Some(sign.when(is_apart, |sign| sign.ml(px(7.))))
            }
            (None, true) => Some(div().flex_none().child(icon(Icon::Check, 16., p.ok))),
            (None, false) => None,
        };
        let begin = match item.is_marked {
            true => {
                let mark = if is_on { Some(Icon::Check) } else { item.icon };
                let color = if is_on { p.ok } else { p.warn };
                let mark = mark.map(|mark| icon(mark, 16., color));
                Some(
                    div()
                        .flex_none()
                        .size(px(16.))
                        .children(mark)
                        .into_any_element(),
                )
            }
            false => item
                .icon
                .map(|mark| icon(mark, 16., color).into_any_element()),
        };
        div()
            .id((if is_inner { "inner" } else { "line" }, ix))
            .role(match item.checked {
                Some(_) => Role::MenuItemRadio,
                None => Role::MenuItem,
            })
            .aria_label(item.label.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if is_tight { 2. } else { 8. }))
            .min_h(px(ROW))
            .pl(px(10.))
            .pr(px(if is_tight { 7. } else { 10. }))
            .py(px(5.))
            .rounded(px(6.))
            .when_some(ground, |row, ground| row.bg(ground))
            .when(!item.is_off, |row| row.cursor_pointer())
            .on_mouse_move(cx.listener(move |menu, _, _, cx| {
                menu.point_at(ix, is_inner, cx);
                cx.stop_propagation();
            }))
            .on_click(cx.listener(move |menu, _, window, cx| {
                cx.stop_propagation();
                if !is_inner {
                    menu.within = None;
                }
                menu.point_at(ix, is_inner, cx);
                menu.take(window, cx);
            }))
            .children(begin.map(|mark| {
                let mark = div().flex_none().child(mark);
                mark.when(is_tight, |mark| mark.mr(px(6.)))
            }))
            .child(
                // A long line goes on in a second one.
                div().flex_1().min_w_0().child(
                    text(item.label.clone())
                        .style(Type::of(14., 550, 18.))
                        .wrap()
                        .color(color),
                ),
            )
            .children(item.behind.clone().map(|behind| {
                let behind = text(behind).style(Type::SMALL).medium().tabular();
                div().flex_none().child(behind.color(faint))
            }))
            .children(end)
            .children(beside.map(open_beside))
            .into_any_element()
    }
}

fn says(item: &Item, window: &Window, cx: &App) -> AnyElement {
    let color = cx.colors().fg_2;
    // In a narrow one the words need all of the line.
    let mark = item.icon.filter(|_| !Room::of(window).is_compact());
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .px(px(10.))
        .py(px(7.))
        .children(mark.map(|mark| icon(mark, 15., color)))
        .child(
            div().flex_1().min_w_0().child(
                text(item.label.clone())
                    .style(Type::SMALL)
                    .wrap()
                    .color(color),
            ),
        )
        .into_any_element()
}

/// Right of its line, or left of it where the window ends.
fn open_beside(panel: Div) -> impl IntoElement {
    canvas(
        move |line, window, cx| {
            let mut panel = anchored()
                .attach(line, Anchor::TopRight)
                .offset(point(px(FRAME + 1. + APART), px(-FRAME - 1.)))
                .snap_to_window_with_margin(px(CLEAR))
                .child(panel)
                .into_any_element();
            let room = window.viewport_size().map(AvailableSpace::Definite);
            panel.layout_as_root(room, window, cx);
            window.defer_draw(panel, Point::default(), 3, None);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items.clone();
        let place = self.place;
        let seen = appearing("menu", window, cx);
        let is_writing = self.is_writing(window, cx);
        let panel = self
            .panel(&items, false, window, cx)
            .id("menu")
            .role(Role::Menu)
            .opacity(seen)
            .track_focus(&self.focus)
            .key_context(if is_writing { WRITING } else { "Menu" })
            .on_action(cx.listener(|menu, _: &Up, _, cx| menu.step(false, cx)))
            .on_action(cx.listener(|menu, _: &Down, _, cx| menu.step(true, cx)))
            .on_action(cx.listener(|menu, _: &First, _, cx| menu.go_to_end(false, cx)))
            .on_action(cx.listener(|menu, _: &Last, _, cx| menu.go_to_end(true, cx)))
            .on_action(cx.listener(|menu, _: &Enter, _, cx| menu.go_inside(cx)))
            .on_action(cx.listener(|menu, _: &Back, window, cx| menu.step_back(window, cx)))
            .on_action(cx.listener(|menu, _: &Take, window, cx| menu.take(window, cx)))
            .on_action(cx.listener(|menu, _: &Close, window, cx| {
                let is_inside = matches!(menu.inner, Some(Some(_))) || menu.within.is_some();
                match is_inside || menu.is_writing(window, cx) {
                    true => menu.step_back(window, cx),
                    false => menu.close(window, cx),
                }
            }))
            .on_mouse_down_out(cx.listener(
                move |menu, event: &gpui::MouseDownEvent, window, cx| {
                    // Its button shuts it by the click that this press becomes.
                    let is_button = match place {
                        Place::Below(button) => button.contains(&event.position),
                        Place::Pointer(_) => false,
                    };
                    let is_beside = menu.inner.is_some() && menu.beside.contains(&event.position);
                    if !is_button && !is_beside {
                        menu.close(window, cx);
                    }
                },
            ));
        let anchored = match place {
            Place::Pointer(at) => anchored().position(at),
            Place::Below(button) => {
                let usual = Room::of(window).pick(210., 230., 230.);
                let width = self.width.unwrap_or(usual);
                let ends = button.left() + px(width + CLEAR);
                // Under a button at the right it ends where the button does.
                let begins = !self.ends && ends <= window.viewport_size().width;
                let (corner, anchor) = match begins {
                    true => (Anchor::BottomLeft, Anchor::TopLeft),
                    false => (Anchor::BottomRight, Anchor::TopRight),
                };
                anchored()
                    .attach(button, corner)
                    .anchor(anchor)
                    .offset(point(px(0.), px(APART)))
            }
        };
        let anchored = anchored.snap_to_window_with_margin(px(CLEAR));
        deferred(anchored.child(panel)).with_priority(2)
    }
}

/// What a button has open.
#[derive(Default)]
struct Opened {
    menu: Option<Entity<Menu>>,
    button: Bounds<Pixels>,
}

/// A button that opens a menu below itself. What is in it is asked for when it opens.
#[derive(IntoElement)]
pub struct MenuButton {
    button: Button,
    items: Items,
}

pub fn menu_button(
    button: Button,
    items: impl Fn(&mut Window, &mut App) -> Vec<Item> + 'static,
) -> MenuButton {
    MenuButton {
        button,
        items: Rc::new(items),
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { button, items } = self;
        let id = ElementId::from((button.id().clone(), "menu"));
        let opened = window.use_keyed_state(id, cx, |_, _| Opened::default());
        let menu = opened.read(cx).menu.clone();
        let (seen, turned) = (opened.clone(), opened);
        let button = button.on(menu.is_some()).on_click(move |_, window, cx| {
            let place = turned.read(cx);
            let (is_open, place) = (place.menu.is_some(), Place::Below(place.button));
            let menu = (!is_open).then(|| {
                let items = items(window, cx);
                Menu::opened(place, items, window, cx)
            });
            turned.update(cx, |opened, cx| {
                if let Some(menu) = &menu {
                    let closed = |opened: &mut Opened, _, _: &Closed, cx: &mut Context<Opened>| {
                        opened.menu = None;
                        cx.notify();
                    };
                    cx.subscribe(menu, closed).detach();
                }
                opened.menu = menu;
                cx.notify();
            });
        });
        let place = canvas(
            move |bounds, _, cx| seen.update(cx, |opened, _| opened.button = bounds),
            |_, _, _, _| {},
        );
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(place.absolute().inset_0())
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_pass_by_what_cannot_be_taken() {
        let one = |label: &'static str| Item::new(label, |_, _| {});
        let items = [
            one("게임 폴더"),
            Item::line(),
            one("복제").disabled(true),
            Item::more("폴더 열기", vec![one("mods")]),
            Item::says("Modrinth App에서 지워 주세요"),
        ];
        assert_eq!(next(&items, None, true), Some(0));
        assert_eq!(next(&items, Some(0), true), Some(3));
        assert_eq!(next(&items, Some(3), true), Some(0));
        assert_eq!(next(&items, Some(0), false), Some(3));
        assert_eq!(next(&items, None, false), Some(3));
        assert_eq!(next(&items[1..3], None, true), None);
        assert_eq!(next(&[], None, true), None);
    }
}
