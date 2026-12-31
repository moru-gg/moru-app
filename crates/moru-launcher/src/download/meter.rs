//! How far a batch of downloads is.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{Fail, Fetch, SILENCE};
use crate::error::Error;

/// What has come of what is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Without those that nobody counts, [`Fetch::uncounted`].
    pub files: u32,
    pub of_files: u32,
    /// Never gets less: it stands still while a file has to come from its
    /// start again.
    pub bytes: u64,
    /// Grows while files come whose list gave no size.
    pub of_bytes: u64,
    /// Files that were here already, and are in none of the numbers above.
    pub reused: u32,
    pub reused_bytes: u64,
    /// Over the network, with what came in vain.
    pub wire: u64,
    /// What of the bytes above has to come a second time.
    pub twice: u64,
    /// How many of the missing ones are here, counted or not.
    pub through: u32,
    /// Those under way, the largest first.
    pub now: Vec<Arriving>,
    /// Those that had to be asked for once more, the last one at the end.
    pub again: Vec<Again>,
    /// Those that were through last, the very last one at the end.
    pub arrived: Vec<Arrived>,
    /// Nothing has come for a while: the network is gone, or the sites want a
    /// pause. It goes on by itself.
    pub waits: Option<Why>,
    /// Then, whom it waits for, when that site is only slow.
    pub silent: Option<Arc<str>>,
}

/// A file on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arriving {
    pub name: Arc<str>,
    /// Where it comes from.
    pub host: Arc<str>,
    pub bytes: u64,
    /// 0 as long as nobody has said.
    pub of_bytes: u64,
    /// Why nothing comes of it at the moment.
    pub stuck: Option<Why>,
}

/// A file that had to be asked for once more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Again {
    pub name: Arc<str>,
    /// The last time.
    pub why: Why,
    pub times: u32,
}

/// A file that is here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrived {
    pub name: Arc<str>,
    pub bytes: u64,
    pub at: Instant,
}

/// Why a file did not come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nobody answered, or the connection broke.
    Offline,
    /// The site wants to be left alone until then.
    Busy(Instant),
    /// It was another file than the promised one.
    Wrong,
    /// What the site said instead.
    Refused(u16),
}

/// Hears [`Progress`], one call at a time: the plan before anything is asked
/// for, a few times a second after that, and the end.
pub type Watch<'a> = &'a (dyn Fn(Progress) + Send + Sync);

/// A window draws no faster than this is worth. Tests hear everything.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 100 });
/// How many of those that were asked for again are remembered, and of those
/// that are through.
pub(crate) const LAST: usize = 20;

pub(super) struct Meter<'w> {
    watch: Watch<'w>,
    told: Mutex<Option<Instant>>,
    of_files: u32,
    reused: (u32, u64),
    /// Files that were missing, counted or not, and those of them that still
    /// are.
    missing: u32,
    open: AtomicU32,
    files: AtomicU32,
    bytes: AtomicU64,
    of_bytes: AtomicU64,
    twice: AtomicU64,
    pub(super) wire: AtomicU64,
    pub(super) resumed: AtomicU32,
    pub(super) again: AtomicU32,
    under_way: Mutex<Vec<Arc<Slot>>>,
    failed: Mutex<Vec<Again>>,
    arrived: Mutex<VecDeque<Arrived>>,
    began: Instant,
    /// The last bytes, in milliseconds since it began.
    heard: AtomicU64,
    /// The last answer of anybody, the same way: there was a network then.
    answered: AtomicU64,
    waits: AtomicBool,
}

/// What can be seen of a file under way.
struct Slot {
    file: Arc<Fetch>,
    bytes: AtomicU64,
    of_bytes: AtomicU64,
    /// It has to come from its site, and is not only read or put down here.
    is_asked_for: AtomicBool,
    from: Mutex<From>,
}

struct From {
    host: Arc<str>,
    has_answered: bool,
    stuck: Option<Why>,
    /// When it got stuck, the same way.
    since: u64,
}

impl From {
    /// Why nothing comes of it at the moment. A pause that is over is no
    /// reason any more.
    fn stuck(&self) -> Option<Why> {
        let is_over = |why: &Why| matches!(why, Why::Busy(until) if *until <= Instant::now());
        self.stuck.filter(|why| !is_over(why))
    }

    /// Why nothing may come at all. Whoever has said no, or sent another file,
    /// is there, and only slow to say more. So is the network, if anybody has
    /// `answered` since this one could not be reached.
    fn holds_up(&self, answered: u64) -> Option<Why> {
        self.stuck().filter(|why| match why {
            Why::Refused(_) | Why::Wrong => false,
            Why::Offline => self.since >= answered,
            Why::Busy(_) => true,
        })
    }
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn are_asked_for(under_way: &[Arc<Slot>]) -> bool {
    under_way.iter().any(|slot| slot.is_asked_for.load(Relaxed))
}

impl Why {
    fn of(error: &Error, until: Option<Instant>) -> Self {
        match (error, until) {
            (_, Some(until)) => Self::Busy(until),
            (Error::WrongFile { .. }, _) => Self::Wrong,
            (Error::Refused { status, .. }, _) => Self::Refused(*status),
            (Error::TooOften { .. }, _) => Self::Refused(429),
            _ => Self::Offline,
        }
    }
}

impl<'w> Meter<'w> {
    /// For `missing`, which are here in so far; `reused` are the files that
    /// are here whole, and their bytes.
    pub(super) fn new(watch: Watch<'w>, missing: &[(Arc<Fetch>, u64)], reused: (u32, u64)) -> Self {
        let counted = missing.iter().filter(|(file, _)| file.is_counted);
        let meter = Self {
            watch,
            told: Mutex::new(None),
            of_files: counted.count() as u32,
            reused,
            missing: missing.len() as u32,
            open: AtomicU32::new(missing.len() as u32),
            files: AtomicU32::new(0),
            bytes: AtomicU64::new(missing.iter().map(|(_, have)| have).sum()),
            of_bytes: AtomicU64::new(missing.iter().map(|(file, _)| file.transfer()).sum()),
            twice: AtomicU64::new(0),
            wire: AtomicU64::new(0),
            resumed: AtomicU32::new(0),
            again: AtomicU32::new(0),
            under_way: Mutex::default(),
            failed: Mutex::default(),
            arrived: Mutex::default(),
            began: Instant::now(),
            heard: AtomicU64::new(0),
            answered: AtomicU64::new(0),
            waits: AtomicBool::new(false),
        };
        meter.tell(true);
        meter
    }

    /// One of the files begins to come, and is here in so far.
    pub(super) fn begins(&self, file: &Arc<Fetch>, have: u64) -> Share<'_, 'w> {
        self.resumed.fetch_add(u32::from(have > 0), Relaxed);
        let slot = Arc::new(Slot {
            file: file.clone(),
            bytes: AtomicU64::new(have),
            of_bytes: AtomicU64::new(file.transfer()),
            is_asked_for: AtomicBool::new(false),
            from: Mutex::new(From {
                host: Arc::default(),
                has_answered: false,
                stuck: None,
                since: 0,
            }),
        });
        lock(&self.under_way).push(slot.clone());
        Share {
            meter: self,
            slot,
            bytes: have,
            most: have,
            of_bytes: file.transfer(),
        }
    }

    fn since(&self) -> u64 {
        self.began.elapsed().as_millis() as u64
    }

    /// Nothing more comes, though not all of it is here.
    pub(super) fn is_through(&self) {
        self.tell(true);
    }

    /// Says so when nothing comes any more, though something should, and goes
    /// on saying so: why may turn out later.
    pub(super) fn look(&self) {
        let silent = self.since().saturating_sub(self.heard.load(Relaxed));
        let is_silent = silent >= SILENCE.as_millis() as u64;
        if is_silent && are_asked_for(&lock(&self.under_way)) {
            self.waits.store(true, Relaxed);
            self.tell(true);
        }
    }

    fn tell(&self, now: bool) {
        let Ok(mut told) = (if now {
            Ok(lock(&self.told))
        } else {
            self.told.try_lock()
        }) else {
            return;
        };
        if now || told.is_none_or(|at| at.elapsed() >= PAUSE) {
            (self.watch)(self.progress());
            *told = Some(Instant::now());
        }
    }

    fn progress(&self) -> Progress {
        let under_way = lock(&self.under_way).clone();
        let mut now: Vec<_> = under_way.iter().filter_map(|slot| slot.shown()).collect();
        now.sort_by_key(|one| Reverse(one.of_bytes));
        let answered = self.answered.load(Relaxed);
        let mut slots = under_way.iter();
        let stuck = slots.find_map(|slot| lock(&slot.from).holds_up(answered));
        let waits = self.waits.load(Relaxed) && are_asked_for(&under_way);
        let mut asked = under_way.iter().filter(|_| waits && stuck.is_none());
        let asked = asked.find(|slot| slot.is_asked_for.load(Relaxed));
        Progress {
            files: self.files.load(Relaxed),
            of_files: self.of_files,
            bytes: self.bytes.load(Relaxed),
            of_bytes: self.of_bytes.load(Relaxed),
            reused: self.reused.0,
            reused_bytes: self.reused.1,
            wire: self.wire.load(Relaxed),
            twice: self.twice.load(Relaxed),
            through: self.missing - self.open.load(Relaxed),
            again: lock(&self.failed).clone(),
            arrived: lock(&self.arrived).iter().cloned().collect(),
            waits: waits.then(|| stuck.unwrap_or(Why::Offline)),
            silent: asked.map(|slot| lock(&slot.from).host.clone()),
            now,
        }
    }
}

impl Slot {
    /// None as long as it waits for its turn.
    fn shown(&self) -> Option<Arriving> {
        let from = lock(&self.from);
        let stuck = from.stuck();
        (from.has_answered || stuck.is_some()).then(|| Arriving {
            host: from.host.clone(),
            stuck,
            name: self.file.name(),
            bytes: self.bytes.load(Relaxed),
            of_bytes: self.of_bytes.load(Relaxed),
        })
    }
}

/// What one file has in the numbers of all. However often it is begun again,
/// it counts once.
pub(super) struct Share<'m, 'w> {
    pub(super) meter: &'m Meter<'w>,
    slot: Arc<Slot>,
    /// What of it is here, and the most there ever was.
    bytes: u64,
    most: u64,
    of_bytes: u64,
}

impl Drop for Share<'_, '_> {
    fn drop(&mut self) {
        lock(&self.meter.under_way).retain(|slot| !Arc::ptr_eq(slot, &self.slot));
    }
}

impl Share<'_, '_> {
    /// Where it is asked for next.
    pub(super) fn turns_to(&self, host: &str) {
        let mut from = lock(&self.slot.from);
        if *from.host != *host {
            from.host = host.into();
        }
    }

    /// Its site has to send something of it now.
    pub(super) fn is_asked_for(&self) {
        if !self.slot.is_asked_for.swap(true, Relaxed) {
            // Before that nobody could hear anything.
            self.meter.heard.store(self.meter.since(), Relaxed);
        }
    }

    /// Its site has nothing more to do with it.
    pub(super) fn is_here(&self) {
        self.slot.is_asked_for.store(false, Relaxed);
    }

    /// It begins to come.
    pub(super) fn is_answered(&self) {
        self.meter.answered.store(self.meter.since(), Relaxed);
        let mut from = lock(&self.slot.from);
        (from.has_answered, from.stuck) = (true, None);
    }

    /// The most of it that ever was here.
    pub(super) fn most(&self) -> u64 {
        self.most
    }

    /// Bytes that came over the network.
    pub(super) fn came(&mut self, bytes: u64) {
        let (meter, at) = (self.meter, self.meter.since());
        meter.wire.fetch_add(bytes, Relaxed);
        meter.heard.store(at, Relaxed);
        meter.answered.store(at, Relaxed);
        self.is_at(self.bytes + bytes);
        meter.tell(meter.waits.swap(false, Relaxed));
    }

    /// So much of it is here now.
    pub(super) fn has(&mut self, bytes: u64) {
        self.is_at(bytes);
        self.meter.tell(false);
    }

    fn is_at(&mut self, bytes: u64) {
        let meter = self.meter;
        let lacked = self.most - self.bytes;
        self.bytes = bytes;
        meter
            .bytes
            .fetch_add(bytes.saturating_sub(self.most), Relaxed);
        self.most = self.most.max(bytes);
        let lacks = self.most - bytes;
        meter.twice.fetch_add(lacks.saturating_sub(lacked), Relaxed);
        meter.twice.fetch_sub(lacked.saturating_sub(lacks), Relaxed);
        self.slot.bytes.store(bytes, Relaxed);
    }

    /// It is so large: more than its list said, or than was known.
    pub(super) fn is_of(&mut self, bytes: u64) {
        let more = bytes.saturating_sub(self.of_bytes);
        self.meter.of_bytes.fetch_add(more, Relaxed);
        self.of_bytes += more;
        self.slot.of_bytes.store(self.of_bytes, Relaxed);
    }

    /// It did not come, or not all of it.
    pub(super) fn failed(&self, fail: &Fail) {
        self.is_stuck(match fail {
            Fail::Paused(error, until) => Some(Why::of(error, Some(*until))),
            Fail::Again(error) | Fail::Never(error) => Some(Why::of(error, None)),
            // It is waited for as before.
            Fail::Silent(_) => None,
        });
    }

    /// All of it came, and it is another file.
    pub(super) fn was_wrong(&self) {
        self.is_stuck(Some(Why::Wrong));
    }

    fn is_stuck(&self, why: Option<Why>) {
        let at = self.meter.since();
        if !matches!(why, None | Some(Why::Offline)) {
            self.meter.answered.store(at, Relaxed);
        }
        let mut from = lock(&self.slot.from);
        (from.stuck, from.since) = (why, at);
    }

    /// It is asked for once more.
    pub(super) fn asked_again(&self) {
        self.meter.again.fetch_add(1, Relaxed);
        let Some(why) = lock(&self.slot.from).stuck else {
            return;
        };
        let name = self.slot.file.name();
        let mut failed = lock(&self.meter.failed);
        let before = failed.iter().position(|one| one.name == name);
        let times = before.map_or(0, |at| failed.remove(at).times) + 1;
        failed.push(Again { name, why, times });
        if failed.len() > LAST {
            failed.remove(0);
        }
    }

    /// It doesn't come from here after all. What came of it was in vain, and
    /// it is still missing.
    pub(super) fn gives_up(self) {
        let meter = self.meter;
        meter.bytes.fetch_sub(self.most, Relaxed);
        meter.twice.fetch_sub(self.most - self.bytes, Relaxed);
    }

    /// All of it is here.
    pub(super) fn end(self) {
        let meter = self.meter;
        let is_counted = self.slot.file.is_counted;
        {
            let mut arrived = lock(&meter.arrived);
            if arrived.len() == LAST {
                arrived.pop_front();
            }
            arrived.push_back(Arrived {
                name: self.slot.file.name(),
                bytes: self.bytes,
                at: Instant::now(),
            });
        }
        drop(self);
        meter.files.fetch_add(u32::from(is_counted), Relaxed);
        meter.tell(meter.open.fetch_sub(1, Relaxed) == 1);
    }
}
