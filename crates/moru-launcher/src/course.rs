//! How far everything is that an installation or a start goes through, out of
//! what it says on the way.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::blocked::ByHand;
use crate::loader::LoaderKind;
use crate::progress::{Amount, Getting, Lot, Stage};

/// What it goes through, in the order a person is told. Some of it runs side
/// by side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// What comes over the network. The pack's own file is read through after
    /// that, and some loaders have to be put together.
    Get(Lot),
    /// Worlds are copied before anything can happen to them.
    BackUp,
    /// Files go into the pack's folder.
    Place,
}

/// How far one of them is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    pub step: Step,
    pub have: Amount,
    pub of: Amount,
    /// Of a loader that is put together: how many of its steps are done.
    pub built: Option<(u32, u32)>,
    pub is_done: bool,
    began: Option<Instant>,
    ended: Option<Instant>,
}

/// All of them together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Course {
    steps: Vec<Passage>,
    getting: Getting,
    /// The pack's own file is being read through.
    is_opening: bool,
    /// It is being asked for what the game and this loader take, since then.
    listing: Option<(LoaderKind, Instant)>,
    /// Nothing goes on before a game is closed.
    is_held_up: bool,
    by_hand: Arc<[ByHand]>,
    /// Since when all of those are here.
    all_found: Option<Instant>,
}

impl Passage {
    fn new(step: Step) -> Self {
        Self {
            step,
            have: Amount::default(),
            of: Amount::default(),
            built: None,
            is_done: false,
            began: None,
            ended: None,
        }
    }

    /// How long it took, or has taken until `now`. None for what has not
    /// begun, and for what was done before anybody looked.
    pub fn took(&self, now: Instant) -> Option<Duration> {
        let ended = self.ended.unwrap_or(now);
        Some(ended.saturating_duration_since(self.began?))
    }

    pub fn is_under_way(&self) -> bool {
        self.began.is_some() && !self.is_done
    }

    fn begins(&mut self, at: Instant) {
        self.began.get_or_insert(at);
    }

    fn ends(&mut self, at: Instant) {
        if !std::mem::replace(&mut self.is_done, true) {
            self.ended = Some(at);
        }
    }

    fn goes_on(&mut self) {
        (self.is_done, self.ended) = (false, None);
    }
}

impl Course {
    /// In the order a person is told.
    pub fn steps(&self) -> &[Passage] {
        &self.steps
    }

    pub fn step(&self, step: Step) -> Option<&Passage> {
        self.steps.iter().find(|one| one.step == step)
    }

    pub fn getting(&self) -> &Getting {
        &self.getting
    }

    pub fn is_opening(&self) -> bool {
        self.is_opening
    }

    /// Which loader is asked for what it takes, and since when.
    pub fn listing(&self) -> Option<(LoaderKind, Instant)> {
        self.listing
    }

    /// Whether it waits for a game that runs to be closed.
    pub fn is_held_up(&self) -> bool {
        self.is_held_up
    }

    /// The files the person gets himself, also those that are here by now.
    pub fn by_hand(&self) -> &[ByHand] {
        &self.by_hand
    }

    /// Since when all of them are here. None as long as one is missing, and
    /// where there never was one.
    pub fn all_found(&self) -> Option<Instant> {
        self.all_found
    }

    /// The one to name where there is room for one: the first that is not done.
    pub fn now(&self) -> Option<&Passage> {
        let mut open = self.steps.iter().filter(|step| !step.is_done);
        // A loader may have to wait for the game's files.
        let goes =
            |step: &&Passage| step.have != step.of || step.built.is_none_or(|(done, _)| done > 0);
        open.clone().find(goes).or_else(|| open.next())
    }

    /// How far all of it is, in percent: by what comes, which is what takes
    /// the time. It is a hundred only when there is nothing left to do, and
    /// nobody but who does it knows that.
    pub fn percent(&self) -> f32 {
        let part = |have: u64, of: u64| 100. * have as f32 / of.max(1) as f32;
        let (have, of) = (self.getting.have.bytes(), self.getting.of.bytes());
        let percent = match (of, self.getting.is_open) {
            // What comes after the pack's own file is most of it.
            (1.., true) => part(have, of) / 20.,
            (1.., false) => part(have, of),
            (0, _) => {
                let last = self.steps.last();
                last.map_or(0., |last| match last.of.bytes {
                    0 => part(last.have.count.into(), last.of.count.into()),
                    of => part(last.have.bytes, of),
                })
            }
        };
        percent.min(99.)
    }

    fn at(&mut self, step: Step) -> &mut Passage {
        let at = match self.steps.binary_search_by_key(&step, |one| one.step) {
            Ok(at) => at,
            Err(at) => {
                self.steps.insert(at, Passage::new(step));
                at
            }
        };
        &mut self.steps[at]
    }

    /// Hears what is said at the moment `at`.
    pub fn hear(&mut self, stage: Stage, at: Instant) {
        self.is_held_up = stage == Stage::Waiting;
        match stage {
            Stage::Waiting => {}
            Stage::ByHand(files) => {
                let is_all = files.iter().all(|file| file.is_here);
                self.all_found = is_all.then_some(at);
                self.by_hand = files;
            }
            Stage::Getting(getting) => {
                self.is_opening = false;
                self.listing = self.listing.filter(|_| getting.is_listing);
                for lot in Lot::ALL {
                    if getting.of[lot] != Amount::default() {
                        self.has_come(lot, &getting, at);
                    }
                }
                self.getting = *getting;
            }
            Stage::Opening => {
                self.is_opening = true;
                let pack = self.at(Step::Get(Lot::Pack));
                pack.begins(at);
                pack.goes_on();
            }
            Stage::Listing(loader) => {
                (self.is_opening, self.listing) = (false, Some((loader, at)));
            }
            Stage::Building { done, of } => {
                let loader = self.at(Step::Get(Lot::Loader));
                loader.built = Some((done, of));
                if done > 0 || loader.have == loader.of {
                    loader.begins(at);
                }
                match done == of {
                    true => loader.ends(at),
                    false => loader.goes_on(),
                }
            }
            Stage::BackingUp { bytes, of } => {
                let count = 0;
                let backup = self.at(Step::BackUp);
                backup.have = Amount { count, bytes };
                backup.of = Amount { count, bytes: of };
                backup.begins(at);
                if bytes == of {
                    backup.ends(at);
                }
            }
            Stage::Placing { done, of } => {
                let bytes = 0;
                let place = self.at(Step::Place);
                // Several are at it, and one may be heard late.
                let count = place.have.count.max(done);
                place.have = Amount { count, bytes };
                place.of = Amount { count: of, bytes };
                place.begins(at);
            }
            // These are no parts of anything larger.
            Stage::Packing { bytes, of } | Stage::Moving { bytes, of } => {
                let count = 0;
                let place = self.at(Step::Place);
                place.have = Amount { count, bytes };
                place.of = Amount { count, bytes: of };
                place.begins(at);
            }
        }
    }

    fn has_come(&mut self, lot: Lot, getting: &Getting, at: Instant) {
        let (have, of) = (getting.have[lot], getting.of[lot]);
        let step = self.at(Step::Get(lot));
        let is_new = step.of == Amount::default();
        // What is here from the start tells nothing about how long it took.
        if !is_new && have != step.have {
            step.begins(at);
        }
        (step.have, step.of) = (have, of);
        let is_built = step.built.is_none_or(|(done, of)| done == of);
        if have == of && is_built {
            step.ends(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Lots;

    fn amount(count: u32, bytes: u64) -> Amount {
        Amount { count, bytes }
    }

    fn getting(have: Lots) -> Stage {
        let of = Lots {
            pack: amount(1, 100),
            mods: amount(10, 800),
            loader: amount(3, 100),
            ..Lots::default()
        };
        Stage::Getting(Box::new(Getting {
            of,
            have,
            ..Getting::default()
        }))
    }

    #[test]
    fn each_step_has_its_own_numbers_and_time() {
        let began = Instant::now();
        let after = |seconds| began + Duration::from_secs(seconds);
        let took = |course: &Course, lot, now| {
            let step = course.step(Step::Get(lot)).unwrap();
            (
                step.is_done,
                step.took(after(now)).map(|took| took.as_secs()),
            )
        };
        let mut course = Course::default();
        let mut have = Lots::default();
        course.hear(getting(have), after(0));
        assert_eq!(took(&course, Lot::Pack, 1), (false, None));
        have.pack.bytes = 40;
        course.hear(getting(have), after(1));
        assert_eq!(course.percent(), 4.);
        have.pack = amount(1, 100);
        course.hear(getting(have), after(5));
        // It is here, and somebody has to read what is in it.
        course.hear(Stage::Opening, after(5));
        assert!(course.is_opening());
        assert_eq!(took(&course, Lot::Pack, 6), (false, Some(5)));
        course.hear(Stage::Listing(LoaderKind::Forge), after(6));
        assert_eq!(course.listing(), Some((LoaderKind::Forge, after(6))));
        assert!(!course.is_opening());
        have.mods.count = 2;
        course.hear(getting(have), after(7));
        assert_eq!(course.listing(), None);
        assert_eq!(took(&course, Lot::Pack, 9), (true, Some(6)));
        assert_eq!(course.now().unwrap().step, Step::Get(Lot::Mods));

        // The loader is put together while the mods still come.
        course.hear(Stage::Building { done: 0, of: 2 }, after(7));
        have.loader = amount(3, 100);
        have.mods.bytes = 400;
        course.hear(getting(have), after(10));
        assert!(!took(&course, Lot::Loader, 10).0);
        course.hear(Stage::Building { done: 1, of: 2 }, after(12));
        course.hear(Stage::Building { done: 2, of: 2 }, after(20));
        assert_eq!(took(&course, Lot::Loader, 30), (true, Some(10)));
        assert_eq!(course.percent(), 60.);
        have.mods = amount(10, 800);
        course.hear(getting(have), after(30));
        assert_eq!((course.percent(), course.now()), (99., None));
        course.hear(Stage::Placing { done: 64, of: 90 }, after(31));
        course.hear(Stage::Placing { done: 32, of: 90 }, after(31));
        let place = course.steps().last().unwrap();
        assert_eq!((place.step, place.have.count), (Step::Place, 64));
        assert!(place.is_under_way());
    }

    #[test]
    fn what_was_done_another_day_has_no_time() {
        let began = Instant::now();
        let mut course = Course::default();
        let have = Lots {
            pack: amount(1, 100),
            mods: amount(3, 200),
            ..Lots::default()
        };
        course.hear(getting(have), began);
        assert_eq!(course.percent(), 30.);
        let pack = course.step(Step::Get(Lot::Pack)).unwrap();
        assert!(pack.is_done && pack.took(began).is_none());
        assert!(!course.step(Step::Get(Lot::Mods)).unwrap().is_under_way());
    }

    #[test]
    fn where_nothing_has_to_come_the_files_say_how_far_it_is() {
        let mut course = Course::default();
        course.hear(Stage::Getting(Box::default()), Instant::now());
        assert_eq!(course.percent(), 0.);
        course.hear(Stage::Placing { done: 45, of: 90 }, Instant::now());
        assert_eq!(course.percent(), 50.);
    }
}
