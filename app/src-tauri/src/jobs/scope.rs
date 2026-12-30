//! What a job leaves out ([`moru_translate::scope`]): the choice a scan
//! starts from, what the rest comes to while the person changes it, and the
//! choice a job keeps for its next run.

use std::collections::HashSet;
use std::mem;

use moru_core::entry::{EntryAction, classify_entry};
use moru_core::scanner::normalize_mod_id;
use moru_translate::budget::Work;
use moru_translate::previous::{self, Previous, Source};
use moru_translate::scope::{self, FileWork, Unit, WayWork};
use moru_translate::{LeftOut, Scope};

use super::order::Tone;
use super::previous::Settled;
use super::ways::WayView;
use super::*;
use crate::locations::identity::pack_identity;

pub(crate) const NEEDS_RUN: &str =
    "scope-needs-run: This would translate more. Start it with its price.";

/// The scan the start page shows, kept so a changed choice costs no new
/// scan. A job scans the pack again before it sends anything.
pub(crate) struct Scanned {
    pub(super) folder: PathBuf,
    /// The resource pack chosen for a map.
    pub(super) pack: Option<PathBuf>,
    pub(super) pair: LangPair,
    pub(super) scan: Scan,
    pub(super) scope: Scope,
    pub(super) tone: Tone,
    /// What the game shows already of the whole pack, by a mod.
    pub(super) shown: Option<Previous>,
    /// The same with what an earlier translation keeps.
    pub(super) previous: Option<Previous>,
    /// Nobody wants any of that kept.
    pub(super) is_anew: bool,
    /// The settings have it kept for a pack, as they stand now.
    pub(super) reuses: bool,
}

impl Scanned {
    /// Whether this is the pack or map there, in these languages.
    pub(super) fn is_of(&self, source: MapSource<'_>, pair: &LangPair) -> bool {
        self.folder == source.save && self.pack.as_deref() == source.pack && self.pair == *pair
    }

    /// What nobody translates again of it, as somebody wants it. For a map it
    /// is chosen each time, whatever the settings say. They have no word in
    /// what the game shows either.
    pub(super) fn kept(&self) -> Option<&Previous> {
        if self.is_anew {
            return None;
        }
        let reuses = self.reuses || self.scan.map.is_some();
        let previous = self.previous.as_ref().filter(|_| reuses);
        previous.or(self.shown.as_ref())
    }
}

/// Which lines of an earlier translation a new one takes over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    /// All there are for a pack, and none for a map.
    #[default]
    Usual,
    /// Those of this translation of the map on moru.gg.
    OfMap(String),
    /// None: all of it is translated anew.
    Nothing,
}

/// The parts left out, for a person: files, and lines a run would translate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LeftView {
    pub files: usize,
    pub lines: usize,
}

impl From<&LeftOut> for LeftView {
    fn from(left: &LeftOut) -> Self {
        Self {
            files: left.files,
            lines: left.lines,
        }
    }
}

/// What the start row shows for one choice of what to leave out.
#[derive(Serialize)]
pub struct ScopePreview {
    pub scope: Scope,
    pub files: usize,
    pub entries: usize,
    /// Lines that are in the target language already.
    pub existing: usize,
    /// Those of them that only a mod shows in it.
    pub shown: usize,
    /// Lines that are translated in a file the game can't read, and that come
    /// along with the translation.
    pub mended: usize,
    /// Lines to translate, those an earlier version keeps included.
    pub pending: usize,
    pub left_out: LeftView,
    /// What an earlier translation keeps of them.
    pub previous: Option<PreviousPreview>,
    /// The pack by mod and kind without what is kept or shown, whatever is
    /// left out. Empty where that is nothing.
    #[serde(skip)]
    pub units: Vec<Unit>,
    /// What translating the rest comes to with each preset.
    pub offers: Vec<super::quotes::Offer>,
    /// The ways to translate a map, without what else `scope` leaves out.
    pub ways: Vec<WayView>,
}

/// A job's pack by mod and kind, with what the job leaves out of it.
#[derive(Serialize)]
pub struct JobScope {
    pub scope: Scope,
    pub units: Vec<Unit>,
    pub left_out: LeftView,
    /// Lines a resumed run would send with this choice.
    pub pending: usize,
    /// The ways to translate a map, without what else `scope` leaves out.
    pub ways: Vec<WayWork>,
}

impl Scan {
    /// Leave out what `scope` says and nothing else.
    pub(crate) fn rescope(&mut self, scope: Option<&Scope>) {
        // A file the job takes only some lines of is whole among the others.
        let mut files = mem::take(&mut self.files);
        files.retain(|file| !self.left.iter().any(|left| left.path == file.path));
        files.append(&mut self.left);
        let mut unsupported = mem::take(&mut self.unsupported);
        unsupported.append(&mut self.left_unsupported);
        let mut options = JobOptions {
            scope: scope.cloned(),
            map_pack: self.chosen_pack(),
            ..JobOptions::default()
        };
        let parted =
            moru_translate::scope::part(&self.mods, &self.target, &mut options, files, unsupported);
        let left: HashSet<&str> = parted.left.iter().map(|file| file.path.as_str()).collect();
        let mut pictures = mem::take(&mut self.pictures);
        pictures.append(&mut self.left_pictures);
        (self.left_pictures, self.pictures) = pictures
            .into_iter()
            .partition(|picture| options.leaves_out(&picture.file));
        let mut lines = Lines {
            all: parted.files.iter().map(|file| file.source.len()).sum(),
            ..Lines::default()
        };
        for unit in &self.units {
            for file in &unit.files {
                if left.is_empty() || !left.contains([&*unit.root, &*file.path].concat().as_str()) {
                    lines.existing += file.work.existing;
                    lines.pending += file.work.lines;
                }
            }
        }
        let some_lines = |file: &&LaneFile| left.contains(file.path.as_str());
        for file in parted.files.iter().filter(some_lines) {
            let work = FileWork::of(file, &self.target);
            lines.existing += work.existing;
            lines.pending += work.lines;
        }
        let pages = self.pages.iter();
        let pages = pages.filter(|(path, _)| !options.leaves_out(path));
        let pages: usize = pages.map(|(_, lines)| lines).sum();
        lines.all += pages;
        lines.existing += pages;
        for file in &parted.files {
            let Some(keys) = self.mended.get(&file.path) else {
                continue;
            };
            let is_there = |(key, text): &(&String, &String)| {
                let existing = file.existing.get(*key).map(String::as_str);
                let action = classify_entry(&self.target, key, text, existing);
                keys.contains(*key) && matches!(action, EntryAction::Reuse(_))
            };
            lines.mended += file.source.iter().filter(is_there).count();
        }
        self.lines = lines;
        self.files = parted.files;
        self.unsupported = parted.unsupported;
        self.left = parted.left;
        self.left_unsupported = parted.left_unsupported;
        self.left_out = options.left_out;
    }

    /// Every scanned file, whatever the job leaves out.
    pub(super) fn everything(&self) -> impl Iterator<Item = &LaneFile> {
        let whole = |file: &&LaneFile| self.left.iter().all(|left| left.path != file.path);
        self.files.iter().filter(whole).chain(&self.left)
    }

    /// The ways to translate a map, and what each comes to without what else
    /// `scope` leaves out; none for a modpack.
    pub(super) fn ways(&self, scope: Option<&Scope>) -> Vec<WayWork> {
        let Some(map) = &self.map else {
            return Vec::new();
        };
        let others = JobOptions {
            scope: scope.map(|scope| Scope {
                way: MapWay::Overwrite,
                ..scope.clone()
            }),
            ..JobOptions::default()
        };
        let files = self.everything();
        let files = files.filter(|file| !others.leaves_out(&file.path));
        let pictures = self.pictures.iter().chain(&self.left_pictures);
        let pictures = pictures.map(|drawn| drawn.file.as_str());
        let pictures = pictures.filter(|file| !others.leaves_out(file));
        scope::ways(map, files, pictures, &self.target).into()
    }

    /// The resource pack a person chose for the map.
    fn chosen_pack(&self) -> Option<String> {
        let pack = self.map.as_ref()?.pack.as_ref()?;
        pack.chosen.then(|| pack.name.clone())
    }
}

impl Workbench {
    /// `scan` as the start page keeps it, with the scope it starts from.
    pub(super) fn keep_scanned(
        &self,
        source: MapSource<'_>,
        pair: LangPair,
        mut scan: Scan,
    ) -> Scanned {
        let folder = source.save.to_owned();
        let scope = self.first_scope(&folder, &pair, &scan);
        scan.rescope(Some(&scope));
        Scanned {
            shown: self.shown_of(&folder, &pair, &scan),
            folder,
            pack: source.pack.map(Path::to_owned),
            pair,
            scan,
            scope,
            tone: Tone::default(),
            previous: None,
            is_anew: false,
            reuses: self.settings().translation.reuse_previous,
        }
    }

    /// What a new job of the pack leaves out unless the person says
    /// otherwise: what its latest job did, else the mods the settings leave
    /// out of every pack. A map goes the way its latest job went while it can,
    /// else the usual one.
    pub(super) fn first_scope(&self, folder: &Path, pair: &LangPair, scan: &Scan) -> Scope {
        let latest = self
            .jobs_of_pack(folder, &pack_identity(folder), |job| {
                job.options.scope.is_some()
                    && job.source.eq_ignore_ascii_case(&pair.source)
                    && job.target.eq_ignore_ascii_case(&pair.target)
            })
            .into_iter()
            .max_by_key(|(job, _)| job.record.created_ms)
            .and_then(|(job, _)| job.record.options.scope);
        let ways: Option<[WayWork; 3]> = scan.ways(None).try_into().ok();
        if let Some(ways) = ways {
            let mut scope = latest.unwrap_or_else(|| Scope {
                way: scope::usual_way(&ways),
                ..Scope::default()
            });
            if scope::check_way(&ways, scope.way).is_err() {
                scope.way = scope::usual_way(&ways);
            }
            return scope;
        }
        latest.unwrap_or_else(|| {
            let skip: HashSet<String> = self
                .settings()
                .translation
                .skip_mods
                .iter()
                .map(|id| normalize_mod_id(id))
                .collect();
            Scope {
                mods: scan
                    .units
                    .iter()
                    .flat_map(|unit| &unit.ids)
                    .filter(|id| skip.contains(*id))
                    .cloned()
                    .collect(),
                ..Scope::default()
            }
        })
    }

    /// The start page's numbers with `scope` left out of the selected pack,
    /// and for a map with the lines of moru.gg's translation `shared` kept.
    /// `in_place`: what comes out of the map goes over it, or beside it; the
    /// usual is as in [`Order::in_place`].
    pub async fn scope_preview(
        &self,
        source: String,
        target: String,
        scope: Scope,
        shared: Option<String>,
        in_place: Option<bool>,
    ) -> Result<ScopePreview, String> {
        let tone = Tone::default();
        let keep = shared.map_or(Keep::Usual, Keep::OfMap);
        self.scope_preview_in(source, target, scope, tone, keep, in_place)
            .await
    }

    /// The same for one that words things in this `tone`: the memory has what
    /// was translated in that alone.
    pub async fn scope_preview_in(
        &self,
        source: String,
        target: String,
        scope: Scope,
        tone: Tone,
        keep: Keep,
        in_place: Option<bool>,
    ) -> Result<ScopePreview, String> {
        let pair = pair(source, target)?;
        let selection = self.selection()?;
        let patch = match &keep {
            Keep::OfMap(id) if selection.metadata.map => Some(self.map_patch(id).await?),
            _ => None,
        };
        let this = self.clone();
        blocking(move || {
            let mut kept = lock(&this.0.scanned);
            let scanned = this.scanned(&mut kept, selection.source(), &pair)?;
            let scope = scope.normalized();
            scope::check_way(&scanned.scan.ways(Some(&scope)), scope.way)?;
            (scanned.scope, scanned.tone) = (scope, tone);
            scanned.is_anew = keep == Keep::Nothing;
            scanned.scan.rescope(Some(&scanned.scope));
            if selection.metadata.map {
                scanned.previous =
                    patch.map(|patch| crate::maps::kept_of(&patch, &scanned.scan, &pair));
            }
            Ok(this.preview(scanned, selection.in_place(MapWay::Overwrite, in_place)))
        })
        .await
    }

    /// What the selected pack would come to with `scope` left out. The start
    /// page goes on with its own choice, and nothing it asks sees this one.
    pub async fn scope_price(
        &self,
        source: String,
        target: String,
        scope: Scope,
    ) -> Result<ScopePreview, String> {
        let pair = pair(source, target)?;
        let selection = self.selection()?;
        let this = self.clone();
        blocking(move || {
            let mut kept = lock(&this.0.scanned);
            let scanned = this.scanned(&mut kept, selection.source(), &pair)?;
            let before = mem::replace(&mut scanned.scope, scope.normalized());
            scanned.scan.rescope(Some(&scanned.scope));
            let preview = this.preview(scanned, false);
            scanned.scope = before;
            scanned.scan.rescope(Some(&scanned.scope));
            Ok(preview)
        })
        .await
    }

    /// What `read` makes of the kept scan of `source`.
    pub(crate) fn with_scan<T>(
        &self,
        source: MapSource<'_>,
        pair: &LangPair,
        read: impl FnOnce(&Scan) -> T,
    ) -> Result<T, String> {
        let mut kept = lock(&self.0.scanned);
        Ok(read(&self.scanned(&mut kept, source, pair)?.scan))
    }

    pub(super) fn preview(&self, scanned: &mut Scanned, in_place: bool) -> ScopePreview {
        let offers = self.offers(scanned);
        let ways = self.way_views(scanned, &offers, in_place);
        let (scan, target) = (&scanned.scan, &scanned.pair.target);
        let (files, entries, existing, pending) = scan.counts();
        let kept = scanned.kept();
        let settled = kept.map(|kept| scan.settled_by(kept, target));
        let Settled { reused, shown } = settled.unwrap_or_default();
        let units = kept.filter(|_| scan.map.is_none()).map(|kept| {
            let is_kept =
                |file: &LaneFile, key: &str, text: &str| kept.get(&file.path, key, text).is_some();
            scope::units_without(&scan.units, scan.everything(), target, is_kept)
        });
        let previous = kept.filter(|_| reused > 0);
        // A mod that shows translations reads such a file line by line, too.
        let mended = match scan.lines.mended {
            0 => 0,
            _ if self.0.shell.shows(&scanned.folder) => 0,
            lines => lines,
        };
        ScopePreview {
            scope: scanned.scope.clone(),
            files,
            entries,
            existing: existing - mended + shown,
            shown,
            mended,
            pending: pending - shown,
            left_out: (&scan.left_out).into(),
            previous: previous.map(|previous| PreviousPreview {
                reused,
                translate: pending - shown - reused,
                sources: previous.sources.clone(),
            }),
            units: units.unwrap_or_default(),
            offers,
            ways,
        }
    }

    /// The kept scan of `source`, made now when the last one was of another
    /// pack or pair, or a run took its place.
    pub(super) fn scanned<'a>(
        &self,
        kept: &'a mut Option<Scanned>,
        source: MapSource<'_>,
        pair: &LangPair,
    ) -> Result<&'a mut Scanned, String> {
        if !(kept.as_ref()).is_some_and(|scanned| scanned.is_of(source, pair)) {
            let scan = self
                .scan_current(source, pair, None, None, &|_| {})?
                .expect("uninterrupted scan");
            *kept = Some(self.keep_scanned(source, pair.clone(), scan));
        }
        let scanned = kept.as_mut().expect("kept above");
        // They may have been changed since, and the page is still open.
        scanned.reuses = self.settings().translation.reuse_previous;
        Ok(scanned)
    }

    /// What is left out of the kept scan of `folder`.
    pub(super) fn kept_scope(&self, folder: &Path) -> Scope {
        let kept = lock(&self.0.scanned);
        let scanned = kept.as_ref().filter(|scanned| scanned.folder == folder);
        scanned
            .map(|scanned| scanned.scope.clone())
            .unwrap_or_default()
    }

    /// [`Workbench::previous_translation`] over the kept scan of `folder`.
    pub(super) fn preview_previous(
        &self,
        folder: &Path,
        pair: &LangPair,
        sources: &[Source],
    ) -> Result<Option<ScopePreview>, String> {
        let mut kept = lock(&self.0.scanned);
        let scanned = self.scanned(&mut kept, folder.into(), pair)?;
        let naming = previous::naming(&path_text(folder), pair, scanned.scan.version.as_deref());
        // Over the whole pack, so what is put back later finds its rows too.
        let decided = Previous::decide(sources, scanned.scan.everything(), &naming, || false);
        scanned.previous = decided.map(|decided| match &scanned.shown {
            Some(shown) => decided.and(shown),
            None => decided,
        });
        let preview = self.preview(scanned, false);
        Ok(preview.previous.is_some().then_some(preview))
    }

    /// The lines of `scan` that the game of `folder` shows already, though its
    /// files don't have them. The job leaves them to the translation they are
    /// of.
    pub(super) fn shown_of(&self, folder: &Path, pair: &LangPair, scan: &Scan) -> Option<Previous> {
        if scan.map.is_some() {
            return None;
        }
        let shown = self.0.shell.shown(folder, &pair.source, &pair.target)?;
        Previous::of_shown(&shown, scan.everything(), &pair.target)
    }

    /// What `job` keeps of `scan`, once that is decided. The game may show
    /// other lines by now than it did then: a pack gets new ones, and mods come
    /// and go. Where all is translated anew it never mattered.
    pub(super) fn kept_of(&self, job: &JobDir, scan: &Scan) -> Result<Option<Previous>, String> {
        let kept = Previous::load(&job.dir).map_err(detail)?;
        let JobRecord {
            modpack,
            source,
            target,
            options,
            ..
        } = &job.record;
        if options.anew || scan.map.is_some() {
            return Ok(kept);
        }
        let Some(shown) = self.0.shell.shown(Path::new(modpack), source, target) else {
            return Ok(kept);
        };
        let shown = Previous::of_shown(&shown, scan.everything(), target);
        Ok(match kept {
            Some(kept) => Some(kept.showing(shown.as_ref())),
            None => shown,
        })
    }

    /// The pack of a job that is not running, by mod and kind.
    pub async fn job_scope(&self, id: String) -> Result<JobScope, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let job = this.open_job(&id)?;
            let scan = this.scan_job(&job, job.record.options.scope.as_ref())?;
            Ok(JobScope {
                pending: this.lines_left(&job, &scan)?,
                ways: scan.ways(job.record.options.scope.as_ref()),
                scope: job.record.options.scope.unwrap_or_default(),
                left_out: (&scan.left_out).into(),
                units: scan.units,
            })
        })
        .await
    }

    /// Change what a job leaves out. One that stopped keeps it for its next
    /// run. A finished one stays finished: it can leave more out, or take
    /// back what is translated already, and anything else is a run of its
    /// own, with a price ([`Workbench::resume_job`]).
    pub async fn set_job_scope(&self, id: String, scope: Scope) -> Result<Job, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let mut job = this.open_job(&id)?;
            if this.is_mock(&job) {
                return Err("A scripted test job keeps what it started with.".into());
            }
            let scope = scope.normalized();
            let before = job.record.options.scope.clone().unwrap_or_default();
            if scope == before {
                return this.view(&job, true);
            }
            let scan = this.scan_job(&job, Some(&scope))?;
            require_files(&scan, Some(&scope))?;
            if job.record.state == JobState::Completed && this.lines_left(&job, &scan)? > 0 {
                return Err(NEEDS_RUN.into());
            }
            job.record.options.scope = Some(scope);
            job.record.options.left_out = scan.left_out;
            job.record.updated_ms = now_ms();
            job.save().map_err(detail)?;
            this.view(&job, true)
        })
        .await
    }

    pub(super) fn scan_job(&self, job: &JobDir, scope: Option<&Scope>) -> Result<Scan, String> {
        self.check_bound_instance(job)?;
        let pair = LangPair::new(&job.record.source, &job.record.target);
        let source = job.map_source(None);
        Ok(self
            .scan_current(source, &pair, scope, None, &|_| {})?
            .expect("uninterrupted scan"))
    }

    /// Lines of `scan` that `job` has no translation of. The memory may have
    /// some, but the job only gets them in a run.
    pub(super) fn lines_left(&self, job: &JobDir, scan: &Scan) -> Result<usize, String> {
        let kept = self.kept_of(job, scan)?;
        let (files, scenes) = (&scan.files, &scan.scenes);
        let work = Work::left_beside(kept.as_ref(), job, files, scenes, None, false);
        Ok(work.map_err(detail)?.rows)
    }
}

#[cfg(test)]
mod tests;
