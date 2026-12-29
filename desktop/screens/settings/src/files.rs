//! 「파일과 받기」: where the packs are and what they take, those of other launchers, and how fast files come.

use gpui::{
    App, ClickEvent, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
    relative,
};
use moru_frame::{AmongSettings, Pick, Word, ago, words as common};
use moru_ui::{
    Colors, Icon, Mood, Room as Space, Setting, Text, Type, asking, button, dialog, icon_button,
    one_of, setting, settings, text, trouble,
};

use crate::{
    Cx, Settings, ask,
    data::{Act, Elsewhere, Files, Room, Thing, Thrown, Trash},
    parts::{path, small},
    with, words,
};

/// So many of the things that were thrown away are there without being asked for.
const FEW: usize = 5;

impl Settings {
    pub(crate) fn files(&self, files: &Files, window: &Window, cx: &mut Cx) -> AmongSettings {
        let coming = vec![
            limit("speed", &SPEED, files.limits.speed, cx),
            limit("at-once", &AT_ONCE, files.limits.at_once, cx),
        ];
        let trash = self.trash(files.trash.as_ref(), window, cx);
        let mut folders = vec![folder(files, cx), spare(files, cx)];
        if let Some(translations) = &files.translations {
            folders.push(
                setting(words::TRANSLATION_DATA.say(cx))
                    .what_for(translations.clone())
                    .control(
                        small("open-translations", words::OPEN.say(cx))
                            .icon(Icon::Folder)
                            .on_click(ask(Act::OpenTranslations, cx)),
                    ),
            );
        }
        self.part(words::FILES.say(cx), words::AT_ONCE_KEPT.say(cx))
            .child(settings(folders))
            .child(settings(vec![trash]))
            .child(settings(vec![launchers(files, window, cx)]))
            .child(settings(coming))
    }

    /// What was thrown away, one by one, to be had back. Its place is there before anybody has looked.
    fn trash(&self, trash: Option<&Trash>, window: &Window, cx: &mut Cx) -> Setting {
        let row = setting(words::TRASH.say(cx));
        if trash.is_some_and(Trash::is_empty) {
            return row.what_for(words::NOTHING_THROWN.say(cx));
        }
        let row = row.what_for(words::TRASH_FOR.say(cx));
        let Some(trash) = trash else { return row };
        let ask = cx.listener(|screen: &mut Settings, _, window, cx| {
            screen.ask_to_empty(window, cx);
        });
        let empty = small("empty-trash", words::empty(trash.bytes(), cx)).tabular();
        let row = row.control(match trash.is_emptying {
            true => empty.busy(true).disabled(true),
            false => empty.on_click(ask),
        });
        let shown = match self.shows_all_thrown {
            true => trash.things.len(),
            false => FEW,
        };
        let things = trash.things.iter().take(shown);
        let row = things.fold(row, |row, one| row.line(thrown(one, trash, window, cx)));
        let row = match trash.things.len() > FEW {
            true => {
                let turn = cx.listener(|screen: &mut Settings, _: &ClickEvent, _, cx| {
                    screen.shows_all_thrown = !screen.shows_all_thrown;
                    cx.notify();
                });
                let words = match self.shows_all_thrown {
                    true => common::LESS.say(cx),
                    false => words::all_thrown(trash.things.len(), cx),
                };
                let turn = button("all-thrown", words).link().on_click(turn);
                row.line(div().flex().justify_center().child(turn))
            }
            false => row,
        };
        match trash.files.0 {
            0 => row,
            count => {
                let words = text(words::files_too(count, cx)).style(Type::of(14., 430, 20.));
                row.line(words.wrap().color(cx.colors().fg_2))
            }
        }
    }

    /// Says what goes for good, and that nothing brings it back.
    pub(crate) fn ask_to_empty(&mut self, window: &mut Window, cx: &mut Cx) {
        let known = self.known(cx);
        let Some(trash) = &known.files.trash else {
            return;
        };
        let (what, screen, of) = (trash.count(), cx.weak_entity(), self.shell.clone());
        let question = asking(cx, move |_, cx| {
            let shut = {
                let shell = of.clone();
                move |window: &mut Window, cx: &mut App| {
                    shell
                        .update(cx, |shell, cx| shell.ask(None, window, cx))
                        .ok();
                }
            };
            let (leave, keep, gone, screen) = (shut.clone(), shut.clone(), shut, screen.clone());
            let empty = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                gone(window, cx);
                let empty = |screen: &mut Settings, cx: &mut Cx| screen.act(Act::EmptyTrash, cx);
                screen.update(cx, empty).ok();
            };
            let close = common::CLOSE.say(cx);
            dialog("empty-trash-window", words::REALLY_EMPTY.say(cx))
                .says(words::goes_for_good(what, cx))
                .answer(
                    button("empty", words::EMPTY.say(cx))
                        .danger()
                        .icon(Icon::Trash)
                        .on_click(empty),
                )
                .answer(
                    button("keep", close.clone())
                        .first()
                        .on_click(move |_, window, cx| keep(window, cx)),
                )
                .on_close(close, move |_, window, cx| leave(window, cx))
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    }
}

/// One of the things that were thrown away.
fn thrown(one: &Thrown, trash: &Trash, window: &Window, cx: &Cx) -> impl IntoElement + use<> {
    let is_compact = Space::of(window).is_compact();
    let (wide, when, size, end, gap, letters) = match is_compact {
        true => (1.1, 74., 63., 120., 8., 13.),
        false => (1.25, 88., 72., 165., 12., 14.),
    };
    let p = cx.colors();
    let shared = |share: f32, words: Text| {
        let words = match is_compact {
            true => words.wrap(),
            false => words.ellipsis(),
        };
        div()
            .flex_grow(share)
            .flex_shrink(1.)
            .flex_basis(px(0.))
            .min_w_0()
            .child(words)
    };
    let fixed = |width: f32| div().flex().flex_none().w(px(width));
    let said = |words: SharedString| {
        let words = text(words).style(Type::of(letters, 430, 20.));
        words.tabular().color(p.fg_2)
    };
    let name = words::thrown(one, cx);
    let can = !matches!(&one.what, Thing::World { is_pack_here, .. } if !is_pack_here);
    let back = match can {
        true => {
            let id = SharedString::from(format!("back-{}", one.id));
            let words = words::BRING_BACK.say(cx);
            button(id, words.clone())
                .link()
                .icon(Icon::Undo)
                .named(format!("{words}: {name}"))
                .disabled(trash.is_emptying)
                .on_click(ask(Act::BringBack(one.id.clone()), cx))
                .into_any_element()
        }
        false => text(words::PACK_FIRST.say(cx))
            .style(Type::of(13., 430, 18.))
            .wrap()
            .end()
            .color(p.fg_muted)
            .into_any_element(),
    };
    let called = text(name).style(Type::of(letters, 560, 20.));
    div()
        .flex()
        .items_center()
        .gap(px(gap))
        .child(shared(wide, called.color(p.fg)))
        .child(shared(1., said(words::thing(&one.what, cx))))
        .child(fixed(when).child(said(ago(one.ago, cx))))
        .child(
            fixed(size)
                .justify_end()
                .child(said(words::size(one.bytes))),
        )
        .child(fixed(end).justify_end().child(back))
}

fn folder(files: &Files, cx: &mut Cx) -> Setting {
    let to = cx.listener(|screen: &mut Settings, _: &ClickEvent, _, cx| {
        let shell = screen.shell.clone();
        Pick::Folder.then(&shell, cx, |screen: &mut Settings, folder, cx| {
            screen.act(Act::MoveFolder(folder), cx)
        });
    });
    let buttons = div()
        .flex()
        .gap(px(8.))
        .child(
            small("open-folder", words::OPEN.say(cx))
                .icon(Icon::Folder)
                .on_click(ask(Act::OpenFolder, cx)),
        )
        .child(small("move-folder", words::MOVE.say(cx)).on_click(to));
    let taken = div()
        .flex()
        .flex_col()
        .mt(px(1.))
        .pb(px(5.))
        .child(path(&files.folder, false))
        .child(room(files, cx));
    let row = setting(words::FOLDER.say(cx))
        .what_for(words::FOLDER_FOR.say(cx))
        .control(buttons)
        .below(taken);
    if files.is_locked {
        let why = trouble(Mood::Danger, words::LOCKED.say(cx), None, cx);
        return row.mood(Mood::Danger).below(why);
    }
    match &files.not_moved {
        Some(why) => row
            .mood(Mood::Warn)
            .below(trouble(Mood::Warn, why.say(cx), None, cx)),
        None => row,
    }
}

/// What takes how much of the disk, beside what is free.
fn room(files: &Files, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let small = |words: SharedString| {
        text(words)
            .style(Type::of(13., 450, 20.))
            .tabular()
            .color(p.fg_2)
    };
    let bar = div()
        .flex()
        .h(px(8.))
        .mt(px(10.))
        .mb(px(7.))
        .rounded_full()
        .bg(p.bg_deep);
    let line = div().flex().justify_between().gap(px(16.));
    let Some(room) = files.room else {
        let line = line.child(small(words::COUNTING.say(cx)));
        return div().child(bar).child(line);
    };
    let Room {
        packs,
        shared,
        free,
        ..
    } = room;
    let all = (packs + shared + free).max(1) as f32;
    let stretch = |bytes: u64, color: Hsla| {
        div()
            .h_full()
            .w(relative(bytes as f32 / all))
            // However little it is, it can be seen.
            .min_w(px(if bytes == 0 { 0. } else { 3. }))
            .bg(color)
    };
    let bar = bar
        .child(stretch(packs, p.sage).rounded_l_full())
        .child(stretch(shared, p.cream).rounded_r_full());
    let line = line
        .child(small(words::uses(packs, shared, cx)))
        .child(small(words::free(free, cx)));
    div().child(bar).child(line)
}

fn spare(files: &Files, cx: &Cx) -> Setting {
    let row = setting(words::SPARE.say(cx)).what_for(common::ONLY_UNUSED.say(cx));
    let Some(Room { spare, .. }) = files.room else {
        return row;
    };
    if files.is_freeing {
        let clear = small("free-up", words::FREEING.say(cx));
        return row.control(clear.busy(true).disabled(true));
    }
    // Less than a megabyte is as good as nothing.
    if spare < 1 << 20 {
        let nothing = text(words::NOTHING_TO_FREE.say(cx)).style(Type::of(14., 430, 20.));
        return row.control(nothing.color(cx.colors().fg_muted));
    }
    let clear = small("free-up", words::free_up(spare, cx)).tabular();
    row.control(clear.on_click(ask(Act::FreeUp, cx)))
}

fn launchers(files: &Files, window: &Window, cx: &mut Cx) -> Setting {
    let add = cx.listener(|screen: &mut Settings, _: &ClickEvent, _, cx| {
        let shell = screen.shell.clone();
        Pick::Folder.then(&shell, cx, |screen: &mut Settings, folder, cx| {
            screen.act(Act::LookIn(folder), cx)
        });
    });
    let row = setting(words::LAUNCHERS.say(cx)).control(
        small("add-folder", words::ADD_FOLDER.say(cx))
            .icon(Icon::Plus)
            .on_click(add),
    );
    if files.launchers.is_empty() {
        let none = text(words::NO_LAUNCHERS.say(cx)).style(Type::of(14., 430, 20.));
        return row.line(none.color(cx.colors().fg_muted));
    }
    let all = files.launchers.iter().enumerate();
    all.fold(row, |row, (ix, there)| {
        row.line(launcher(ix, there, window, cx))
    })
}

fn launcher(ix: usize, there: &Elsewhere, window: &Window, cx: &Cx) -> impl IntoElement + use<> {
    let (name, count, gap) = match Space::of(window).is_compact() {
        true => (120., 24., 11.),
        false => (144., 28., 18.),
    };
    let called = match there.name.is_empty() {
        true => words::FOLDER_ADDED.say(cx),
        false => there.name.clone(),
    };
    let forget = there.pointed_out.clone().map(|folder| {
        icon_button(("forget-folder", ix), Icon::X, words::FORGET.say(cx))
            .small()
            .on_click(ask(Act::ForgetFolder(folder), cx))
    });
    let open = button(("open-there", ix), words::OPEN.say(cx))
        .link()
        .on_click(ask(Act::OpenThere(there.folder.clone()), cx));
    div()
        .flex()
        .items_center()
        .gap(px(gap))
        .child(
            div()
                .w(px(name))
                .flex_none()
                .child(text(called).style(Type::of(14., 560, 22.)).ellipsis()),
        )
        .child(
            div().w(px(count)).flex_none().child(
                text(there.packs.to_string())
                    .style(Type::of(15., 400, 22.))
                    .tabular(),
            ),
        )
        .child(div().flex_1().min_w_0().child(path(&there.folder, true)))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(open)
                .children(forget),
        )
}

/// What a limit can be set to.
struct Limit {
    title: Word,
    what_for: Word,
    none: Word,
    numbers: &'static [u32],
    say: fn(u32, &App) -> SharedString,
    act: fn(Option<u32>) -> Act,
}

const SPEED: Limit = Limit {
    title: words::SPEED,
    what_for: words::SPEED_FOR,
    none: words::NO_LIMIT,
    // The first one is for whose whole line is no more than the second.
    numbers: &[3, 10],
    say: words::speed,
    act: Act::SetSpeed,
};

const AT_ONCE: Limit = Limit {
    title: words::AT_ONCE,
    what_for: words::AT_ONCE_FOR,
    none: words::AUTOMATIC,
    numbers: &[16],
    say: words::at_once,
    act: Act::SetAtOnce,
};

fn limit(id: &'static str, limit: &'static Limit, now: Option<u32>, cx: &Cx) -> Setting {
    let mut choices = vec![(None, limit.none.say(cx))];
    let numbers = limit.numbers.iter().copied();
    // A number that was set some other way is shown as well.
    let other = now.filter(|now| !limit.numbers.contains(now));
    let numbers = numbers.chain(other);
    choices.extend(numbers.map(|number| (Some(number), (limit.say)(number, cx))));
    setting(limit.title.say(cx))
        .what_for(limit.what_for.say(cx))
        .control(one_of(id, choices, now, with(limit.act, cx), cx))
}
