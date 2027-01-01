//! Where the lines come from that a job doesn't translate again
//! ([`moru_translate::previous`]), tried in this order: a finished job of
//! this app for another version of the pack, or for a part of this one, the
//! translation on moru.gg that comes nearest to this version, and, when
//! neither has a lock, an older version's folder with its translation
//! installed — how v1 compared old and new.

use std::cmp::{Ordering, Reverse};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use moru_core::entry::{EntryAction, classify_entry};
use moru_core::glossary::LangPair;
use moru_core::lock::{self, Lock};
use moru_core::scanner::ScanProgress;
use moru_translate::previous::{self, Kind, Previous, Source, Taken};
use moru_translate::review::Review;
use moru_translate::{JobControl, JobDir, JobRecord, JobState, Scope};
use moru_web_client::CancellationToken;
use serde::Serialize;
use tokio::runtime::Handle;

use super::{Scan, ScopePreview};
use crate::existing::{MadeFor, order, same_release};
use crate::locations::identity::{PackIdentity, pack_identity, version};
use crate::taken::taken;
use crate::{InstanceMetadata, Workbench, blocking, canonical_dir, detail, path_text, safe_id};

#[cfg(test)]
mod tests;

/// How long a lock download may take before the run goes on without it.
const LOCK_WAIT: Duration = Duration::from_secs(90);
/// The check and the start of a job usually ask for the same lock.
const LOCK_KEPT: Duration = Duration::from_secs(600);

static LAST_LOCK: Mutex<Option<(String, Instant, Lock)>> = Mutex::new(None);

/// Who wants an earlier translation.
#[derive(Clone, Copy)]
pub(super) struct Asking<'a> {
    /// A job is never its own source.
    pub(super) job: Option<&'a str>,
    /// What the new translation leaves out.
    pub(super) scope: &'a Scope,
}

/// What this app has translated of a pack before.
struct Own {
    source: Option<Source>,
    /// It has done all of this very version. Whoever begins again wants it
    /// anew.
    is_again: bool,
}

/// What the start page says about an earlier translation.
#[derive(Debug, Serialize)]
pub struct PreviousPreview {
    /// Lines kept from it.
    pub reused: usize,
    /// Lines still for the model.
    pub translate: usize,
    /// Where the kept lines come from, in the order tried.
    pub sources: Vec<Taken>,
}

/// Lines to translate that nobody translates again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settled {
    /// An earlier translation has them.
    pub(crate) reused: usize,
    /// The game shows them already.
    pub(crate) shown: usize,
}

impl Scan {
    pub(crate) fn settled_by(&self, previous: &Previous, target: &str) -> Settled {
        let mut settled = Settled::default();
        for file in &self.files {
            for (key, text) in &file.source {
                let Some(row) = previous.get(&file.path, key, text) else {
                    continue;
                };
                let existing = file.existing.get(key).map(String::as_str);
                if classify_entry(target, key, text, existing) != EntryAction::Translate {
                    continue;
                }
                match previous.is_shown(row) {
                    true => settled.shown += 1,
                    false => settled.reused += 1,
                }
            }
        }
        settled
    }
}

impl Workbench {
    /// The start page's numbers with what an earlier version's translation
    /// keeps of the selected pack, which `folder` must still be: `None` when
    /// it keeps nothing.
    pub async fn previous_translation(
        &self,
        folder: String,
        source: String,
        target: String,
    ) -> Result<Option<ScopePreview>, String> {
        let pair = super::pair(source, target)?;
        let selection = self.selection()?;
        if path_text(&selection.path) != folder {
            return Err("The selected modpack changed.".into());
        }
        let settings = self.settings();
        if selection.is_example || !settings.translation.reuse_previous {
            return Ok(None);
        }
        let this = self.clone();
        blocking(move || {
            let scope = this.kept_scope(&selection.path);
            let asking = Asking {
                job: None,
                scope: &scope,
            };
            let Some(sources) = this.previous_sources(
                &selection.path,
                &pair,
                asking,
                &Handle::current(),
                None,
                &|_| {},
            )?
            else {
                return Ok(None);
            };
            if sources.is_empty() {
                return Ok(None);
            }
            this.preview_previous(&selection.path, &pair, &sources)
        })
        .await
    }

    /// The same with only what this app has translated of the pack itself,
    /// which is here at once.
    pub async fn translated_here(
        &self,
        source: String,
        target: String,
    ) -> Result<Option<ScopePreview>, String> {
        let pair = super::pair(source, target)?;
        let selection = self.selection()?;
        if selection.is_example || !self.settings().translation.reuse_previous {
            return Ok(None);
        }
        let this = self.clone();
        blocking(move || {
            let scope = this.kept_scope(&selection.path);
            let asking = Asking {
                job: None,
                scope: &scope,
            };
            let pack = pack_identity(&selection.path);
            let own = this.job_source(&selection.path, &pair, &pack, asking);
            match own.source {
                Some(source) => this.preview_previous(&selection.path, &pair, &[source]),
                None => Ok(None),
            }
        })
        .await
    }

    /// This app's jobs with a `wanted` record for the pack in `folder`, or
    /// for one of its name, each with the instance it was made for.
    pub(super) fn jobs_of_pack(
        &self,
        folder: &Path,
        pack: &PackIdentity,
        wanted: impl Fn(&JobRecord) -> bool,
    ) -> Vec<(JobDir, Option<InstanceMetadata>)> {
        let Ok(entries) = fs::read_dir(self.jobs_dir()) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|id| safe_id(id))
            .filter_map(|id| self.open_job(&id).ok())
            .filter(|job| wanted(&job.record) && !self.is_example(job) && !self.is_mock(job))
            .filter_map(|job| {
                let instance = self.job_locations(&job).instance;
                let name = instance
                    .as_ref()
                    .and_then(|instance| instance.name.as_deref());
                let same_pack = Path::new(&job.record.modpack) == folder
                    || name
                        .zip(pack.called())
                        .is_some_and(|(a, b)| same_name(a, b));
                same_pack.then_some((job, instance))
            })
            .collect()
    }

    /// The earlier translations of the pack in `folder`, in the order they
    /// are tried. `None` once `control` stops the job.
    pub(super) fn previous_sources(
        &self,
        folder: &Path,
        pair: &LangPair,
        asking: Asking<'_>,
        runtime: &Handle,
        control: Option<&JobControl>,
        progress: &(dyn Fn(ScanProgress) + Sync),
    ) -> Result<Option<Vec<Source>>, String> {
        let stopped = || control.is_some_and(JobControl::is_stopping);
        let pack = pack_identity(folder);
        let own = self.job_source(folder, pair, &pack, asking);
        let mut sources: Vec<Source> = own.source.into_iter().collect();
        if stopped() {
            return Ok(None);
        }
        let Some(site) = self.site_source(folder, pair, own.is_again, runtime, control) else {
            return Ok(None);
        };
        sources.extend(site);
        if !sources.is_empty() {
            return Ok(Some(sources));
        }
        // Without a lock anywhere, what an older version's folder has installed.
        let Some(folder) = self.folder_source(folder, pair, &pack, runtime, control, progress)?
        else {
            return Ok(None);
        };
        Ok(Some(folder.into_iter().collect()))
    }

    /// The newest finished job of this app for another version of the pack,
    /// or for a part of this one, with what it has translated.
    fn job_source(
        &self,
        folder: &Path,
        pair: &LangPair,
        pack: &PackIdentity,
        asking: Asking<'_>,
    ) -> Own {
        let mut jobs = self.jobs_of_pack(folder, pack, |record| {
            record.state == JobState::Completed
                && Some(record.id.as_str()) != asking.job
                && record.source.eq_ignore_ascii_case(&pair.source)
                && record.target.eq_ignore_ascii_case(&pair.target)
        });
        jobs.sort_by_key(|(job, _)| Reverse(job.record.updated_ms));
        let installed = version(pack.version.as_deref());
        // The same version again is a new translation, not an update. Unless
        // more is wanted now than it had then: that was only a part. So is
        // what came from moru.gg, which nobody has translated here.
        let mut is_again = false;
        let source = jobs.into_iter().find_map(|(job, instance)| {
            let made_for = version(instance.as_ref().and_then(|i| i.version.as_deref()));
            let is_same = match (&made_for, &installed) {
                (Some(made_for), Some(installed)) => Some(same_release(made_for, installed)),
                _ => None,
            };
            let had = job.record.options.scope.clone().unwrap_or_default();
            let taken = taken(&job);
            let is_part = is_same != Some(false) && (taken.is_some() || !asking.scope.within(&had));
            is_again |= is_same == Some(true) && !is_part;
            if is_again && is_same == Some(true) {
                return None;
            }
            let lock = self.record_of(&job)?;
            Some(Source {
                kind: if is_part { Kind::Part } else { Kind::Job },
                version: made_for,
                pack: taken.map(|taken| taken.pack_id),
                lock,
            })
        });
        Own { source, is_again }
    }

    /// What a finished job has translated, as its export records it. Nobody
    /// makes that again when somebody corrects a line, and once the pack is
    /// another version nobody can: then it comes from the job itself. Where
    /// that can't be read, old words are better than no translation.
    fn record_of(&self, job: &JobDir) -> Option<Lock> {
        let folder = self.auto_folder(job)?;
        let exported = || Lock::read(&folder.join(lock::FILE_NAME)).ok();
        let record = self
            .auto_export_is_behind(job)
            .and_then(|is_behind| match is_behind {
                true => Review::new(job).record().map_err(detail),
                false => Ok(exported()),
            });
        record.unwrap_or_else(|error| {
            self.0.logs.line(format_args!(
                "job {}: what was corrected in it can't be read: {error}",
                job.record.id
            ));
            exported()
        })
    }

    /// The translation on moru.gg that comes nearest, unless it is of this
    /// very version and `is_again`. `None` once `control` stops the job.
    fn site_source(
        &self,
        folder: &Path,
        pair: &LangPair,
        is_again: bool,
        runtime: &Handle,
        control: Option<&JobControl>,
    ) -> Option<Option<Source>> {
        let lookup = self.base_at(folder.to_owned(), pair.target.clone());
        let Ok(Some(base)) = wait(runtime, control, lookup)? else {
            return Some(None);
        };
        if is_again && base.made_for == MadeFor::This {
            return Some(None);
        }
        let Some(origin) = self.web_origin().map(str::to_owned) else {
            return Some(None);
        };
        let key = format!("{origin}\n{}", base.pack_id);
        let source = |lock| Source {
            kind: match base.made_for {
                MadeFor::Older => Kind::Site,
                _ => Kind::Shared,
            },
            version: Some(base.version.clone()),
            pack: Some(base.pack_id.clone()),
            lock,
        };
        if let Some(lock) = remembered(&key) {
            return Some(Some(source(lock)));
        }
        let Ok(web) = self.web_client(None) else {
            return Some(None);
        };
        let cancel = CancellationToken::new();
        let read = tokio::time::timeout(LOCK_WAIT, web.pack_lock(&base.pack_id, &cancel));
        let Ok(Ok(Some(text))) = wait(runtime, control, read)? else {
            return Some(None);
        };
        let Ok(lock) = Lock::parse(&text) else {
            return Some(None);
        };
        remember(key, &lock);
        Some(Some(source(lock)))
    }

    /// An older version of the pack installed in another launcher instance,
    /// with the translation installed there and the source text it shipped.
    /// `Ok(None)` once `control` stops the job.
    fn folder_source(
        &self,
        folder: &Path,
        pair: &LangPair,
        pack: &PackIdentity,
        runtime: &Handle,
        control: Option<&JobControl>,
        progress: &(dyn Fn(ScanProgress) + Sync),
    ) -> Result<Option<Option<Source>>, String> {
        let Some(installed) = version(pack.version.as_deref()) else {
            return Ok(Some(None));
        };
        let Some(listed) = wait(runtime, control, self.list_launchers()) else {
            return Ok(None);
        };
        let Ok(listed) = listed else {
            return Ok(Some(None));
        };
        let here = canonical_dir(folder).unwrap_or_else(|_| folder.to_owned());
        let older = listed.instances.iter().filter_map(|instance| {
            let path = canonical_dir(Path::new(&instance.path)).ok()?;
            if path == here {
                return None;
            }
            let other = pack_identity(&path);
            let same_pack = match (pack.curseforge_id, other.curseforge_id) {
                (Some(mine), Some(theirs)) => mine == theirs,
                _ => other
                    .called()
                    .zip(pack.called())
                    .is_some_and(|(a, b)| same_name(a, b)),
            };
            let made_for = version(other.version.as_deref())?;
            (same_pack && !same_release(&made_for, &installed)).then_some((path, made_for))
        });
        let Some((path, made_for)) = closest_older(older, &installed) else {
            return Ok(Some(None));
        };
        let Some(old) =
            self.scan_current(&path, pair, None, control, &|update| progress(update))?
        else {
            return Ok(None);
        };
        let mut naming = previous::naming(&path_text(&path), pair, old.version.as_deref());
        // Hashes come from the folder as it was before a translation was applied there.
        naming.overlay = self
            .originals_of(&path, &pair.source)?
            .map(std::sync::Arc::new);
        let stopped = || control.is_some_and(JobControl::is_stopping);
        let Some(source) = Source::folder(&path, &old.files, &naming, Some(made_for), stopped)
        else {
            return Ok(None);
        };
        Ok(Some((source.lock.entry_count() > 0).then_some(source)))
    }
}

/// The run waits for `future` until the job stops: `None` then.
fn wait<T>(
    runtime: &Handle,
    control: Option<&JobControl>,
    future: impl Future<Output = T>,
) -> Option<T> {
    runtime.block_on(async {
        match control {
            Some(control) => tokio::select! {
                biased;
                _ = control.stopped() => None,
                value = future => Some(value),
            },
            None => Some(future.await),
        }
    })
}

fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    !a.is_empty() && a.to_lowercase() == b.to_lowercase()
}

/// The newest version from before `installed`; where none is known to be, the
/// first that nobody can place.
fn closest_older(
    found: impl Iterator<Item = (PathBuf, String)>,
    installed: &str,
) -> Option<(PathBuf, String)> {
    let mut first = None;
    let mut best: Option<(PathBuf, String)> = None;
    for (path, made_for) in found {
        let is_newer = |seen: &str| order(&made_for, seen) == Some(Ordering::Greater);
        match order(&made_for, installed) {
            Some(Ordering::Less) if best.as_ref().is_none_or(|(_, seen)| is_newer(seen)) => {
                best = Some((path, made_for));
            }
            Some(_) => {}
            None => {
                first.get_or_insert((path, made_for));
            }
        }
    }
    best.or(first)
}

fn remembered(key: &str) -> Option<Lock> {
    let slot = crate::lock(&LAST_LOCK);
    let (seen, at, lock) = slot.as_ref()?;
    (seen == key && at.elapsed() < LOCK_KEPT).then(|| lock.clone())
}

fn remember(key: String, lock: &Lock) {
    *crate::lock(&LAST_LOCK) = Some((key, Instant::now(), lock.clone()));
}
