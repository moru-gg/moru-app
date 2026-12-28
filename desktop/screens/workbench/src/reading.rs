//! The lines of one translation, for whoever comes from the list of all of them.

use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, WeakEntity, Window, div,
};
use moru_frame::{Desk, Place, Shell, say};

use crate::{
    Close,
    data::{Act, Source},
    lists,
    review::{Reviewing, View},
};

pub struct Reading {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    id: SharedString,
    /// Its lines, and where its pack is translated. None as long as nobody knows of such a translation.
    lines: Option<(SharedString, Entity<Reviewing>)>,
    _watch: [Subscription; 2],
}

impl Reading {
    /// Of a translation, by its id.
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        id: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::bind_keys(cx);
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.find(window, cx)
            }),
            say(&desk, &shell, cx),
        ];
        cx.on_release(|screen, cx| screen.act(|_| Act::EndReview, cx))
            .detach();
        let mut screen = Self {
            desk,
            shell,
            id,
            lines: None,
            _watch: watch,
        };
        screen.find(window, cx);
        screen
    }

    /// Whoever comes back finds the lines as he left them.
    pub fn come_again(&mut self, cx: &mut Context<Self>) {
        self.act(|id| Act::Read(id.clone()), cx)
    }

    /// Goes to where the lines stand in the game.
    pub fn show_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, lines)) = &self.lines {
            lines.update(cx, |lines, cx| lines.show(View::Scenes, window, cx))
        }
    }

    #[cfg(any(test, feature = "shots"))]
    pub(crate) fn lines(&self) -> Option<Entity<Reviewing>> {
        self.lines.as_ref().map(|(_, lines)| lines.clone())
    }

    fn act(&self, act: impl FnOnce(&SharedString) -> Act, cx: &mut App) {
        if let Some((place, _)) = &self.lines {
            let act = act(&self.id);
            self.desk
                .update(cx, |desk, cx| desk.act(cx, |source| source.act(place, act)))
        }
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lines.is_some() {
            return;
        }
        let (jobs, is_known) = {
            let desk = self.desk.read(cx);
            (desk.past(), desk.knows_past())
        };
        let job = jobs.iter().find(|job| job.id == self.id);
        let Some(job) = job.filter(|_| is_known) else {
            return;
        };
        let (desk, place) = (self.desk.clone(), job.place.clone());
        let screen = cx.weak_entity();
        let lines = cx.new(|cx| {
            let leave = move |window: &mut Window, cx: &mut App| {
                screen
                    .update(cx, |screen: &mut Self, cx| screen.leave(window, cx))
                    .ok();
            };
            Reviewing::new(desk, place.clone(), leave, window, cx)
        });
        self.lines = Some((place, lines));
        self.act(|id| Act::Read(id.clone()), cx);
        cx.notify();
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| {
                shell.back_to(Place::Review(None), window, cx)
            })
            .ok();
    }
}

impl Render for Reading {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let leave = cx.listener(|screen, _: &Close, window, cx| screen.leave(window, cx));
        div().on_action(leave).size_full().child(match &self.lines {
            Some((_, lines)) => lines.clone().into_any_element(),
            None => lists::waiting().into_any_element(),
        })
    }
}
