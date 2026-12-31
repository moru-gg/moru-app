//! A pack's versions: going up or down to one, with the person's own mods, worlds and settings left as they are.

mod back;
mod change;
mod choose;
pub mod data;
mod down;
mod other;
mod parts;
mod review;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
mod words;

use std::{cell::Cell, collections::HashSet, rc::Rc};

use gpui::{
    AnyElement, App, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window,
    div, point, px,
};
use moru_frame::{Desk, Pick, Place, Shell, Tab, say};
use moru_ui::{Breadth, Room, page};

use self::data::{Back, Change, Channel, Down, Dropped, Plan, Planned, Version, Versions};
use crate::{
    backups,
    data::{Act, Pack, Source},
};

/// Files dragged over any part of the page light its strip up.
const GROUP: &str = "versions";

pub struct VersionsScreen {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    id: SharedString,
    scroll: ScrollHandle,
    notes: ScrollHandle,
    list: FocusHandle,
    was_ringed: bool,
    /// Whether the version that was gone to by keyboard should come into sight.
    reveal: Rc<Cell<bool>>,
    betas: bool,
    /// The version whose changes are read; the newest until one is picked.
    picked: Option<SharedString>,
    /// The one it was asked for what its maker writes.
    looked_into: Option<SharedString>,
    /// Going there is looked at, not only what its maker writes.
    reviewed: bool,
    down: Down,
    /// Translates what is new in it as well.
    by_ai: bool,
    /// Which lists are unfolded.
    unfolded: HashSet<&'static str>,
    /// Which of their groups show all there is.
    whole: HashSet<&'static str>,
    /// Whether what is being done to the pack's worlds is said over the page.
    shows_work: bool,
    _watch: [Subscription; 2],
}

impl VersionsScreen {
    /// With a version, what going to it would change is there at once.
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        id: SharedString,
        to: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.follow(window, cx);
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        let mut screen = Self {
            desk,
            shell,
            id,
            scroll: ScrollHandle::new(),
            notes: ScrollHandle::new(),
            list: cx.focus_handle(),
            was_ringed: false,
            reveal: Rc::default(),
            betas: false,
            picked: None,
            looked_into: None,
            reviewed: false,
            down: Down::default(),
            by_ai: false,
            unfolded: HashSet::new(),
            whole: HashSet::new(),
            shows_work: false,
            _watch: watch,
        };
        screen.act(Act::FindVersions, cx);
        if let Some(to) = to {
            screen.review(to, cx);
        }
        screen
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.act(cx, |source| source.act(&self.id, act))
        });
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.read(cx).pack(&self.id).is_gone {
            let lose =
                |shell: &mut Shell, cx: &mut Context<Shell>| shell.lose(&self.id, window, cx);
            self.shell.update(cx, lose).ok();
            return;
        }
        let (desk, shell) = (&self.desk, &self.shell);
        backups::show_work(&mut self.shows_work, desk, shell, &self.id, window, cx);
        let versions = self.desk.read(cx).versions(&self.id);
        // To the pack that was made beside this one as soon as there is one.
        if let Some(beside) = versions.beside.clone() {
            self.act(Act::EndChange, cx);
            self.go(Place::Pack(beside, Tab::default()), window, cx);
        }
    }

    /// Back to where somebody has come from.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.back(window, cx))
            .ok();
    }

    fn open_pack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place::Pack(self.id.clone(), Tab::default());
        self.shell
            .update(cx, |shell, cx| shell.back_to(place, window, cx))
            .ok();
    }

    /// Whether the keyboard is on the list. The version it has gone to comes into sight then.
    fn rings(&mut self, window: &Window) -> bool {
        let rings = self.list.is_focused(window) && window.last_input_was_keyboard();
        if rings && !self.was_ringed {
            self.reveal.set(true);
        }
        self.was_ringed = rings;
        rings
    }

    pub fn show_betas(&mut self, betas: bool, cx: &mut Context<Self>) {
        self.betas = betas;
        cx.notify();
    }

    pub fn pick(&mut self, version: SharedString, cx: &mut Context<Self>) {
        self.picked = Some(version);
        self.notes.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// Asks for what there is to read about the version that is picked, whoever picked it.
    fn look_into(&mut self, version: &SharedString, cx: &mut Context<Self>) {
        if self.looked_into.as_ref() != Some(version) {
            self.looked_into = Some(version.clone());
            let (screen, act) = (cx.entity(), Act::LookIntoVersion(version.clone()));
            cx.defer(move |cx| screen.update(cx, |screen, cx| screen.act(act, cx)));
        }
    }

    /// Finds out what going to this version would change, and shows it.
    pub fn review(&mut self, version: SharedString, cx: &mut Context<Self>) {
        self.act(Act::PlanVersion(version.clone()), cx);
        self.picked = Some(version);
        self.reviewed = true;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// Back to the version before the last change. Worlds that were opened since might break in it: then it is asked how.
    pub fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let (pack, versions) = (desk.pack(&self.id), desk.versions(&self.id));
        let Some(way_back) = versions.way_back.clone() else {
            return;
        };
        let Some(since) = way_back.since else {
            return self.go_back(Back::Pack, window, cx);
        };
        let view = cx.weak_entity();
        let go = move |way: Back, window: &mut Window, cx: &mut App| {
            view.update(cx, |screen, cx| screen.go_back(way, window, cx))
                .ok();
        };
        back::ask(&self.shell, &pack, way_back.to, since, go, window, cx);
    }

    fn go_back(&mut self, way: Back, window: &mut Window, cx: &mut Context<Self>) {
        self.act(Act::TakeBackChange(way), cx);
        if way == Back::Beside {
            self.show_downloads(window, cx);
        }
        // Otherwise it would ask at once whether to go where one has just come back from.
        self.choose_again(cx);
    }

    /// Goes to the plan's version, in the way that was chosen. Another pack is among the downloads until it can be gone to.
    fn change(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let is_beside = matches!(
            act,
            Act::ChangeVersion {
                down: Some(Down::Copy),
                ..
            }
        );
        self.act(act, cx);
        if is_beside {
            self.show_downloads(window, cx);
        }
    }

    fn show_downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.show_downloads(true, window, cx))
            .ok();
    }

    fn choose_again(&mut self, cx: &mut Context<Self>) {
        self.reviewed = false;
        self.act(Act::StopPlanning, cx);
        self.act(Act::ForgetFile, cx);
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub fn choose_way(&mut self, down: Down, cx: &mut Context<Self>) {
        self.down = down;
        cx.notify();
    }

    pub fn translate_new(&mut self, by_ai: bool, cx: &mut Context<Self>) {
        self.by_ai = by_ai;
        cx.notify();
    }

    pub fn turn_fold(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id);
        }
        cx.notify();
    }

    fn show_whole(&mut self, group: &'static str, cx: &mut Context<Self>) {
        self.whole.insert(group);
        cx.notify();
    }

    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let shell = self.shell.clone();
        Pick::File.then(&shell, cx, |screen: &mut Self, file, cx| {
            screen.act(Act::LookAtFile(file), cx)
        });
    }

    /// Scrolls so that what is `down` from the top of the page is at the top of the window.
    pub fn scroll_to(&mut self, down: f32, cx: &mut Context<Self>) {
        let down = px(down).min(self.scroll.max_offset().y);
        self.scroll.set_offset(point(px(0.), -down));
        cx.notify();
    }

    /// The versions to choose from, and the place of the one that is picked among them.
    fn offered<'a>(&self, versions: &'a Versions, pack: &Pack) -> (Vec<&'a Version>, usize) {
        let list: Vec<_> = versions
            .list
            .iter()
            .filter(|version| {
                self.betas || version.channel == Channel::Release || version.name == pack.version
            })
            .collect();
        let picked = self.picked.as_ref();
        let at = list
            .iter()
            .position(|version| Some(&version.name) == picked)
            .unwrap_or(0);
        (list, at)
    }

    fn body(
        &mut self,
        pack: &Pack,
        versions: &Versions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        match &versions.change {
            Change::Running(plan, running) => {
                return change::running(pack, plan, running, window, cx);
            }
            Change::Done {
                plan,
                backup,
                restored,
            } => {
                let way_back = versions.way_back.is_some();
                let backup = backup.as_ref();
                return change::done(self, pack, plan, backup, *restored, way_back, window, cx);
            }
            Change::Failed {
                plan,
                why,
                kept,
                details,
            } => return change::failed(self, plan, why, *kept, details, cx),
            Change::None => {}
        }
        let (to, file) = match &versions.file {
            Some(Dropped::Other(other)) => return other::other(pack, other, window, cx),
            Some(Dropped::Version { file, version }) => (Some(version.clone()), Some(file)),
            _ if self.reviewed => (self.picked.clone(), None),
            _ => (None, None),
        };
        let Some(to) = to else {
            return choose::choose(self, pack, versions, window, cx);
        };
        let plan = self.desk.read(cx).plan(&self.id, &to);
        let version = versions.version(&to);
        match plan {
            Planned::Looking(far) => review::not_yet(pack, &to, version, &far, window, cx),
            Planned::Failed(why) => review::unknown(&to, why, cx),
            Planned::Here(plan) if plan.down && plan.played.is_some() => {
                down::down(self, pack, &plan, window, cx)
            }
            Planned::Here(plan) => review::review(self, pack, version, &plan, file, window, cx),
        }
    }
}

impl Render for VersionsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pack = self.desk.read(cx).pack(&self.id);
        let versions = self.desk.read(cx).versions(&self.id);
        let body = self.body(&pack, &versions, window, cx);
        let busy = matches!(versions.change, Change::Running(..));
        div()
            .size_full()
            .group(GROUP)
            .on_drop(cx.listener(move |screen, files: &ExternalPaths, _, cx| {
                let files = files.paths();
                let taken = screen.shell.update(cx, |shell, cx| shell.takes(files, cx));
                let is_free = !busy && !taken.unwrap_or(false);
                if let Some(file) = files.first().filter(|_| is_free) {
                    screen.act(Act::LookAtFile(file.clone()), cx)
                }
            }))
            .child(
                page("versions", &self.scroll)
                    .broad(Breadth::Table)
                    .children(body),
            )
    }
}

/// The rooms of a window, for what stands closer together in a small one.
fn is_compact(window: &Window) -> bool {
    Room::of(window).is_compact()
}

/// Going to the plan's version, in the way that was chosen.
fn change_to(plan: &Plan, down: Option<Down>, by_ai: bool) -> Act {
    Act::ChangeVersion {
        to: plan.to.clone(),
        down,
        translate: by_ai,
    }
}
