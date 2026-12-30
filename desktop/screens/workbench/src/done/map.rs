//! A map that is through: where it is now, what came of it, and taking the translation out again.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{
    Place, Tab, Word,
    words::{self as common, language},
};
use moru_ui::{
    Button, Colors, Icon, Single, Type, button, icon, is_short, plate, question, saying, text,
    waits,
};

use super::{DETAILS, MORE, is_busy, more, page, share_button};
use crate::{
    Workbench,
    data::{
        Act, Done, Follow, Hold, IfChanged, MapDone, MapWay, PayerKind, Remedy, SaveTo, Undoing,
        Undone, Written, WrittenAs,
    },
    figures::{self, count},
    parts::{self, Folds, small_link},
    words,
};

/// Whether somebody has pressed once already for what takes away what was played.
pub(super) const EARLIER: &str = "earlier-files";
/// So many of the files that were changed since are named.
const NAMED: usize = 3;

pub fn view(
    screen: &Workbench,
    done: &Done,
    map: &MapDone,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    match &map.undoing {
        Some(Undoing::Changed { files, backs_up }) => {
            how_much(screen, done, files, *backs_up, window, cx).into_any_element()
        }
        _ => result(screen, done, map, window, cx).into_any_element(),
    }
}

// --- What came of it ---

/// What the page is for as things stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum First {
    Play,
    OpenFolder,
    PutIn,
    PutInAgain,
    SayClosed,
    SendFixes,
    FindFolder,
}

impl First {
    fn of(done: &Done, map: &MapDone) -> Option<Self> {
        Some(match done.place {
            Follow::Waiting { hold: Hold::Folder } => Self::FindFolder,
            Follow::Waiting {
                hold: Hold::GameUnsure,
            } => Self::SayClosed,
            Follow::Waiting { .. } | Follow::Doing => return None,
            Follow::Off if done.taken_out => Self::PutInAgain,
            Follow::Off | Follow::Failed { .. } => Self::PutIn,
            Follow::Done if done.behind.place => Self::SendFixes,
            Follow::Done if can_be_played(map) => Self::Play,
            Follow::Done => Self::OpenFolder,
        })
    }

    fn button(self, map: &MapDone, cx: &mut Context<Workbench>) -> Button {
        let home = map.home.clone();
        let into_world = map.goes_in && map.way != MapWay::Pack;
        let (word, sign) = match self {
            Self::Play => (common::PLAY, Icon::Play),
            Self::OpenFolder => (words::OPEN_OUTPUT, Icon::Folder),
            Self::PutIn if into_world => (words::INTO_WORLD, Icon::Download),
            Self::PutIn if map.goes_in => (words::PUT_IN, Icon::Download),
            Self::PutIn => (words::MAKE_IT, Icon::Download),
            Self::PutInAgain if into_world => (words::INTO_WORLD_AGAIN, Icon::Undo),
            Self::PutInAgain => (words::PUT_IN_AGAIN, Icon::Undo),
            Self::SayClosed if into_world => (words::GAME_IS_CLOSED_TOO, Icon::Download),
            Self::SayClosed => (words::GAME_IS_CLOSED, Icon::Download),
            Self::SendFixes => (words::SEND_FIXES, Icon::Download),
            Self::FindFolder => (words::remedy(Remedy::FindFolder), Icon::Folder),
        };
        let button = button("first", word.say(cx)).icon(sign).submit();
        button.on_click(cx.listener(move |screen, _, window, cx| {
            let act = match self {
                Self::Play => {
                    screen.act(Act::Play, cx);
                    // Where one sees how the game starts.
                    if let Some(home) = home.clone() {
                        screen.go(Place::Pack(home, Tab::Worlds), window, cx);
                    }
                    return;
                }
                Self::OpenFolder => Act::OpenFolder,
                Self::PutIn | Self::PutInAgain => Act::PutIn { closed: false },
                Self::SayClosed => Act::PutIn { closed: true },
                Self::SendFixes => Act::SendFixes,
                Self::FindFolder => Act::FindFolder,
            };
            screen.act(act, cx)
        }))
    }
}

/// Whether the game of an installed pack has it: in the world, or as another one beside that.
fn can_be_played(map: &MapDone) -> bool {
    map.home.is_some() && (map.is_played() || map.is_beside())
}

fn title(done: &Done, map: &MapDone, cx: &App) -> SharedString {
    let quality = done.quality.as_ref();
    let lines = quality.map_or(0, |quality| quality.lines.saturating_sub(quality.left));
    let word = match (&done.place, map.undone) {
        (Follow::Off, _) if done.taken_out && map.way == MapWay::Pack => words::TAKEN_OUT,
        (Follow::Off, Some(Undone::Kept)) => words::PROGRESS_KEPT,
        (Follow::Off, Some(Undone::Whole)) => words::OUT_OF_WORLD,
        (Follow::Off, Some(Undone::BackedUp)) => words::FILES_AS_BEFORE,
        (Follow::Off, None) if done.taken_out => words::OUT_OF_WORLD,
        (Follow::Waiting { hold: Hold::Folder }, _) => words::MAP_IS_GONE,
        (
            Follow::Waiting {
                hold: Hold::GameUnsure,
            },
            _,
        ) => words::IS_GAME_CLOSED,
        (Follow::Waiting { .. }, _) => words::IS_IN_USE,
        (Follow::Failed { .. }, _) => match map.way {
            MapWay::Pack => words::DONE_NO_PACK,
            _ if map.goes_in => words::NOT_IN_WORLD,
            _ => words::DONE_NO_COPY,
        },
        (Follow::Done, _) => {
            let changed = map.made.iter().find(|made| made.what == WrittenAs::Map);
            match changed {
                Some(made) if made.in_place => words::IS_IN_WORLD,
                Some(made) if made.zip => words::IS_IN_ZIP,
                Some(_) => words::IS_IN_COPY,
                None => words::IS_PACK,
            }
        }
        (Follow::Off | Follow::Doing, _) => words::DONE_TITLE,
    };
    let to = done.languages.1.say(cx);
    words::fill(word, &[("n", &count(lines)), ("to", &to)], cx)
}

/// What became of the original, and what all of it cost.
fn facts(done: &Done, map: &MapDone, cx: &App) -> Vec<SharedString> {
    let is_written = matches!(done.place, Follow::Done);
    let original = is_written.then(|| match map.is_in_place() {
        true => words::ORIGINALS_KEPT.say(cx),
        false => words::ORIGINAL_SAME.say(cx),
    });
    let cost = match done.payer.kind {
        _ if done.taken_from.is_some() => None,
        PayerKind::Free => Some(words::FREE.say(cx)),
        PayerKind::Plan => Some(words::NOTHING_EXTRA.say(cx)),
        _ if done.spent <= 0. => None,
        _ => {
            let amount = figures::paid(done.spent, language(cx));
            Some(words::fill(words::SPENT_IN_ALL, &[("amount", &amount)], cx))
        }
    };
    let all: Vec<_> = original.into_iter().chain(cost).collect();
    match all.is_empty() && !done.model.is_empty() {
        true => vec![done.model.clone()],
        false => all,
    }
}

fn result(
    screen: &Workbench,
    done: &Done,
    map: &MapDone,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let short = is_short(window);
    let shows_details = screen.is_unfolded(DETAILS) && !map.made.is_empty();
    let shows_more = screen.is_unfolded(MORE) && more::has_any(done);
    let (size, line) = if short { (25., 32.) } else { (29., 39.) };
    let title = text(title(done, map, cx)).style(Type {
        tracking: -0.03,
        ..Type::of(size, 720, line)
    });
    let holds = match &map.undoing {
        Some(Undoing::Open) => Some(words::CLOSE_WORLD),
        Some(Undoing::Playing) => Some(words::QUIT_GAME),
        _ => None,
    };
    let failed = match (&done.problem, &done.place) {
        (Some(problem), _) | (None, Follow::Failed { problem }) => {
            Some(parts::went_wrong("done", problem, screen, cx))
        }
        _ => holds.map(|word| note(Icon::Alert, word.say(cx), cx).into_any_element()),
    };
    let is_undoing = matches!(map.undoing, Some(Undoing::Doing));
    let first = First::of(done, map).map(|first| {
        let first = first.button(map, cx);
        let above = if short { 14. } else { 25. };
        div()
            .mt(px(above))
            .child(first.disabled(is_undoing || is_busy(done)))
    });
    let notes = notes(done, map, cx);
    let fg = cx.colors().fg;
    page("done", screen, done, window, cx)
        .child(title.balanced().color(fg))
        .child(summary(done, map, shows_details, window, cx))
        .children(shows_details.then(|| files(map, short, cx)))
        .children((!notes.is_empty()).then(|| {
            let notes = div().flex().flex_col().children(notes);
            notes.mt(px(8.)).gap(px(if short { 1. } else { 6. }))
        }))
        .children(more::line(done, shows_more, window, cx))
        .children(shows_more.then(|| more::list(done, window, cx)))
        .children(failed.map(|failed| div().mt(px(12.)).child(failed)))
        .children(first)
        .children(below(done, map, is_undoing, short, cx))
}

fn summary(
    done: &Done,
    map: &MapDone,
    is_open: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    let color = cx.colors().fg_2;
    let facts = facts(done, map, cx).into_iter();
    let facts = facts.map(|fact| text(fact).style(Type::BODY).tabular().color(color));
    let facts: Vec<_> = facts.collect();
    let link = Type::of(14., 550, 22.);
    let backup = (map.undone == Some(Undone::BackedUp)).then(|| {
        let home = map.home.clone();
        let to = cx.listener(
            move |screen: &mut Workbench, _: &ClickEvent, window, cx| match &home {
                Some(home) => screen.go(Place::Pack(home.clone(), Tab::Worlds), window, cx),
                None => screen.act(Act::OpenFolder, cx),
            },
        );
        small_link(
            "backup",
            words::FROM_BACKUP.say(cx),
            (Icon::ChevronRight, 14.),
            link,
            to,
            window,
            cx,
        )
    });
    let details = (!map.made.is_empty()).then(|| {
        let (label, sign) = match is_open {
            true => (common::LESS, Icon::ChevronUp),
            false => (common::DETAILS, Icon::ChevronDown),
        };
        let turn = cx.listener(|screen, _: &ClickEvent, _, cx| screen.turn_fold(DETAILS, cx));
        small_link(
            "details",
            label.say(cx),
            (sign, 17.),
            link,
            turn,
            window,
            cx,
        )
        .aria_expanded(is_open)
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .mt(px(if is_short(window) { 4. } else { 8. }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(14.))
                .gap_y(px(6.))
                .min_w_0()
                .children(facts)
                .children(backup),
        )
        .children(details)
}

/// What was written, by the names of the files.
fn files(map: &MapDone, short: bool, cx: &App) -> Div {
    let p = cx.colors();
    let row = |(ix, made): (usize, &Written)| {
        let sign = match made.what {
            WrittenAs::Map => Icon::Map,
            WrittenAs::Pack | WrittenAs::Added => Icon::Package,
        };
        let name = text(made.name.clone()).style(Type::of(15., 570, 22.));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(2.))
            .py(px(if short { 6. } else { 9. }))
            .when(ix > 0, |row| row.border_t_1().border_color(p.line_soft))
            .child(icon(sign, 17., p.fg_muted))
            .child(div().min_w_0().child(name.wrap().color(p.fg)))
    };
    let rows: Vec<_> = map.made.iter().enumerate().map(row).collect();
    div()
        .mt(px(if short { 10. } else { 15. }))
        .border_t_1()
        .border_b_1()
        .border_color(p.line)
        .children(rows)
}

fn note(sign: Icon, words: SharedString, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .min_h(px(24.))
        .child(icon(sign, 16., p.fg_muted))
        .child(
            div().min_w_0().child(
                text(words)
                    .style(Type::of(14., 470, 22.))
                    .tabular()
                    .wrap()
                    .color(p.fg_2),
            ),
        )
}

/// The lines that are left before the map itself is translated too.
fn left_for_map(map: &MapDone) -> usize {
    let whole = map
        .others
        .iter()
        .find(|other| other.way == MapWay::Overwrite);
    whole
        .filter(|_| map.way == MapWay::Pack)
        .map_or(0, |whole| whole.lines)
}

fn notes(done: &Done, map: &MapDone, cx: &App) -> Vec<Div> {
    if !matches!(done.place, Follow::Done) {
        return Vec::new();
    }
    let from = done.languages.0.say(cx);
    let some = |word: Word, n: usize| {
        (n > 0).then(|| words::fill(word, &[("n", &count(n)), ("from", &from)], cx))
    };
    let added = map.made.iter().find(|made| made.what == WrittenAs::Added);
    // What came with the map is changed where the game has it, and new for a copy.
    let is_new = |made: &Written| match made.what {
        WrittenAs::Map => false,
        WrittenAs::Pack => map.is_beside() && !made.in_place,
        WrittenAs::Added => !made.is_on,
    };
    let on_top = match map.way {
        MapWay::Pack => words::PACK_ON_TOP,
        _ => words::ITS_PACK_ON_TOP,
    };
    let is_by_hand = map.made.iter().any(is_new);
    let all = [
        (map.way == MapWay::Both && added.is_some()).then(|| words::PACK_TOO.say(cx)),
        is_by_hand.then(|| on_top.say(cx)),
        some(words::MORE_FOR_MAP, left_for_map(map)),
        some(words::PICTURES_TOO, done.pictures),
        some(words::NAMES_STAY, map.names),
        done.behind.place.then(|| words::NOT_SENT.say(cx)),
    ];
    let all = all.into_iter().flatten();
    all.map(|words| note(Icon::Info, words, cx)).collect()
}

/// What else can be done with it, small.
fn below(
    done: &Done,
    map: &MapDone,
    is_undoing: bool,
    short: bool,
    cx: &mut Context<Workbench>,
) -> Option<Div> {
    if !matches!(done.place, Follow::Done) {
        return None;
    }
    let (letters, sides) = (14., 12.);
    let quiet =
        |id: &'static str, word: Word, sign: Icon, act: Act, cx: &mut Context<Workbench>| {
            button(id, word.say(cx))
                .ghost()
                .icon(sign)
                .lettering(letters)
                .sides(sides)
                .disabled(is_undoing || is_busy(done))
                .on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx)))
        };
    let undo = map.is_played().then(|| {
        quiet(
            "undo",
            words::UNDO,
            Icon::Undo,
            Act::Undo(IfChanged::Ask),
            cx,
        )
        .busy(is_undoing)
    });
    // A copy has nothing to undo.
    let shows_folder = undo.is_none() && can_be_played(map);
    let folder = |cx: &mut Context<Workbench>| {
        quiet(
            "folder",
            words::OPEN_OUTPUT,
            Icon::Folder,
            Act::OpenFolder,
            cx,
        )
    };
    let undo = undo.or_else(|| shows_folder.then(|| folder(cx)));
    let has_pack = map
        .others
        .iter()
        .any(|other| other.way == MapWay::Pack && other.lines == 0);
    let other = match map.way {
        MapWay::Pack
            if map
                .others
                .iter()
                .any(|other| other.way == MapWay::Overwrite) =>
        {
            let act = Act::TranslateWay(MapWay::Overwrite);
            Some(quiet("map-too", words::MAP_TOO, Icon::Map, act, cx))
        }
        MapWay::Overwrite if has_pack => {
            let act = Act::SaveMap(MapWay::Pack, SaveTo::Zip);
            let save = quiet("pack-too", words::SAVE_PACK_TOO, Icon::Package, act, cx);
            Some(save.busy(map.saving))
        }
        MapWay::Both if map.is_played() => Some(folder(cx)),
        _ => None,
    };
    let share = share_button(done, letters, sides, cx);
    if undo.is_none() && other.is_none() && share.is_none() {
        return None;
    }
    let is_alone = undo.is_none() && share.is_none();
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(16.))
            .gap_y(px(2.))
            .mx(px(-10.))
            .mt(px(if short { 4. } else { 10. }))
            .when(is_alone, |row| row.justify_end())
            .children(undo)
            .children(share)
            .children(other),
    )
}

// --- How much of it goes ---

impl Workbench {
    /// Has go what was played, too. One press alone doesn't do that.
    fn undo_play(&mut self, cx: &mut Context<Self>) {
        match self.is_unfolded(EARLIER) {
            true => self.act(Act::Undo(IfChanged::Lose), cx),
            false => self.unfold(EARLIER, cx),
        }
    }
}

fn how_much(
    screen: &Workbench,
    done: &Done,
    files: &[SharedString],
    backs_up: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let changed = words::counted(words::CHANGED_SINCE, "n", files.len(), cx);
    let short = is_short(window);
    let is_sure = screen.is_unfolded(EARLIER);
    let press = |id: &'static str, word: Word, cx: &App| {
        button(id, word.say(cx))
            .tall(if short { 38. } else { 42. })
            .wide()
    };
    let only = press("only-translation", words::ONLY_TRANSLATION, cx)
        .primary()
        .disabled(backs_up)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Undo(IfChanged::Keep), cx)));
    let word = if is_sure {
        words::EARLIER_FILES
    } else {
        words::PROGRESS_TOO
    };
    let all = press("progress-too", word, cx)
        .on_click(cx.listener(|screen, _, _, cx| screen.undo_play(cx)));
    let stop = press("keep-in", words::STOP, cx)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::KeepIn, cx)));
    let p = cx.colors();
    let says = |words: SharedString, color| {
        let words = text(words)
            .style(Type::of(15., 510, 22.))
            .wrap()
            .color(color);
        div()
            .flex_1()
            .min_w_0()
            .child(div().max_w(px(330.)).child(words))
    };
    let row = |says: Div, does: Button| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .min_h(px(if short { 65. } else { 78. }))
            .px(px(20.))
            .child(says)
            .child(div().flex_none().min_w(px(184.)).child(does))
    };
    let first = row(says(words::KEEPS_PROGRESS.say(cx), p.fg_2), only);
    let second = match backs_up {
        true => {
            let line = div().flex().flex_1().items_center().gap(px(10.)).min_w_0();
            let words = text(words::BACKS_UP.say(cx)).style(Type::of(15., 510, 22.));
            row(
                line.child(waits("backs-up")).child(words.color(p.fg_2)),
                stop,
            )
        }
        false => row(says(words::LOSES_PROGRESS.say(cx), p.warn), all),
    };
    let between = div().absolute().top_0().left(px(20.)).right(px(20.));
    let sheet = plate(cx)
        .border_color(p.line)
        .mt(px(if short { 14. } else { 24. }))
        .child(first)
        .child(second.relative().child(between.h(px(1.)).bg(p.line)));
    page("undo-map", screen, done, window, cx)
        .child(question(words::UNDO_WHAT.say(cx), window))
        .child(saying(changed, window, cx))
        .child(changed_files(screen, files, window, cx))
        .child(sheet)
}

/// Which files those are, for whoever wants to know.
fn changed_files(
    screen: &Workbench,
    files: &[SharedString],
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Div {
    const FILES: &str = "changed-files";
    let is_open = screen.is_unfolded(FILES);
    let sign = if is_open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let turn =
        cx.listener(|screen: &mut Workbench, _: &ClickEvent, _, cx| screen.unfold(FILES, cx));
    let style = Type::of(14., 530, 24.);
    let link = small_link(
        FILES,
        common::DETAILS.say(cx),
        (sign, 17.),
        style,
        turn,
        window,
        cx,
    )
    .gap(px(6.))
    .py_0();
    let p = cx.colors();
    let small = |words: SharedString| text(words).style(Type::of(14., 400, 22.));
    let named = files.iter().take(NAMED);
    let named = named.map(|file| small(file.clone()).mono().ellipsis().color(p.fg_2));
    let more = files.len().saturating_sub(NAMED);
    let more = (more > 0).then(|| {
        let more = words::counted(words::MORE_FILES, "n", more, cx);
        text(more).style(Type::of(13., 400, 22.)).color(p.fg_muted)
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .mt(px(6.))
        .ml(px(-6.))
        .child(link.aria_expanded(is_open))
        .when(is_open, |all| {
            let list = div().flex().flex_col().gap(px(3.)).pl(px(6.));
            all.child(list.children(named.collect::<Vec<_>>()).children(more))
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::TestAppContext;

    use super::*;
    use crate::{
        data::Stage,
        sample,
        seat::{Seat, sit},
    };

    fn done(name: &str) -> Arc<Done> {
        match sample::state(name) {
            Stage::Done(done) => done,
            _ => panic!("{name} isn't through"),
        }
    }

    #[test]
    fn a_world_is_played_and_a_file_is_shown() {
        let first = |name: &str| {
            let done = done(name);
            First::of(&done, done.map.as_ref().unwrap())
        };
        assert_eq!(first("done-map"), Some(First::Play));
        assert_eq!(first("done-map-zip"), Some(First::OpenFolder));
        assert_eq!(first("done-map-standalone"), Some(First::OpenFolder));
        assert_eq!(first("done-map-back"), Some(First::PutInAgain));
        // A resource pack the game uses already is as good as one in the world.
        assert_eq!(first("done-map-pack-played"), Some(First::Play));
        // Nowhere to play it from here.
        let mut elsewhere = done("done-map");
        let elsewhere = Arc::make_mut(&mut elsewhere);
        elsewhere.map.as_mut().unwrap().home = None;
        let map = elsewhere.map.clone().unwrap();
        assert_eq!(First::of(elsewhere, &map), Some(First::OpenFolder));
    }

    #[test]
    fn only_a_resource_pack_leaves_lines_for_the_map() {
        let left = |name: &str| left_for_map(done(name).map.as_ref().unwrap());
        assert_eq!(left("done-map-pack"), 37);
        assert_eq!(left("done-map"), 0);
        assert_eq!(left("done-map-standalone"), 0);
    }

    #[gpui::test]
    fn what_was_played_only_goes_once_somebody_has_said_so_twice(cx: &mut TestAppContext) {
        let place = Place::Translate("drehmal".into());
        let mut seat = sit(place, sample::all_jobs(), cx);
        seat.show("done-map-undo");
        let screen = seat.screen::<Workbench>();
        let press = |seat: &mut Seat| {
            screen.update_in(&mut seat.cx, |screen, _, cx| screen.undo_play(cx));
            seat.settle();
        };
        seat.asked();
        press(&mut seat);
        assert_eq!(seat.asked(), []);
        press(&mut seat);
        assert_eq!(seat.asked(), [Act::Undo(IfChanged::Lose)]);

        // Asked another time, nobody has said anything yet.
        seat.show("done-map");
        seat.show("done-map-undo");
        press(&mut seat);
        assert_eq!(seat.asked(), []);
        // The way back takes nothing out.
        screen.update_in(&mut seat.cx, |screen, window, cx| {
            assert!(screen.step_back_from_page(window, cx))
        });
        assert_eq!(seat.asked(), [Act::KeepIn]);
    }
}
