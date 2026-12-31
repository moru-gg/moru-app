//! 「둘러보기」: finding a pack and getting it.

pub mod data;
mod grid;
mod picked;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
#[cfg(test)]
mod still;
mod words;

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window,
    div, point, prelude::FluentBuilder, px,
};
use moru_frame::{
    Desk, NoCurseForge, Place, Shell, Site, news::heading, say, sites, words as common,
};
use moru_ui::{
    Field, FieldEvent, Icon, Room, blank, button, form, is_short, page, page_button, reading,
    select, single, stuck, waits,
};

use crate::data::{Act, Found, Pack, Query, Sort, Source, State};

const LOADERS: [&str; 3] = ["Fabric", "Forge", "NeoForge"];
const SORTS: [Sort; 2] = [Sort::Downloads, Sort::Updated];

pub struct Browse {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    scroll: ScrollHandle,
    search: Entity<Field>,
    /// The pack that is looked at, by its id.
    picked: Option<SharedString>,
    /// The one it was asked for what is in it.
    looked_into: Option<SharedString>,
    grid: FocusHandle,
    /// Whether the grid had the keyboard in the last frame, and whether the pack it is at should come into sight.
    was_ringed: bool,
    reveal: Rc<Cell<bool>>,
    /// How many packs there were when more were asked for.
    asked_at: Rc<Cell<usize>>,
    _watch: [Subscription; 3],
}

impl Browse {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = desk.read(cx).query();
        let words = query.words.clone();
        let search = cx.new(|cx| {
            let field = Field::new("search", "", window, cx).search();
            let mut field = field.roomy().quiet();
            field.set_words(words, cx);
            field
        });
        let watch = [
            cx.observe(&desk, |_, _, cx| cx.notify()),
            say(&desk, &shell, cx),
            cx.subscribe(&search, |browse, search, event, cx| {
                if *event == FieldEvent::Changed {
                    let words = search.read(cx).words().to_owned();
                    browse.look(|query| query.words = words.into(), cx);
                }
            }),
        ];
        let browse = Self {
            desk,
            shell,
            scroll: ScrollHandle::new(),
            search,
            picked: None,
            looked_into: None,
            grid: cx.focus_handle(),
            was_ringed: false,
            reveal: Rc::default(),
            asked_at: Rc::default(),
            _watch: watch,
        };
        // The first time nobody has asked for anything yet, and what went wrong the last time may be over.
        let found = browse.desk.read(cx).found();
        if found.packs.is_empty() || matches!(found.state, State::Failed | State::Offline) {
            cx.defer_in(window, |browse, _, cx| browse.act(Act::Look(query), cx));
        }
        browse
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    pub fn look(&mut self, change: impl FnOnce(&mut Query), cx: &mut Context<Self>) {
        let before = self.desk.read(cx).query();
        let mut query = before.clone();
        change(&mut query);
        if query != before {
            self.asked_at.set(0);
            self.scroll.set_offset(point(px(0.), px(0.)));
            self.act(Act::Look(query), cx);
        }
    }

    /// The one that is looked through.
    pub fn site(&self, cx: &App) -> Site {
        self.desk.read(cx).query().site
    }

    /// The same on the other site.
    pub fn look_on(&mut self, site: Site, cx: &mut Context<Self>) {
        // What is looked at is only there.
        (self.picked, self.looked_into) = (None, None);
        self.look(|query| query.site = site, cx);
    }

    /// Everything there is, as one finds it the first time.
    fn show_everything(&mut self, cx: &mut Context<Self>) {
        let Query { site, sort, .. } = self.desk.read(cx).query();
        self.search
            .update(cx, |search, cx| search.set_words("", cx));
        self.look(
            |query| {
                *query = Query {
                    site,
                    sort,
                    ..Query::default()
                }
            },
            cx,
        );
    }

    pub fn pick(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.picked.as_ref() != Some(&id) {
            self.picked = Some(id);
            cx.notify();
        }
    }

    /// Asks what is in the pack that is shown beside the others, whoever picked it.
    fn look_into(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.looked_into.as_ref() != Some(id) {
            self.looked_into = Some(id.clone());
            let (browse, act) = (cx.entity(), Act::LookInto(id.clone()));
            cx.defer(move |cx| browse.update(cx, |browse, cx| browse.act(act, cx)));
        }
    }

    /// Where the pack is that is looked at.
    fn place(&mut self, packs: &[Pack]) -> Option<usize> {
        let first = packs.first()?;
        let picked = self.picked.get_or_insert_with(|| {
            // To begin with, something that isn't installed yet.
            let new = packs.iter().find(|pack| pack.installed.is_none());
            new.unwrap_or(first).id.clone()
        });
        Some(
            packs
                .iter()
                .position(|pack| pack.id == *picked)
                .unwrap_or(0),
        )
    }

    /// The same question once more, after nobody has answered it.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        let query = self.desk.read(cx).query();
        self.act(Act::Look(query), cx);
    }

    fn get(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.act(Act::Install(id), cx);
        self.show_downloads(window, cx);
    }

    fn show_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.show_downloads(true, window, cx))
            .ok();
    }

    /// Scrolls so that what is `down` from the top of the page is at the top of the window.
    pub fn scroll_to(&mut self, down: f32, cx: &mut Context<Self>) {
        let down = px(down).min(self.scroll.max_offset().y);
        self.scroll.set_offset(point(px(0.), -down));
        cx.notify();
    }

    pub fn search(&self) -> &Entity<Field> {
        &self.search
    }
}

impl Render for Browse {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = words::FIND.say(cx);
        self.search
            .update(cx, |search, cx| search.set_hint(hint, cx));
        let found = self.desk.read(cx).found();
        if found.state == State::Offline {
            return self.offline(cx).into_any_element();
        }
        let query = self.desk.read(cx).query();
        page("browse", &self.scroll)
            .child(self.head(&found, window, cx))
            .child(self.tools(&query, window, cx))
            .child(self.results(found, &query, window, cx))
            .into_any_element()
    }
}

impl Browse {
    fn head(
        &self,
        found: &Found,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let back = cx.listener(|browse, _: &ClickEvent, window, cx| {
            browse
                .shell
                .update(cx, |shell, cx| shell.back(window, cx))
                .ok();
        });
        let import = button("import", words::IMPORT.say(cx))
            .icon(Icon::Folder)
            .on_click(self.to(Place::Import, cx));
        // What there is answers the question before this one.
        let looks = found.state == State::Looking && !found.packs.is_empty();
        let desk = self.desk.read(cx);
        let choice = desk.has_choice().then(|| {
            let (on, view) = (desk.query().site, cx.entity());
            sites(on, move |site, _, cx| {
                view.update(cx, |browse, cx| browse.look_on(site, cx))
            })
        });
        heading(common::BROWSE.say(cx), back, cx)
            .children(choice)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .ml_auto()
                    .gap(px(12.))
                    .when(looks, |end| end.child(waits("looking")))
                    .child(page_button(import, window)),
            )
    }

    fn to(
        &self,
        place: Place,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |browse, _: &ClickEvent, window, cx| browse.go(place.clone(), window, cx))
    }

    fn tools(
        &self,
        query: &Query,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let minecrafts = self.desk.read(cx).minecrafts();

        let any = words::ANY_MINECRAFT.say(cx);
        let names = std::iter::once(any.clone()).chain(minecrafts.iter().cloned());
        let chosen = query.minecraft.as_ref();
        let chosen = chosen.and_then(|wanted| minecrafts.iter().position(|one| one == wanted));
        // One that isn't among them any more is none of them.
        let is_known = query.minecraft.is_none() || chosen.is_some();
        let versions = select(
            "minecraft",
            any.clone(),
            names.collect(),
            is_known.then(|| chosen.map_or(0, |ix| ix + 1)),
        )
        .on_choose(cx.processor(move |browse, ix: usize, _, cx| {
            let version = ix.checked_sub(1).map(|ix| minecrafts[ix].clone());
            browse.look(|query| query.minecraft = version, cx)
        }));

        let names = std::iter::once(words::ANY_LOADER.say(cx));
        let names = names.chain(LOADERS.map(SharedString::new_static));
        let chosen = query.loader.as_ref().and_then(|wanted| {
            let mut loaders = LOADERS.iter();
            loaders.position(|loader| *loader == &**wanted)
        });
        let loaders = select(
            "loader",
            words::LOADER.say(cx),
            names.collect(),
            Some(chosen.map_or(0, |ix| ix + 1)),
        )
        .on_choose(cx.processor(|browse, ix: usize, _, cx| {
            let loader = ix.checked_sub(1).map(|ix| LOADERS[ix].into());
            browse.look(|query| query.loader = loader, cx)
        }));

        let names = SORTS.iter().map(|sort| words::sort(*sort).say(cx));
        let sort =
            select(
                "sort",
                words::ORDER.say(cx),
                names.collect(),
                SORTS.iter().position(|sort| *sort == query.sort),
            )
            .on_choose(cx.processor(|browse, ix: usize, _, cx| {
                browse.look(|query| query.sort = SORTS[ix], cx)
            }));
        let is_compact = Room::of(window).is_compact();
        let selects = [versions, loaders, sort].map(|select| match is_compact {
            true => select.lettering(13.),
            false => select,
        });

        div()
            .flex()
            .items_center()
            .gap(px(8.))
            // Nearer to the heading than what follows is to it.
            .when(is_short(window), |tools| tools.mt(px(-6.)))
            .child(div().flex_1().min_w_0().child(self.search.clone()))
            .children(selects)
    }

    fn results(
        &mut self,
        found: Arc<Found>,
        query: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if found.state == State::Failed {
            let why = found.why.map_or(words::NO_ANSWER, NoCurseForge::word);
            let stuck = stuck("failed", Icon::Alert, why.say(cx)).in_middle();
            if !found.why.is_none_or(NoCurseForge::may_answer) {
                return stuck.into_any_element();
            }
            let again = button("again", common::RETRY.say(cx))
                .primary()
                .icon(Icon::Refresh)
                .on_click(cx.listener(|browse, _, _, cx| browse.look_again(cx)));
            return stuck.action(again).into_any_element();
        }
        let Some(at) = self.place(&found.packs) else {
            return match found.state {
                State::Looking => reading("first", words::LOOKING.say(cx)).into_any_element(),
                _ => nothing(query, window, cx).into_any_element(),
            };
        };
        self.look_into(&found.packs[at].id, cx);
        let is_old = found.state == State::Looking;
        let front = grid::front(&**self.desk.read(cx), &found.packs[at], |art| art.round(6.));
        let picked = picked::picked(front, &found.packs[at], window, cx);
        form(picked)
            .child(
                div()
                    .when(is_old, |grid| grid.opacity(0.55))
                    .child(self.grid(found, at, window, cx)),
            )
            .into_any_element()
    }

    /// What can still be done without the network.
    fn offline(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mine = button("mine", words::MINE.say(cx))
            .primary()
            .icon(Icon::Grid)
            .on_click(self.to(Place::Home, cx));
        let again = button("again", words::CHECK_AGAIN.say(cx))
            .icon(Icon::Refresh)
            .on_click(cx.listener(|browse, _, _, cx| browse.look_again(cx)));
        single("offline", &self.scroll).child(
            stuck("no-network", Icon::WifiOff, words::OFFLINE.say(cx))
                .says(words::STILL_PLAYS.say(cx))
                .action(mine)
                .action(again),
        )
    }
}

fn nothing(query: &Query, window: &Window, cx: &mut Context<Browse>) -> impl IntoElement + use<> {
    let above = window.viewport_size().height * 0.11;
    let asked = query.words.trim();
    let (title, does) = match asked.is_empty() {
        true => (words::NOTHING.say(cx), words::EVERYTHING),
        false => (common::no_such_name(asked, cx), common::CLEAR_SEARCH),
    };
    let everything = button("everything", does.say(cx))
        .primary()
        .icon(Icon::X)
        .on_click(cx.listener(|browse, _, _, cx| browse.show_everything(cx)));
    div().pt(above).child(
        blank("nothing", Icon::Search, title)
            .action(everything)
            .in_middle(),
    )
}
