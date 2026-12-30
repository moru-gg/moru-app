//! Files that CurseForge hasn't given us and nobody else has: the person gets them, or the CurseForge app does.

use std::{path::PathBuf, time::Duration};

use gpui::Context;
use moru_launcher::{ByHand, Item, has_curseforge_app};
use tokio::sync::watch;

use crate::{Changed, Engine, Job, JobId, ground::spawn, jobs::Far};

/// How long the app may do nothing before the person is asked for them again: it may have been closed, or nobody has said
/// yes in it.
const IDLE: Duration = Duration::from_secs(180);

impl Engine {
    pub(crate) fn look_for_the_app(&mut self, cx: &mut Context<Self>) {
        self.work(
            async move || has_curseforge_app(),
            cx,
            |engine, is_there, cx| {
                engine.jobs.has_app = is_there;
                cx.emit(Changed::Work);
            },
        );
    }

    /// The pack a job gets as the app knows it, and what has the app install it. None for one that isn't from there.
    fn known_to_the_app(&self, job: &Job) -> Option<(Item, String)> {
        let source = &self.pack(&job.pack)?.coming.as_ref()?.to;
        let item = Item {
            site: source.site,
            project: source.project.clone()?,
            version: source.version.clone(),
        };
        let link = item.app_link()?;
        Some((item, link))
    }

    pub(crate) fn has_the_app_for(&self, job: &Job) -> bool {
        self.jobs.has_app && self.known_to_the_app(job).is_some()
    }

    /// Has the app install the whole pack. What nobody else may hand out is taken from there as it comes.
    pub(crate) fn ask_the_app(&mut self, id: JobId, cx: &mut Context<Self>) {
        let known = self.job(id).and_then(|job| self.known_to_the_app(job));
        let (Some((item, link)), Some(job)) = (known, self.job_mut(id)) else {
            return;
        };
        if std::mem::replace(&mut job.is_in_app, true) {
            return;
        }
        let stop = job.cancel.child_token();
        cx.open_url(&link);
        cx.emit(Changed::Work);
        let (launcher, also, cancel) = (
            self.launcher.clone(),
            self.settings.now().folders,
            stop.clone(),
        );
        let (told, mut heard) = watch::channel((0, 0));
        spawn(async move || {
            let tell = |done, of| {
                let now = (done, of);
                told.send_if_modified(|last| std::mem::replace(last, now) != now);
            };
            launcher.wait_for_app(&item, &also, &tell, &cancel).await
        });
        cx.spawn(async move |engine, cx| {
            loop {
                let is_over = tokio::select! {
                    changed = heard.changed() => changed.is_err(),
                    () = cx.background_executor().timer(IDLE) => true,
                };
                if is_over {
                    break;
                }
            }
            stop.cancel();
            let ask_again = |engine: &mut Self, cx: &mut Context<Self>| {
                if let Some(job) = engine.job_mut(id) {
                    job.is_in_app = false;
                    cx.emit(Changed::Work);
                }
            };
            engine.update(cx, ask_again).ok();
        })
        .detach();
    }

    /// What the person gets himself for the download, or for the start of the pack, that is called `id`.
    fn by_hand_of(&self, id: &str) -> &[ByHand] {
        let job = id.parse().ok().and_then(|id| self.job(id));
        let start = || Some(&self.pack(id)?.start.as_ref()?.far);
        let far = job.map(|job| &job.far).or_else(start);
        far.and_then(Far::by_hand).unwrap_or_default()
    }

    pub(crate) fn open_page_of(&self, id: &str, file: &str, cx: &mut Context<Self>) {
        let mut files = self.by_hand_of(id).iter();
        let page = files.find(|one| one.file.name == file);
        // It is from outside, and whatever else it may be is not opened.
        if let Some(one) = page.filter(|one| one.file.page.starts_with("https://")) {
            cx.open_url(&one.file.page);
        }
    }

    /// Takes what a download or a start waits for out of files that were dropped on moru, and says whether there was any
    /// such. The person keeps his own.
    pub fn take_by_hand(&mut self, paths: &[PathBuf]) -> bool {
        let mut is_any = false;
        let starts = self.packs().iter().filter_map(|pack| pack.start.as_ref());
        let all = self.jobs().map(|job| &job.far);
        for far in all.chain(starts.map(|start| &start.far)) {
            let files = far.by_hand().unwrap_or_default();
            let is_wanted = |path: &&PathBuf| {
                let bytes = path.metadata().map(|about| about.len());
                let mut missing = files.iter().filter(|one| !one.is_here);
                bytes.is_ok_and(|bytes| missing.any(|one| one.file.bytes == bytes))
            };
            let dropped: Vec<PathBuf> = paths.iter().filter(is_wanted).cloned().collect();
            if dropped.is_empty() {
                continue;
            }
            is_any = true;
            let missing = files.iter().filter(|one| !one.is_here);
            let wanted = missing.map(|one| one.file.clone()).collect();
            let launcher = self.launcher.clone();
            spawn(async move || {
                if let Err(error) = launcher.take_by_hand(wanted, dropped).await {
                    log::warn!("what was dropped isn't taken: {error}");
                }
            });
        }
        is_any
    }
}
