//! A pack or a map being translated: before it begins, at work, looked over, done.

mod bar;
mod before_after;
mod check;
pub mod data;
mod done;
mod export;
pub mod figures;
mod inspect;
mod jobs;
mod lists;
mod names;
mod parts;
mod reading;
mod review;
mod reviews;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
mod scope;
#[cfg(test)]
mod seat;
#[cfg(feature = "shots")]
pub mod shots;
mod start;
pub mod terms;
pub mod words;
mod work;

pub use jobs::Jobs;
pub use reading::Reading;
pub use review::text::reason;
pub use reviews::Reviews;
pub use words::kept_files;
pub use work::before_closing;

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, ScrollHandle, SharedString, Styled,
    Subscription, WeakEntity, Window, actions, div, prelude::FluentBuilder, px,
};
use moru_accounts::{
    Ais, Chosen, Within,
    data::{AiKind, Source as Accounts},
};
use moru_frame::{Desk, Place, Section, Shell, Tab, say, words as common};
use moru_ui::{Colors, Field, FieldEvent, Icon, Turn, asking, button, dialog, icon, text};

use crate::{
    data::{Act, Job, Looked, MapDone, Source, Stage},
    export::Extras,
    parts::Folds,
    review::Reviewing,
    start::{Asks, details, what::What},
    work::{Standing, Stream},
};

actions!(workbench, [Close, Up, Down]);

/// The keys are bound once, however many translations are looked at.
struct Bound;

impl Global for Bound {}

fn bind_keys(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    review::bind_keys(cx);
    let menu = Some("WorkbenchMenu");
    cx.bind_keys([
        KeyBinding::new("escape", Close, menu),
        KeyBinding::new("escape", Close, Some("Workbench")),
        KeyBinding::new("escape", Close, Some("Review")),
        KeyBinding::new("escape", Close, Some("TermEdit")),
        // It would only take away the words of the field.
        KeyBinding::new("escape", Close, Some("TermEdit > Field")),
        KeyBinding::new("up", Up, menu),
        KeyBinding::new("down", Down, menu),
    ]);
}

/// The two ways a map's resource pack is given, while they can be chosen.
pub(crate) struct PackMenu {
    pub(crate) options: [FocusHandle; 2],
    /// What had the focus before.
    from: Option<FocusHandle>,
}

pub struct Workbench {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    pack: SharedString,
    scroll: ScrollHandle,
    files_scroll: ScrollHandle,
    unfolded: HashSet<&'static str>,
    pack_menu: Option<PackMenu>,
    /// The pages on which something is chosen before it begins, the last one in sight.
    asks: Vec<Asks>,
    /// From which side that page came.
    asks_turn: Option<Turn>,
    what: Option<Entity<What>>,
    /// Connects what translates, for whom nothing does yet.
    ais: Entity<Ais>,
    /// What is set for this one translation stands beside the page.
    shows_details: bool,
    /// Somebody has asked for the mods of a pack's file, and none of them is on its way yet.
    installs: bool,
    /// The lines, while somebody goes over them.
    review: Option<Entity<Reviewing>>,
    /// What stands open beside the page.
    beside: Option<Beside>,
    focus: FocusHandle,
    /// What a translation without a name is shared as.
    pub(crate) shared_name: Entity<Field>,
    /// What the page of one says that is shared, and what was put there first.
    pub(crate) note: Entity<Field>,
    noted: Option<SharedString>,
    /// The place in the bar it has said it belongs to.
    area: Option<Place>,

    /// How the work stood when somebody came to it, or did something about it last.
    came: Option<Standing>,
    was_at_work: bool,
    stream: Option<Entity<Stream>>,

    /// How one page of a finished translation came after another.
    turn: Option<Turn>,
    /// Somebody looks at what moru.gg has of it, or is asked whether it shall have it.
    is_sharing: bool,
    /// Whether to ask the next time, as long as that is only ticked.
    always_shares: Option<bool>,
    extras: Extras,
    /// How that stood when it was looked at last.
    saves: usize,
    is_retrying: bool,
    is_shared: Option<bool>,
    _watch: [Subscription; 5],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Beside {
    Export,
    Inspect,
    /// The AIs that can go on.
    Ais,
}

impl Workbench {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        accounts: Entity<Desk<dyn Accounts>>,
        shell: WeakEntity<Shell>,
        pack: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let hint = words::NAME_HINT.say(cx);
        let shared_name = cx.new(|cx| Field::new("shared-name", hint, window, cx).high(44.));
        let no_note = words::NO_NOTE.say(cx);
        let note = cx.new(|cx| Field::new("page-note", no_note, window, cx));
        let ais = cx.new(|cx| Ais::new(accounts, shell.clone(), Within::Start, window, cx));
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.notice(cx);
                screen.follow(window, cx)
            }),
            say(&desk, &shell, cx),
            cx.observe_in(&ais, window, |screen, ais, window, cx| {
                // Somebody has thought better of it there.
                if screen.asks() == Some(Asks::Connect) && ais.read(cx).is_idle(cx) {
                    screen.step_back_from_page(window, cx);
                }
            }),
            cx.subscribe_in(&ais, window, |screen, _, _: &Chosen, window, cx| {
                screen.asks.clear();
                screen.what = None;
                screen.turn_page(Turn::On, window, cx)
            }),
            cx.subscribe(
                &shared_name,
                |screen, _, event: &FieldEvent, cx| match event {
                    FieldEvent::Submitted => screen.name_it(cx),
                    _ => cx.notify(),
                },
            ),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&pack, Act::Come))
        });
        cx.on_release(|screen, cx| {
            screen.desk.update(cx, |desk, cx| {
                desk.act(cx, |source| source.act(&screen.pack, Act::Leave))
            })
        })
        .detach();
        Self {
            desk,
            shell,
            pack,
            scroll: ScrollHandle::new(),
            files_scroll: ScrollHandle::new(),
            unfolded: HashSet::new(),
            pack_menu: None,
            asks: Vec::new(),
            asks_turn: None,
            what: None,
            ais,
            shows_details: false,
            installs: false,
            review: None,
            beside: None,
            focus,
            shared_name,
            note,
            noted: None,
            area: None,
            came: None,
            was_at_work: false,
            stream: None,
            turn: None,
            is_sharing: false,
            always_shares: None,
            extras: Extras::default(),
            saves: 0,
            is_retrying: false,
            is_shared: None,
            _watch: watch,
        }
    }

    pub(crate) fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        let pack = self.pack.clone();
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(&pack, act)));
    }

    pub(crate) fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// To where one came from: another page of this, or another place.
    pub(crate) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.step_back_from_page(window, cx) {
            self.shell
                .update(cx, |shell, cx| shell.back(window, cx))
                .ok();
        }
    }

    /// Goes along with what has become of the pack meanwhile.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let stage = self.desk.read(cx).stage(&self.pack);
        if let Stage::Work(_) | Stage::Done(_) = &stage {
            self.asks.clear();
            (self.what, self.shows_details) = (None, false);
        }
        let installed = match &stage {
            Stage::Check(check) => match &check.looked {
                Looked::File {
                    installed,
                    comes,
                    problem,
                    ..
                } => {
                    if comes.is_some() && self.installs {
                        self.show_downloads(window, cx);
                    }
                    self.installs &= comes.is_none() && problem.is_none();
                    installed.clone()
                }
                _ => None,
            },
            _ => None,
        };
        // Its file has become a pack, and that is what is translated from here on.
        let Some(pack) = installed.filter(|pack| *pack != self.pack) else {
            return;
        };
        self.pack = pack.clone();
        let shell = self.shell.clone();
        // The desk is still in the middle of telling everybody.
        window.defer(cx, move |window, cx| {
            let place = Place::Translate(pack);
            shell
                .update(cx, |shell, cx| shell.go_on(place, window, cx))
                .ok();
        });
    }

    /// The page on which something is chosen now. None on the question itself.
    pub(crate) fn asks(&self) -> Option<Asks> {
        self.asks.last().copied()
    }

    /// Opens a page on which something is chosen before it begins.
    pub(crate) fn ask(&mut self, asks: Asks, window: &mut Window, cx: &mut Context<Self>) {
        match asks {
            Asks::What => {
                let (desk, screen, pack) = (self.desk.clone(), cx.weak_entity(), self.pack.clone());
                self.what = Some(cx.new(|cx| What::new(desk, screen, pack, window, cx)));
            }
            Asks::Who => self.act(Act::PriceAis, cx),
            Asks::Way | Asks::Care | Asks::Connect => {}
        }
        self.asks.push(asks);
        self.turn_page(Turn::On, window, cx)
    }

    /// Asks for what it takes to have one more AI, or has somebody sign in to it.
    pub(crate) fn connect(
        &mut self,
        id: SharedString,
        kind: AiKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask(Asks::Connect, window, cx);
        self.ais.update(cx, |ais, cx| match kind {
            AiKind::Plan => ais.sign_in(id, cx),
            _ => ais.ask_for(id, window, cx),
        })
    }

    /// Back to the page before this one. False on the question itself, from which one goes elsewhere.
    pub(crate) fn step_back_from_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(asks) = self.asks.pop() else {
            let stage = self.desk.read(cx).stage(&self.pack);
            if let Stage::Done(done) = &stage
                && done.map.as_ref().is_some_and(MapDone::asks_how_much)
            {
                // Nothing is taken out after all.
                self.act(Act::KeepIn, cx);
                self.turn = Some(Turn::Back);
                return true;
            }
            let needs_ai = matches!(&stage, Stage::Start(start) if start::needs_ai(start));
            return needs_ai && self.ais.update(cx, |ais, cx| ais.go_back(cx));
        };
        match asks {
            Asks::What => self.what = None,
            Asks::Connect => drop(self.ais.update(cx, |ais, cx| ais.go_back(cx))),
            Asks::Way | Asks::Care | Asks::Who => {}
        }
        self.turn_page(Turn::Back, window, cx);
        true
    }

    fn turn_page(&mut self, turn: Turn, window: &mut Window, cx: &mut Context<Self>) {
        self.asks_turn = Some(turn);
        self.scroll.set_offset(Default::default());
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Has the mods of a pack's file come.
    pub(crate) fn install(&mut self, cx: &mut Context<Self>) {
        self.installs = true;
        self.act(Act::Install, cx);
        cx.notify();
    }

    pub(crate) fn installs(&self) -> bool {
        self.installs
    }

    /// They are to be seen where everything else comes.
    fn show_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.shell.clone();
        // The desk is still in the middle of telling everybody.
        window.defer(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.show_downloads(true, window, cx))
                .ok();
        });
    }

    /// What it means that a translation stops before it has cost so much. `pays`: who is paid for it.
    pub(crate) fn explain_limit(
        &mut self,
        most: SharedString,
        pays: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = self.shell.clone();
        let explains = asking(cx, move |_, cx| {
            let close = {
                let shell = shell.clone();
                move |window: &mut Window, cx: &mut App| {
                    shell
                        .update(cx, |shell, cx| shell.ask(None, window, cx))
                        .ok();
                }
            };
            let done = close.clone();
            let name = common::CLOSE.say(cx);
            dialog("limit", words::fill(words::CAP_IS, &[("cap", &most)], cx))
                .says(words::CAP_DOES.say(cx))
                .says(words::fill(words::CAP_PAYS, &[("name", &pays)], cx))
                .answer(
                    button("close-limit", name.clone())
                        .first()
                        .on_click(move |_, window, cx| done(window, cx)),
                )
                .on_close(name, move |_, window, cx| close(window, cx))
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(explains.into()), window, cx))
            .ok();
    }

    /// Out of the translation: to its pack, or to all of them from a map, which is no pack.
    pub(crate) fn go_back(&mut self, map: bool, window: &mut Window, cx: &mut Context<Self>) {
        let place = match map {
            true => Place::Home,
            false => Place::Pack(self.pack.clone(), Tab::Translation),
        };
        self.shell
            .update(cx, |shell, cx| shell.back_to(place, window, cx))
            .ok();
    }

    /// A map takes its resource pack here; another pack has to be brought in first.
    fn take(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.read(cx).stage(&self.pack).pack().map {
            return self.act(Act::Give(files), cx);
        }
        self.shell
            .update(cx, |shell, cx| shell.import(files, window, cx))
            .ok();
    }

    pub(crate) fn connect_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| {
                shell.go_for(Place::Settings(Section::Ais), window, cx)
            })
            .ok();
    }

    /// Shows another translation: a past one, or the one this pack already has.
    pub(crate) fn open_job(
        &mut self,
        id: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = self
            .past_jobs(cx)
            .iter()
            .find(|job| job.id == *id)
            .map_or(self.pack.clone(), |job| job.place.clone());
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&place, Act::Open(id.clone())))
        });
        self.look_beside(None, cx);
        if place != self.pack {
            self.go(Place::Translate(place), window, cx)
        }
    }

    pub(crate) fn past_jobs(&self, cx: &App) -> Arc<[Job]> {
        self.desk.read(cx).past()
    }

    pub(crate) fn open_details(&mut self, open: bool, cx: &mut Context<Self>) {
        self.shows_details = open;
        cx.notify();
    }

    /// Opens a drawer that takes the keyboard by itself, or closes it.
    fn look_beside(&mut self, what: Option<Beside>, cx: &mut Context<Self>) {
        self.beside = what;
        cx.notify();
    }

    /// Closes what lies over the page, one thing at a time. Where nothing does, the way back leads out of it.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.beside {
            Some(_) => self.look_beside(None, cx),
            None if self.review.is_some() => self.step_out(window, cx),
            None if self.is_sharing => self.close_sharing(window, cx),
            None => {
                if !self.step_back_from_page(window, cx) {
                    cx.propagate()
                }
            }
        }
    }

    pub(crate) fn say(&mut self, words: SharedString, cx: &mut Context<Self>) {
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    /// Goes over the lines of what is done.
    pub(crate) fn open_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (desk, pack) = (self.desk.clone(), self.pack.clone());
        if desk.read(cx).review(&pack).is_none() {
            self.act(Act::ReadAgain, cx)
        }
        let screen = cx.weak_entity();
        let leave = move |window: &mut Window, cx: &mut App| {
            screen
                .update(cx, |screen, cx| screen.step_out(window, cx))
                .ok();
        };
        self.review = Some(cx.new(|cx| Reviewing::new(desk, pack, leave, window, cx)));
        cx.notify();
    }

    #[cfg(feature = "shots")]
    pub(crate) fn reviewing(&self) -> Entity<Reviewing> {
        self.review.clone().expect("the lines are gone over")
    }

    /// Back from the lines to what came of them.
    pub(crate) fn step_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.take().is_some() {
            self.act(Act::EndReview, cx)
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Somebody is back here. He sees how it stands now, and hasn't watched how it came to that.
    pub fn come_again(&mut self, cx: &mut Context<Self>) {
        (self.came, self.was_at_work) = (None, false);
        (self.turn, self.asks_turn) = (None, None);
        // The bar leads away while a drawer is open, too.
        (self.shows_details, self.beside) = (false, None);
        self.act(Act::Come, cx);
        cx.notify();
    }

    /// What is at work belongs to the jobs in the bar, and everything else to the pack it is about.
    fn belong(&mut self, stage: &Stage, cx: &mut Context<Self>) {
        let area = matches!(stage, Stage::Work(_)).then_some(Place::Jobs);
        if self.area != area {
            self.area.clone_from(&area);
            let shell = self.shell.clone();
            // The bar is being drawn, too.
            cx.defer(move |cx| {
                shell.update(cx, |shell, cx| shell.belong_to(area, cx)).ok();
            });
        }
    }

    pub(crate) fn pack_menu(&self) -> Option<&PackMenu> {
        self.pack_menu.as_ref()
    }

    pub(crate) fn turn_pack_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pack_menu.is_some() {
            return self.close_pack_menu(window, cx);
        }
        let menu = PackMenu {
            options: [cx.focus_handle(), cx.focus_handle()],
            from: window.focused(cx),
        };
        window.focus(&menu.options[0], cx);
        self.pack_menu = Some(menu);
        cx.notify();
    }

    /// Closes it and goes back to what opened it.
    pub(crate) fn close_pack_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(from) = self.pack_menu.take().and_then(|menu| menu.from) {
            window.focus(&from, cx);
        }
        cx.notify();
    }

    /// Closes it because something else was pressed.
    pub(crate) fn drop_pack_menu(&mut self, cx: &mut Context<Self>) {
        self.pack_menu = None;
        cx.notify();
    }
}

impl Folds for Workbench {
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

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stage = self.desk.read(cx).stage(&self.pack);
        self.belong(&stage, cx);
        // Only a finished translation is gone over.
        let reviewed = self.review.clone();
        let reviewed = reviewed.filter(|_| matches!(stage, Stage::Done(_)));
        let is_reviewed = reviewed.is_some();
        let page = match (&stage, reviewed) {
            (_, Some(review)) => review.into_any_element(),
            (Stage::Check(check), _) => check::view(self, check, window, cx),
            (Stage::Start(start), _) => start::view(self, start, window, cx),
            (Stage::Work(work), _) => work::view(self, work, window, cx),
            (Stage::Done(done), _) => done::view(self, done, window, cx),
        };
        let beside = match &stage {
            Stage::Work(work) => vec![
                inspect::beside(self, work, window, cx),
                work::others(work, self.beside == Some(Beside::Ais), window, cx),
            ],
            Stage::Done(done) if !is_reviewed => vec![export::beside(self, done, window, cx)],
            _ => Vec::new(),
        };
        // A file held over the window is another pack to translate, or a map's resource pack.
        let takes_files = matches!(stage, Stage::Check(_) | Stage::Start(_));
        div()
            .track_focus(&self.focus)
            .key_context("Workbench")
            .on_action(cx.listener(|screen, _: &Close, window, cx| screen.step_back(window, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex().flex_col().flex_1().min_h_0().child(page))
            .child(details::beside(self, &stage, window, cx))
            .children(beside)
            .when(takes_files, |screen| {
                screen.child(drop_area(stage.pack().map, cx))
            })
    }
}

/// What the window says while a file is held over it.
fn drop_area(on_map: bool, cx: &mut Context<Workbench>) -> impl IntoElement + use<> {
    let kinds = match on_map {
        true => words::DROP_ON_MAP,
        false => words::DROP_ON_PACK,
    };
    let p = cx.colors();
    div()
        .id("drop")
        .absolute()
        .inset_0()
        .invisible()
        .drag_over::<ExternalPaths>(|area, _, _, _| area.visible())
        .on_drop(cx.listener(|screen, files: &ExternalPaths, window, cx| {
            screen.take(files.paths().to_vec(), window, cx)
        }))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .bg(p.bg)
        .child(icon(Icon::Download, 26., p.sage))
        .child(text(words::DROP.say(cx)).size(22.).bold())
        .child(text(kinds.say(cx)).color(p.fg_muted))
}
