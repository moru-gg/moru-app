//! What somebody is asked who has never been here: what he is here for. Then which of the packs of this computer he wants to
//! play, or what is to translate for him.

mod ask;
pub mod data;
mod found;
#[cfg(feature = "sample")]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
#[cfg(test)]
mod tests;
mod tiles;
mod words;

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, NavigationDirection, ParentElement, Render,
    ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window, div, px,
};
use moru_accounts::{Ais, Within, data::Stands};
use moru_frame::{Desk, Place, Shell, Side, Tab, say, words as common};
use moru_home::data::{Act as Asked, Library};
use moru_ui::{Breadth, Button, Icon, Turn, button, is_short, single};

use crate::{
    data::{Act, Here, Source},
    tiles::Tiles,
};

/// What is behind it: something of its own, the packs as the first screen has them, and the AIs.
pub struct Desks {
    pub first: Entity<Desk<dyn Source>>,
    pub packs: Entity<Desk<dyn moru_home::data::Source>>,
    pub accounts: Entity<Desk<dyn moru_accounts::data::Source>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// What somebody is here for.
    Question,
    /// Which pack he wants to play.
    Packs,
    /// What is to translate.
    Ais,
}

pub struct First {
    desks: Desks,
    shell: WeakEntity<Shell>,
    ais: Entity<Ais>,
    /// A link on moru.gg that has brought him here. It is followed once he has said what he is here for.
    link: Option<SharedString>,
    page: Page,
    /// Where the page lies from the one before it.
    turn: Option<Turn>,
    tiles: Tiles,
    /// Which part of the list of packs is seen, and whether somebody has gone from one to another.
    leaf: usize,
    has_leafed: bool,
    /// What was asked for, and isn't again: the packs of a leaf to be counted, pictures of popular ones, one to offer.
    counts: Option<usize>,
    shows_popular: bool,
    offers: bool,
    scroll: ScrollHandle,
    /// Has the keyboard while nothing on the page has it.
    focus: FocusHandle,
    _watch: [Subscription; 7],
}

type Cx<'a> = Context<'a, First>;

impl First {
    pub fn new(
        desks: Desks,
        shell: WeakEntity<Shell>,
        link: Option<SharedString>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let watch = [
            cx.observe(&desks.first, |first, _, cx| first.follow(cx)),
            cx.observe(&desks.packs, |first, _, cx| first.follow(cx)),
            cx.observe_in(&desks.accounts, window, |first, _, window, cx| {
                first.look_at_ais(window, cx)
            }),
            say(&desks.first, &shell, cx),
            say(&desks.packs, &shell, cx),
            // A pack may have been installed in another launcher meanwhile.
            cx.observe_window_activation(window, |first, window, cx| {
                if window.is_window_active() {
                    first.ask_packs(Asked::LookAgain, cx);
                }
            }),
            cx.on_focus_lost(window, |_, window, cx| {
                // What there is to do on the next page may have it by then.
                cx.defer_in(window, |first, window, cx| {
                    if !first.focus.contains_focused(window, cx) {
                        window.focus(&first.focus, cx);
                    }
                });
            }),
        ];
        let (accounts, of) = (desks.accounts.clone(), shell.clone());
        let ais = cx.new(|cx| Ais::new(accounts, of, Within::First, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut first = Self {
            desks,
            shell,
            ais,
            link,
            page: Page::Question,
            turn: None,
            tiles: Tiles::default(),
            leaf: 0,
            has_leafed: false,
            counts: None,
            shows_popular: false,
            offers: false,
            scroll: ScrollHandle::new(),
            focus,
            _watch: watch,
        };
        first.follow(cx);
        first
    }

    fn here(&self, cx: &App) -> Arc<Here> {
        self.desks.first.read(cx).here()
    }

    fn library(&self, cx: &App) -> Arc<Library> {
        self.desks.packs.read(cx).library()
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desks
            .first
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn ask_packs(&mut self, act: Asked, cx: &mut Cx) {
        self.desks
            .packs
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    /// Something was found.
    fn follow(&mut self, cx: &mut Cx) {
        let library = self.library(cx);
        self.tiles.follow(&library, &self.here(cx));
        if !library.looking {
            let count = library.packs.len();
            if count < tiles::COUNT && !self.shows_popular {
                self.shows_popular = true;
                self.act(Act::ShowPopular, cx);
            }
            let at_packs = self.page == Page::Packs;
            if at_packs && count == 0 && !self.offers {
                self.offers = true;
                self.act(Act::Offer, cx);
            }
            if at_packs && self.counts != Some(self.leaf) {
                self.counts = Some(self.leaf);
                let ids = found::uncounted(self.leaf, &library);
                if !ids.is_empty() {
                    self.act(Act::Count(ids), cx);
                }
            }
        }
        cx.notify();
    }

    /// Whether something translates already, so that there is nothing to ask about it.
    fn has_ai(&self, cx: &App) -> bool {
        let known = self.desks.accounts.read(cx).accounts();
        let mut ais = known.ais.iter();
        ais.any(|ai| ai.in_use && ai.stands != Stands::SignedOut)
    }

    /// Somebody has connected an AI, or it turned out that there is one.
    fn look_at_ais(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.page == Page::Ais && self.has_ai(cx) {
            return self.go_on(window, cx);
        }
        cx.notify();
    }

    fn plays_officially(&self, cx: &App) -> bool {
        let known = self.desks.accounts.read(cx).accounts();
        known.players.is_empty()
    }

    /// What he is most likely here for: a link leads to a pack to play, and who has translated before does it again.
    fn front(&self, cx: &App) -> Side {
        match self.link.is_none() && self.here(cx).has_translated {
            true => Side::Translate,
            false => Side::Play,
        }
    }

    /// Kept at once: who closes the window on the next page isn't asked again either.
    fn answer(&mut self, side: Side, cx: &mut Cx) {
        self.act(Act::Answer(side), cx);
        let take = |shell: &mut Shell, cx: &mut Context<Shell>| shell.take_side(side, cx);
        self.shell.update(cx, take).ok();
    }

    /// Somebody has said what he is here for.
    pub fn choose(&mut self, side: Side, window: &mut Window, cx: &mut Cx) {
        self.answer(side, cx);
        match side {
            Side::Play if self.link.is_none() => self.turn_to(Page::Packs, Turn::On, cx),
            Side::Translate if !self.has_ai(cx) => self.turn_to(Page::Ais, Turn::On, cx),
            Side::Play | Side::Translate => self.go_on(window, cx),
        }
    }

    /// 「나중에 할게요」 is an answer too, and as good for the next time.
    pub fn pass(&mut self, window: &mut Window, cx: &mut Cx) {
        match self.page {
            Page::Question => self.answer(self.front(cx), cx),
            // Then nobody waits for the browser any more.
            Page::Ais => {
                self.ais.update(cx, |ais, cx| ais.go_back(cx));
            }
            Page::Packs => {}
        }
        self.go_on(window, cx);
    }

    /// To the packs, or where the link leads.
    fn go_on(&mut self, window: &mut Window, cx: &mut Cx) {
        let link = self.link.clone();
        self.go(link.map_or(Place::Home, Place::Open), window, cx);
    }

    fn go(&self, place: Place, window: &mut Window, cx: &mut Cx) {
        let go = |shell: &mut Shell, cx: &mut Context<Shell>| shell.go(place, window, cx);
        self.shell.update(cx, go).ok();
    }

    fn turn_to(&mut self, page: Page, turn: Turn, cx: &mut Cx) {
        (self.page, self.turn) = (page, Some(turn));
        (self.leaf, self.has_leafed) = (0, false);
        self.scroll = ScrollHandle::new();
        self.follow(cx);
    }

    /// One page back. False on the first one.
    fn go_back(&mut self, cx: &mut Cx) -> bool {
        match self.page {
            Page::Question => return false,
            // What is asked about an AI has pages of its own.
            Page::Ais if self.ais.update(cx, |ais, cx| ais.go_back(cx)) => {}
            Page::Packs | Page::Ais => self.turn_to(Page::Question, Turn::Back, cx),
        }
        true
    }

    pub fn show_leaf(&mut self, leaf: usize, cx: &mut Cx) {
        (self.leaf, self.has_leafed) = (leaf, true);
        self.follow(cx);
    }

    /// Starts a pack. How that goes is seen on its page.
    fn play(&mut self, key: &SharedString, window: &mut Window, cx: &mut Cx) {
        let library = self.library(cx);
        let mut packs = library.packs.iter();
        let Some(pack) = packs.find(|pack| pack.key() == key) else {
            return;
        };
        if !pack.is_here() {
            // moru couldn't take it in. It is tried once more, and said why.
            return self.ask_packs(Asked::Link(key.clone()), cx);
        }
        let id = pack.id.clone();
        self.ask_packs(Asked::Play(id.clone()), cx);
        self.go(Place::Pack(id, Tab::Worlds), window, cx);
    }

    /// Gets the pack that is offered. It is among the packs from then on, and beside them is seen how far it is.
    fn get(&mut self, window: &mut Window, cx: &mut Cx) {
        self.act(Act::Get, cx);
        self.go_on(window, cx);
        let show = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.show_downloads(true, window, cx);
        };
        self.shell.update(cx, show).ok();
    }

    fn pick_folder(&mut self, window: &mut Window, cx: &mut Cx) {
        let pick = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.pick_folder_to_import(window, cx);
        };
        self.shell.update(cx, pick).ok();
    }

    fn later(&self, cx: &mut Cx) -> Button {
        button("later", words::LATER.say(cx))
            .ghost()
            .on_click(cx.listener(|first, _, window, cx| first.pass(window, cx)))
    }

    /// A page after the question: over it the way back, under it the way past all this.
    fn around(
        &self,
        parts: impl IntoIterator<Item = AnyElement>,
        window: &Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let (below, above) = if is_short(window) {
            (10., 10.)
        } else {
            (16., 18.)
        };
        let back = button("back", common::BACK.say(cx))
            .ghost()
            .icon(Icon::ArrowLeft)
            .on_click(cx.listener(|first, _, _, cx| {
                first.go_back(cx);
            }));
        let id = if self.page == Page::Ais {
            "ai"
        } else {
            "packs"
        };
        let page = single(id, &self.scroll);
        let page = match Breadth::Question.of(window) {
            Some((_, width)) => page.most(width),
            None => page,
        };
        let page = match self.turn {
            Some(turn) => page.turned(turn),
            None => page,
        };
        page.child(div().flex().ml(px(-10.)).mb(px(below)).child(back))
            .children(parts)
            .child(
                div()
                    .flex()
                    .justify_center()
                    .mt(px(above))
                    .child(self.later(cx)),
            )
            .into_any_element()
    }
}

impl Render for First {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let page = match self.page {
            Page::Question => ask::ask(self, window, cx),
            Page::Packs => found::packs(self, window, cx),
            Page::Ais => {
                let ais = self.ais.clone().into_any_element();
                self.around([ais], window, cx)
            }
        };
        div()
            .id("first")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|first, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && first.go_back(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|first, _, _, cx| {
                    if first.go_back(cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .size_full()
            .child(page)
    }
}
