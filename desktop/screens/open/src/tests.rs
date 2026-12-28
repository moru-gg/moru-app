//! What a person does on this screen, with the keyboard and with the mouse.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, TestAppContext, VisualTestContext, WeakEntity, Window, div,
};
use moru_frame::{Answer, Bar, Desk, Language, Place, Router, Shell, Side, Tab};
use moru_ui::Tone;

use crate::{
    Open,
    data::{Act, App as TheirApp, Nowhere, Opened, Source, State},
    sample::Sample,
};

type Acts = Rc<RefCell<Vec<Act>>>;

/// The design's data, and a note of what was asked for.
struct Noted(Sample, Acts);

impl Source for Noted {
    fn opened(&self, link: &str) -> Arc<Opened> {
        self.0.opened(link)
    }

    fn act(&mut self, _: &str, act: Act) -> Option<SharedString> {
        self.1.borrow_mut().push(act);
        None
    }
}

struct Way {
    desk: Entity<Desk<dyn Source>>,
}

/// Any other screen.
struct Elsewhere;

impl Render for Elsewhere {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Router for Way {
    fn has(&self, _: &Place) -> bool {
        true
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        match place {
            Place::Open(link) => {
                let (link, desk) = (link.clone(), self.desk.clone());
                cx.new(|cx| Open::new(link, desk, shell, window, cx)).into()
            }
            _ => cx.new(|_| Elsewhere).into(),
        }
    }

    fn downloads(&self, _: WeakEntity<Shell>, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Elsewhere).into()
    }
}

struct Stand(Entity<Shell>);

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

struct Seat {
    shell: Entity<Shell>,
    acts: Acts,
    cx: VisualTestContext,
}

/// The screen in its window.
fn sit(cx: &mut TestAppContext, change: impl FnOnce(&mut Sample)) -> Seat {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let mut sample = Sample::default();
    change(&mut sample);
    let acts = Acts::default();
    let noted: Box<dyn Source> = Box::new(Noted(sample, acts.clone()));
    let desk = cx.new(|_| Desk::new(noted));
    let place = Place::Open("moru://pack/modrinth/EGs3lC8D".into());
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let router = Rc::new(Way { desk });
        Stand(Shell::new(
            router,
            Bar::default(),
            Side::Play,
            place,
            window,
            cx,
        ))
    });
    cx.run_until_parked();
    let shell = stand.read_with(&cx, |stand, _| stand.0.clone());
    Seat { shell, acts, cx }
}

impl Seat {
    fn press(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        self.cx.run_until_parked();
    }

    fn place(&self) -> Place {
        self.shell
            .read_with(&self.cx, |shell, _| shell.place().clone())
    }
}

#[gpui::test]
fn enter_does_what_the_large_button_does(cx: &mut TestAppContext) {
    let mut seat = sit(cx, |_| {});
    seat.press("enter");
    assert_eq!(seat.acts.take(), [Act::Install]);
}

#[gpui::test]
fn enter_stops_nothing_and_fills_no_disk(cx: &mut TestAppContext) {
    let states: [fn(&mut Sample); 3] = [Sample::getting, Sample::without_room, |sample| {
        sample.become_state(State::Running("01:14".into()))
    }];
    for state in states {
        let mut seat = sit(cx, state);
        seat.press("enter");
        assert_eq!(seat.acts.take(), []);
    }
}

#[gpui::test]
fn everything_is_reached_with_the_keyboard(cx: &mut TestAppContext) {
    let mut seat = sit(cx, |sample| sample.become_theirs(TheirApp::Ready));
    let answer = |put, always| Act::Mangchi(Answer { put, always });
    // The third one leads back to the packs.
    for key in ["space", "space", "", "space", "space", "space"] {
        seat.press("tab");
        if !key.is_empty() {
            seat.press(key);
        }
    }
    let done = [
        Act::OpenApp,
        Act::PlayAfter(false),
        answer(true, false),
        answer(false, false),
        answer(true, true),
    ];
    assert_eq!(seat.acts.take(), done);
}

#[gpui::test]
fn escape_leads_to_the_packs(cx: &mut TestAppContext) {
    let mut seat = sit(cx, |_| {});
    seat.press("escape");
    assert_eq!(seat.place(), Place::Home);
}

#[gpui::test]
fn a_pack_that_is_here_shows_its_own_page(cx: &mut TestAppContext) {
    let seat = sit(cx, |sample| {
        sample.become_opened(Opened::Here("prominence-2".into()));
    });
    let page = Place::Pack("prominence-2".into(), Tab::Translation);
    assert_eq!(seat.place(), page);
}

#[gpui::test]
fn a_translation_that_is_gone_leads_to_the_others(cx: &mut TestAppContext) {
    let mut seat = sit(cx, |sample| sample.become_nowhere(Nowhere::Gone));
    seat.press("enter");
    assert_eq!((seat.place(), seat.acts.take().len()), (Place::Browse, 0));
}
