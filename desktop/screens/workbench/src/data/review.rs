//! The lines of a finished translation, and what is being done to them.

use std::{collections::HashMap, sync::Arc, time::SystemTime};

use gpui::SharedString;
use serde::Deserialize;

use super::{Asked, Fix, Kind, Shown};

/// A line by its place in the pack. The engine tells apart a line whose source has changed since; it is asked for by the
/// same name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct RowId {
    pub file: SharedString,
    pub key: SharedString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStatus {
    Passed,
    Warning,
    Failed,
    /// From the translation memory.
    TmHit,
    PreviousVersion,
    Skipped,
    Pending,
}

/// One of `review_rows`.
#[derive(Clone, Debug, Deserialize)]
pub struct Row {
    pub id: RowId,
    pub source: SharedString,
    pub text: Option<SharedString>,
    pub status: RowStatus,
    /// What speaks against it, as the engine says it.
    pub messages: Vec<SharedString>,
    /// Goes up when the line changes.
    pub revision: u64,
    /// A person settled it.
    pub reviewed: bool,
    pub changed: bool,
    /// What the job's own reviewers changed about it.
    pub corrected: Option<Fix>,
    /// Its letters may be pictures of the map's font, so it was left as it is until a person says otherwise.
    #[serde(default)]
    pub drawn: bool,
}

/// One of `review_places`: the mod a file is of, and what its text is for.
#[derive(Clone, Debug, Deserialize)]
pub struct File {
    pub name: Option<SharedString>,
    pub kind: Kind,
}

impl RowId {
    /// Without what the map's reader puts behind the name of a line that may be pictures.
    pub fn name(&self) -> SharedString {
        match self.key.strip_suffix(".drawn?") {
            Some(name) => name.to_owned().into(),
            None => self.key.clone(),
        }
    }
}

impl Row {
    /// Nobody has said yet that its letters are to be read.
    pub fn is_left_drawn(&self) -> bool {
        self.drawn && self.status == RowStatus::Skipped
    }
}

/// A font of the map that lacks letters of the translation, one of `map_lacking`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Font {
    /// `museum:panel`
    pub id: SharedString,
    /// The lines that have such letters in it, in the order of all lines.
    pub rows: Vec<RowId>,
    /// Whether the game's letters can stand in for them, and whether they do. Where they don't, the game draws a box.
    pub fills: bool,
    pub filled: bool,
}

/// What a map shows together, in the order a player meets it.
#[derive(Clone, Debug, Deserialize)]
pub struct Scene {
    pub rows: Vec<RowId>,
    /// What holds it, by the names a scan counts under.
    pub holder: Option<SharedString>,
    /// `minecraft:the_nether`
    pub dimension: Option<SharedString>,
    pub at: Option<[i32; 3]>,
    pub file: Option<SharedString>,
}

/// One of `review_batches`: a change that can be taken back.
#[derive(Clone, Debug, Deserialize)]
pub struct Batch {
    pub id: u64,
    pub rows: usize,
    pub undone: bool,
}

/// One of `review_terms`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Term {
    pub source: SharedString,
    pub target: SharedString,
    /// The keys it is only for.
    pub scope: Vec<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Reading,
    Preparing,
    Retranslating,
    Saving,
}

/// What a tool would do: the answer of `review_edit`, `review_replace`, `review_term_replace` and `review_retranslate`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Draft {
    pub changes: Vec<Change>,
    pub failures: Vec<Refused>,
    /// The model that took over while it was made.
    pub switched: Option<SharedString>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Change {
    pub id: RowId,
    pub before: Option<SharedString>,
    pub after: SharedString,
    /// What speaks against it, and whether it can't be saved for that.
    pub issues: Vec<(SharedString, bool)>,
}

impl Change {
    pub fn is_blocked(&self) -> bool {
        self.issues.iter().any(|(_, blocks)| *blocks)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Refused {
    pub id: RowId,
    pub messages: Vec<SharedString>,
}

/// The events of `review_retranslate`.
#[derive(Clone, Debug)]
pub struct Retranslating {
    pub done: Option<usize>,
    pub rows: usize,
    pub began: SystemTime,
    pub stopping: bool,
    pub switched: Option<SharedString>,
}

/// What has to end before anything of a map is seen. The looks come by themselves after that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapWaits {
    /// It is read, so many percent of it once that is known.
    Reading(Option<u8>),
    /// Something else is done with its job.
    OtherWork,
}

#[derive(Clone, Debug)]
pub struct Review {
    /// What it is of; another number means that other rows are there, or in another order.
    pub reading: u64,
    /// Goes up with every change to a row.
    pub revision: u64,
    pub rows: Arc<[Row]>,
    pub files: Arc<HashMap<SharedString, File>>,
    pub scenes: Arc<[Scene]>,
    pub fonts: Arc<[Font]>,
    pub map_waits: Option<MapWaits>,
    /// Goes up when lines look another way without having changed: a font of the map has other letters now.
    pub looks: u64,
    pub batches: Vec<Batch>,
    pub terms: Arc<[Term]>,
    /// `en_us` and `ko_kr`
    pub languages: (SharedString, SharedString),
    /// The model that translates lines again.
    pub model: Option<SharedString>,
    pub busy: Option<Busy>,
    /// What went wrong, as the engine says it.
    pub problem: Option<SharedString>,
    pub draft: Option<Arc<Draft>>,
    /// Why what was saved last was not taken.
    pub refused: Option<Refused>,
    pub retranslating: Option<Retranslating>,
    /// What translating these again comes to.
    pub price: Option<(Vec<RowId>, Asked)>,
    /// What was saved or taken back last: how many lines, and whether they were taken back.
    pub receipt: Option<(usize, bool)>,
}

/// What can be done to many lines at once.
#[derive(Clone, Debug, PartialEq)]
pub enum Tool {
    /// In these lines, or in all.
    Replace {
        find: SharedString,
        with: SharedString,
        rows: Option<Vec<RowId>>,
    },
    Term {
        term: Term,
        find: SharedString,
        rows: Option<Vec<RowId>>,
    },
    Edit(Vec<(RowId, SharedString)>),
    Retranslate(Vec<RowId>),
}

/// How it stands with a picture that is looked at.
#[derive(Clone, Debug, Default)]
pub enum Picture {
    #[default]
    Loading,
    Ready {
        shown: Arc<Shown>,
        /// It is being drawn anew, as one of its lines was changed.
        redrawing: bool,
        /// That didn't work.
        problem: Option<SharedString>,
    },
    /// Something else is done with its job first. It comes by itself after that.
    Waits,
    Failed(SharedString),
}
