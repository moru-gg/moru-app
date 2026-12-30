//! 「화면 검수」: moru opens a game, looks at its screens and puts right what reads wrong.

mod before;
mod canvas;
pub mod data;
mod done;
mod running;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use std::{collections::HashSet, sync::Arc};

use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, ScrollHandle, SharedString, Styled,
    Subscription, WeakEntity, Window, div,
};
use moru_frame::{Desk, Place, Shell, Word, say};
use moru_ui::{Curve, Moving, Room, ZOOM};

use crate::data::{Act, Check, Line, Screen, Source, Stage};

/// The kinds of screens a check goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Tooltips,
    Quests,
    Guides,
    ModWindows,
    Menus,
}

impl Target {
    const ALL: [(Self, Word); 5] = [
        (Self::Tooltips, words::TOOLTIPS),
        (Self::Quests, words::QUESTS),
        (Self::Guides, words::GUIDES),
        (Self::ModWindows, words::MOD_WINDOWS),
        (Self::Menus, words::MENUS),
    ];
}

/// How large the picture is shown, and what stays in place while that changes.
#[derive(Clone)]
struct Zoom {
    scale: Moving,
    across: Moving,
    down: Moving,
}

impl Zoom {
    fn new() -> Self {
        let at = |value| Moving::at(value, ZOOM, Curve::Out);
        Self {
            scale: at(1.),
            across: at(50.),
            down: at(50.),
        }
    }

    fn goal(&self) -> f32 {
        self.scale.target()
    }

    fn now(&self, window: &Window, cx: &gpui::App) -> (f32, (f32, f32)) {
        (
            self.scale.frame(window, cx),
            (self.across.frame(window, cx), self.down.frame(window, cx)),
        )
    }
}

pub struct CheckScreen {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    targets: HashSet<Target>,
    /// The screen that is looked at; the first one until another is.
    shown: Option<SharedString>,
    selected: Option<SharedString>,
    after: bool,
    zoom: Zoom,
    page_scroll: ScrollHandle,
    rail_scroll: ScrollHandle,
    lines_scroll: ScrollHandle,
    _watch: [Subscription; 2],
}

impl CheckScreen {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        cx: &mut Context<Self>,
    ) -> Self {
        let watch = [
            cx.observe(&desk, |_, _, cx| cx.notify()),
            say(&desk, &shell, cx),
        ];
        Self {
            desk,
            shell,
            targets: Target::ALL.map(|(target, _)| target).into(),
            shown: None,
            selected: None,
            after: false,
            zoom: Zoom::new(),
            page_scroll: ScrollHandle::new(),
            rail_scroll: ScrollHandle::new(),
            lines_scroll: ScrollHandle::new(),
            _watch: watch,
        }
    }

    fn check(&self, cx: &gpui::App) -> Arc<Check> {
        self.desk.read(cx).check()
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn page_scroll(&self) -> &ScrollHandle {
        &self.page_scroll
    }

    fn rail_scroll(&self) -> &ScrollHandle {
        &self.rail_scroll
    }

    fn lines_scroll(&self) -> &ScrollHandle {
        &self.lines_scroll
    }

    fn looks_at(&self, target: Target) -> bool {
        self.targets.contains(&target)
    }

    fn turn_target(&mut self, target: Target, cx: &mut Context<Self>) {
        if !self.targets.remove(&target) {
            self.targets.insert(target);
        }
        cx.notify();
    }

    fn shown<'a>(&self, check: &'a Check) -> &'a Screen {
        check
            .screens
            .iter()
            .find(|screen| Some(&screen.id) == self.shown.as_ref())
            .unwrap_or(&check.screens[0])
    }

    fn selected<'a>(&self, shown: &'a Screen) -> &'a Line {
        shown
            .lines
            .iter()
            .find(|line| Some(&line.id) == self.selected.as_ref())
            .unwrap_or(&shown.lines[0])
    }

    fn shows_after(&self) -> bool {
        self.after
    }

    fn is_zoomed(&self) -> bool {
        self.zoom.goal() > 1.
    }

    fn zoom(&self) -> Zoom {
        self.zoom.clone()
    }

    pub fn show(&mut self, screen: SharedString, cx: &mut Context<Self>) {
        self.shown = Some(screen);
        self.selected = None;
        self.zoom = Zoom::new();
        cx.notify();
    }

    pub fn select(&mut self, line: SharedString, cx: &mut Context<Self>) {
        self.selected = Some(line);
        if self.is_zoomed() {
            self.look_closer(cx);
        }
        cx.notify();
    }

    pub fn show_after(&mut self, after: bool, cx: &mut Context<Self>) {
        self.after = after;
        cx.notify();
    }

    pub fn turn_zoom(&mut self, cx: &mut Context<Self>) {
        match self.is_zoomed() {
            true => self.zoom.scale.go(1., cx),
            false => {
                // It grows out of the line, wherever it was looking before.
                self.zoom = Zoom::new();
                let (across, down) = self.focus(cx);
                self.zoom.across = Moving::at(across, ZOOM, Curve::Out);
                self.zoom.down = Moving::at(down, ZOOM, Curve::Out);
                self.zoom.scale.go(2., cx);
            }
        }
        cx.notify();
    }

    fn look_closer(&mut self, cx: &mut Context<Self>) {
        let (across, down) = self.focus(cx);
        self.zoom.across.go(across, cx);
        self.zoom.down.go(down, cx);
    }

    fn focus(&self, cx: &gpui::App) -> (f32, f32) {
        let check = self.check(cx);
        canvas::origin(self.selected(self.shown(&check)))
    }
}

impl Render for CheckScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let check = self.check(cx);
        let room = Room::of(window);
        let screen = match check.stage {
            Stage::Before | Stage::Queued => {
                before::before(self, &check, room, cx).into_any_element()
            }
            Stage::Running => running::running(self, &check, room, window, cx).into_any_element(),
            Stage::Done => done::done(self, &check, room, window, cx).into_any_element(),
        };
        div().size_full().child(screen)
    }
}
