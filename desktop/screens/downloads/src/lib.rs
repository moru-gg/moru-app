//! 「받기」: the drawer with everything on its way.

mod by_hand;
mod chip;
pub mod data;
mod details;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod summary;
mod words;

use gpui::{
    App, ClickEvent, Context, Entity, ExternalPaths, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div, px,
};
use moru_frame::{
    Desk, Pick, Place, Section, Shell, closing::ask_by_force, downloads_width, say, words as common,
};
use moru_ui::{
    Button, Colors, Icon, Room, Touch, Type, asking, button, clear, dialog, drawer, icon,
    icon_button, is_short, pressable, scroll, text,
};

pub use crate::chip::follow;
use crate::{
    data::{Act, Download, Source, State, What},
    details::{List, details},
    summary::summary,
};

/// What the scroll bar takes at the right of everything in it.
const BAR: f32 = 10.;

pub struct Downloads {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    scroll: ScrollHandle,
    is_open: bool,
    /// The one that is looked at. Without one it is the first that moves.
    chosen: Option<SharedString>,
    /// None as long as nobody has chosen one, which is then the first with something in it.
    list: Option<List>,
    /// The files whose pages somebody has been to, each behind the download it belongs to.
    opened: Vec<(SharedString, SharedString)>,
    _watch: Vec<Subscription>,
}

/// How much room there is, which decides how close everything stands.
#[derive(Clone, Copy)]
struct Fit {
    width: f32,
    /// 1000 px wide and less.
    is_narrow: bool,
    /// The width at which every screen moves together.
    is_compact: bool,
    is_short: bool,
    /// The steps and files are there, too.
    is_unfolded: bool,
}

impl Fit {
    fn of(window: &Window, is_unfolded: bool) -> Self {
        Self {
            width: downloads_width(window),
            is_narrow: f32::from(window.viewport_size().width) <= 1000.,
            is_compact: Room::of(window).is_compact(),
            is_short: is_short(window),
            is_unfolded,
        }
    }

    /// The first where there is room, the second in a low window, and the third above the steps and files.
    fn pick<T>(self, folded: T, short: T, unfolded: T) -> T {
        match (self.is_unfolded, self.is_short) {
            (true, _) => unfolded,
            (false, true) => short,
            (false, false) => folded,
        }
    }

    /// One of the buttons under how far it is.
    fn button(self, button: Button) -> Button {
        let height = if self.is_unfolded { 30. } else { 34. };
        match self.is_narrow {
            true => button.small(),
            false => button.in_row(),
        }
        .tall(height)
    }
}

type Cx<'a> = Context<'a, Downloads>;

fn ask(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |drawer, _, _, cx| drawer.act(act.clone(), cx))
}

/// The one that is looked at: the one that was asked for, or the first that moves. Music has nobody waiting for it, and comes
/// after a pack that is through and can be played.
fn looked_at<'d>(downloads: &'d [Download], chosen: Option<&SharedString>) -> Option<&'d Download> {
    let asked = chosen.and_then(|id| downloads.iter().find(|download| download.id == *id));
    let awaited = || downloads.iter().filter(|one| one.what != What::Music);
    let moves = || awaited().find(|download| !chip::rests(download));
    let open = || awaited().find(|download| !download.is_done());
    asked
        .or_else(moves)
        .or_else(open)
        .or_else(|| awaited().next())
        .or_else(|| downloads.first())
}

impl Downloads {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut watch = vec![
            cx.observe_in(&desk, window, |drawer, desk, window, cx| {
                if drawer.is_open && desk.read(cx).downloads().is_empty() {
                    drawer.close(window, cx);
                }
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        if let Some(shell) = shell.upgrade() {
            watch.push(cx.observe(&shell, |drawer, shell, cx| {
                let is_open = shell.read(cx).shows_downloads();
                if std::mem::replace(&mut drawer.is_open, is_open) != is_open {
                    drawer.has_turned(cx);
                }
            }));
        }
        Self {
            desk,
            shell,
            scroll: ScrollHandle::new(),
            is_open: false,
            chosen: None,
            list: None,
            opened: Vec::new(),
            _watch: watch,
        }
    }

    /// While it is open the same one is looked at, also when it is through. What was through leaves the list with it.
    fn has_turned(&mut self, cx: &mut Context<Self>) {
        let downloads = self.desk.read(cx).downloads();
        if self.is_open {
            self.chosen = looked_at(&downloads, None).map(|download| download.id.clone());
        } else {
            (self.chosen, self.list) = (None, None);
            for download in downloads.iter().filter(|download| download.is_done()) {
                self.act(Act::Cancel(download.id.clone()), cx);
            }
        }
        cx.notify();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn choose(&mut self, id: SharedString, cx: &mut Context<Self>) {
        (self.chosen, self.list) = (Some(id), None);
        cx.notify();
    }

    fn list(&mut self, list: List, cx: &mut Context<Self>) {
        self.list = Some(list);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.show_downloads(false, window, cx))
            .ok();
    }

    /// Everything moru has goes into the folder that is picked, and this one with it. How far that is stands in the settings.
    fn pick_folder(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (shell, window) = (self.shell.clone(), window.window_handle());
        Pick::Folder.then(&self.shell, cx, move |drawer: &mut Self, folder, cx| {
            drawer.act(Act::ChangeFolder(folder), cx);
            cx.defer(move |cx| {
                let show = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                    shell.go(Place::Settings(Section::Files), window, cx)
                };
                window
                    .update(cx, |_, window, cx| {
                        shell.update(cx, |shell, cx| show(shell, window, cx)).ok()
                    })
                    .ok();
            });
        });
    }

    /// Goes to where a file is, and remembers that, as the next one is what there is to do then.
    fn open_page(&mut self, id: &SharedString, file: &SharedString, cx: &mut Context<Self>) {
        self.opened.push((id.clone(), file.clone()));
        self.act(Act::OpenPage(id.clone(), file.clone()), cx);
        cx.notify();
    }

    /// Asks once more before a game that was given up and doesn't close goes with everything in it. Once it is loaded it isn't here
    /// any more, and the question goes with it: the pack's own page has it then.
    fn ask_to_force(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let (drawer, of) = (cx.entity(), id.clone());
        let stop = move |cx: &mut App| {
            drawer.update(cx, |drawer, cx| drawer.act(Act::ForceStop(id), cx));
        };
        let stays = move |desk: &Desk<dyn Source>| {
            let downloads = desk.downloads();
            downloads.iter().any(|one| one.id == of && one.stays())
        };
        ask_by_force(&self.desk, stays, stop, &self.shell, window, cx);
    }

    /// Asks once more before what has come already is thrown away, as it is of a pack.
    fn ask_to_stop(&mut self, download: &Download, window: &mut Window, cx: &mut Context<Self>) {
        if download.what != What::Pack {
            return self.act(Act::Cancel(download.id.clone()), cx);
        }
        let (drawer, shell) = (cx.entity(), self.shell.clone());
        let (id, name) = (download.id.clone(), download.name.clone());
        let question = asking(cx, move |_, cx| {
            let away = {
                let shell = shell.clone();
                move |window: &mut Window, cx: &mut App| {
                    shell
                        .update(cx, |shell, cx| shell.ask(None, window, cx))
                        .ok();
                }
            };
            let (keep, close) = (away.clone(), away.clone());
            let (drawer, id) = (drawer.clone(), id.clone());
            let stop = button("stop", words::STOP.say(cx)).on_click(move |_, window, cx| {
                away(window, cx);
                drawer.update(cx, |drawer, cx| drawer.act(Act::Cancel(id.clone()), cx));
            });
            let keep = button("keep", words::KEEP.say(cx))
                .primary()
                .on_click(move |_, window, cx| keep(window, cx));
            dialog("stop-fetching", words::STOP_ASK.say(cx))
                .says(name.clone())
                .answer(stop)
                .answer(keep)
                .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                    close(window, cx)
                })
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    }
}

impl Render for Downloads {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let desk = self.desk.read(cx);
        let (downloads, is_detailed) = (desk.downloads(), desk.is_detailed());
        let looked = looked_at(&downloads, self.chosen.as_ref());
        let is_unfolded = is_detailed && looked.is_some_and(Download::has_details);
        let fit = Fit::of(window, is_unfolded);
        let whole = looked.map(|download| summary(download, &self.opened, fit, cx));
        let inside = looked
            .filter(|_| is_unfolded)
            .map(|download| details(download, self.list, fit, window, cx));
        let others = downloads
            .iter()
            .filter(|download| looked.is_none_or(|looked| looked.id != download.id));
        let others: Vec<_> = others.map(|download| row(download, window, cx)).collect();
        let head = looked.map(|looked| head(&downloads, looked, fit, cx));
        let all = div()
            .flex()
            .flex_col()
            .pr(px(BAR))
            .children(whole)
            .children(inside)
            .children(others);
        let shell = self.shell.upgrade();
        let is_beside = shell.is_some_and(|shell| shell.read(cx).has_downloads_beside());
        drawer("downloads-drawer", fit.width, self.is_open)
            .raised()
            .beside(is_beside)
            .on_close(cx.listener(|drawer, _, window, cx| drawer.close(window, cx)))
            .children(head)
            .child(
                div()
                    .id("dropped")
                    .flex_1()
                    .min_h_0()
                    .on_drop(cx.listener(|drawer, paths: &ExternalPaths, window, cx| {
                        let files = paths.paths().to_vec();
                        drawer
                            .shell
                            .update(cx, |shell, cx| shell.import(files, window, cx))
                            .ok();
                    }))
                    .child(scroll("list", &self.scroll).child(all)),
            )
    }
}

fn head(
    downloads: &[Download],
    looked: &Download,
    fit: Fit,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let are_several = downloads.len() > 1;
    let title = match (looked.is_start(), downloads.iter().any(Download::is_start)) {
        (_, true) if are_several => words::IN_PROGRESS,
        (true, _) => words::LAUNCH,
        (false, _) => words::DOWNLOADS,
    };
    let could = |is: fn(&State) -> bool| {
        let mut all = downloads.iter().filter(|download| !download.is_start());
        are_several && all.any(|download| is(&download.state))
    };
    let goes = |state: &State| {
        matches!(
            state,
            State::Active | State::Offline { .. } | State::ByHand(_)
        )
    };
    let all = if could(goes) {
        Some((words::PAUSE_ALL, Icon::Pause, Act::PauseAll))
    } else {
        could(|state| matches!(state, State::Paused)).then_some((
            words::RESUME_ALL,
            Icon::Play,
            Act::ResumeAll,
        ))
    };
    let all = all.map(|(word, mark, act)| {
        button("all", word.say(cx))
            .link()
            .icon(mark)
            .on_click(ask(act, cx))
    });
    let close = icon_button("close-downloads", Icon::X, common::CLOSE.say(cx))
        .on_click(cx.listener(|drawer, _, window, cx| drawer.close(window, cx)));
    let p = cx.colors();
    let style = Type {
        tracking: -0.025,
        tabular: true,
        ..Type::of(16., 640, 22.)
    };
    let count = text(downloads.len().to_string()).style(style).size(14.);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .h(px(fit.pick(48., 42., 42.)))
        .pl(px(20.))
        .pr(px(16.))
        .border_b_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(9.))
                .child(text(title.say(cx)).style(style).color(p.fg))
                .child(count.color(p.fg_muted)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(all)
                .child(close),
        )
}

/// One that isn't looked at, in a line.
fn row(download: &Download, window: &mut Window, cx: &mut Cx) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("row-{}", download.id));
    let touch = Touch::on(id.clone(), window, cx);
    let says = words::in_short(download, cx);
    let which = download.id.clone();
    let p = cx.colors();
    pressable(id, format!("{}, {says}", download.name), &touch, cx)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .min_h(px(41.))
        .px(px(18.))
        .py(px(9.))
        .border_t_1()
        .border_color(p.line)
        .bg(touch.shade(clear(), p.surface_2))
        .child(icon(Icon::ChevronRight, 16., p.fg))
        .child(
            div().flex_1().min_w_0().child(
                text(download.name.clone())
                    .style(Type::of(14., 570, 22.))
                    .ellipsis()
                    .color(p.fg),
            ),
        )
        .child(
            div().flex_none().child(
                text(says)
                    .style(Type::SMALL)
                    .medium()
                    .tabular()
                    .color(p.fg_muted),
            ),
        )
        .children(touch.ring_inside(0., cx))
        .on_click(cx.listener(move |drawer, _, _, cx| drawer.choose(which.clone(), cx)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    #[test]
    fn the_first_that_moves_is_looked_at_until_another_is_asked_for() {
        let mut sample = Sample::default();
        let id = |sample: &Sample, chosen: Option<&str>| {
            let chosen = chosen.map(|id| SharedString::from(id.to_owned()));
            let downloads = sample.downloads();
            looked_at(&downloads, chosen.as_ref()).map(|download| download.id.to_string())
        };
        assert_eq!(id(&sample, None).as_deref(), Some("prominence"));
        assert_eq!(
            id(&sample, Some("cobbleverse")).as_deref(),
            Some("cobbleverse")
        );
        assert_eq!(id(&sample, Some("gone")).as_deref(), Some("prominence"));
        // Also one that is through, as long as there is nothing else.
        sample.show("done");
        assert_eq!(id(&sample, None).as_deref(), Some("prominence"));
        sample.show("music");
        assert_eq!(id(&sample, None).as_deref(), Some("prominence"));
        sample.act(Act::Cancel("prominence".into()));
        assert_eq!(id(&sample, None).as_deref(), Some("music"));
    }
}
