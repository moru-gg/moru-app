//! How far people have got with the rows of a job, for wherever many jobs are
//! listed. Reading every row of a large pack takes a moment, so what came of
//! it is kept beside them until one of them changes.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write;
use std::fs;
use std::time::UNIX_EPOCH;

use moru_core::handlers::is_picture;
use moru_core::world::is_drawn;
use serde::{Deserialize, Serialize};

use super::storage::{REVIEW_FILE, Snapshot};
use super::{Review, ReviewError};
use crate::job::{JOB_FILE, JobDir, RESULT_FILE};
use crate::lane::EntryStatus;
use crate::scope::TextKind;

const KEPT_FILE: &str = "headway.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Headway {
    /// Rows that want a look and have had none.
    pub open: usize,
    /// Rows that say what a person wrote.
    pub by_hand: usize,
    /// The pictures those are on, where they are on any.
    pub pictures: usize,
    /// What the text of all its rows is for.
    pub kinds: BTreeSet<TextKind>,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    stamp: String,
    headway: Headway,
}

impl Review<'_> {
    pub fn headway(&self) -> Result<Headway, ReviewError> {
        let path = self.job.dir.join(KEPT_FILE);
        // From before the rows are read: what changes meanwhile is counted
        // once more the next time.
        let stamp = stamp(self.job);
        let kept = fs::read(&path).ok();
        let kept = kept.and_then(|kept| serde_json::from_slice::<Kept>(&kept).ok());
        if let Some(kept) = kept.filter(|kept| kept.stamp == stamp) {
            return Ok(kept.headway);
        }
        let headway = self.count()?;
        let kept = Kept { stamp, headway };
        let text = serde_json::to_vec(&kept).expect("a few counts serialize");
        if let Err(error) = fs::write(&path, text) {
            moru_core::warn!("{}: {error}", path.display());
        }
        Ok(kept.headway)
    }

    fn count(&self) -> Result<Headway, ReviewError> {
        let Snapshot { files, journal, .. } = self.snapshot()?;
        let state = journal.replay()?;
        let mut headway = Headway::default();
        for (file, rows) in &files {
            let has_pictures = is_picture(file);
            let mut pictures = HashSet::new();
            for (key, base) in rows {
                headway.kinds.insert(TextKind::of_line(file, key));
                let current = state.current(file, key, base);
                if current.reviewed() {
                    if state.is_by_hand(file, key, base) {
                        headway.by_hand += 1;
                        pictures.extend(has_pictures.then(|| picture(key)));
                    }
                    continue;
                }
                headway.open += usize::from(match current.status {
                    EntryStatus::Failed | EntryStatus::Warning => true,
                    EntryStatus::Skipped => is_drawn(key),
                    _ => false,
                });
            }
            headway.pictures += pictures.len();
        }
        Ok(headway)
    }
}

/// The picture a row is on, by its key: `menu/title.2_text`.
fn picture(key: &str) -> &str {
    let row = key
        .strip_suffix("_text")
        .and_then(|key| key.rsplit_once('.'));
    row.map_or(key, |(picture, _)| picture)
}

/// Another one as soon as a row may count differently.
fn stamp(job: &JobDir) -> String {
    let mut stamp = env!("CARGO_PKG_VERSION").to_owned();
    for name in [JOB_FILE, RESULT_FILE, REVIEW_FILE] {
        let Ok(file) = fs::metadata(job.dir.join(name)) else {
            stamp.push_str(" -");
            continue;
        };
        let changed = file.modified().ok();
        let changed = changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let changed = changed.unwrap_or_default().as_nanos();
        write!(stamp, " {}@{changed}", file.len()).expect("a string takes everything");
    }
    stamp
}
