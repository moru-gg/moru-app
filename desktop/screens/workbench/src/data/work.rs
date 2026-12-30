//! A translation at work.

use std::{sync::Arc, time::SystemTime};

use gpui::SharedString;
use moru_frame::{Both, Seen};
use serde::Deserialize;

use super::{
    Cost, Fresh, Game, Kind, MapWay, Pack, PayerKind, Problem, Span, Status, from_now,
    perhaps_from_now,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Pictures,
    Brief,
    Terms,
    Translate,
    Review,
    Redo,
    /// Into the game, or a map's copy.
    Place,
    /// To moru.gg.
    Share,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Todo,
    Doing,
    Done,
}

/// One part of the job: `run.stage` and `run.progress`.
#[derive(Clone, Debug, Deserialize)]
pub struct PartState {
    pub part: Part,
    pub state: Progress,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Work {
    pub pack: Arc<Pack>,
    /// The picture behind the pack on its own page.
    #[serde(default)]
    pub art: Option<SharedString>,
    pub way: Option<MapWay>,
    /// Of a map: what of it is translated, and what keeps it from there.
    #[serde(default)]
    pub map: Option<MapWork>,
    pub status: Status,
    /// Of the whole job, 0 to 1.
    pub progress: Option<f32>,
    pub minutes_left: Option<Span>,
    /// When the run that goes on now began.
    #[serde(default, deserialize_with = "perhaps_from_now")]
    pub since: Option<SystemTime>,
    pub stopping: Option<Stopping>,
    pub parts: Vec<PartState>,
    pub at: Option<Part>,
    /// The model that translates: 「Gemini 3.5 Flash Lite」.
    pub model: SharedString,
    /// Whose account it is on: 「Google」, 「ChatGPT」.
    pub ai: SharedString,
    pub payer: PayerKind,
    /// In the provider's batches, for about half the price.
    pub slow: bool,
    pub at_once: usize,
    /// `run.throttled`: a provider's limit leaves so many requests at once.
    pub slowed: Option<usize>,
    pub files: Vec<FileAtWork>,
    /// The newest first: `run.entry_done`, `run.corrected`.
    pub live: Vec<Live>,
    /// It goes into the game, or a map's copy is made, once it is done: `job.apply`.
    pub goes_in: bool,
    /// moru's own mod shows it as it comes: when that is seen, and in which language the game has to be.
    pub by_mod: Option<(Seen, Both)>,
    /// What of it the mod has got last, all of its kind.
    pub ready: Option<Kind>,
    /// None where there is no game that can be started here.
    pub game: Option<Game>,
    /// `run.placed`: what is done with it once all of it is translated.
    pub last: Option<StepNow>,
    /// `run.usage`
    pub spent: f64,
    pub waiting: Option<Waiting>,
    /// A limit stopped it, and it was told not to go on by itself.
    pub paused_by_limit: bool,
    pub need: Option<Need>,
    /// What it was not to cost more than.
    pub cap: Option<f64>,
    /// What is left at its price: `job_quote`.
    pub rest: Option<Fresh>,
    /// The most that would come to on top of what it cost so far.
    pub extra: Option<f64>,
    /// `job_ais`
    pub others: Vec<OtherAi>,
    /// The disk its files are on, if that has a name, and how much is free on it.
    #[serde(default)]
    pub disk: Option<(Option<SharedString>, u64)>,
    /// The events of `codex_login`, `claude_login` and `chatgpt_login`.
    pub sign_in: Option<SignIn>,
    pub problem: Option<Problem>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct MapWork {
    /// Lines of the map itself, and of its resource pack.
    pub lines: (usize, usize),
    #[serde(default)]
    pub pictures: usize,
    /// The world itself is changed, and not a copy of it.
    #[serde(default)]
    pub in_place: bool,
    /// The game has the world open. Otherwise it only has to be quit.
    #[serde(default)]
    pub is_open: bool,
    /// A copy of it is being written.
    #[serde(default)]
    pub saving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stopping {
    Pause,
    Cancel,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FileAtWork {
    pub path: SharedString,
    pub done: usize,
    pub total: usize,
}

/// What a reviewer found wrong with a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Format,
    Terminology,
    Style,
    Translation,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Fix {
    pub before: Option<SharedString>,
    pub fault: Fault,
    /// In the language it is translated into.
    pub reason: Option<SharedString>,
}

/// A line that was just translated, or changed after that.
#[derive(Clone, Debug, Deserialize)]
pub struct Live {
    pub id: u64,
    pub kind: Kind,
    pub file: SharedString,
    pub source: SharedString,
    pub text: SharedString,
}

/// The step that is being taken once everything is translated, and since when.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct StepNow {
    pub step: LastStep,
    #[serde(deserialize_with = "from_now")]
    pub since: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LastStep {
    /// The files are made.
    Files,
    /// They go into the game's folder, or beside the map.
    Place,
    Share,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    Limit,
    Network,
    /// Its AI doesn't answer, and others do.
    Silent,
    /// The last run went wrong.
    Retry,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Waiting {
    pub why: Wait,
    #[serde(deserialize_with = "from_now")]
    pub until: SystemTime,
    /// The provider named the time.
    pub sure: bool,
    pub detail: SharedString,
}

/// What only the person can put right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    Approval,
    Budget,
    Credit,
    SignIn,
    Model,
    Folder,
    MapPack,
    Version,
    Nothing,
    Batch,
    Disk,
    Trouble,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remedy {
    SeePrice,
    SignIn,
    TopUp,
    ChooseAi,
    FindFolder,
    FindPack,
    CheckAgain,
    Resume,
    OtherPack,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Need {
    pub what: Trouble,
    pub remedy: Remedy,
    pub detail: SharedString,
}

/// An AI that can go on with the job.
#[derive(Clone, Debug, Deserialize)]
pub struct OtherAi {
    pub id: SharedString,
    pub name: SharedString,
    pub cost: Cost,
    pub minutes: Option<Span>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum SignIn {
    /// The browser waits for the person.
    Browser,
    /// The same with a code, which [`moru_accounts::Ais`] shows.
    Code,
    Failed {
        cause: SharedString,
        detail: SharedString,
    },
}
