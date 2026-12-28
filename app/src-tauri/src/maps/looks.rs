//! The rows of a job's map as a player sees them, for whoever reviews them.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use moru_core::world::look::{Lacking, RowLook};
use moru_runtime::looks::{Draft, MapLooks};
use moru_translate::JobDir;
use moru_translate::job::now_ms;

use crate::{Job, Workbench, blocking, detail, lock};

/// The map that was looked at last, by its job: reading one takes too long
/// for every key that is pressed.
pub(crate) type Kept = std::sync::Mutex<Option<(String, MapLooks)>>;

impl Workbench {
    /// Read the map of the job `id`, once for all that is looked at in it
    /// until [`Self::close_map`]. `tell` hears how many percent are read, and
    /// `interrupted` says whether nobody waits for it any more.
    pub async fn open_map(
        &self,
        id: String,
        interrupted: impl Fn() -> bool + Send + Sync + 'static,
        tell: impl Fn(u8) + Send + Sync + 'static,
    ) -> Result<(), String> {
        let this = self.clone();
        blocking(move || {
            let told = AtomicU8::new(0);
            let progress = |bytes: u64, of: u64| {
                // The last one is for what is made of it all.
                let percent = (bytes * 99 / of.max(1)).min(99) as u8;
                if told.fetch_max(percent, Ordering::Relaxed) < percent {
                    tell(percent);
                }
            };
            let mut kept = lock(&this.0.looks);
            this.read_map(&id, &mut kept, &interrupted, &progress)
        })
        .await
    }

    /// Nobody looks at the map of the job `id` any more.
    pub async fn close_map(&self, id: String) -> Result<(), String> {
        let this = self.clone();
        blocking(move || {
            lock(&this.0.looks).take_if(|(of, _)| *of == id);
            Ok(())
        })
        .await
    }

    /// How the row `key` of `file` looks in the map of the job, before and
    /// with its translation. `texts` are those the person hasn't saved.
    /// `in_games_font`: as if the map had no fonts of its own.
    pub async fn map_look(
        &self,
        id: String,
        file: String,
        key: String,
        texts: Vec<Draft>,
        in_games_font: Option<bool>,
    ) -> Result<RowLook, String> {
        let this = self.clone();
        let look = move |job: &JobDir, looks: &mut MapLooks| {
            looks.of(job, &file, &key, &texts, in_games_font.unwrap_or(false))
        };
        blocking(move || this.with_looks(id, look)).await
    }

    /// The rows of the job's map with letters that the font they stand in
    /// doesn't have.
    pub async fn map_lacking(&self, id: String) -> Result<Vec<Lacking>, String> {
        let this = self.clone();
        blocking(move || this.with_looks(id, |job, looks| looks.lacking(job))).await
    }

    /// Leave `font`, which is the map's, without the game's letters behind its
    /// own, or with them again. It is in the map once that is made anew.
    pub async fn keep_map_font(&self, id: String, font: String, on: bool) -> Result<Job, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let mut job = this.open_job(&id)?;
            let kept = &mut job.record.options.kept_fonts;
            let changed = match on {
                true => kept.insert(font),
                false => kept.remove(&font),
            };
            if changed {
                job.record.updated_ms = now_ms();
                job.save().map_err(detail)?;
                // What came out of it is behind now.
                this.tell_job(&id);
            }
            this.view(&job, true)
        })
        .await
    }

    /// What `look` finds in the map of the job `id`, which stays open.
    fn with_looks<T>(
        &self,
        id: String,
        look: impl FnOnce(&JobDir, &mut MapLooks) -> Result<T, String>,
    ) -> Result<T, String> {
        // Before the job: whoever else looks at a map is no other work, and
        // is waited for however long that takes.
        let mut kept = lock(&self.0.looks);
        self.read_map(&id, &mut kept, &|| false, &|_, _| {})?;
        let _lease = self.lease_to_look(&id)?;
        let job = self.open_job(&id)?;
        let (_, looks) = kept.as_mut().expect("it was read just now");
        let found = look(&job, looks);
        if matches!(&found, Err(error) if error.starts_with("world-")) {
            *kept = None;
        }
        found
    }

    /// Have the map of the job `id` in `kept`, unless it is there.
    fn read_map(
        &self,
        id: &str,
        kept: &mut Option<(String, MapLooks)>,
        interrupted: &(dyn Fn() -> bool + Sync),
        progress: &(dyn Fn(u64, u64) + Sync),
    ) -> Result<(), String> {
        if matches!(&*kept, Some((of, _)) if *of == id) {
            return Ok(());
        }
        // Two maps need not be in memory at once.
        *kept = None;
        let lease = self.lease_to_look(id)?;
        let job = self.open_job(id)?;
        self.check_job_source(&job)?;
        // Nobody writes into a zip, so a line can be saved while a big one is
        // read. A folder is held, and nothing gets into it meanwhile.
        let _lease = lease.filter(|_| Path::new(&job.record.modpack).is_dir());
        let looks = MapLooks::open(&job, interrupted, progress)?;
        *kept = Some((id.to_owned(), looks));
        Ok(())
    }
}
