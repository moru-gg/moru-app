//! Translating a pack or a map. What has always done it works here without a window of its own. This remembers what it says,
//! shows it, and tells it what somebody wants.

mod ais;
mod finished;
mod headway;
mod heard;
mod lines;
mod looking;
mod looks;
mod maps;
mod open;
mod output;
mod price;
mod say;
mod shell;
mod terms;
mod working;

use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use gpui::{App, Context, Entity, SharedString};
use moru_frame::{Desk, Going, Wait};
use moru_pack::data::{Estimate, OtherAi};
use moru_rate::data::{Of, Pictures, Purpose};
use moru_translate::{Scope, TextKind};
use moru_workbench::data::{
    self, Act, Letters, Output, Source, Stage, Stopping,
    look::Look as Seen,
    review::{Picture, Review, RowId},
};
use translator::{
    Account, AiConnection, AiKind, AiState, Headway, Job, JobAi, JobsEvent, Now, Order, Quote,
    RunSays, Settings, WaitsFor,
};

use crate::{Ask, Changed, Engine, Shows, connect, play::now};
pub(crate) use ais::{Connecting, Step, is_same, takes_code};
pub(crate) use say::{ai as ai_name, is_account, model as model_name};

use finished::Finished;
use heard::{Heard, Kept};
use lines::Lines;
use looking::Look;
use maps::{Back, Lies, With};
use open::Keeping;
pub use open::{Chosen, can_read_what_is_here, chosen_before, left_by_its_window};
pub(crate) use open::{data_folder, has_translated};
use output::Files;
use price::Picked;
pub use terms::glossary;
use working::Around;

pub(crate) type Bench = translator::Workbench;

/// How many places are kept as somebody left them.
const PAGES: usize = 8;
/// How often what a run says is shown. It says more than anybody can read.
const OFTEN: Duration = Duration::from_millis(90);
/// How often it is shown that something still takes, of which nobody says anything meanwhile.
const STILL: Duration = Duration::from_secs(10);
/// How long what came of a translation is offered wherever its pack is.
const WORTH_A_LOOK: Duration = Duration::from_secs(12 * 60 * 60);

pub fn workbench(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let show = |engine: &Engine, _: &App| engine.translating.shown.clone();
    connect::<dyn Source, _>(engine, cx, &[Changed::Translating], show, |shows, ask| {
        Box::new(Screen { shows, ask })
    })
}

struct Screen {
    shows: Shows<Shown>,
    ask: Ask,
}

/// What the screen shows, made anew whenever something of it is different.
#[derive(Clone, Default)]
pub(crate) struct Shown(Arc<Everything>);

/// Two of them are only the same when nothing was made in between.
impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Default)]
struct Everything {
    pages: HashMap<SharedString, Sheets>,
    past: Arc<[data::Job]>,
    knows_past: bool,
    language: SharedString,
}

/// What there is at one place.
struct Sheets {
    stage: Stage,
    around: Around,
    review: Option<Arc<Review>>,
    looks: Arc<HashMap<RowId, Seen>>,
    plain_looks: Arc<HashMap<RowId, Seen>>,
    pictures: Arc<HashMap<SharedString, Picture>>,
    output: Arc<Output>,
}

impl Source for Screen {
    fn stage(&self, pack: &str) -> Stage {
        let shown = self.shows.now();
        let sheets = shown.0.pages.get(pack);
        sheets.map_or_else(|| looking::not_yet(pack), |sheets| sheets.stage.clone())
    }

    fn past(&self) -> Arc<[data::Job]> {
        self.shows.now().0.past.clone()
    }

    fn knows_past(&self) -> bool {
        self.shows.now().0.knows_past
    }

    fn language(&self) -> SharedString {
        self.shows.now().0.language.clone()
    }

    fn review(&self, pack: &str) -> Option<Arc<Review>> {
        self.shows.now().0.pages.get(pack)?.review.clone()
    }

    fn look(&self, pack: &str, row: &RowId, letters: Letters) -> Seen {
        let shown = self.shows.now();
        let look = shown.0.pages.get(pack).and_then(|of| match letters {
            Letters::Maps => of.looks.get(row),
            Letters::Games => of.plain_looks.get(row),
        });
        look.cloned().unwrap_or_default()
    }

    fn picture(&self, pack: &str, picture: &str) -> Picture {
        let shown = self.shows.now();
        let shown = shown.0.pages.get(pack);
        let picture = shown.and_then(|of| of.pictures.get(picture));
        picture.cloned().unwrap_or_default()
    }

    fn output(&self, pack: &str) -> Arc<Output> {
        let shown = self.shows.now();
        let sheets = shown.0.pages.get(pack);
        sheets.map_or_else(Arc::default, |sheets| sheets.output.clone())
    }

    fn act(&mut self, pack: &str, act: Act) -> Option<SharedString> {
        let page = pack.to_owned();
        self.ask
            .of(move |engine, cx| engine.act_on_translation(&page, act, cx));
        None
    }
}

/// What is looked at in one place.
#[derive(Default)]
struct Page {
    /// What the place goes by: a pack's id, or the folder or the file of something that is no pack here.
    id: String,
    /// The translation that is shown. None while it is still looked at what there is to translate.
    job: Option<String>,
    /// Somebody chose just this one: coming here doesn't look for anything else.
    is_chosen: bool,
    only: Option<Only>,
    /// The languages it is translated from and into this time, where those aren't the ones of all packs.
    from: Option<String>,
    into: Option<String>,
    /// It is the file of a pack, and is translated without the mods it only names.
    takes_file: bool,
    /// What was given there since, which is looked at in its place.
    instead: Option<PathBuf>,
    /// The resource pack a map is read with.
    with: With,
    /// A finished translation of a map that is to come out in this way, too.
    more: Option<(String, moru_core::world::MapWay)>,
}

impl Page {
    /// Whoever was here last wanted something else than what there is usually.
    fn is_wished(&self) -> bool {
        self.into.is_some() || self.takes_file || self.instead.is_some() || self.more.is_some()
    }
}

/// What of a pack is to be translated, when not all of it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Only {
    /// Some of its mods and packs.
    Parts(BTreeSet<Of>),
    /// What is for one thing, wherever it is.
    Kind(moru_core::purpose::Purpose),
    /// A world in it, by its folder's name.
    World(String),
}

#[derive(Default)]
pub(crate) struct Translating {
    /// None as long as it isn't open, or when it can't be.
    bench: Option<Bench>,
    /// Why it can't be opened.
    trouble: Option<String>,
    settings: Settings,
    /// The site translations are shared on. None where there is none.
    site: Option<String>,
    /// The language packs are looked at in, until one of them is in another.
    source: String,
    ais: Vec<AiConnection>,
    connecting: Option<Connecting>,
    /// Who is signed in to that site.
    account: Option<Account>,
    /// All of them, the newest first.
    jobs: Vec<Job>,
    /// The one looked at last comes first.
    pages: Vec<Page>,
    /// The packs here, by the folders of their games as the translator writes them.
    folders: HashMap<String, String>,
    look: Option<Look>,
    /// How the maps lie on the disk that somebody has looked at, by where they are.
    lies: HashMap<String, Lies>,
    /// Goes up with everything that is looked at, so that an answer that is late is known.
    turn: u64,
    heard: HashMap<String, Heard>,
    /// How far the jobs were that aren't done, as it was last written down.
    kept: HashMap<String, Kept>,
    keeps_far: Keeping,
    /// What only goes for a job while the program runs.
    notes: HashMap<String, Notes>,
    /// What the last look at a pack came to.
    estimates: HashMap<String, Estimate>,
    /// Mods that somebody picks on the page of their pack, to be told what they would take.
    picked: Option<Picked>,
    /// Something is to be shown in a moment.
    stirs: bool,
    /// One of them goes on without a word, and its pack says how long that takes.
    lasts: bool,
    /// How far somebody has got with the lines of the jobs, once that was asked for.
    headway: HashMap<String, Headway>,
    counts_lines: Keeping,
    glossary: terms::Kept,
    shown: Shown,
}

/// What is known of a job beside what the translator says of it.
#[derive(Default)]
struct Notes {
    stopping: Option<Stopping>,
    problem: Option<data::Problem>,
    /// What is left of it at its price, when that has to be shown first.
    rest: Option<Quote>,
    /// Who else could go on with it.
    others: Option<Vec<JobAi>>,
    /// The disk that was full, where disks have names, and what is free on it.
    disk: Option<(Option<SharedString>, u64)>,
    finished: Finished,
    lines: Option<Lines>,
    files: Files,
    back: Back,
}

impl Notes {
    /// What went wrong last. A pack's files say so themselves, where they are.
    fn problem_of(&self, job: &Job) -> Option<data::Problem> {
        let of_files = self.files.problem.as_ref().filter(|_| job.is_map);
        self.problem.as_ref().or(of_files).cloned()
    }

    /// Something else is done with it now, and what went wrong before is over.
    fn forget_problem(&mut self) {
        (self.problem, self.files.problem) = (None, None);
    }
}

/// What the translator says of its jobs, for the window's thread.
enum Told {
    Run {
        id: String,
        says: RunSays,
    },
    Ended(Box<Job>),
    Job(Box<Job>),
    /// A game has got what there is of it.
    Placed(String),
}

impl Told {
    fn of(event: JobsEvent<'_>) -> Option<Self> {
        Some(match event {
            JobsEvent::Run { id, message } => Self::Run {
                id: id.to_owned(),
                says: message.clone(),
            },
            JobsEvent::Done { result, .. } => Self::Ended(Box::new(result.job.clone())),
            JobsEvent::Failed { job, .. } => Self::Ended(Box::new(job.clone())),
            JobsEvent::Job { job } => Self::Job(Box::new(job.clone())),
            JobsEvent::Placed { id, .. } => Self::Placed(id.to_owned()),
            // Asked for from outside the window, which nobody can yet.
            JobsEvent::Open { .. } => return None,
        })
    }
}

/// Whether the job is still to go on, by itself or by somebody.
fn is_open(job: &Job) -> bool {
    !matches!(job.now, Now::Done | Now::Stopped)
}

impl Translating {
    /// The mods whose words are to stay as they are.
    pub(crate) fn skips(&self) -> BTreeSet<String> {
        let skips = &self.settings.translation.skip_mods;
        skips.iter().cloned().collect()
    }

    /// Whether moru looks by itself for what people have shared on moru.gg. As long as nobody knows, it doesn't.
    pub(crate) fn finds_shared(&self) -> bool {
        self.bench.is_some() && self.settings.check_existing
    }

    /// Whether it is open, or can't be.
    pub(crate) fn is_settled(&self) -> bool {
        self.bench.is_some() || self.trouble.is_some()
    }

    fn job(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|job| job.id == id)
    }

    fn page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    /// The translation that is shown at a place.
    fn job_at(&self, page: &str) -> Option<&Job> {
        self.job(self.page(page)?.job.as_deref()?)
    }

    fn is_shown(&self, job: &str) -> bool {
        self.pages
            .iter()
            .any(|page| page.job.as_deref() == Some(job))
    }

    fn notes(&mut self, job: &str) -> &mut Notes {
        self.notes.entry(job.to_owned()).or_default()
    }

    fn keep(&mut self, job: Job) {
        self.jobs.retain(|known| known.id != job.id);
        let after = |known: &Job| known.updated_ms > job.updated_ms;
        let at = self.jobs.partition_point(after);
        self.jobs.insert(at, job);
    }

    /// What the place goes by where a folder is translated.
    fn place_of(&self, folder: &str) -> SharedString {
        self.place_at(folder).to_owned().into()
    }

    fn place_at<'a>(&'a self, folder: &'a str) -> &'a str {
        self.folders.get(folder).map_or(folder, String::as_str)
    }

    /// The job at a place that isn't through yet, the newest first.
    fn open_job_of(&self, page: &str) -> Option<&Job> {
        let mut jobs = self.jobs.iter();
        jobs.find(|job| is_open(job) && self.place_at(&job.modpack) == page)
    }

    /// Shows a job where its pack is.
    fn show_job(&mut self, page: &str, job: &str) {
        if self.look.as_ref().is_some_and(|look| look.page == page) {
            self.look = None;
        }
        if let Some(page) = self.pages.iter_mut().find(|known| known.id == page) {
            page.job = Some(job.to_owned());
        }
    }

    /// Whoever comes there next hasn't asked for the job that is shown now.
    fn leave_choice(&mut self, page: &str) {
        if let Some(page) = self.pages.iter_mut().find(|known| known.id == page) {
            page.is_chosen = false;
        }
    }
}

impl Engine {
    /// Shows at once what has become of what somebody did.
    pub(crate) fn show_translating(&mut self, cx: &mut Context<Self>) {
        let translating = &self.translating;
        let pages = translating.pages.iter().filter_map(|page| {
            let sheets = self.sheets(page)?;
            Some((SharedString::from(page.id.clone()), sheets))
        });
        let everything = Everything {
            pages: pages.collect(),
            past: self.past(),
            knows_past: translating.is_settled(),
            language: self.usual_languages(cx).1.into(),
        };
        self.translating.shown = Shown(Arc::new(everything));
        cx.emit(Changed::Translating);
    }

    /// Shows in a moment what has changed: a run says so much that nobody could see all of it.
    fn stir(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.translating.stirs, true) {
            return;
        }
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(OFTEN).await;
            let show = |engine: &mut Self, cx: &mut Context<Self>| {
                engine.translating.stirs = false;
                engine.show_translating(cx);
            };
            engine.update(cx, show).ok();
        })
        .detach();
    }

    /// Has a pack say how long something with its translation takes, for as long as it does.
    fn show_lasting(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.translating.lasts, true) {
            return;
        }
        cx.spawn(async move |engine, cx| {
            loop {
                cx.background_executor().timer(STILL).await;
                let show = |engine: &mut Self, cx: &mut Context<Self>| {
                    let translating = &mut engine.translating;
                    translating.lasts = translating.jobs.iter().any(working::is_lasting);
                    if translating.lasts {
                        engine.show_translating(cx);
                    }
                    engine.translating.lasts
                };
                if !engine.update(cx, show).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn sheets(&self, page: &Page) -> Option<Sheets> {
        let translating = &self.translating;
        let Some(job) = page.job.as_deref().and_then(|id| translating.job(id)) else {
            return Some(Sheets {
                stage: self.stage_of_look(&page.id)?,
                around: Around::default(),
                review: None,
                looks: Arc::default(),
                plain_looks: Arc::default(),
                pictures: Arc::default(),
                output: Arc::default(),
            });
        };
        let notes = translating.notes.get(&job.id);
        let lines = notes.and_then(|notes| notes.lines.as_ref());
        let around = self.around(job);
        Some(Sheets {
            stage: self.stage_of_job(job, &around),
            around,
            review: lines.map(|lines| lines.shown.clone()),
            looks: lines.map_or_else(Arc::default, |lines| lines.looks.shown()),
            plain_looks: lines.map_or_else(Arc::default, |lines| lines.plain_looks.shown()),
            pictures: lines.map_or_else(Arc::default, |lines| lines.pictures.shown()),
            output: Arc::new(self.output_of(job)),
        })
    }

    fn stage_of_job(&self, job: &Job, around: &Around) -> Stage {
        match working::is_through(job) {
            true => Stage::Done(Arc::new(self.done(job, around))),
            false => Stage::Work(Arc::new(self.work_on(job, around))),
        }
    }

    /// Shows it when one of the packs that are translated is another now: its game was started or closed, or it was counted.
    fn look_around(&mut self, cx: &mut Context<Self>) {
        let translating = &self.translating;
        let is_another = translating.shown.0.pages.iter().any(|(page, sheets)| {
            let job = translating.job_at(page);
            job.is_some_and(|job| self.around(job) != sheets.around)
        });
        if is_another {
            self.stir(cx);
        }
    }

    /// What the translator says of its jobs, as it comes.
    fn told(&mut self, told: Told, cx: &mut Context<Self>) {
        match told {
            Told::Run { id, says } => self.hear_run(id, &says, cx),
            Told::Ended(job) => {
                if let Some(heard) = self.translating.heard.get_mut(&job.id) {
                    heard.end(&job.now);
                }
                self.translating.notes(&job.id).stopping = None;
                self.follow(*job, cx);
            }
            Told::Job(job) => {
                if job.now != Now::Running {
                    self.translating.notes(&job.id).stopping = None;
                }
                self.follow(*job, cx);
            }
            Told::Placed(id) => {
                // 망치 shows what a run has so far, each time it is through with a kind of text.
                let job = self.translating.job(&id);
                let running = job.filter(|job| job.now == Now::Running);
                let pack = running.map(|job| self.translating.place_at(&job.modpack).to_owned());
                if let Some(pack) = pack {
                    if let Some(heard) = self.translating.heard.get_mut(&id) {
                        heard.is_shown();
                    }
                    self.count_soon(&pack, cx);
                }
            }
        }
        self.stir(cx);
    }

    /// Whether a job is at it.
    pub fn translates(&self) -> bool {
        let mut jobs = self.translating.jobs.iter();
        jobs.any(|job| working::is_at_work(&job.now))
    }

    fn hear_run(&mut self, id: String, says: &RunSays, cx: &mut Context<Self>) {
        let begun = match says {
            RunSays::Job { job, .. } => Some(&**job),
            RunSays::Lane(_) => None,
        };
        let spoke = begun.and_then(|job| {
            let pack = self.translating.place_at(&job.modpack);
            self.percent_in(pack, &job.target)
        });
        let translating = &mut self.translating;
        let heard = translating.heard.entry(id.clone()).or_default();
        if begun.is_some() {
            // A finished job that has more to do counts from the start.
            if heard.is_over {
                *heard = heard.once_more();
            }
            heard.before = heard.before.or(spoke);
        }
        let known = || translating.jobs.iter().find(|job| job.id == id);
        if let Some(job) = begun.or_else(known) {
            let parts = working::parts(job, heard, says);
            heard.hear(says, &parts, Instant::now());
        }
        if let Some(job) = begun {
            self.follow(job.clone(), cx);
        }
        self.keep_far(&id, cx);
    }

    /// What there is to do when a job is another than it was.
    fn follow(&mut self, job: Job, cx: &mut Context<Self>) {
        let id = job.id.clone();
        let is_in = |job: &Job| {
            let place = job.after.as_ref().map(|after| after.place.state);
            place == Some("done") && job.applied
        };
        let was_in = self.translating.job(&id).map(is_in);
        let (now_in, folder) = (is_in(&job), job.modpack.clone());
        let is_done = working::is_done(&job);
        if working::is_lasting(&job) {
            self.show_lasting(cx);
        }
        match &job.now {
            now if now.waits_for_network() => self.miss_network(cx),
            // Its AI has answered.
            Now::Running => self.look_at_sign_in(cx),
            _ => {}
        }
        let goes_on = matches!(job.now, Now::Running | Now::Queued | Now::Done);
        let (needs_price, needs_room) = (working::needs_price(&job), working::needs_room(&job));
        self.translating.keep(job);
        let is_shown = self.translating.is_shown(&id);
        if goes_on {
            let notes = self.translating.notes(&id);
            (notes.rest, notes.others) = (None, None);
        } else {
            if needs_price {
                self.ask_price(&id, cx);
            }
            if needs_room {
                self.ask_room(&id, cx);
            }
            let is_asked = self.translating.notes(&id).others.is_some();
            if is_shown && !is_asked {
                self.ask_others(&id, cx);
            }
        }
        if is_done {
            self.keep_far(&id, cx);
            self.translating.headway.remove(&id);
            // While somebody goes over its lines it changes with every one of them: it is read when he is through.
            let is_reviewed = self.translating.notes(&id).lines.is_some();
            if is_shown && !is_reviewed {
                self.read_finished(&id, cx);
            }
        }
        // What the pack says is something else now, wherever that is shown.
        if was_in.is_some_and(|was_in| was_in != now_in)
            && let Some(pack) = self.translating.folders.get(&folder).cloned()
        {
            self.look_at(&pack, cx);
        }
    }

    /// Has the translator do something with a job, and says on its page why it doesn't.
    fn tell<Done: Send + 'static>(
        &mut self,
        id: &str,
        call: impl AsyncFnOnce(Bench, String) -> Result<Done, String> + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &str, Done, &mut Context<Self>) + 'static,
    ) {
        let Some(bench) = self.translating.bench.clone() else {
            return;
        };
        self.translating.notes(id).forget_problem();
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || call(bench, asked).await,
            cx,
            move |engine, done, cx| {
                match done {
                    Ok(done) => then(engine, &id, done, cx),
                    Err(error) => {
                        log::warn!("job {id}: {error}");
                        let problem = say::problem(&error);
                        // Nobody has seen what it costs: that comes onto the button.
                        if problem.code == "price-unseen" {
                            engine.ask_price(&id, cx);
                        }
                        let notes = engine.translating.notes(&id);
                        (notes.stopping, notes.problem) = (None, Some(problem));
                    }
                }
                engine.show_translating(cx);
            },
        );
    }

    /// The same for what answers with the job as it is then.
    fn tell_and_keep(
        &mut self,
        id: &str,
        call: impl AsyncFnOnce(Bench, String) -> Result<Job, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.tell(id, call, cx, |engine, _, job, cx| engine.follow(job, cx));
    }

    fn act_on_translation(&mut self, page: &str, act: Act, cx: &mut Context<Self>) {
        let job = self.translating.job_at(page).map(|job| job.id.clone());
        match (act, job) {
            (Act::Come, _) => self.come(page, cx),
            (Act::Leave, _) => self.go_from(page),
            (Act::Open(id), _) => self.open_job(page, &id, cx),
            (Act::Delete(id), _) => self.delete_job(&id, cx),
            // There is nothing else to show before they are counted.
            (Act::List, _) => {
                self.know_maps(|_| true, cx);
                return self.count_lines(cx);
            }
            (Act::Detach(id), _) => self.take_out(&id, cx),
            (Act::Read(id), _) => self.come_to_lines(page, &id, cx),
            (Act::ReconnectModel(model), _) => self.reconnect_model(model.to_string(), cx),
            (act, Some(job)) => self.act_on_job(page, &job, act, cx),
            (act, None) => self.act_on_look(page, act, cx),
        }
        self.show_translating(cx);
    }

    fn act_on_job(&mut self, page: &str, id: &str, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::CheckAgain => self.look_through(page, cx),

            Act::Pause => self.stop_job(id, Stopping::Pause, cx),
            Act::Stop => self.stop_job(id, Stopping::Cancel, cx),
            Act::Resume => self.resume_job(id, cx),
            Act::ResumeWith(ai) => self.resume_with(id, &ai, cx),
            Act::Fix => self.put_right(page, id, cx),
            Act::CancelSignIn => self.cancel_connecting(cx),
            Act::SetAtOnce(requests) => self.set_at_once(id, requests, cx),
            Act::SaveLog => self.save_log(id, cx),

            Act::Play => self.play_translated(page, cx),
            Act::PutIn { closed } => {
                self.translating.notes(id).back.forget();
                self.take_step(id, translator::FinishStep::Place, closed, cx)
            }
            Act::TakeOut => self.take_out_here(id, cx),
            Act::FindFolder => self.find_folder(id, cx),
            Act::SendFixes => self.send_fixes(id, cx),
            Act::RetryLeft => self.retry_left(id, cx),
            Act::ReviewAll => self.review_all(id, cx),
            Act::ReadPictures => self.read_pictures(id, cx),
            Act::Share => self.take_step(id, translator::FinishStep::Share, false, cx),
            Act::ShareWith(note) => self.share_with(id, &note, cx),
            Act::Name(name) => self.name_job(id, &name, cx),
            Act::OpenSite => self.open_site(id, cx),
            Act::SkipSharing => self.skip_sharing(id, cx),
            Act::AlwaysShare(on) => self.patch(serde_json::json!({ "auto_upload": on }), cx),
            Act::JoinSite => self.join_moru(cx),
            Act::StopJoining => self.stop_joining(cx),
            Act::LeaveSite => self.leave_moru(cx),

            Act::OpenFolder => self.open_made(id, cx),
            Act::ListFiles => self.list_files(id, cx),
            Act::SaveFiles { bilingual, per_mod } => self.save_files(id, bilingual, per_mod, cx),
            Act::SaveMap(way, to) => self.save_map(id, way, to, cx),
            Act::TranslateWay(way) => self.translate_way(page, id, way, cx),
            Act::Undo(how) => self.undo_map(id, how, cx),
            Act::KeepIn => self.translating.notes(id).back.forget(),

            Act::Save(_)
            | Act::Prepare(_)
            | Act::Apply(_)
            | Act::DropDraft
            | Act::StopRetranslating
            | Act::UndoBatch(_)
            | Act::AskPrice(_)
            | Act::ReadAgain
            | Act::EndReview
            | Act::Look(..)
            | Act::FillFont(..)
            | Act::Picture(_) => self.act_on_lines(id, act, cx),

            // Those are for what isn't a job yet, or for all of them.
            Act::Come
            | Act::Leave
            | Act::Open(_)
            | Act::Delete(_)
            | Act::List
            | Act::Detach(_)
            | Act::Read(_)
            | Act::TakeShared
            | Act::FindByName
            | Act::TranslateRest
            | Act::TranslateAnyway
            | Act::Install
            | Act::TranslateFile
            | Act::SetLanguages(..)
            | Act::ChooseMapPack { .. }
            | Act::ClearMapPack
            | Act::TakeOffered
            | Act::ChooseMap { .. }
            | Act::Give(_)
            | Act::SetInPlace(_)
            | Act::Choose(_)
            | Act::SetSlow(_)
            | Act::SetScope(_)
            | Act::PriceScope(_)
            | Act::PriceAis
            | Act::UseAi(_)
            | Act::ReconnectModel(_)
            | Act::SetTone(..)
            | Act::Begin(_)
            | Act::Watch => {}
        }
    }

    /// Somebody comes to where something is translated.
    fn come(&mut self, page: &str, cx: &mut Context<Self>) {
        self.know_folder(page);
        // Whoever left in the middle of its lines begins with the job itself.
        if let Some(job) = self.translating.job_at(page).map(|job| job.id.clone()) {
            self.end_review(&job, cx);
        }
        let translating = &mut self.translating;
        let known = translating.pages.iter().position(|known| known.id == page);
        let mut place = match known {
            Some(at) => translating.pages.remove(at),
            None => Page {
                id: page.to_owned(),
                ..Page::default()
            },
        };
        let is_chosen = std::mem::take(&mut place.is_chosen);
        let is_looked_at = translating
            .look
            .as_ref()
            .is_some_and(|look| look.page == page);
        // One that is through is looked at anew: the pack may have got something since.
        let shown = place.job.as_deref().and_then(|id| translating.job(id));
        let stays = is_looked_at || shown.is_some_and(|job| is_chosen || is_open(job));
        let is_wished = place.only.is_some() || place.is_wished();
        translating.pages.insert(0, place);
        translating.pages.truncate(PAGES);
        match is_wished {
            true if is_looked_at => {}
            true => self.look_through(page, cx),
            false if stays => {}
            false => {
                let open = self.translating.open_job_of(page);
                match open.map(|job| job.id.clone()) {
                    Some(job) => self.open_job(page, &job, cx),
                    None => self.look_through(page, cx),
                }
            }
        }
    }

    /// Learns the folder of this pack now; the others get theirs in their time.
    fn know_folder(&mut self, page: &str) {
        if self.translating.folders.values().any(|id| id == page) {
            return;
        }
        let Some(pack) = self.pack(page) else { return };
        let folder = self.launcher.game_folder(&pack.record).canonicalize();
        let folder = folder
            .ok()
            .and_then(|folder| Some(folder.to_str()?.to_owned()));
        if let Some(folder) = folder {
            self.translating.folders.insert(folder, page.to_owned());
        }
    }

    /// How the translation of a pack stands that isn't through yet, if there is one.
    pub(crate) fn unfinished(&self, pack: &str) -> Option<moru_frame::Translating> {
        let translating = &self.translating;
        let placing = || {
            let mut jobs = translating.jobs.iter();
            jobs.find(|job| working::is_placing(job) && translating.place_at(&job.modpack) == pack)
        };
        let job = translating.open_job_of(pack).or_else(placing)?;
        let heard = translating.heard.get(&job.id);
        let far = heard.and_then(|heard| heard.progress);
        let now = self.going(job)?;
        let left = match &job.now {
            Now::Waiting { at_ms, .. } => {
                let left = working::at(*at_ms).duration_since(SystemTime::now());
                Some(left.unwrap_or_default().as_secs_f64() / 60.)
            }
            _ if now == Going::Running => heard.and_then(|heard| heard.minutes_left),
            _ => None,
        };
        Some(moru_frame::Translating {
            percent: far
                .map(|far| (far * 100.) as u8)
                .filter(|_| now != Going::Placing),
            now,
            left: left.map(|minutes| minutes.ceil().max(1.) as u32),
            ai: say::account(say::provider(&job.crew.translate)),
        })
    }

    /// How all of those stand together that aren't through. One that waits for somebody counts more than one that runs.
    pub fn translations(&self) -> Option<Going> {
        let jobs = self.translating.jobs.iter();
        let goings = jobs.filter_map(|job| self.going(job));
        goings.min_by_key(|going| match going {
            Going::Needs(_) => 0,
            Going::Running | Going::Placing => 1,
            Going::Waiting(_) => 2,
            Going::Paused => 3,
        })
    }

    /// How a job stands that isn't through yet.
    fn going(&self, job: &Job) -> Option<Going> {
        let heard = self.translating.heard.get(&job.id);
        let is_at_work = heard.is_some_and(|heard| heard.control().is_some());
        Some(match &job.now {
            Now::Queued if !is_at_work => Going::Waiting(Wait::Turn),
            // Who is at work already waits for no turn, whatever was read of the job last.
            Now::Running | Now::Queued => Going::Running,
            Now::Waiting { why, .. } => Going::Waiting(say::waits_for(*why, self.is_cut_off(job))),
            Now::Paused { .. } => Going::Paused,
            Now::Needs { what, .. } => Going::Needs(say::needs(*what)),
            Now::Done if working::is_placing(job) => Going::Placing,
            Now::Done if working::waits_for_game(job) => Going::Waiting(Wait::Game),
            Now::Done | Now::Stopped => return None,
        })
    }

    /// Another AI somebody has a plan with, which could go on with the translation of a pack while its own does no more.
    pub(crate) fn plan_beside(&self, pack: &str) -> Option<OtherAi> {
        let job = self.translating.open_job_of(pack)?;
        let Now::Waiting {
            why: WaitsFor::Limit,
            ..
        } = job.now
        else {
            return None;
        };
        let own = say::provider(&job.crew.translate);
        let mut ais = self.translating.ais.iter();
        let plan = ais.find(|ai| {
            ai.kind == AiKind::Plan && ai.state == AiState::Ready && ai.provider != own
        })?;
        Some(OtherAi {
            id: plan.provider.clone().into(),
            name: say::account(&plan.provider),
        })
    }

    pub(crate) fn go_on_with_plan(&mut self, pack: &str, ai: SharedString, cx: &mut Context<Self>) {
        let job = self.translating.open_job_of(pack);
        let (Some(id), Some(bench)) = (job.map(|job| job.id.clone()), self.bench()) else {
            return;
        };
        let asked = id.clone();
        // What was shown of its price is agreed to, also where that is nothing.
        let ask = async move || bench.job_ais(asked).await;
        self.work(ask, cx, move |engine, others, cx| match others {
            Ok(others) => {
                engine.translating.notes(&id).others = Some(others);
                engine.resume_with(&id, &ai, cx);
            }
            Err(error) => log::info!("nobody says who could go on with {id}: {error}"),
        });
    }

    /// Signs in once more to the AI that translates a pack. The translation goes on by itself then.
    pub(crate) fn sign_in_again(&mut self, pack: &str, cx: &mut Context<Self>) {
        let job = self.translating.open_job_of(pack);
        if let Some(id) = job.map(|job| job.id.clone()) {
            self.put_right(pack, &id, cx);
        }
    }

    pub(crate) fn pause_translating(&mut self, pack: &str, cx: &mut Context<Self>) {
        let job = self.translating.open_job_of(pack);
        let running = job.filter(|job| working::is_at_work(&job.now));
        if let Some(id) = running.map(|job| job.id.clone()) {
            self.stop_job(&id, Stopping::Pause, cx);
        }
    }

    /// Lets the translation of a pack go on that was paused.
    pub(crate) fn go_on_translating(&mut self, pack: &str, cx: &mut Context<Self>) {
        let job = self.translating.open_job_of(pack);
        let paused = job.filter(|job| matches!(job.now, Now::Paused { .. }));
        if let Some(id) = paused.map(|job| job.id.clone()) {
            self.resume_job(&id, cx);
        }
    }

    /// When the last translation of a pack got through, as long as what came of it is worth a look. In milliseconds since 1970.
    pub(crate) fn finished(&self, pack: &str) -> Option<u64> {
        let job = self.last_job_of(pack)?;
        let since = now().saturating_sub(job.updated_ms);
        (working::is_done(job) && since < WORTH_A_LOOK.as_millis() as u64).then_some(job.updated_ms)
    }

    /// Those that were made elsewhere are no work of anybody here.
    fn last_job_of(&self, pack: &str) -> Option<&Job> {
        let mut jobs = self.translating.jobs.iter();
        jobs.find(|job| job.taken.is_none() && self.translating.place_at(&job.modpack) == pack)
    }

    /// Whether the translation of a pack into this language that is under way has read its pictures, or the last one has.
    pub(crate) fn pictures_read(&self, pack: &str, into: &str) -> Pictures {
        let translating = &self.translating;
        let job = translating.open_job_of(pack);
        let job = job.or_else(|| self.last_job_of(pack));
        let Some(job) = job.filter(|job| job.target == into && !job.is_mock) else {
            return Pictures::Unread;
        };
        let leaves = |scope: &Scope| scope.kinds.contains(&TextKind::Pictures);
        if job.scope.as_ref().is_some_and(leaves) || job.pictures_unread > 0 {
            return Pictures::Unread;
        }
        if working::is_done(job) {
            return Pictures::Read;
        }
        let heard = translating.heard.get(&job.id);
        match heard.and_then(|heard| heard.count(data::Part::Pictures)) {
            Some((done, all)) if done >= all && all > 0 => Pictures::ReadNow(all as u32),
            Some(_) => Pictures::Reading,
            None => Pictures::Unread,
        }
    }

    /// Has what came of it at hand for whoever comes to where the pack is translated.
    pub(crate) fn show_result(&mut self, pack: &str, cx: &mut Context<Self>) {
        if let Some(id) = self.last_job_of(pack).map(|job| job.id.clone()) {
            self.open_job(pack, &id, cx);
            self.show_translating(cx);
        }
    }

    fn open_job(&mut self, page: &str, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        let is_through = working::is_through(job);
        let (needs_price, needs_room) = (working::needs_price(job), working::needs_room(job));
        let goes_on = matches!(job.now, Now::Running | Now::Queued | Now::Done);
        if self.translating.page(page).is_none() {
            let place = Page {
                id: page.to_owned(),
                ..Page::default()
            };
            self.translating.pages.insert(0, place);
            self.translating.pages.truncate(PAGES);
        }
        self.leave_look(page);
        self.translating.show_job(page, id);
        if let Some(place) = self
            .translating
            .pages
            .iter_mut()
            .find(|place| place.id == page)
        {
            place.is_chosen = true;
        }
        self.translating.notes(id).forget_problem();
        self.know_maps(|job| job.id == id, cx);
        if is_through {
            return self.read_finished(id, cx);
        }
        if needs_price {
            self.ask_price(id, cx);
        }
        if needs_room {
            self.ask_room(id, cx);
        }
        if !goes_on {
            self.ask_others(id, cx);
        }
    }

    /// Whoever asks for it was asked already. It can be had back for as long as a pack that was thrown away.
    fn delete_job(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        let name = self.pack_of(job).name.clone();
        let throw = async |bench: Bench, id: String| bench.throw_job(id).await;
        self.tell(id, throw, cx, move |engine, id, refused, cx| {
            if let Some(refused) = refused {
                log::warn!("job {id} stays: {refused:?}");
                return engine.say(say::NOT_DELETED.say(cx), cx);
            }
            let of = id.to_owned();
            let back =
                move |engine: &mut Self, cx: &mut Context<Self>| engine.have_job_back(&of, cx);
            engine.say_with_undo(say::deleted(&name).say(cx), back, cx);
            engine.look_into_trash(cx);
            let translating = &mut engine.translating;
            translating.jobs.retain(|job| job.id != id);
            translating.heard.remove(id);
            translating.notes.remove(id);
            // Its place has nothing to show any more.
            let (gone, left) = std::mem::take(&mut translating.pages)
                .into_iter()
                .partition(|page| page.job.as_deref() == Some(id));
            translating.pages = left;
            let gone: Vec<Page> = gone;
            for page in gone {
                engine.come(&page.id, cx);
            }
        });
    }

    /// A job that was deleted, with everything in it.
    pub(crate) fn have_job_back(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let id = id.to_owned();
        let back = async move || bench.take_job_back(id).await;
        self.work(back, cx, |engine, back, cx| {
            match back {
                Ok(job) => {
                    let words = say::is_back(&engine.pack_of(&job).name).say(cx);
                    let translating = &mut engine.translating;
                    if let Some(kept) = translating.kept.get(&job.id) {
                        let heard = Heard::from_before(*kept);
                        translating.heard.insert(job.id.clone(), heard);
                    }
                    engine.follow(job, cx);
                    engine.say(words, cx);
                    engine.show_translating(cx);
                }
                Err(error) => {
                    log::warn!("a deleted job doesn't come back: {error}");
                    engine.say(crate::settings::EXPIRED.say(cx), cx);
                }
            }
            engine.look_into_trash(cx);
        });
    }

    /// Every translation somebody has made here, the newest first.
    fn past(&self) -> Arc<[data::Job]> {
        let jobs = self.translating.jobs.iter();
        let made = jobs.filter(|job| job.taken.is_none());
        made.map(|job| self.listed(job)).collect()
    }

    /// What the last look at a pack said its translation would take.
    pub(crate) fn estimate(&self, id: &str) -> Option<Estimate> {
        self.translating.estimates.get(id).cloned()
    }

    /// Only one mod of a pack is to be translated, by the path of its file.
    pub(crate) fn translate_mod(&mut self, id: &str, path: &str, cx: &mut Context<Self>) {
        let part = Of::Mod(path.to_owned().into());
        self.translate_parts(id, BTreeSet::from([part]), cx);
    }

    /// Only these mods, resource packs and data packs of a pack are.
    pub(crate) fn translate_parts(
        &mut self,
        id: &str,
        parts: BTreeSet<Of>,
        cx: &mut Context<Self>,
    ) {
        self.translate_only(id, Only::Parts(parts), cx);
    }

    /// Only lines for this are, from all over a pack.
    pub(crate) fn translate_kind(&mut self, id: &str, of: Purpose, cx: &mut Context<Self>) {
        use moru_core::purpose::Purpose as For;
        let purpose = match of {
            Purpose::Things => For::Things,
            Purpose::Menus => For::Menus,
            Purpose::Books => For::Books,
            Purpose::Quests => For::Quests,
            Purpose::Scripts => For::Scripts,
            Purpose::Code => For::Code,
        };
        self.translate_only(id, Only::Kind(purpose), cx);
    }

    /// A world of a pack is to be translated, by its folder's name.
    pub(crate) fn translate_map(&mut self, id: &str, world: &str, cx: &mut Context<Self>) {
        self.translate_only(id, Only::World(world.to_owned()), cx);
    }

    /// Whether a part of a pack can be translated by itself. Where there is a translation in the game that it would take the
    /// place of, only all that is left can be.
    pub(crate) fn takes_parts(&self, id: &str) -> bool {
        self.given_way(id, None).is_none()
    }

    /// What the translation of a pack leaves out that gives way to `another` one, or to a new one. It is in the game, or on its
    /// way there. None where there is none: 망치 shows moru.gg's beside one's own.
    fn given_way(&self, id: &str, another: Option<&str>) -> Option<Option<&Scope>> {
        let given = self.pack(id).and_then(|pack| pack.note.as_ref());
        if given.is_some_and(|note| note.is_in && !note.meant.by_mod) {
            return Some(None);
        }
        let gives_way = |job: &&Job| {
            let place = job.after.as_ref().map(|after| after.place.state);
            let waits = matches!(job.now, Now::Done) && matches!(place, Some("waiting" | "doing"));
            job.applied || waits || is_open(job)
        };
        let mut jobs = self.translating.jobs.iter().filter(|job| !job.is_map);
        let own = jobs.find(|job| {
            let is_there = self.translating.place_at(&job.modpack) == id;
            is_there && another != Some(job.id.as_str()) && gives_way(job)
        });
        own.map(|job| job.scope.as_ref())
    }

    /// The order for one that is taken up again. It doesn't go into the game by itself in place of one that has what it lacks.
    fn taken_up(&self, id: &str, order: Order) -> Order {
        let job = self.translating.job(id).filter(|job| !job.is_map);
        let lacks = job.and_then(|job| {
            let place = self.translating.place_at(&job.modpack);
            self.given_way(place, Some(id)).zip(job.scope.as_ref())
        });
        let takes_out = lacks.is_some_and(|(of, scope)| {
            let skips = &self.translating.settings.translation.skip_mods;
            let usual = looking::usual_scope(scope.mods.iter(), skips, scope);
            looking::leave_in(scope.clone(), &usual, of) != *scope
        });
        match takes_out {
            true => Order {
                apply: Some(false),
                ..order
            },
            false => order,
        }
    }

    fn translate_only(&mut self, id: &str, only: Only, cx: &mut Context<Self>) {
        if !matches!(only, Only::World(_)) && !self.takes_parts(id) {
            return self.look_for(id, None, None, cx);
        }
        if !self.look_only_at(id, &only, cx) {
            self.look_for(id, Some(only), None, cx);
        }
    }

    /// The next look at a pack is into this language. The others are translated into the one they always were.
    pub(crate) fn translate_into(&mut self, id: &str, language: &str, cx: &mut Context<Self>) {
        self.look_for(id, None, Some(language.to_owned()), cx);
    }

    /// Whoever comes there next finds it.
    fn look_for(
        &mut self,
        id: &str,
        only: Option<Only>,
        into: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.leave_look(id);
        self.translating.pages.retain(|page| page.id != id);
        self.translating.pages.insert(
            0,
            Page {
                id: id.to_owned(),
                only,
                into,
                ..Page::default()
            },
        );
        self.show_translating(cx);
    }

    /// Somebody has gone back from there. The next one to come has not asked for a part of it, or for another language.
    fn go_from(&mut self, page: &str) {
        let mut pages = self.translating.pages.iter_mut();
        let Some(place) = pages.find(|place| place.id == page) else {
            return;
        };
        let was_part = place.only.take().is_some();
        if was_part || place.is_wished() {
            self.leave_look(page);
        }
    }
}
