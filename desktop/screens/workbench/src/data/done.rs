//! A finished translation, and what becomes of it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{Both, Seen};
use serde::Deserialize;

use super::{Cost, Kind, MapDone, Pack, Payer, Preset, Problem};

/// How it stands with the game a translation is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Game {
    Off,
    Starting,
    Running,
}

/// What a finished translation waits for before it goes where it is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    Game,
    /// The game has the world open.
    World,
    /// Only the person can say that the game is closed.
    GameUnsure,
    Folder,
    Network,
    Site,
    /// It has no name to be shared by.
    Name,
    /// Somebody else works on it: another window, or one of its lines is being changed.
    Busy,
}

/// One of the things that follow a translation: `job.after`.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Follow {
    /// Not asked for, or taken back.
    Off,
    Waiting {
        hold: Hold,
    },
    Doing,
    Done,
    Failed {
        problem: Problem,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Done {
    pub id: SharedString,
    pub pack: Arc<Pack>,
    /// The picture behind the pack on its own page.
    #[serde(default)]
    pub art: Option<SharedString>,
    /// From which language it is, and into which.
    pub languages: (Both, Both),
    /// What came of a map. None for a modpack.
    #[serde(default)]
    pub map: Option<MapDone>,
    pub place: Follow,
    /// It was in the game, and the person took it out.
    pub taken_out: bool,
    /// Files that somebody or the game has changed since it went in, and that were left as they are then.
    #[serde(default)]
    pub kept: usize,
    /// It can be shared on moru.gg.
    pub shares: bool,
    pub share: Follow,
    /// New ones are shared without a question, but not this one: somebody has to see first how much of the pack it is, or whom
    /// its page names.
    #[serde(default)]
    pub asks_first: bool,
    /// Said before it is shared. None for a translation of the whole pack.
    #[serde(default)]
    pub brings: Option<Brings>,
    /// It has a name to be shared by.
    pub named: bool,
    /// Whose name it is shared under: who is signed in to moru.gg.
    #[serde(default)]
    pub account: Option<SharedString>,
    /// The browser waits for somebody to sign in there.
    #[serde(default)]
    pub joins: bool,
    /// New ones are shared without a question.
    #[serde(default)]
    pub always_shares: bool,
    /// What its page on moru.gg could say of whose translation it is based on. None where there is nothing to say, or where
    /// that page is there already.
    #[serde(default)]
    pub note: Option<Both>,
    pub url: Option<SharedString>,
    /// `apply_state`
    pub applied: Option<Applied>,
    /// Lines that are in the language now and weren't before, as far as they can be seen without the mod where it isn't.
    #[serde(default)]
    pub gained: Option<usize>,
    /// How much of the pack was in the language before, and how much is now, in percent.
    #[serde(default)]
    pub rate: Option<(u8, u8)>,
    /// How many minutes it was at work.
    #[serde(default)]
    pub minutes: Option<f64>,
    /// The model that translated it.
    #[serde(default)]
    pub model: SharedString,
    #[serde(default)]
    pub care: Option<Preset>,
    /// None when all of it shows without the mod too, or the mod doesn't run in this version of the game.
    #[serde(default)]
    pub only_mod: Option<OnlyMod>,
    /// The page on moru.gg it came from, when nobody here made it.
    pub taken_from: Option<SharedString>,
    /// Pictures with their words translated.
    pub pictures: usize,
    /// One of them: `picture`.
    pub picture: Option<Shown>,
    pub unread_pictures: Option<UnreadPictures>,
    /// What came of a pack in one file, for the person to put in: the name, and whether it goes into the pack's folder.
    pub files: Vec<(SharedString, bool)>,
    /// Lines were changed since it went into the game, and to moru.gg.
    pub behind: Behind,
    /// `job.quality`
    pub quality: Option<Quality>,
    /// `review_rows` of those that failed.
    pub left: Vec<Left>,
    /// `job_samples`
    pub samples: Vec<Sampled>,
    /// How much of a plan's limits it took, in percent: of the hours', of the week's.
    pub plan_use: Option<(Option<f32>, Option<f32>)>,
    /// From before moru kept what its reviewers did.
    pub older: bool,
    /// Lines nobody read over.
    pub unread: usize,
    pub review: Option<Rereading>,
    /// Translating what is left again.
    pub retry: Retry,
    /// None where there is no game that can be started here.
    pub game: Option<Game>,
    pub spent: f64,
    pub payer: Payer,
    pub problem: Option<Problem>,
}

/// How much of a pack a translation has, and what becomes of the other lines.
#[derive(Clone, Debug, Deserialize)]
pub struct Brings {
    pub lines: usize,
    /// moru.gg has it as something that goes with a translation of the pack, not as one.
    pub is_supplement: bool,
    /// They are of another translation, which moru.gg has.
    pub on_site: usize,
    /// Of another one that nobody knows.
    pub elsewhere: usize,
    /// The person didn't want them translated.
    pub left_out: usize,
    pub failed: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Applied {
    /// Its data pack goes into each world by hand.
    pub manual_datapack: bool,
    /// moru's own mod shows it: when it is seen in the game, and in which language. No file of the game has changed then.
    #[serde(default)]
    pub by_mod: Option<(Seen, Both)>,
}

/// Lines that nobody sees without moru's own mod.
#[derive(Clone, Debug, Deserialize)]
pub struct OnlyMod {
    pub lines: usize,
    /// What they are, and how many of each, the most first.
    pub kinds: Vec<(Both, usize)>,
}

/// A picture before and after, by the names their files go by.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shown {
    pub width: f32,
    pub height: f32,
    pub before: SharedString,
    pub after: Option<SharedString>,
    /// Drawn in large pixels, which stay sharp.
    pub coarse: bool,
    /// Lines that are not on it, and why.
    pub left: Vec<(SharedString, SharedString)>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UnreadPictures {
    pub count: usize,
    /// The AI in use can see.
    pub sees: bool,
    pub asked: Asked,
}

/// Something an AI is asked for, at its price: `None` while that is worked out.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub cost: Option<Cost>,
    pub problem: Option<Problem>,
}

/// Having lines read over.
#[derive(Clone, Debug, Deserialize)]
pub struct Rereading {
    /// Only those that nobody read, not every line once more.
    pub rest: bool,
    #[serde(flatten)]
    pub asked: Asked,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Behind {
    pub place: bool,
    pub share: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Quality {
    pub lines: usize,
    pub reviewed: usize,
    pub corrected: usize,
    pub terms: Option<usize>,
    /// Lines that stayed as they were.
    pub left: usize,
}

/// Why lines stayed as they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NoAnswer,
    Limit,
    Credit,
    Account,
    Unchanged,
    Name,
    Length,
    Lines,
    Marks,
    Place,
    SourceChanged,
    Other,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Left {
    pub file: SharedString,
    pub lines: usize,
    pub reason: Reason,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sampled {
    pub kind: Kind,
    pub file: SharedString,
    pub source: SharedString,
    pub text: SharedString,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Retry {
    pub asked: Asked,
    /// Lines tried, of all there are.
    pub running: Option<(usize, Option<usize>)>,
    pub fixed: Option<usize>,
}

// --- Its files ---

/// What a finished translation can be saved as, and where it was saved last.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Output {
    /// The one it is translated from and the one into: `job.source`, `job.target`.
    pub languages: (SharedString, SharedString),
    /// What a pack's translation is made of: `export_manifest`. `None` while that is read.
    pub files: Option<Vec<Made>>,
    /// It is being written.
    pub saving: bool,
    /// How many times somebody has saved it by now.
    pub saves: usize,
    /// Something else is done with the translation, and has to end first.
    pub held: bool,
    pub problem: Option<Problem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Made {
    pub kind: MadeKind,
    pub name: SharedString,
    pub bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MadeKind {
    ResourcePack,
    Overrides,
    ResourcePackBilingual,
    OverridesBilingual,
    /// All of it, for moru's own mod.
    Mangchi,
    /// How each line was translated, for the next version of the pack.
    MoruLock,
    ModPack,
}
