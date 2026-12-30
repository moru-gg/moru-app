//! The backups of a world: the drawer in which one picks what it goes back to, the question before a world of another version of the
//! game does, and the small window that says how far it is.

use gpui::{
    AnyElement, App, Div, Entity, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Shell, Word, words as common};
use moru_ui::{
    Colors, Dialog, Icon, Touch, Type, asking, button, clear, dialog, icon, is_short, line_icon,
    plate, pressable, progress, text, waits,
};

use crate::{
    PackScreen,
    data::{Act, Backup, Game, Opens, Pack, Source, WorldWork},
    drawers::Drawer,
    safety, words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

impl PackScreen {
    pub fn open_backups(&mut self, world: SharedString, cx: &mut Cx) {
        self.act(Act::LookAtBackups(world), cx);
        self.open_drawer(Drawer::Backups, cx);
    }

    /// Goes back to it at once, unless the game will do something to the world when it is opened.
    pub fn pick_backup(&mut self, backup: &Backup, window: &mut Window, cx: &mut Cx) {
        match backup.was.as_ref().map(|was| was.opens) {
            None | Some(Opens::AsItIs) => self.restore(backup.id.clone(), cx),
            Some(Opens::Upgraded | Opens::MayBreak) => self.ask_to_restore(backup, window, cx),
        }
    }

    fn restore(&mut self, backup: SharedString, cx: &mut Cx) {
        self.close_drawer(cx);
        self.act(Act::Restore(backup), cx);
    }

    fn ask_to_restore(&mut self, backup: &Backup, window: &mut Window, cx: &mut Cx) {
        let (screen, shell, backup) = (cx.entity(), self.shell.clone(), backup.clone());
        let question = asking(cx, move |_, cx| {
            let shell = shell.clone();
            let away = move |window: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |shell, cx| shell.ask(None, window, cx))
                    .ok();
            };
            let (id, screen) = (backup.id.clone(), screen.clone());
            let pack = screen.read(cx).desk.read(cx).pack(&screen.read(cx).id);
            let (keep, close, name) = (away.clone(), away.clone(), common::CLOSE.say(cx));
            let restore = button("restore", words::RESTORE.say(cx))
                .primary()
                .icon(Icon::Undo)
                .on_click(move |_, window, cx| {
                    away(window, cx);
                    screen.update(cx, |screen, cx| screen.restore(id.clone(), cx));
                });
            let keep = button("keep", name.clone())
                .first()
                .on_click(move |_, window, cx| keep(window, cx));
            let was = backup.was.as_ref();
            let saved_in = was.and_then(|was| was.game.as_ref());
            let warning = was.and_then(|was| words::opening(was.opens, &pack.minecraft, cx));
            let all = pack
                .backups
                .as_ref()
                .and_then(|backups| backups.all.as_deref());
            let question = dialog("old-backup", words::restore_from(&backup.made, cx));
            let saved_in = saved_in.map(|version| safety::said(words::saved_in(version, cx)));
            let above = if saved_in.is_some() { 7. } else { 0. };
            let p = cx.colors();
            let kept = now(all.unwrap_or_default()).say(cx);
            let kept = remark(Icon::Info, kept, Type::of(14., 400, 22.), p.fg_muted, cx);
            let warning = warning.map(|words| {
                let warning = remark(Icon::Alert, words, Type::BODY, p.fg_2, cx);
                warning.mt(px(above))
            });
            question
                .laid_out()
                .children(saved_in)
                .children(warning)
                .child(kept.mt(px(16.)))
                .answer(keep)
                .answer(restore)
                .on_close(name, move |_, window, cx| close(window, cx))
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    }
}

/// Says what is being done to the worlds over everything else, as nobody may go into them meanwhile. `is_shown`: whether that is
/// so already.
pub(crate) fn show_work(
    is_shown: &mut bool,
    desk: &Entity<Desk<dyn Source>>,
    shell: &WeakEntity<Shell>,
    id: &SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let is_on = matches!(
        desk.read(cx).pack(id).world_work,
        WorldWork::BackingUp { .. } | WorldWork::Restoring { .. }
    );
    if std::mem::replace(is_shown, is_on) == is_on {
        return;
    }
    let view = is_on.then(|| {
        let (desk, id) = (desk.clone(), id.clone());
        let view = asking(cx, move |_, cx| {
            let pack = desk.read(cx).pack(&id);
            let (desk, id) = (desk.clone(), id.clone());
            let stop = move |cx: &mut App| {
                desk.update(cx, |desk, cx| {
                    desk.act(cx, |source| source.act(&id, Act::StopBackup))
                })
            };
            working(&pack.world_work, stop, cx)
        });
        view.into()
    });
    shell
        .update(cx, |shell, cx| shell.ask(view, window, cx))
        .ok();
}

/// How far it is. Worlds that go back are half there for a moment, so nothing stops that.
fn working(work: &WorldWork, stop: impl Fn(&mut App) + Clone + 'static, cx: &App) -> Dialog {
    let p = cx.colors();
    let window = |title: Word| dialog("world-work", title.say(cx));
    let names = |worlds: &[SharedString]| safety::names(worlds.iter(), cx);
    match work {
        WorldWork::BackingUp {
            worlds,
            done_mb,
            total_mb,
        } => {
            let done = *done_mb as f32 / (*total_mb).max(1) as f32;
            let far = text(words::backed_up_so_far(*done_mb, *total_mb, cx));
            let far = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .mt(px(12.))
                .child(far.style(Type::BODY).tabular())
                .child(progress(done, p.sage, cx).h(px(7.)));
            let escape = stop.clone();
            window(words::backs_up(worlds.len()))
                .says(names(worlds))
                .child(far)
                .answer(
                    button("stop-backup", common::CANCEL.say(cx))
                        .on_click(move |_, _, cx| stop(cx)),
                )
                .on_escape(move |_, _, cx| escape(cx))
        }
        WorldWork::Restoring { worlds, made } => {
            let made = text(made.clone()).style(Type::BODY).tabular();
            let made = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(made)
                .child(waits("restoring"));
            window(words::go_back(worlds.len()))
                .says(names(worlds))
                .child(made)
        }
        // It is through, and this goes with the next frame.
        WorldWork::None | WorldWork::NotAWorld { .. } => window(words::go_back(1)),
    }
}

/// How many backups a world has, which leads to them.
pub fn link(
    world: SharedString,
    count: u32,
    letters: f32,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let id = SharedString::from(format!("backups-{world}"));
    let touch = Touch::on(id.clone(), window, cx);
    let p = cx.colors();
    let count = words::backups(count, cx);
    let name = format!("{}: {count}", words::RESTORE_BACKUP.say(cx));
    pressable(id, name, &touch, cx)
        .relative()
        .flex_none()
        .px(px(6.))
        .py(px(4.))
        .my(px(-4.))
        .ml(px(6.))
        .rounded(px(5.))
        .bg(touch.shade(clear(), p.sage_soft))
        .child(
            text(count)
                .style(Type::of(letters, 580, 15.))
                .tabular()
                .color(p.sage),
        )
        .children(touch.ring(5., cx))
        .on_click(cx.listener(move |screen, _, _, cx| {
            // Around it lies what leads into the world.
            cx.stop_propagation();
            screen.open_backups(world.clone(), cx)
        }))
        .into_any_element()
}

/// The drawer: its title, whose they are, all of them, and what there is to do at its foot.
pub fn beside(
    pack: &Pack,
    window: &mut Window,
    cx: &mut Cx,
) -> (Word, SharedString, AnyElement, Option<AnyElement>) {
    let Some(backups) = &pack.backups else {
        let nothing = div().into_any_element();
        return (
            words::RESTORE_BACKUP,
            SharedString::default(),
            nothing,
            None,
        );
    };
    let world = pack.worlds.iter().find(|world| world.id == backups.world);
    let name = world.map(|world| world.name.clone()).unwrap_or_default();
    // The page knows how many there are before they have been read.
    let count = match &backups.all {
        Some(all) => all.len(),
        None => world.map_or(0, |world| world.backups as usize),
    };
    // Nobody else may touch the worlds of a game that is on.
    let is_played = matches!(
        pack.game,
        Game::Starting(_) | Game::Running { .. } | Game::Opening
    );
    let inside = match &backups.all {
        Some(all) => list(all, &pack.minecraft, is_played, window, cx),
        None => div()
            .flex()
            .justify_center()
            .py(px(48.))
            .child(waits("reading-backups")),
    };
    let foot = match is_played {
        true => button("close-backups", common::CLOSE.say(cx))
            .on_click(cx.listener(|screen, _, _, cx| screen.close_drawer(cx))),
        false => {
            let world = backups.world.clone();
            let back_up = button("back-up", words::BACK_UP.say(cx))
                .icon(Icon::Plus)
                .on_click(cx.listener(move |screen, _, _, cx| {
                    screen.close_drawer(cx);
                    screen.act(Act::BackUp(world.clone()), cx);
                }));
            if count == 0 {
                back_up.primary()
            } else {
                back_up
            }
        }
    };
    let title = match count {
        0 => words::RESTORE_BACKUP,
        _ => words::WHICH_BACKUP,
    };
    (
        title,
        name,
        inside.into_any_element(),
        Some(foot.into_any_element()),
    )
}

/// What happens to the world as it is now.
fn now(all: &[Backup]) -> Word {
    match all.iter().any(|backup| backup.is_now) {
        true => words::IS_BACKED_UP,
        false => words::BACKS_UP_FIRST,
    }
}

fn remark(mark: Icon, words: SharedString, style: Type, color: Hsla, cx: &App) -> Div {
    let words = text(words).style(style).wrap().color(color);
    let color = match mark {
        Icon::Alert => cx.colors().warn,
        _ => color,
    };
    div()
        .flex()
        .gap(px(9.))
        .child(line_icon(mark, 17., color, style))
        .child(div().flex_1().min_w_0().child(words))
}

fn list(all: &[Backup], version: &str, is_played: bool, window: &mut Window, cx: &mut Cx) -> Div {
    let p = cx.colors();
    let first = if is_played {
        let words = common::QUIT_TO_BACK_UP.say(cx);
        remark(Icon::Alert, words, Type::BODY, p.fg, cx)
    } else if all.is_empty() {
        let words = text(words::NO_BACKUP_YET.say(cx)).style(Type::BODY);
        div().child(words.wrap().color(p.fg))
    } else {
        remark(Icon::Info, now(all).say(cx), Type::BODY, p.fg, cx)
    };
    let rows = all.iter().enumerate().map(|(ix, backup)| {
        let is_last = ix + 1 == all.len();
        row(backup, version, is_played, window, cx)
            .when(ix > 0, |row| row.border_t_1().border_color(p.line))
            .when(ix == 0, |row| row.rounded_t(px(9.)))
            .when(is_last, |row| row.rounded_b(px(9.)))
    });
    let rows: Vec<_> = rows.collect();
    let list = div().child(first.mt(px(7.)));
    list.when(!rows.is_empty(), |list| {
        let plate = plate(cx).border_color(p.line).mt(px(16.));
        list.child(plate.flex().flex_col().children(rows))
    })
}

/// One press on it is enough. One that brings nothing back, or nothing new, can only be read.
fn row(
    backup: &Backup,
    version: &str,
    is_played: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> Stateful<Div> {
    let id = backup.id.clone();
    let touch = Touch::on(id.clone(), window, cx);
    let (above, sides) = match is_short(window) {
        true => (10., 12.),
        false => (15., 14.),
    };
    let p = cx.colors();
    let small = Type::of(13., 450, 20.);
    let warning = match &backup.was {
        Some(was) => words::opening(was.opens, version, cx),
        None => Some(words::UNREADABLE_BACKUP.say(cx)),
    };
    let leads = backup.was.is_some() && !backup.is_now && !is_played;
    let end = if backup.is_now {
        let words = text(words::CURRENT_WORLD.say(cx)).style(small);
        Some(div().flex_none().child(words.color(p.ok)))
    } else {
        leads.then(|| {
            let words = text(words::RESTORE.say(cx)).style(Type::of(14., 600, 20.));
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(words.color(p.sage))
                .child(icon(Icon::Undo, 16., p.sage))
        })
    };
    let made = text(backup.made.clone()).style(Type::of(16., 640, 22.));
    let about = text(words::about_backup(backup, cx)).style(small);
    let about = div()
        .flex_1()
        .min_w_0()
        .child(made.tabular().color(p.fg))
        .child(div().mt(px(3.)).child(about.wrap().color(p.fg_2)));
    let row =
        match leads {
            true => {
                let picked = backup.clone();
                let name = format!("{}: {}", words::RESTORE.say(cx), backup.made);
                pressable(id, name, &touch, cx)
                    .relative()
                    .bg(touch.shade(clear(), p.surface_2))
                    .on_click(cx.listener(move |screen, _, window, cx| {
                        screen.pick_backup(&picked, window, cx)
                    }))
            }
            false => div().id(id),
        };
    row.w_full()
        .px(px(sides))
        .py(px(above))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(about)
                .children(end),
        )
        .children(warning.map(|words| {
            let words = text(words).style(small).wrap().color(p.warn);
            div().mt(px(6.)).child(words)
        }))
        .children(leads.then(|| touch.ring_inside(9., cx)).flatten())
}
