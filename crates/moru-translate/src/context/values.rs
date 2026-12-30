//! What the game puts into a line of a language file for `%s`, as far as the
//! code of its mod tells: `%s left` counts something, or names who is gone.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};

use moru_core::batching::Entries;
use moru_core::jar::{CodeMod, LineValue, values_note};
use moru_core::scene::Scene;
use serde::{Deserialize, Serialize};

use crate::job::{JobDir, JobError, write_atomic};
use crate::lane::LaneFile;

const FILE: &str = "values.json";

/// By the keys of the lines, in the order of `%1$s`, `%2$s`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Values(BTreeMap<String, Vec<LineValue>>);

impl Values {
    pub fn of(code: &[CodeMod]) -> Self {
        let mut values: BTreeMap<String, Vec<LineValue>> = BTreeMap::new();
        for (key, own) in code.iter().flat_map(|found| &found.values) {
            match values.entry(key.clone()) {
                Entry::Vacant(new) => {
                    new.insert(own.clone());
                }
                // Mods that disagree: nobody knows.
                Entry::Occupied(mut known) if known.get() != own => known.get_mut().clear(),
                Entry::Occupied(_) => {}
            }
        }
        Values(values)
    }

    /// Keep them with the job, for whoever asks for some of its rows again.
    pub(crate) fn save(&self, job: &JobDir) -> Result<(), JobError> {
        let path = job.dir.join(FILE);
        if self.0.is_empty() && !path.exists() {
            return Ok(());
        }
        let text = serde_json::to_vec(self).expect("values serialize");
        write_atomic(&path, &text).map_err(|error| JobError::Io(path, error))
    }

    /// What [`Values::save`] kept; none in a job from before.
    pub(crate) fn load(job: &JobDir) -> Self {
        let text = std::fs::read(job.dir.join(FILE)).ok();
        let values = text.and_then(|text| serde_json::from_slice(&text).ok());
        values.unwrap_or_default()
    }

    /// Add what is known of the rows of `files` to their notes.
    pub(crate) fn tell(&self, scenes: &mut [Scene], files: &[LaneFile]) {
        if self.0.is_empty() {
            return;
        }
        let files: HashMap<&str, &Entries> = files
            .iter()
            .map(|file| (file.path.as_str(), &file.source))
            .collect();
        for scene in scenes {
            for (at, row) in scene.rows.iter().enumerate() {
                let Some(values) = self.0.get(&row.key) else {
                    continue;
                };
                let text = files
                    .get(row.file.as_str())
                    .and_then(|rows| rows.get(&row.key));
                // The lines of a joined text count their values anew.
                let text = text.filter(|text| !text.contains('\n'));
                let Some(told) = text.and_then(|text| values_note(text, values)) else {
                    continue;
                };
                scene.notes.resize(scene.rows.len(), String::new());
                let note = &mut scene.notes[at];
                if !note.is_empty() {
                    note.push_str(", ");
                }
                note.push_str(&told);
            }
        }
    }
}
