use std::{cell::RefCell, rc::Rc};

use gpui::{AnyView, AppContext as _, IntoElement, Render, TestAppContext};
use moru_frame::{Bar, Language, Router, Side};
use moru_ui::Tone;

use super::*;
use crate::sample::Sample;

struct Elsewhere;

impl Render for Elsewhere {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Ways(RefCell<Option<Sample>>);

impl Router for Ways {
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
        let sample = self.0.take().unwrap_or_default();
        let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
        cx.new(|cx| Ais::new(desk, shell, Within::Settings, window, cx))
            .into()
    }

    fn downloads(&self, _: WeakEntity<Shell>, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Elsewhere).into()
    }
}

struct Stand(Entity<Shell>);

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

#[gpui::test]
fn reconnecting_a_roles_key_does_not_replace_the_translation_ai(cx: &mut TestAppContext) {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let mut sample = Sample::default();
    sample.connect();
    sample.stand("google", Stands::Away);
    sample.change(|known| {
        known.reconnect = Some(Reconnect {
            model: "google/gemini-3.8-flash".into(),
            name: "Gemini 3.8 Flash".into(),
            address: None,
        })
    });
    let (stand, visual) = cx.add_window_view(|window, cx| {
        let ways = Rc::new(Ways(RefCell::new(Some(sample))));
        Stand(Shell::new(
            ways,
            Bar::default(),
            Side::Translate,
            Place::Settings(Section::Ais),
            window,
            cx,
        ))
    });
    let mut visual = visual.clone();
    visual.run_until_parked_with_frame();
    let shell = stand.read_with(&visual, |stand, _| stand.0.clone());
    let screen = shell
        .read_with(&visual, |shell, _| shell.screen())
        .downcast::<Ais>()
        .unwrap();
    screen.update_in(&mut visual, |screen, _, cx| {
        let known = screen.desk.read(cx).accounts();
        assert!(matches!(screen.page(&known), Page::Asks(ai) if ai.id == "google"));
        assert!(known.reconnect.is_none());
        screen
            .key
            .update(cx, |field, cx| field.set_words("fixture-key", cx));
        screen.give(cx);
    });
    visual.run_until_parked_with_frame();
    screen.read_with(&visual, |screen, cx| {
        let known = screen.desk.read(cx).accounts();
        assert_eq!(known.ais.iter().find(|ai| ai.in_use).unwrap().id, "chatgpt");
        assert_eq!(
            known
                .ais
                .iter()
                .find(|ai| ai.id == "google")
                .unwrap()
                .stands,
            Stands::Connected
        );
        assert!(screen.asks_for.is_none());
    });
}
