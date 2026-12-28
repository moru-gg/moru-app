use gpui::{Focusable, TestAppContext};
use moru_frame::Place;

use super::{Glossary, data::Term};
use crate::{
    sample::all_jobs,
    seat::{Seat, sit},
};

/// What stands in the lines: each term by both of its names. None where one is gone.
fn lines(seat: &Seat) -> Vec<Option<(String, String)>> {
    let screen = seat.screen::<Glossary>();
    screen.read_with(&seat.cx, |screen, _| {
        let terms = screen.terms.as_ref().unwrap();
        let named = |at: &Option<usize>| {
            let term = &terms.list[(*at)?];
            Some((term.source.to_string(), term.target.to_string()))
        };
        screen.lines.iter().map(named).collect()
    })
}

fn named(source: &str, target: &str) -> Option<(String, String)> {
    Some((source.to_owned(), target.to_owned()))
}

/// Writes these into the two fields above the list, and presses Enter in the second one.
fn add(source: &str, target: &str, seat: &mut Seat) {
    let screen = seat.screen::<Glossary>();
    screen.update_in(&mut seat.cx, |screen, window, cx| {
        window.focus(&screen.source.focus_handle(cx), cx)
    });
    seat.settle();
    seat.write(source);
    seat.press("tab");
    seat.write(target);
    seat.press("enter");
}

/// The one in this line. A new one stands in the last line and is the first of all.
fn term(line: usize, seat: &Seat) -> Term {
    let screen = seat.screen::<Glossary>();
    screen.read_with(&seat.cx, |screen, _| {
        let at = screen.lines[line].unwrap();
        screen.terms.as_ref().unwrap().list[at].clone()
    })
}

fn begin_edit(line: usize, seat: &mut Seat) {
    let key = term(line, seat).key();
    let screen = seat.screen::<Glossary>();
    screen.update_in(&mut seat.cx, |screen, window, cx| {
        screen.begin_edit(&key, None, window, cx)
    });
    seat.settle();
}

fn words(seat: &Seat) -> (String, String) {
    let screen = seat.screen::<Glossary>();
    screen.read_with(&seat.cx, |screen, cx| {
        let words = |field: &gpui::Entity<moru_ui::Field>| field.read(cx).words().to_owned();
        (words(&screen.source), words(&screen.target))
    })
}

#[gpui::test]
fn a_name_is_added_changed_and_removed_and_the_others_stay(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Terms, all_jobs(), cx);
    let before = lines(&seat);
    assert_eq!(before[0], named("Aether Ward", "에테르 수호막"));

    add("Grave Warden", "무덤지기", &mut seat);
    let after = lines(&seat);
    // Nothing that somebody reads is pushed away by it.
    assert_eq!(after[..before.len()], before[..]);
    assert_eq!(after[before.len()], named("Grave Warden", "무덤지기"));
    assert_eq!(words(&seat), Default::default());

    begin_edit(2, &mut seat);
    seat.press("ctrl-a");
    seat.write("마나 물약");
    seat.press("enter");
    assert_eq!(lines(&seat)[2], named("Mana Flask", "마나 물약"));
    let is_open = |seat: &Seat| {
        let screen = seat.screen::<Glossary>();
        screen.read_with(&seat.cx, |screen, _| screen.edit.is_some())
    };
    assert!(!is_open(&seat));

    let gone = term(1, &seat);
    let screen = seat.screen::<Glossary>();
    screen.update(&mut seat.cx, |screen, cx| {
        screen.act(super::Act::Drop(gone.clone()), cx)
    });
    seat.settle();
    assert_eq!(lines(&seat)[1], None);
    // Taken back, it stands where it stood.
    screen.update(&mut seat.cx, |screen, cx| {
        screen.act(super::Act::Set(gone, None), cx)
    });
    seat.settle();
    assert_eq!(lines(&seat)[1], before[1]);
}

#[gpui::test]
fn one_that_is_for_another_pack_now_stays_in_its_line(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Terms, all_jobs(), cx);
    let before = lines(&seat);
    begin_edit(0, &mut seat);
    let screen = seat.screen::<Glossary>();
    screen.update_in(&mut seat.cx, |screen, window, cx| {
        screen.edit.as_mut().unwrap().pack = Some("Better MC".into());
        screen.save(window, cx)
    });
    seat.settle();
    assert_eq!(lines(&seat), before);
    let first = seat
        .glossary
        .read_with(&seat.cx, |desk, _| desk.terms().unwrap().list[0].clone());
    assert_eq!(first.pack.as_deref(), Some("Better MC"));
}

#[gpui::test]
fn what_is_there_already_is_written_nowhere_twice(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Terms, all_jobs(), cx);
    let before = lines(&seat);
    // It is there for all packs, however it is written.
    add("  mana flask ", "마나 병", &mut seat);
    assert_eq!(lines(&seat), before);
    // What was written is still there to be changed.
    assert_eq!(words(&seat), ("  mana flask ".into(), "마나 병".into()));
}

#[gpui::test]
fn escape_only_ends_what_is_written_in_a_line(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Terms, all_jobs(), cx);
    let before = lines(&seat);
    begin_edit(3, &mut seat);
    seat.press("ctrl-a");
    seat.write("하스투리아 시대");
    seat.press("escape");
    let screen = seat.screen::<Glossary>();
    assert!(screen.read_with(&seat.cx, |screen, _| screen.edit.is_none()));
    assert_eq!((lines(&seat), seat.place()), (before, Place::Terms));
}

#[test]
fn the_same_name_can_be_there_for_each_pack() {
    let of = |source: &str, pack: Option<&'static str>, scope: &[&'static str]| Term {
        source: source.to_owned().into(),
        pack: pack.map(Into::into),
        scope: scope.iter().map(|part| (*part).into()).collect(),
        ..Term::default()
    };
    let everywhere = of("Soulbound", None, &[]);
    assert!(everywhere.is_same(&of(" soulbound", None, &[])));
    for other in [
        of("Soulbound", Some("enchantment"), &[]),
        of("Soulbound", None, &["enchantment"]),
        of("Soul", None, &[]),
    ] {
        assert!(!everywhere.is_same(&other), "{other:?}");
    }
    let (pack, scope) = (
        of("Soulbound", Some("enchantment"), &[]),
        of("Soulbound", None, &["enchantment"]),
    );
    assert!(!pack.is_same(&scope));
}
