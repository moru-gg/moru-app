//! The window: the bar at the top, the screen below it, the downloads beside that, and what was just done in a line over all
//! of them. It knows where one has been, and leads back there.

mod bar;
mod place;
#[cfg(test)]
mod tests;

use std::{path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    AnyView, App, AppContext, Context, ElementId, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyBinding, KeyDownEvent, KeyUpEvent, MouseButton, NavigationDirection,
    ParentElement, Render, SharedString, Styled, Subscription, Task, WeakEntity, Window, actions,
    deferred, div, prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Turn, covers, focus_next, focus_previous, keep_keys_in_order, letting_pictures_go,
    moru_is_in_front, toast, turning,
};

pub use bar::{Account, Bar, Newest, OnItsWay, Renew};
pub use place::{Place, Side, Tab};

use crate::{
    desk::{Said, Undo},
    words,
};
use bar::HEIGHT;
use place::Trace;

actions!(shell, [Next, Previous]);

/// Tab goes from one thing that can be pressed to the next, on every screen.
pub(crate) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", Next, None),
        KeyBinding::new("shift-tab", Previous, None),
    ]);
}

/// Makes the screen for a place. The program knows them all; a screen's own pictures are taken with only itself.
pub trait Router: 'static {
    /// Whether there is anything at a place. No way leads to one where there isn't.
    fn has(&self, place: &Place) -> bool;

    /// Whether what the bar says is known. It isn't as long as the folder with the packs is being opened.
    fn knows(&self) -> bool {
        true
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView;

    /// A screen that was left is there once more. What it said to the engine when it was made has to be said again.
    fn again(
        &self,
        _place: &Place,
        _screen: &AnyView,
        _how: Again,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Somebody has gone over to the other side and is still at the same place.
    fn turn(
        &self,
        _place: &Place,
        _screen: &AnyView,
        _to: Side,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    /// Files were dropped on moru. Says whether something has waited for them, so that there is nothing to bring in.
    fn takes(&self, _files: &[PathBuf], _cx: &mut App) -> bool {
        false
    }

    /// The drawer with everything on its way. It is there from the first time it is opened, and asks the shell whether
    /// it is open ([`Shell::shows_downloads`]).
    fn downloads(&self, shell: WeakEntity<Shell>, window: &mut Window, cx: &mut App) -> AnyView;
}

/// How somebody comes to a screen that is there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again {
    /// Back, to what it was left at.
    Back,
    /// By its button in the bar, to all there is.
    Anew,
}

/// Over the bar, the pages and the drawers on them. A menu comes above this, at 2.
const ABOVE_DRAWERS: usize = 1;
/// As many places one can go back to.
const MOST: usize = 8;

/// A place one has gone on from.
struct Left {
    place: Place,
    area: Option<Place>,
    side: Side,
    /// None where a new one is as good.
    screen: Option<AnyView>,
    /// What had the keyboard.
    focus: Option<FocusHandle>,
}

/// How long the line about what was done stays, and how long where that can be undone.
const SAID: Duration = Duration::from_millis(3200);
const UNDOABLE: Duration = Duration::from_secs(6);

/// Between the packs and the edge of what they stand in, which is as wide as this.
pub fn margin_of_packs(room: f32) -> f32 {
    (room / 40.).round().clamp(16., 36.)
}

/// How wide the drawer with the downloads is. Where it stands beside the packs, there is room left for some of them.
pub fn downloads_width(window: &Window) -> f32 {
    match f32::from(window.viewport_size().width) {
        width @ ..=1000. => (width - 320.).min(455.),
        _ => 500.,
    }
}

struct Saying {
    said: Said,
    _until: Task<()>,
}

pub struct Shell {
    router: Rc<dyn Router>,
    bar: Bar,
    side: Side,
    place: Place,
    /// The one in the bar this belongs to, where the screen knows better than its place does.
    area: Option<Place>,
    screen: AnyView,
    /// Where one has come from, and before that.
    left: Vec<Left>,
    /// One is here only because something was needed there.
    is_on_errand: bool,
    /// How often one has gone anywhere, and which way the last time.
    turns: usize,
    turn: Option<Turn>,
    downloads: Option<AnyView>,
    shows_downloads: bool,
    /// Lies over everything until it is answered.
    question: Option<AnyView>,
    /// What had the keyboard before that.
    before: Option<FocusHandle>,
    said: Option<Saying>,
    /// Has the keyboard while nothing on the screen does: keys reach nobody otherwise.
    focus: FocusHandle,
    /// The escape key is down.
    escapes: bool,
    _watch: [Subscription; 3],
}

impl Shell {
    pub fn new(
        router: Rc<dyn Router>,
        bar: Bar,
        side: Side,
        place: Place,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        keep_keys_in_order(window);
        cx.new(|cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let screen = router.open(&place, cx.weak_entity(), window, cx);
            let watch = [
                cx.on_focus_lost(window, Self::find_focus),
                Self::hold_escape(window, cx),
                cx.observe_window_activation(window, |shell: &mut Self, window, cx| {
                    // It may be let go of in another program's window.
                    shell.escapes = false;
                    moru_is_in_front(window.is_window_active(), cx);
                }),
            ];
            Self {
                router,
                bar,
                side: place.side().unwrap_or(side),
                place,
                area: None,
                screen,
                left: Vec::new(),
                is_on_errand: false,
                turns: 0,
                turn: None,
                downloads: None,
                shows_downloads: false,
                question: None,
                before: None,
                said: None,
                focus,
                escapes: false,
                _watch: watch,
            }
        })
    }

    pub fn place(&self) -> &Place {
        &self.place
    }

    pub fn side(&self) -> Side {
        self.side
    }

    pub fn screen(&self) -> AnyView {
        self.screen.clone()
    }

    /// Whether this is the one that is shown. One that was left has nothing to lead anybody to any more.
    pub fn shows<Screen: 'static>(&self, screen: &Context<Screen>) -> bool {
        self.screen.entity_id() == screen.entity_id()
    }

    /// Goes on to a place, or back to it if one came through there. It is as it was left then.
    pub fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if !self.router.has(&place) {
            return log::error!("something leads to {place:?}, where there is nothing");
        }
        if self.place.is_with(&place) {
            return self.open(place, None, window, cx);
        }
        match self.find(&place) {
            Some(ix) if self.left[ix].place == place => self.return_to(ix, Again::Back, window, cx),
            Some(ix) => {
                self.left.truncate(ix);
                self.open(place, Some(Turn::Back), window, cx)
            }
            None => {
                self.leave(window, cx);
                self.open(place, Some(Turn::On), window, cx)
            }
        }
    }

    /// Goes on from a screen that has done what it was for: the way back doesn't lead through it.
    pub fn go_on(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        match self.find(&place) {
            Some(_) => self.go(place, window, cx),
            None => self.open(place, Some(Turn::On), window, cx),
        }
    }

    /// Back to where one came from, or to the packs if there is nothing before this.
    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.left.len().checked_sub(1) {
            Some(last) => self.return_to(last, Again::Back, window, cx),
            None if matches!(self.place, Place::First(_) | Place::Home) => {}
            None => self.open(Place::Home, Some(Turn::Back), window, cx),
        }
    }

    /// Back to a place that is called by its name, whether one came through there or not.
    pub fn back_to(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        match self.find(&place) {
            Some(ix) => self.return_to(ix, Again::Back, window, cx),
            None => self.open(place, Some(Turn::Back), window, cx),
        }
    }

    /// A pack isn't there any more, and neither is any page about it. Who gave it up among the downloads is still there.
    pub fn lose(&mut self, pack: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.left.retain(|left| !left.place.is_of(pack));
        if self.place.is_of(pack) {
            let shows_downloads = self.shows_downloads;
            self.back(window, cx);
            self.shows_downloads = shows_downloads;
        }
    }

    /// Goes where something can be done that is needed here. [`Self::is_done`] comes back.
    pub fn go_for(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let turns = self.turns;
        self.go(place, window, cx);
        self.is_on_errand = self.turns > turns;
    }

    /// Something was done here. Who came only for that is taken back; everybody else stays.
    pub fn is_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_on_errand {
            self.back(window, cx);
        }
    }

    /// The router knows more than it did: every screen is made anew, those one has left once somebody is back there.
    pub fn open_anew(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.left.iter_mut().for_each(|left| left.screen = None);
        self.downloads = None;
        self.open(self.place.clone(), None, window, cx);
    }

    /// Goes to one of the places in the bar, with nothing before it but the packs.
    fn visit(&mut self, area: Place, window: &mut Window, cx: &mut Context<Self>) {
        if area == Place::Home {
            let side = self.side;
            match self.find(&area) {
                _ if self.place == area => self.tell_again(Again::Anew, window, cx),
                Some(ix) => self.return_to(ix, Again::Anew, window, cx),
                None => self.open(area, Some(Turn::Back), window, cx),
            }
            self.side = side;
            return;
        }
        let is_there = self.place == area;
        if !is_there {
            self.leave(window, cx);
        }
        self.left.retain(|left| left.place == Place::Home);
        self.open(area, (!is_there).then_some(Turn::On), window, cx);
    }

    /// Over to the other side: with the same packs, or the same one of them. Anything else is only on one side.
    pub fn turn(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.side == side {
            return;
        }
        if !matches!(self.place, Place::Home | Place::Pack(..)) {
            self.back_to(Place::Home, window, cx);
        }
        self.take_side(side, cx);
        let (router, place, screen) = self.shown();
        // It may ask the shell something, which is in the middle of this.
        window.defer(cx, move |window, cx| {
            router.turn(&place, &screen, side, window, cx)
        });
    }

    /// Without going anywhere for it.
    pub fn take_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.side = side;
        cx.notify();
    }

    /// For a screen that has turned to another of its pages by itself.
    pub fn stand_at(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place.is_with(&place) && self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// For a screen that belongs to another place in the bar than one would think.
    pub fn belong_to(&mut self, area: Option<Place>, cx: &mut Context<Self>) {
        if self.area != area {
            self.area = area;
            cx.notify();
        }
    }

    /// The one in the bar this belongs to.
    fn area(&self) -> Option<Place> {
        let area = self.area.clone().or_else(|| self.place.area())?;
        Some(match self.router.has(&area) {
            true => area,
            false => Place::Home,
        })
    }

    /// Where among those before this one it is.
    fn find(&self, place: &Place) -> Option<usize> {
        self.left.iter().rposition(|left| left.place.is_with(place))
    }

    fn leave(&mut self, window: &Window, cx: &App) {
        let screen = match self.place.trace() {
            Trace::None => return,
            Trace::Place => None,
            Trace::Screen => Some(self.screen.clone()),
        };
        if self.left.len() == MOST {
            self.left.remove(0);
        }
        self.left.push(Left {
            place: self.place.clone(),
            area: self.area.clone(),
            side: self.side,
            screen,
            focus: window.focused(cx),
        });
    }

    fn open(
        &mut self,
        place: Place,
        turn: Option<Turn>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if place == Place::Home {
            // There is nothing before the packs.
            self.left.clear();
        }
        self.screen = self.router.open(&place, cx.weak_entity(), window, cx);
        self.side = place.side().unwrap_or(self.side);
        (self.place, self.area) = (place, None);
        self.arrive(turn, cx);
    }

    fn return_to(&mut self, ix: usize, how: Again, window: &mut Window, cx: &mut Context<Self>) {
        self.left.truncate(ix + 1);
        let Some(left) = self.left.pop() else { return };
        self.side = left.side;
        let Some(screen) = left.screen else {
            return self.open(left.place, Some(Turn::Back), window, cx);
        };
        (self.place, self.area, self.screen) = (left.place, left.area, screen);
        window.focus(left.focus.as_ref().unwrap_or(&self.focus), cx);
        self.tell_again(how, window, cx);
        self.arrive(Some(Turn::Back), cx);
    }

    fn arrive(&mut self, turn: Option<Turn>, cx: &mut Context<Self>) {
        self.is_on_errand = false;
        self.shows_downloads = false;
        self.turns += 1;
        self.turn = turn;
        cx.notify();
    }

    fn tell_again(&self, how: Again, window: &Window, cx: &mut Context<Self>) {
        let (router, place, screen) = self.shown();
        window.defer(cx, move |window, cx| {
            router.again(&place, &screen, how, window, cx)
        });
    }

    pub(crate) fn router(&self) -> Rc<dyn Router> {
        self.router.clone()
    }

    fn shown(&self) -> (Rc<dyn Router>, Place, AnyView) {
        (self.router.clone(), self.place.clone(), self.screen.clone())
    }

    /// How the screen comes to its place, for [`moru_ui::turning`]. A pack's band stays where it is, so what is below it
    /// comes by itself.
    pub fn turned(&self) -> Option<(ElementId, Turn)> {
        Some((("turn", self.turns).into(), self.turn?))
    }

    pub fn change_bar(&mut self, change: impl FnOnce(&mut Bar), cx: &mut Context<Self>) {
        let before = self.bar.clone();
        change(&mut self.bar);
        if self.bar != before {
            cx.notify();
        }
    }

    pub fn shows_downloads(&self) -> bool {
        self.shows_downloads
    }

    /// Whether the downloads stand beside the screen and not over it. The packs are laid out anew in what is left; every
    /// other screen would have to be another one in so little room.
    pub fn has_downloads_beside(&self) -> bool {
        self.place == Place::Home
    }

    /// How wide the screen is.
    pub fn room(&self, window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        match self.shows_downloads && self.has_downloads_beside() {
            true => whole - downloads_width(window),
            false => whole,
        }
    }

    pub fn show_downloads(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        if show && self.downloads.is_none() {
            self.downloads = Some(self.router.downloads(cx.weak_entity(), window, cx));
        }
        self.shows_downloads = show;
        cx.notify();
    }

    /// The drawer itself, once it was open.
    pub fn downloads(&self) -> Option<AnyView> {
        self.downloads.clone()
    }

    /// Asks something that has to be answered before anything else. With none the last one is gone.
    pub fn ask(&mut self, question: Option<AnyView>, window: &mut Window, cx: &mut Context<Self>) {
        if question.is_none() && self.question.is_some() {
            window.focus(self.before.as_ref().unwrap_or(&self.focus), cx);
        }
        self.question = question;
        cx.notify();
    }

    /// Says in a few words what was done.
    pub fn say(&mut self, words: SharedString, cx: &mut Context<Self>) {
        self.tell(words.into(), cx)
    }

    /// The same of something that can be undone from there.
    pub fn say_with_undo(
        &mut self,
        words: SharedString,
        undo: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let undo = Some(Rc::new(undo) as Undo);
        self.tell(Said { words, undo }, cx)
    }

    /// The same as whoever did it says it.
    pub fn tell(&mut self, said: Said, cx: &mut Context<Self>) {
        let span = if said.undo.is_some() { UNDOABLE } else { SAID };
        let until = cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(span).await;
            shell.update(cx, Self::be_quiet).ok();
        });
        self.said = Some(Saying {
            said,
            _until: until,
        });
        cx.notify();
    }

    fn be_quiet(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        cx.notify();
    }

    /// Nobody has the keyboard any more.
    fn find_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The screen takes it if it wants to. So does one that was left and doesn't know that it isn't there.
        cx.defer_in(window, |shell, window, cx| {
            if !shell.focus.contains_focused(window, cx) {
                window.focus(&shell.focus, cx);
            }
        });
    }

    /// Escape closes one thing each time it is pressed, however long it is held down.
    fn hold_escape(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let (shell, here) = (cx.weak_entity(), window.window_handle());
        cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || window.window_handle() != here {
                return;
            }
            let again = shell.update(cx, |shell, _| std::mem::replace(&mut shell.escapes, true));
            if again.unwrap_or(false) {
                cx.stop_propagation();
            }
        })
    }

    /// Nothing on the screen had anything to close.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.shows_downloads {
            true => self.show_downloads(false, window, cx),
            false => self.back(window, cx),
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "proof")]
        crate::proof::frame(window, cx);
        if self.question.is_none() {
            self.before = window.focused(cx);
        }
        let moves = !matches!(self.place, Place::Pack(..) | Place::Versions(..));
        let turned = self.turned().filter(|_| moves);
        let (seen, away) = turned.map_or((1., px(0.)), |(id, turn)| turning(id, turn, window, cx));
        let room = px(self.room(window));
        let bar = self
            .draw_bar(window, cx)
            // A press on it leaves the keyboard with the screen; only the keyboard itself goes to its buttons.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .absolute()
            .top_0()
            .left_0()
            .right_0();
        let said = self.said.as_ref().map(|Saying { said, .. }| {
            let shell = cx.weak_entity();
            toast(said.words.clone()).when_some(said.undo.clone(), |toast, undo| {
                toast.undo(words::UNDO.say(cx), move |_, window, cx| {
                    shell.update(cx, Self::be_quiet).ok();
                    undo(window, cx)
                })
            })
        });
        let p = cx.colors();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(p.bg)
            .text_color(p.fg)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    shell.step_back(window, cx);
                }
            }))
            .capture_key_up(cx.listener(|shell, event: &KeyUpEvent, _, _| {
                if event.keystroke.key == "escape" {
                    shell.escapes = false;
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|shell, _, window, cx| shell.step_back(window, cx)),
            )
            .on_action(|_: &Next, window, cx| focus_next(window, cx))
            .on_action(|_: &Previous, window, cx| focus_previous(window, cx))
            .child(
                div()
                    .id("place")
                    .absolute()
                    .top(px(HEIGHT))
                    .bottom_0()
                    .left(away)
                    .w(room)
                    .opacity(seen)
                    .child(self.screen.clone()),
            )
            .children(self.downloads.clone().map(|downloads| {
                div()
                    .absolute()
                    .top(px(HEIGHT))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .child(downloads)
            }))
            .child(bar)
            .children(self.question.clone().map(|question| {
                let over = div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(16.))
                    .bg(p.bg_deep.opacity(0.72))
                    .children(covers())
                    .child(question);
                deferred(over).with_priority(ABOVE_DRAWERS)
            }))
            .children(said.map(|said| deferred(said).with_priority(ABOVE_DRAWERS)))
            .child(letting_pictures_go())
            .map(|_shell| {
                #[cfg(feature = "proof")]
                let _shell = _shell.children(
                    crate::proof::corner(cx)
                        .map(|corner| deferred(corner).with_priority(ABOVE_DRAWERS)),
                );
                _shell
            })
    }
}
