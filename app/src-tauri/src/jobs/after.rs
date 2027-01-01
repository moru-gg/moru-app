//! What follows a finished translation by itself: its files, the game it came
//! from (what comes out of a map goes beside it) and moru.gg. Every step is
//! kept with the job as done, waiting or failed, so a closed app, a running
//! game or a lost network only puts it off.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use moru_core::world::{Left, MadeKind, Originals};
use moru_runtime::PublishError;
use moru_translate::elsewhere::Lines;
use moru_translate::review::IN_USE;
use moru_web_client::{RefusalReason, WebError};
use serde::Deserialize;

use super::keeper::{LOOK, MINUTE_MS};
use super::preparation::Translated;
use super::*;
use crate::apply::{ApplyOutcome, Before, UndoOutcome};
use crate::locations::REVOKED;
use crate::maps::{Backup, Made, Place, SavedMap, goes_into_world};
use crate::web::Unshared;
use crate::{read_json, write_json};

const AFTER_FILE: &str = "after.json";

/// What follows a translation, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishStep {
    /// The files a person can open.
    Files,
    /// Into the game, or for a map what comes out of it.
    Place,
    /// To moru.gg.
    Share,
}

impl FinishStep {
    const ALL: [FinishStep; 3] = [FinishStep::Files, FinishStep::Place, FinishStep::Share];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StepState {
    /// Not asked for.
    #[default]
    Off,
    Todo,
    Done,
    Failed,
}

/// What a step waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    /// The game to close.
    Game,
    /// The world to be closed in the game.
    World,
    /// The person's word that the game is closed: nothing else can tell.
    GameUnsure,
    /// The game's folder, on a drive that is not there now.
    Folder,
    /// No way to the site.
    Network,
    /// The site: its limit, one that is down or too old for it.
    Site,
    /// A name: the pack has none to be shared under.
    Name,
    /// Whoever else works on the job, in this window or another. It is not
    /// kept with the job, which nobody else can write to then.
    Busy,
}

impl Hold {
    /// Whether waiting is of no use without the person.
    fn asks(self) -> bool {
        matches!(self, Hold::GameUnsure | Hold::Name)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Step {
    state: StepState,
    #[serde(skip_serializing_if = "Option::is_none")]
    hold: Option<Hold>,
    /// Tries since it began to wait.
    tries: u32,
    next_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// What the run found that the site is told with the translation.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Found {
    failed: usize,
    unsupported: usize,
    /// Lines the translation goes without, as only another one in the game
    /// has them.
    elsewhere: Lines,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct After {
    files: Step,
    place: Step,
    share: Step,
    /// It would be shared by itself, but somebody has to see first how much
    /// of the pack it is, or whom its page names.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    asks_first: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    found: Option<Found>,
    /// What was written for a map.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    made: Vec<Written>,
    /// The one thing moru 2 wrote for one.
    #[serde(skip_serializing)]
    copy: Option<Copied>,
    /// Texts the map keeps whatever is translated.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    left: Vec<Left>,
    /// Pictures with their words translated in what was written.
    pictures: usize,
    /// How many of its lines only the launcher's mod shows, by their kind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    only_mod: BTreeMap<String, usize>,
    /// The person was told that it is done.
    told: bool,
}

/// A [`Made`] as it is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Written {
    what: MadeKind,
    path: String,
    directory: String,
    zip: bool,
    place: Place,
    /// What the job delivered then.
    stamp: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Copied {
    #[serde(default)]
    way: MapWay,
    path: String,
    directory: String,
    zip: bool,
    #[serde(default)]
    stamp: Option<String>,
}

impl From<Copied> for Written {
    fn from(copy: Copied) -> Self {
        Written {
            what: match copy.way {
                MapWay::Pack => MadeKind::Added,
                _ => MadeKind::Map,
            },
            path: copy.path,
            directory: copy.directory,
            zip: copy.zip,
            place: Place::New,
            stamp: copy.stamp,
        }
    }
}

/// How one step stands, for a person.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepView {
    /// `off`, `waiting`, `doing`, `done` or `failed`.
    pub state: &'static str,
    /// What it waits for, also while it is tried again by itself.
    pub hold: Option<Hold>,
    /// When it is tried again by itself.
    pub at_ms: Option<u64>,
    /// Since when it has been at it.
    pub since_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AfterView {
    pub files: StepView,
    pub place: StepView,
    pub share: StepView,
    /// The others are shared by themselves, but nobody has said yet whether
    /// this one is.
    pub asks_first: bool,
    /// Lines of the pack that only another translation in the game has: this
    /// one goes without them.
    pub elsewhere: Lines,
    /// What the job wrote for its map.
    pub made: Vec<Made>,
    /// Texts of the map that are in the source language in that.
    pub left: Vec<Left>,
    pub pictures: usize,
    /// How many of its lines only the launcher's mod shows, by their kind.
    pub only_mod: BTreeMap<String, usize>,
}

/// What a step came to.
pub(crate) enum Taken {
    Done,
    /// The files, how many pictures in them have their words translated, and
    /// what only the launcher's mod shows.
    Exported(usize, BTreeMap<String, usize>),
    /// What came out of a map, and what the job delivered with it.
    Saved(SavedMap, Option<String>),
    Wait(Hold, Option<String>, Option<Duration>),
    Failed(String),
}

/// The steps being taken now, and the jobs that have any left.
#[derive(Default)]
pub(crate) struct Finishing {
    /// And since when.
    doing: Mutex<HashMap<(String, FinishStep), u64>>,
    /// Jobs whose lease a step has, or is about to.
    holds: Mutex<HashSet<String>>,
    /// Jobs whose lease somebody else has.
    kept: Mutex<HashSet<String>>,
    /// `None` until the jobs were looked through once.
    left: Mutex<Option<BTreeSet<String>>>,
    /// Why steps did not go through of which that could not be noted with the
    /// job, as the disk is full, and when they are taken again.
    unnoted: Mutex<HashMap<(String, FinishStep), (u64, String)>>,
}

impl Step {
    fn when(on: bool) -> Self {
        Self {
            state: if on { StepState::Todo } else { StepState::Off },
            ..Self::default()
        }
    }

    fn failed(error: String) -> Self {
        Self {
            state: StepState::Failed,
            error: Some(error),
            ..Self::default()
        }
    }

    /// `tried`: the step was really taken, not only looked at.
    fn settle(&mut self, taken: Taken, now: u64, tried: bool) {
        *self = match taken {
            Taken::Done | Taken::Exported(..) | Taken::Saved(..) => Step {
                state: StepState::Done,
                ..Step::default()
            },
            Taken::Failed(error) => Step::failed(error),
            Taken::Wait(hold, error, after) => {
                let tries = if self.hold == Some(hold) {
                    self.tries + 1
                } else {
                    1
                };
                let wait_ms = match hold {
                    // Looked at every time: it costs nothing.
                    Hold::Game | Hold::World => 0,
                    // Where a look finds the folder and the step does not, it
                    // would do all its work again for nothing.
                    Hold::Folder if !tried => 0,
                    _ if hold.asks() => 0,
                    _ => after.map_or_else(
                        || 2u64.saturating_pow(tries - 1).min(60) * MINUTE_MS,
                        |after| after.as_millis() as u64,
                    ),
                };
                Step {
                    state: StepState::Todo,
                    hold: Some(hold),
                    tries,
                    next_ms: now + wait_ms,
                    error,
                }
            }
        };
    }

    /// Whether it is to be taken at `now` without the person.
    fn due(&self, now: u64) -> bool {
        self.state == StepState::Todo && self.next_ms <= now && !self.hold.is_some_and(Hold::asks)
    }

    /// `doing`: since when; `kept`: somebody else works on the job.
    fn view(&self, doing: Option<u64>, kept: bool) -> StepView {
        let is_open = self.state == StepState::Todo;
        let state = match self.state {
            _ if doing.is_some() => "doing",
            StepState::Off => "off",
            StepState::Todo => "waiting",
            StepState::Done => "done",
            StepState::Failed => "failed",
        };
        StepView {
            state,
            hold: self.hold.or((is_open && kept).then_some(Hold::Busy)),
            at_ms: (is_open && self.next_ms > 0 && doing.is_none()).then_some(self.next_ms),
            since_ms: doing,
            error: self.error.clone(),
        }
    }
}

impl After {
    fn load(dir: &Path) -> Option<Self> {
        let mut after: After = read_json(&dir.join(AFTER_FILE)).ok().flatten()?;
        after.made.extend(after.copy.take().map(Written::from));
        Some(after)
    }

    fn save(&self, dir: &Path) -> Result<(), String> {
        write_json(&dir.join(AFTER_FILE), self)
    }

    fn step(&mut self, kind: FinishStep) -> &mut Step {
        match kind {
            FinishStep::Files => &mut self.files,
            FinishStep::Place => &mut self.place,
            FinishStep::Share => &mut self.share,
        }
    }

    /// The person has said whether a step is taken.
    fn decide(&mut self, kind: FinishStep, wants: bool) {
        *self.step(kind) = Step::when(wants);
        self.asks_first &= kind != FinishStep::Share;
    }

    /// What came out of the job's map is there now.
    fn saved(&mut self, saved: &SavedMap, stamp: Option<&String>) {
        self.pictures = saved.pictures;
        self.left.clone_from(&saved.left);
        let made = saved.made.iter().map(|made| Written {
            what: made.what,
            path: made.path.clone(),
            directory: made.directory.clone(),
            zip: made.zip,
            place: made.place,
            stamp: stamp.cloned(),
        });
        self.made = made.collect();
    }

    fn steps(&self) -> [&Step; 3] {
        [&self.files, &self.place, &self.share]
    }

    /// Whether anything of it comes by itself still.
    fn is_open(&self) -> bool {
        !self.told
            || self
                .steps()
                .iter()
                .any(|step| step.state == StepState::Todo)
    }
}

impl From<PublishError> for Taken {
    fn from(error: PublishError) -> Self {
        let text = error.to_string();
        match error {
            PublishError::Prepare(_) => folder_or_failed(text),
            // The same uploader's translation of the same version is updated
            // in place, so one whose answer was lost goes again.
            PublishError::Upload(ref cause) if error.may_have_registered() => {
                Taken::Wait(on_the_way(cause), Some(text), None)
            }
            PublishError::Upload(error) => error.into(),
        }
    }
}

impl From<Unshared> for Taken {
    fn from(error: Unshared) -> Self {
        match error {
            Unshared::Unnamed => Taken::Wait(Hold::Name, None, None),
            Unshared::Refused(error) => error.into(),
        }
    }
}

/// Who has to be there again for what `error` stopped: the network, or a site
/// that answered with something else.
fn on_the_way(error: &WebError) -> Hold {
    match error {
        WebError::Timeout(_) | WebError::Network(_) | WebError::Cancelled => Hold::Network,
        _ => Hold::Site,
    }
}

impl From<WebError> for Taken {
    fn from(error: WebError) -> Self {
        let text = Some(error.to_string());
        let hold = on_the_way(&error);
        match error {
            WebError::Timeout(_) | WebError::Network(_) | WebError::Protocol { .. } => {
                Taken::Wait(hold, text, None)
            }
            WebError::Http {
                status: 429,
                retry_after,
                ..
            } => Taken::Wait(
                Hold::Site,
                text,
                Some(retry_after.unwrap_or(Duration::from_secs(30 * 60))),
            ),
            WebError::Http { status: 500.., .. } => Taken::Wait(hold, text, None),
            // It was lost on the way, and goes up whole the next time.
            WebError::Refused(refusal) if refusal.reason == RefusalReason::Missing => {
                Taken::Wait(hold, text, None)
            }
            WebError::NotOffered(_) => {
                Taken::Wait(Hold::Site, text, Some(Duration::from_secs(24 * 60 * 60)))
            }
            error => Taken::Failed(error.to_string()),
        }
    }
}

fn folder_or_failed(error: String) -> Taken {
    if error == REVOKED {
        Taken::Wait(Hold::Folder, None, None)
    } else {
        Taken::Failed(error)
    }
}

impl Workbench {
    /// The run finished: what the person asked for follows.
    pub(super) fn begin_after(&self, job: &JobDir, run: &Translated) -> Result<(), String> {
        let options = &job.record.options;
        let mine = !self.is_example(job);
        let shares = mine && self.shares(job);
        let is_part = !options.map && run.stats.coverage_percent < Stats::WHOLE;
        // One that is there already is only brought up to date.
        let has_page = matches!(self.receipt(job), Ok(Some(_)));
        let asks_first = shares && !has_page && (is_part || self.names_another(job));
        self.keep_after(
            job,
            &After {
                files: Step::when(!options.map),
                // One that is in the game already is brought up to date there.
                place: Step::when(mine && (options.apply || self.has_apply(job))),
                share: Step::when(shares && !asks_first),
                asks_first,
                found: Some(Found {
                    failed: run.stats.failed_entries,
                    unsupported: run.unsupported.len(),
                    elsewhere: run.stats.elsewhere,
                }),
                ..After::default()
            },
        )
    }

    /// The job's translation came from moru.gg: only the game is left.
    pub(crate) fn begin_taken(&self, job: &JobDir) -> Result<(), String> {
        let after = After {
            files: Step::when(!job.record.options.map),
            place: Step::when(job.record.options.apply),
            told: true,
            ..After::default()
        };
        self.keep_after(job, &after)
    }

    /// Whether the job goes to moru.gg by itself: the person started it that
    /// way, and did not turn sharing off in the settings since.
    pub(crate) fn shares(&self, job: &JobDir) -> bool {
        let since = lock(&self.0.preferences).private_before_ms;
        job.record.options.auto_publish
            && self.web_origin().is_some()
            && super::order::approved_ms(job) >= since
    }

    /// Sharing was turned off in the settings: what waited to be shared does
    /// not go out any more.
    pub(crate) fn withdraw_sharing(&self) {
        for id in self.job_ids() {
            // One that is held is on its way already.
            let Ok(_lease) = self.lease_to_change(&id) else {
                continue;
            };
            let Ok(job) = self.open_job(&id) else {
                continue;
            };
            let waits =
                After::load(&job.dir).is_some_and(|after| after.share.state == StepState::Todo);
            if waits && let Err(error) = self.drop_step(&job, FinishStep::Share) {
                moru_core::warn!("{id} may still be shared: {error}");
            }
        }
    }

    fn keep_after(&self, job: &JobDir, after: &After) -> Result<(), String> {
        after.save(&job.dir)?;
        let id = &job.record.id;
        lock(&self.0.finishing.unnoted).retain(|(of, _), _| of != id);
        self.look_after(id.clone());
        Ok(())
    }

    /// Something may be left to do for the job.
    pub(super) fn look_after(&self, id: String) {
        if let Some(left) = lock(&self.0.finishing.left).as_mut() {
            left.insert(id);
        }
        self.0.keeper.steps.notify_one();
    }

    /// What became of a job; for one finished by an app that did none of this
    /// by itself, what was done by hand.
    fn after(&self, job: &JobDir) -> After {
        let by_hand = |done: bool| Step {
            state: if done {
                StepState::Done
            } else {
                StepState::Off
            },
            ..Step::default()
        };
        After::load(&job.dir).unwrap_or_else(|| After {
            files: by_hand(self.auto_folder(job).is_some()),
            place: by_hand(self.has_apply(job)),
            share: by_hand(matches!(self.receipt(job), Ok(Some(_)))),
            told: true,
            ..After::default()
        })
    }

    /// How what follows a finished translation stands.
    pub(crate) fn after_view(&self, job: &JobDir) -> Option<AfterView> {
        if job.record.state != JobState::Completed {
            return None;
        }
        let after = self.after(job);
        let now = match after.made.is_empty() {
            true => None,
            false => map_stamp(job).ok(),
        };
        let receipt = Originals::of(&job.dir).receipt().ok().flatten();
        let backup = |made: &Written| {
            let receipt = receipt.as_ref()?;
            // A copy of a map that is translated itself, too, stays.
            let path = receipt.path(made.what)?;
            let is_it = Path::new(&made.path) == dunce::simplified(&path);
            let (files, bytes) = receipt.backup(made.what).filter(|_| is_it)?;
            Some(Backup { files, bytes })
        };
        let made = after.made.iter().map(|made| Made {
            what: made.what,
            path: made.path.clone(),
            directory: made.directory.clone(),
            zip: made.zip,
            place: made.place,
            behind: made.stamp.is_some() && now.as_ref().is_some_and(|now| *now != made.stamp),
            backup: backup(made),
        });
        let made = made.collect();
        let id = &job.record.id;
        let kept = lock(&self.0.finishing.kept).contains(id);
        let doing = lock(&self.0.finishing.doing);
        let unnoted = lock(&self.0.finishing.unnoted);
        let view = |step: &Step, kind| {
            let key = (id.clone(), kind);
            let doing = doing.get(&key).copied();
            match unnoted.get(&key).filter(|_| doing.is_none()) {
                Some((_, why)) => Step::failed(why.clone()).view(None, false),
                None => step.view(doing, kept),
            }
        };
        let is_off = after.share.state == StepState::Off;
        Some(AfterView {
            files: view(&after.files, FinishStep::Files),
            place: view(&after.place, FinishStep::Place),
            share: view(&after.share, FinishStep::Share),
            asks_first: after.asks_first && is_off && self.shares(job),
            elsewhere: after.found.unwrap_or_default().elsewhere,
            pictures: after.pictures,
            only_mod: after.only_mod,
            made,
            left: after.left,
        })
    }

    /// Take a step now that failed or waits: the person asked. `game_closed`
    /// is their word that the game does not run.
    pub async fn take_step(
        &self,
        id: String,
        step: FinishStep,
        game_closed: bool,
    ) -> Result<Job, String> {
        self.make_due(&id, step, |_| Ok(())).await?;
        self.take(&id, step, now_ms(), game_closed).await;
        self.view_of(id).await
    }

    /// Have what waits for the game to let go of the job's world come out in a
    /// copy beside it now, and the world stay as it is.
    pub async fn put_beside(&self, id: String) -> Result<Job, String> {
        let into_copy = |job: &mut JobDir| {
            // The job alone can take it out of there again.
            if job.in_its_map().is_some_and(|own| own == job.dir) {
                return Err("This translation is in its map already.".into());
            }
            job.record.options.in_place = false;
            job.save().map_err(detail)
        };
        self.make_due(&id, FinishStep::Place, into_copy).await?;
        self.take(&id, FinishStep::Place, now_ms(), false).await;
        self.view_of(id).await
    }

    /// Have a step be taken at the next look, whatever became of it before.
    async fn make_due(
        &self,
        id: &str,
        step: FinishStep,
        change: impl FnOnce(&mut JobDir) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        let (this, id) = (self.clone(), id.to_owned());
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let mut job = this.open_job(&id)?;
            if job.record.state != JobState::Completed {
                return Err("Only a finished translation can be put to use.".into());
            }
            change(&mut job)?;
            let mut after = this.after(&job);
            after.decide(step, true);
            after.told = true;
            this.keep_after(&job, &after)
        })
        .await
    }

    /// Leave a step out that waits or did not go through: the person turned it
    /// down.
    pub async fn leave_step(&self, id: String, step: FinishStep) -> Result<Job, String> {
        let (this, key) = (self.clone(), id.clone());
        blocking(move || {
            let _lease = this.lease_to_change(&key)?;
            this.drop_step(&this.open_job(&key)?, step)
        })
        .await?;
        self.view_of(id).await
    }

    pub(crate) async fn view_of(&self, id: String) -> Result<Job, String> {
        let this = self.clone();
        blocking(move || this.open_job(&id).and_then(|job| this.view(&job, true))).await
    }

    /// The person undid or turned down a step: it stays undone.
    pub(crate) fn drop_step(&self, job: &JobDir, step: FinishStep) -> Result<(), String> {
        let Some(mut after) = After::load(&job.dir) else {
            return Ok(());
        };
        after.decide(step, false);
        after.save(&job.dir)
    }

    /// What came out of the job's map was put there some other way than by
    /// itself.
    pub(crate) fn keep_made(
        &self,
        job: &JobDir,
        saved: &SavedMap,
        stamp: Option<String>,
    ) -> Result<(), String> {
        let mut after = self.after(job);
        after.saved(saved, stamp.as_ref());
        after.save(&job.dir)
    }

    /// The resource packs that jobs of the map at `map` wrote for it.
    pub(crate) fn packs_made(&self, map: &Path) -> Vec<PathBuf> {
        let jobs = self.job_ids().into_iter();
        let jobs = jobs.filter_map(|id| self.open_job(&id).ok());
        let own = jobs.filter(|job| Path::new(&job.record.modpack) == map);
        let made = own.filter_map(|job| After::load(&job.dir));
        let made = made.flat_map(|after| after.made);
        made.filter(|made| made.what != MadeKind::Map)
            .map(|made| made.path.into())
            .collect()
    }

    /// What came out of the job's map lies where `there` says now, if it does.
    pub(crate) fn made_moved(
        &self,
        job: &JobDir,
        there: impl Fn(&str) -> Option<String>,
    ) -> Result<(), String> {
        let Some(mut after) = After::load(&job.dir) else {
            return Ok(());
        };
        for made in &mut after.made {
            for path in [&mut made.path, &mut made.directory] {
                if let Some(now) = there(path) {
                    *path = now;
                }
            }
        }
        after.save(&job.dir)
    }

    /// What came out of the job's map is not there any more.
    pub(crate) fn forget_made(&self, job: &JobDir) -> Result<(), String> {
        let mut after = self.after(job);
        after.made.clear();
        after.left.clear();
        after.pictures = 0;
        after.save(&job.dir)
    }

    /// The step was taken some other way than by itself.
    pub(crate) fn step_done(&self, job: &JobDir, step: FinishStep) -> Result<(), String> {
        let Some(mut after) = After::load(&job.dir) else {
            return Ok(());
        };
        after.step(step).settle(Taken::Done, now_ms(), true);
        after.save(&job.dir)
    }

    /// The person named the pack: it can be shared now.
    pub(crate) fn job_named(&self, job: &JobDir) -> Result<(), String> {
        match After::load(&job.dir) {
            Some(mut after) if after.share.hold == Some(Hold::Name) => {
                after.share = Step::when(true);
                self.keep_after(job, &after)
            }
            _ => Ok(()),
        }
    }

    /// The job's folder is back: what waited for it is due.
    pub(super) fn folder_found(&self, job: &JobDir) -> Result<(), String> {
        let Some(mut after) = After::load(&job.dir) else {
            return Ok(());
        };
        for kind in FinishStep::ALL {
            let step = after.step(kind);
            if step.hold == Some(Hold::Folder) {
                *step = Step::when(true);
            }
        }
        self.keep_after(job, &after)
    }

    pub(super) async fn keep_finishing(&self) {
        loop {
            self.finish_due(now_ms()).await;
            tokio::select! {
                () = tokio::time::sleep(LOOK) => {}
                () = self.0.keeper.steps.notified() => {}
            }
        }
    }

    /// Take every step whose time has come at `now`.
    pub(crate) async fn finish_due(&self, now: u64) {
        for id in self.jobs_left().await {
            self.finish_job(id, now).await;
        }
    }

    pub(crate) async fn finish_job(&self, id: String, now: u64) {
        for step in FinishStep::ALL {
            self.take(&id, step, now, false).await;
        }
        let this = self.clone();
        let _ = blocking(move || {
            this.tell_finished(&id);
            Ok(())
        })
        .await;
    }

    /// Whether the job still has its turn to go into its game.
    pub(crate) fn is_to_come(&self, job: &JobDir) -> bool {
        After::load(&job.dir).is_some_and(|after| after.place.state == StepState::Todo)
    }

    /// The jobs something of this is left for. The last one comes last: of
    /// those that wait for one game it is what the person wants in there.
    async fn jobs_left(&self) -> Vec<String> {
        let this = self.clone();
        blocking(move || {
            let mut left = lock(&this.0.finishing.left);
            let ids = match left.take() {
                Some(ids) => ids.into_iter().collect(),
                None => this.job_ids(),
            };
            let ids: BTreeSet<String> = ids
                .into_iter()
                .filter(|id| {
                    After::load(&this.jobs_dir().join(id)).is_some_and(|after| after.is_open())
                })
                .collect();
            let mut list: Vec<String> = ids.iter().cloned().collect();
            *left = Some(ids);
            drop(left);
            list.sort_by_cached_key(|id| this.open_job(id).map_or(0, |job| job.record.updated_ms));
            Ok(list)
        })
        .await
        .unwrap_or_default()
    }

    /// Put a finished translation into its game once more, in the way that is
    /// the right one now. What cannot be done yet waits as ever.
    pub(crate) async fn place_now(&self, id: &str) {
        let (this, key) = (self.clone(), id.to_owned());
        let begun = blocking(move || {
            let lease = this.lease(&key, None)?;
            let job = this.open_job(&key)?;
            let mut after = this.after(&job);
            after.place = Step::when(true);
            this.keep_after(&job, &after)?;
            drop(lease);
            Ok(())
        });
        match begun.await {
            Ok(()) => self.take(id, FinishStep::Place, now_ms(), false).await,
            Err(error) => moru_core::warn!("{id} stays in the game as it is: {error}"),
        }
    }

    /// Whether something of what follows the job is on its way, or waits for
    /// nothing but the game to close.
    pub(super) fn places_soon(&self, job: &JobDir) -> bool {
        let Some(after) = After::load(&job.dir) else {
            return false;
        };
        after.steps().iter().any(|step| {
            step.state == StepState::Todo
                && matches!(step.hold, None | Some(Hold::Game | Hold::World))
        })
    }

    /// Whether what holds the job only reads its rows.
    pub(crate) fn finishing(&self, id: &str) -> bool {
        lock(&self.0.finishing.holds).contains(id)
    }

    /// Take one step of the job if it is due.
    async fn take(&self, id: &str, kind: FinishStep, now: u64, game_closed: bool) {
        lock(&self.0.finishing.holds).insert(id.to_owned());
        self.take_if_due(id, kind, now, game_closed).await;
        lock(&self.0.finishing.holds).remove(id);
    }

    async fn take_if_due(&self, id: &str, kind: FinishStep, now: u64, game_closed: bool) {
        let doing = (id.to_owned(), kind);
        let unnoted = &self.0.finishing.unnoted;
        if lock(unnoted).get(&doing).is_some_and(|(at, _)| *at > now) {
            return;
        }
        let this = self.clone();
        let key = id.to_owned();
        let ready = blocking(move || {
            // Whoever reads it is through in a moment; a run keeps it, and the
            // next look finds it.
            let lease = this
                .lease_in_turn(&key, None, || false)
                .inspect_err(|_| {
                    if this.is_kept(&key, true) {
                        this.tell_job(&key)
                    }
                })
                .map_err(String::from)?;
            let job = this.open_job(&key)?;
            let mut after = After::load(&job.dir).ok_or("Nothing is left to do.")?;
            if job.record.state != JobState::Completed || !after.step(kind).due(now) {
                return Ok(None);
            }
            if let Some(taken) = this.still_held(&job, kind, game_closed) {
                // Waiting on is no news.
                if after.step(kind).hold == held(&taken) {
                    return Ok(None);
                }
                after.step(kind).settle(taken, now, false);
                after.save(&job.dir)?;
                drop(lease);
                this.tell_job(&key);
                return Ok(None);
            }
            Ok(Some((lease, job)))
        })
        .await;
        let Ok(Some((lease, job))) = ready else {
            return;
        };
        lock(&self.0.finishing.doing).insert(doing.clone(), now_ms());
        self.tell_job(id);
        let taken = match kind {
            FinishStep::Files => self.make_files(id.to_owned()).await,
            FinishStep::Place => self.place(id.to_owned(), game_closed).await,
            FinishStep::Share => self.share(&job, lease).await,
        };
        lock(&self.0.finishing.doing).remove(&doing);
        // Somebody works on the job right now: the step is taken at the next look.
        let is_kept = matches!(&taken, Taken::Failed(error) if error.contains(IN_USE));
        self.is_kept(id, is_kept);
        if is_kept {
            self.tell_job(id);
            return;
        }
        let why = match &taken {
            Taken::Failed(error) | Taken::Wait(_, Some(error), _) => Some(error.clone()),
            _ => None,
        };
        if let Some(error) = &why {
            self.0.logs.line(format_args!(
                "job {id}: {kind:?} did not go through: {error}"
            ));
        }
        let kept = After::load(&job.dir).map_or(Ok(()), |mut after| {
            match &taken {
                Taken::Exported(pictures, only_mod) => {
                    after.pictures = *pictures;
                    after.only_mod.clone_from(only_mod);
                }
                Taken::Saved(saved, stamp) => after.saved(saved, stamp.as_ref()),
                _ => {}
            }
            after.step(kind).settle(taken, now, true);
            after.save(&job.dir)
        });
        match kept {
            Ok(()) => {
                lock(unnoted).remove(&doing);
            }
            Err(error) => {
                moru_core::warn!("how {id} went on could not be saved: {error}");
                let again = now_ms() + MINUTE_MS;
                lock(unnoted).insert(doing, (again, why.unwrap_or(error)));
            }
        }
        self.tell_job(id);
    }

    /// Note whether somebody else has the job. Whether that is news.
    fn is_kept(&self, id: &str, kept: bool) -> bool {
        let mut all = lock(&self.0.finishing.kept);
        match kept {
            true => all.insert(id.to_owned()),
            false => all.remove(id),
        }
    }

    /// What keeps a step from being taken now, without touching anything.
    fn still_held(&self, job: &JobDir, kind: FinishStep, game_closed: bool) -> Option<Taken> {
        if let Err(error) = self.check_bound_instance(job) {
            return (error == REVOKED).then_some(Taken::Wait(Hold::Folder, None, None));
        }
        if kind != FinishStep::Place {
            return None;
        }
        if job.record.options.map {
            let options = &job.record.options;
            let in_place = goes_into_world(options).then(|| options.map_way());
            return self.map_held(job, in_place?, game_closed);
        }
        // The mod shows it in a game that runs too. One that had to wait for
        // the game once has files to change after all.
        let waits = |after: After| after.place.hold == Some(Hold::Game);
        if !After::load(&job.dir).is_some_and(waits) && self.goes_in_at_once(job) {
            return None;
        }
        match self.game_of(job) {
            Ok(crate::GameState::Running) => Some(Taken::Wait(Hold::Game, None, None)),
            Ok(crate::GameState::Unknown) if !game_closed => {
                Some(Taken::Wait(Hold::GameUnsure, None, None))
            }
            _ => None,
        }
    }

    async fn make_files(&self, id: String) -> Taken {
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            let files = this.export_into(&job, &job.dir.join("exports"))?;
            Ok(Taken::Exported(files.pictures, this.only_mod(&job)))
        })
        .await
        .unwrap_or_else(folder_or_failed)
    }

    async fn place(&self, id: String, game_closed: bool) -> Taken {
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            if job.record.options.map {
                if goes_into_world(&job.record.options) {
                    return this.put_into_map(&job, job.record.options.map_way(), game_closed);
                }
                let saved = this.save_map_beside(&job)?;
                return Ok(Taken::Saved(saved, map_stamp(&job)?));
            }
            this.put_into_game(&job, game_closed)
        })
        .await
        .unwrap_or_else(folder_or_failed)
    }

    /// Into the job's instance, in place of an earlier translation there.
    fn put_into_game(&self, job: &JobDir, game_closed: bool) -> Result<Taken, String> {
        let Ok(_gate) = self.apply_gate() else {
            return Ok(Taken::Wait(Hold::Game, None, None));
        };
        let _applying = self.busy(crate::updater::Activity::Applying);
        let Some(before) = self.applied_before(job)? else {
            return Ok(placed(self.apply(job, game_closed, true)?));
        };
        let _lease = self.lease(&before.job.record.id, None)?;
        match self.undo(&before.job, game_closed)? {
            UndoOutcome::Undone { .. } => self.drop_step(&before.job, FinishStep::Place)?,
            UndoOutcome::Running => return Ok(Taken::Wait(Hold::Game, None, None)),
            UndoOutcome::Unknown => return Ok(Taken::Wait(Hold::GameUnsure, None, None)),
        }
        let outcome = self.apply(job, game_closed, true);
        if !matches!(outcome, Ok(ApplyOutcome::Applied { .. }))
            && let Err(error) = self.put_back(&before, game_closed, outcome.is_err())
        {
            moru_core::warn!(
                "{} did not go back into the game: {error}",
                before.job.record.id
            );
        }
        self.tell_job(&before.job.record.id);
        Ok(placed(outcome?))
    }

    /// The translation that was to take its place did not go in: the game has
    /// this one again. When it cannot go back now either, it is tried `again`,
    /// unless the other one is.
    fn put_back(
        &self,
        Before { job, language }: &Before,
        game_closed: bool,
        again: bool,
    ) -> Result<(), String> {
        let outcome = self.apply(job, game_closed, *language);
        if matches!(outcome, Ok(ApplyOutcome::Applied { .. })) {
            return self.step_done(job, FinishStep::Place);
        }
        if again && let Some(mut after) = After::load(&job.dir) {
            after.place = Step::when(true);
            self.keep_after(job, &after)?;
        }
        outcome.map(drop)
    }

    async fn share(&self, job: &JobDir, mut lease: Lease) -> Taken {
        if let Err(error) = self.publish_now(job, &mut lease).await {
            return error.into();
        }
        let found = After::load(&job.dir).and_then(|after| after.found);
        if let Some(found) = found
            && let Err(error) = self.report_run(job, found.failed, found.unsupported).await
        {
            moru_core::warn!("the run's report did not reach moru.gg: {error}");
        }
        Taken::Done
    }

    /// Say once that the job is done, with what became of it.
    fn tell_finished(&self, id: &str) {
        let Ok(job) = self.open_job(id) else { return };
        let Some(mut after) = After::load(&job.dir).filter(|after| !after.told) else {
            return;
        };
        // One nobody got to yet has nothing to say.
        if after
            .steps()
            .iter()
            .any(|step| step.state == StepState::Todo && step.hold.is_none())
        {
            return;
        }
        let Some(view) = self.after_view(&job) else {
            return;
        };
        self.notify_finished(&job, &view);
        after.told = true;
        if let Err(error) = after.save(&job.dir) {
            moru_core::warn!("that {id} was told could not be saved: {error}");
        }
    }
}

fn placed(outcome: ApplyOutcome) -> Taken {
    match outcome {
        ApplyOutcome::Applied { .. } => Taken::Done,
        ApplyOutcome::Running | ApplyOutcome::OtherJob => Taken::Wait(Hold::Game, None, None),
        ApplyOutcome::Unknown => Taken::Wait(Hold::GameUnsure, None, None),
    }
}

fn held(taken: &Taken) -> Option<Hold> {
    match taken {
        Taken::Wait(hold, ..) => Some(*hold),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
