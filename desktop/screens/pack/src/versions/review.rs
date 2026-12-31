//! 「바꾸기 전 확인」: what going to a version would change, before anything is done.

use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{Far, NoCurseForge, words as common};
use moru_ui::{
    Colors, Icon, Mood, Type, button, fact, line_icon, mix, notice, page_button, pill, plate,
    progress, spinner, text,
};

use super::{
    VersionsScreen, change_to,
    data::{Fate, Plan, Setting, Settled, State, Version},
    down::{beside_it, files},
    is_compact,
    parts::{
        Cx, beside, calm, cancel, does, fold, from_to, group, head, line, stack, strip,
        translation, uncounted,
    },
    words,
};
use crate::data::{Act, Pack};

/// While something is being found out.
pub fn looking(what: moru_frame::Word, cx: &mut Cx) -> AnyElement {
    let p = cx.colors();
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .py(px(64.))
        .child(spinner(16., p.fg_subtle, cx))
        .child(text(what.say(cx)).style(Type::SMALL).color(p.fg_muted))
        .into_any_element()
}

/// Before it is known what going to a version would change: from which one to which, and how far the files are that say it.
pub fn not_yet(
    pack: &Pack,
    to: &SharedString,
    version: Option<&Version>,
    far: &Far,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let p = cx.colors();
    let versions = from_to(&pack.version, to, p.sage, cx).into_any_element();
    let head = head(words::REVIEW.say(cx), back(cx), Some(versions), cx);
    let stop = page_button(button("stop-planning", common::CANCEL.say(cx)), window)
        .on_click(cx.listener(|screen, _, _, cx| screen.choose_again(cx)));
    let about = match version {
        Some(version) => words::dated(version, cx),
        None => words::present(pack, cx),
    };
    let strip = strip(pack, about, Some(stop.into_any_element()), window, cx);
    let line = text(words::COMPARING.say(cx)).style(Type::of(15., 600, 22.));
    let mark = match far.percent {
        0 => spinner(16., p.fg_subtle, cx).into_any_element(),
        percent => text(format!("{percent}%"))
            .style(Type::of(15., 600, 22.))
            .tabular()
            .color(p.info)
            .into_any_element(),
    };
    let waits = far.line(cx);
    let body = plate(cx)
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(18.))
        .py(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().child(line.ellipsis()))
                .child(div().flex_none().child(mark)),
        )
        .child(progress(f32::from(far.percent) / 100., p.info, cx).h(px(6.)))
        .when(!waits.is_empty(), |body| {
            let waits = text(waits).style(Type::NOTE).tabular().ellipsis();
            body.child(waits.color(p.fg_muted))
        });
    vec![
        head.into_any_element(),
        strip.into_any_element(),
        body.into_any_element(),
    ]
}

pub fn unknown(to: &SharedString, why: Option<NoCurseForge>, cx: &mut Cx) -> Vec<AnyElement> {
    let head = head(words::REVIEW.say(cx), back(cx), None, cx);
    let again = Act::PlanVersion(to.clone());
    vec![head.into_any_element(), no_answer(why, again, cx)]
}

/// Whoever has the versions said nothing; `again` asks once more, where that can help.
pub fn no_answer(why: Option<NoCurseForge>, again: Act, cx: &mut Cx) -> AnyElement {
    let again = why.is_none_or(NoCurseForge::may_answer).then(|| {
        button("versions-again", common::RETRY.say(cx))
            .danger()
            .small()
            .icon(Icon::Refresh)
            .on_click(cx.listener(move |screen, _, _, cx| screen.act(again.clone(), cx)))
    });
    let why = why.map_or_else(|| words::NO_ANSWER.say(cx), |why| why.say(cx));
    let p = cx.colors();
    notice(Mood::Danger)
        .centered()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(line_icon(Icon::Alert, 16., p.danger, Type::ROW))
                .child(text(why).style(Type::ROW).wrap()),
        )
        .when_some(again, |notice, again| notice.action(again))
        .into_any_element()
}

/// To all versions again.
pub fn back(cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|screen, _, _, cx| screen.choose_again(cx))
}

pub fn review(
    screen: &VersionsScreen,
    pack: &Pack,
    version: Option<&Version>,
    plan: &Plan,
    file: Option<&SharedString>,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let back = back(cx);
    let p = cx.colors();
    let right = match words::minecraft_changes(plan, cx) {
        Some(words) => pill(words, Mood::Warn).into_any_element(),
        None => {
            let color = if plan.down { p.warn } else { p.sage };
            from_to(&plan.from, &plan.to, color, cx).into_any_element()
        }
    };
    let title = if plan.down {
        words::GO_DOWN
    } else {
        words::REVIEW
    };
    let head = head(title.say(cx), back, Some(right), cx);
    let known = file.map(|file| known(file, plan, cx).into_any_element());
    let strip = strip(pack, words::about(plan, version, cx), None, window, cx);

    let mut rows = vec![(
        words::MOD_CHANGES.say(cx),
        words::mods_will_change(plan, cx),
        None,
    )];
    if let Some((mine, off)) = words::my_mods(plan, cx) {
        rows.push((words::MY_MODS.say(cx), mine, off));
    }
    if let Some(settings) = words::my_settings(plan, cx) {
        rows.push((words::MY_SETTINGS.say(cx), settings, None));
    }
    // What another launcher keeps is that one's to change.
    let is_theirs = pack.launcher.is_some();
    if is_theirs {
        rows.push((words::FILES.say(cx), files(plan, cx), None));
    }
    let translation = match (plan.translated, plan.counted) {
        (Some((before, after)), _) => {
            let besides = (plan.my_lines > 0).then(|| words::carries_over(plan.my_lines, cx));
            let ai = by_ai(screen, plan, cx);
            Some(translation(
                Some(before),
                after,
                plan.new_lines,
                besides,
                ai,
                cx,
            ))
        }
        (None, State::Here) => None,
        (None, counted) => Some(uncounted(counted == State::Looking, cx)),
    };
    let stays = match is_theirs {
        true => words::copy_does(&plan.from, &plan.to, cx),
        false => words::stays(plan, cx),
    };
    let left = stack()
        .child(calm(Some(stays), rows, is_compact(window), cx))
        .children(translation)
        .children(lists(screen, plan, window, cx));
    let right = match is_theirs {
        true => beside_it(pack, plan, window, cx).into_any_element(),
        false => summary(screen, plan, window, cx).into_any_element(),
    };
    [
        Some(head.into_any_element()),
        known,
        Some(strip.into_any_element()),
        Some(beside(left, right).into_any_element()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A file was dropped, and it is this pack.
fn known(file: &SharedString, plan: &Plan, cx: &gpui::App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let body = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .child(line_icon(Icon::Check, 16., p.ok, Type::BODY))
        .child(text(words::recognised(plan.down).say(cx)).style(Type::ROW))
        .child(
            div().flex_1().min_w_0().child(
                text(file.clone())
                    .style(Type::KEY)
                    .ellipsis()
                    .color(p.fg_muted),
            ),
        );
    notice(Mood::Good)
        .centered()
        .child(body)
        .action(pill(format!("{} → {}", plan.from, plan.to), Mood::Good))
}

/// Has the lines nobody has translated yet translated as well, once the version is there.
fn by_ai(screen: &VersionsScreen, plan: &Plan, cx: &mut Cx) -> Option<AnyElement> {
    let estimate = plan.estimate.as_ref().filter(|_| plan.new_lines > 0)?;
    let on = screen.by_ai;
    let label = match on {
        true => words::by_ai_on(&estimate.cost.say(cx), cx),
        false => words::BY_AI.say(cx),
    };
    let button = button("by-ai", label)
        .small()
        .icon(Icon::Languages)
        .on_click(cx.listener(move |screen, _, _, cx| screen.translate_new(!on, cx)));
    let p = cx.colors();
    Some(match on {
        true => div()
            .flex_none()
            .rounded(px(6.))
            .bg(p.sage_soft)
            .child(button.ghost().accent(p.fg, p.sage))
            .into_any_element(),
        false => button.into_any_element(),
    })
}

fn lists(
    screen: &VersionsScreen,
    plan: &Plan,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let other_minecraft = plan.minecraft.0 != plan.minecraft.1;
    let mut lists = Vec::new();
    if other_minecraft {
        lists.extend(my_mods(screen, plan, window, cx));
        lists.push(rest(screen, plan, window, cx));
        return lists;
    }
    if !(plan.added.is_empty() && plan.removed.is_empty() && plan.updated.is_empty()) {
        lists.push(mods(screen, plan, window, cx));
    }
    if !plan.settings.is_empty() {
        let marked = words::replaced_mark(plan, cx).map(|words| (words, Mood::Warn));
        let title = words::setting_details(plan.settings.len(), cx);
        lists.push(settings(
            screen,
            title,
            marked,
            &plan.settings,
            false,
            window,
            cx,
        ));
    }
    lists.extend(my_mods(screen, plan, window, cx));
    lists
}

fn turn(
    id: &'static str,
    cx: &mut Cx,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.turn_fold(id, cx))
}

fn name(name: impl Into<SharedString>) -> gpui::Div {
    div().child(text(name).style(Type::of(14., 500, 20.)).wrap())
}

/// All of a group, or its first rows and one that stands for the rest.
struct Shown<'a, T> {
    rows: &'a [T],
    /// The names of the last row, and how many more it stands for.
    rest: Option<(&'a [T], usize)>,
}

fn shown<T>(all: &[T], first: usize, named: usize, whole: bool) -> Shown<'_, T> {
    match whole || all.len() <= first + named {
        true => Shown {
            rows: all,
            rest: None,
        },
        false => Shown {
            rows: &all[..first],
            rest: Some((&all[first..first + named], all.len() - first - named)),
        },
    }
}

/// Which mods come, go and change.
fn mods(screen: &VersionsScreen, plan: &Plan, window: &mut Window, cx: &mut Cx) -> AnyElement {
    const ID: &str = "mods";
    let mark = (!plan.removed.is_empty())
        .then(|| (words::removed_mark(plan.removed.len(), cx), Mood::Danger));
    let rows = screen
        .unfolded
        .contains(ID)
        .then(|| mod_rows(screen, plan, cx));
    let turn = turn(ID, cx);
    fold(ID, words::MOD_DETAILS.say(cx), mark, rows, turn, window, cx).into_any_element()
}

fn mod_rows(screen: &VersionsScreen, plan: &Plan, cx: &mut Cx) -> Vec<AnyElement> {
    let show = |group: &'static str, cx: &mut Cx| {
        button(group, words::SHOW_ALL.say(cx))
            .ghost()
            .small()
            .on_click(cx.listener(move |screen, _, _, cx| screen.show_whole(group, cx)))
            .into_any_element()
    };
    let mut rows = Vec::new();
    let mut groups = 0;
    let p = cx.colors().clone();
    let gone = mix(p.danger, 0.05, p.surface);

    if !plan.removed.is_empty() {
        let title = words::removed_mods(plan.removed.len(), cx);
        let place = words::removed_in(&plan.to, cx);
        rows.push(group(title, p.danger, place, true, cx).into_any_element());
        groups += 1;
        let some = shown(&plan.removed, 4, 2, screen.whole.contains("removed"));
        for (ix, mod_name) in some.rows.iter().enumerate() {
            let mark = pill(words::REMOVED.say(cx), Mood::Danger);
            let row = line(name(mod_name.clone()), mark, ix == 0, false, cx);
            rows.push(row.bg(gone).into_any_element());
        }
        if let Some((names, more)) = some.rest {
            let names: Vec<&str> = names.iter().map(SharedString::as_ref).collect();
            let show = show("removed", cx);
            let row = line(
                name(words::and_more(&names, more, cx)),
                show,
                false,
                false,
                cx,
            );
            rows.push(row.py(px(2.5)).bg(gone).into_any_element());
        }
    }
    if !plan.added.is_empty() {
        let title = words::added_mods(plan.added.len(), cx);
        let place = words::added_in(&plan.to, cx);
        rows.push(group(title, p.ok, place, groups == 0, cx).into_any_element());
        groups += 1;
        let some = shown(&plan.added, 1, 1, screen.whole.contains("added"));
        for (ix, mod_name) in some.rows.iter().enumerate() {
            let mark = pill(words::ADDED.say(cx), Mood::Good);
            let row = line(name(mod_name.clone()), mark, ix == 0, false, cx);
            rows.push(row.into_any_element());
        }
        if let Some((names, more)) = some.rest {
            let names: Vec<&str> = names.iter().map(SharedString::as_ref).collect();
            let show = show("added", cx);
            let row = line(
                name(words::and_more(&names, more, cx)),
                show,
                false,
                false,
                cx,
            );
            rows.push(row.py(px(2.5)).into_any_element());
        }
    }
    if !plan.updated.is_empty() {
        let title = words::updated_mods(plan.updated.len(), cx);
        let place = if plan.down {
            words::OLDER
        } else {
            words::NEWER
        };
        rows.push(group(title, p.fg_muted, place.say(cx), groups == 0, cx).into_any_element());
        let some = shown(&plan.updated, 2, 1, screen.whole.contains("updated"));
        let step = |from: &str, to: &str| {
            text(format!("{from} → {to}"))
                .style(Type::of(14., 500, 20.))
                .tabular()
                .color(p.fg_muted)
        };
        for (ix, updated) in some.rows.iter().enumerate() {
            let last = some.rest.is_none() && ix + 1 == some.rows.len();
            let step = step(&updated.from, &updated.to);
            let row = line(name(updated.name.clone()), step, ix == 0, last, cx);
            rows.push(row.into_any_element());
        }
        if let Some((names, more)) = some.rest {
            let names: Vec<&str> = names.iter().map(|updated| updated.name.as_ref()).collect();
            let show = show("updated", cx);
            let row = line(
                name(words::and_more(&names, more, cx)),
                show,
                false,
                true,
                cx,
            );
            rows.push(row.py(px(2.5)).into_any_element());
        }
    }
    rows
}

/// What becomes of each settings file the person has changed; `done` once it has.
pub fn settings(
    screen: &VersionsScreen,
    title: SharedString,
    mark: Option<(SharedString, Mood)>,
    all: &[Setting],
    done: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    const ID: &str = "settings";
    let rows = screen.unfolded.contains(ID).then(|| {
        let rows = all.iter().enumerate().map(|(ix, setting)| {
            let mood = match setting.settled {
                Settled::Kept => Mood::Good,
                Settled::Merged { .. } => Mood::Info,
                Settled::Replaced { .. } => Mood::Warn,
            };
            let mark = pill(words::settled(&setting.settled, done, cx), mood);
            let file = text(setting.file.clone()).style(Type::KEY).wrap();
            line(file, mark, ix == 0, ix + 1 == all.len(), cx).into_any_element()
        });
        rows.collect()
    });
    let turn = turn(ID, cx);
    fold(ID, title, mark, rows, turn, window, cx).into_any_element()
}

/// What becomes of each mod the person has added, and of those that are turned off.
fn my_mods(
    screen: &VersionsScreen,
    plan: &Plan,
    window: &mut Window,
    cx: &mut Cx,
) -> Option<AnyElement> {
    const ID: &str = "mine";
    if plan.mine.is_empty() && plan.off.is_empty() {
        return None;
    }
    let other_minecraft = plan.minecraft.0 != plan.minecraft.1;
    let turned_off = words::turned_off_mark(plan, cx).map(|words| (words, Mood::Warn));
    // What is turned off is there to be seen without a click, unless it was folded away.
    let open = screen.unfolded.contains(ID) != turned_off.is_some();
    let mark = turned_off.or_else(|| Some((words::ALL_KEPT.say(cx), Mood::Good)));
    let rows = open.then(|| {
        let p = cx.colors();
        let (muted, warn) = (p.fg_muted, p.warn_soft);
        // With another Minecraft they stand in the other list.
        let off = (!plan.off.is_empty() && !other_minecraft).then(|| plan.off.join(", "));
        let count = plan.mine.len() + usize::from(off.is_some());
        let mut rows: Vec<_> = plan
            .mine
            .iter()
            .enumerate()
            .map(|(ix, mine)| {
                let mood = match mine.fate {
                    Fate::Kept | Fate::Fitted | Fate::OnAgain => Mood::Good,
                    Fate::Shared => Mood::Info,
                    Fate::TurnedOff => Mood::Warn,
                };
                let mark = pill(words::fate(mine.fate, &plan.minecraft.1, cx), mood);
                let whole = match &mine.version {
                    Some(version) => format!("{} {version}", mine.name).into(),
                    None => mine.name.clone(),
                };
                let off = mine.fate == Fate::TurnedOff;
                let name = match off {
                    false => name(whole),
                    true => div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.))
                        .child(text(whole).style(Type::of(14., 500, 20.)).bold())
                        .child(
                            text(words::OFF_NOT_GONE.say(cx))
                                .style(Type::NOTE)
                                .color(muted),
                        ),
                };
                line(name, mark, ix == 0, ix + 1 == count, cx)
                    .when(off, |row| row.bg(warn))
                    .into_any_element()
            })
            .collect();
        rows.extend(off.map(|names| {
            let mark = pill(words::STAYS_OFF.say(cx), Mood::Plain);
            let names = text(names)
                .style(Type::of(14., 500, 20.))
                .wrap()
                .color(muted);
            line(names, mark, rows.is_empty(), true, cx).into_any_element()
        }));
        rows
    });
    let turn = turn(ID, cx);
    let title = words::mine_details(plan, cx);
    Some(fold(ID, title, mark, rows, turn, window, cx).into_any_element())
}

/// The pack's mods, those that are off and the settings together, where one's own mods are what matters.
fn rest(screen: &VersionsScreen, plan: &Plan, window: &mut Window, cx: &mut Cx) -> AnyElement {
    const ID: &str = "rest";
    let mut settings = plan.settings.iter();
    let kept = settings.all(|setting| setting.settled == Settled::Kept);
    let mark =
        (kept && !plan.settings.is_empty()).then(|| (words::SETTINGS_KEPT.say(cx), Mood::Plain));
    let rows = screen.unfolded.contains(ID).then(|| {
        let muted = cx.colors().fg_muted;
        let mut lines = Vec::new();
        if !plan.updated.is_empty() {
            let names: Vec<&str> = plan
                .updated
                .iter()
                .take(3)
                .map(|updated| updated.name.as_ref())
                .collect();
            let more = plan.updated.len() - names.len();
            let to = text(words::for_minecraft(&plan.minecraft.1, cx))
                .style(Type::of(14., 500, 20.))
                .tabular()
                .color(muted);
            lines.push((
                name(words::and_more(&names, more, cx)),
                to.into_any_element(),
            ));
        }
        if !plan.off.is_empty() {
            let mark = pill(words::STAYS_OFF.say(cx), Mood::Plain);
            lines.push((name(plan.off.join(", ")), mark.into_any_element()));
        }
        if kept && !plan.settings.is_empty() {
            let files: Vec<&str> = plan
                .settings
                .iter()
                .map(|setting| setting.file.as_ref())
                .collect();
            let files = text(files.join(", ")).style(Type::KEY).wrap();
            let mark = pill(words::all_so_many_kept(plan.settings.len(), cx), Mood::Good);
            lines.push((div().child(files), mark.into_any_element()));
        } else {
            for setting in &plan.settings {
                let file = text(setting.file.clone()).style(Type::KEY).wrap();
                let mark = pill(words::settled(&setting.settled, false, cx), Mood::Info);
                lines.push((div().child(file), mark.into_any_element()));
            }
        }
        let count = lines.len();
        lines
            .into_iter()
            .enumerate()
            .map(|(ix, (left, right))| {
                line(left, right, ix == 0, ix + 1 == count, cx).into_any_element()
            })
            .collect()
    });
    let turn = turn(ID, cx);
    let title = words::rest_details(plan, cx);
    fold(ID, title, mark, rows, turn, window, cx).into_any_element()
}

fn summary(
    screen: &VersionsScreen,
    plan: &Plan,
    window: &Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let act = change_to(plan, None, screen.by_ai && plan.new_lines > 0);
    let go = button("change", words::go_now(&plan.to, cx))
        .primary()
        .icon(if plan.down { Icon::Undo } else { Icon::Refresh })
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx)));
    let cancel = cancel(cx);
    let p = cx.colors();
    let (from, to) = &plan.minecraft;
    let game = match from == to {
        true => (words::game(to, &plan.loader, cx), None),
        false => (
            words::game(&format!("{from} → {to}"), &plan.loader, cx),
            Some(p.warn),
        ),
    };
    let game = match game {
        (words, None) => fact(words::GAME.say(cx), words),
        (words, Some(color)) => fact(words::GAME.say(cx), words).color(color),
    };
    let rows = vec![
        game,
        fact(words::SIZE.say(cx), words::size(plan, cx)),
        fact(words::BACKUP.say(cx), words::BACKED_UP.say(cx)).color(p.ok),
        fact(words::WAY_BACK.say(cx), words::kept_state(&plan.from, cx)),
    ];
    does(
        format!("{} → {}", plan.from, plan.to).into(),
        rows,
        go,
        cancel,
        window,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_says_how_many_it_leaves_out() {
        let all: Vec<u32> = (0..21).collect();
        let some = shown(&all, 4, 2, false);
        assert_eq!((some.rows.len(), some.rest), (4, Some((&all[4..6], 15))));
        assert_eq!(shown(&all, 4, 2, true).rows.len(), 21);
        // One line for the rest would save nothing.
        let few = shown(&all[..6], 4, 2, false);
        assert_eq!((few.rows.len(), few.rest), (6, None));
    }
}
