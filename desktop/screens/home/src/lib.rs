//! 「내 모드팩」: every pack on this computer in one grid, whichever launcher it is in.

mod card;
pub mod data;
mod empty;
mod grid;
mod group;
mod lead;
mod menu;
mod order;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod status;
#[cfg(test)]
mod tests;
mod tools;
mod words;

use std::{collections::HashMap, rc::Rc, sync::Arc};

use gpui::{
    App, AppContext, Bounds, Context, ElementInputHandler, Entity, ExternalPaths, FocusHandle,
    Focusable, Global, InteractiveElement, IntoElement, KeyBinding, MouseButton, MouseUpEvent,
    ParentElement, Pixels, Render, ScrollEvent, ScrollHandle, SharedString, Styled, Subscription,
    WeakEntity, Window, actions, canvas, div, px,
};
use moru_frame::{Again, Desk, Place, Shell, Side, Tab, drop_area, say};
use moru_ui::{Colors, Field, FieldEvent, scroll};

use crate::{
    data::{Act, By, CardSize, Face, Library, Pack, Source},
    grid::{Anchor, Laid},
    group::Group,
    menu::{At, Held},
    order::Order,
    status::{Deed, deeds},
};

actions!(
    home,
    [
        Next, Previous, Below, Above, First, Last, Open, Start, Menu, Search, Back
    ]
);

/// Further than there are packs.
const FAR: i32 = i32::MAX / 2;

/// While the keyboard is at nothing in particular, Enter opens the pack it was at last.
const FREE: &str = "Home free";
const HELD: &str = "Home";

struct Bound;

impl Global for Bound {}

/// With the first screen of this kind.
fn bind_keys(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    let (anywhere, free) = (Some("Home"), Some("Home && free"));
    cx.bind_keys([
        KeyBinding::new("right", Next, anywhere),
        KeyBinding::new("left", Previous, anywhere),
        KeyBinding::new("down", Below, anywhere),
        KeyBinding::new("up", Above, anywhere),
        KeyBinding::new("home", First, anywhere),
        KeyBinding::new("end", Last, anywhere),
        KeyBinding::new("enter", Open, free),
        KeyBinding::new("ctrl-enter", Start, anywhere),
        KeyBinding::new("shift-f10", Menu, free),
        KeyBinding::new("menu", Menu, free),
        KeyBinding::new("/", Search, Some("Home && !Field")),
        KeyBinding::new("escape", Back, anywhere),
        // In the search as well, which would only take its words away.
        KeyBinding::new("escape", Back, Some("Home > Field")),
    ]);
}

pub struct Home {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    /// Has the keyboard while nothing on the screen in particular has it.
    focus: FocusHandle,
    /// Has it when it went from button to button to the packs.
    cards: FocusHandle,
    /// The pack the keys are at, and the one the pointer is over. Both by what they are known by.
    chosen: SharedString,
    over: Option<SharedString>,
    /// Where each pack stands as long as somebody looks at them.
    order: Order,
    /// Whether all there are had been found when that was decided.
    is_settled: bool,
    /// The one above all others, for as long.
    leads: Option<SharedString>,
    group: Group,
    /// The same as `order`, of those in the group since it was chosen.
    in_group: Option<Order>,
    /// Where the buttons are that open a menu, by [`menu::Tool`].
    tools: [Bounds<Pixels>; 3],
    search: Entity<Field>,
    /// What is shown: places in the library, and none where a pack is gone.
    found: Rc<[Option<usize>]>,
    /// What each card shows as long as somebody looks at them.
    faces: Rc<HashMap<SharedString, Face>>,
    /// Counts up whenever `found`, the packs behind it or how they stand change.
    revision: u64,
    scroll: ScrollHandle,
    size: CardSize,
    /// How far the wheel has been turned for the next size.
    turned: f32,
    /// How everything stands in the last frame, and which card stayed in its place for that.
    laid: Option<Laid>,
    anchor: Option<Anchor>,
    menu: Option<Held>,
    /// Somebody doesn't wait until all packs have been found.
    passes_by: bool,
    _watch: Vec<Subscription>,
}

impl Home {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let focus = cx.focus_handle();
        let search = cx.new(|cx| {
            Field::new("search", words::SEARCH.say(cx), window, cx)
                .search()
                .quiet()
        });
        let watch = vec![
            cx.observe(&desk, |home, _, cx| home.follow_packs(cx)),
            say(&desk, &shell, cx),
            cx.subscribe_in(&search, window, |home, _, event, window, cx| match event {
                FieldEvent::Changed => home.searched(window, cx),
                // What was looked for is found: from here on the keys choose and open.
                FieldEvent::Submitted => window.focus(&home.focus, cx),
            }),
            cx.on_focus_lost(window, |home, window, cx| window.focus(&home.focus, cx)),
            cx.observe_window_activation(window, |home, window, cx| {
                if window.is_window_active() {
                    home.act(Act::LookAgain, cx)
                }
            }),
        ];
        window.focus(&focus, cx);
        // The shell is still being made when this is the first screen, and says which side it is on only after that.
        cx.defer_in(window, |home, _, cx| home.begin(cx));
        let size = desk.read(cx).library().card_size;
        Self {
            desk,
            shell,
            focus,
            cards: cx.focus_handle().tab_stop(true),
            chosen: SharedString::default(),
            over: None,
            order: Order::default(),
            is_settled: false,
            leads: None,
            group: Group::default(),
            in_group: None,
            tools: Default::default(),
            search,
            found: Rc::new([]),
            faces: Rc::default(),
            revision: 0,
            scroll: ScrollHandle::new(),
            size,
            turned: 0.,
            laid: None,
            anchor: None,
            menu: None,
            passes_by: false,
            _watch: watch,
        }
    }

    fn library(&self, cx: &App) -> Arc<Library> {
        self.desk.read(cx).library()
    }

    pub(crate) fn side(&self, cx: &App) -> Side {
        self.shell
            .upgrade()
            .map_or(Side::default(), |shell| shell.read(cx).side())
    }

    /// Whether the downloads are open beside this.
    pub(crate) fn has_downloads(&self, cx: &App) -> bool {
        let shell = self.shell.upgrade();
        shell.is_some_and(|shell| shell.read(cx).shows_downloads())
    }

    pub(crate) fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    pub(crate) fn say(&self, words: SharedString, cx: &mut Context<Self>) {
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    /// Somebody is here once more: the packs are put in order as they are now.
    pub fn come_again(&mut self, how: Again, cx: &mut Context<Self>) {
        (self.over, self.menu) = (None, None);
        if how == Again::Anew {
            self.group = Group::All;
            self.search.update(cx, |field, cx| field.set_words("", cx));
            self.go_to_top();
        }
        self.begin(cx);
    }

    /// Decides anew where each pack stands, and which one comes first.
    fn begin(&mut self, cx: &mut Context<Self>) {
        let by = self.library(cx).orders.on(self.side(cx));
        self.put_in_order(by, cx);
    }

    pub(crate) fn put_in_order(&mut self, by: By, cx: &mut Context<Self>) {
        let library = self.library(cx);
        self.order = order::sorted(&library, by);
        self.leads = order::lead(&library, &self.order, self.side(cx));
        self.is_settled = !library.looking;
        self.in_group = None;
        self.faces = Rc::default();
        self.find(cx);
    }

    /// A picture that has come in the meantime waits until somebody is here once more, so that no card turns into another one
    /// under his eyes. Where there was none it can come at once.
    fn keep_faces(&mut self, library: &Library) {
        let faces = Rc::make_mut(&mut self.faces);
        for pack in &library.packs {
            let face = faces.entry(pack.key().clone()).or_insert(Face::Name);
            if *face == Face::Name
                && let Some(best) = pack.faces().next()
            {
                *face = best;
            }
        }
    }

    /// The packs have changed. While nobody has begun with anything they may still be put in order, as those of other
    /// launchers come a moment after moru's own.
    fn follow_packs(&mut self, cx: &mut Context<Self>) {
        let is_untouched = self.over.is_none() && self.menu.is_none();
        if !self.is_settled && is_untouched && self.scroll.offset().y == px(0.) {
            return self.begin(cx);
        }
        let library = self.library(cx);
        self.is_settled |= !library.looking;
        self.order.follow(library.packs.iter().enumerate());
        self.find(cx);
    }

    pub(crate) fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// Goes through the packs again, after the words, the group, the order or the packs themselves have changed. The keys
    /// stay where they are if that pack is among those that are left.
    pub(crate) fn find(&mut self, cx: &mut Context<Self>) {
        let library = self.library(cx);
        self.keep_faces(&library);
        let packs = &library.packs;
        if self.group != Group::All {
            // Whatever leaves the group while somebody looks at it leaves its place empty too.
            let ordered = self.order.slots().iter().filter_map(|slot| {
                let pack = &packs[slot.pack?];
                self.group.has(pack).then_some((slot.pack?, pack))
            });
            self.in_group.get_or_insert_default().follow(ordered);
        }
        let asked = self.search.read(cx).words().trim().to_lowercase();
        let has = |words: &str| words.to_lowercase().contains(&asked);
        let slots = self.in_group.as_ref().unwrap_or(&self.order).slots();
        self.found = match asked.is_empty() {
            true => slots.iter().map(|slot| slot.pack).collect(),
            false => slots
                .iter()
                .filter(|slot| {
                    let pack = slot.pack.map(|ix| &packs[ix]);
                    pack.is_some_and(|pack| has(&pack.name) || has(&pack.local_name.ko))
                })
                .map(|slot| slot.pack)
                .collect(),
        };
        self.revision += 1;
        if self.place(&library).is_none()
            && let Some(first) = self.found.iter().flatten().next()
        {
            self.chosen = packs[*first].key().clone();
        }
        cx.notify();
    }

    /// Where among those shown the one is that the keys are at.
    fn place(&self, library: &Library) -> Option<usize> {
        self.place_of(&self.chosen, library)
    }

    fn place_of(&self, key: &str, library: &Library) -> Option<usize> {
        let is_it = |ix: &Option<usize>| ix.is_some_and(|ix| library.packs[ix].key() == key);
        self.found.iter().position(is_it)
    }

    pub(crate) fn pack<'a>(&self, key: &str, library: &'a Library) -> Option<&'a Pack> {
        library.packs.get(self.order.at(key)?.pack?)
    }

    /// The pack above all others: the one that was chosen for that, or the first one while others are looked for.
    pub(crate) fn leading<'a>(&self, library: &'a Library) -> Option<&'a Pack> {
        let leads = self.leads.as_ref();
        let is_found = |key: &&SharedString| self.place_of(key, library).is_some();
        match leads.filter(is_found) {
            Some(key) => self.pack(key, library),
            None => {
                // Where it was there is nothing now, but the first of what was found is as good.
                let is_all = self.found.len() == self.order.slots().len();
                let first = self.found.iter().flatten().next().filter(|_| !is_all)?;
                library.packs.get(*first)
            }
        }
    }

    /// Does with a pack what was pressed for it.
    pub fn does(
        &mut self,
        key: &SharedString,
        deed: Deed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.library(cx);
        let Some(pack) = self.pack(key, &library) else {
            return;
        };
        self.chosen = key.clone();
        let id = pack.id.clone();
        if !pack.is_here() {
            return self.act(Act::Link(key.clone()), cx);
        }
        // What is done with a pack on its page depends on what somebody is here for.
        let page = match self.side(cx) {
            Side::Play => Tab::Worlds,
            Side::Translate => Tab::Translation,
        };
        match deed {
            Deed::Play => self.act(Act::Play(id), cx),
            Deed::PutFree => self.act(Act::PutFree(id), cx),
            // Nobody is to pay an AI for what costs nothing without knowing.
            Deed::Translate if pack.offer.is_some() => {
                self.go(Place::Pack(id, Tab::Translation), window, cx)
            }
            Deed::GoOn => {
                self.act(Act::GoOn(id.clone()), cx);
                self.go(Place::Translate(id), window, cx)
            }
            Deed::Result => {
                self.act(Act::Result(id.clone()), cx);
                self.go(Place::Translate(id), window, cx)
            }
            Deed::Translate | Deed::Follow => self.go(Place::Translate(id), window, cx),
            Deed::Why => self.go(Place::Pack(id, Tab::Worlds), window, cx),
            Deed::Details => self.go(Place::Pack(id, page), window, cx),
            Deed::Downloads | Deed::Start => {
                self.shell
                    .update(cx, |shell, cx| shell.show_downloads(true, window, cx))
                    .ok();
            }
        }
    }

    /// The pointer has come to a card, or has left it.
    fn point_at(&mut self, key: &SharedString, is_over: bool, cx: &mut Context<Self>) {
        match is_over {
            true => self.over = Some(key.clone()),
            // It may be over the next one already.
            false => drop(self.over.take_if(|over| over == key)),
        }
        cx.notify();
    }

    /// So many further, or back; `around` from the last to the first.
    pub fn step(&mut self, by: i32, around: bool, window: &Window, cx: &mut Context<Self>) {
        let library = self.library(cx);
        let Some(place) = self.place(&library) else {
            return;
        };
        let last = self.found.len() as i32 - 1;
        let mut at = place as i32 + by;
        if !around {
            at = at.clamp(0, last);
        }
        // Past what is empty, in the same direction and at the end the other way.
        for turn in [by.signum(), -by.signum()] {
            let mut next = at;
            loop {
                if around {
                    next = next.rem_euclid(last + 1);
                }
                match self.found.get(next as usize) {
                    Some(Some(ix)) => {
                        self.chosen = library.packs[*ix].key().clone();
                        self.follow(next as usize, window, cx);
                        return cx.notify();
                    }
                    Some(None) => next += turn,
                    None => break,
                }
            }
        }
    }

    fn open_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.does(&self.chosen.clone(), Deed::Details, window, cx);
    }

    /// What this side is for.
    fn start_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library(cx);
        let pack = self.place(&library).and(self.pack(&self.chosen, &library));
        if let Some([first, _]) = pack.map(|pack| deeds(pack, self.side(cx))) {
            self.does(&self.chosen.clone(), first, window, cx);
        }
    }

    fn show_menu_of_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.place(&self.library(cx)) {
            self.follow(place, window, cx);
            self.show_more(&self.chosen.clone(), window, cx);
        }
    }

    /// The menu below 「···」 of a card.
    pub(crate) fn show_more(
        &mut self,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(place) = self.place_of(key, &self.library(cx)) {
            let more = self.more_button(place, window, cx);
            self.show_menu(key, At::Below(more), window, cx);
        }
    }

    pub(crate) fn is_at_cards(&self, window: &Window) -> bool {
        self.focus.is_focused(window) || self.cards.is_focused(window)
    }

    /// Whether the keyboard is seen to be at one of the packs.
    pub(crate) fn has_ring(&self, window: &Window) -> bool {
        self.is_at_cards(window) && window.last_input_was_keyboard()
    }

    pub(crate) fn go_to_top(&mut self) {
        self.scroll_to(0.);
    }

    /// The words in the search have changed, by letters typed there or anywhere else on the screen.
    fn searched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.search.read(cx);
        let (words, composing) = (field.words().to_owned(), field.is_composing());
        let focus = field.focus_handle(cx);
        if !focus.is_focused(window) {
            // The key that goes there, and a space for nothing, are no words to look for.
            if !composing && !words.is_empty() && matches!(words.trim(), "" | "/") {
                self.search.update(cx, |field, cx| field.set_words("", cx));
                if words == "/" {
                    self.go_to_search(window, cx);
                }
                return;
            }
            if !words.is_empty() {
                self.go_to_search(window, cx);
            }
        }
        self.go_to_top();
        self.find(cx);
    }

    fn go_to_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to_top();
        window.focus(&self.search.focus_handle(cx), cx);
    }

    /// Looks for nothing any more.
    pub(crate) fn search_nothing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |field, cx| field.set_words("", cx));
        window.focus(&self.focus, cx);
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.read(cx).words().is_empty() {
            cx.propagate();
        }
        self.search_nothing(window, cx);
    }
}

impl Focusable for Home {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let library = self.library(cx);
        let context = if self.is_at_cards(window) { FREE } else { HELD };
        let (typed, places) = (
            self.search.clone(),
            [self.focus.clone(), self.cards.clone()],
        );
        let home = cx.entity();
        let page = match library.packs.is_empty() {
            true => empty::empty(self, &library, cx),
            false => {
                let laid = self.lay_out(window, cx);
                let lead = lead::lead(self, &library, &laid, window, cx);
                let tools = tools::tools(self, &library, &laid, window, cx);
                let packs = grid::grid(self, &library, &laid, window, cx);
                scroll("all-packs", &self.scroll)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(laid.whole))
                            .mx_auto()
                            .pt(px(laid.top))
                            .pb(px(laid.bottom))
                            .child(lead)
                            .child(tools)
                            .child(packs),
                    )
                    .into_any_element()
            }
        };
        div()
            .id("home")
            .key_context(context)
            .track_focus(&self.focus)
            .on_action(cx.listener(|home, _: &Next, window, cx| home.step(1, true, window, cx)))
            .on_action(
                cx.listener(|home, _: &Previous, window, cx| home.step(-1, true, window, cx)),
            )
            .on_action(cx.listener(|home, _: &Below, window, cx| home.step_down(1, window, cx)))
            .on_action(cx.listener(|home, _: &Above, window, cx| home.step_down(-1, window, cx)))
            .on_action(
                cx.listener(|home, _: &First, window, cx| home.step(-FAR, false, window, cx)),
            )
            .on_action(cx.listener(|home, _: &Last, window, cx| home.step(FAR, false, window, cx)))
            .on_action(cx.listener(|home, _: &Open, window, cx| home.open_chosen(window, cx)))
            .on_action(cx.listener(|home, _: &Start, window, cx| home.start_chosen(window, cx)))
            .on_action(
                cx.listener(|home, _: &Menu, window, cx| home.show_menu_of_chosen(window, cx)),
            )
            .on_action(cx.listener(|home, _: &Search, window, cx| home.go_to_search(window, cx)))
            .on_action(cx.listener(|home, _: &Back, window, cx| home.back(window, cx)))
            // After a click the keys are the screen's again, not those of the button.
            .capture_any_mouse_up(cx.listener(|home, event: &MouseUpEvent, window, cx| {
                let searches = home.search.focus_handle(cx).is_focused(window);
                if event.button == MouseButton::Left && !searches && home.menu.is_none() {
                    window.focus(&home.focus, cx);
                }
            }))
            .relative()
            .size_full()
            .bg(cx.colors().bg)
            .child(
                // Letters typed on the screen go to the search, a syllable that is only begun too. And what the wheel does
                // with Ctrl.
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        for focus in places {
                            let handler = ElementInputHandler::new(bounds, typed.clone());
                            window.handle_input(&focus, handler, cx);
                        }
                        // Before anything here scrolls by it.
                        window.on_mouse_event(move |wheel: &ScrollEvent, phase, window, cx| {
                            let is_here = bounds.contains(&wheel.position);
                            if phase.capture() && wheel.modifiers.control && is_here {
                                cx.stop_propagation();
                                home.update(cx, |home, cx| home.turn_wheel(wheel, window, cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(page)
            .children(self.menu.as_ref().map(|held| held.menu.clone()))
            .child(drop_area(
                words::DROP.say(cx),
                words::DROP_KINDS.say(cx),
                cx.listener(|home, files: &ExternalPaths, window, cx| {
                    let files = files.paths().to_vec();
                    home.shell
                        .update(cx, |shell, cx| shell.import(files, window, cx))
                        .ok();
                }),
                cx,
            ))
    }
}
