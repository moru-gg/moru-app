//! What takes a while. Downloads come one after the other, all else at once; each says how far it is, and can be paused,
//! begun again and given up.

use std::{
    collections::VecDeque,
    pin::Pin,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};
use moru_frame::Now;
use moru_launcher::{
    ByHand, CancellationToken, Course, Error, Getting, Launcher, Lot, Passage, Stage, Step, Tell,
    download::Why,
};
use tokio::sync::watch;

use crate::{Changed, Engine, ground::spawn, words};

/// How often a job is heard at most, and how often it is looked at when it says nothing: its times go on all the same.
pub(crate) const OFTEN: Duration = Duration::from_millis(125);
pub(crate) const SECOND: Duration = Duration::from_secs(1);
/// Over what time its speed is taken, and over what time the speed that says how long it will still take. That one is
/// longer, so that the time doesn't jump.
const LATELY: Duration = Duration::from_secs(4);
const STEADILY: Duration = Duration::from_secs(20);
/// How long something has to have come before anybody says when it will be here.
const MEASURED: Duration = Duration::from_secs(3);
/// How much of what came is remembered, and shown as a line.
const REMEMBERED: Duration = Duration::from_secs(60);
/// How far apart two guesses may be before the new one is said.
const CALM: Duration = Duration::from_secs(5);
/// How long it is still said that all files are here that the person had to get.
const FOUND: Duration = Duration::from_millis(900);
/// How long a loader's site may take before it is said that it is waited for.
const THINKS: Duration = Duration::from_secs(3);
/// How often it is looked how much room there still is while something comes.
const ROOM: Duration = Duration::from_secs(5);
const MB: u64 = 1024 * 1024;

pub type JobId = u64;

#[derive(Default)]
pub(crate) struct Jobs {
    all: Vec<Job>,
    last: JobId,
    /// How much room there is where packs are kept, in bytes, and when that was asked for last.
    pub(crate) room: Option<u64>,
    looked: Option<Instant>,
    /// How much of that moru could do without itself, once there wasn't enough.
    pub(crate) to_free: Option<u64>,
    /// Whether the CurseForge app is on this computer, once somebody has to get files from there.
    pub(crate) has_app: bool,
}

type Doing = Pin<Box<dyn Future<Output = Result<(), Error>>>>;
type Work = Arc<dyn Fn(Worker) -> Doing + Send + Sync>;
/// Is given the pack of the job, by its id.
type After = Rc<dyn Fn(&mut Engine, &str, &mut Context<Engine>)>;
type Failure = Rc<dyn Fn(&mut Engine, &Error, &mut Context<Engine>)>;

pub struct Job {
    pub id: JobId,
    /// The pack it is for, by its id; empty as long as there is none.
    pub pack: SharedString,
    /// The one it will be like: until it has a picture of its own, it is seen by that one's.
    pub(crate) like: SharedString,
    pub name: SharedString,
    /// Which version of it, where it is a version of something.
    pub version: SharedString,
    pub progress: Progress,
    pub far: Far,
    /// Whether it waits for others like it, and is among those the person looks after.
    pub is_download: bool,
    /// Nobody waits for it.
    is_quiet: bool,
    /// Everything it needs is on this computer.
    is_here: bool,
    /// Whether it says how far all of it is, also when it goes on another day.
    is_whole: bool,
    work: Work,
    made: Option<After>,
    then: Option<After>,
    given_up: Option<After>,
    failed: Option<Failure>,
    pub(crate) cancel: CancellationToken,
    /// Whether the CurseForge app was asked for what nobody else gives us.
    pub(crate) is_in_app: bool,
    /// Whether its work is being done, or is still coming to its end after it was stopped.
    is_at_work: bool,
    /// Cancelled once that is at its end.
    gone: CancellationToken,
    /// Since when that is so, and how long it was before.
    began: Option<Instant>,
    took: Duration,
}

#[derive(Clone, Debug, Default)]
pub enum Progress {
    /// For its turn.
    #[default]
    Waiting,
    Active,
    Paused,
    Failed(Arc<Error>),
    Done,
    /// The person doesn't want it any more, and it is still stopping. Nobody sees it.
    Leaving,
}

/// How far a job is.
#[derive(Debug, Default)]
pub struct Far {
    /// What it goes through, and how far each of that is.
    pub course: Course,
    /// The how manyth of several things it is at, from 0.
    pub at: usize,
    /// All of it together. It never goes back.
    pub percent: u8,
    /// Where it began this time: what is here already isn't counted again.
    from: u8,
    pub pace: Pace,
    /// When it will be through, as it was said last.
    ends: Option<Instant>,
    /// Since when a translation goes into it that was meant for it, and since when it is in.
    pub(crate) translation: Option<(Instant, Option<Instant>)>,
}

/// How fast it comes over the network.
#[derive(Debug, Default)]
pub struct Pace {
    /// When so many bytes had come, for as long as that is remembered.
    came: VecDeque<(Instant, u64)>,
    /// What had come before it was begun this time.
    before: u64,
    /// Since when something has come this time.
    since: Option<Instant>,
}

/// What the work of a job is given.
pub struct Worker {
    pub launcher: Launcher,
    pub cancel: CancellationToken,
    told: watch::Sender<Told>,
    tell: Box<dyn Fn(Stage) + Send + Sync>,
}

/// What the work of a job has said so far.
#[derive(Clone, Default)]
struct Told {
    course: Course,
    at: usize,
    /// Which part of the whole is being done, in percent.
    share: (f32, f32),
    made: Vec<String>,
    translation: Option<(Instant, Option<Instant>)>,
}

impl Told {
    /// How far it is where nothing is waited for but the files that come, in percent.
    fn files(&self) -> u8 {
        let getting = self.course.getting();
        let part = getting.have.bytes() as f32 / getting.of.bytes().max(1) as f32;
        let (from, to) = self.share;
        (from + (to - from) * part) as u8
    }
}

/// Tells how far something is that a screen waits for, and that isn't among the downloads.
pub(crate) struct Teller(watch::Sender<Told>);

impl Teller {
    pub fn tell(&self, stage: Stage) {
        self.0
            .send_modify(|told| told.course.hear(stage, Instant::now()));
    }

    /// What is told from now on is about this part of the whole, in percent.
    pub fn share(&self, from: f32, to: f32) {
        self.0.send_modify(|told| {
            told.share = (from, to);
            told.course = Course::default();
        });
    }
}

impl Worker {
    pub fn tell(&self) -> Tell<'_> {
        &*self.tell
    }

    /// What is told from now on is about the `at`th of several things, and about this part of the whole, in percent. As long
    /// as nobody says so, it is about all of it.
    pub fn share(&self, at: usize, from: f32, to: f32) {
        self.told.send_modify(|told| {
            told.at = at;
            told.share = (from, to);
            told.course = Course::default();
        });
    }

    /// Does what puts a translation in, and tells how long that takes.
    pub async fn translating<T>(&self, work: impl Future<Output = T>) -> T {
        let began = Instant::now();
        let tell = |ended| {
            self.told
                .send_modify(|told| told.translation = Some((began, ended)));
        };
        tell(None);
        let done = work.await;
        tell(Some(Instant::now()));
        done
    }

    /// There is a pack now that wasn't there before.
    pub fn made(&self, id: &str) {
        self.told.send_modify(|told| told.made.push(id.to_owned()));
    }
}

impl Job {
    /// `work` is begun once more when it is resumed or tried again, so it has to be something that goes on.
    pub fn new(
        pack: impl Into<SharedString>,
        name: impl Into<SharedString>,
        work: impl AsyncFn(Worker) -> Result<(), Error> + Send + Sync + 'static,
    ) -> Self {
        let work = Arc::new(work);
        Self {
            id: 0,
            pack: pack.into(),
            like: SharedString::default(),
            name: name.into(),
            version: SharedString::default(),
            progress: Progress::Waiting,
            far: Far::default(),
            is_download: false,
            is_quiet: false,
            is_here: false,
            is_whole: false,
            made: None,
            work: Arc::new(move |worker| {
                let work = work.clone();
                Box::pin(async move { work(worker).await })
            }),
            then: None,
            given_up: None,
            failed: None,
            cancel: CancellationToken::new(),
            is_in_app: false,
            is_at_work: false,
            gone: CancellationToken::new(),
            began: None,
            took: Duration::ZERO,
        }
    }

    pub fn version(mut self, version: impl Into<SharedString>) -> Self {
        self.version = version.into();
        self
    }

    pub fn like(mut self, pack: impl Into<SharedString>) -> Self {
        self.like = pack.into();
        self
    }

    /// One of those that come one after the other.
    pub fn download(mut self) -> Self {
        self.is_download = true;
        self.whole()
    }

    /// It comes when there is nothing else to do, and makes way for whatever somebody asks for.
    pub fn quiet(mut self) -> Self {
        self.is_quiet = true;
        self
    }

    pub fn is_quiet(&self) -> bool {
        self.is_quiet
    }

    /// Nothing of it comes over the network, so it doesn't wait for one.
    pub fn here(mut self) -> Self {
        self.is_here = true;
        self
    }

    /// It knows how far all of it is, also when it is begun again.
    pub fn whole(mut self) -> Self {
        self.is_whole = true;
        self
    }

    /// When there is a new pack among the packs, for each of them ([`Worker::made`]).
    pub fn made(self, made: impl Fn(&mut Engine, &str, &mut Context<Engine>) + 'static) -> Self {
        Self {
            made: Some(Rc::new(made)),
            ..self
        }
    }

    /// When it is through.
    pub fn then(self, then: impl Fn(&mut Engine, &str, &mut Context<Engine>) + 'static) -> Self {
        Self {
            then: Some(Rc::new(then)),
            ..self
        }
    }

    /// When it went wrong. It is off the list then: this is for what nobody could try again there.
    pub fn failed(
        self,
        failed: impl Fn(&mut Engine, &Error, &mut Context<Engine>) + 'static,
    ) -> Self {
        Self {
            failed: Some(Rc::new(failed)),
            ..self
        }
    }

    /// When the person doesn't want it any more: puts away what there is of it.
    pub fn given_up(
        self,
        given_up: impl Fn(&mut Engine, &str, &mut Context<Engine>) + 'static,
    ) -> Self {
        Self {
            given_up: Some(Rc::new(given_up)),
            ..self
        }
    }

    /// It ends as soon as it can, as if it had failed.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    pub fn is_active(&self) -> bool {
        matches!(self.progress, Progress::Active)
    }

    /// Whether the next download has to wait for it. What only waits for the person lets others pass.
    fn holds_the_line(&self) -> bool {
        self.is_active() && !self.far.waits_for_person()
    }

    /// Whether what nobody waits for has to wait for it.
    fn comes_first(&self) -> bool {
        match &self.progress {
            Progress::Active => self.holds_the_line(),
            // Whoever has stopped one may want the network for something else.
            Progress::Waiting | Progress::Paused | Progress::Leaving => true,
            // What room there is, is for that one.
            Progress::Failed(error) => matches!(**error, Error::DiskFull { .. }),
            Progress::Done => false,
        }
    }

    fn shown(&self, is_offline: bool) -> moru_frame::Far {
        let far = self.far.shown();
        let now = match &self.progress {
            Progress::Waiting if is_offline && !self.is_here => Some(Now::ForNetwork),
            Progress::Waiting => Some(Now::Queued),
            Progress::Paused => Some(Now::Paused),
            Progress::Failed(error) => Some(match **error {
                Error::DiskFull { .. } => Now::NoRoom,
                _ => Now::Failed,
            }),
            Progress::Done => Some(Now::Done),
            Progress::Active | Progress::Leaving => match far.now {
                Some(Now::ByHand(_)) if self.is_in_app => Some(Now::InApp),
                Some(Now::ForServer(_)) if is_offline => Some(Now::ForNetwork),
                now => now,
            },
        };
        match self.is_active() {
            true => moru_frame::Far { now, ..far },
            false => moru_frame::Far {
                now,
                speed: None,
                left: None,
                ..far
            },
        }
    }

    /// How long it has been worked on, without what it was paused for.
    pub fn took(&self, now: Instant) -> Duration {
        let since = self.began.map(|began| now.duration_since(began));
        self.took + since.unwrap_or_default()
    }

    pub fn is_done(&self) -> bool {
        matches!(self.progress, Progress::Done)
    }

    pub fn error(&self) -> Option<&Arc<Error>> {
        match &self.progress {
            Progress::Failed(error) => Some(error),
            _ => None,
        }
    }
}

impl Far {
    fn hear(&mut self, told: &Told) {
        self.at = told.at;
        self.translation = told.translation;
        self.hear_course(&told.course, told.share);
    }

    /// `share` is which part of the whole it is, in percent.
    pub fn hear_course(&mut self, course: &Course, share: (f32, f32)) {
        self.course.clone_from(course);
        self.pace.count(course.getting().wire, Instant::now());
        let within = |(from, to): (f32, f32), percent: f32| from + (to - from) * percent / 100.;
        let far = within(share, course.percent());
        let far = within((self.from.into(), 100.), far);
        self.percent = self.percent.max(far as u8).min(99);
        self.look_ahead(Instant::now());
    }

    /// Says anew when it will be through. As long as that is nearly what was said before, the time only runs down: a guess
    /// that is made every moment would jump to and fro.
    fn look_ahead(&mut self, now: Instant) {
        let guess = self.guess(now).map(|left| now + left);
        self.ends = match (self.ends, guess) {
            (Some(said), Some(guess)) if said > now => {
                let apart = said.max(guess) - said.min(guess);
                let left = guess - now;
                let is_near = apart < CALM || apart < left.mul_f32(0.15);
                Some(if is_near { said } else { guess })
            }
            (_, guess) => guess,
        };
    }

    fn begin(&mut self, is_whole: bool) {
        self.from = if is_whole { 0 } else { self.percent };
        self.course = Course::default();
        self.ends = None;
        self.pace.begin(Instant::now());
    }

    /// In bytes, how much still has to come over the network. What the person gets himself is none of that.
    fn open(&self) -> u64 {
        let missing = self.missing().map(|one| one.file.bytes);
        self.course.getting().left().saturating_sub(missing.sum())
    }

    /// Whether something still has to come over the network.
    fn is_getting(&self) -> bool {
        self.open() > 0
    }

    /// What the person gets himself and isn't here yet.
    fn missing(&self) -> impl Iterator<Item = &ByHand> {
        self.course.by_hand().iter().filter(|one| !one.is_here)
    }

    /// Whether nothing else can be done before he has got it.
    fn waits_for_person(&self) -> bool {
        self.missing().next().is_some() && !self.is_getting()
    }

    /// The files the person gets himself, as long as one is missing and for a moment after the last one has come.
    pub fn by_hand(&self) -> Option<&[ByHand]> {
        let files = self.course.by_hand();
        let found = self.course.all_found();
        let is_over = found.is_some_and(|found| found.elapsed() > FOUND);
        (!files.is_empty() && !is_over).then_some(files)
    }

    /// How long nothing has come any more.
    pub fn stalled(&self, now: Instant) -> Duration {
        self.pace.stalled(now)
    }

    /// Bytes a second. None while nothing has to come.
    pub fn speed(&self) -> Option<f32> {
        let speed = || self.pace.over(LATELY, Instant::now());
        self.is_getting().then(speed).flatten()
    }

    /// Until everything is here.
    pub fn left(&self) -> Option<Duration> {
        let ends = self.ends.filter(|_| self.is_getting())?;
        Some(ends.saturating_duration_since(Instant::now()))
    }

    /// The same at the speed it has.
    fn guess(&self, now: Instant) -> Option<Duration> {
        let is_known = self.is_getting() && !self.course.getting().is_open;
        let speed = is_known.then(|| self.pace.steady(now))??;
        (speed > 1.).then(|| Duration::from_secs_f32(self.open() as f32 / speed))
    }

    pub fn shown(&self) -> moru_frame::Far {
        let getting = self.course.getting();
        let (have, of) = (getting.have.bytes(), getting.of.bytes());
        let now = self.now();
        let stands = now.is_some_and(Now::is_waiting);
        moru_frame::Far {
            percent: self.percent,
            megabytes: (of > 0).then(|| (megabytes(have), megabytes(of))),
            speed: self
                .speed()
                .filter(|_| !stands)
                .map(|speed| speed / MB as f32),
            left: self
                .left()
                .filter(|_| !stands)
                .map(|left| left.as_secs() as u32),
            now,
            since: None,
        }
    }

    fn now(&self) -> Option<Now> {
        let course = &self.course;
        if course.is_held_up() {
            return Some(Now::ForGame);
        }
        if self.by_hand().is_some() {
            let missing = self.missing().count();
            return Some(match missing {
                0 => Now::AllFound,
                _ => Now::ByHand(missing as u32),
            });
        }
        let getting = course.getting();
        if let Some(Why::Busy(until)) = getting.waits {
            let left = until.saturating_duration_since(Instant::now());
            return Some(Now::ForSite(left.as_secs() as u32 + 1));
        }
        if let Some((loader, since)) = course.listing() {
            let comes = getting.waits.is_none() && getting.now.iter().any(|file| file.bytes > 0);
            return Some(match comes || since.elapsed() < THINKS {
                true => Now::Loader,
                false => Now::ForServer(loader.name()),
            });
        }
        if getting.waits.is_some() {
            let silent = getting.silent.as_deref().and_then(words::name_of);
            return Some(silent.map_or(Now::ForNetwork, Now::ForServer));
        }
        if course.is_opening() {
            return Some(Now::Opening);
        }
        course.now().map(at)
    }
}

/// What a person is told of one step.
fn at(step: &Passage) -> Now {
    let (done, of) = (step.have.count, step.of.count);
    match (step.step, step.built) {
        (Step::Get(Lot::Pack), _) => Now::Pack,
        (Step::Get(Lot::Mods), _) => Now::Mods(done, of),
        (Step::Get(Lot::Game), _) => Now::Game(done, of),
        (Step::Get(Lot::Java), _) => Now::Java,
        (Step::Get(Lot::Loader), Some((done, of))) if step.have == step.of => {
            Now::Building(done, of)
        }
        (Step::Get(Lot::Loader), _) => Now::Loader,
        (Step::BackUp, _) => Now::BackUp,
        (Step::Place, _) => Now::Placing(done, of),
    }
}

/// As a person reads them.
pub(crate) fn megabytes(bytes: u64) -> u32 {
    (bytes as f64 / MB as f64).round() as u32
}

impl Pace {
    /// What is counted from now on begins at nothing again.
    fn begin(&mut self, now: Instant) {
        self.before = self.last();
        self.came.push_back((now, self.before));
        self.since = None;
    }

    /// How much had come by the last look.
    fn last(&self) -> u64 {
        self.came.back().map_or(0, |(_, bytes)| *bytes)
    }

    fn count(&mut self, bytes: u64, now: Instant) {
        // Another file is told of, which is counted from nothing.
        if self.before + bytes < self.last() {
            self.begin(now);
        }
        if bytes > 0 {
            self.since.get_or_insert(now);
        }
        // One is kept from before that time, or nobody could say what came since then.
        while let Some((at, _)) = self.came.get(1)
            && now.duration_since(*at) > REMEMBERED
        {
            self.came.pop_front();
        }
        self.came.push_back((now, self.before + bytes));
    }

    /// How much had come by then, going evenly from one look to the next.
    fn by(&self, at: Instant) -> f32 {
        let after = self.came.partition_point(|(seen, _)| *seen <= at);
        let first = self.came.front().map_or(0, |(_, bytes)| *bytes);
        let of = |ix: usize| {
            self.came
                .get(ix)
                .map(|(at, all)| (*at, (all - first) as f32))
        };
        match (after.checked_sub(1).and_then(of), of(after)) {
            (Some((from, had)), Some((to, has))) => {
                let part = at.duration_since(from).as_secs_f32();
                had + (has - had) * part / to.duration_since(from).as_secs_f32()
            }
            (Some((_, had)), None) => had,
            (None, _) => 0.,
        }
    }

    /// How long it has been since something came.
    fn stalled(&self, now: Instant) -> Duration {
        let Some((last, all)) = self.came.back() else {
            return Duration::ZERO;
        };
        let same = self.came.iter().rev().take_while(|(_, had)| had == all);
        let since = same.last().map_or(*last, |(since, _)| *since);
        now.duration_since(since)
    }

    /// Bytes a second over so long. None before there is enough to say it by.
    fn over(&self, time: Duration, now: Instant) -> Option<f32> {
        let (first, _) = self.came.front()?;
        let took = now.duration_since(*first).min(time);
        let came = self.by(now) - self.by(now - took);
        (took.as_secs_f32() > 0.5).then(|| came / took.as_secs_f32())
    }

    /// The same over as long as it has come evenly, to say by when the rest is here.
    fn steady(&self, now: Instant) -> Option<f32> {
        let took = now.duration_since(self.since?);
        let speed = (took >= MEASURED).then(|| self.over(took.min(STEADILY), now));
        speed.flatten()
    }

    /// Bytes in each of the last seconds, the latest at the end. It is as long as it has been counted, up to a minute.
    pub fn seconds(&self, now: Instant) -> Vec<f32> {
        let Some((first, _)) = self.came.front() else {
            return Vec::new();
        };
        let counted = now.duration_since(*first).min(REMEMBERED).as_secs() as u32;
        let ago = |seconds: u32| self.by(now - SECOND * seconds);
        (0..counted)
            .rev()
            .map(|seconds| ago(seconds) - ago(seconds + 1))
            .collect()
    }
}

impl Jobs {
    fn add(&mut self, mut job: Job) -> JobId {
        self.last += 1;
        job.id = self.last;
        self.all.push(job);
        self.last
    }

    /// The download whose turn it is, if none is under way.
    fn next(&self, is_offline: bool) -> Option<JobId> {
        let awaited = |job: &&Job| job.is_download && !job.is_quiet;
        let mut downloads = self.all.iter().filter(awaited);
        if downloads.clone().any(Job::holds_the_line) {
            return None;
        }
        let next = downloads.find(|job| {
            let can_begin = job.is_here || !is_offline;
            can_begin && matches!(job.progress, Progress::Waiting)
        });
        next.map(|job| job.id)
    }

    /// What nobody waits for, once there is nothing else to do.
    fn next_quiet(&self) -> Option<JobId> {
        let (mut quiet, mut others) = (self.all.iter(), self.all.iter());
        if others.any(|job| !job.is_quiet && job.comes_first()) {
            return None;
        }
        let next = quiet.find(|job| job.is_quiet && matches!(job.progress, Progress::Waiting));
        next.map(|job| job.id)
    }
}

impl Engine {
    /// In the order they were asked for.
    pub fn jobs(&self) -> impl Iterator<Item = &Job> + Clone {
        let all = self.jobs.all.iter();
        all.filter(|job| !matches!(job.progress, Progress::Leaving))
    }

    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.jobs().find(|job| job.id == id)
    }

    /// How far one is, as every screen says it.
    pub(crate) fn far_of(&self, job: &Job) -> moru_frame::Far {
        job.shown(self.is_offline())
    }

    pub(crate) fn job_mut(&mut self, id: JobId) -> Option<&mut Job> {
        self.jobs.all.iter_mut().find(|job| job.id == id)
    }

    /// Begins it, or puts it in line.
    pub fn begin(&mut self, job: Job, cx: &mut Context<Self>) -> JobId {
        let is_download = job.is_download;
        let id = self.jobs.add(job);
        if is_download {
            self.next(cx);
        } else {
            self.run(id, cx);
        }
        cx.emit(Changed::Work);
        id
    }

    /// Leaves it where it is, to go on another time.
    pub fn pause(&mut self, id: JobId, cx: &mut Context<Self>) {
        if let Some(job) = self.job_mut(id)
            && matches!(job.progress, Progress::Waiting | Progress::Active)
        {
            job.progress = Progress::Paused;
            job.cancel.cancel();
            self.next(cx);
            cx.emit(Changed::Work);
        }
    }

    /// One that was paused, or that went wrong.
    pub fn resume(&mut self, id: JobId, cx: &mut Context<Self>) {
        let Some(job) = self.job_mut(id) else {
            return;
        };
        if matches!(job.progress, Progress::Paused | Progress::Failed(_)) {
            job.progress = Progress::Waiting;
            if job.is_download {
                self.next(cx);
            } else {
                self.run(id, cx);
            }
            cx.emit(Changed::Work);
        }
    }

    /// Has a download that waits for its turn come before all others. What was under way goes on after it.
    pub fn put_first(&mut self, id: JobId, cx: &mut Context<Self>) {
        let all = &mut self.jobs.all;
        let Some(at) = all.iter().position(|job| job.id == id) else {
            return;
        };
        for job in all.iter_mut().filter(|job| job.is_download) {
            if job.holds_the_line() {
                job.progress = Progress::Waiting;
                job.cancel.cancel();
            }
        }
        let mut job = all.remove(at);
        job.progress = Progress::Waiting;
        // Now somebody waits for it, and is to hear what becomes of it.
        if std::mem::take(&mut job.is_quiet) {
            job.failed = None;
        }
        let first = all.iter().position(|job| job.is_download && !job.is_done());
        all.insert(first.unwrap_or(all.len()), job);
        self.next(cx);
        cx.emit(Changed::Work);
    }

    /// Ends it, and puts away what there is of it.
    pub fn give_up(&mut self, id: JobId, cx: &mut Context<Self>) {
        let Some(job) = self.job_mut(id) else {
            return;
        };
        job.cancel.cancel();
        // What still writes files has to stop before they can go.
        if job.is_at_work {
            job.progress = Progress::Leaving;
        } else {
            self.put_away(id, cx);
        }
        self.next(cx);
        cx.emit(Changed::Work);
    }

    fn put_away(&mut self, id: JobId, cx: &mut Context<Self>) {
        let Some(at) = self.jobs.all.iter().position(|job| job.id == id) else {
            return;
        };
        let job = self.jobs.all.remove(at);
        if let (Some(given_up), false) = (job.given_up, matches!(job.progress, Progress::Done)) {
            given_up(self, &job.pack, cx);
        }
    }

    /// Takes one off the list that is through, or that nobody minds any more.
    pub fn forget(&mut self, id: JobId, cx: &mut Context<Self>) {
        self.jobs.all.retain(|job| {
            job.id != id || matches!(job.progress, Progress::Waiting | Progress::Active)
        });
        cx.emit(Changed::Work);
    }

    /// Begins the next download, if none is under way.
    pub(crate) fn next(&mut self, cx: &mut Context<Self>) {
        let quiet = || self.jobs.next_quiet().filter(|_| !self.holds_quiet());
        let next = self.jobs.next(self.is_offline()).or_else(quiet);
        if let Some(next) = next {
            self.run(next, cx);
        }
    }

    /// Stops what nobody waits for. It goes on from where it was when there is nothing else to do.
    pub(crate) fn make_way(&mut self) {
        for job in &mut self.jobs.all {
            if job.is_quiet && job.is_active() {
                job.progress = Progress::Waiting;
                job.cancel.cancel();
            }
        }
    }

    /// Is there until that has let go of all files.
    pub(crate) fn quiet_is_gone(&self) -> impl Future<Output = ()> + Send + use<> {
        let all = self.jobs.all.iter();
        let quiet = all.filter(|job| job.is_quiet && job.is_at_work);
        let gone: Vec<_> = quiet.map(|job| job.gone.clone()).collect();
        async move {
            for gone in gone {
                gone.cancelled().await;
            }
        }
    }

    fn run(&mut self, id: JobId, cx: &mut Context<Self>) {
        if self.job(id).is_some_and(|job| !job.is_quiet) {
            self.make_way();
        }
        let launcher = self.launcher.clone();
        let Some(job) = self.job_mut(id) else {
            return;
        };
        // Two at once would write the same files. It begins again when the one before has come to its end.
        if job.is_at_work {
            return;
        }
        job.is_at_work = true;
        job.began = Some(Instant::now());
        job.progress = Progress::Active;
        job.cancel = CancellationToken::new();
        job.gone = CancellationToken::new();
        let gone = job.gone.clone().drop_guard();
        job.far.begin(job.is_whole);
        let (told, mut heard) = watch::channel(Told {
            share: (0., 100.),
            ..Told::default()
        });
        let teller = told.clone();
        let worker = Worker {
            launcher,
            cancel: job.cancel.clone(),
            told,
            tell: Box::new(move |stage| {
                teller.send_modify(|told| told.course.hear(stage, Instant::now()));
            }),
        };
        let work = job.work.clone();
        let work = spawn(async move || {
            let _gone = gone;
            work(worker).await
        });
        cx.spawn(async move |engine, cx| {
            let mut made = 0;
            // Until the worker is gone.
            loop {
                let is_gone = tokio::select! {
                    changed = heard.changed() => changed.is_err(),
                    () = cx.background_executor().timer(SECOND) => false,
                };
                if is_gone {
                    break;
                }
                let told = heard.borrow_and_update().clone();
                let heard = engine.update(cx, |engine, cx| {
                    engine.hear(id, &told, &told.made[made..], cx);
                });
                if heard.is_err() {
                    return;
                }
                made = told.made.len();
                cx.background_executor().timer(OFTEN).await;
            }
            // What has panicked is in the log, and is over all the same.
            let done = work.await.unwrap_or(Err(Error::Cancelled));
            engine
                .update(cx, |engine, cx| engine.ended(id, done, cx))
                .ok();
        })
        .detach();
    }

    /// `hears` is told how far it is, not more often than anybody can read, until nobody tells it any more.
    pub(crate) fn hear_from(
        &self,
        hears: impl Fn(&mut Self, moru_frame::Far, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Teller {
        let (told, mut heard) = watch::channel(Told {
            share: (0., 100.),
            ..Told::default()
        });
        cx.spawn(async move |engine, cx| {
            let mut far = Far::default();
            while heard.changed().await.is_ok() {
                let told = heard.borrow_and_update().clone();
                far.hear(&told);
                far.percent = far.percent.max(told.files()).min(99);
                let shown = far.shown();
                if engine
                    .update(cx, |engine, cx| hears(engine, shown, cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(OFTEN).await;
            }
        })
        .detach();
        Teller(told)
    }

    /// How far one is that says nothing itself, as it waits for its turn.
    pub(crate) fn has_so_far(&mut self, id: JobId, getting: Getting, cx: &mut Context<Self>) {
        if let Some(job) = self.job_mut(id)
            && !job.is_at_work
        {
            let mut course = Course::default();
            course.hear(Stage::Getting(Box::new(getting)), Instant::now());
            job.far.hear_course(&course, (0., 100.));
            cx.emit(Changed::Work);
        }
    }

    /// Downloads that had to stop for want of a network are in line again until there is one.
    pub(crate) fn wait_for_network(&mut self, cx: &mut Context<Self>) {
        for job in self.jobs.all.iter_mut().filter(|job| job.is_download) {
            if job
                .error()
                .is_some_and(|error| matches!(**error, Error::Offline { .. }))
            {
                job.progress = Progress::Waiting;
                cx.emit(Changed::Work);
            }
        }
    }

    pub(crate) fn go_on_with_network(&mut self, cx: &mut Context<Self>) {
        self.next(cx);
        self.complete_games_again(cx);
        cx.emit(Changed::Work);
    }

    fn hear(&mut self, id: JobId, told: &Told, made: &[String], cx: &mut Context<Self>) {
        let Some(job) = self.job_mut(id) else {
            return;
        };
        let was_opening = job.far.course.is_opening();
        let was_waiting = job.far.waits_for_person();
        let had_all = job.far.course.by_hand().is_empty();
        job.far.hear(told);
        let is_asked = had_all && !job.far.course.by_hand().is_empty();
        let is_opened = was_opening && !job.far.course.is_opening();
        let waits = !was_waiting && job.far.waits_for_person();
        let then = job.made.clone();
        if let Some(last) = made.last() {
            job.pack = last.clone().into();
        }
        if matches!(job.progress, Progress::Leaving) {
            return;
        }
        let (pack, is_download) = (job.pack.clone(), job.is_download);
        if is_opened {
            // Its list says what it runs on.
            self.look_at(&pack, cx);
        }
        if is_asked {
            self.look_for_the_app(cx);
        }
        if waits {
            self.next(cx);
        }
        if is_download {
            self.look_at_room(cx);
        }
        for pack in made {
            let then = then.clone();
            self.look_at_then(pack, cx, move |engine, pack, cx| {
                if let Some(then) = then {
                    then(engine, pack, cx);
                }
            });
        }
        cx.emit(Changed::Work);
    }

    fn look_what_to_free(&mut self, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let look = async move || launcher.to_free().await.ok();
        self.work(look, cx, |engine, swept, cx| {
            engine.jobs.to_free = swept.map(|swept| swept.bytes);
            cx.emit(Changed::Work);
        });
    }

    /// Goes on with what had to stop for want of room, as far as there is enough by now.
    pub(crate) fn resume_with_room(&mut self, cx: &mut Context<Self>) {
        self.jobs.to_free = None;
        let full = self
            .jobs()
            .filter_map(|job| match job.error().map(|error| &**error) {
                Some(Error::DiskFull { need, .. }) => Some((job.id, need.unwrap_or_default())),
                _ => None,
            });
        for (id, need) in full.collect::<Vec<_>>() {
            let launcher = self.launcher.clone();
            let look = async move || launcher.too_small_for(need).await;
            self.work(look, cx, move |engine, left, cx| match left {
                None => engine.resume(id, cx),
                Some(left) => {
                    let job = engine.job_mut(id).map(|job| &mut job.progress);
                    if let Some(Progress::Failed(error)) = job
                        && let Error::DiskFull { folder, need, .. } = &**error
                    {
                        *error = Arc::new(Error::DiskFull {
                            folder: folder.clone(),
                            need: *need,
                            free: left,
                        });
                    }
                    cx.emit(Changed::Work);
                }
            });
        }
    }

    fn look_at_room(&mut self, cx: &mut Context<Self>) {
        if self.jobs.looked.is_some_and(|at| at.elapsed() < ROOM) {
            return;
        }
        self.jobs.looked = Some(Instant::now());
        let launcher = self.launcher.clone();
        let look = async move || launcher.room().await;
        self.work(look, cx, |engine, room, _| engine.jobs.room = room);
    }

    fn ended(&mut self, id: JobId, done: Result<(), Error>, cx: &mut Context<Self>) {
        let Some(job) = self.job_mut(id) else {
            return;
        };
        job.is_at_work = false;
        job.took = job.took(Instant::now());
        job.began = None;
        match (&job.progress, done) {
            (Progress::Leaving, _) => self.put_away(id, cx),
            // Also when it was through before it heard that it was to stop.
            (_, Ok(())) => {
                job.progress = Progress::Done;
                job.far.percent = 100;
                let pack = job.pack.clone();
                if let Some(then) = job.then.clone() {
                    then(self, &pack, cx);
                }
            }
            (Progress::Active, Err(error)) => {
                log::warn!("{}: {error}", job.name);
                self.met(&error, cx);
                if matches!(error, Error::DiskFull { .. }) {
                    self.look_what_to_free(cx);
                }
                let Some(job) = self.job_mut(id) else {
                    return;
                };
                if let Some(failed) = job.failed.clone() {
                    self.jobs.all.retain(|job| job.id != id);
                    failed(self, &error, cx);
                } else {
                    job.progress = Progress::Failed(Arc::new(error));
                }
            }
            // It was stopped, and is wanted again already.
            (Progress::Waiting, Err(_)) if !job.is_download => self.run(id, cx),
            _ => {}
        }
        self.next(cx);
        cx.emit(Changed::Work);
    }
}

#[cfg(test)]
mod tests {
    use moru_launcher::{Amount, Getting, LoaderKind, Lots, download::Arriving};

    use super::*;

    fn getting(bytes: u64, of: u64, share: (f32, f32)) -> Told {
        let mods = |bytes| Lots {
            mods: Amount { count: 1, bytes },
            ..Lots::default()
        };
        let mut course = Course::default();
        let getting = Getting {
            have: mods(bytes),
            of: mods(of),
            ..Getting::default()
        };
        course.hear(Stage::Getting(Box::new(getting)), Instant::now());
        Told {
            course,
            share,
            ..Told::default()
        }
    }

    #[test]
    fn a_job_of_several_parts_never_goes_back() {
        let mut far = Far::default();
        far.hear(&getting(90, 100, (0., 50.)));
        assert_eq!(far.percent, 45);
        far.hear(&getting(0, 100, (50., 100.)));
        assert_eq!(far.percent, 50);
        far.hear(&getting(50, 100, (50., 100.)));
        assert_eq!(far.percent, 75);
        // More to get has turned up.
        far.hear(&getting(50, 1000, (50., 100.)));
        assert_eq!(far.percent, 75);
    }

    #[test]
    fn a_loader_is_named_while_its_site_sends_nothing() {
        let listing = |ago, bytes| {
            let mut told = Told::default();
            let since = Instant::now() - Duration::from_secs(ago);
            told.course.hear(Stage::Listing(LoaderKind::Forge), since);
            let installer = Arriving {
                name: "forge-installer.jar".into(),
                host: "maven.minecraftforge.net".into(),
                bytes,
                of_bytes: 9,
                stuck: None,
            };
            let getting = Getting {
                now: vec![installer],
                is_listing: true,
                ..Getting::default()
            };
            let getting = Stage::Getting(Box::new(getting));
            told.course.hear(getting, Instant::now());
            let mut far = Far::default();
            far.hear(&told);
            far.shown().now
        };
        // Most answer so soon that nobody has to hear of it.
        assert_eq!(listing(0, 0), Some(Now::Loader));
        assert_eq!(listing(5, 0), Some(Now::ForServer("Forge")));
        assert_eq!(listing(5, 3), Some(Now::Loader));
    }

    #[test]
    fn a_site_that_says_nothing_is_no_network_that_is_gone() {
        let waits = |host: Option<&str>| {
            let mut far = Far::default();
            let getting = Getting {
                waits: Some(Why::Offline),
                silent: host.map(Into::into),
                ..Getting::default()
            };
            let mut course = Course::default();
            course.hear(Stage::Getting(Box::new(getting)), Instant::now());
            far.hear_course(&course, (0., 100.));
            far.shown().now
        };
        let forge = Some("maven.minecraftforge.net");
        assert_eq!(waits(forge), Some(Now::ForServer("Forge")));
        assert_eq!(waits(Some("notforgecdn.net")), Some(Now::ForNetwork));
        assert_eq!(waits(None), Some(Now::ForNetwork));
    }

    #[test]
    fn what_goes_on_moves_from_where_it_was() {
        let mut far = Far::default();
        far.hear(&getting(60, 100, (0., 100.)));
        assert_eq!(far.percent, 60);
        // Only what is missing is told.
        far.begin(false);
        far.hear(&getting(0, 40, (0., 100.)));
        assert_eq!(far.percent, 60);
        far.hear(&getting(20, 40, (0., 100.)));
        assert_eq!(far.percent, 80);
        // All of it is told.
        let mut far = Far::default();
        far.hear(&getting(60, 100, (0., 100.)));
        far.begin(true);
        far.hear(&getting(70, 100, (0., 100.)));
        assert_eq!(far.percent, 70);
    }

    #[test]
    fn how_fast_it_comes_is_known_for_a_minute() {
        let began = Instant::now();
        let after = |tenths: u32| began + Duration::from_millis(100) * tenths;
        let mut pace = Pace::default();
        assert_eq!(pace.over(LATELY, began), None);
        pace.begin(began);
        // A thousand bytes a second, and nothing any more after ten of them.
        for tenth in 1..=100 {
            pace.count(100 * u64::from(tenth), after(tenth));
        }
        assert_eq!(pace.over(LATELY, after(100)).unwrap().round(), 1000.);
        assert_eq!(pace.over(LATELY, after(120)).unwrap().round(), 500.);
        assert_eq!(pace.over(LATELY, after(150)).unwrap().round(), 0.);
        let seconds: Vec<_> = pace
            .seconds(after(120))
            .into_iter()
            .map(f32::round)
            .collect();
        assert_eq!(seconds.len(), 12);
        assert_eq!(seconds[8..], [1000., 1000., 0., 0.]);
        // Begun again it counts from nothing, and the line goes on.
        pace.begin(after(120));
        pace.count(3000, after(130));
        let seconds: Vec<_> = pace
            .seconds(after(130))
            .into_iter()
            .map(f32::round)
            .collect();
        assert_eq!(seconds[10..], [0., 0., 3000.]);
        pace.count(3000, after(900));
        assert!(pace.seconds(after(900)).iter().all(|bytes| *bytes < 100.));
    }

    #[test]
    fn nobody_says_how_long_it_takes_before_it_has_come_for_a_while() {
        let began = Instant::now();
        let after = |seconds: u64| began + Duration::from_secs(seconds);
        let mut pace = Pace::default();
        pace.begin(began);
        pace.count(0, after(8));
        for second in 9..=13 {
            pace.count(1000 * (second - 8), after(second));
        }
        // What it took until something came at all is none of it.
        assert_eq!(pace.steady(after(11)), None);
        assert_eq!(pace.steady(after(13)).unwrap().round(), 1000.);
        // The next file begins at nothing again.
        pace.count(4, after(20));
        assert_eq!(pace.steady(after(22)), None);
        for second in 21..=25 {
            pace.count(4 + 5000 * (second - 20), after(second));
        }
        assert_eq!(pace.steady(after(25)).unwrap().round(), 5000.);
    }

    #[test]
    fn downloads_wait_for_one_another() {
        let mut jobs = Jobs::default();
        let job = || Job::new("", "", async |_| Ok(()));
        let (first, second) = (jobs.add(job().download()), jobs.add(job().download()));
        jobs.add(job());
        assert_eq!(jobs.next(false), Some(first));
        jobs.all[0].progress = Progress::Active;
        assert_eq!(jobs.next(false), None);
        jobs.all[0].progress = Progress::Paused;
        assert_eq!(jobs.next(false), Some(second));
        // Without a network only what is on this computer can go on.
        assert_eq!(jobs.next(true), None);
        let copy = jobs.add(job().download().here());
        assert_eq!(jobs.next(true), Some(copy));
        jobs.all[1].progress = Progress::Done;
        assert_eq!(jobs.next(false), Some(copy));
    }

    #[test]
    fn what_nobody_waits_for_comes_when_there_is_nothing_else_to_do() {
        let mut jobs = Jobs::default();
        let job = || Job::new("", "", async |_| Ok(()));
        let quiet = jobs.add(job().download().quiet());
        assert_eq!((jobs.next(false), jobs.next_quiet()), (None, Some(quiet)));
        jobs.all[0].progress = Progress::Active;
        // It is in nobody's way.
        let download = jobs.add(job().download());
        assert_eq!(jobs.next(false), Some(download));
        jobs.all[0].progress = Progress::Waiting;
        let full = Error::DiskFull {
            folder: Default::default(),
            need: None,
            free: 0,
        };
        let is_next = |jobs: &mut Jobs, progress| {
            jobs.all[1].progress = progress;
            jobs.next_quiet() == Some(quiet)
        };
        assert!(!is_next(&mut jobs, Progress::Waiting));
        assert!(!is_next(&mut jobs, Progress::Active));
        assert!(!is_next(&mut jobs, Progress::Paused));
        assert!(!is_next(&mut jobs, Progress::Failed(Arc::new(full))));
        let refused = Arc::new(Error::Cancelled);
        assert!(is_next(&mut jobs, Progress::Failed(refused)));
        assert!(is_next(&mut jobs, Progress::Done));
        // Neither while something is made that doesn't wait in line.
        jobs.add(job());
        jobs.all[2].progress = Progress::Active;
        assert_eq!(jobs.next_quiet(), None);
    }
}
