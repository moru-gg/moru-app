//! 「설정」: how games start, how translations are made, where everything is, and moru itself. What one pack has of its own
//! is on that pack's page.

mod advanced;
pub mod data;
mod files;
mod game;
mod java;
mod moving;
mod parts;
mod program;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod translating;
mod words;

use std::sync::Arc;

use gpui::{
    AnyView, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollHandle,
    SharedString, Styled as _, Subscription, WeakEntity, Window, div,
};
use moru_frame::{
    AmongSettings, Desk, MemoryPanel, Place, Section, Shell, among_settings, say, say_it_is_kept,
    starting::Starting,
};

use crate::{
    data::{Act, Settings as Known, Source},
    moving::Moves,
    translating::Typed,
};
pub use advanced::{effort_name, role_name};
pub use words::{PACK_FIRST, size};

/// One part of them, beside the list of all.
pub struct Settings {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    section: Section,
    scroll: ScrollHandle,
    starting: Entity<Starting>,
    typed: Typed,
    /// None until it is known what the computer has.
    memory: Option<Entity<MemoryPanel>>,
    /// It is said over everything that the folder is on its way.
    says_it_moves: bool,
    /// Somebody was led to a line that only experts change: it is there to be seen, folded away or not.
    leads_there: bool,
    /// Whether everything that was thrown away is in the list, and not only what went last.
    shows_all_thrown: bool,
    focus: FocusHandle,
    shows_advanced: bool,
    fallbacks_open: Vec<data::Role>,
    _watch: Vec<Subscription>,
}

type Cx<'a> = Context<'a, Settings>;

impl Settings {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        section: Section,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let known = desk.read(cx).settings();
        let (section, line) = match section {
            Section::Mend(line) => (Section::Game, Some(line)),
            section => (section, None),
        };
        let mut watch = vec![
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.says_whether_it_moves(window, cx);
                screen.tell_game(window, cx);
                screen.show_budget(window, cx);
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        let starting = game::starting(known.game.ways.clone(), shell.clone(), window, cx);
        // Its rows are drawn by this screen.
        watch.push(cx.observe(&starting, |_, _, cx| cx.notify()));
        let typed = Typed::new(known.translating.as_ref(), &mut watch, window, cx);
        let mut screen = Self {
            desk,
            shell,
            section,
            scroll: ScrollHandle::new(),
            starting,
            typed,
            memory: None,
            says_it_moves: false,
            leads_there: line.is_some(),
            shows_all_thrown: false,
            focus: cx.focus_handle(),
            shows_advanced: false,
            fallbacks_open: Vec::new(),
            _watch: watch,
        };
        if let Some(line) = line {
            screen
                .starting
                .update(cx, |starting, cx| starting.go_to(line, window, cx));
        }
        screen.tell_game(window, cx);
        screen.act(Act::Look(section), cx);
        screen
    }

    fn known(&self, cx: &App) -> Arc<Known> {
        self.desk.read(cx).settings()
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        let is_kept = act.is_kept();
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
        if is_kept {
            say_it_is_kept(&self.shell, cx);
        }
    }

    fn go(&self, place: Place, window: &mut Window, cx: &mut App) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// The part that is open, under its name and what all of it goes for.
    fn part(&self, title: SharedString, note: SharedString) -> AmongSettings {
        among_settings(
            Place::Settings(self.section),
            &self.shell,
            &self.scroll,
            title,
        )
        .note(note)
    }

    /// Nothing else can be done until it has moved.
    fn says_whether_it_moves(&mut self, window: &mut Window, cx: &mut Cx) {
        let moves = self.known(cx).files.moving.is_some();
        if moves == self.says_it_moves {
            return;
        }
        self.says_it_moves = moves;
        let says = moves.then(|| {
            let says = cx.new(|cx| Moves::new(self.desk.clone(), cx));
            window.focus(&says.focus_handle(cx), cx);
            AnyView::from(says)
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(says, window, cx))
            .ok();
    }
}

/// For a button.
fn ask(act: Act, cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

/// For what gives a value.
fn with<Value: 'static>(
    act: impl Fn(Value) -> Act + 'static,
    cx: &Cx,
) -> impl Fn(Value, &mut Window, &mut App) + 'static {
    let screen = cx.weak_entity();
    move |value, _, cx| {
        let act = act(value);
        screen.update(cx, |screen, cx| screen.act(act, cx)).ok();
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let known = self.known(cx);
        let part = match self.section {
            Section::Game | Section::Mend(_) => self.game(&known, window, cx),
            Section::Java => self.java(&known.java, window, cx),
            Section::Files => self.files(&known.files, window, cx),
            Section::Translating if self.shows_advanced => self.advanced(&known, window, cx),
            Section::Translating => self.translating(&known, window, cx),
            Section::Program => self.program(&known, cx),
            // A screen of its own, which is asked for elsewhere too.
            Section::Ais => unreachable!("the AIs aren't among these"),
        };
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|screen, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && (screen.shows_advanced || event.is_held) {
                    cx.stop_propagation();
                    if !event.is_held {
                        screen.open_advanced(false, window, cx);
                    }
                }
            }))
            .child(part.for_experts(known.shows_all || self.leads_there))
    }
}
