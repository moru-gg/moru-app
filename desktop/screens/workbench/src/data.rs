//! What this screen wants to know, and what can be asked for on it.
//!
//! Everything has a name in the engine that translates today (`app/src-tauri`), which each part names: a command by its
//! name, a field of `JobInfo` as `job.…`, an event of `watch_jobs` as `run.…`.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::SharedString;
use serde::{Deserialize, Deserializer};

mod done;
pub mod look;
mod map;
pub mod review;
mod start;
mod work;

pub use self::{done::*, map::*, start::*, work::*};
use review::{Picture, Review, RowId, Tool};

/// Times in the sample are minutes from now, so that nothing in it grows old.
fn from_now<'de, D: Deserializer<'de>>(minutes: D) -> Result<SystemTime, D::Error> {
    f64::deserialize(minutes).map(minutes_from_now)
}

fn perhaps_from_now<'de, D: Deserializer<'de>>(minutes: D) -> Result<Option<SystemTime>, D::Error> {
    Ok(Option::deserialize(minutes)?.map(minutes_from_now))
}

fn minutes_from_now(minutes: f64) -> SystemTime {
    let away = Duration::from_secs_f64(minutes.abs() * 60.);
    let now = SystemTime::now();
    if minutes < 0. { now - away } else { now + away }
}

pub trait Source: 'static {
    /// Where the translation of this pack stands. Asked for with [`Act::Come`].
    fn stage(&self, pack: &str) -> Stage;

    /// Every translation, the newest first.
    fn past(&self) -> Arc<[Job]>;

    /// Whether they have been read; before that there only seem to be none.
    fn knows_past(&self) -> bool;

    /// The language packs are translated into, by its code in the game.
    fn language(&self) -> SharedString;

    /// The lines of a finished translation: `review_rows`, with `review_places`, `review_batches` and `review_terms`.
    fn review(&self, pack: &str) -> Option<Arc<Review>>;

    /// How a line looks in the game: `map_look`, asked for with [`Act::Look`].
    fn look(&self, pack: &str, row: &RowId, letters: Letters) -> look::Look;

    /// A picture with words on it: `picture`, asked for with [`Act::Picture`].
    fn picture(&self, pack: &str, picture: &str) -> Picture;

    /// What a finished translation can be saved as.
    fn output(&self, pack: &str) -> Arc<Output>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, pack: &str, act: Act) -> Option<SharedString>;
}

/// Which letters a line is looked at in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Letters {
    /// As the map has it.
    #[default]
    Maps,
    /// In the game's own, whatever font the map asks for.
    Games,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody comes here: `select`, then `scan_selected`, or the translation that is on its way.
    Come,
    /// Somebody has gone back from here, and not only on to something that is needed for it.
    Leave,
    /// Another translation of the pack, by its id: `open_job`.
    Open(SharedString),

    // Looking at the pack.
    /// `scan_selected`
    CheckAgain,
    /// `take_existing`, or `take_map`.
    TakeShared,
    /// `existing_by_name`
    FindByName,
    /// `start_job` with a map's lines from moru.gg kept, or with those of a pack that an earlier translation has.
    TranslateRest,
    /// The same without them.
    TranslateAnyway,
    /// Has the mods come that a pack's file only names, so that it is a pack like any other.
    Install,
    /// Translates what a pack's file has itself.
    TranslateFile,
    /// The language it is translated from and the one into, this time: `scan_selected`.
    SetLanguages(SharedString, SharedString),
    /// `choose_map_pack`
    ChooseMapPack {
        zip: bool,
    },
    /// `clear_map_pack`
    ClearMapPack,
    /// `give_map_pack` with the one that lies beside the map.
    TakeOffered,
    /// The map a resource pack is for.
    ChooseMap {
        zip: bool,
    },
    /// `given`, then `open_given`: a map, its resource pack, or both.
    Give(Vec<std::path::PathBuf>),
    /// The world itself is changed, or a copy of it.
    SetInPlace(bool),

    // Before it begins.
    Choose(Preset),
    SetSlow(bool),
    /// `scope_preview`
    SetScope(Scope),
    /// The same, only to know what it would take.
    PriceScope(Scope),
    /// `offers_of` for every other AI that is connected.
    PriceAis,
    /// `use_ai`: for this and later translations.
    UseAi(SharedString),
    ReconnectModel(SharedString),
    /// How it is written, this time.
    SetTone(Speech, TermStyle),
    /// `start_job` for what was said to be its price. Without a price in it no limit is kept either.
    Begin(Cost),
    /// Shows the translation of it that is under way.
    Watch,

    // At work.
    /// `pause_job`
    Pause,
    /// `cancel_job`: what was translated stays.
    Stop,
    /// `resume_job`
    Resume,
    /// `resume_job` with another AI, by its id.
    ResumeWith(SharedString),
    /// The one thing that puts right what keeps it: `relocate_job`, a sign-in, `open_provider_page`, `resume_job`.
    Fix,
    CancelSignIn,
    /// `set_job_concurrency`
    SetAtOnce(usize),
    /// `save_job_log`
    SaveLog,

    // Done.
    /// `play`
    Play,
    /// `take_step`: into the game or a map's copy. `closed`: the person says that the game is.
    PutIn {
        closed: bool,
    },
    /// `undo_apply`
    TakeOut,
    /// `relocate_job`
    FindFolder,
    /// `take_step` for all that still has the lines as they were.
    SendFixes,
    /// `resume_job` with the lines that stayed as they were.
    RetryLeft,
    /// `review_job`
    ReviewAll,
    /// `resume_job` with the pictures nobody could read.
    ReadPictures,
    /// `open_export_folder`
    OpenFolder,
    /// `export_manifest`
    ListFiles,
    /// `export_job`, into a folder that is chosen first.
    SaveFiles {
        /// Also with the source beside the translation.
        bilingual: bool,
        /// Also a resource pack for each mod.
        per_mod: bool,
    },
    /// `save_map`: another of the things a map can come out as.
    SaveMap(MapWay, SaveTo),
    /// Before a map is translated further, for another of those things.
    TranslateWay(MapWay),
    /// `undo_map`
    Undo(IfChanged),
    /// Nothing is taken out after all.
    KeepIn,
    /// `take_step`
    Share,
    /// `note_page`, then the same: this is what its page there says.
    ShareWith(SharedString),
    /// `rename_job`, then shared under that name.
    Name(SharedString),
    /// `open_pack`
    OpenSite,

    // Going over the lines.
    /// `review_edit`, then `review_commit` if nothing speaks against it.
    Save(Vec<(RowId, SharedString)>),
    /// `review_replace`, `review_term_replace`, `review_edit` or `review_retranslate`, to be looked at first.
    Prepare(Tool),
    /// `review_commit` for these of what was prepared.
    Apply(Vec<RowId>),
    DropDraft,
    StopRetranslating,
    /// `review_undo`
    UndoBatch(u64),
    /// `retranslate_quote`
    AskPrice(Vec<RowId>),
    /// `review_rows`, for the first time or once more.
    ReadAgain,
    /// Nobody goes over them any more.
    EndReview,
    /// `map_look`, with lines as they are being typed.
    Look(RowId, Vec<(RowId, SharedString)>, Letters),
    /// `keep_map_font`: whether the game's letters stand in for those that this font doesn't have.
    FillFont(SharedString, bool),
    /// `picture`
    Picture(SharedString),

    /// `delete_jobs`
    Delete(SharedString),

    // Where all translations are listed.
    /// Somebody looks at them: `headway`.
    List,
    /// `undo_apply`, for whichever of them.
    Detach(SharedString),
    /// Somebody comes to the lines of this one: `open_job`, `review_rows`.
    Read(SharedString),

    // Sharing it, once it is done.
    /// `leave_step`: it was to be shared, and isn't after all.
    SkipSharing,
    /// `patch_settings`: whether new translations are shared without a question.
    AlwaysShare(bool),
    /// `login_web`, `cancel_web_login` and `logout_web`
    JoinSite,
    StopJoining,
    LeaveSite,
}

/// Where a translation stands, and what is shown there.
#[derive(Clone, Debug)]
pub enum Stage {
    Check(Arc<Check>),
    Start(Arc<Start>),
    Work(Arc<Work>),
    Done(Arc<Done>),
}

impl Stage {
    pub fn pack(&self) -> &Arc<Pack> {
        match self {
            Self::Check(check) => &check.pack,
            Self::Start(start) => &start.pack,
            Self::Work(work) => &work.pack,
            Self::Done(done) => &done.pack,
        }
    }
}

/// From the first number to the second; the same twice when nothing is unsure about it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Span(pub f64, pub f64);

/// What went wrong: a code to put in words, and the raw text behind it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Problem {
    pub code: SharedString,
    pub detail: SharedString,
}

/// `selected_instance`, or `job.pack`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pack {
    pub name: SharedString,
    /// The name of its picture.
    pub icon: Option<SharedString>,
    pub version: Option<SharedString>,
    pub minecraft: Option<SharedString>,
    pub loader: Option<SharedString>,
    /// The launcher it is in, by its name.
    pub launcher: Option<SharedString>,
    pub path: SharedString,
    /// A map, not a modpack.
    pub map: bool,
    /// How that lies on the disk.
    #[serde(default)]
    pub thing: Option<Thing>,
    /// It came in one file, which only names this many of its mods.
    pub missing_mods: Option<usize>,
}

/// What a text is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Language,
    Quests,
    Books,
    Scripts,
    Menus,
    Data,
    World,
    Pictures,
    /// Written in the code of mods. Only 망치 can show it.
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayerKind {
    Free,
    Plan,
    Key,
    Organization,
}

/// Whose account the calls go to.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Payer {
    pub kind: PayerKind,
    /// The AI's name.
    pub provider: SharedString,
    pub account: Option<SharedString>,
}

/// A job's quote: `job_quote`, `retranslate_quote`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Cost {
    pub payer: Payer,
    /// What it will likely come to, in US dollars.
    pub usd: Option<Span>,
    /// The most it can come to: what pressing the button agrees to.
    pub cap: Option<f64>,
    /// How much of a plan's limit it takes, 0 to 1.
    pub share: Option<Span>,
    /// The model whose price nobody knows.
    pub unpriced: Option<SharedString>,
}

// --- Past translations ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Its turn comes once another one is through.
    Queued,
    Running,
    Waiting,
    Paused,
    /// It needs the person.
    Needs,
    /// Translated, and going into the game or to moru.gg.
    Finishing,
    Done,
    Stopped,
}

/// What of a pack a translation is of.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    /// All there was to translate.
    #[default]
    All,
    /// Only text of these kinds.
    Kinds(Vec<Kind>),
    /// Only what somebody chose, of whatever kind.
    Chosen,
}

/// How far somebody has got with the lines of a translation: `headway`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Headway {
    /// Those that want a look and have had none.
    pub open: usize,
    /// Those he wrote himself.
    pub by_hand: usize,
    /// The pictures those are on, where they are on any.
    #[serde(default)]
    pub pictures: usize,
    /// Some lines stand on something in a world, where it can be seen whether they fit.
    #[serde(default)]
    pub has_places: bool,
}

/// A translation wherever it is listed: `job` as `workspace` and `run.job` tell it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Job {
    pub id: SharedString,
    pub pack: Arc<Pack>,
    /// What the place of its pack goes by.
    pub place: SharedString,
    pub status: Status,
    /// Of the whole job, 0 to 1.
    pub progress: Option<f32>,
    pub need: Option<Trouble>,
    pub waits: Option<Wait>,
    pub hold: Option<Hold>,
    pub applied: bool,
    pub shared: bool,
    /// Lines that stayed as they were.
    pub left: usize,
    pub way: Option<MapWay>,
    #[serde(deserialize_with = "from_now")]
    pub changed: SystemTime,
    /// Of one at work: how many lines are translated, of how many.
    #[serde(default)]
    pub lines: Option<(usize, usize)>,
    #[serde(default)]
    pub minutes_left: Option<Span>,
    /// When one that waits goes on.
    #[serde(default, deserialize_with = "perhaps_from_now")]
    pub until: Option<SystemTime>,
    /// Somebody has stopped it, and what is under way ends first.
    #[serde(default)]
    pub stopping: Option<Stopping>,
    /// Why what was last asked for wasn't done.
    #[serde(default)]
    pub problem: Option<Problem>,
    /// The AI it is translated with is signed in to; the others have a key.
    #[serde(default)]
    pub signs_in: bool,
    /// From the first one into the second, by their codes in the game.
    pub languages: (SharedString, SharedString),
    #[serde(default)]
    pub extent: Extent,
    /// None as long as nobody has counted.
    #[serde(default)]
    pub headway: Option<Headway>,
}
