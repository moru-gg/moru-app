//! What a link on moru.gg has opened. The pack stands where it will stand once it is here, with one button; below it is what
//! will come, and how far it is.

pub mod data;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
mod shelf;
#[cfg(feature = "shots")]
pub mod shots;
#[cfg(test)]
mod tests;
mod words;

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, Global,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, SharedString, Styled,
    Subscription, WeakEntity, Window, actions, div, px,
};
use moru_frame::{
    Closing, Desk, Place, Shell, Tab,
    closing::{ask_by_force, by_force, closes},
    say,
    stage::{Backdrop, Scene, Sights, deed, deed_switch, lockup, logo, title},
    words as common,
};
use moru_ui::{Button, Colors, Icon, Room, button, spinner, text};

use crate::data::{Act, App as TheirApp, Found, Nowhere, Opened, Source, State};

actions!(open, [Start, Back]);

/// While the keyboard is at nothing in particular, Enter does what the large button does.
const FREE: &str = "Open free";
const HELD: &str = "Open";

struct Bound;

impl Global for Bound {}

/// With the first screen of this kind.
fn bind_keys(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    cx.bind_keys([
        KeyBinding::new("enter", Start, Some("Open && free")),
        KeyBinding::new("escape", Back, Some("Open")),
    ]);
}

pub struct Open {
    /// Its address.
    link: SharedString,
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    backdrop: Entity<Backdrop>,
    /// What the backdrop was told last.
    behind: Rc<[Scene]>,
    /// Has the keyboard while nothing on the screen in particular has it.
    focus: FocusHandle,
    _watch: Vec<Subscription>,
}

impl Open {
    pub fn new(
        link: SharedString,
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let focus = cx.focus_handle();
        let watch = vec![
            cx.observe_in(&desk, window, |open, _, window, cx| open.follow(window, cx)),
            say(&desk, &shell, cx),
            cx.on_focus_lost(window, |open, window, cx| window.focus(&open.focus, cx)),
        ];
        window.focus(&focus, cx);
        let mut open = Self {
            link,
            desk,
            shell,
            backdrop: cx.new(|_| Backdrop::default()),
            behind: Rc::new([]),
            focus,
            _watch: watch,
        };
        open.follow(window, cx);
        open
    }

    fn opened(&self, cx: &App) -> Arc<Opened> {
        self.desk.read(cx).opened(&self.link)
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        let link = self.link.clone();
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(&link, act)));
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.go(place, window, cx))
            .ok();
    }

    /// The picture changes with what the link has led to. A pack that is here already has a page of its own.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scenes = match &*self.opened(cx) {
            Opened::Here(pack) => {
                let place = Place::Pack(pack.clone(), Tab::Translation);
                // The frame may be at work right now, as when it opens this screen.
                return cx.defer_in(window, |open, window, cx| open.go(place, window, cx));
            }
            Opened::Found(found) => Scene::all(&Sights {
                cover: found.cover.as_ref(),
                icon: found.icon.as_ref().map(|icon| &icon.path),
                name: &found.name,
                ..Sights::default()
            }),
            _ => Scene::nobody(),
        };
        if self.behind != scenes {
            self.behind = scenes.clone();
            self.backdrop
                .update(cx, |backdrop, cx| backdrop.show(scenes, Vec::new(), cx));
        }
        cx.notify();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &*self.opened(cx) {
            Opened::Found(found) => {
                if let Some(act) = main_act(found) {
                    self.act(act, cx);
                }
            }
            Opened::Nowhere(why) if why.may_answer() => self.act(Act::Look, cx),
            Opened::Nowhere(Nowhere::Later) => self.act(Act::GetMoru, cx),
            Opened::Nowhere(_) => self.go(Place::Browse, window, cx),
            Opened::Looking | Opened::Offline | Opened::Here(_) => {}
        }
    }

    /// What pressing something does.
    fn does(act: Act, cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |open: &mut Self, _: &ClickEvent, _, cx| open.act(act.clone(), cx))
    }

    /// Asks once more before a game that doesn't close goes with everything in it that isn't saved.
    fn ask_to_force(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (desk, link, of) = (self.desk.clone(), self.link.clone(), self.link.clone());
        let stop = move |cx: &mut App| {
            desk.update(cx, |desk, cx| {
                desk.act(cx, |source| source.act(&link, Act::ForceStop))
            });
        };
        let stays = move |desk: &Desk<dyn Source>| match &*desk.opened(&of) {
            Opened::Found(found) => found.stays(),
            _ => false,
        };
        ask_by_force(&self.desk, stays, stop, &self.shell, window, cx);
    }

    fn goes(
        place: Place,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |open: &mut Self, _: &ClickEvent, window, cx| {
            open.go(place.clone(), window, cx)
        })
    }

    /// Where there is nothing to install.
    fn nowhere(why: &Nowhere, room: Room, cx: &Context<Self>) -> Vec<AnyElement> {
        let browse = || {
            button("browse", common::BROWSE.say(cx))
                .icon(Icon::Compass)
                .on_click(Self::goes(Place::Browse, cx))
        };
        let again = || {
            button("again", common::RETRY.say(cx))
                .icon(Icon::Refresh)
                .on_click(Self::does(Act::Look, cx))
        };
        let (words, button) = match why {
            Nowhere::Gone => (words::GONE.say(cx), browse()),
            Nowhere::NoPack => (words::NO_PACK.say(cx), browse()),
            Nowhere::Later => (
                words::LATER.say(cx),
                button("get-moru", words::NEW_MORU.say(cx))
                    .icon(Icon::Download)
                    .on_click(Self::does(Act::GetMoru, cx)),
            ),
            Nowhere::NoAnswer(why) => (why.clone(), again()),
            Nowhere::NoCurseForge(why) if why.may_answer() => (why.say(cx), again()),
            Nowhere::NoCurseForge(why) => (why.say(cx), browse()),
        };
        vec![
            title(words, room, cx).into_any_element(),
            button.primary().large().into_any_element(),
        ]
    }
}

/// The one thing the screen is for. What is on its way isn't stopped by a key, and neither is a game.
fn main_act(found: &Found) -> Option<Act> {
    match &found.state {
        State::Before => Some(Act::Install),
        State::Paused(_) | State::BadFile { .. } | State::Failed { .. } => Some(Act::Resume),
        State::Here => Some(Act::Play),
        State::App(TheirApp::Missing) => Some(Act::GetApp),
        State::App(TheirApp::Ready) => Some(Act::OpenApp),
        State::App(TheirApp::HasIt) => Some(Act::Link),
        State::NoRoom { .. }
        | State::Waiting
        | State::Getting { .. }
        | State::NoNetwork(_)
        | State::Starting { .. }
        | State::Running(_)
        | State::App(TheirApp::Getting { .. }) => None,
    }
}

/// `.a-id-row`: the pack as the first screen will show it.
fn name(found: &Found, room: Room, cx: &App) -> Div {
    let p = cx.colors();
    let about = [&found.version, &found.author, &found.site];
    let about = about.into_iter().filter(|part| !part.is_empty());
    let size = room.pick(12., 14., 14.);
    let about = about.enumerate().flat_map(|(at, part)| {
        let dot = (at > 0).then(|| text("·").size(size).color(p.fg_faint));
        let part = text(part.clone()).size(size).medium().tabular();
        [dot, Some(part.color(p.fg_2))].into_iter().flatten()
    });
    div()
        .flex()
        .items_center()
        .gap(px(room.pick(12., 16., 16.)))
        .max_w(px(960.))
        .children(found.icon.as_ref().map(|icon| logo(icon, room, cx)))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(title(found.name.clone(), room, cx))
                .child(
                    div()
                        .mt(px(5.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(about),
                ),
        )
}

/// `.a-acts`
fn deeds(found: &Found, cx: &Context<Open>) -> Div {
    let does = |act: Act| Open::does(act, cx);
    let main = |id: &'static str, words: SharedString, icon: Icon, act: Act| -> Button {
        let main = button(id, words).primary().large().icon(icon);
        main.on_click(does(act))
    };
    let and_play = |only: moru_frame::Word, both: moru_frame::Word| {
        if found.plays { both } else { only }.say(cx)
    };
    let install = and_play(words::INSTALL, words::INSTALL_AND_PLAY);
    let open_pack = found.pack.clone().map(|pack| {
        let place = Place::Pack(pack, Tab::Translation);
        deed("open-pack", words::OPEN_PACK.say(cx), Icon::Sliders).on_click(Open::goes(place, cx))
    });
    let plays = deed_switch("play-after", words::PLAY_AFTER.say(cx), found.plays)
        .on_click(does(Act::PlayAfter(!found.plays)));
    let cancel = |bare: bool| {
        let cancel = deed("cancel", common::CANCEL.say(cx), Icon::X);
        let cancel = if bare { cancel.bare(false) } else { cancel };
        cancel.on_click(does(Act::Cancel))
    };
    let row = div().flex().flex_wrap().items_center().gap(px(10.));
    if let Some(closing) = found.closing {
        let stop = match closing {
            Closing::Asked => closes(cx).danger(),
            Closing::Stays => by_force(cx)
                .on_click(cx.listener(|open, _, window, cx| open.ask_to_force(window, cx))),
        };
        return row.child(stop.large()).children(open_pack);
    }
    match &found.state {
        State::Before => row
            .child(main("install", install, Icon::Download, Act::Install))
            .child(plays),
        State::NoRoom { cache_mb, .. } => row
            .child(main("install", install, Icon::Download, Act::Install).disabled(true))
            .children(cache_mb.map(|cache| {
                deed("free-up", words::free_up(cache, cx), Icon::Trash).on_click(does(Act::FreeUp))
            }))
            .child(plays)
            .children(cache_mb.map(|_| {
                let stays = text(common::ONLY_UNUSED.say(cx)).size(14.).wrap();
                div().w_full().child(stays.color(cx.colors().fg_2))
            })),
        State::Waiting | State::Getting { .. } | State::NoNetwork(_) => row
            .child(deed("pause", words::PAUSE.say(cx), Icon::Pause).on_click(does(Act::Pause)))
            .child(cancel(true))
            .child(plays),
        State::Paused(_) => row
            .child(main(
                "resume",
                words::RESUME.say(cx),
                Icon::Play,
                Act::Resume,
            ))
            .child(cancel(true))
            .child(plays),
        State::BadFile { .. } => row
            .child(main(
                "resume",
                words::AGAIN_FILE.say(cx),
                Icon::Refresh,
                Act::Resume,
            ))
            .child(cancel(true))
            .child(plays),
        State::Failed { .. } => row
            .child(main(
                "resume",
                common::RETRY.say(cx),
                Icon::Refresh,
                Act::Resume,
            ))
            .child(cancel(true))
            .child(plays),
        State::Here => row
            .child(main("play", common::PLAY.say(cx), Icon::Play, Act::Play))
            .children(open_pack),
        State::Starting { .. } => row
            .child(
                button("starting", words::STARTING.say(cx))
                    .primary()
                    .large()
                    .disabled(true),
            )
            .child(deed("log", common::LOG.say(cx), Icon::Terminal).on_click(does(Act::OpenLog)))
            .child(
                deed("stop", common::CANCEL.say(cx), Icon::X)
                    .bare(false)
                    .on_click(does(Act::Stop)),
            ),
        State::Running(since) => row
            .child(
                button("stop", words::stop(since, cx))
                    .danger()
                    .large()
                    .icon(Icon::Square)
                    .on_click(does(Act::Stop)),
            )
            .children(open_pack),
        State::App(TheirApp::Missing) => row
            .child(
                button("get-app", words::GET_APP.say(cx))
                    .primary()
                    .large()
                    .after(Icon::ArrowUpRight)
                    .on_click(does(Act::GetApp)),
            )
            .child(plays),
        State::App(TheirApp::Ready) => row
            .child(main(
                "open-app",
                words::WITH_APP.say(cx),
                Icon::ArrowUpRight,
                Act::OpenApp,
            ))
            .child(plays),
        State::App(TheirApp::Getting { .. }) => row.child(cancel(false)).child(plays),
        State::App(TheirApp::HasIt) => row
            .child(main(
                "link",
                and_play(words::LINK, words::LINK_AND_PLAY),
                Icon::Play,
                Act::Link,
            ))
            .child(plays),
    }
}

impl Focusable for Open {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Open {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = Room::of(window);
        let opened = self.opened(cx);
        let (parts, below) = match &*opened {
            Opened::Found(found) => (
                vec![
                    name(found, room, cx).into_any_element(),
                    deeds(found, cx).into_any_element(),
                ],
                Some(shelf::dock(found, room, cx).into_any_element()),
            ),
            Opened::Looking | Opened::Here(_) => (
                shelf::faint_name(room, cx),
                Some(shelf::faint_dock(room, cx).into_any_element()),
            ),
            Opened::Offline => (
                vec![
                    title(words::NO_NETWORK.say(cx), room, cx).into_any_element(),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(44.))
                        .child(spinner(14., cx.colors().fg_muted, cx))
                        .child(
                            text(words::ASKING_AGAIN.say(cx))
                                .size(13.)
                                .medium()
                                .color(cx.colors().fg_muted),
                        )
                        .into_any_element(),
                ],
                None,
            ),
            Opened::Nowhere(why) => (Self::nowhere(why, room, cx), None),
        };
        div()
            .track_focus(&self.focus)
            .key_context(match self.focus.is_focused(window) {
                true => FREE,
                false => HELD,
            })
            .on_action(cx.listener(|open, _: &Start, window, cx| open.start(window, cx)))
            .on_action(cx.listener(|open, _: &Back, window, cx| open.go(Place::Home, window, cx)))
            // After a click the keys are the screen's again, not those of the button.
            .capture_any_mouse_up(cx.listener(|open, _, window, cx| window.focus(&open.focus, cx)))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.colors().bg)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.backdrop.clone())
                    .child(lockup(parts, room)),
            )
            .children(below)
    }
}
