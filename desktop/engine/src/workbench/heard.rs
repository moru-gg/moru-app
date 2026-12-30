//! How far a job is, from what its runs say.

use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant, SystemTime},
};

use gpui::SharedString;
use moru_core::placeholder::outline;
use moru_translate::{
    LaneEvent, Stage, TextKind,
    model::fallback::{ChainRole, ModelSwitch},
};
use moru_workbench::data::{FileAtWork, Live, Part, PartState, Progress};
use serde::{Deserialize, Serialize};
use translator::{Now, RunSays};

use super::say;

const LINES_KEPT: usize = 60;
const PARTS: usize = 8;
/// So much of the names is through once all are given: they are read over then, which counts as one step and takes as long.
const NAMES_GIVEN: f32 = 0.6;
/// The time that is left has to grow by so much before it says so.
const NOISE: f64 = 1.6;

/// What each part takes of a job's time, about, where nobody has reckoned it for this one.
fn usual(part: Part) -> f32 {
    match part {
        Part::Pictures => 10.,
        Part::Brief => 3.,
        // Names wait for each other, and lines don't.
        Part::Terms => 24.,
        Part::Translate => 38.,
        Part::Review => 18.,
        Part::Redo => 4.,
        Part::Place => 2.,
        Part::Share => 1.,
    }
}

fn part_of(stage: Stage) -> Part {
    match stage {
        Stage::Pictures => Part::Pictures,
        Stage::Brief => Part::Brief,
        Stage::Terms => Part::Terms,
        Stage::Translate => Part::Translate,
        Stage::Review => Part::Review,
        Stage::Redo => Part::Redo,
    }
}

/// What is remembered of a job while the program is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    pub progress: f32,
    /// The part it was at, by its place among all.
    at: Option<u8>,
    counts: [Option<(usize, usize)>; PARTS],
    /// How long all of it was said to take, and how many seconds each part.
    #[serde(default)]
    minutes: Option<f32>,
    #[serde(default)]
    takes: Option<[f32; PARTS]>,
    /// How many percent of the pack spoke the language before it.
    #[serde(default)]
    before: Option<u8>,
    /// How many minutes it was at work.
    #[serde(default)]
    took: f32,
    #[serde(default)]
    is_over: bool,
}

impl Kept {
    /// What has to be another for it to be written down again.
    pub fn stands(&self) -> (u8, bool) {
        ((self.progress * 100.) as u8, self.is_over)
    }
}

const ALL: [Part; PARTS] = [
    Part::Pictures,
    Part::Brief,
    Part::Terms,
    Part::Translate,
    Part::Review,
    Part::Redo,
    Part::Place,
    Part::Share,
];

/// A run that goes on.
struct Run {
    /// For who wants to tell it something.
    control: String,
    since: SystemTime,
    began: Instant,
}

#[derive(Default)]
pub(super) struct Heard {
    /// Of the whole job. It only grows, also when the job stops and goes on.
    pub progress: Option<f32>,
    pub at: Option<Part>,
    counts: [Option<(usize, usize)>; PARTS],
    /// The requests that are out, by the files they are for.
    out: BTreeMap<u64, SharedString>,
    files: BTreeMap<SharedString, (usize, usize)>,
    /// The kind of text it got through with last, and the one a game has already.
    through: Option<TextKind>,
    pub shown: Option<TextKind>,
    pub live: VecDeque<Live>,
    /// The words of all lines that were on the page, and of those that were changed.
    seen: HashSet<u64>,
    changed: HashSet<u64>,
    lines: u64,
    pub spent: f64,
    run: Option<Run>,
    pub at_once: Option<usize>,
    pub slowed: Option<usize>,
    /// The model that has taken over for the rest of the run, by its id.
    pub switched: Option<String>,
    pub is_over: bool,
    /// How many minutes all of it was said to take, before it began, and how many seconds of that each part.
    expects: Option<f32>,
    takes: Option<[f32; PARTS]>,
    pub minutes_left: Option<f64>,
    /// How many minutes the runs before this one took.
    took: f32,
    /// How many percent of the pack spoke the language before it.
    pub before: Option<u8>,
    /// Since when it is translated, and how far it was then.
    from: Option<(Instant, f32)>,
}

impl Heard {
    pub(super) fn from_before(kept: Kept) -> Self {
        Self {
            progress: Some(kept.progress),
            at: kept.at.and_then(|at| ALL.get(usize::from(at)).copied()),
            counts: kept.counts,
            expects: kept.minutes,
            takes: kept.takes,
            before: kept.before,
            took: kept.took,
            is_over: kept.is_over,
            ..Self::default()
        }
    }

    /// It is through and has more to do now: that counts from the start.
    pub(super) fn once_more(&self) -> Self {
        Self {
            before: self.before,
            took: self.took,
            ..Self::default()
        }
    }

    /// `minutes`: what the person was told all of it would take. `parts`: the seconds of each.
    pub(super) fn expect(&mut self, minutes: (f64, f64), parts: &[(Stage, f64)]) {
        // The longer of the two is for one that is held up.
        self.expects = Some(minutes.0 as f32);
        let mut takes = [0.; PARTS];
        for (stage, seconds) in parts {
            takes[part_of(*stage) as usize] += *seconds as f32;
        }
        self.takes = (!parts.is_empty()).then_some(takes);
        self.reckon(Instant::now());
    }

    pub(super) fn keep(&self) -> Option<Kept> {
        Some(Kept {
            progress: self.progress?,
            at: self.at.map(|at| at as u8),
            counts: self.counts,
            minutes: self.expects,
            takes: self.takes,
            before: self.before,
            took: self.minutes(),
            is_over: self.is_over,
        })
    }

    pub(super) fn count(&self, part: Part) -> Option<(usize, usize)> {
        self.counts[part as usize]
    }

    pub(super) fn has_pictures(&self) -> bool {
        self.count(Part::Pictures).is_some() || self.at == Some(Part::Pictures)
    }

    pub(super) fn control(&self) -> Option<&str> {
        self.run.as_ref().map(|run| &*run.control)
    }

    /// When the job that goes on now would have begun, had it never stood still.
    pub(super) fn since(&self) -> Option<SystemTime> {
        let before = Duration::from_secs_f32(self.took * 60.);
        self.run.as_ref()?.since.checked_sub(before)
    }

    /// How long it was at work until now.
    pub(super) fn minutes(&self) -> f32 {
        let now = self.run.as_ref().map(|run| run.began.elapsed());
        self.took + now.unwrap_or_default().as_secs_f32() / 60.
    }

    /// What it has so far is in the game.
    pub(super) fn is_shown(&mut self) {
        self.shown = self.through.or(self.shown);
    }

    /// The files with a request out, and how far each is.
    pub(super) fn files(&self) -> Vec<FileAtWork> {
        let mut files: Vec<FileAtWork> = Vec::new();
        for file in self.out.values() {
            if let Some(&(done, total)) = self.files.get(file)
                && !files.iter().any(|known| known.path == *file)
            {
                files.push(FileAtWork {
                    path: file.clone(),
                    done,
                    total,
                });
            }
        }
        files
    }

    /// The job's own `parts`, as far as they are.
    pub(super) fn parts(&self, parts: &[Part], is_over: bool) -> Vec<PartState> {
        let at = self.at.map(|at| at as usize);
        let state = |part: &Part| {
            let place = *part as usize;
            let state = match at {
                _ if is_over => Progress::Done,
                Some(at) if place < at => Progress::Done,
                Some(at) if place == at => Progress::Doing,
                _ => Progress::Todo,
            };
            PartState { part: *part, state }
        };
        parts.iter().map(state).collect()
    }

    /// `parts`: those the job goes through.
    pub(super) fn hear(&mut self, says: &RunSays, parts: &[Part], now: Instant) {
        let event = match says {
            RunSays::Job { job, control_id } => {
                self.begin(control_id, job.max_concurrent, now);
                return self.reckon(now);
            }
            RunSays::Lane(event) => event,
        };
        match event {
            LaneEvent::Stage { stage, done, total } => {
                let part = part_of(*stage);
                let count = &mut self.counts[part as usize];
                // A run that goes on counts from nothing what the ones before it have done.
                let known = count.filter(|(_, of)| of == total);
                let before = known.map_or(0, |(before, _)| before);
                *count = Some((before.max(*done), *total));
                self.reach(part);
            }
            LaneEvent::BatchStarted {
                request_id,
                file,
                stage,
                ..
            } => {
                self.out.insert(*request_id, file.clone().into());
                self.reach(say::part(*stage));
                self.from
                    .get_or_insert((now, self.progress.unwrap_or_default()));
            }
            LaneEvent::BatchFinished { request_id, .. } => {
                self.out.remove(request_id);
            }
            LaneEvent::Progress { file, done, total } => {
                let was = self.files.insert(file.clone().into(), (*done, *total));
                let was_left = was.is_some_and(|(done, all)| done < all);
                if was_left && done >= total {
                    self.get_through(TextKind::of(file));
                }
            }
            LaneEvent::EntryDone {
                file,
                key,
                source,
                translated,
            } => self.show(file, key, source, translated, false),
            LaneEvent::Corrected {
                file,
                key,
                source,
                after,
                ..
            } => self.show(file, key, source, after, true),
            LaneEvent::Usage { usage } => {
                self.spent = usage.cost;
                return;
            }
            LaneEvent::Throttled { until_ms, at_once } => {
                let is_back = until_ms.is_none() && self.at_once.is_some_and(|all| *at_once >= all);
                self.slowed = (!is_back).then_some(*at_once);
                return;
            }
            LaneEvent::ModelSwitched {
                switch: ModelSwitch { role, to, .. },
            } => {
                // The one that translates is what somebody watches.
                if *role == ChainRole::Translate {
                    self.switched = Some(to.clone());
                }
                return;
            }
            LaneEvent::Paused { .. } => return self.out.clear(),
            LaneEvent::Preparing { .. }
            | LaneEvent::Plan { .. }
            | LaneEvent::Brief { .. }
            | LaneEvent::Named { .. }
            | LaneEvent::TermMessage { .. }
            | LaneEvent::EntryFailed { .. }
            | LaneEvent::RemoteBatches { .. }
            | LaneEvent::BudgetWait { .. }
            | LaneEvent::SubmitWait { .. }
            | LaneEvent::RemoteUnverified { .. } => return,
        }
        let far = self.far(parts);
        self.progress = Some(self.progress.unwrap_or_default().max(far));
        self.reckon(now);
    }

    /// The run ended: nothing is out any more. The job may only be paused or wait for a limit, and goes on from here then.
    pub(super) fn end(&mut self, now: &Now) {
        self.is_over = *now == Now::Done;
        self.took = self.minutes();
        (self.run, self.switched) = (None, None);
        self.out.clear();
        self.slowed = None;
        self.minutes_left = None;
    }

    fn begin(&mut self, control: &str, at_once: usize, now: Instant) {
        self.took = self.minutes();
        self.run = Some(Run {
            control: control.to_owned(),
            since: SystemTime::now(),
            began: now,
        });
        self.out.clear();
        self.files.clear();
        self.through = None;
        (self.slowed, self.switched) = (None, None);
        self.at_once = Some(at_once);
        (self.from, self.minutes_left) = (None, None);
        // Of one that goes on it is known how much is left.
        self.reckon(now);
    }

    /// One more file of this kind is done. A game gets all of a kind together.
    fn get_through(&mut self, kind: TextKind) {
        let mut files = self.files.iter();
        let is_left = files.any(|(file, (done, all))| done < all && TextKind::of(file) == kind);
        if !is_left {
            self.through = Some(kind);
        }
    }

    /// What a part takes of the job's time: the bar moves with the clock, not with the count of parts.
    fn share(&self, part: Part) -> f32 {
        match &self.takes {
            // What needs no AI is over in a moment.
            Some(takes) => takes[part as usize].max(1.),
            None => usual(part),
        }
    }

    /// How far along the whole job is. Every number in it was counted.
    fn far(&self, parts: &[Part]) -> f32 {
        let (mut all, mut sum) = (0., 0.);
        for PartState { part, state } in self.parts(parts, false) {
            let share = self.share(part);
            all += share;
            sum += share
                * match (state, self.count(part)) {
                    (Progress::Done, _) => 1.,
                    (_, Some((done, of))) if part == Part::Terms && done < of => {
                        done as f32 / of as f32 * NAMES_GIVEN
                    }
                    (_, Some((done, of))) if of > 0 => (done as f32 / of as f32).min(1.),
                    _ => 0.,
                };
        }
        if all > 0. { sum / all } else { 0. }
    }

    /// A question about a name in the middle of the lines doesn't take the job back.
    fn reach(&mut self, part: Part) {
        if self.at.is_none_or(|at| part as usize > at as usize) {
            self.at = Some(part);
        }
    }

    /// Puts a line on top as somebody reads it in the game. Each is there once: the same words again, or with only
    /// another number in them, would look as if nothing went on.
    fn show(&mut self, file: &str, key: &str, source: &str, text: &str, is_fixed: bool) {
        let (source, text) = (outline(source), outline(text));
        let (Some(from), Some(into)) = (words(&source), words(&text)) else {
            return;
        };
        let is_new = match is_fixed {
            false => from != into && !self.seen.contains(&from) && !self.seen.contains(&into),
            true => self.changed.insert(from),
        };
        if !is_new {
            return;
        }
        self.seen.extend([from, into]);
        // One that was changed takes the place of what it was before.
        self.live.retain(|line| words(&line.source) != Some(from));
        self.lines += 1;
        self.live.push_front(Live {
            id: self.lines,
            kind: say::kind(TextKind::of_line(file, key)),
            file: file.to_owned().into(),
            source: source.into(),
            text: text.into(),
        });
        self.live.truncate(LINES_KEPT);
    }

    /// How long it will still take. What was said before it began counts less and less, the more there is to measure.
    fn reckon(&mut self, now: Instant) {
        let done = self.progress.unwrap_or_default();
        let said = self.expects.map(|whole| f64::from(whole * (1. - done)));
        let measured = self.from.and_then(|(since, from)| {
            let (took, gained) = (now.duration_since(since), done - from);
            let is_enough = took > Duration::from_secs(20) && gained > 0.02;
            is_enough.then(|| {
                let left = f64::from((1. - done) / gained) * took.as_secs_f64() / 60.;
                (left, f64::from(gained))
            })
        });
        let left = match (said, measured) {
            // Slower than it was thought to be, that counts by and by. Faster, it says nothing of the parts to come.
            (Some(said), Some((left, weight))) => said + (left - said).max(0.) * weight,
            (None, Some((left, _))) => left,
            (Some(said), None) => said,
            (None, None) => return,
        };
        // A number that goes up and down with every line says nothing: it grows only where it was really wrong.
        let before = self.minutes_left;
        let is_noise = before.is_some_and(|before| left > before && left < before * NOISE);
        if !is_noise {
            self.minutes_left = Some(left);
        }
    }
}

/// What a line says, whatever numbers and signs are in it. None for one without a word.
fn words(line: &str) -> Option<u64> {
    let letters = line.chars().filter(|letter| letter.is_alphabetic());
    let mut letters = letters.flat_map(char::to_lowercase).peekable();
    letters.peek()?;
    let mut words = DefaultHasher::new();
    letters.for_each(|letter| letter.hash(&mut words));
    Some(words.finish())
}

#[cfg(test)]
mod tests {
    use translator::WaitsFor;

    use super::*;

    const PARTS: [Part; 5] = [
        Part::Brief,
        Part::Terms,
        Part::Translate,
        Part::Review,
        Part::Redo,
    ];

    fn stage(stage: Stage, done: usize, total: usize) -> RunSays {
        RunSays::Lane(LaneEvent::Stage { stage, done, total })
    }

    #[test]
    fn it_only_goes_forward() {
        let mut heard = Heard::default();
        let now = Instant::now();
        heard.hear(&stage(Stage::Translate, 50, 100), &PARTS, now);
        let half = heard.progress.unwrap();
        assert!((0.3..0.7).contains(&half), "{half}");
        // Names are talked about in the middle of the lines, and a run that goes on begins with its counts at nothing.
        heard.hear(&stage(Stage::Terms, 1, 9), &PARTS, now);
        heard.hear(&stage(Stage::Translate, 0, 100), &PARTS, now);
        assert_eq!(heard.at, Some(Part::Translate));
        assert_eq!(heard.progress, Some(half));
        heard.hear(&stage(Stage::Redo, 1, 1), &PARTS, now);
        assert!(heard.progress.unwrap() > 0.99);
    }

    #[test]
    fn a_job_that_goes_on_stands_where_it_was_paused() {
        let mut heard = Heard::default();
        let now = Instant::now();
        let stands = |heard: &Heard| (heard.progress.unwrap(), heard.count(Part::Translate));
        heard.hear(&stage(Stage::Translate, 50, 100), &PARTS, now);
        let paused = stands(&heard);
        let limit = Now::Waiting {
            why: WaitsFor::Limit,
            at_ms: 0,
            sure: true,
            error: None,
        };
        for stands_still in [limit, Now::Paused { why: None }, Now::Stopped] {
            heard.end(&stands_still);
            assert!(!heard.is_over, "{stands_still:?}");
        }
        heard.begin("run", 8, now);
        assert_eq!(stands(&heard), paused);
        for done in [0, 20, 50] {
            heard.hear(&stage(Stage::Translate, done, 100), &PARTS, now);
            assert_eq!(stands(&heard), paused);
        }
        heard.hear(&stage(Stage::Translate, 60, 100), &PARTS, now);
        assert_eq!(heard.count(Part::Translate), Some((60, 100)));
        assert!(heard.progress.unwrap() > paused.0);
        // The pack has more lines than it had: they are counted anew, and the whole still doesn't go back.
        let far = heard.progress;
        heard.hear(&stage(Stage::Translate, 60, 300), &PARTS, now);
        assert_eq!(heard.count(Part::Translate), Some((60, 300)));
        assert_eq!(heard.progress, far);
        heard.end(&Now::Done);
        assert!(heard.is_over);
    }

    #[test]
    fn what_was_kept_is_where_it_goes_on() {
        let mut heard = Heard::default();
        heard.hear(&stage(Stage::Translate, 50, 100), &PARTS, Instant::now());
        heard.expect((20., 60.), &[]);
        heard.took = 5.;
        let mut again = Heard::from_before(heard.keep().unwrap());
        assert_eq!(again.progress, heard.progress);
        assert_eq!(again.at, Some(Part::Translate));
        assert_eq!(again.count(Part::Translate), Some((50, 100)));
        // The time that was and the time that is left stand there at once.
        again.begin("another", 8, Instant::now());
        assert_eq!(again.minutes_left, heard.minutes_left);
        let since = again.since().unwrap().elapsed().unwrap();
        assert!((299..320).contains(&since.as_secs()), "{since:?}");
    }

    #[test]
    fn a_kind_is_in_the_game_once_all_its_files_are() {
        let mut heard = Heard::default();
        let mut told = |file: &str, done: usize, total: usize| {
            let far = RunSays::Lane(LaneEvent::Progress {
                file: file.into(),
                done,
                total,
            });
            heard.hear(&far, &PARTS, Instant::now());
            heard.is_shown();
            heard.shown
        };
        let (quests, more_quests) = (
            "config/ftbquests/quests/lang/en_us.snbt",
            "config/ftbquests/quests/chapters/a.snbt",
        );
        // Nothing of this one was left to do.
        assert_eq!(told("kubejs/startup_scripts/a.js", 0, 0), None);
        told(quests, 0, 9);
        told(more_quests, 0, 4);
        assert_eq!(told(quests, 9, 9), None);
        assert_eq!(told(more_quests, 4, 4), Some(TextKind::Quests));
        // The next kind has only begun.
        told("a.jar!/assets/a/lang/en_us.json", 0, 30);
        let begun = told("a.jar!/assets/a/lang/en_us.json", 3, 30);
        assert_eq!(begun, Some(TextKind::Quests));
    }

    #[test]
    fn only_the_time_it_was_at_work_counts() {
        let mut heard = Heard::default();
        let ago = |minutes: u64| Instant::now() - Duration::from_secs(minutes * 60);
        heard.begin("run", 8, ago(5));
        assert_eq!(heard.minutes().round(), 5.);
        heard.end(&Now::Paused { why: None });
        heard.begin("another", 8, ago(3));
        heard.progress = Some(1.);
        heard.end(&Now::Done);
        let kept = Heard::from_before(heard.keep().unwrap());
        assert_eq!(kept.minutes().round(), 8.);
        assert!(kept.is_over && kept.since().is_none());
    }

    #[test]
    fn a_time_stands_there_from_the_first_second() {
        let mut heard = Heard::default();
        heard.expect((20., 60.), &[]);
        assert_eq!(heard.minutes_left, Some(20.));
        let start = Instant::now();
        let at = |minutes: u64| start + Duration::from_secs(minutes * 60);
        heard.from = Some((start, 0.));
        // Nothing has come back yet: what was said still stands.
        heard.hear(&stage(Stage::Brief, 0, 1), &PARTS, at(1));
        assert_eq!(heard.minutes_left, Some(20.));
        // It is slower than that, which counts the more the further it is.
        let paces = |heard: &Heard, took: f64| {
            let done = f64::from(heard.progress.unwrap());
            (20. * (1. - done), took * (1. - done) / done)
        };
        heard.hear(&stage(Stage::Terms, 1, 2), &PARTS, at(8));
        let (said, own) = paces(&heard, 8.);
        let left = heard.minutes_left.unwrap();
        assert!(said < left && left < own, "{said} {left} {own}");
        heard.hear(&stage(Stage::Review, 50, 100), &PARTS, at(40));
        let (said, own) = paces(&heard, 40.);
        let left = heard.minutes_left.unwrap();
        assert!(
            said < left && own - left < left - said,
            "{said} {left} {own}"
        );
        // The computer was off: what is left of the first word stands there again.
        let mut later = Heard::from_before(heard.keep().unwrap());
        later.reckon(at(60));
        let (said, _) = paces(&later, 1.);
        assert!((later.minutes_left.unwrap() - said).abs() < 0.1);
    }

    #[test]
    fn a_quick_beginning_promises_nothing() {
        let mut heard = Heard::default();
        heard.expect((20., 60.), &[]);
        let start = Instant::now();
        heard.from = Some((start, 0.));
        let soon = start + Duration::from_secs(60);
        heard.hear(&stage(Stage::Translate, 10, 100), &PARTS, soon);
        let done = f64::from(heard.progress.unwrap());
        assert!((heard.minutes_left.unwrap() - 20. * (1. - done)).abs() < 0.1);
    }

    /// Two translations as they went through a ChatGPT plan: at which second, which part, and how far it was. The first had
    /// 3,822 lines, and choosing their names took it longer than anybody would think.
    #[test]
    fn the_time_that_is_left_does_not_grow_while_somebody_watches() {
        use Stage::*;
        const LARGE: &[(u64, Stage, usize, usize)] = &[
            (3, Pictures, 1, 80),
            (33, Pictures, 67, 80),
            (65, Pictures, 80, 80),
            (93, Brief, 1, 1),
            (121, Terms, 35, 635),
            (129, Terms, 635, 636),
            (252, Translate, 2, 3822),
            (282, Translate, 1304, 3822),
            (313, Translate, 2397, 3822),
            (343, Translate, 3261, 3822),
            (388, Translate, 3708, 3822),
            (479, Translate, 3754, 3822),
            (603, Translate, 3822, 3822),
            (616, Review, 1, 210),
            (647, Review, 76, 210),
            (678, Review, 112, 210),
            (709, Review, 150, 210),
            (737, Review, 210, 210),
            (745, Redo, 1, 13),
            (778, Redo, 11, 13),
            (789, Redo, 13, 13),
        ];
        const SMALL: &[(u64, Stage, usize, usize)] = &[
            (2, Brief, 1, 1),
            (52, Terms, 27, 28),
            (67, Translate, 16, 356),
            (81, Translate, 85, 356),
            (94, Translate, 171, 356),
            (106, Translate, 356, 356),
            (119, Review, 2, 21),
            (133, Review, 10, 21),
            (139, Review, 21, 21),
            (144, Redo, 1, 1),
        ];
        // What each part was reckoned to take, in seconds.
        let large = [
            (Pictures, 29.),
            (Brief, 19.),
            (Terms, 96.),
            (Translate, 160.),
            (Review, 103.),
            (Redo, 11.),
        ];
        let small = [
            (Brief, 3.),
            (Terms, 30.),
            (Translate, 50.),
            (Review, 26.),
            (Redo, 6.),
        ];
        for (run, takes) in [(LARGE, &large[..]), (SMALL, &small[..])] {
            let parts: Vec<_> = takes.iter().map(|(stage, _)| part_of(*stage)).collect();
            let whole = takes.iter().map(|(_, seconds)| seconds).sum::<f64>() / 60.;
            let start = Instant::now();
            let mut heard = Heard::default();
            heard.expect((whole, whole * 3.), takes);
            heard.from = Some((start, 0.));
            let end = run.last().unwrap().0;
            let mut said = heard.minutes_left.unwrap().ceil();
            for (second, at, done, total) in run {
                heard.hear(
                    &stage(*at, *done, *total),
                    &parts,
                    start + Duration::from_secs(*second),
                );
                let now = heard.minutes_left.unwrap().ceil().max(1.);
                assert!(now <= said, "{at:?} at {second} s: {said} and then {now}");
                said = now;
                let really = (end - second) as f64 / 60.;
                assert!(
                    (now - really).abs() < 1.5 + end as f64 / 60. / 2.5,
                    "{at:?} at {second} s: {now} and not {really}"
                );
            }
        }
    }

    #[test]
    fn a_line_is_seen_once_and_as_it_reads_in_the_game() {
        let mut heard = Heard::default();
        let done = |source: &str, translated: &str| {
            RunSays::Lane(LaneEvent::EntryDone {
                file: "a.snbt".into(),
                key: source.into(),
                source: source.into(),
                translated: translated.into(),
            })
        };
        for (source, translated) in [
            ("&eCrow's Guide, Page 8", "&e까마귀 안내서 8쪽"),
            ("&eCrow's Guide, Page 7", "&e까마귀 안내서 7쪽"),
            ("Deals %s damage\\nto &cGhouls&r", "&c구울&r에게 %s 피해"),
            // Another line with the same words in Korean, one that stays as it is, and one without a word.
            ("Hits Ghouls for %s", "구울에게 %s 피해"),
            ("Ghoul King", "Ghoul King"),
            ("&6★★★", "&6★★★"),
        ] {
            heard.hear(&done(source, translated), &PARTS, Instant::now());
        }
        let lines = |heard: &Heard| -> Vec<(String, String)> {
            let live = heard.live.iter();
            live.map(|line| (line.source.to_string(), line.text.to_string()))
                .collect()
        };
        let pair = |source: &str, text: &str| (source.to_owned(), text.to_owned());
        let ghouls = pair("Deals … damage to Ghouls", "구울에게 … 피해");
        let guide = pair("Crow's Guide, Page 8", "까마귀 안내서 8쪽");
        assert_eq!(lines(&heard), [ghouls.clone(), guide]);

        let corrected = |source: &str| {
            RunSays::Lane(LaneEvent::Corrected {
                file: "a.snbt".into(),
                key: source.into(),
                source: source.into(),
                before: Some("&e까마귀 안내서 8쪽".into()),
                after: "&e<까마귀 안내서 - 8쪽>".into(),
                category: moru_translate::review::FindingCategory::Terminology,
                reason: None,
            })
        };
        for page in 5..9 {
            let source = format!("&eCrow's Guide, Page {page}");
            heard.hear(&corrected(&source), &PARTS, Instant::now());
        }
        let fixed = pair("Crow's Guide, Page 5", "<까마귀 안내서 - 8쪽>");
        assert_eq!(lines(&heard), [fixed, ghouls]);
    }
}
