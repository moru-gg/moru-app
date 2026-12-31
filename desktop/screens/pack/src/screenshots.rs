//! The pictures taken in the game: one of them beside the worlds, and all of them, one after the other, in a window of their own.

use gpui::{
    AppContext, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use moru_frame::words as common;
use moru_ui::{Breadth, Colors, Icon, Touch, Type, icon_button, picture, pressable, text};

use crate::{
    PackScreen,
    data::{Game, Pack, Screenshot, State},
    words,
};

type Cx<'a> = Context<'a, PackScreen>;

impl PackScreen {
    /// Shows them in a window of their own, from the one that is beside the worlds.
    pub fn show_photos(&mut self, window: &mut Window, cx: &mut Cx) {
        let pack = self.desk.read(cx).pack(&self.id);
        if pack.screenshots.is_empty() {
            return;
        }
        let screen = cx.entity();
        let photos = cx.new(|cx| Photos::new(screen, window, cx));
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(photos.into()), window, cx))
            .ok();
    }

    /// The next one, or the one before. After the last comes the first.
    fn turn_photos(&mut self, by: isize, cx: &mut Cx) {
        let count = self.desk.read(cx).pack(&self.id).screenshots.len();
        if count > 0 {
            let at = self.photo.min(count - 1) as isize + by;
            self.photo = at.rem_euclid(count as isize) as usize;
            cx.notify();
        }
    }
}

/// The one that is looked at, and how many there are.
fn now(screen: &PackScreen, pack: &Pack) -> Option<(Screenshot, usize, usize)> {
    let count = pack.screenshots.len();
    let at = screen.photo.min(count.checked_sub(1)?);
    Some((pack.screenshots[at].clone(), at, count))
}

/// To the one before and the next one, with the number of this one between them.
fn turns(screen: &Entity<PackScreen>, (at, count): (usize, usize), cx: &gpui::App) -> Option<Div> {
    let turn = |id: &'static str, mark: Icon, name: SharedString, by: isize| {
        let screen = screen.clone();
        icon_button(id, mark, name).on_click(move |_, _, cx| {
            screen.update(cx, |screen, cx| screen.turn_photos(by, cx));
        })
    };
    let number = text(format!("{} / {count}", at + 1)).style(Type::SMALL);
    (count > 1).then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(turn(
                "photo-before",
                Icon::ArrowLeft,
                words::PHOTO_BEFORE.say(cx),
                -1,
            ))
            .child(number.medium().tabular().color(cx.colors().fg_muted))
            .child(turn(
                "photo-next",
                Icon::ArrowRight,
                words::PHOTO_NEXT.say(cx),
                1,
            ))
    })
}

/// What it shows, if somebody has given it a name, and when it was taken.
fn caption(taken: &Screenshot, cx: &gpui::App) -> Div {
    let p = cx.colors();
    let name = text(taken.name.clone().unwrap_or_default()).style(Type::of(14., 500, 22.));
    let date = text(taken.date.clone()).style(Type::SMALL).medium();
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .px(px(2.))
        .py(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name.ellipsis().color(p.fg_2)),
        )
        .child(div().flex_none().child(date.tabular().color(p.fg_muted)))
}

impl PackScreen {
    /// Whether one stands beside the worlds. Before anybody has looked for them there is a place for one. A pack that has just
    /// crashed is looked at for one thing.
    pub(crate) fn has_photo(&self, pack: &Pack) -> bool {
        let is_unknown = pack.reading.screenshots == State::Looking && pack.coming.is_none();
        if is_unknown && self.comes.is_none() {
            self.held.photo.set(true);
        }
        let is_there = !pack.screenshots.is_empty() || self.held.photo.get();
        is_there && !matches!(pack.game, Game::Crashed { .. })
    }
}

/// None where there is no place for one.
pub fn beside(screen: &PackScreen, pack: &Pack, window: &mut Window, cx: &mut Cx) -> Option<Div> {
    if !screen.has_photo(pack) {
        return None;
    }
    let Some((taken, at, count)) = now(screen, pack) else {
        return Some(div());
    };
    let touch = Touch::on("photo", window, cx);
    let turns = turns(&cx.entity(), (at, count), cx);
    let style = Type {
        tracking: -0.025,
        ..Type::of(18., 660, 26.)
    };
    let above = if moru_ui::is_short(window) { 4. } else { 8. };
    let photo = pressable("photo", words::SCREENSHOTS.say(cx), &touch, cx)
        .relative()
        .flex()
        .flex_col()
        .mt(px(above))
        .rounded(px(8.))
        .child(
            div()
                .w_full()
                .aspect_ratio(16. / 9.)
                .rounded(px(8.))
                .bg(cx.colors().bg_deep)
                .child(picture(taken.picture.clone()).round(8.).size_full()),
        )
        .child(caption(&taken, cx))
        .children(touch.ring(8., cx))
        .on_click(cx.listener(|screen, _, window, cx| screen.show_photos(window, cx)));
    Some(
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .h(px(32.))
                    .child(
                        text(words::SCREENSHOTS.say(cx))
                            .style(style)
                            .color(cx.colors().fg),
                    )
                    .children(turns),
            )
            .child(photo),
    )
}

/// All of them, each as large as the window has room for.
struct Photos {
    screen: Entity<PackScreen>,
    focus: FocusHandle,
    _watch: gpui::Subscription,
}

impl Photos {
    fn new(screen: Entity<PackScreen>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let has = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&has, cx));
        Self {
            _watch: cx.observe(&screen, |_, _, cx| cx.notify()),
            screen,
            focus,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.screen.read(cx).shell.clone();
        shell
            .update(cx, |shell, cx| shell.ask(None, window, cx))
            .ok();
    }
}

impl Render for Photos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = self.screen.read(cx);
        let pack = screen.desk.read(cx).pack(&screen.id);
        let shown = now(screen, &pack);
        let room = window.viewport_size();
        let width = match Breadth::Whole.of(window) {
            Some((_, width)) => width,
            None => (f32::from(room.width) * 0.92).min(1100.),
        };
        let height = (f32::from(room.height) - 166.).max(120.);
        let turns = shown
            .as_ref()
            .and_then(|(_, at, count)| turns(&self.screen, (*at, *count), cx));
        let close = icon_button("close", Icon::X, common::CLOSE.say(cx))
            .on_click(cx.listener(|photos, _, window, cx| photos.close(window, cx)));
        let p = cx.colors();
        let title = Type {
            tracking: -0.025,
            ..Type::of(22., 680, 30.)
        };
        let taken = shown.map(|(taken, ..)| {
            let photo = picture(taken.picture.clone()).whole().size_full();
            let photo = div().w_full().h(px(height)).mt(px(12.)).child(photo);
            let below = div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(caption(&taken, cx))
                .children(turns);
            [photo, below]
        });
        div()
            .id("photos")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|photos, event: &KeyDownEvent, window, cx| {
                let turn = match &*event.keystroke.key {
                    "left" => -1,
                    "right" => 1,
                    "escape" => {
                        photos.close(window, cx);
                        return cx.stop_propagation();
                    }
                    _ => return,
                };
                photos
                    .screen
                    .update(cx, |screen, cx| screen.turn_photos(turn, cx));
            }))
            .occlude()
            .flex()
            .flex_col()
            .w(px(width))
            .pt(px(16.))
            .px(px(20.))
            .pb(px(10.))
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_strong)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(text(words::SCREENSHOTS.say(cx)).style(title).color(p.fg))
                    .child(close),
            )
            .children(taken.into_iter().flatten())
    }
}
