use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

const LONG: Duration = Duration::from_secs(60);
/// Nobody is asked, and nothing is ended.
const PATIENT: Patience = Patience {
    window: LONG,
    more: LONG,
    end: LONG,
    place: LONG,
};
const HURRIED: Patience = Patience {
    window: Duration::from_millis(300),
    more: Duration::from_millis(300),
    ..PATIENT
};

/// What the person says, and after how many looks.
struct Says(usize, bool);

impl Question for Says {
    fn answer(&mut self) -> Option<bool> {
        self.0 = self.0.checked_sub(1)?;
        (self.0 == 0).then_some(self.1)
    }
}

const NEVER: usize = usize::MAX;

fn nobody() -> Option<Says> {
    panic!("nobody has to be asked");
}

fn first(root: &Path) -> Alone {
    Alone::at(root, &Wish::See).expect("nobody is there")
}

fn wish(first: &mut Alone) -> (Wish, Seen) {
    match first.knocks.blocking_recv() {
        Some(Knock::Wish(wish, seen)) => (wish, seen),
        _ => panic!("somebody wants something"),
    }
}

#[test]
fn a_second_one_goes_once_the_first_has_shown_its_window() {
    let root = tempfile::tempdir().unwrap();
    let mut first = first(root.path());
    let all = [
        Wish::See,
        Wish::Play("pack-b8gu".to_owned()),
        Wish::Open("moru://pack/ftb/130".to_owned()),
    ];
    for wanted in all {
        thread::scope(|scope| {
            let second = scope.spawn(|| follow(root.path(), &wanted, &PATIENT, nobody));
            let (heard, seen) = wish(&mut first);
            assert_eq!(heard, wanted);
            thread::sleep(3 * PAUSE);
            assert!(!second.is_finished(), "nothing was shown yet");
            seen.tell();
            assert!(matches!(second.join().unwrap(), Other::Shown));
        });
    }
}

#[test]
fn one_that_is_ending_leaves_its_place() {
    let root = tempfile::tempdir().unwrap();
    let mut first = first(root.path());
    thread::scope(|scope| {
        let second = scope.spawn(|| follow(root.path(), &Wish::See, &PATIENT, nobody));
        // It has no window for it any more, and takes a while to be gone.
        drop(wish(&mut first));
        let Alone { _lock, knocks, .. } = first;
        drop(knocks);
        thread::sleep(3 * PAUSE);
        assert!(!second.is_finished(), "the lock is still held");
        drop(_lock);
        let Other::Gone(lock) = second.join().unwrap() else {
            panic!("its place is free");
        };
        assert!(self::lock(root.path(), LOCK).unwrap().is_none());
        drop(lock);
    });
}

/// Its process is the one that this test runs in. So it has to end by itself, or the test is over.
#[test]
fn one_that_can_end_is_not_killed() {
    let root = tempfile::tempdir().unwrap();
    let mut first = first(root.path());
    let ask = || Some(Says(3, true));
    thread::scope(|scope| {
        let second = scope.spawn(|| follow(root.path(), &Wish::See, &HURRIED, ask));
        let waits = wish(&mut first);
        assert!(matches!(first.knocks.blocking_recv(), Some(Knock::End)));
        drop((waits, first));
        assert!(matches!(second.join().unwrap(), Other::Gone(_)));
    });
}

#[test]
fn whoever_wants_to_wait_is_asked_again_until_the_window_is_there() {
    let root = tempfile::tempdir().unwrap();
    let mut first = first(root.path());
    let asked = AtomicUsize::new(0);
    let ask = || {
        asked.fetch_add(1, Ordering::Relaxed);
        Some(Says(1, false))
    };
    thread::scope(|scope| {
        let second = scope.spawn(|| follow(root.path(), &Wish::See, &HURRIED, ask));
        let (_, seen) = wish(&mut first);
        while asked.load(Ordering::Relaxed) < 2 {
            thread::sleep(PAUSE);
        }
        seen.tell();
        assert!(matches!(second.join().unwrap(), Other::Shown));
    });
}

#[test]
fn of_several_only_one_asks() {
    let root = tempfile::tempdir().unwrap();
    let mut first = first(root.path());
    let asked = AtomicUsize::new(0);
    let ask = || {
        asked.fetch_add(1, Ordering::Relaxed);
        Some(Says(NEVER, false))
    };
    thread::scope(|scope| {
        let others =
            [(); 4].map(|()| scope.spawn(|| follow(root.path(), &Wish::See, &HURRIED, ask)));
        let waiting = [(); 4].map(|()| wish(&mut first).1);
        thread::sleep(4 * HURRIED.window);
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        waiting.into_iter().for_each(Seen::tell);
        for other in others {
            assert!(matches!(other.join().unwrap(), Other::Shown));
        }
    });
}

const HANGS_IN: &str = "MORU_HANGS_IN";

/// Not a test: the program of the next one, that hears everything and does nothing.
#[test]
fn hangs() {
    if let Some(root) = std::env::var_os(HANGS_IN).map(PathBuf::from) {
        let _first = first(&root);
        thread::sleep(LONG);
    }
}

#[test]
fn one_that_hangs_is_ended_when_the_person_says_so() {
    let root = tempfile::tempdir().unwrap();
    let mut hanging = hanging(root.path());
    let patience = Patience {
        end: Duration::from_millis(300),
        ..HURRIED
    };
    let ask = || Some(Says(1, true));
    let other = follow(root.path(), &Wish::See, &patience, ask);
    assert!(matches!(other, Other::Gone(_)));
    assert!(!hanging.wait().unwrap().success());
}

fn hanging(root: &Path) -> Child {
    let program = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "alone::tests::hangs"])
        .env(HANGS_IN, root)
        .stdout(Stdio::null())
        .spawn();
    while Here::read(root).is_none() {
        thread::sleep(PAUSE);
    }
    program.unwrap()
}

#[test]
fn whom_it_ends_is_written_to_its_end() {
    let root = tempfile::tempdir().unwrap();
    let process = Process { pid: 12, born: 345 };
    let here = Here {
        port: 6789,
        process,
    };
    here.write(root.path()).unwrap();
    let read = Here::read(root.path()).unwrap();
    assert_eq!((read.port, read.process), (6789, process));
    for part in ["", "6789", "6789 12 34", "6789 12\n"] {
        fs::write(root.path().join(HERE), part).unwrap();
        assert!(Here::read(root.path()).is_none(), "{part:?}");
    }
}
