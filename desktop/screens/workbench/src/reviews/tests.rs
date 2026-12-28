use gpui::{SharedString, TestAppContext};
use moru_frame::Place;

use super::Reviews;
use crate::{
    data::{Act, Headway},
    reading::Reading,
    sample::all_jobs,
    seat::{Seat, sit},
};

const MOST: &str = "job-better-mc-forge-bmc4";

/// Which translation is in each line. None where one is gone.
fn lines(seat: &Seat) -> Vec<Option<SharedString>> {
    let screen = seat.screen::<Reviews>();
    screen.read_with(&seat.cx, |screen, _| {
        let id = |at: &Option<usize>| at.map(|at| screen.jobs[at].id.clone());
        screen.lines.iter().map(id).collect()
    })
}

/// What was asked for as a whole, and not for one of the lines.
fn asked(seat: &Seat) -> Vec<Act> {
    let mut asked = seat.asked();
    asked.retain(|act| matches!(act, Act::Read(_) | Act::EndReview));
    asked
}

#[gpui::test]
fn what_was_read_stays_in_its_line(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Review(None), all_jobs(), cx);
    let before = lines(&seat);
    // Those nobody has changed anything in have nothing to be gone over, and none that is under way has.
    assert_eq!(before.len(), 12);
    let first = [
        "better-mc-forge-bmc4",
        "craft-to-exile-2",
        "all-the-mods-10",
    ];
    let first = first.map(|id| Some(SharedString::from(format!("job-{id}"))));
    assert_eq!(before[..3], first);

    let screen = seat.screen::<Reviews>();
    screen.update_in(&mut seat.cx, |screen, window, cx| {
        screen.read(MOST, false, window, cx)
    });
    seat.settle();
    let lines_of = Place::Review(Some(MOST.into()));
    assert_eq!(seat.place(), lines_of);
    assert_eq!(asked(&seat), [Act::Read(MOST.into())]);
    let has_lines = |seat: &Seat| {
        let screen = seat.screen::<Reading>();
        screen.read_with(&seat.cx, |screen, _| screen.lines().is_some())
    };
    assert!(has_lines(&seat));

    // All of it is read by now, and there is another one.
    seat.have(|jobs| {
        let read = jobs.iter_mut().find(|job| job.id == *MOST).unwrap();
        read.headway = Some(Headway {
            by_hand: 46,
            ..Headway::default()
        });
        let mut new = read.clone();
        new.id = "new".into();
        new.headway = Some(Headway {
            open: 99,
            ..Headway::default()
        });
        jobs.insert(0, new);
    });
    seat.press("escape");
    assert_eq!(seat.place(), Place::Review(None));
    assert_eq!(asked(&seat), [Act::EndReview]);
    let after = lines(&seat);
    assert_eq!(after[..before.len()], before);
    assert_eq!(after[before.len()..], [Some("new".into())]);
}

#[gpui::test]
fn nothing_is_shown_before_everything_is_counted(cx: &mut TestAppContext) {
    let mut jobs = all_jobs().to_vec();
    let counted = jobs.clone();
    jobs.iter_mut().for_each(|job| job.headway = None);
    let mut seat = sit(Place::Review(None), jobs.into(), cx);
    assert!(lines(&seat).is_empty());
    seat.have(|jobs| *jobs = counted);
    assert_eq!(lines(&seat).len(), 12);
    assert_eq!(lines(&seat)[0], Some(MOST.into()));
}
