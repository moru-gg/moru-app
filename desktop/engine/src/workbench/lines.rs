//! The lines of a finished translation, for whoever goes over them. The translator keeps them; what is here was read from
//! it, and is read again after every change.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
    time::SystemTime,
};

use gpui::{Context, SharedString};
use moru_core::scene;
use moru_translate::{
    EntryStatus,
    review::{
        ManualEdit, ReviewBatch, ReviewFilter, ReviewPreview, ReviewRow, ReviewTerm, ReviewedBy,
        RowId as Name,
    },
};
use moru_workbench::data::{
    Act, Asked, Fix, Letters,
    review::{
        Batch, Busy, Change, Draft, File, Refused, Retranslating, Review, Row, RowId, RowStatus,
        Scene, Term, Tool,
    },
};
use tokio::sync::mpsc::unbounded_channel;
use translator::{Job, RetranslateEvent, SeenPrice};

use super::{
    Bench,
    finished::is_passing,
    looks::{Looks, Map, Pictures, is_busy},
    say,
};
use crate::Engine;

/// The lines as the translator names them, which says what the source of each was.
type Names = HashMap<RowId, Name>;

pub(super) struct Lines {
    /// Which reading of them it is: what was asked for before that one doesn't count any more.
    pub(super) visit: u64,
    pub(super) shown: Arc<Review>,
    pub(super) looks: Looks,
    /// The same in the game's own font.
    pub(super) plain_looks: Looks,
    pub(super) map: Map,
    pub(super) pictures: Pictures,
    names: Names,
    terms: Vec<ReviewTerm>,
    /// What was prepared, as the translator takes it.
    draft: Option<ReviewPreview>,
    /// What is agreed to by sending the lines whose price is shown.
    price: SeenPrice,
    /// By this name the run is stopped that translates lines again.
    control: Option<String>,
}

/// All of them, and what there is to know about them.
struct Read {
    rows: Rows,
    files: HashMap<SharedString, File>,
    scenes: Vec<Scene>,
    terms: Vec<ReviewTerm>,
}

/// What is another after every change.
struct Rows {
    all: Vec<Row>,
    names: Names,
    batches: Vec<Batch>,
}

/// How it went with lines somebody wanted to save.
enum Saved {
    In(Rows, ReviewBatch),
    /// Something speaks against it, and none of them was saved.
    Refused(Refused),
    Nothing,
}

fn row_id(name: &Name) -> RowId {
    RowId {
        file: name.file.as_str().into(),
        key: name.key.as_str().into(),
    }
}

fn status(status: EntryStatus) -> RowStatus {
    match status {
        EntryStatus::Passed => RowStatus::Passed,
        EntryStatus::Warning => RowStatus::Warning,
        EntryStatus::Failed => RowStatus::Failed,
        EntryStatus::TmHit => RowStatus::TmHit,
        EntryStatus::Previous => RowStatus::PreviousVersion,
        EntryStatus::Skipped => RowStatus::Skipped,
        EntryStatus::Pending => RowStatus::Pending,
    }
}

fn shared(texts: Vec<String>) -> Vec<SharedString> {
    texts.into_iter().map(Into::into).collect()
}

/// `file` is there once for all lines in it.
fn row(row: ReviewRow, file: SharedString) -> Row {
    let key = SharedString::from(row.id.key);
    Row {
        id: RowId {
            file,
            key: key.clone(),
        },
        source: row.source_text.into(),
        text: row.translated_text.map(Into::into),
        status: status(row.status),
        messages: shared(row.errors),
        revision: row.revision,
        reviewed: row.reviewed,
        changed: row.changed,
        drawn: moru_core::world::is_drawn(&key),
        corrected: row.corrected.map(|corrected| Fix {
            before: corrected.before.map(Into::into),
            fault: say::fault(corrected.category),
            reason: corrected.reason.map(Into::into),
        }),
    }
}

fn scene(scene: scene::Scene) -> Scene {
    let shown = scene.shown.into_iter().next();
    let (holder, dimension, at, file) = match shown {
        Some(shown) => (Some(shown.holder), shown.dimension, shown.at, shown.file),
        None => (None, None, None, None),
    };
    Scene {
        rows: scene
            .rows
            .into_iter()
            .map(|row| RowId {
                file: row.file.into(),
                key: row.key.into(),
            })
            .collect(),
        holder: holder.map(Into::into),
        dimension: dimension.map(Into::into),
        at,
        file: file.map(Into::into),
    }
}

fn term(term: &ReviewTerm) -> Term {
    Term {
        source: term.source.as_str().into(),
        target: term.target.as_str().into(),
        scope: shared(term.key_scope.clone()),
    }
}

fn draft(preview: &ReviewPreview, switched: Option<SharedString>) -> Draft {
    let changes = preview.changes.iter().map(|change| Change {
        id: row_id(&change.id),
        before: change.before.as_deref().map(SharedString::from),
        after: change.after.as_str().into(),
        issues: change
            .issues
            .iter()
            .map(|issue| (issue.message.as_str().into(), issue.blocking))
            .collect(),
    });
    let failures = preview.failures.iter().map(|failure| Refused {
        id: row_id(&failure.id),
        messages: shared(failure.errors.clone()),
    });
    Draft {
        changes: changes.collect(),
        failures: failures.collect(),
        switched,
    }
}

/// What was already prepared stays, unless the same line has something newer.
fn joined(before: Option<ReviewPreview>, mut now: ReviewPreview) -> ReviewPreview {
    let Some(before) = before else { return now };
    let changed = now.changes.iter().map(|change| change.id.clone());
    let failed = now.failures.iter().map(|failure| failure.id.clone());
    let newer: HashSet<Name> = changed.chain(failed).collect();
    let changes = before.changes.into_iter();
    let failures = before.failures.into_iter();
    now.changes
        .extend(changes.filter(|change| !newer.contains(&change.id)));
    now.failures
        .extend(failures.filter(|failure| !newer.contains(&failure.id)));
    now
}

async fn rows(bench: &Bench, id: &str) -> Result<Rows, String> {
    let found = bench.review_rows(id.to_owned(), ReviewFilter::All).await?;
    let batches = bench.review_batches(id.to_owned()).await?;
    let mut all = Vec::with_capacity(found.len());
    let mut names = Names::with_capacity(found.len());
    let mut file = SharedString::default();
    for found in found {
        if *file != *found.id.file {
            file = found.id.file.as_str().into();
        }
        let name = found.id.clone();
        let row = row(found, file.clone());
        names.insert(row.id.clone(), name);
        all.push(row);
    }
    // What the job's own reviewers changed is no change somebody made here.
    let of_people = batches
        .iter()
        .filter(|batch| batch.by == ReviewedBy::Person);
    let batches = of_people.map(|batch| Batch {
        id: batch.id,
        rows: batch.rows,
        undone: batch.undone,
    });
    Ok(Rows {
        all,
        names,
        batches: batches.collect(),
    })
}

async fn read(bench: &Bench, id: &str) -> Result<Read, String> {
    let rows = rows(bench, id).await?;
    let files: BTreeSet<&SharedString> = rows.all.iter().map(|row| &row.id.file).collect();
    let files: Vec<String> = files.into_iter().map(ToString::to_string).collect();
    let places = bench.review_places(id.to_owned(), files.clone()).await?;
    let of_files = files.into_iter().zip(places.files);
    Ok(Read {
        files: of_files
            .map(|(path, of)| {
                let file = File {
                    name: of.name.map(Into::into),
                    kind: say::kind(of.kind),
                };
                (path.into(), file)
            })
            .collect(),
        scenes: places.scenes.into_iter().map(scene).collect(),
        terms: bench.all_review_terms(id.to_owned()).await?,
        rows,
    })
}

async fn commit(
    bench: &Bench,
    id: &str,
    preview: ReviewPreview,
    names: Vec<Name>,
) -> Result<Saved, String> {
    if names.is_empty() {
        return Ok(Saved::Nothing);
    }
    let batch = bench.review_commit(id.to_owned(), preview, names).await?;
    Ok(Saved::In(rows(bench, id).await?, batch))
}

impl Lines {
    fn new(visit: u64, review: Review) -> Self {
        Self {
            visit,
            shown: Arc::new(review),
            looks: Looks::default(),
            plain_looks: Looks::default(),
            map: Map::default(),
            pictures: Pictures::default(),
            names: Names::new(),
            terms: Vec::new(),
            draft: None,
            price: SeenPrice::default(),
            control: None,
        }
    }

    /// Something is done with them that has to end first.
    pub(super) fn is_busy(&self) -> bool {
        self.shown.busy.is_some()
    }

    pub(super) fn now(&mut self) -> &mut Review {
        Arc::make_mut(&mut self.shown)
    }

    pub(super) fn looks_in(&mut self, letters: Letters) -> &mut Looks {
        match letters {
            Letters::Maps => &mut self.looks,
            Letters::Games => &mut self.plain_looks,
        }
    }

    fn put(&mut self, rows: Rows) {
        let Rows {
            all,
            names,
            batches,
        } = rows;
        let review = self.now();
        let ids = |rows: &[Row], other: &[Row]| {
            rows.len() == other.len() && rows.iter().zip(other).all(|(row, was)| row.id == was.id)
        };
        // Whatever was chosen among them stands for other lines then.
        if !ids(&all, &review.rows) {
            review.reading += 1;
        }
        review.revision += 1;
        review.rows = all.into();
        review.batches = batches;
        review.price = None;
        self.names = names;
    }

    fn names(&self, rows: &[RowId]) -> Vec<Name> {
        let known = |row: &RowId| self.names.get(row).cloned();
        rows.iter().filter_map(known).collect()
    }

    fn drop_draft(&mut self) {
        self.draft = None;
        self.now().draft = None;
    }

    fn saved(&mut self, saved: Saved) {
        match saved {
            Saved::In(rows, batch) => {
                self.drop_draft();
                self.put(rows);
                self.now().receipt = Some((batch.rows, batch.undone));
            }
            Saved::Refused(refused) => self.now().refused = Some(refused),
            Saved::Nothing => {}
        }
    }
}

impl Engine {
    pub(super) fn lines(&mut self, id: &str) -> Option<&mut Lines> {
        self.translating.notes.get_mut(id)?.lines.as_mut()
    }

    /// The same, if they weren't read anew in the meantime.
    pub(super) fn lines_of(&mut self, id: &str, visit: u64) -> Option<&mut Lines> {
        self.lines(id).filter(|lines| lines.visit == visit)
    }

    /// The model lines are translated again with: the one that reads over them, or else the job's own.
    fn translates_again(&self, job: &Job) -> String {
        match &self.translating.settings.review_model {
            model if model.is_empty() => job.model.clone(),
            model => model.clone(),
        }
    }

    /// Somebody comes to the lines of a job, wherever its pack is shown otherwise.
    pub(super) fn come_to_lines(&mut self, page: &str, id: &str, cx: &mut Context<Self>) {
        self.open_job(page, id, cx);
        self.translating.leave_choice(page);
        if self.lines(id).is_none() {
            self.read_lines(id, cx);
        }
    }

    pub(super) fn act_on_lines(&mut self, id: &str, act: Act, cx: &mut Context<Self>) {
        if matches!(act, Act::Save(_) | Act::Apply(_) | Act::UndoBatch(_)) {
            self.translating.headway.remove(id);
        }
        match act {
            Act::ReadAgain => return self.read_lines(id, cx),
            Act::EndReview => return self.end_review(id, cx),
            _ => {}
        }
        // The others are only asked for once there are any.
        let Some(lines) = self.lines(id) else { return };
        match act {
            Act::DropDraft => lines.drop_draft(),
            Act::Save(rows) => self.save_lines(id, rows, cx),
            Act::Prepare(Tool::Retranslate(rows)) => self.translate_again(id, &rows, cx),
            Act::Prepare(tool) => self.prepare(id, tool, cx),
            Act::Apply(rows) => self.apply_draft(id, &rows, cx),
            Act::StopRetranslating => self.stop_translating_again(id, cx),
            Act::UndoBatch(batch) => {
                let undo = async move |bench: Bench, id: String| {
                    let batch = bench.review_undo(id.clone(), batch).await?;
                    Ok(Saved::In(rows(&bench, &id).await?, batch))
                };
                self.change_lines(id, Busy::Saving, undo, cx, Lines::saved);
            }
            Act::AskPrice(rows) => self.ask_line_price(id, rows, cx),
            Act::Look(row, texts, letters) => {
                let texts = texts.into_iter().map(|(row, text)| translator::Draft {
                    file: row.file.to_string(),
                    key: row.key.to_string(),
                    text: text.to_string(),
                });
                self.look_at_line(id, row, texts.collect(), letters, cx);
            }
            Act::FillFont(font, on) => self.fill_font(id, font, on, cx),
            Act::Picture(name) => self.look_at_picture(id, name, cx),
            _ => {}
        }
    }

    fn read_lines(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(bench), Some(job)) = (self.bench(), self.translating.job(id)) else {
            return;
        };
        let languages = (job.source.clone().into(), job.target.clone().into());
        let model = say::model(&self.translates_again(job));
        self.translating.turn += 1;
        let visit = self.translating.turn;
        let notes = self.translating.notes(id);
        let mut lines = match notes.lines.take() {
            Some(lines) => Lines::new(visit, Review::clone(&lines.shown)),
            None => Lines::new(
                visit,
                Review {
                    reading: visit,
                    revision: 0,
                    rows: Arc::default(),
                    files: Arc::default(),
                    scenes: Arc::default(),
                    fonts: Arc::default(),
                    map_waits: None,
                    looks: 0,
                    batches: Vec::new(),
                    terms: Arc::default(),
                    languages,
                    model: Some(model),
                    busy: None,
                    problem: None,
                    draft: None,
                    refused: None,
                    retranslating: None,
                    price: None,
                    receipt: None,
                },
            ),
        };
        let review = lines.now();
        (review.busy, review.problem, review.draft) = (Some(Busy::Reading), None, None);
        (review.refused, review.retranslating) = (None, None);
        review.map_waits = None;
        notes.lines = Some(lines);
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || read(&bench, &asked).await,
            cx,
            move |engine, found, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                lines.now().busy = None;
                match found {
                    Ok(Read {
                        rows,
                        files,
                        scenes,
                        terms,
                    }) => {
                        lines.put(rows);
                        let review = lines.now();
                        review.files = Arc::new(files);
                        review.scenes = scenes.into();
                        review.terms = terms.iter().map(term).collect();
                        lines.terms = terms;
                        engine.ask_fonts(&id, cx);
                    }
                    // The end of a map's translation is still working something out.
                    Err(why) if is_busy(&why) => {
                        return engine.soon(id, visit, cx, Self::read_lines);
                    }
                    Err(error) => {
                        log::warn!("the lines of job {id}: {error}");
                        lines.now().problem = Some(error.into());
                    }
                }
                engine.show_translating(cx);
            },
        );
    }

    /// Nobody goes over them any more: what was changed counts now for what is said of the job.
    pub(super) fn end_review(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.translating.notes(id).lines.take().is_some() {
            self.close_map(id, cx);
            self.read_finished(id, cx);
        }
    }

    /// Does something with them that has to be waited for.
    fn change_lines<Done: Send + 'static>(
        &mut self,
        id: &str,
        busy: Busy,
        call: impl AsyncFnOnce(Bench, String) -> Result<Done, String> + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Lines, Done) + 'static,
    ) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        let visit = lines.visit;
        let review = lines.now();
        (review.busy, review.problem, review.receipt) = (Some(busy), None, None);
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || call(bench, asked).await,
            cx,
            move |engine, done, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                let before = lines.shown.revision;
                match done {
                    Ok(done) => then(lines, done),
                    Err(error) => {
                        log::warn!("the lines of job {id}: {error}");
                        lines.now().problem = Some(error.into());
                    }
                }
                let review = lines.now();
                (review.busy, review.retranslating) = (None, None);
                if review.revision != before {
                    // Other words may need other letters.
                    engine.ask_fonts(&id, cx);
                }
                engine.show_translating(cx);
            },
        );
    }

    /// Saves them as they are now, or says what speaks against it.
    fn save_lines(&mut self, id: &str, rows: Vec<(RowId, SharedString)>, cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id) else { return };
        lines.now().refused = None;
        let edits = edits(lines, rows);
        let save = async move |bench: Bench, id: String| {
            let preview = bench.review_edit(id.clone(), edits).await?;
            if let Some(change) = preview.changes.iter().find(|change| !is_passing(change)) {
                let issues = change.issues.iter();
                return Ok(Saved::Refused(Refused {
                    id: row_id(&change.id),
                    messages: issues.map(|issue| issue.message.as_str().into()).collect(),
                }));
            }
            let names = preview.changes.iter().map(|change| change.id.clone());
            let names = names.collect();
            commit(&bench, &id, preview, names).await
        };
        self.change_lines(id, Busy::Saving, save, cx, Lines::saved);
    }

    /// Finds out what a tool would do, to be looked at first.
    fn prepare(&mut self, id: &str, tool: Tool, cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id) else { return };
        let of = |rows: Option<Vec<RowId>>| rows.map(|rows| lines.names(&rows));
        let prepared: Prepare = match tool {
            Tool::Replace { find, with, rows } => Prepare::Replace(find, with, of(rows)),
            Tool::Term {
                term: chosen,
                find,
                rows,
            } => {
                let known = lines.terms.iter().find(|known| term(known) == chosen);
                let Some(known) = known.cloned() else { return };
                Prepare::Term(known, find, of(rows))
            }
            Tool::Edit(rows) => Prepare::Edit(edits(lines, rows)),
            Tool::Retranslate(rows) => return self.translate_again(id, &rows, cx),
        };
        let prepare = async move |bench: Bench, id: String| match prepared {
            Prepare::Replace(find, with, rows) => {
                let (find, with) = (find.to_string(), with.to_string());
                bench
                    .review_replace(id, ReviewFilter::All, find, with, rows)
                    .await
            }
            Prepare::Term(term, find, rows) => {
                bench
                    .review_term_replace(id, term, find.to_string(), rows)
                    .await
            }
            Prepare::Edit(edits) => bench.review_edit(id, edits).await,
        };
        self.change_lines(id, Busy::Preparing, prepare, cx, |lines, preview| {
            lines.take_draft(preview, None);
        });
    }

    fn apply_draft(&mut self, id: &str, rows: &[RowId], cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id) else { return };
        let Some(preview) = lines.draft.clone() else {
            return;
        };
        let names = lines.names(rows);
        let save = async move |bench: Bench, id: String| commit(&bench, &id, preview, names).await;
        self.change_lines(id, Busy::Saving, save, cx, Lines::saved);
    }

    /// Asks what it takes to translate these again.
    fn ask_line_price(&mut self, id: &str, rows: Vec<RowId>, cx: &mut Context<Self>) {
        let (Some(bench), Some(job)) = (self.bench(), self.translating.job(id)) else {
            return;
        };
        let model = self.translates_again(job);
        let payer = say::payer(say::provider(&model), &self.translating.ais);
        let Some(lines) = self.lines(id) else { return };
        lines.now().price = Some((rows.clone(), Asked::default()));
        let (visit, names) = (lines.visit, lines.names(&rows));
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || bench.retranslate_quote(asked, names).await,
            cx,
            move |engine, quote, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                let price = lines.shown.price.as_ref();
                // Others were asked for since.
                if price.is_none_or(|(of, _)| *of != rows) {
                    return;
                }
                let asked = match quote {
                    Ok(quote) => {
                        lines.price = say::price(&quote);
                        Asked {
                            cost: Some(say::cost(&quote, payer)),
                            problem: None,
                        }
                    }
                    Err(error) => Asked {
                        cost: None,
                        problem: Some(say::problem(&error)),
                    },
                };
                lines.now().price = Some((rows, asked));
                engine.show_translating(cx);
            },
        );
    }

    fn translate_again(&mut self, id: &str, rows: &[RowId], cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id) else { return };
        let names = lines.names(rows);
        if names.is_empty() {
            return;
        }
        let is_priced = |(of, _): &(Vec<RowId>, Asked)| *of == rows;
        let price = match lines.shown.price.as_ref().is_some_and(is_priced) {
            true => lines.price,
            false => SeenPrice::default(),
        };
        let (visit, count) = (lines.visit, names.len());
        let (tell, mut told) = unbounded_channel();
        let send = async move |bench: Bench, id: String| {
            let tell = move |event| {
                tell.send(event).ok();
            };
            bench.review_retranslate(id, names, price, tell).await
        };
        self.change_lines(id, Busy::Retranslating, send, cx, |lines, preview| {
            lines.control = None;
            let switched = lines.shown.retranslating.as_ref();
            let switched = switched.and_then(|of| of.switched.clone());
            lines.take_draft(preview, switched);
        });
        let Some(lines) = self.lines(id) else { return };
        lines.now().retranslating = Some(Retranslating {
            done: None,
            rows: count,
            began: SystemTime::now(),
            stopping: false,
            switched: None,
        });
        let id = id.to_owned();
        cx.spawn(async move |engine, cx| {
            while let Some(event) = told.recv().await {
                let hear = |engine: &mut Self, cx: &mut Context<Self>| {
                    engine.hear_again(&id, visit, event, cx);
                };
                if engine.update(cx, hear).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn hear_again(
        &mut self,
        id: &str,
        visit: u64,
        event: RetranslateEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(lines) = self.lines_of(id, visit) else {
            return;
        };
        let Some(again) = &mut Arc::make_mut(&mut lines.shown).retranslating else {
            return;
        };
        match event {
            RetranslateEvent::Control { control_id } => {
                let is_stopping = again.stopping;
                lines.control = Some(control_id);
                if is_stopping {
                    self.stop_translating_again(id, cx);
                }
            }
            RetranslateEvent::Progress { done, .. } => again.done = Some(done),
            RetranslateEvent::ModelSwitched(switch) => {
                again.switched = Some(say::model(&switch.to));
            }
        }
        self.stir(cx);
    }

    /// What has come by then stays.
    fn stop_translating_again(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        if let Some(again) = &mut lines.now().retranslating {
            again.stopping = true;
        }
        // It has none before it has begun, and is stopped as soon as it does.
        let Some(control) = lines.control.clone() else {
            return;
        };
        self.work(
            async move || bench.cancel_job(&control),
            cx,
            |_, stopped, _| {
                if let Err(error) = stopped {
                    log::warn!("lines go on being translated again: {error}");
                }
            },
        );
    }
}

/// What a tool needs, in the translator's names.
enum Prepare {
    Replace(SharedString, SharedString, Option<Vec<Name>>),
    Term(ReviewTerm, SharedString, Option<Vec<Name>>),
    Edit(Vec<ManualEdit>),
}

impl Lines {
    fn take_draft(&mut self, preview: ReviewPreview, switched: Option<SharedString>) {
        let preview = joined(self.draft.take(), preview);
        self.now().draft = Some(Arc::new(draft(&preview, switched)));
        self.draft = Some(preview);
    }
}

fn edits(lines: &Lines, rows: Vec<(RowId, SharedString)>) -> Vec<ManualEdit> {
    let edit = |(row, text): (RowId, SharedString)| {
        Some(ManualEdit {
            id: lines.names.get(&row)?.clone(),
            text: text.to_string(),
        })
    };
    rows.into_iter().filter_map(edit).collect()
}
