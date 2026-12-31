//! A modpack's page: a band with its picture and what to do with it, and under it one of its tabs.

mod backups;
pub mod data;
mod drawers;
mod game;
mod header;
mod mods;
mod parts;
mod safety;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
mod screenshots;
mod settings;
#[cfg(feature = "shots")]
pub mod shots;
mod standing;
#[cfg(test)]
mod still;
mod summary;
mod translation;
mod versions;
mod words;
mod worlds;

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, ClipboardKind, Context, Div, Entity, ExternalPaths,
    FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, NavigationDirection,
    ParentElement, Pixels, Render, ScrollHandle, SharedString, Styled, Subscription, Task,
    WeakEntity, Window, div, point, px,
};
use moru_frame::{
    Desk, MemoryPanel, Pick, Place, Shell, Side, Tab,
    pack_menu::{self, Deed, Holds},
    say, say_it_is_kept,
    starting::Starting,
    words as common,
};
use moru_rate::Rates;
use moru_ui::{Breadth, asking, button, dialog, scroll, turning};

pub use crate::versions::VersionsScreen;
use crate::{
    data::{Act, Can, Game, Kind, Pack, Source, State},
    drawers::Drawer,
    mods::Mods,
    parts::panes,
    standing::{First, Standing},
    summary::Sizes,
};

/// How long what is below the tabs waits for what is still being read from this computer, so that it comes as one.
const PATIENCE: Duration = Duration::from_millis(120);

pub struct PackScreen {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    id: SharedString,
    tab: Tab,
    /// Has the keyboard as long as nothing on the page has it.
    focus: FocusHandle,
    scroll: ScrollHandle,
    mods: Entity<Mods>,
    /// The lines of the pack by kind and by mod.
    rates: Entity<Rates>,
    /// What lies beside the page, or did last.
    drawer: Drawer,
    drawer_is_open: bool,
    /// Of the shared translations the one that is to go in, and whether the original stands beside it then.
    picked: Option<SharedString>,
    side_by_side: Option<bool>,
    /// Whether more is said of the translation that is in there.
    shows_put_in: bool,
    /// The pack's translation has got through while its page was open.
    saw_it_end: bool,
    /// How wide the button that led to it was until then.
    slot: Rc<Cell<Option<Pixels>>>,
    /// Whether the reason something went wrong is unfolded.
    details: bool,
    /// None until it is known what the computer has.
    memory: Option<Entity<MemoryPanel>>,
    starting: Entity<Starting>,
    /// Whether what most people never need is unfolded. None before anybody has said so.
    shows_all: Option<bool>,
    /// Whether what is being done to its worlds is said over the page.
    shows_work: bool,
    /// Which of the pictures taken in the game is looked at.
    photo: usize,
    /// As long as somebody has only just come, and part of it may still be on its way.
    comes: Option<Task<()>>,
    /// Whether the page has come in from the side. A tab doesn't.
    is_in: bool,
    held: Held,
    _watch: [Subscription; 6],
}

/// Places on the page that were there for something that wasn't known yet. They stay, whatever came of it, until somebody
/// comes back: nothing moves under the pointer.
#[derive(Default)]
struct Held {
    /// Beside the worlds, for a picture taken there.
    photo: Cell<bool>,
    /// In the band, for the button that leads to the translation.
    translation: Cell<bool>,
    /// Behind the word of a tab, for how many mods there are.
    count: Cell<bool>,
}

impl PackScreen {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        rates: Entity<Rates>,
        shell: WeakEntity<Shell>,
        id: SharedString,
        tab: Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mods = cx.new(|cx| Mods::new(desk.clone(), shell.clone(), id.clone(), window, cx));
        let pack = desk.read(cx).pack(&id);
        let ways = pack.settings.ways.clone();
        let starting = settings::starting(ways, shell.clone(), window, cx);
        let scroll = ScrollHandle::new();
        rates.update(cx, |rates, _| rates.scrolls_with(&scroll));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let watch = [
            cx.observe_in(&desk, window, Self::follow),
            // What is green in the band goes by what is chosen in there.
            cx.observe(&rates, |_, _, cx| cx.notify()),
            say(&desk, &shell, cx),
            // Its drawer lies beside the page.
            cx.observe(&mods, |_, _, cx| cx.notify()),
            // Its rows are drawn by the page.
            cx.observe(&starting, |_, _, cx| cx.notify()),
            cx.on_focus_lost(window, |screen, window, cx| window.focus(&screen.focus, cx)),
        ];
        desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&id, Act::Open))
        });
        let mut screen = Self {
            desk,
            shell,
            id,
            tab,
            focus,
            scroll,
            mods,
            rates,
            drawer: Drawer::default(),
            drawer_is_open: false,
            picked: None,
            side_by_side: None,
            shows_put_in: false,
            saw_it_end: false,
            slot: Rc::default(),
            details: false,
            memory: None,
            starting,
            shows_all: None,
            shows_work: false,
            photo: 0,
            comes: None,
            is_in: false,
            held: Held::default(),
            _watch: watch,
        };
        screen.tell_settings(&pack, window, cx);
        screen.wait_for_all(cx);
        screen
    }

    /// The pack is another than it was.
    fn follow(&mut self, _: Entity<Desk<dyn Source>>, window: &mut Window, cx: &mut Context<Self>) {
        let pack = self.desk.read(cx).pack(&self.id);
        if pack.is_gone {
            let lose =
                |shell: &mut Shell, cx: &mut Context<Shell>| shell.lose(&self.id, window, cx);
            self.shell.update(cx, lose).ok();
            return;
        }
        self.tell_settings(&pack, window, cx);
        let (desk, shell) = (&self.desk, &self.shell);
        backups::show_work(&mut self.shows_work, desk, shell, &self.id, window, cx);
        // The width was measured while it went on.
        match (&pack.translating, self.slot.get()) {
            (Some(_), _) => self.saw_it_end = false,
            (None, Some(_)) => self.saw_it_end = pack.has_result,
            (None, None) => {}
        }
        if self.tab == Tab::Translation && pack.coming.is_some() {
            self.drawer_is_open = false;
        }
        cx.notify();
    }

    /// What is seen below the tabs. Where there is nothing to translate yet, there are mods to add first.
    fn seen_tab(&self, pack: &Pack) -> Tab {
        match self.tab {
            Tab::Translation if pack.has_nothing() => Tab::Mods,
            tab => tab,
        }
    }

    /// Somebody has come to this tab. If not all of it has been read by then it is waited for, but not for long.
    fn wait_for_all(&mut self, cx: &mut Context<Self>) {
        let patience = cx.background_executor().timer(PATIENCE);
        self.comes = Some(cx.spawn(async move |screen, cx| {
            patience.await;
            let show = |screen: &mut Self, cx: &mut Context<Self>| {
                screen.comes = None;
                cx.notify();
            };
            screen.update(cx, show).ok();
        }));
    }

    /// Somebody is back. What is in the pack may be different, and what he has seen come through is no news any more.
    pub fn come_again(&mut self, cx: &mut Context<Self>) {
        self.saw_it_end = false;
        self.slot.set(None);
        self.drawer_is_open = false;
        self.act(Act::Open, cx);
        self.held = Held::default();
        self.is_in = false;
        self.wait_for_all(cx);
        cx.notify();
    }

    /// Somebody has gone over to the other side. That begins with its own tab, unless this one is where something is set.
    pub fn turn(&mut self, side: Side, cx: &mut Context<Self>) {
        let is_coming = self.desk.read(cx).pack(&self.id).coming.is_some();
        if self.tab == Tab::Settings || is_coming {
            return cx.notify();
        }
        self.open_tab(
            match side {
                Side::Play => Tab::Worlds,
                Side::Translate => Tab::Translation,
            },
            cx,
        );
    }

    /// Back from the lines of one mod to all of them. False where those aren't on the page, or something lies over it.
    fn leave_mod(&mut self, cx: &mut Context<Self>) -> bool {
        let is_seen = self.tab == Tab::Translation && !self.drawer_is_open;
        is_seen && self.rates.update(cx, |rates, cx| rates.leave(cx))
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.leave_mod(cx) {
            return;
        }
        self.shell
            .update(cx, |shell, cx| shell.back(window, cx))
            .ok();
    }

    fn open_drawer(&mut self, drawer: Drawer, cx: &mut Context<Self>) {
        (self.drawer, self.drawer_is_open) = (drawer, true);
        (self.picked, self.side_by_side) = (None, None);
        cx.notify();
    }

    pub fn open_picker(&mut self, cx: &mut Context<Self>) {
        self.open_drawer(Drawer::Shared, cx);
    }

    pub fn open_languages(&mut self, cx: &mut Context<Self>) {
        self.open_drawer(Drawer::Languages, cx);
    }

    fn close_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer_is_open = false;
        cx.notify();
    }

    /// To what it would take to have it in this language as well.
    fn translate_into(
        &mut self,
        language: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.act(Act::TranslateInto(language), cx);
        self.close_drawer(cx);
        self.go(Place::Translate(self.id.clone()), window, cx);
    }

    pub fn turn_put_in(&mut self, cx: &mut Context<Self>) {
        self.shows_put_in = !self.shows_put_in;
        cx.notify();
    }

    /// What is in the file of a shared translation, in a small window.
    pub fn show_file_facts(&mut self, lines: u32, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell.clone();
        let facts = asking(cx, move |_, cx| {
            let close = {
                let shell = shell.clone();
                move |window: &mut Window, cx: &mut gpui::App| {
                    shell
                        .update(cx, |shell, cx| shell.ask(None, window, cx))
                        .ok();
                }
            };
            let [facts, means] = drawers::file_facts(lines, cx);
            let name = common::CLOSE.say(cx);
            let done = close.clone();
            dialog("file-facts-window", words::FILE_FACTS.say(cx))
                .says(facts)
                .says(means)
                .answer(
                    button("close-facts", name.clone())
                        .first()
                        .on_click(move |_, window, cx| done(window, cx)),
                )
                .on_close(name, move |_, window, cx| close(window, cx))
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(facts.into()), window, cx))
            .ok();
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// How that goes is seen with the accounts. Whoever is through is back here.
    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(Act::SignIn, cx);
        self.shell
            .update(cx, |shell, cx| shell.go_for(Place::Accounts, window, cx))
            .ok();
    }

    fn show_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.show_downloads(true, window, cx))
            .ok();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&self.id, act))
        });
    }

    /// The same for what is kept from then on, which nothing else says.
    fn keep(&mut self, act: Act, cx: &mut Context<Self>) {
        self.act(act, cx);
        say_it_is_kept(&self.shell, cx);
    }

    pub fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        let pack = self.desk.read(cx).pack(&self.id);
        if tab == Tab::Translation && pack.has_nothing() {
            let mods = self.mods.clone();
            mods.update(cx, |mods, cx| mods.show_kind(Kind::Mods, cx));
        }
        // Who comes back to the lines begins with all of them.
        self.rates.update(cx, |rates, cx| rates.leave(cx));
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.drawer_is_open = false;
        self.wait_for_all(cx);
        // Whoever comes back here comes back to this.
        let place = Place::Pack(self.id.clone(), tab);
        self.shell
            .update(cx, |shell, cx| shell.stand_at(place, cx))
            .ok();
        cx.notify();
    }

    /// What the end of its menu does.
    pub fn on_whole(&mut self, deed: Deed, window: &mut Window, cx: &mut Context<Self>) {
        match deed {
            Deed::Duplicate => self.act(Act::Duplicate, cx),
            Deed::Export => self.go(Place::Export(self.id.clone()), window, cx),
            Deed::Remove => self.ask_to_remove(window, cx),
        }
    }

    /// Asks whether the pack is really to go, with all that was played in it.
    pub fn ask_to_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let screen = cx.weak_entity();
        let remove = move |window: &mut Window, cx: &mut App| {
            let gone = |screen: &mut Self, cx: &mut Context<Self>| {
                screen.act(Act::RemovePack, cx);
                screen.go(Place::Home, window, cx);
            };
            screen.update(cx, gone).ok();
        };
        let pack = self.desk.read(cx).pack(&self.id);
        let many = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        let holds = Holds {
            worlds: many(pack.worlds.len()),
            screenshots: many(pack.screenshots.len()),
        };
        pack_menu::ask_to_remove(&self.shell, &pack.name, holds, remove, window, cx);
    }

    /// A pack is another version of this one or a pack of its own; anything else is for the tab that is open.
    fn drop_files(&mut self, files: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let taken = self.shell.update(cx, |shell, cx| shell.takes(files, cx));
        if taken.unwrap_or(false) {
            return;
        }
        let pack = files.iter().find(|file| {
            file.extension()
                .is_some_and(|ending| ending.eq_ignore_ascii_case("mrpack"))
        });
        if let Some(pack) = pack {
            self.act(Act::LookAtFile(pack.clone()), cx);
            self.go(Place::Versions(self.id.clone(), None), window, cx);
            return;
        }
        let open = self.seen_tab(&self.desk.read(cx).pack(&self.id));
        match (open, files) {
            (Tab::Mods, files) => self
                .mods
                .update(cx, |mods, cx| mods.add_files(files.to_vec(), cx)),
            (Tab::Worlds, [world, ..]) => self.act(Act::ImportWorld(world.clone()), cx),
            _ => {}
        }
    }

    fn pick_world(&mut self, cx: &mut Context<Self>) {
        // A folder can be dropped where one window can't show both.
        let what = match cx.can_select_mixed_files_and_dirs() {
            true => Pick::Either,
            false => Pick::File,
        };
        let shell = self.shell.clone();
        what.then(&shell, cx, |screen: &mut Self, path, cx| {
            screen.act(Act::ImportWorld(path), cx)
        });
    }

    pub fn turn_details(&mut self, cx: &mut Context<Self>) {
        self.details = !self.details;
        cx.notify();
    }

    fn copy_log(&mut self, log: &SharedString, cx: &mut Context<Self>) {
        cx.write_clipboard(
            ClipboardKind::Standard,
            ClipboardItem::new_string(log.to_string()),
        );
        let words = words::LOG_COPIED.say(cx);
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    /// What the tab that is open has.
    fn below(
        &mut self,
        tab: Tab,
        pack: &Pack,
        can: Can,
        first: First,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mods = match tab {
            Tab::Translation => translation::mods(self, pack, window, cx),
            _ => None,
        };
        let seen = match tab {
            Tab::Translation => {
                let is_first = matches!(first, First::PutIn | First::SignIn);
                let is_split = mods.is_some();
                translation::translation(self, pack, is_first, is_split, window, cx)
                    .into_any_element()
            }
            Tab::Mods if self.tab == Tab::Translation => {
                let mods = self.mods.clone();
                mods.update(cx, |mods, cx| {
                    mods.before_lines(window, cx).into_any_element()
                })
            }
            Tab::Mods => self.mods.clone().into_any_element(),
            Tab::Worlds => worlds::worlds(self, pack, can, window, cx).into_any_element(),
            Tab::Settings => {
                let choices = self.desk.read(cx).choices(&self.id);
                self.settings(pack, &choices, can, window, cx)
                    .into_any_element()
            }
        };
        self.place(tab, pack, seen, mods, window)
    }

    /// What is seen of a tab, in its margins. In a wide window `mods` stand beside it: then both sides reach down to the end of
    /// the window, and each scrolls by itself.
    fn place(
        &self,
        tab: Tab,
        pack: &Pack,
        seen: AnyElement,
        mods: Option<AnyElement>,
        window: &Window,
    ) -> AnyElement {
        let margins = header::margins(tab, Sizes::of(window));
        let (top, bottom) = (px(margins.top), px(margins.bottom));
        let seen = div().flex().flex_col().pt(top).pb(bottom).child(seen);
        let scrolls = |seen: Div| scroll("pack", &self.scroll).child(seen);
        if let Some((mods, (left, width))) = mods.zip(Breadth::Whole.of(window)) {
            let (pane, gap) = panes(width);
            // What goes around something at the edge of a side has room before it is cut off.
            let half = px(gap / 2.);
            let own = scrolls(seen.pl(px(left)).pr(half));
            let own = div().flex_none().w(px(left + pane) + half).child(own);
            let mods = div().flex_1().min_w_0().pl(half).pr(px(left)).child(mods);
            return div()
                .flex()
                .size_full()
                .child(own.h_full())
                .child(mods.h_full().pt(top))
                .into_any_element();
        }
        let seen = match self.breadth(tab, pack).of(window) {
            Some((left, width)) => seen.ml(px(left)).w(px(width)),
            None => {
                let seen = seen.w_full().max_w(px(margins.most)).mx_auto();
                seen.px(px(margins.sides))
            }
        };
        scrolls(seen).into_any_element()
    }

    /// How much of a wide window is for this tab, unless it has two sides.
    fn breadth(&self, tab: Tab, pack: &Pack) -> Breadth {
        match tab {
            Tab::Translation if Standing::of(pack) != Standing::Reading => Breadth::Table,
            Tab::Worlds if !self.has_photo(pack) => Breadth::Table,
            _ => Breadth::Whole,
        }
    }

    /// Scrolls so that what is `down` from the top of the page is at the top of the window.
    pub fn scroll_to(&mut self, down: f32, cx: &mut Context<Self>) {
        let down = px(down).min(self.scroll.max_offset().y);
        self.scroll.set_offset(point(px(0.), -down));
        cx.notify();
    }
}

/// Whether all that this tab shows of the files of a pack has been read. What only somebody else could say isn't waited for.
fn is_read(tab: Tab, pack: &Pack) -> bool {
    let is_known = |state: State| state != State::Looking;
    let reading = &pack.reading;
    match tab {
        // It says itself how far that is.
        _ if pack.coming.is_some() => true,
        Tab::Mods => reading.contents.into_iter().all(is_known),
        // What a game has ended with is said with the names of its mods.
        Tab::Worlds if matches!(pack.game, Game::Crashed { .. }) => {
            is_known(reading.worlds) && is_known(pack.state(Kind::Mods))
        }
        Tab::Worlds => is_known(reading.worlds) && is_known(reading.screenshots),
        Tab::Translation => Standing::of(pack) != Standing::Reading,
        Tab::Settings => is_known(reading.settings),
    }
}

impl Render for PackScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let desk = self.desk.read(cx);
        let (pack, can) = (desk.pack(&self.id), desk.can());
        let shell = self.shell.upgrade();
        let shell = shell.as_ref().map(|shell| shell.read(cx));
        let side = shell.map_or_else(Side::default, Shell::side);
        let turned = shell.and_then(Shell::turned);
        let sizes = Sizes::of(window);
        let seen_tab = self.seen_tab(&pack);
        if self.comes.is_some() && is_read(seen_tab, &pack) {
            self.comes = None;
        }
        // What is chosen among the lines has a button of its own there.
        let chooses = match seen_tab {
            Tab::Mods => self.mods.read(cx).has_first(),
            Tab::Translation => self.rates.read(cx).has_first(),
            _ => false,
        };
        let first = match chooses {
            true => First::Nothing,
            // What came of it is what he has waited for.
            false if self.saw_it_end => First::Translate,
            false => First::of(&pack, seen_tab, side),
        };
        let beside = match seen_tab {
            Tab::Mods => self
                .mods
                .update(cx, |mods, cx| mods.drawer(window, cx).into_any_element()),
            _ => drawers::drawer_of(self, &pack, window, cx),
        };
        // The band stands still for whoever comes here. What is below it comes from where he goes, once it is there.
        let waits = self.comes.is_some();
        let (opacity, moved) = match turned.filter(|_| !waits || self.is_in) {
            Some((id, turn)) => turning(id, turn, window, cx),
            None => (1., px(0.)),
        };
        let below = div().flex_1().min_h_0();
        let below = match waits {
            true => below,
            false => {
                self.is_in = true;
                let seen = self.below(seen_tab, &pack, can, first, window, cx);
                below.relative().left(moved).opacity(opacity).child(seen)
            }
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|screen, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && screen.leave_mod(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|screen, _, _, cx| {
                    if screen.leave_mod(cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .on_drop(cx.listener(|screen, files: &ExternalPaths, window, cx| {
                screen.drop_files(files.paths(), window, cx)
            }))
            .child(header::band(self, &pack, can, first, sizes, window, cx))
            .child(header::tabs(self, &pack, side, sizes, window, cx))
            .child(below)
            .child(beside)
    }
}
