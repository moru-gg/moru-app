//! How a pack's lines are doing: how many of each kind can be read in the person's language, and which mods still have some
//! that can't. Mods can be picked to be translated together, and the lines of one take the whole page, each beside its
//! translation. It stands on the page of the pack.

pub mod data;
mod kinds;
mod lines;
mod parts;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use std::{collections::BTreeSet, rc::Rc, sync::Arc};

use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Pixels, Point, Render,
    ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use moru_frame::{Desk, Place, Shell, say};
use moru_ui::{Field, FieldEvent};

use crate::{
    data::{Act, Lines, Now, Of, Part, Purpose, Rate, Source, Stands},
    kinds::Sizes,
};

pub struct Rates {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    pack: SharedString,
    /// What the page around it scrolls with, and how far down that was before one mod took all of it.
    scroll: ScrollHandle,
    left_at: Point<Pixels>,
    /// The mods scroll with this where they stand beside the kinds.
    beside: ScrollHandle,
    /// Those that are to be translated together.
    picked: Rc<BTreeSet<Of>>,
    /// The one whose lines have the page, as it was counted last.
    open: Option<Part>,
    lines: Lines,
    search: Entity<Field>,
    /// Of its lines only those that can't be read yet.
    only_left: bool,
    /// Those to show, as places among all it has, and which page of them.
    found: Vec<usize>,
    page: usize,
    /// Counts up whenever a row stands for another mod than before.
    revision: u64,
    rate: Option<Arc<Rate>>,
    _watch: [Subscription; 3],
}

impl Rates {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        pack: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| Field::new("find-line", "", window, cx).search().high(36.));
        let watch = [
            cx.observe(&desk, |rates, _, cx| rates.follow(cx)),
            cx.subscribe(&search, |rates, _, event, cx| {
                if *event == FieldEvent::Changed {
                    rates.page = 0;
                    rates.find(cx);
                }
            }),
            say(&desk, &shell, cx),
        ];
        // Nobody waits for a price any more.
        cx.on_release(|rates, cx| {
            let nothing = Act::Price(BTreeSet::new());
            rates.desk.update(cx, |desk, cx| {
                desk.act(cx, |source| source.act(&rates.pack, nothing))
            });
        })
        .detach();
        let mut rates = Self {
            desk,
            shell,
            pack,
            scroll: ScrollHandle::new(),
            left_at: Point::default(),
            beside: ScrollHandle::new(),
            picked: Rc::default(),
            open: None,
            lines: Lines::default(),
            search,
            only_left: false,
            found: Vec::new(),
            page: 0,
            revision: 0,
            rate: None,
            _watch: watch,
        };
        rates.follow(cx);
        rates
    }

    /// The page it stands on scrolls with this.
    pub fn scrolls_with(&mut self, scroll: &ScrollHandle) {
        self.scroll = scroll.clone();
    }

    fn now(&self, cx: &App) -> Now {
        self.desk.read(cx).now(&self.pack)
    }

    /// The numbers are others than they were, or the lines that were asked for are there.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let rate = desk.rate(&self.pack);
        let now = desk.now(&self.pack);
        let lines = match &self.open {
            Some(open) => desk.lines(&self.pack, &open.of),
            None => Lines::default(),
        };
        if self.rate != rate {
            let parts = rate.iter().flat_map(|rate| &rate.parts);
            if let Some(open) = &mut self.open {
                // One that has none left is on no list any more.
                match parts.clone().find(|part| part.of == open.of) {
                    Some(part) => open.clone_from(part),
                    None => open.count.done = open.count.all,
                }
            }
            let is_there = |of: &Of| parts.clone().any(|part| part.of == *of);
            if !self.picked.iter().all(is_there) {
                Rc::make_mut(&mut self.picked).retain(is_there);
                self.ask_price(cx);
            }
            self.revision += 1;
            self.rate = rate;
        }
        if now != Now::Nothing && !self.picked.is_empty() {
            self.clear(cx);
        }
        if self.lines != lines {
            self.lines = lines;
            self.find(cx);
        }
        cx.notify();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&self.pack, act))
        });
    }

    /// Goes through the lines again, after they, the words or the choice have changed.
    fn find(&mut self, cx: &mut Context<Self>) {
        let asked = self.search.read(cx).words().trim().to_lowercase();
        self.found.clear();
        if let Lines::Here(lines) = &self.lines {
            let has = |words: &str| words.to_lowercase().contains(&asked);
            let found = lines.iter().enumerate().filter(|(_, line)| {
                let is_wanted = !self.only_left || line.stands != Stands::There;
                is_wanted
                    && (asked.is_empty()
                        || has(&line.source)
                        || line.translation.as_deref().is_some_and(has))
            });
            self.found.extend(found.map(|(ix, _)| ix));
        }
        self.page = self
            .page
            .min(self.found.len().saturating_sub(1) / lines::ON_A_PAGE);
        cx.notify();
    }

    /// The lines of this one take the page.
    pub fn open(&mut self, part: &Part, cx: &mut Context<Self>) {
        self.left_at = self.scroll.offset();
        self.scroll.set_offset(Point::default());
        self.open = Some(part.clone());
        self.act(Act::Open(part.of.clone()), cx);
        self.follow(cx);
        // One has come for those that can't be read yet.
        self.look_anew(part.count.left() > 0, cx);
    }

    /// Back to the list of all of them. False where nothing else is there.
    pub fn leave(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = self.open.take().is_some();
        if was_open {
            self.scroll.set_offset(self.left_at);
            self.lines = Lines::default();
            self.find(cx);
        }
        was_open
    }

    /// Nothing is looked for any more.
    fn show_all(&mut self, cx: &mut Context<Self>) {
        self.look_anew(false, cx);
    }

    fn look_anew(&mut self, only_left: bool, cx: &mut Context<Self>) {
        (self.only_left, self.page) = (only_left, 0);
        self.search.update(cx, |field, cx| field.set_words("", cx));
        self.find(cx);
    }

    fn show_only_left(&mut self, only: bool, cx: &mut Context<Self>) {
        (self.only_left, self.page) = (only, 0);
        self.find(cx);
    }

    fn turn_to(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// Picks this one, or leaves it again.
    fn pick(&mut self, of: &Of, cx: &mut Context<Self>) {
        let picked = Rc::make_mut(&mut self.picked);
        if !picked.remove(of) {
            picked.insert(of.clone());
        }
        self.ask_price(cx);
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.picked = Rc::default();
        self.ask_price(cx);
        cx.notify();
    }

    fn ask_price(&mut self, cx: &mut Context<Self>) {
        self.act(Act::Price((*self.picked).clone()), cx);
    }

    /// Whether something is chosen here, and what comes next is to translate that.
    pub fn has_first(&self) -> bool {
        self.open.is_some() || !self.picked.is_empty()
    }

    /// Whether the lines of one mod have taken the place of everything else.
    pub fn shows_one(&self) -> bool {
        self.open.is_some()
    }

    /// The kinds alone, for a page that has [`Self::mods`] beside them.
    pub fn kinds(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let rate = self.rate.clone()?;
        let pictures = self.desk.read(cx).pictures(&self.pack);
        let (sizes, now) = (Sizes::of_kinds(window), self.now(cx));
        Some(kinds::kinds(&rate, now, pictures, sizes, window, cx))
    }

    /// The mods alone, as high as what they stand in. None where there is nothing for a side of its own.
    pub fn mods(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let rate = self.rate.clone()?;
        if self.shows_one() || rate.parts.is_empty() {
            return None;
        }
        let (sizes, now) = (Sizes::of_mods(window), self.now(cx));
        Some(parts::parts(self, &rate, now, sizes, window, cx))
    }

    /// To where only this is translated.
    fn translate(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.act(act, cx);
        self.go(window, cx);
    }

    fn translate_one(&mut self, of: Of, window: &mut Window, cx: &mut Context<Self>) {
        self.translate(Act::Translate(BTreeSet::from([of])), window, cx);
    }

    fn translate_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.translate(Act::Translate((*self.picked).clone()), window, cx);
    }

    fn translate_kind(&mut self, purpose: Purpose, window: &mut Window, cx: &mut Context<Self>) {
        self.translate(Act::TranslateKind(purpose), window, cx);
    }

    /// To where the pack is translated.
    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place::Translate(self.pack.clone());
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }
}

impl Render for Rates {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (sizes, now) = (Sizes::of(window), self.now(cx));
        let pictures = self.desk.read(cx).pictures(&self.pack);
        let Some(rate) = self.rate.clone() else {
            return div();
        };
        if let Some(part) = &self.open {
            let page = lines::page(self, part, &rate.languages, now, sizes, window, cx);
            return div().child(page);
        }
        div()
            .flex()
            .flex_col()
            .gap(sizes.apart)
            .child(kinds::kinds(&rate, now, pictures, sizes, window, cx))
            .when(!rate.parts.is_empty(), |all| {
                all.child(parts::parts(self, &rate, now, sizes, window, cx))
            })
    }
}
