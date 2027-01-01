use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use moru_core::archive::Overlay;
use moru_core::entry::why_literal;
use moru_core::glossary::{LangPair, store::is_locale};
use moru_core::scanner::{
    ControlledScanError, ModJar, ScanOptions, ScanPhase, ScanProgress, ScanResult, Scanner,
    minecraft_version,
};
use moru_core::scene::Scene;
use moru_core::world::{self, MapInfo, MapSource, MapWay, Originals};
use moru_translate::context::Values;
use moru_translate::elsewhere::Came;
use moru_translate::job::now_ms;
use moru_translate::model::fallback::ModelSwitch;
use moru_translate::pictures::Drawn;
use moru_translate::review::{
    Headway, ManualEdit, RetranslateFailure, Review, ReviewBatch, ReviewFilter, ReviewPreview,
    ReviewRow, RowId, Withheld,
};
use moru_translate::scope::{TextKind, Unit};
use moru_translate::{
    Budget, Elsewhere, JobControl, JobDir, JobOptions, JobRecord, JobState, LaneEvent, LaneFile,
    LeftOut, Preset, Scope, Stats, TermMessage, TranslationModel, TransportPolicy,
};
use serde::Serialize;
use uuid::Uuid;

use crate::locations::identity::pack_identity;
use crate::maps::{PackInUse, PackOffer, pack_among};
use crate::review_actions::retranslate_chain;
use crate::{
    FolderPurpose, Job, Lease, Selection, Settings, Workbench, blocking, detail, lock, path_text,
};

mod after;
mod budget;
mod facts;
#[cfg(test)]
pub(crate) mod fixtures;
mod keeper;
pub(crate) mod lock;
mod notices;
mod order;
mod places;
mod plan_use;
mod preparation;
mod previous;
mod quotes;
mod removal;
mod scope;
mod stamp;
mod ways;

pub use after::{AfterView, FinishStep, Hold, StepView};
pub(crate) use after::{Finishing, Taken};
pub use facts::{JobFacts, Sample};
pub(crate) use keeper::Keeper;
pub use keeper::{JobsEvent, Need, Now, RunSays, WaitsFor};
pub use order::{Order, RunCrew, SeenPrice, Tone};
pub(crate) use order::{over_usd, reads_again};
pub(crate) use places::keep as keep_places;
pub use places::{FilePlace, ReviewPlaces};
pub use plan_use::PlanUse;
pub(crate) use plan_use::of as plan_use;
pub use previous::PreviousPreview;
pub use quotes::{AiOffers, JobAi, Offer, Pays, Quote, Rest};
pub use removal::{JobDeletion, Reason as Refused, Refusal, Thrown};
pub(crate) use removal::{sweep_deleted, sweep_thrown};
pub use scope::{JobScope, Keep, LeftView, ScopePreview};
pub(crate) use scope::{NEEDS_RUN, Scanned};
pub(crate) use stamp::{map_stamp, moved_on, stamp};
pub use ways::{Makes, Room, WayLeft, WayView};

#[derive(Serialize)]
pub struct ScanSummary {
    pub folder: String,
    pub source: String,
    pub target: String,
    pub files: usize,
    pub entries: usize,
    /// Lines that are in the target language already.
    pub existing: usize,
    /// Those of them that only a mod shows in it.
    pub shown: usize,
    /// Lines that are translated in a file the game can't read, and that come
    /// along with the translation.
    pub mended: usize,
    /// Lines a run sends to the model, before memory or an earlier run answers them.
    pub pending: usize,
    /// The files nobody could read, whose texts stay as they are. A copy of one
    /// for another version of the game is none of them.
    pub unsupported: Vec<String>,
    /// The same, with what is in them and whose they are.
    pub unread: Vec<Unread>,
    manual_review: Vec<String>,
    pub minecraft_version: Option<String>,
    /// What translating it comes to with each preset; none without an AI.
    pub offers: Vec<quotes::Offer>,
    /// The whole pack by mod and kind; the numbers above are without what
    /// `scope` leaves out.
    pub units: Vec<Unit>,
    /// The same without what is `shown`. Empty where that is nothing.
    #[serde(skip)]
    pub units_left: Vec<Unit>,
    pub scope: Scope,
    pub left_out: LeftView,
    /// What a map holds, when one was scanned.
    pub map: Option<MapInfo>,
    /// The ways to translate it, and what each comes to; none for a modpack.
    pub ways: Vec<WayView>,
    /// The resource pack it is read with.
    pub pack: Option<PackInUse>,
    /// One beside it that seems to be its, when it has none.
    pub offered: Option<PackOffer>,
    /// Minecraft has the world open now. Reading and translating it go on,
    /// only writing into it waits.
    pub open: bool,
    /// Pictures on its walls; which of them have words shows once a model
    /// looked at them.
    pub pictures: usize,
}

/// A file whose texts stay in the source language, since nobody could read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unread {
    pub path: String,
    pub kind: TextKind,
    /// Its mod, as that calls itself.
    pub of: Option<String>,
}

/// How far a scan is, and the files with text it found so far.
#[derive(Serialize)]
pub struct ScanEvent {
    pub done: usize,
    /// None until the folder was walked.
    pub total: Option<usize>,
    pub found: BTreeMap<TextKind, usize>,
}

#[derive(Serialize)]
pub struct ExportResult {
    pub directory: String,
    pub files: Vec<String>,
    pub sizes: std::collections::BTreeMap<String, u64>,
    /// What each file is, by path: the names are for players.
    pub kinds: std::collections::BTreeMap<String, moru_runtime::ExportKind>,
    /// Saved by the app in the job's own folder, not exported by the person.
    pub automatic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_error: Option<String>,
    /// What the files leave in the source language; none for an export read
    /// back later, when review may have moved on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withheld: Option<Withheld>,
    /// Pictures with their words translated, as far as `withheld` is known.
    pub pictures: usize,
}

/// What a run came to. The files, the game and moru.gg follow by themselves
/// ([`after`]).
#[derive(Clone, Serialize)]
pub struct JobResult {
    pub job: Job,
    stats: Stats,
    unsupported_files: Vec<String>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum JobEvent<'a> {
    Started {
        event: &'static str,
        job: &'a Job,
        control_id: &'a str,
    },
    Preparing {
        event: &'static str,
        phase: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        done: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<usize>,
    },
    Lane(&'a LaneEvent),
}

/// A running retranslation: first the id `cancel_job`
/// takes, then the rows settled so far after each slice, and each move its
/// model's chain made.
#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RetranslateEvent {
    Control { control_id: String },
    Progress { done: usize, total: usize },
    ModelSwitched(ModelSwitch),
}

type Emit<'a> = &'a (dyn for<'event> Fn(JobEvent<'event>) + Send + Sync);

#[derive(Default)]
pub(crate) struct Scan {
    /// What a job translates; `left` is what it leaves out.
    pub(crate) files: Vec<LaneFile>,
    pub(crate) left: Vec<LaneFile>,
    pub(crate) left_out: LeftOut,
    /// Of the whole pack. None for a map.
    elsewhere: Option<Elsewhere>,
    pub(crate) unsupported: Vec<String>,
    left_unsupported: Vec<String>,
    unread: Vec<Unread>,
    pub(crate) manual_review: Vec<String>,
    pub(crate) version: Option<String>,
    pub(crate) loader: Option<String>,
    /// The whole pack by mod and kind, and what a scope names its mods by.
    units: Vec<Unit>,
    mods: Vec<ModJar>,
    target: String,
    pub(crate) map: Option<MapInfo>,
    /// Where rows show, as far as a map or a mod's code says.
    scenes: Vec<Scene>,
    /// What that code puts into the lines of the mods.
    values: Values,
    /// What may have words in it, on a map's walls or in a pack's menus, and
    /// what of it the job leaves out.
    pictures: Vec<Drawn>,
    left_pictures: Vec<Drawn>,
    /// Lines on whole pages that somebody has translated, by their files. None
    /// of them is in `files`.
    pages: Vec<(String, usize)>,
    /// The keys of the lines whose translation is where the game can't read it.
    mended: HashMap<String, HashSet<String>>,
    lines: Lines,
}

/// The scanned lines, by what becomes of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Lines {
    all: usize,
    existing: usize,
    /// Those of the existing that the game can't read.
    mended: usize,
    pending: usize,
}

impl Scan {
    #[cfg(test)]
    pub(crate) fn from_result(
        scan: ScanResult,
        version: Option<String>,
        scope: Option<&Scope>,
    ) -> Self {
        Self::from_result_controlled(scan, version, None, None, scope, |_| None, &|| false)
            .expect("uninterrupted scan")
    }

    fn from_result_controlled(
        scan: ScanResult,
        version: Option<String>,
        loader: Option<String>,
        overlay: Option<Overlay>,
        scope: Option<&Scope>,
        who_put: impl Fn(&str) -> Option<Came>,
        stop: &impl Fn() -> bool,
    ) -> Option<Self> {
        let (files, unsupported) = moru_translate::run::lane_files_controlled(
            &scan,
            version.as_deref(),
            loader.as_deref(),
            stop,
        )?;
        let units = moru_translate::scope::units(&scan, &files, stop)?;
        let is_pack = scan.map.is_none();
        let elsewhere = is_pack.then(|| Elsewhere::find(&scan, &files, who_put));
        let pages = scan.translated_pages().filter_map(|(page, _)| {
            let lines = page.entries.as_ref()?.iter();
            let lines = lines.filter(|(key, text)| why_literal(key, text).is_none());
            Some((page.input_path.clone(), lines.count()))
        });
        let pages = pages.collect();
        let mut mended = HashMap::new();
        for pair in scan.all_translation_pairs() {
            let unreadable = scan.unreadable_targets(pair);
            if unreadable.is_empty() {
                continue;
            }
            let lines = scan.target_lines(pair);
            let lines = lines.filter(|line| line.path.is_some_and(|at| unreadable.contains(&at)));
            let keys: HashSet<String> = lines.map(|line| line.key.to_owned()).collect();
            mended.insert(pair.source_path.clone(), keys);
        }
        let unread = scan.unread();
        let unread = unread
            .map(|(file, _, of)| Unread {
                path: file.input_path.clone(),
                kind: TextKind::read_by(file.handler),
                of: of.map(str::to_owned),
            })
            .collect();
        let manual_review = scan
            .manual_review()
            .map(|(path, note)| format!("{path}: {note}"))
            .collect();
        // The rest is worth translating without them.
        let drawn = moru_runtime::pictures::drawn(&scan, overlay.map(Arc::new).as_ref());
        let pictures = drawn.unwrap_or_else(|error| {
            moru_core::warn!("looking for pictures: {error}");
            Vec::new()
        });
        let mut scanned = Self {
            files,
            elsewhere,
            pages,
            mended,
            pictures,
            unsupported,
            unread,
            manual_review,
            version,
            loader,
            units,
            mods: scan.mods,
            target: scan.target_locale,
            map: scan.map,
            scenes: scan.scenes,
            values: Values::of(&scan.code),
            ..Self::default()
        };
        scanned.rescope(scope);
        Some(scanned)
    }

    /// Files, source lines, lines with a real translation, and lines to translate.
    pub(crate) fn counts(&self) -> (usize, usize, usize, usize) {
        (
            self.files.len() + self.unsupported.len(),
            self.lines.all,
            self.lines.existing,
            self.lines.pending,
        )
    }
}

impl Workbench {
    /// Look through the selected pack. Another look, or
    /// [`Workbench::cancel_scan`], ends one that is under way.
    pub async fn scan_selected(
        &self,
        source: String,
        target: String,
        tell: impl Fn(ScanEvent) + Send + Sync + 'static,
    ) -> Result<ScanSummary, String> {
        let pair = pair(source, target)?;
        let selection = self.selection()?;
        let control = JobControl::new();
        self.cancel_scan();
        *lock(&self.0.scanning) = Some(control.clone());
        let this = self.clone();
        blocking(move || {
            let progress = |progress: ScanProgress| {
                let mut found = BTreeMap::new();
                for (handler, files) in progress.found.files() {
                    *found.entry(TextKind::read_by(handler)).or_default() += files;
                }
                let read = progress.phase == ScanPhase::Read;
                tell(ScanEvent {
                    done: if read { progress.done } else { 0 },
                    total: progress.total.filter(|_| read),
                    found,
                });
            };
            let look = |selection: &Selection| {
                this.scan_current(selection.source(), &pair, None, Some(&control), &progress)?
                    .ok_or("scan-cancelled: The check was stopped.".to_owned())
            };
            let mut selection = selection;
            let mut scan = look(&selection)?;
            // Nobody said yet which pack a map without one is played with.
            let packless = scan.map.as_ref();
            let packless = packless.filter(|map| map.pack.is_none() && !selection.pack_said);
            let given = packless.zip(selection.pack_among.as_deref());
            let given = given.map(|(map, file)| pack_among(file, map)).transpose()?;
            selection.pack_said |= given.is_some();
            let found = packless.filter(|_| given.is_none());
            let found = given.or_else(|| this.pack_in_game(&selection, found?));
            let offered = packless.filter(|_| found.is_none());
            let offered = offered.and_then(|map| this.pack_beside(&selection, map));
            if found.is_some() {
                this.keep_map_pack(&selection.path, found.clone(), selection.pack_said)?;
                selection.map_pack = found;
                scan = look(&selection)?;
            }
            let mut scanned = this.keep_scanned(selection.source(), pair.clone(), scan);
            let in_place = selection.in_place(MapWay::Overwrite, None);
            let counted = this.preview(&mut scanned, in_place);
            let scan = &scanned.scan;
            let summary = ScanSummary {
                folder: path_text(&selection.path),
                source: pair.source.clone(),
                target: pair.target.clone(),
                files: counted.files,
                entries: counted.entries,
                existing: counted.existing,
                shown: counted.shown,
                mended: counted.mended,
                pending: counted.pending,
                unsupported: scan.unread.iter().map(|file| file.path.clone()).collect(),
                unread: scan.unread.clone(),
                minecraft_version: scan.version.clone(),
                manual_review: scan.manual_review.clone(),
                offers: counted.offers,
                units: scan.units.clone(),
                units_left: counted.units,
                left_out: counted.left_out,
                scope: counted.scope,
                map: scan.map.clone(),
                ways: counted.ways,
                pack: scan
                    .map
                    .as_ref()
                    .and_then(|map| PackInUse::of(&selection, map)),
                offered,
                open: selection.metadata.map && world::is_open(&selection.path) == Some(true),
                pictures: scan.pictures.len() + scan.left_pictures.len(),
            };
            *lock(&this.0.scanned) = Some(scanned);
            Ok(summary)
        })
        .await
    }

    pub fn cancel_scan(&self) {
        if let Some(control) = lock(&self.0.scanning).take() {
            control.cancel();
        }
    }

    pub(crate) fn scan_current<'s>(
        &self,
        source: impl Into<MapSource<'s>>,
        pair: &LangPair,
        scope: Option<&Scope>,
        control: Option<&JobControl>,
        progress: &(impl Fn(ScanProgress) + Sync),
    ) -> Result<Option<Scan>, String> {
        // Acquiring the shared archive-cache gate must itself be interruptible:
        // a preview or toolbox scan can already be processing the same pack.
        let guard = if let Some(control) = control {
            let guard = tokio::runtime::Handle::current().block_on(async {
                tokio::select! {
                    biased;
                    _ = control.stopped() => None,
                    guard = self.0.scanner.lock() => Some(guard),
                }
            });
            let Some(guard) = guard else { return Ok(None) };
            guard
        } else {
            self.0.scanner.blocking_lock()
        };
        let stop = || control.is_some_and(JobControl::is_stopping);
        let MapSource {
            save: folder, pack, ..
        } = source.into();
        check_source(folder)?;
        let options = ScanOptions {
            cache_dir: Some(self.0.data.join(crate::SCANS)),
        };
        // A translation applied to the instance from this source language is
        // read as it was before, so its own text never becomes a new job's
        // source; a translation from another language reads it as it is.
        let originals = self.originals_of(folder, &pair.source)?;
        let in_map = Originals::find(&self.jobs_dir(), folder, &pair.source);
        let scanner = Scanner::new(&pair.source, &pair.target, &[])
            .with_pictures(true)
            .with_map_pack(pack)
            .with_map_job(in_map.as_deref());
        let scan = match scanner.scan_controlled_over(
            folder,
            &options,
            &stop,
            progress,
            originals.as_ref(),
        ) {
            Ok((scan, _)) => scan,
            Err(ControlledScanError::Interrupted) => return Ok(None),
            Err(ControlledScanError::Scan(error)) => return Err(detail(error)),
        };
        drop(guard);
        if stop() {
            return Ok(None);
        }
        let (version, loader) = self.runs(folder);
        Ok(Scan::from_result_controlled(
            scan,
            version,
            loader,
            originals,
            scope,
            self.0.shell.who_put(folder),
            &stop,
        ))
    }

    /// The game's version and what it runs under. Not every launcher writes
    /// them into the folder: Modrinth's keeps them in a database.
    pub(crate) fn runs(&self, folder: &Path) -> (Option<String>, Option<String>) {
        let version = minecraft_version::detect(folder);
        if version.is_none()
            && let Some((version, loader)) = self.0.shell.runs(folder)
        {
            return (Some(version), Some(loader));
        }
        let loader = pack_identity(folder).runs_under().map(str::to_owned);
        (version, loader)
    }

    pub(crate) async fn fetch_job(&self, id: String) -> Result<JobDir, String> {
        let this = self.clone();
        blocking(move || this.open_job(&id)).await
    }

    pub(super) async fn review<T: Send + 'static>(
        &self,
        id: String,
        call: impl FnOnce(Review<'_>) -> Result<T, moru_translate::review::ReviewError> + Send + 'static,
    ) -> Result<T, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let job = this.open_job(&id)?;
            call(Review::new(&job)).map_err(detail)
        })
        .await
    }

    /// [`Self::review`], for what changes nothing. Putting a translation into
    /// the game or on moru.gg only reads the rows as well, so nobody has to
    /// wait for that to see them.
    pub(super) async fn look<T: Send + 'static>(
        &self,
        id: String,
        call: impl FnOnce(Review<'_>) -> Result<T, moru_translate::review::ReviewError> + Send + 'static,
    ) -> Result<T, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_look(&id)?;
            let job = this.open_job(&id)?;
            call(Review::new(&job)).map_err(detail)
        })
        .await
    }

    pub async fn review_rows(
        &self,
        id: String,
        filter: ReviewFilter,
    ) -> Result<Vec<ReviewRow>, String> {
        self.look(id, move |review| review.list(filter)).await
    }

    /// How far people have got with the rows of these jobs. One that can't be
    /// read, or is being translated right now, is left out.
    pub async fn headway(&self, ids: Vec<String>) -> Result<Vec<(String, Headway)>, String> {
        let this = self.clone();
        blocking(move || {
            let of = |id: String| {
                let job = this.open_job(&id);
                let headway = job.and_then(|job| Review::new(&job).headway().map_err(detail));
                match headway {
                    Ok(headway) => Some((id, headway)),
                    Err(error) => {
                        moru_core::warn!("job {id}: {error}");
                        None
                    }
                }
            };
            Ok(ids.into_iter().filter_map(of).collect())
        })
        .await
    }

    pub async fn review_replace(
        &self,
        id: String,
        filter: ReviewFilter,
        find: String,
        replacement: String,
        rows: Option<Vec<RowId>>,
    ) -> Result<ReviewPreview, String> {
        self.review(id, move |review| {
            review.propose_replace(filter, &find, &replacement, rows.as_deref())
        })
        .await
    }

    pub async fn review_edit(
        &self,
        id: String,
        edits: Vec<ManualEdit>,
    ) -> Result<ReviewPreview, String> {
        self.review(id, move |review| review.propose_manual(&edits))
            .await
    }

    /// Translate `rows` again, a few model batches at a time through the
    /// retranslation's chain ([`retranslate_chain`]), up to the `price` that
    /// was shown for them. Each slice has its own deadline and reports
    /// progress; a cancel, the cap, or a provider that stopped answering
    /// keeps the finished slices and sends nothing more.
    pub async fn review_retranslate(
        &self,
        id: String,
        rows: Vec<RowId>,
        price: SeenPrice,
        emit: impl Fn(RetranslateEvent) + Send + Sync,
    ) -> Result<ReviewPreview, String> {
        const TIMED_OUT: &str =
            "Retranslation timed out. The provider may count calls it already started.";
        // The same words a cancelled lane call reports.
        const CANCELLED: &str = "Model request was cancelled";
        if rows.is_empty() {
            return Err("Select at least one row to retranslate.".into());
        }
        let mut seen = HashSet::with_capacity(rows.len());
        if !rows.iter().all(|row| seen.insert(row)) {
            return Err("The selection contains duplicate rows.".into());
        }
        let control = JobControl::new();
        let token = Uuid::new_v4();
        let _lease = self
            .lease_for_change(&id, Some((token, control.clone())))
            .await?;
        let job = self.fetch_job(id).await?;
        if self.is_mock(&job) {
            return Err("A scripted test job cannot send review rows to a live model.".into());
        }
        // The chain as the settings have it now, each model at its
        // reasoning level then.
        let settings = self.settings();
        let (role, chain) = retranslate_chain(&settings, &job.record);
        let chain = quotes::chain_of(self.resolve_chain(&chain)?, &settings);
        if chain.pays() == quotes::Pays::Money && price.cap_usd.is_none() && !price.unpriced {
            return Err(order::PRICE_UNSEEN.into());
        }
        control.set_budget(Budget::new(price.cap_usd, 0.0));
        // Each model connects when the chain first calls it.
        let model = self.lazy_chain(role, chain.translate, &control);
        let moved = || {
            for switch in model.take_switches() {
                emit(RetranslateEvent::ModelSwitched(switch));
            }
        };
        let review = Review::new(&job);
        // From here every outcome is a preview; unsent rows say why.
        let mut preview = review.empty_preview().map_err(detail)?;
        let total = rows.len();
        emit(RetranslateEvent::Control {
            control_id: format!("{}:{token}", job.record.id),
        });
        emit(RetranslateEvent::Progress { done: 0, total });
        let deadline = Duration::from_secs(600);
        let mut sent = 0;
        let mut unsent: Option<String> = None;
        for part in rows.chunks(job.record.options.batch_size.max(1) * 4) {
            let answer = tokio::select! {
                biased;
                _ = control.stopped() => {
                    unsent = Some(CANCELLED.into());
                    break;
                }
                answer = tokio::time::timeout(deadline, review.retranslate(part, &model)) => answer,
            };
            let Ok(answer) = answer else {
                unsent = Some(TIMED_OUT.into());
                break;
            };
            let answer = answer.map_err(detail)?;
            preview.changes.extend(answer.changes);
            preview.failures.extend(answer.failures);
            sent += part.len();
            moved();
            emit(RetranslateEvent::Progress { done: sent, total });
            // A spent quota or a lost connection fails every later slice too.
            if answer.stopped.is_some() {
                unsent = answer.stopped;
                break;
            }
        }
        // A move the slice that was stopped or timed out made.
        moved();
        if let Some(reason) = unsent {
            preview
                .failures
                .extend(rows[sent..].iter().map(|id| RetranslateFailure {
                    id: id.clone(),
                    errors: vec![reason.clone()],
                }));
            emit(RetranslateEvent::Progress { done: total, total });
        }
        Ok(preview)
    }

    /// What translating `rows` again may cost, for the button that does it.
    pub async fn retranslate_quote(&self, id: String, rows: Vec<RowId>) -> Result<Quote, String> {
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            let settings = this.settings();
            let (_, chain) = retranslate_chain(&settings, &job.record);
            let chain = quotes::chain_of(this.resolve_chain(&chain)?, &settings);
            let calls = Review::new(&job).retranslate_calls(&rows).map_err(detail)?;
            Ok(chain.quote_again(&calls, settings.translation.budget_usd))
        })
        .await
    }

    pub async fn review_commit(
        &self,
        id: String,
        preview: ReviewPreview,
        rows: Vec<RowId>,
    ) -> Result<ReviewBatch, String> {
        let this = self.clone();
        blocking(move || {
            let lease = this.lease_to_change(&id)?;
            let job = this.open_job(&id)?;
            let batch = Review::new(&job).commit(&preview, &rows).map_err(detail)?;
            // The change is saved either way; a fix that can't be kept only
            // goes unproposed.
            if let Some(term) = &preview.term
                && let Err(error) = this.propose_reviewed(&job, term, &rows)
            {
                moru_core::warn!("the reviewed term will not be offered to moru.gg: {error}");
            }
            // The game, the copy and moru.gg have the lines from before.
            drop(lease);
            this.tell_job(&id);
            Ok(batch)
        })
        .await
    }

    pub async fn review_batches(&self, id: String) -> Result<Vec<ReviewBatch>, String> {
        self.review(id, |review| review.batches()).await
    }

    /// The term desk's conversation of a job, oldest first. Read while the
    /// job runs too: no lease, and a torn last line is skipped.
    pub async fn job_term_messages(&self, id: String) -> Result<Vec<TermMessage>, String> {
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            moru_translate::terms::read_messages(&job.dir).map_err(detail)
        })
        .await
    }

    pub async fn review_undo(&self, id: String, batch: u64) -> Result<ReviewBatch, String> {
        let undone = self
            .review(id.clone(), move |review| review.undo(batch))
            .await?;
        let this = self.clone();
        blocking(move || {
            this.tell_job(&id);
            Ok(undone)
        })
        .await
    }

    pub async fn export_job(
        &self,
        id: String,
        options: Option<moru_runtime::ManualExportOptions>,
    ) -> Result<Option<ExportResult>, String> {
        let lease = self.lease_for_change(&id, None).await?;
        let job = self.fetch_job(id).await?;
        let Some(out) = self.pick(FolderPurpose::Export).await? else {
            return Ok(None);
        };
        let this = self.clone();
        blocking(move || {
            let _lease = lease;
            // A desktop moved to another drive is a link to the person's folder.
            let out = out
                .canonicalize()
                .map_err(|error| detail(moru_core::cause::at(out.display(), error)))?;
            let out = moru_cli::desktop_inputs::directory(&out)?;
            if out.starts_with(Path::new(&job.record.modpack)) {
                return Err("Choose an output directory outside the source modpack.".into());
            }
            if this.0.environment.portable() && out != this.0.data.join("exports") {
                return Err(
                    "The QA host may export only under its disposable data directory.".into(),
                );
            }
            this.export_to(&job, &out, Some(options.unwrap_or_default()))
                .map(Some)
        })
        .await
    }

    pub(crate) fn export_into(&self, job: &JobDir, out: &Path) -> Result<ExportResult, String> {
        if out != job.dir.join("exports") {
            return Err("Invalid automatic export destination.".into());
        }
        moru_cli::desktop_inputs::directory(&job.dir)?;
        match fs::create_dir(out) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(detail(moru_core::cause::at(out.display(), e))),
        }
        self.export_to(job, out, None)
    }

    /// Rebuild the automatic export when review moved past it: the new export,
    /// or `None` when there is none or it is current. The lease keeps review
    /// changes out while it is built.
    pub async fn refresh_export(&self, id: String) -> Result<Option<ExportResult>, String> {
        let this = self.clone();
        blocking(move || {
            let _lease = this.lease_to_change(&id)?;
            let job = this.open_job(&id)?;
            this.refresh_auto_export(&job)
        })
        .await
    }

    fn export_to(
        &self,
        job: &JobDir,
        out: &Path,
        options: Option<moru_runtime::ManualExportOptions>,
    ) -> Result<ExportResult, String> {
        let root = crate::locations::DirectoryGrant::capture(out)?;
        self.check_job_source(job)?;
        // Automatic exports get the default variants and, like manual ones,
        // appear as a whole folder or not at all, named for players. A rebuilt
        // automatic export keeps the folder name people may have opened.
        let previous = options.is_none().then(|| self.auto_folder(job)).flatten();
        // A translation applied to the instance is read as it was before.
        let _originals = self.lend_originals(job)?;
        let exported = moru_runtime::export_job_with_options(
            job,
            self.fonts(),
            root.checked()?,
            options.unwrap_or_default(),
            &self.export_name(job),
            previous.as_deref(),
        )?;
        let mut result = self.finish_export(job, &root, exported.files, options.is_some())?;
        result.withheld = Some(exported.withheld);
        result.pictures = exported.pictures;
        Ok(result)
    }

    pub(crate) fn check_job_source(&self, job: &JobDir) -> Result<(), String> {
        self.check_bound_instance(job)?;
        preparation::verify_source(self, job)
    }
}

pub(crate) fn pair(source: String, target: String) -> Result<LangPair, String> {
    let source = source.trim().to_ascii_lowercase();
    let target = target.trim().to_ascii_lowercase();
    if !is_locale(&source) || !is_locale(&target) || source == target {
        return Err("Choose two different Minecraft language codes.".into());
    }
    Ok(LangPair::new(&source, &target))
}

/// Refuses a job of `scan` without anything to translate.
fn require_files(scan: &Scan, scope: Option<&Scope>) -> Result<(), String> {
    let way = scope.map(|scope| scope.way).unwrap_or_default();
    moru_translate::scope::check_way(&scan.ways(scope), way)?;
    if !scan.files.iter().any(|file| !file.source.is_empty()) && scan.pictures.is_empty() {
        return Err(if scan.left.is_empty() {
            "nothing-to-translate: Nothing in this pack is in the source language."
        } else {
            "nothing-to-translate: Everything in this pack is left out of the translation."
        }
        .into());
    }
    Ok(())
}

pub(crate) fn check_source(path: &Path) -> Result<(), String> {
    // A folder, or the zip of a map.
    if moru_cli::desktop_inputs::source(path)? != path {
        return Err(
            "The approved modpack folder moved or now points somewhere else. Reattach the folder."
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Scan, Scanner, fs};

    fn scan_lang(source: &Value, target: &Value) -> Scan {
        let root = tempfile::tempdir().unwrap();
        let lang = root.path().join("kubejs/assets/example/lang");
        fs::create_dir_all(&lang).unwrap();
        fs::write(lang.join("en_us.json"), source.to_string()).unwrap();
        fs::write(lang.join("ko_kr.json"), target.to_string()).unwrap();
        let result = Scanner::new("en_us", "ko_kr", &[])
            .scan(root.path())
            .unwrap();
        Scan::from_result(result, None, None)
    }

    #[test]
    fn a_scan_counts_real_translations_and_only_the_lines_that_need_one() {
        let partial = scan_lang(
            &json!({
                "gui.keep": "Hold %s to open JEI",
                "gui.copy": "Read the guide",
                "gui.reworded": "Open the toolbox",
                "gui.blank": "Change difficulty",
                "gui.missing": "Adjust brightness",
                "gui.format": "Continue the game",
                "gui.on": "ON",
                "stat.energy": "32 RF/t",
                "stat.plugin": "JEI",
                "stat.number": "14%",
                "stat.placeholder": "%s",
            }),
            &json!({
                "gui.keep": "§6%s를 눌러 JEI를 열어요§r",
                "gui.copy": "&AREAD THE GUIDE&R",
                "gui.reworded": "Use the menu to open it",
                "gui.blank": " ",
                "gui.format": "§6%s§r",
                "gui.on": "on",
                "stat.plugin": "JEI",
            }),
        );
        // Four literals and one real translation leave six lines for the model.
        assert_eq!(partial.counts(), (1, 11, 1, 6));

        let translated = scan_lang(
            &json!({"gui.keep": "Find %s in JEI", "stat.energy": "FE"}),
            &json!({"gui.keep": "JEI에서 %s를 찾아요"}),
        );
        assert_eq!(translated.counts(), (1, 2, 1, 0));
    }
}

#[cfg(test)]
#[path = "jobs/map_tests.rs"]
pub(crate) mod map_tests;
#[cfg(test)]
#[path = "jobs/privacy_tests.rs"]
mod privacy_tests;
