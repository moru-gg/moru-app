//! What each picture of the window has that the one before it hadn't, and what stands elsewhere in it: whether a page is there with the press, or
//! comes in pieces that push each other away.

use std::{
    mem,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use gpui::{Bounds, Pixels, Point, SharedString};
use moru_ui::{Between, Stands, begin_frame, standing};

/// Of what comes into a page from the side all goes the same way, and no further than this at a time.
const SAME: f32 = 0.6;
const SLIDES: f32 = 15.;

pub struct Change {
    pub at: Instant,
    pub new: Vec<SharedString>,
    pub gone: Vec<SharedString>,
    /// How much there was before.
    of: usize,
    /// What stands elsewhere, and how far from where it was.
    pub pushed: Vec<(SharedString, f32, f32)>,
    /// How far most of that has gone up or down together, as a page does that is scrolled.
    pub scrolled: f32,
}

/// What stands where in every picture that nobody has taken yet. The window's thread only puts it here: what is different in it is found out by
/// whoever takes it.
static DRAWN: Mutex<Vec<(Instant, Vec<Stands>)>> = Mutex::new(Vec::new());
/// The same of the last picture that was taken.
static LAST: Mutex<Vec<Stands>> = Mutex::new(Vec::new());

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn watch() {
    gpui::timed::on_drawn(|| {
        let now = standing();
        begin_frame();
        lock(&DRAWN).push((Instant::now(), now));
    });
}

/// All since somebody has taken them the last time.
pub fn take() -> Vec<Change> {
    let drawn = mem::take(&mut *lock(&DRAWN));
    let mut last = lock(&LAST);
    let mut changes = Vec::new();
    for (at, now) in drawn {
        let change = Change::of(at, Between::of(&last, &now), last.len());
        *last = now;
        if !change.new.is_empty() || !change.gone.is_empty() || !change.pushed.is_empty() {
            changes.push(change);
        }
    }
    changes
}

/// The middle of these words, where they can be seen.
pub fn find(words: &str) -> Option<Point<Pixels>> {
    let last = lock(&LAST);
    let exact = last.iter().find(|one| one.what == words);
    let found = exact.or_else(|| last.iter().find(|one| one.what.contains(words)));
    found.map(|one| one.at.center())
}

impl Change {
    fn of(at: Instant, between: Between, of: usize) -> Self {
        let ways = between.moved.iter().map(|(one, now)| {
            let way = now.origin - one.at.origin;
            (one.what.clone(), f32::from(way.x), f32::from(way.y))
        });
        let mut pushed: Vec<_> = ways.collect();
        // The way most of them go sideways is how a page comes in.
        let slides = |(_, x, y): &(SharedString, f32, f32), way: f32| {
            y.abs() < SAME && x.abs() < SLIDES && (x - way).abs() < SAME
        };
        let as_many = |way: f32| pushed.iter().filter(|one| slides(one, way)).count();
        let most = pushed.iter().map(|(_, x, _)| (as_many(*x), *x));
        let most = most.max_by_key(|(count, _)| *count);
        if let Some((2.., way)) = most {
            pushed.retain(|one| !slides(one, way));
        }
        let words = |all: Vec<Stands>| all.into_iter().map(|one| one.what).collect();
        Self {
            at,
            new: words(between.new),
            gone: words(between.gone),
            of,
            scrolled: scrolled(&between.moved),
            pushed,
        }
    }

    /// It is another page: what is on both of them isn't pushed.
    pub fn is_another_page(&self) -> bool {
        self.gone.len() * 3 > self.of
    }
}

/// The same words may stand in several rows, and then nobody knows which one has gone where: what most of them have done counts.
fn scrolled(moved: &[(Stands, Bounds<Pixels>)]) -> f32 {
    let ways = moved
        .iter()
        .map(|(one, now)| f32::from(now.origin.y - one.at.origin.y));
    let mut ways: Vec<f32> = ways.filter(|way| way.abs() >= SAME).collect();
    ways.sort_by(f32::total_cmp);
    let (mut from, mut most, mut way) = (0, 2, 0.);
    for (to, now) in ways.iter().enumerate() {
        while now - ways[from] >= SAME {
            from += 1;
        }
        if to + 1 - from > most {
            (most, way) = (to + 1 - from, *now);
        }
    }
    way
}
