//! Jobs somebody has thrown away. The folder stays beside the others under a
//! name no list shows, with all that is in it: what a person changed in a
//! translation is nowhere else. After a while it goes by itself.

use std::fs;
use std::path::{Path, PathBuf};

use moru_translate::job::now_ms;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Deletable, Reason, Refusal, TOMBSTONE, disk_size};
use crate::locations::{Notes, read_job_record};
use crate::{Job, Workbench, blocking, detail, read_json, write_json};

/// The name fails `safe_id`, as that of a folder on its way out does.
const THROWN: &str = ".thrown-";
const NOTE_FILE: &str = "thrown.json";
/// As long as a pack that was thrown away.
const KEPT_FOR_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// What a thrown job says of itself.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Note {
    id: String,
    at_ms: u64,
    /// The pack's, as the list had it.
    name: String,
    /// What the job's notes go by. They only match the folder at its place,
    /// and wait there until it is back or gone for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
}

/// A job that can be had back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Thrown {
    pub id: String,
    pub name: String,
    pub at_ms: u64,
    pub bytes: u64,
    /// Its lines that say what a person wrote, as they were counted last.
    pub by_hand: Option<usize>,
}

/// Counted wherever all jobs are listed, and kept beside the rows.
fn by_hand(folder: &Path) -> Option<usize> {
    #[derive(Deserialize)]
    struct Kept {
        headway: Headway,
    }
    #[derive(Deserialize)]
    struct Headway {
        by_hand: usize,
    }
    let kept: Kept = read_json(&folder.join("headway.json")).ok()??;
    Some(kept.headway.by_hand)
}

fn thrown_folders(jobs: &Path) -> Vec<(PathBuf, Note)> {
    let entries = fs::read_dir(jobs).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| {
        let name = entry.file_name();
        name.to_str().is_some_and(|name| name.starts_with(THROWN))
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
    });
    let mut thrown: Vec<(PathBuf, Note)> = folders
        .filter_map(|entry| {
            let note = read_json(&entry.path().join(NOTE_FILE)).ok()??;
            Some((entry.path(), note))
        })
        .collect();
    thrown.sort_by_key(|(_, note)| std::cmp::Reverse(note.at_ms));
    thrown
}

/// For good. What cannot be removed now goes at the next start.
fn forget(data: &Path, folder: &Path, note: &Note) -> Result<(), String> {
    let gone = data.join("jobs").join(format!(
        "{TOMBSTONE}{}-{}",
        note.id,
        Uuid::new_v4().simple()
    ));
    fs::rename(folder, &gone).map_err(detail)?;
    if let Some(key) = &note.notes {
        let _ = Notes::of_key(data, key.clone()).remove();
    }
    let _ = fs::remove_dir_all(&gone);
    Ok(())
}

/// Remove for good what was thrown away long before `now`.
pub(crate) fn sweep_thrown(data: &Path, now: u64) {
    for (folder, note) in thrown_folders(&data.join("jobs")) {
        if now.saturating_sub(note.at_ms) >= KEPT_FOR_MS
            && let Err(error) = forget(data, &folder, &note)
        {
            moru_core::warn!("{} is still there: {error}", folder.display());
        }
    }
}

impl Workbench {
    /// Throw a job away without a question, for whoever has asked it. It
    /// leaves the list, and [`Self::take_job_back`] brings it back as it was.
    /// What a provider still runs for it is cancelled, as nobody waits for it.
    /// `None` when it is gone, or why it stays.
    pub async fn throw_job(&self, id: String) -> Result<Option<Refusal>, String> {
        let (this, key) = (self.clone(), id.clone());
        let refused = |(reason, detail): (Reason, Option<String>)| {
            Some(Refusal {
                id: id.clone(),
                reason,
                detail,
            })
        };
        let target = blocking(move || Ok(this.deletable_job(&key))).await?;
        let mut target = match target {
            Ok(target) => target,
            Err(why) => return Ok(refused(why)),
        };
        if let Some(left) = self.recall(&target).await {
            self.0.logs.line(format_args!(
                "job {}: {} batches may still run: {}",
                left.id,
                left.batches + left.unverified,
                left.detail
            ));
        }
        let this = self.clone();
        let thrown = blocking(move || Ok(this.throw(&mut target, now_ms()))).await?;
        Ok(thrown.err().and_then(refused))
    }

    pub(super) fn throw(
        &self,
        target: &mut Deletable,
        at_ms: u64,
    ) -> Result<(), (Reason, Option<String>)> {
        self.take_from_game(target)?;
        let failed = |error: String| (Reason::Failed, Some(error));
        let job = self.open_job(&target.id).map_err(failed)?;
        let note = Note {
            id: target.id.clone(),
            at_ms,
            name: self
                .given_name(&job)
                .unwrap_or_else(|| self.export_name(&job).name),
            notes: target.notes.as_ref().map(|notes| notes.key().to_owned()),
        };
        drop(job);
        let path = target.dir.join(NOTE_FILE);
        write_json(&path, &note).map_err(failed)?;
        let folder = self
            .jobs_dir()
            .join(format!("{THROWN}{at_ms}-{}", target.id));
        if let Err(error) = fs::rename(&target.dir, &folder) {
            let _ = fs::remove_file(&path);
            return Err(failed(detail(error)));
        }
        target.lease.remove_lock();
        Ok(())
    }

    /// What was thrown away and can be had back, the last one first.
    pub async fn thrown_jobs(&self) -> Result<Vec<Thrown>, String> {
        let this = self.clone();
        blocking(move || {
            sweep_thrown(&this.0.data, now_ms());
            let thrown = thrown_folders(&this.jobs_dir()).into_iter();
            let thrown = thrown.map(|(folder, note)| Thrown {
                bytes: disk_size(std::iter::once(folder.as_path())).unwrap_or_default(),
                by_hand: by_hand(&folder),
                id: note.id,
                name: note.name,
                at_ms: note.at_ms,
            });
            Ok(thrown.collect())
        })
        .await
    }

    /// Bring back a job that was thrown away, with everything in it.
    pub async fn take_job_back(&self, id: String) -> Result<Job, String> {
        let (this, key) = (self.clone(), id.clone());
        blocking(move || {
            let mut thrown = thrown_folders(&this.jobs_dir()).into_iter();
            let (folder, _) = thrown
                .find(|(_, note)| note.id == key)
                .ok_or("job-gone: It is not kept any more.")?;
            let _lease = this.lease(&key, None)?;
            let home = this.jobs_dir().join(&key);
            if home.exists() {
                return Err("job-there: There is a job of this name already.".into());
            }
            fs::rename(&folder, &home).map_err(detail)?;
            let _ = fs::remove_file(home.join(NOTE_FILE));
            // It may have been on its way into the game.
            this.look_after(key);
            Ok(())
        })
        .await?;
        self.view_of(id).await
    }

    /// Everything that was thrown away goes for good.
    pub async fn forget_thrown(&self) -> Result<(), String> {
        let this = self.clone();
        blocking(move || {
            for (folder, note) in thrown_folders(&this.jobs_dir()) {
                forget(&this.0.data, &folder, &note)?;
            }
            this.forget_unpacked();
            Ok(())
        })
        .await
    }

    /// The packs of those jobs, which they need again when they come back.
    pub(crate) fn thrown_packs(&self) -> Vec<PathBuf> {
        let thrown = thrown_folders(&self.jobs_dir()).into_iter();
        thrown
            .filter_map(|(folder, _)| Some(read_job_record(&folder).ok()?.modpack.into()))
            .collect()
    }
}
