//! Somebody comes to connect an AI or to sign in, and for nothing else, and goes on where it was needed.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, TestAppContext, VisualTestContext, WeakEntity, Window, div,
};
use moru_frame::{Bar, Desk, Language, Place, Router, Section, Shell, Side, Tab};
use moru_ui::Tone;

use crate::{
    Accounts, Ais, Within,
    data::{Accounts as Known, Act, SignIn, Source, Step},
    sample::Sample,
};

const AIS: Place = Place::Settings(Section::Ais);

/// The design's data, where it takes a while until anybody knows whether a key is the right one. Whoever has gone to the page
/// where a code is entered is through at once.
struct Slow {
    sample: Sample,
    /// A pack waits for whoever signs in, and nobody else could play it.
    has_nobody: bool,
}

impl Source for Slow {
    fn accounts(&self) -> Arc<Known> {
        self.sample.accounts()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::GiveKey(id, _) => self.sample.connecting(&id, Step::Checking),
            Act::OpenLink => self.sample.change(|known| {
                (known.sign_in, known.signed_in) = (SignIn::None, known.signed_in + 1);
            }),
            Act::CancelSignIn if self.has_nobody => self.sample.change(|known| {
                (known.sign_in, known.turned_back) = (SignIn::None, known.turned_back + 1);
            }),
            act => {
                self.sample.act(act);
            }
        }
        None
    }
}

struct Way(Entity<Desk<dyn Source>>);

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
        match *place {
            AIS => {
                let desk = self.0.clone();
                cx.new(|cx| Ais::new(desk, shell, Within::Settings, window, cx))
                    .into()
            }
            Place::Accounts => {
                let desk = self.0.clone();
                cx.new(|cx| Accounts::new(desk, shell, window, cx)).into()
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

/// A window in which somebody is at this place.
fn open(
    from: Place,
    has_nobody: bool,
    cx: &mut TestAppContext,
) -> (Entity<Desk<dyn Source>>, Entity<Shell>, VisualTestContext) {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let source: Box<dyn Source> = Box::new(Slow {
        sample: Sample::default(),
        has_nobody,
    });
    let desk = cx.new(|_| Desk::new(source));
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let router = Rc::new(Way(desk.clone()));
        let (bar, side) = (Bar::default(), Side::Translate);
        Stand(Shell::new(router, bar, side, from, window, cx))
    });
    let shell = stand.read_with(&cx, |stand, _| stand.0.clone());
    (desk, shell, cx)
}

/// Where somebody is once an AI is connected who has come from a translation, and has gone to these places meanwhile.
fn ends(goes: &[Place], cx: &mut TestAppContext) -> Place {
    let (desk, shell, mut cx) = open(Place::Translate("cobbleverse".into()), false, cx);
    let cx = &mut cx;
    shell.update_in(cx, |shell, window, cx| shell.go_for(AIS, window, cx));
    let screen = shell.read_with(cx, |shell, _| shell.screen());
    let Ok(ais) = screen.downcast::<Ais>() else {
        panic!("another screen is there")
    };
    ais.update_in(cx, |ais, window, cx| {
        ais.ask_for("openrouter".into(), window, cx)
    });
    cx.simulate_input("sk-or-1");
    cx.simulate_keystrokes("enter");
    shell.update_in(cx, |shell, window, cx| {
        for place in goes {
            shell.go(place.clone(), window, cx);
        }
    });
    let right = Act::Translate("openrouter".into());
    desk.update(cx, |desk, cx| desk.act(cx, |source| source.act(right)));
    cx.run_until_parked();
    shell.read_with(cx, |shell, _| shell.place().clone())
}

#[gpui::test]
fn who_came_only_to_connect_an_ai_is_taken_back(cx: &mut TestAppContext) {
    assert_eq!(ends(&[], cx), Place::Translate("cobbleverse".into()));
}

#[gpui::test]
fn who_came_only_to_sign_in_is_taken_back_once_he_is_through(cx: &mut TestAppContext) {
    let from = Place::Pack("prominence-2".into(), Tab::Worlds);
    let (desk, shell, mut cx) = open(from.clone(), false, cx);
    let cx = &mut cx;
    let act = |act, cx: &mut VisualTestContext| {
        desk.update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
        cx.run_until_parked();
        shell.read_with(cx, |shell, _| shell.place().clone())
    };
    for goes_for in [true, false] {
        shell.update_in(cx, |shell, window, cx| match goes_for {
            true => shell.go_for(Place::Accounts, window, cx),
            false => shell.go(Place::Accounts, window, cx),
        });
        // Whoever gives up stays, and may try it again.
        for step in [Act::SignInWithCode, Act::CancelSignIn, Act::SignInWithCode] {
            assert_eq!(act(step, cx), Place::Accounts);
        }
        let is_back = act(Act::OpenLink, cx) == from;
        assert_eq!(is_back, goes_for);
    }
}

#[gpui::test]
fn whoever_gives_up_goes_back_to_a_pack_that_nobody_else_could_play(cx: &mut TestAppContext) {
    let from = Place::Pack("prominence-2".into(), Tab::Worlds);
    for goes_for in [true, false] {
        let (desk, shell, mut cx) = open(from.clone(), true, cx);
        shell.update_in(&mut cx, |shell, window, cx| match goes_for {
            true => shell.go_for(Place::Accounts, window, cx),
            false => shell.go(Place::Accounts, window, cx),
        });
        for act in [Act::SignIn(None), Act::CancelSignIn] {
            desk.update(&mut cx, |desk, cx| desk.act(cx, |source| source.act(act)));
            cx.run_until_parked();
        }
        let is_back = shell.read_with(&cx, |shell, _| *shell.place() == from);
        assert_eq!(is_back, goes_for);
    }
}

#[gpui::test]
fn who_has_gone_on_or_come_by_himself_stays(cx: &mut TestAppContext) {
    for goes in [vec![Place::Browse], vec![Place::Home, AIS]] {
        assert_eq!(ends(&goes, cx), *goes.last().unwrap());
    }
}
