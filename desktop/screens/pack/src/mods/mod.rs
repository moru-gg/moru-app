//! 「모드」: everything that is in the pack, found, filtered, switched, updated and added.

mod add;
mod item;
mod news;
mod words;

use std::{collections::HashSet, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, Context, Div, Edges, Entity, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, PathPromptOptions, Point, Render, ScrollHandle, SharedString,
    Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Place, Shell, Site, Word};
use moru_ui::{
    Blank, Breadth, Button, Colors, Drawer, Field, FieldEvent, Icon, Side, Type, blank, button,
    icon_button, page_button, rows, side, sides, text,
};

use self::item::At;
use crate::{
    data::{Act, Content, Kind, Pack, Source, Speech, State, Work},
    parts::{by_file, looking, unread},
    safety::{self, Question},
    summary::Sizes,
};

/// Files dragged over any part of the tab light its strip up.
const GROUP: &str = "mods";
/// How many there usually are at most: there is room for that many before anybody knows.
const MANY: usize = 999;
const SOME: usize = 99;

/// Why it is better to ask first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Others need the one that should go.
    Needed,
    /// The pack's maker has settled on the version it has.
    Update,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Mine,
    Newer,
    /// Changed alone, so that it isn't what the pack has.
    Changed,
    Off,
    Untranslated,
    Trouble,
}

impl Filter {
    const ALL: [(Self, Word); 7] = [
        (Self::All, Word("모두", "All")),
        (Self::Mine, Word("직접 추가한 것", "Added by you")),
        (Self::Newer, Word("새 버전", "Updates")),
        (Self::Changed, Word("버전이 다른 것", "Other versions")),
        (Self::Off, Word("꺼 둔 것", "Disabled")),
        (Self::Untranslated, Word("번역이 없는 것", "Untranslated")),
        (Self::Trouble, Word("문제가 있는 것", "With issues")),
    ];

    /// These are only worth a word when there are some.
    fn is_rare(self) -> bool {
        matches!(self, Self::Mine | Self::Changed | Self::Trouble)
    }

    fn lets(self, content: &Content) -> bool {
        match self {
            Self::All => true,
            Self::Mine => content.mine,
            Self::Changed => content.pack_version.is_some(),
            Self::Newer => content.update.is_some(),
            Self::Off => !content.enabled,
            Self::Untranslated => content.speech == Some(Speech::Untranslated),
            Self::Trouble => content.problem.is_some(),
        }
    }

    /// How many it lets through. None as long as nobody knows.
    fn count(self, pack: &Pack) -> Option<usize> {
        let count = pack.mods.iter().filter(|content| self.lets(content));
        let count = count.count();
        let is_known = match self {
            Self::Newer => pack.reading.newer == State::Here,
            // They are looked through once they are listed.
            Self::Untranslated => pack.mods.iter().any(|content| content.speech.is_some()),
            _ => true,
        };
        (count > 0 || is_known && pack.count(Kind::Mods).is_some()).then_some(count)
    }
}

pub struct Mods {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    id: SharedString,
    kind: Kind,
    filter: Filter,
    search: Entity<Field>,
    chosen: HashSet<SharedString>,
    /// What waits for an answer before something is done to it.
    asked: Option<(SharedString, Asked)>,
    adding: bool,
    offer_search: Entity<Field>,
    /// Whether the reason of a failure is unfolded.
    details: bool,
    offers_scroll: ScrollHandle,
    /// The rows to show, as places in the pack's content.
    found: Rc<[usize]>,
    /// Counts up whenever `found` or the rows behind it change.
    revision: u64,
    _watch: Vec<Subscription>,
}

impl Mods {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        id: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            let field = Field::new("search", "", window, cx).search();
            field.roomy().quiet()
        });
        let offer_search = cx.new(|cx| Field::new("offer-search", "", window, cx).search());
        let watch = vec![
            cx.observe(&desk, |mods, _, cx| mods.find(cx)),
            cx.subscribe(&search, |mods, _, event, cx| {
                if *event == FieldEvent::Changed {
                    mods.find(cx);
                }
            }),
            cx.subscribe(&offer_search, |mods, _, event, cx| {
                if *event == FieldEvent::Changed {
                    mods.find_offers(cx);
                }
            }),
        ];
        let mut mods = Self {
            desk,
            shell,
            id,
            kind: Kind::Mods,
            filter: Filter::All,
            search,
            chosen: HashSet::new(),
            asked: None,
            adding: false,
            offer_search,
            details: false,
            offers_scroll: ScrollHandle::new(),
            found: Rc::new([]),
            revision: 0,
            _watch: watch,
        };
        mods.find(cx);
        mods
    }

    fn pack(&self, cx: &App) -> Arc<Pack> {
        self.desk.read(cx).pack(&self.id)
    }

    /// Goes through the content again, after the words, the filter or the pack have changed.
    fn find(&mut self, cx: &mut Context<Self>) {
        let pack = self.pack(cx);
        let content = pack.content(self.kind);
        let asked = self.search.read(cx).words().trim().to_lowercase();
        let has = |words: &str| words.to_lowercase().contains(&asked);
        let mods = self.kind == Kind::Mods;
        self.found = content
            .iter()
            .enumerate()
            .filter(|(_, content)| !mods || self.filter.lets(content))
            .filter(|(_, content)| {
                asked.is_empty()
                    || has(&content.name)
                    || has(&content.author.ko)
                    || has(&content.author.en)
                    || (mods && has(&content.id))
            })
            .map(|(ix, _)| ix)
            .collect();
        self.revision += 1;
        let hints = (
            words::FIND_HERE.say(cx),
            words::offer_hint(&pack.minecraft, &pack.loader_name, cx),
        );
        self.search
            .update(cx, |field, cx| field.set_hint(hints.0, cx));
        self.offer_search
            .update(cx, |field, cx| field.set_hint(hints.1, cx));
        cx.notify();
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn is_adding(&self) -> bool {
        self.adding
    }

    /// Whether something on this tab has the one green button there should be.
    pub fn has_first(&self) -> bool {
        self.adding || matches!(self.asked, Some((_, Asked::Update)))
    }

    #[cfg(feature = "shots")]
    pub fn search(&self) -> &Entity<Field> {
        &self.search
    }

    pub fn offer_search(&self) -> &Entity<Field> {
        &self.offer_search
    }

    pub fn offers_scroll(&self) -> &ScrollHandle {
        &self.offers_scroll
    }

    pub fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&self.id, act))
        });
    }

    pub fn add_files(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.act(Act::AddFiles(self.kind, files), cx);
    }

    /// Has a person pick files with the window the system has for that.
    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |mods, cx| match picked.await {
            Ok(Ok(Some(files))) => {
                mods.update(cx, |mods, cx| mods.add_files(files, cx)).ok();
            }
            Ok(Err(_)) => {
                mods.update(cx, |mods, cx| {
                    let words = words::NO_WINDOW.say(cx);
                    mods.shell.update(cx, |shell, cx| shell.say(words, cx)).ok()
                })
                .ok();
            }
            // Nothing was picked.
            Ok(Ok(None)) | Err(_) => {}
        })
        .detach();
    }

    /// To where a mod nobody has translated yet is translated.
    pub fn translate(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.act(Act::TranslateMod(id), cx);
        let place = Place::Translate(self.id.clone());
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    pub fn show_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.kind = kind;
        self.filter = Filter::All;
        self.chosen.clear();
        self.asked = None;
        self.search.update(cx, |field, cx| field.set_words("", cx));
        if self.adding {
            self.find_offers(cx);
        }
        self.find(cx);
    }

    pub fn show_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.find(cx);
    }

    pub fn choose(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if !self.chosen.remove(id) {
            self.chosen.insert(id.clone());
        }
        cx.notify();
    }

    pub fn open_drawer(&mut self, open: bool, cx: &mut Context<Self>) {
        self.adding = open;
        if open {
            self.find_offers(cx);
        }
        cx.notify();
    }

    /// Asks the site for what the words in the drawer say.
    pub fn find_offers(&mut self, cx: &mut Context<Self>) {
        let words = self.offer_words(cx);
        self.act(Act::FindOffers(self.kind, words), cx);
    }

    /// The same on the other site.
    pub fn find_on(&mut self, site: Site, cx: &mut Context<Self>) {
        self.offers_scroll.set_offset(Point::default());
        let words = self.offer_words(cx);
        self.act(Act::FindOn(site, self.kind, words), cx);
    }

    fn offer_words(&self, cx: &App) -> SharedString {
        let words = self.offer_search.read(cx).words();
        words.trim().to_owned().into()
    }

    /// What wasn't found in the pack may be on a site.
    fn find_elsewhere(&mut self, cx: &mut Context<Self>) {
        let words = self.search.read(cx).words().to_owned();
        self.offer_search
            .update(cx, |field, cx| field.set_words(words, cx));
        self.open_drawer(true, cx);
    }

    pub fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details = !self.details;
        cx.notify();
    }

    /// Whether the others that need it shall go too.
    pub fn ask_about_others(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.ask(id, Asked::Needed, cx);
    }

    fn ask(&mut self, id: SharedString, asked: Asked, cx: &mut Context<Self>) {
        self.asked = Some((id, asked));
        self.find(cx);
    }

    /// Says what a newer version alone may do to the pack, or puts that away again.
    pub fn ask_to_update(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let asked = Asked::Update;
        match self.asked.as_ref() == Some(&(id.clone(), asked)) {
            true => self.answer(None, cx),
            false => self.ask(id, asked, cx),
        }
    }

    fn turn(&mut self, id: &SharedString, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind == Kind::Mods && !on {
            true => self.let_go(vec![id.clone()], false, window, cx),
            false => self.act(Act::Enable(self.kind, vec![id.clone()], on), cx),
        }
    }

    fn remove(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind != Kind::Mods {
            return self.act(Act::Remove(self.kind, vec![id.clone()]), cx);
        }
        let pack = self.pack(cx);
        let mut mods = pack.mods.iter();
        let is_needed = mods.any(|content| {
            content.id == *id && !content.needed_by.is_empty() && !pack.is_fixed(content)
        });
        match is_needed {
            true => self.ask_about_others(id.clone(), cx),
            false => self.let_go(vec![id.clone()], true, window, cx),
        }
    }

    /// A mod that others need goes, with these others or alone.
    fn remove_needed(
        &mut self,
        id: SharedString,
        with_others: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked = None;
        self.find(cx);
        let mut ids = vec![id];
        if with_others {
            let pack = self.pack(cx);
            let others = pack.needing(&ids[0]).into_iter();
            ids.extend(others.map(|content| content.id.clone()));
        }
        self.let_go(ids, true, window, cx);
    }

    /// Mods go. First it is said what worlds lose with them, and that a pack may not work without its own.
    fn let_go(
        &mut self,
        ids: Vec<SharedString>,
        removes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pack = self.pack(cx);
        // One that is off already stays as it is.
        let goes = |content: &&Content| ids.contains(&content.id) && (removes || content.enabled);
        let mods: Vec<&Content> = pack.mods.iter().filter(goes).collect();
        if mods.is_empty() {
            return;
        }
        let ids = mods.iter().map(|content| content.id.clone()).collect();
        let harms_worlds = pack.may_harm_worlds(mods.iter().copied());
        let are_the_packs = mods.iter().any(|content| pack.is_fixed(content));
        let act = match removes {
            true => Act::Remove(Kind::Mods, ids),
            false => Act::Enable(Kind::Mods, ids, false),
        };
        // One that is only off can be switched on again.
        if !harms_worlds && !(removes && are_the_packs) {
            self.chosen.clear();
            return self.act(act, cx);
        }
        let question = Question {
            title: words::shall_go(&mods, removes, cx),
            why: are_the_packs.then(|| words::may_break(mods.len(), removes).say(cx)),
            harms_worlds,
            harm: words::lost_with(mods.len()).say(cx),
            go: words::go(mods.len(), removes),
            protect: words::protect(removes),
            signs: [Some(Icon::Download), removes.then_some(Icon::Trash)],
        };
        let view = cx.weak_entity();
        let go = move |_: &mut Window, cx: &mut App| {
            let act = act.clone();
            view.update(cx, |mods, cx| {
                mods.chosen.clear();
                mods.act(act, cx)
            })
            .ok();
        };
        safety::ask(&self.desk, &self.shell, &self.id, question, go, window, cx);
    }

    /// The answer to that question; `None` keeps it.
    pub fn answer(&mut self, act: Option<Act>, cx: &mut Context<Self>) {
        self.asked = None;
        match act {
            Some(act) => self.act(act, cx),
            None => self.find(cx),
        }
    }

    /// To what the version of the pack would change that has the newer mod.
    pub fn update_pack(
        &mut self,
        version: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = Place::Versions(self.id.clone(), Some(version));
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// All that are chosen go.
    pub fn let_chosen_go(&mut self, removes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.chosen.iter().cloned().collect();
        self.let_go(chosen, removes, window, cx);
    }

    fn choose_none(&mut self, cx: &mut Context<Self>) {
        self.chosen.clear();
        cx.notify();
    }

    /// What there is of each kind, and where there is more.
    fn kinds(&self, pack: &Pack, window: &Window, cx: &mut Context<Self>) -> Div {
        let kinds = Kind::ALL.into_iter().enumerate().map(|(ix, kind)| {
            let most = if kind == Kind::Mods { MANY } else { SOME };
            let count = (words::kind(kind), pack.total(kind), most);
            let show = move |mods: &mut Self, cx: &mut Context<Self>| mods.show_kind(kind, cx);
            counted(("kinds", ix), count, self.kind == kind, show, cx)
        });
        let kinds = sides(kinds.collect(), cx);
        let mut mods = pack.mods.iter();
        let can_update = self.kind == Kind::Mods
            && !matches!(pack.work, Work::Updating { .. } | Work::Updated(_))
            && mods.any(|content| content.update.is_some() && !pack.is_fixed(content));
        let update_all = match pack.own {
            true => words::UPDATE_ALL,
            false => words::UPDATE_MINE,
        };
        let update_all = can_update.then(|| {
            page_button(button("update-all", update_all.say(cx)), window)
                .icon(Icon::Refresh)
                .on_click(cx.listener(|mods, _, _, cx| mods.act(Act::UpdateAll, cx)))
        });
        let site = self.desk.read(cx).offers(&self.id, self.kind).site;
        let find = page_button(button("open-add", words::find_on(site, None, cx)), window)
            .named(words::find_on(site, Some(self.kind), cx))
            .icon(Icon::Search)
            .on_click(cx.listener(|mods, _, _, cx| mods.open_drawer(true, cx)));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(kinds)
            .child(div().flex().gap(px(8.)).children(update_all).child(find))
    }

    /// What is to be seen of them, or once some are chosen, what to do with these.
    fn tools(&self, pack: &Pack, is_wide: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let line = match self.kind {
            Kind::Mods if !self.chosen.is_empty() => Some(self.bulk(window, cx)),
            // Which of these there are goes by what is in the list.
            Kind::Mods => pack.count(Kind::Mods).map(|_| self.filters(pack, cx)),
            Kind::ResourcePacks => {
                let order = text(words::ORDER.say(cx)).style(Type::of(13., 500, 18.));
                Some(div().child(order.color(cx.colors().fg_muted)))
            }
            Kind::Shaders | Kind::DataPacks => None,
        };
        div()
            .flex()
            .map(|tools| match is_wide {
                true => tools.items_center().gap(px(18.)),
                false => tools.flex_col().gap(px(10.)),
            })
            .child(div().flex_none().w(px(300.)).child(self.search.clone()))
            .children(line)
    }

    fn filters(&self, pack: &Pack, cx: &mut Context<Self>) -> Div {
        let filters = Filter::ALL.into_iter().enumerate();
        let filters = filters.filter_map(|(ix, (filter, word))| {
            let count = filter.count(pack);
            let is_on = self.filter == filter;
            let is_worth_it = !filter.is_rare() || is_on || count.is_some_and(|count| count > 0);
            let show = move |mods: &mut Self, cx: &mut Context<Self>| mods.show_filter(filter, cx);
            let most = match filter {
                Filter::All | Filter::Untranslated => MANY,
                _ => SOME,
            };
            is_worth_it.then(|| counted(("filters", ix), (word, count, most), is_on, show, cx))
        });
        div().flex().child(sides(filters.collect(), cx))
    }

    /// As high as what it takes the place of.
    fn bulk(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let turn_on = cx.listener(|mods, _, _, cx| {
            let chosen = mods.chosen.drain().collect();
            mods.act(Act::Enable(Kind::Mods, chosen, true), cx)
        });
        let turn_off = cx.listener(|mods, _, window, cx| mods.let_chosen_go(false, window, cx));
        let remove = cx.listener(|mods, _, window, cx| mods.let_chosen_go(true, window, cx));
        let none = cx.listener(|mods, _, _, cx| mods.choose_none(cx));
        let small = |id: &'static str, word: Word| page_button(button(id, word.say(cx)), window);
        let count = text(words::chosen(self.chosen.len(), cx)).style(Type::BODY);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(35.))
            .child(div().flex_none().child(count.tabular()))
            .child(small("turn-on", words::TURN_ON).on_click(turn_on))
            .child(small("turn-off", words::TURN_OFF).on_click(turn_off))
            .child(
                small("delete-chosen", words::go(2, true))
                    .ghost()
                    .icon(Icon::Trash)
                    .on_click(remove),
            )
            .child(icon_button("choose-none", Icon::X, words::CHOOSE_NONE.say(cx)).on_click(none))
    }

    fn list(
        &self,
        pack: Arc<Pack>,
        is_wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (kind, found) = (self.kind, self.found.clone());
        let across = if is_wide { 2 } else { 1 };
        let lines = found.len().div_ceil(across);
        let asked = self.asked.as_ref().and_then(|(id, asked)| {
            let content = pack.content(kind);
            let ix = found.iter().position(|ix| content[*ix].id == *id)?;
            Some((ix, *asked))
        });
        let needing: Vec<SharedString> = match &self.asked {
            Some((id, Asked::Needed)) => {
                let needing = pack.needing(id).into_iter();
                needing.map(|content| content.name.clone()).collect()
            }
            _ => Vec::new(),
        };
        let chosen = self.chosen.clone();
        let can_translate = self.desk.read(cx).can().translate_mod && !pack.only_whole;
        let view = cx.entity();
        let has_question = move |line: usize| asked.is_some_and(|(ix, _)| ix / across == line);
        let expect = move |line: usize| match has_question(line) {
            true => item::height(is_wide) + item::QUESTION,
            false => item::height(is_wide),
        };
        let one = move |ix: usize, window: &Window, cx: &App| {
            let content = &pack.content(kind)[found[ix]];
            let line = ix / across;
            let at = At {
                kind,
                is_close: is_wide,
                is_first: ix == 0,
                is_last: ix + 1 == found.len(),
                edges: Edges {
                    top: line == 0,
                    right: (ix + 1).is_multiple_of(across),
                    bottom: line + 1 == lines && !has_question(line),
                    left: ix.is_multiple_of(across),
                },
                chosen: chosen.contains(&content.id),
                fixed: pack.is_fixed(content),
                asked: asked.filter(|(at, _)| *at == ix).map(|(_, asked)| asked),
                can_translate,
                backed_up: match &pack.work {
                    Work::BackingUp {
                        mods,
                        done_mb,
                        total_mb,
                    } if mods.contains(&content.id) => Some((*done_mb, *total_mb)),
                    _ => None,
                },
            };
            let row = item::row(&view, content, at, &pack.languages, window, cx);
            let question = at.asked.map(|asked| {
                let is_last = line + 1 == lines;
                item::question(&view, content, asked, &needing, is_last, window, cx)
            });
            (row, question)
        };
        let count = self.found.len();
        let build = move |line: usize, window: &mut Window, cx: &mut App| {
            let mut asks = None;
            let halves: Vec<Div> = (0..across)
                .map(|half| {
                    let ix = line * across + half;
                    let place = div().flex_1().min_w_0();
                    // Between the two, however many the last line has.
                    let place = place.when(half + 1 < across, |place| {
                        place.border_r_1().border_color(cx.colors().line)
                    });
                    if ix >= count {
                        return place;
                    }
                    let (row, question) = one(ix, window, cx);
                    asks = asks.take().or(question);
                    place.child(row)
                })
                .collect();
            let line = div().child(div().flex().children(halves)).children(asks);
            line.into_any_element()
        };
        let p = cx.colors();
        let id = SharedString::from(format!("list-{kind:?}"));
        div()
            .rounded(px(8.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .child(rows(id, lines, self.revision, expect, build))
    }

    fn elsewhere(&self, cx: &mut Context<Self>) -> Button {
        let site = self.desk.read(cx).offers(&self.id, self.kind).site;
        button("find-elsewhere", words::find_on(site, None, cx))
            .icon(Icon::Search)
            .on_click(cx.listener(|mods, _, _, cx| mods.find_elsewhere(cx)))
    }

    fn nothing_yet(&self, says: Word, cx: &mut Context<Self>) -> Blank {
        let import = button("import-first", words::import(self.kind).say(cx))
            .icon(Icon::Plus)
            .on_click(cx.listener(|mods, _, _, cx| mods.pick_files(cx)));
        let import = if self.adding {
            import
        } else {
            import.primary()
        };
        blank(
            "nothing-yet",
            mark_of(self.kind),
            words::none(self.kind).say(cx),
        )
        .says(says.say(cx))
        .action(import)
        .action(self.elsewhere(cx))
    }

    /// In place of the lines of a pack that has no mods: these come first.
    pub fn before_lines(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let work = news::work(&self.pack(cx).work, self.details, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .min_w_0()
            .children(work)
            .child(alone(window).child(self.nothing_yet(words::BEFORE_LINES, cx)))
    }

    /// In place of a list with nothing in it, because there is nothing or because nothing is as it is looked for.
    fn nothing(&self, pack: &Pack, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if pack.content(self.kind).is_empty() {
            return self.nothing_yet(words::can_be_imported(self.kind), cx);
        }
        if self.search.read(cx).words().trim().is_empty() {
            let all = button("show-all", words::SHOW_ALL.say(cx))
                .on_click(cx.listener(|mods, _, _, cx| mods.show_filter(Filter::All, cx)));
            let mark = mark_of(self.kind);
            return blank("none-like-this", mark, words::NONE_LIKE_THIS.say(cx))
                .action(all)
                .in_middle();
        }
        let clear = button("clear-search", words::CLEAR_SEARCH.say(cx)).on_click(cx.listener(
            |mods, _, _, cx| {
                mods.search.update(cx, |field, cx| field.set_words("", cx));
            },
        ));
        blank("nothing-found", Icon::Search, words::NOTHING_FOUND.say(cx))
            .action(clear)
            .action(self.elsewhere(cx))
            .in_middle()
    }

    /// Files of this computer go in as well, dropped anywhere on the page or picked here.
    fn by_files(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let pick = page_button(button("pick-file", words::PICK_FILE.say(cx)), window)
            .icon(Icon::Folder)
            .on_click(cx.listener(|mods, _, _, cx| mods.pick_files(cx)));
        by_file(GROUP, words::can_be_imported(self.kind).say(cx), pick, cx)
    }
}

/// One of a few beside each other, with how many there are, and room for `most`. What is known only later pushes none of the
/// others.
fn counted(
    id: (&'static str, usize),
    (word, count, most): (Word, Option<usize>, usize),
    is_on: bool,
    show: impl Fn(&mut Mods, &mut Context<Mods>) + 'static,
    cx: &mut Context<Mods>,
) -> Side {
    side(id, words::so_many(word, count, cx), is_on, false)
        .room_for(words::so_many(word, Some(most), cx))
        .on_click(cx.listener(move |mods, _, _, cx| show(mods, cx)))
}

fn mark_of(kind: Kind) -> Icon {
    match kind {
        Kind::Mods => Icon::Package,
        Kind::Shaders => Icon::Sparkles,
        Kind::ResourcePacks => Icon::Layers,
        Kind::DataPacks => Icon::Database,
    }
}

/// What stands so far below what is above it where there is no list.
fn in_the_middle(above: f32) -> Div {
    div().w_full().max_w(px(530.)).mx_auto().pt(px(above))
}

/// `.blank-mods`: the same right below the tabs, further down in a high window.
fn alone(window: &Window) -> Div {
    let (sizes, high) = (Sizes::of(window), window.viewport_size().height);
    let above = f32::from(high) * sizes.pick(0.04, 0.08);
    // The margin of the page is a little more than it has there.
    in_the_middle(above + sizes.pick(6., -2.))
}

impl Mods {
    /// What a site has for this pack, beside the page.
    pub fn drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Drawer {
        let offers = self.desk.read(cx).offers(&self.id, self.kind);
        add::adding(self, &self.pack(cx), &offers, window, cx)
    }
}

impl Render for Mods {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pack = self.pack(cx);
        let can_translate = self.desk.read(cx).can().translate_mod && !pack.only_whole;
        let has_none = |kind| pack.count(kind) == Some(0);
        // Without anything of any kind there is nothing to go between, and nothing to look through in an empty list.
        let is_bare = Kind::ALL.into_iter().all(has_none);
        let is_empty = has_none(self.kind);
        let sizes = Sizes::of(window);
        // Then two of them stand beside each other.
        let is_wide = Breadth::Whole.of(window).is_some();
        let work = news::work(&pack.work, self.details, cx);
        let added = pack.added.as_ref();
        let added = added.map(|added| news::added(added, can_translate, cx).into_any_element());
        let below = |above: f32, part: AnyElement| div().mt(px(above)).child(part);
        let nothing_yet = pack.content(self.kind).is_empty();
        let is_read = !nothing_yet || pack.state(self.kind) != State::Looking;
        let list = match (self.found.is_empty(), pack.state(self.kind)) {
            (false, _) => self.list(pack.clone(), is_wide, cx).into_any_element(),
            _ if !is_read => looking(cx).into_any_element(),
            (true, State::Failed) if nothing_yet => {
                unread(crate::words::UNREAD.say(cx), cx).into_any_element()
            }
            (true, _) if is_empty => {
                let place = match is_bare {
                    true => alone(window),
                    false => in_the_middle(sizes.pick(12., 24.)),
                };
                place.child(self.nothing(&pack, cx)).into_any_element()
            }
            (true, _) => {
                let room = div().py(px(sizes.pick(14., 28.)));
                room.child(self.nothing(&pack, cx)).into_any_element()
            }
        };
        div()
            .group(GROUP)
            .on_key_down(cx.listener(|mods, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && mods.asked.is_some() {
                    mods.answer(None, cx);
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .min_w_0()
            .when(!is_bare, |body| body.child(self.kinds(&pack, window, cx)))
            .children(
                [work, added]
                    .into_iter()
                    .flatten()
                    .map(|news| below(12., news)),
            )
            .when(!is_empty, |body| {
                let above = if is_wide { 12. } else { 14. };
                body.child(self.tools(&pack, is_wide, window, cx).mt(px(above)))
            })
            .child(below(if is_bare { 0. } else { 12. }, list))
            // Nobody knows where the list ends before it is there.
            .when(!is_empty && is_read, |body| {
                body.child(self.by_files(window, cx).mt(px(12.)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{CRAFT, Sample};

    #[test]
    fn a_number_is_said_once_somebody_knows_it() {
        let mut packs = Sample::default();
        let pack = packs.pack_mut(CRAFT);
        let known = |pack: &Pack| {
            let all = [
                Filter::All,
                Filter::Off,
                Filter::Newer,
                Filter::Untranslated,
            ];
            all.map(|filter| filter.count(pack).is_some())
        };
        assert_eq!(known(pack), [true; 4]);
        // They are listed before anybody has looked them up or read them.
        pack.reading.newer = State::Looking;
        for content in pack.content_mut(Kind::Mods) {
            (content.speech, content.update) = (None, None);
        }
        assert_eq!(known(pack), [true, true, false, false]);
        pack.content_mut(Kind::Mods).clear();
        assert_eq!(pack.count(Kind::Mods), Some(0));
        pack.reading.contents[Kind::Mods as usize] = State::Looking;
        assert_eq!(known(pack), [false; 4]);
    }
}
