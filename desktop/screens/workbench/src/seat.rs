//! Somebody in front of a translation or one of the lists, for tests: with the design's translations, and a note of what was asked for.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, WeakEntity, Window, div, px, size,
};
use moru_frame::{Bar, Desk, Language, Place, Router, Shell, Side};
use moru_ui::Tone;

use crate::{
    Jobs, Reading, Reviews, Workbench,
    data::{Act, Job, Source},
    sample::{Held, Sample, accounts, state},
    terms::{self, Glossary},
};

struct Screens {
    desk: Entity<Desk<dyn Source>>,
    glossary: Entity<Desk<dyn terms::data::Source>>,
}

impl Router for Screens {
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
        let desk = self.desk.clone();
        match place {
            Place::Jobs => cx.new(|cx| Jobs::new(desk, shell, window, cx)).into(),
            Place::Review(None) => cx.new(|cx| Reviews::new(desk, shell, window, cx)).into(),
            Place::Review(Some(job)) => cx
                .new(|cx| Reading::new(desk, shell, job.clone(), window, cx))
                .into(),
            Place::Translate(pack) => {
                let (accounts, pack) = (accounts(None, cx), pack.clone());
                cx.new(|cx| Workbench::new(desk, accounts, shell, pack, window, cx))
                    .into()
            }
            Place::Terms => {
                let desk = self.glossary.clone();
                cx.new(|cx| Glossary::new(desk, shell, window, cx)).into()
            }
            _ => cx.new(|_| Empty).into(),
        }
    }

    fn downloads(&self, _: WeakEntity<Shell>, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Empty).into()
    }
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Stand(Entity<Shell>);

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

pub struct Seat {
    pub shell: Entity<Shell>,
    pub glossary: Entity<Desk<dyn terms::data::Source>>,
    pub cx: VisualTestContext,
    desk: Entity<Desk<dyn Source>>,
    held: Held,
}

/// At one of them, in a window of 1280 by 800.
pub fn sit(place: Place, past: Arc<[Job]>, cx: &mut TestAppContext) -> Seat {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let held = Held::default();
    held.past.replace(past);
    let mut sample = Sample::default();
    sample.hold(&held);
    let desk: Entity<Desk<dyn Source>> = cx.new(|_| Desk::new(Box::new(sample) as _));
    let terms = Box::new(terms::sample::Sample::default());
    let glossary: Entity<Desk<dyn terms::data::Source>> = cx.new(|_| Desk::new(terms as _));
    let router = Rc::new(Screens {
        desk: desk.clone(),
        glossary: glossary.clone(),
    });
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let side = Side::Translate;
        Stand(Shell::new(router, Bar::default(), side, place, window, cx))
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked_with_frame();
    let shell = stand.read_with(&cx, |stand, _| stand.0.clone());
    Seat {
        shell,
        glossary,
        cx,
        desk,
        held,
    }
}

impl Seat {
    pub fn screen<Screen: Render + 'static>(&self) -> Entity<Screen> {
        let screen = self.shell.read_with(&self.cx, |shell, _| shell.screen());
        screen.downcast::<Screen>().expect("another screen")
    }

    pub fn place(&self) -> Place {
        let shell = &self.shell;
        shell.read_with(&self.cx, |shell, _| shell.place().clone())
    }

    /// Something has become of the translations.
    pub fn have(&mut self, change: impl FnOnce(&mut Vec<Job>)) {
        let mut jobs = self.held.past.borrow().to_vec();
        change(&mut jobs);
        self.held.past.replace(jobs.into());
        self.desk.update(&mut self.cx, |_, cx| cx.notify());
        self.settle();
    }

    /// The translation has come to this state of the design.
    pub fn show(&mut self, name: &str) {
        self.held.stage.replace(Some(state(name)));
        self.desk.update(&mut self.cx, |_, cx| cx.notify());
        self.settle();
    }

    /// What was asked for since the last time.
    pub fn asked(&self) -> Vec<Act> {
        self.held.asked.take()
    }

    pub fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            self.settle();
        }
    }

    pub fn write(&mut self, words: &str) {
        self.cx.simulate_input(words);
        self.settle();
    }

    pub fn settle(&mut self) {
        self.cx.run_until_parked_with_frame();
    }
}
