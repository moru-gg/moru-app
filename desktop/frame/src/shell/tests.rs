//! Where one is led, and how one finds it again.

use std::cell::{Cell, RefCell};

use gpui::{Keystroke, TestAppContext, VisualTestContext, size};
use moru_ui::Tone;

use super::*;
use crate::{Answer, Language, Offer, Section, before_start, closing::ask_by_force};

/// Any screen. The first one wants the keyboard whenever nobody has it.
struct Page {
    focus: FocusHandle,
    /// Something in it that has the keyboard and can go.
    part: Option<FocusHandle>,
    _watch: Option<Subscription>,
}

impl Page {
    fn new(place: &Place, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let take = |page: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            window.focus(&page.focus, cx)
        };
        Self {
            focus,
            part: None,
            _watch: (*place == Place::Home).then(|| cx.on_focus_lost(window, take)),
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .children(self.part.as_ref().map(|part| div().track_focus(part)))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Told {
    Again(Place, Again),
    Turned(Place, Side),
}

struct Ways(Rc<RefCell<Vec<Told>>>);

impl Router for Ways {
    fn has(&self, place: &Place) -> bool {
        *place != Place::Terms
    }

    fn open(
        &self,
        place: &Place,
        _: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        cx.new(|cx| Page::new(place, window, cx)).into()
    }

    fn again(&self, place: &Place, _: &AnyView, how: Again, _: &mut Window, _: &mut App) {
        self.0.borrow_mut().push(Told::Again(place.clone(), how));
    }

    fn turn(&self, place: &Place, _: &AnyView, to: Side, _: &mut Window, _: &mut App) {
        self.0.borrow_mut().push(Told::Turned(place.clone(), to));
    }

    fn downloads(&self, _: WeakEntity<Shell>, window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|cx| Page::new(&Place::Browse, window, cx)).into()
    }
}

struct Stand(Entity<Shell>);

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

struct Seat {
    shell: Entity<Shell>,
    told: Rc<RefCell<Vec<Told>>>,
    cx: VisualTestContext,
}

fn sit(place: Place, cx: &mut TestAppContext) -> Seat {
    cx.update(|cx| crate::init(Tone::Dark, Language::Korean, cx).unwrap());
    let told = Rc::<RefCell<Vec<Told>>>::default();
    let ways = Rc::new(Ways(told.clone()));
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let bar = Bar::default();
        Stand(Shell::new(ways, bar, Side::Translate, place, window, cx))
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked();
    let shell = stand.read_with(&*cx, |stand, _| stand.0.clone());
    Seat {
        shell,
        told,
        cx: cx.clone(),
    }
}

impl Seat {
    fn does(&mut self, act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>)) {
        self.shell.update_in(&mut self.cx, act);
        self.settle();
    }

    /// Who has the keyboard is known once there is a frame.
    fn settle(&mut self) {
        self.cx.run_until_parked_with_frame();
    }

    fn go(&mut self, place: Place) {
        self.does(|shell, window, cx| shell.go(place, window, cx));
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
    }

    fn is_at(&self) -> Place {
        self.shell
            .read_with(&self.cx, |shell, _| shell.place.clone())
    }

    fn side(&self) -> Side {
        self.shell.read_with(&self.cx, |shell, _| shell.side)
    }

    fn sees(&self) -> gpui::EntityId {
        self.shell
            .read_with(&self.cx, |shell, _| shell.screen.entity_id())
    }
}

fn pack(tab: Tab) -> Place {
    Place::Pack("cobbleverse".into(), tab)
}

fn versions() -> Place {
    Place::Versions("cobbleverse".into(), None)
}

fn translation() -> Place {
    Place::Translate("cobbleverse".into())
}

#[gpui::test]
fn who_comes_back_finds_it_as_it_was_left(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let home = seat.sees();
    seat.go(pack(Tab::Mods));
    let mods = seat.sees();
    seat.go(versions());
    seat.press("escape");
    assert_eq!((seat.is_at(), seat.sees()), (pack(Tab::Mods), mods));
    seat.press("escape");
    assert_eq!((seat.is_at(), seat.sees()), (Place::Home, home));
    // There is nothing before it.
    seat.press("escape");
    assert_eq!((seat.is_at(), seat.sees()), (Place::Home, home));
    assert_eq!(
        *seat.told.borrow(),
        [
            Told::Again(pack(Tab::Mods), Again::Back),
            Told::Again(Place::Home, Again::Back)
        ]
    );
}

#[gpui::test]
fn a_page_of_the_same_thing_is_no_step(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    for place in [
        Place::Settings(Section::Game),
        Place::Accounts,
        Place::Settings(Section::Files),
    ] {
        seat.go(place);
    }
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn a_name_leads_back_whoever_came_through_there(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    seat.go(translation());
    seat.does(|shell, window, cx| shell.back_to(pack(Tab::Translation), window, cx));
    assert_eq!(seat.is_at(), pack(Tab::Translation));
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);

    seat.go(pack(Tab::Mods));
    let mods = seat.sees();
    seat.go(translation());
    seat.does(|shell, window, cx| shell.back_to(pack(Tab::Translation), window, cx));
    assert_eq!((seat.is_at(), seat.sees()), (pack(Tab::Mods), mods));
    // Who wants to see another tab of it does, and isn't led through it twice.
    seat.go(versions());
    seat.go(pack(Tab::Worlds));
    assert_eq!(seat.is_at(), pack(Tab::Worlds));
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn the_pages_of_a_pack_go_with_it(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let home = seat.sees();
    let lose = |seat: &mut Seat| {
        seat.does(|shell, window, cx| shell.lose("cobbleverse", window, cx));
    };
    // Whoever is on one is back where he came from, and still among the downloads.
    seat.go(pack(Tab::Translation));
    seat.does(|shell, window, cx| shell.show_downloads(true, window, cx));
    lose(&mut seat);
    assert_eq!((seat.is_at(), seat.sees()), (Place::Home, home));
    let is_open = |shell: &Shell, _: &App| shell.shows_downloads();
    assert!(seat.shell.read_with(&seat.cx, is_open));
    // Everybody else stays, and isn't led back to one.
    seat.go(pack(Tab::Mods));
    seat.go(versions());
    seat.go(Place::Browse);
    lose(&mut seat);
    assert_eq!(seat.is_at(), Place::Browse);
    seat.press("escape");
    assert_eq!((seat.is_at(), seat.sees()), (Place::Home, home));
}

#[gpui::test]
fn the_bar_begins_anew(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let home = seat.sees();
    seat.go(pack(Tab::Mods));
    seat.does(|shell, window, cx| shell.visit(Place::Browse, window, cx));
    assert_eq!((seat.is_at(), seat.side()), (Place::Browse, Side::Play));
    seat.press("escape");
    assert_eq!((seat.sees(), seat.side()), (home, Side::Translate));
    seat.told.borrow_mut().clear();
    seat.go(pack(Tab::Mods));
    seat.does(|shell, window, cx| shell.turn(Side::Play, window, cx));
    seat.does(|shell, window, cx| shell.visit(Place::Home, window, cx));
    assert_eq!((seat.sees(), seat.side()), (home, Side::Play));
    let told = seat.told.borrow().last().cloned();
    assert_eq!(told, Some(Told::Again(Place::Home, Again::Anew)));
}

#[gpui::test]
fn the_other_side_has_the_same_packs(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let home = seat.sees();
    let turn = |seat: &mut Seat, side| {
        seat.does(move |shell, window, cx| shell.turn(side, window, cx));
    };
    turn(&mut seat, Side::Play);
    assert_eq!((seat.sees(), seat.side()), (home, Side::Play));
    seat.go(pack(Tab::Worlds));
    let there = seat.sees();
    turn(&mut seat, Side::Translate);
    assert_eq!((seat.sees(), seat.side()), (there, Side::Translate));
    // Back is where it was, and on that side.
    seat.press("escape");
    assert_eq!((seat.sees(), seat.side()), (home, Side::Play));
    // What is only on one side leads to the packs on the other.
    seat.go(Place::Jobs);
    assert_eq!(seat.side(), Side::Translate);
    turn(&mut seat, Side::Play);
    assert_eq!((seat.sees(), seat.side()), (home, Side::Play));
}

#[gpui::test]
fn escape_does_one_thing_however_long_it_is_held(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    seat.go(pack(Tab::Mods));
    seat.go(translation());
    seat.does(|shell, window, cx| shell.show_downloads(true, window, cx));
    let held = |is_held| KeyDownEvent {
        keystroke: Keystroke::parse("escape").unwrap(),
        is_held,
        prefer_character_input: false,
    };
    for is_held in [false, true, true] {
        seat.cx.simulate_event(held(is_held));
    }
    let shows = |seat: &Seat| {
        let shows = |shell: &Shell, _: &App| shell.shows_downloads();
        seat.shell.read_with(&seat.cx, shows)
    };
    assert_eq!((seat.is_at(), shows(&seat)), (translation(), false));
    seat.cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("escape").unwrap(),
    });
    seat.press("escape");
    assert_eq!(seat.is_at(), pack(Tab::Mods));
}

#[gpui::test]
fn who_came_for_something_goes_on_with_it(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    seat.go(translation());
    let start = seat.sees();
    let done = |seat: &mut Seat| seat.does(|shell, window, cx| shell.is_done(window, cx));
    seat.does(|shell, window, cx| shell.go_for(Place::Accounts, window, cx));
    done(&mut seat);
    assert_eq!((seat.is_at(), seat.sees()), (translation(), start));
    // Who looks at something else in between has forgotten about it.
    seat.does(|shell, window, cx| shell.go_for(Place::Accounts, window, cx));
    seat.go(Place::Settings(Section::Files));
    done(&mut seat);
    assert_eq!(seat.is_at(), Place::Settings(Section::Files));
}

#[gpui::test]
fn a_link_is_only_on_the_way(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Open("moru://pack/1".into()), cx);
    assert_eq!(seat.side(), Side::Play);
    seat.go(pack(Tab::Worlds));
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn nobody_comes_back_to_the_first_questions(cx: &mut TestAppContext) {
    let mut seat = sit(Place::First(None), cx);
    seat.go(pack(Tab::Worlds));
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn nobody_is_led_to_nothing(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    seat.go(Place::Terms);
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn a_screen_that_was_left_has_no_use_for_the_keyboard(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Open("moru://pack/1".into()), cx);
    seat.does(|shell, window, cx| shell.visit(Place::Home, window, cx));
    seat.go(pack(Tab::Mods));
    let screen = seat.shell.read_with(&seat.cx, |shell, _| shell.screen());
    let page = screen.downcast::<Page>().unwrap();
    page.update_in(&mut seat.cx, |page, window, cx| {
        let part = cx.focus_handle();
        window.focus(&part, cx);
        page.part = Some(part);
        cx.notify();
    });
    seat.settle();
    page.update_in(&mut seat.cx, |page, _, cx| {
        page.part = None;
        cx.notify();
    });
    seat.settle();
    seat.press("escape");
    assert_eq!(seat.is_at(), Place::Home);
}

#[gpui::test]
fn a_game_starts_with_the_answer_and_not_without_one(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let mut answered = |keys: &str| {
        let said = Rc::new(Cell::new(None));
        let hears = said.clone();
        seat.does(|shell, window, cx| {
            let offer = Offer {
                to: "한국어".into(),
                is_translated: false,
            };
            let go_on = move |answer, _: &mut App| hears.set(Some(answer));
            let question = before_start(offer, cx.weak_entity(), go_on, cx);
            shell.ask(Some(question.into()), window, cx);
        });
        for key in keys.split(' ') {
            seat.press(key);
            seat.settle();
        }
        let is_gone = |shell: &Shell, _: &App| shell.question.is_none();
        assert!(seat.shell.read_with(&seat.cx, is_gone), "after {keys}");
        said.get()
    };
    let answer = |put, always| Some(Answer { put, always });
    assert_eq!(answered("escape"), None);
    assert_eq!(answered("enter"), answer(true, false));
    assert_eq!(answered("shift-tab enter"), answer(false, false));
    // Every pack gets it from now on, unless this one is not to have it.
    let marks = "shift-tab shift-tab space tab";
    assert_eq!(answered(&format!("{marks} tab enter")), answer(true, true));
    assert_eq!(answered(&format!("{marks} enter")), answer(false, false));
}

#[gpui::test]
fn a_game_is_ended_by_force_only_after_a_question_that_goes_with_it(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    let stays = cx.new(|_| true);
    let is_asked = |seat: &Seat| {
        seat.shell
            .read_with(&seat.cx, |shell, _| shell.question.is_some())
    };
    let ask = |seat: &mut Seat| {
        let forced = Rc::new(Cell::new(false));
        let (hears, shell) = (forced.clone(), seat.shell.downgrade());
        let stop = move |_: &mut App| hears.set(true);
        seat.cx.update(|window, cx| {
            ask_by_force(&stays, |stays| *stays, stop, &shell, window, cx);
        });
        seat.settle();
        assert!(is_asked(seat));
        forced
    };
    // Enter is for whoever has pressed it without reading.
    for (keys, is_forced) in [
        ("escape", false),
        ("enter", false),
        ("shift-tab enter", true),
    ] {
        let forced = ask(&mut seat);
        for key in keys.split(' ') {
            seat.press(key);
            seat.settle();
        }
        assert_eq!(
            (is_asked(&seat), forced.get()),
            (false, is_forced),
            "{keys}"
        );
    }

    let forced = ask(&mut seat);
    let mut changes = |is_there: bool| {
        stays.update(&mut seat.cx, |stays, cx| {
            *stays = is_there;
            cx.notify();
        });
        seat.settle();
        is_asked(&seat)
    };
    assert!(changes(true));
    assert!(!changes(false));
    assert!(!forced.get());
}

#[gpui::test]
fn a_question_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Home, cx);
    seat.go(pack(Tab::Mods));
    let focused = |seat: &mut Seat| seat.cx.update(|window, cx| window.focused(cx));
    let before = focused(&mut seat);
    seat.does(|shell, window, cx| {
        let question = cx.new(|cx| Page::new(&Place::First(None), window, cx));
        shell.ask(Some(question.into()), window, cx);
    });
    assert_ne!(focused(&mut seat), before);
    seat.does(|shell, window, cx| shell.ask(None, window, cx));
    assert_eq!(focused(&mut seat), before);
}
