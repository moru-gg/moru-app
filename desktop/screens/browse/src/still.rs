//! What comes to be known about the packs of a site moves none of them away from under the pointer.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, TestAppContext, VisualTestContext, WeakEntity, Window, div, px, size,
};
use moru_frame::{Bar, Desk, Language, Place, Router, Shell, Side};
use moru_ui::{Between, Stands, Tone, standing};

use crate::{
    Browse,
    data::{Act, Found, Pack, Query, Source, State},
    sample::Sample,
};

/// Something that is asked for on its own, and how a pack is before it has come.
type Part = (&'static str, fn(&mut Pack));

const PARTS: [Part; 4] = [
    ("their pictures", |pack| pack.art = None),
    ("what is in them", |pack| {
        (pack.version, pack.mods, pack.size_mb) = (None, None, None);
        (pack.besides, pack.whole_mb) = (None, None);
    }),
    ("which are translated", |pack| pack.is_translated = None),
    ("which are here", |pack| pack.installed = None),
];

fn without(parts: &[Part]) -> Found {
    let mut found = (*Sample::default().found()).clone();
    for (_, hide) in parts {
        found.packs.iter_mut().for_each(hide);
    }
    found
}

struct Knows(Rc<RefCell<Arc<Found>>>);

impl Source for Knows {
    fn has_choice(&self) -> bool {
        true
    }

    fn query(&self) -> Query {
        Query::default()
    }

    fn found(&self) -> Arc<Found> {
        self.0.borrow().clone()
    }

    fn minecrafts(&self) -> Arc<[SharedString]> {
        [SharedString::new_static("1.21.1")].into()
    }

    fn picture(&self, name: &SharedString) -> Option<SharedString> {
        Some(name.clone())
    }

    fn act(&mut self, _: Act) -> Option<SharedString> {
        None
    }
}

struct Only(Entity<Desk<dyn Source>>);

impl Router for Only {
    fn has(&self, _: &Place) -> bool {
        true
    }

    fn open(
        &self,
        _: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let desk = self.0.clone();
        cx.new(|cx| Browse::new(desk, shell, window, cx)).into()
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

/// All there is in the window.
fn look(cx: &mut VisualTestContext) -> Vec<Stands> {
    cx.run_until_parked_with_frame();
    standing();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    standing()
}

#[gpui::test]
fn nothing_moves_while_the_packs_become_known(cx: &mut TestAppContext) {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    cx.update(|cx| cx.set_reduce_motion(true));
    for room in [size(px(1280.), px(800.)), size(px(760.), px(520.))] {
        let nothing = Found {
            state: State::Looking,
            ..Found::default()
        };
        let known = Rc::new(RefCell::new(Arc::new(nothing)));
        let knows = Knows(known.clone());
        let desk: Entity<Desk<dyn Source>> = cx.new(|_| Desk::new(Box::new(knows) as _));
        let router = Rc::new(Only(desk.clone()));
        let (_, mut cx) = cx.add_window_view(|window, cx| {
            let bar = Bar::default();
            Stand(Shell::new(
                router,
                bar,
                Side::Play,
                Place::Browse,
                window,
                cx,
            ))
        });
        cx.simulate_resize(room);
        let mut seen = look(&mut cx);
        let comes = (0..=PARTS.len()).map(|so_far| without(&PARTS[so_far..]));
        for (found, what) in
            comes.zip(["the packs", PARTS[0].0, PARTS[1].0, PARTS[2].0, PARTS[3].0])
        {
            *known.borrow_mut() = Arc::new(found);
            cx.update(|_, cx| desk.update(cx, |_, cx| cx.notify()));
            let now = look(&mut cx);
            let moved = Between::of(&seen, &now).moved;
            assert!(moved.is_empty(), "{what} pushes away {moved:#?}");
            seen = now;
        }
    }
}
