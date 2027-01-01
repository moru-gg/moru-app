//! A translation that is through: where it went, what came of it, and what can still be done with it.

use std::{collections::HashMap, path::Path};

use gpui::{Context, SharedString};
use moru_frame::Seen;
use moru_launcher::Door;
use moru_runtime::ExportKind;
use moru_translate::{
    EntryStatus, Preset, ReviewDepth, Stats, TextKind,
    elsewhere::Lines,
    review::{PreviewChange, ReviewFilter, ReviewRow, RowId},
};
use moru_workbench::{
    data::{
        self, Applied, Asked, Behind, Brings, Follow, Left, Quality, Rereading, Retry, Sampled,
        Shown, UnreadPictures,
    },
    kept_files, reason,
};
use tokio::sync::mpsc::unbounded_channel;
use translator::{
    AiConnection, Basis, Datapack, FinishStep, Job, Order, Quote, RetranslateEvent, SeenPrice,
    StepView, UndoOutcome, WayLeft,
};

use super::{
    Bench, Notes, looks, maps, say,
    working::{self, Around},
};
use crate::{Engine, pack::language_name, words};

/// Of how many pictures the first that can be drawn is shown.
const PICTURES: usize = 3;

/// What was read of it since it is through.
#[derive(Default)]
pub(super) struct Finished {
    /// Goes up whenever it is read: what an earlier reading says doesn't count any more.
    reading: u64,
    read: Read,
    prices: Prices,
    /// Whose translation it is based on.
    basis: Option<Basis>,
    /// Lines that are translated once more by now, and of how many.
    retrying: Option<(usize, Option<usize>)>,
    fixed: Option<usize>,
    /// Files of the game that were changed after it went in, and that were left alone when it was taken out.
    kept: usize,
}

#[derive(Default)]
struct Read {
    /// Whether its data pack goes into each world by hand. None as long as it isn't in the game.
    applied: Option<bool>,
    is_by_mod: bool,
    is_behind: bool,
    /// The lines that stayed as they were.
    left: Vec<RowId>,
    /// The same by their files.
    left_in: Vec<Left>,
    samples: Vec<Sampled>,
    files: Vec<(SharedString, bool)>,
}

/// What it would take to do more about it.
#[derive(Default)]
struct Prices {
    review: Option<Priced>,
    retry: Option<Priced>,
    pictures: Option<Priced>,
    /// What a map still lacks before it can come out in each way.
    ways: Vec<WayLeft>,
    picture: Option<Shown>,
}

type Priced = Result<Quote, data::Problem>;

impl Finished {
    pub(super) fn is_retrying(&self) -> bool {
        self.retrying.is_some()
    }

    pub(super) fn ways_left(&self) -> &[WayLeft] {
        &self.prices.ways
    }
}

/// How much of its pack it is, where that isn't about all of it. A map has no other translation that would have the rest.
fn brings(job: &Job) -> Option<Brings> {
    let (after, quality) = (job.after.as_ref()?, job.quality.as_ref()?);
    let Lines { all, on_site } = after.elsewhere;
    let failed = quality.kept_source;
    let lines = quality.rows.saturating_sub(failed);
    let whole = lines + failed + all + job.left_out.lines;
    let percent = 100. * lines as f64 / whole.max(1) as f64;
    (!job.is_map && percent < Stats::WHOLE).then(|| Brings {
        lines,
        is_supplement: percent < Stats::SUPPLEMENT,
        on_site,
        elsewhere: all - on_site,
        left_out: job.left_out.lines,
        failed,
    })
}

/// What is agreed to by pressing the button a price stands on.
fn order(quote: &Quote) -> Order {
    Order {
        price: say::price(quote),
        ..Order::default()
    }
}

/// How many lines nobody read over. None for one from before that was kept.
fn unread(job: &Job) -> Option<usize> {
    if job.taken.is_some() || job.is_mock {
        return Some(0);
    }
    let quality = job.quality.as_ref()?;
    Some(match job.crew.depth {
        ReviewDepth::Full => quality.unread,
        _ => {
            let seen = quality.kept_source + quality.read;
            quality.rows.saturating_sub(seen)
        }
    })
}

/// How thoroughly it was gone over. Where one model does everything, two of the ways are the same, and nobody knows which it was.
fn care(job: &Job, ais: &[AiConnection]) -> Option<Preset> {
    let crew = &job.crew;
    match crew.depth {
        ReviewDepth::Off => None,
        ReviewDepth::Flagged => Some(Preset::Quick),
        ReviewDepth::Full if crew.translate != crew.review => Some(Preset::Balanced),
        ReviewDepth::Full => {
            let ai = say::provider(&crew.translate);
            let found = ais.iter().find(|found| found.provider == ai);
            let pair = found.and_then(|found| found.models.as_ref())?;
            (pair.strong == crew.translate && pair.fast != pair.strong).then_some(Preset::Best)
        }
    }
}

/// Lines somebody sees in the language now and didn't before. What only the mod can show nobody sees without it.
fn gained(translated: usize, only_mod: usize, by_mod: bool) -> usize {
    translated.saturating_sub(if by_mod { 0 } else { only_mod })
}

/// Its reviewers were kept from some of it, and only that is left for them.
fn reads_rest(job: &Job) -> bool {
    let quality = job.quality.as_ref();
    job.crew.depth == ReviewDepth::Full && quality.is_some_and(|quality| quality.unread > 0)
}

/// What only waits for its turn is on its way. What waits for something still does while it is tried once more.
fn follow(step: Option<&StepView>) -> Follow {
    let Some(step) = step else { return Follow::Off };
    match (step.state, step.hold) {
        ("waiting" | "doing", Some(hold)) => Follow::Waiting {
            hold: say::hold(hold),
        },
        ("waiting" | "doing", None) => Follow::Doing,
        ("done", _) => Follow::Done,
        ("failed", _) => Follow::Failed {
            problem: say::problem(step.error.as_deref().unwrap_or_default()),
        },
        _ => Follow::Off,
    }
}

fn left_in(rows: &[ReviewRow]) -> Vec<Left> {
    let mut left: Vec<Left> = Vec::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    for row in rows {
        let at = *known.entry(&row.id.file).or_insert_with(|| {
            left.push(Left {
                file: row.id.file.as_str().into(),
                lines: 0,
                reason: reason(row.errors.iter().map(String::as_str)),
            });
            left.len() - 1
        });
        left[at].lines += 1;
    }
    left
}

/// The picture a line stands on: its key is `<picture>.<number>_text`.
pub(super) fn picture_of(id: &RowId) -> Option<&str> {
    if TextKind::of(&id.file) != TextKind::Pictures {
        return None;
    }
    let (picture, number) = id.key.strip_suffix("_text")?.rsplit_once('.')?;
    let is_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    (is_number && !picture.is_empty()).then_some(picture)
}

/// What is quickly known of it.
async fn read(bench: &Bench, job: &Job) -> Read {
    let id = || job.id.clone();
    let applied = bench.apply_state(id()).await.ok();
    let applied = applied.and_then(|state| state.applied);
    let left = bench.review_rows(id(), ReviewFilter::Failed).await;
    let left = left.unwrap_or_default();
    let samples = bench.job_samples(id()).await.unwrap_or_default();
    let is_file = job.instance.as_ref().is_some_and(|of| of.zip.is_some());
    let mut files = Vec::new();
    if is_file && !job.is_map {
        let made = bench.export_manifest(id()).await.ok().flatten();
        let kinds = made.iter().flat_map(|made| &made.kinds);
        files = kinds
            .filter_map(|(path, kind)| {
                let goes_into_folder = match kind {
                    ExportKind::ResourcePack => false,
                    ExportKind::Overrides => true,
                    _ => return None,
                };
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                Some((SharedString::from(name), goes_into_folder))
            })
            .collect();
        files.sort_by_key(|(_, goes_into_folder)| *goes_into_folder);
    }
    Read {
        is_behind: applied.as_ref().is_some_and(|applied| applied.behind),
        is_by_mod: applied.as_ref().is_some_and(|applied| applied.by_mod),
        applied: applied.map(|applied| matches!(applied.datapack, Some(Datapack::Manual))),
        left_in: left_in(&left),
        left: left.into_iter().map(|row| row.id).collect(),
        samples: samples
            .into_iter()
            .map(|sample| Sampled {
                kind: say::kind(sample.kind),
                file: sample.file.into(),
                source: sample.source.into(),
                text: sample.text.into(),
            })
            .collect(),
        files,
    }
}

/// What takes longer to find out. The translator does one thing at a time with a job.
async fn price(bench: &Bench, job: &Job, left: Vec<RowId>, pictures: &Path) -> Prices {
    let id = || job.id.clone();
    let priced = |quote: Result<Quote, String>| quote.map_err(|error| say::problem(&error));
    let is_ours = job.taken.is_none() && !job.is_mock;
    let mut prices = Prices::default();
    if unread(job) != Some(0) {
        let quote = bench.job_quote(id(), None, !reads_rest(job)).await;
        prices.review = Some(priced(quote));
    }
    if !left.is_empty() && job.taken.is_none() {
        let quote = bench.retranslate_quote(id(), left).await;
        prices.retry = Some(priced(quote));
    }
    if job.pictures_unread > 0 && is_ours {
        prices.pictures = Some(priced(bench.job_quote(id(), None, false).await));
    }
    if job.is_map && is_ours {
        prices.ways = bench.map_ways_left(id()).await.unwrap_or_else(|error| {
            log::info!("job {}: {error}", job.id);
            Vec::new()
        });
    }
    prices.picture = picture(bench, job, pictures).await;
    prices
}

/// The first picture that says something else now.
async fn picture(bench: &Bench, job: &Job, folder: &Path) -> Option<Shown> {
    job.after.as_ref().filter(|after| after.pictures > 0)?;
    let rows = bench.review_rows(job.id.clone(), ReviewFilter::All).await;
    let rows = rows.ok()?;
    let mut tried: Vec<&str> = Vec::new();
    for row in &rows {
        let Some(name) = picture_of(&row.id) else {
            continue;
        };
        let is_translated = row.translated_text.is_some() && row.status != EntryStatus::Failed;
        if !is_translated || tried.contains(&name) {
            continue;
        }
        if tried.len() == PICTURES {
            break;
        }
        tried.push(name);
        let drawn = bench.picture(job.id.clone(), name.to_owned()).await;
        if let Ok(drawn) = drawn
            && drawn.after.is_some()
        {
            return looks::put(folder, drawn).ok();
        }
    }
    None
}

pub(super) fn is_passing(change: &PreviewChange) -> bool {
    !change.issues.iter().any(|issue| issue.blocking)
}

impl Engine {
    pub(super) fn done(&self, job: &Job, around: &Around) -> data::Done {
        let translating = &self.translating;
        let nothing = Notes::default();
        let notes = translating.notes.get(&job.id).unwrap_or(&nothing);
        let Finished { read, prices, .. } = &notes.finished;
        let payer = |model: &str| say::payer(say::provider(model), &translating.ais);
        let asked = |price: &Option<Priced>, model: &str| match price {
            None => Asked::default(),
            Some(Ok(quote)) => Asked {
                cost: Some(say::cost(quote, payer(model))),
                problem: None,
            },
            Some(Err(problem)) => Asked {
                cost: None,
                problem: Some(problem.clone()),
            },
        };
        let after = job.after.as_ref();
        let place = after.map(|after| &after.place);
        let (publication, taken) = (job.publication.as_ref(), job.taken.as_ref());
        let url = publication.map(|publication| &publication.url);
        let translator = &job.crew.translate;
        let place_id = translating.place_at(&job.modpack);
        let pack = self.pack(place_id);
        let unread = unread(job);
        let others = prices.ways.iter().filter(|left| left.blocked.is_none());
        let others = others.map(|left| data::WayLeft {
            way: say::way(left.way),
            lines: left.lines,
            pictures: left.pictures,
            asked: asked(&left.quote.clone().map(Ok), translator),
        });
        let map = job
            .is_map
            .then(|| self.map_done(job, notes, others.collect()));
        let heard = translating.heard.get(&job.id);
        let only_mod = after.and_then(|after| say::only_mod(&after.only_mod));
        let by_mod = match read.applied {
            Some(_) => read.is_by_mod,
            None => around.is_by_mod,
        };
        let of_file = job.instance.as_ref().and_then(|of| of.zip.as_ref());
        let has_name = || job.instance.as_ref().is_some_and(|of| of.name.is_some());
        let account = self.site_account().map(|account| &*account.name);
        // Once it has a page, that says what somebody has written there.
        let basis = notes.finished.basis.as_ref();
        let basis = basis.filter(|basis| publication.is_none() && basis.is_named_by(account));
        data::Done {
            id: job.id.clone().into(),
            pack: self.pack_of(job),
            art: around.art.clone(),
            languages: (language_name(&job.source), language_name(&job.target)),
            map,
            place: follow(place),
            taken_out: job.apply && place.is_some_and(|place| place.state == "off"),
            kept: notes.finished.kept,
            // moru.gg takes a pack as its launcher knows it, and nothing that was made there.
            shares: translating.site.is_some()
                && taken.is_none()
                && !job.is_example
                && !job.is_mock
                && of_file.is_none_or(|of| of.missing_mods == 0),
            share: follow(after.map(|after| &after.share)),
            asks_first: after.is_some_and(|after| after.asks_first),
            brings: brings(job),
            named: job.display_name.is_some() || has_name(),
            account: account.map(|name| name.to_owned().into()),
            joins: self.joins.is_some(),
            always_shares: translating.settings.auto_upload,
            note: basis.map(say::based_on),
            url: url
                .or(taken.map(|taken| &taken.url))
                .map(SharedString::from),
            applied: read.applied.map(|manual_datapack| Applied {
                manual_datapack,
                by_mod: read
                    .is_by_mod
                    .then(|| (around.seen, language_name(&job.target))),
            }),
            gained: job.quality.as_ref().map(|quality| {
                let translated = quality.rows.saturating_sub(quality.kept_source);
                gained(
                    translated,
                    only_mod.as_ref().map_or(0, |only| only.lines),
                    by_mod,
                )
            }),
            rate: heard
                .and_then(|heard| heard.before)
                .zip(around.percent)
                .filter(|(before, now)| before < now),
            minutes: heard
                .map(|heard| f64::from(heard.minutes()))
                .filter(|minutes| *minutes > 0.),
            model: match taken {
                None => say::model(translator),
                Some(_) => SharedString::default(),
            },
            care: care(job, &translating.ais).map(say::preset),
            // Where the mod doesn't run nobody gets them in any way.
            only_mod: only_mod.filter(|_| {
                let runs = |pack: &crate::Pack| self.launcher.runs_mangchi(&pack.record.version());
                !by_mod && pack.is_some_and(runs)
            }),
            taken_from: taken.map(|taken| taken.url.clone().into()),
            pictures: after.map_or(0, |after| after.pictures),
            picture: prices.picture.clone(),
            unread_pictures: prices.pictures.as_ref().map(|priced| UnreadPictures {
                count: job.pictures_unread,
                sees: priced.as_ref().map_or(true, |quote| quote.sees),
                asked: asked(&prices.pictures, translator),
            }),
            files: read.files.clone(),
            behind: self.behind(job),
            quality: job.quality.as_ref().map(|quality| Quality {
                lines: quality.rows,
                reviewed: quality.read,
                corrected: quality.corrected.values().sum(),
                terms: (quality.names > 0).then_some(quality.names),
                left: quality.kept_source,
            }),
            left: read.left_in.clone(),
            samples: read.samples.clone(),
            plan_use: job.plan_use.first().map(|used| {
                let percent = |used: Option<f64>| used.map(|percent| percent as f32);
                (percent(used.session), percent(used.week))
            }),
            older: unread.is_none(),
            unread: unread.unwrap_or_default(),
            review: (unread != Some(0)).then(|| Rereading {
                rest: reads_rest(job),
                asked: asked(&prices.review, &job.crew.review),
            }),
            retry: Retry {
                asked: asked(&prices.retry, translator),
                running: notes.finished.retrying,
                fixed: notes.finished.fixed,
            },
            game: around.game,
            spent: job.usage.cost,
            payer: payer(translator),
            problem: notes.problem_of(job),
        }
    }

    /// Where the translation still is as it was before somebody changed lines.
    fn behind(&self, job: &Job) -> Behind {
        let notes = self.translating.notes.get(&job.id);
        let copy = job.after.as_ref().and_then(|after| after.made.first());
        Behind {
            place: match copy {
                Some(copy) => copy.behind,
                None => notes.is_some_and(|notes| notes.finished.read.is_behind),
            },
            share: job.publication.as_ref().is_some_and(|of| of.changed),
        }
    }

    /// Reads what came of it: first what is there, then what more could be done and for how much.
    pub(super) fn read_finished(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(bench), Some(job)) = (self.bench(), self.translating.job(id).cloned()) else {
            return;
        };
        // What still goes somewhere comes first.
        if !working::is_through(&job) {
            return;
        }
        self.listen(&self.translating.place_of(&job.modpack), cx);
        let finished = &mut self.translating.notes(id).finished;
        finished.reading += 1;
        let (id, reading) = (id.to_owned(), finished.reading);
        self.work(
            async move || {
                let read = read(&bench, &job).await;
                (bench, job, read)
            },
            cx,
            move |engine, (bench, job, read), cx| {
                let finished = &mut engine.translating.notes(&id).finished;
                if finished.reading != reading {
                    return;
                }
                let left = read.left.clone();
                finished.read = read;
                engine.show_translating(cx);
                engine.find_basis(&job, reading, cx);
                // It takes reading the whole pack again, and the scenes of a map would wait for that. Whoever goes
                // over the lines is told when he is through.
                if engine.lines(&id).is_some() {
                    return;
                }
                let pictures = engine.launcher.root().join(looks::SHOWN);
                engine.work(
                    async move || price(&bench, &job, left, &pictures).await,
                    cx,
                    move |engine, prices, cx| {
                        let finished = &mut engine.translating.notes(&id).finished;
                        if finished.reading == reading {
                            finished.prices = prices;
                            engine.show_translating(cx);
                        }
                    },
                );
            },
        );
    }

    /// Asks moru.gg whose translation it is based on, as long as it has no page there that could say so.
    fn find_basis(&mut self, job: &Job, reading: u64, cx: &mut Context<Self>) {
        let is_ours = job.taken.is_none() && !job.is_mock && !job.is_map;
        let Some(bench) = self.bench() else { return };
        if !is_ours || job.publication.is_some() {
            return;
        }
        let (id, asked) = (job.id.clone(), job.id.clone());
        self.work(
            async move || bench.basis_of(asked).await,
            cx,
            move |engine, basis, cx| {
                let finished = &mut engine.translating.notes(&id).finished;
                if finished.reading != reading {
                    return;
                }
                finished.basis = basis.unwrap_or_else(|error| {
                    log::info!("nobody says what {id} is based on: {error}");
                    None
                });
                engine.show_translating(cx);
            },
        );
    }

    /// Starts the game with the translation in it, a world right away.
    pub(super) fn play_translated(&mut self, page: &str, cx: &mut Context<Self>) {
        let map = self.translating.job_at(page).filter(|job| job.is_map);
        let world = map.map(|job| {
            let made = job.after.as_ref().map_or(&[][..], |after| &after.made);
            maps::played(&job.modpack, made)
        });
        match world {
            Some(folder) => self.play_world(&folder, cx),
            None => self.play(page, Door::Title, cx),
        }
    }

    /// Into the game or beside the map, or to moru.gg.
    pub(super) fn take_step(
        &mut self,
        id: &str,
        step: FinishStep,
        is_closed: bool,
        cx: &mut Context<Self>,
    ) {
        if step == FinishStep::Place {
            self.translating.notes(id).finished.kept = 0;
        }
        let take = async move |bench: Bench, id: String| bench.take_step(id, step, is_closed).await;
        self.tell_and_keep(id, take, cx);
    }

    /// To moru.gg, with what its page there is to say.
    pub(super) fn share_with(&mut self, id: &str, note: &str, cx: &mut Context<Self>) {
        let note = note.to_owned();
        let share = async move |bench: Bench, id: String| {
            bench.note_page(id.clone(), note).await?;
            bench.take_step(id, FinishStep::Share, false).await
        };
        self.tell_and_keep(id, share, cx);
    }

    /// It was to be shared, and isn't after all.
    pub(super) fn skip_sharing(&mut self, id: &str, cx: &mut Context<Self>) {
        let skip = async |bench: Bench, id: String| bench.leave_step(id, FinishStep::Share).await;
        self.tell(id, skip, cx, |engine, _, job, cx| {
            engine.follow(job, cx);
            engine.say(say::NOT_SHARED.say(cx), cx);
        });
    }

    /// Takes a translation out of its game, and says so wherever somebody is.
    pub(super) fn take_out(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.translating.job(id).is_some_and(|job| job.is_map) {
            true => self.take_out_of_map(id, cx),
            false => self.undo_placing(id, true, cx),
        }
    }

    /// The same on its own page, which is another one then.
    pub(super) fn take_out_here(&mut self, id: &str, cx: &mut Context<Self>) {
        self.undo_placing(id, false, cx);
    }

    fn undo_placing(&mut self, id: &str, is_elsewhere: bool, cx: &mut Context<Self>) {
        let notes = self.translating.notes(id);
        // Pressed again under the words that ask for it, it says that the game is closed.
        let problem = notes.problem.as_ref();
        let is_closed = problem.is_some_and(|problem| problem.code == "game-unsure");
        let undo = async move |bench: Bench, id: String| {
            // Once it is out nobody knows any more which way it was in.
            let state = bench.apply_state(id.clone()).await?;
            let by_mod = state.applied.is_some_and(|applied| applied.by_mod);
            match bench.undo_apply(id, is_closed).await? {
                UndoOutcome::Undone { kept } => Ok(Some((by_mod, kept))),
                // Whoever asks from elsewhere says so himself.
                UndoOutcome::Running if is_elsewhere => {
                    Err("game-running: The game is running.".to_owned())
                }
                UndoOutcome::Running => Ok(None),
                UndoOutcome::Unknown => {
                    Err("game-unsure: Nothing tells whether the game is closed.".to_owned())
                }
            }
        };
        self.tell(id, undo, cx, move |engine, id, undone, cx| {
            let Some((by_mod, kept)) = undone else {
                return engine.say(say::QUIT_TO_TAKE_OUT.say(cx), cx);
            };
            engine.translating.notes(id).finished.kept = kept;
            let seen = engine
                .translating
                .job(id)
                .map(|job| engine.around(job).seen);
            let words = match by_mod {
                true if seen == Some(Seen::AtOnce) => Some(words::TAKEN_OUT_AT_ONCE.say(cx)),
                true => Some(words::TAKEN_OUT.say(cx)),
                false if !is_elsewhere => None,
                false if kept > 0 => Some(kept_files(kept, cx)),
                false => Some(words::TAKEN_OUT.say(cx)),
            };
            if let Some(words) = words {
                engine.say(words, cx);
            }
            engine.read_finished(id, cx);
        });
    }

    /// What was changed since goes to where the translation went before. To moru.gg only for whoever wants no question about
    /// that; the others are asked where they see what is there.
    pub(super) fn send_fixes(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        let mut behind = self.behind(job);
        behind.share &= self.translating.settings.auto_upload;
        let send = async move |bench: Bench, id: String| {
            let mut job = None;
            for (step, is_behind) in [
                (FinishStep::Place, behind.place),
                (FinishStep::Share, behind.share),
            ] {
                if is_behind {
                    job = Some(bench.take_step(id.clone(), step, false).await?);
                }
            }
            Ok(job)
        };
        self.tell(id, send, cx, |engine, _, job, cx| {
            if let Some(job) = job {
                engine.follow(job, cx);
                engine.say(say::FIXES_SENT.say(cx), cx);
            }
        });
    }

    /// Translates the lines once more that stayed as they were, and has what comes of it go wherever the translation is.
    pub(super) fn retry_left(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(bench), Some(job)) = (self.bench(), self.translating.job(id)) else {
            return;
        };
        let is_copied = job
            .after
            .as_ref()
            .is_some_and(|after| !after.made.is_empty());
        let goes = [
            (FinishStep::Place, job.applied || is_copied),
            (
                FinishStep::Share,
                job.publication.is_some() && self.translating.settings.auto_upload,
            ),
        ];
        let notes = self.translating.notes(id);
        let finished = &mut notes.finished;
        if finished.read.left.is_empty() || finished.retrying.is_some() {
            return;
        }
        // Nothing is sent before its price was seen.
        let Some(Ok(quote)) = &finished.prices.retry else {
            return self.read_finished(id, cx);
        };
        let (price, rows) = (say::price(quote), finished.read.left.clone());
        (finished.retrying, finished.fixed) = (Some((0, None)), None);
        notes.forget_problem();
        let (tell, mut told) = unbounded_channel();
        let of = id.to_owned();
        cx.spawn(async move |engine, cx| {
            while let Some(event) = told.recv().await {
                let RetranslateEvent::Progress { done, total } = event else {
                    continue;
                };
                let go_on = |engine: &mut Self, cx: &mut Context<Self>| {
                    let finished = &mut engine.translating.notes(&of).finished;
                    if finished.retrying.is_some() {
                        finished.retrying = Some((done, Some(total)));
                        engine.stir(cx);
                    }
                };
                if engine.update(cx, go_on).is_err() {
                    break;
                }
            }
        })
        .detach();
        let (id, asked) = (id.to_owned(), id.to_owned());
        let tell = move |event| {
            tell.send(event).ok();
        };
        self.work(
            async move || retry(&bench, &asked, rows, price, tell, goes).await,
            cx,
            move |engine, fixed, cx| {
                let notes = engine.translating.notes(&id);
                notes.finished.retrying = None;
                // They are others than were read for the review.
                notes.lines = None;
                match fixed {
                    Ok(fixed) => notes.finished.fixed = Some(fixed),
                    Err(error) => notes.problem = Some(say::problem(&error)),
                }
                engine.read_finished(&id, cx);
                engine.show_translating(cx);
            },
        );
    }

    /// What pressing the button for something of a price does; without one, that is asked for again.
    fn go_on_for(
        &mut self,
        id: &str,
        price: impl Fn(&Prices) -> &Option<Priced>,
        go_on: impl AsyncFnOnce(Bench, String, Order) -> Result<Job, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        match price(&self.translating.notes(id).finished.prices) {
            Some(Ok(quote)) => {
                let order = order(quote);
                let order = self.taken_up(id, order);
                let go_on = async move |bench: Bench, id: String| go_on(bench, id, order).await;
                self.tell_and_keep(id, go_on, cx);
            }
            _ => self.read_finished(id, cx),
        }
    }

    pub(super) fn review_all(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        let reads_rest = reads_rest(job);
        let review = async move |bench: Bench, id: String, order: Order| match reads_rest {
            true => bench.resume_job(id, order).await,
            false => bench.review_job(id, order).await,
        };
        self.go_on_for(id, |prices| &prices.review, review, cx);
    }

    /// Has an AI that sees go over the pictures nobody could read.
    pub(super) fn read_pictures(&mut self, id: &str, cx: &mut Context<Self>) {
        let read = async |bench: Bench, id: String, order: Order| bench.resume_job(id, order).await;
        self.go_on_for(id, |prices| &prices.pictures, read, cx);
    }

    /// Under this name it is shared.
    pub(super) fn name_job(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let name = name.to_owned();
        let rename = async move |bench: Bench, id: String| bench.rename_job(id, name).await;
        self.tell_and_keep(id, rename, cx);
    }

    pub(super) fn open_site(&mut self, id: &str, cx: &mut Context<Self>) {
        let taken = self.translating.job(id).and_then(|job| job.taken.clone());
        let open = async move |bench: Bench, id: String| match taken {
            Some(taken) => bench.open_existing(taken.pack_id, taken.url).await,
            None => bench.open_pack(id).await,
        };
        self.tell(id, open, cx, |_, _, (), _| {});
    }
}

/// How many of these lines could be fixed.
async fn retry(
    bench: &Bench,
    id: &str,
    rows: Vec<RowId>,
    price: SeenPrice,
    tell: impl Fn(RetranslateEvent) + Send + Sync,
    goes: [(FinishStep, bool); 2],
) -> Result<usize, String> {
    let preview = bench
        .review_retranslate(id.to_owned(), rows, price, tell)
        .await?;
    let passing = preview.changes.iter().filter(|change| is_passing(change));
    let passing: Vec<_> = passing.map(|change| change.id.clone()).collect();
    if passing.is_empty() {
        return Ok(0);
    }
    let fixed = bench.review_commit(id.to_owned(), preview, passing).await?;
    for (step, _) in goes.into_iter().filter(|(_, goes)| *goes) {
        bench.take_step(id.to_owned(), step, false).await?;
    }
    Ok(fixed.rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(file: &str, key: &str, errors: &[&str]) -> ReviewRow {
        ReviewRow {
            id: RowId {
                file: file.into(),
                key: key.into(),
                source_digest: String::new(),
            },
            source_text: "Hello".into(),
            translated_text: None,
            status: EntryStatus::Failed,
            errors: errors.iter().copied().map(String::from).collect(),
            revision: 0,
            reviewed: false,
            changed: false,
            corrected: None,
        }
    }

    #[test]
    fn what_is_left_is_told_by_its_files() {
        let left = left_in(&[
            row("a", "1", &["Model quota exhausted: later"]),
            row("b", "1", &[]),
            row("a", "2", &["translation is empty"]),
        ]);
        let told: Vec<_> = left
            .iter()
            .map(|left| (&*left.file, left.lines, left.reason))
            .collect();
        assert_eq!(
            told,
            [("a", 2, data::Reason::Limit), ("b", 1, data::Reason::Other)]
        );
    }

    #[test]
    fn lines_nobody_sees_without_the_mod_are_not_counted() {
        assert_eq!(gained(8_640, 1_153, false), 7_487);
        assert_eq!(gained(8_640, 1_153, true), 8_640);
        // Lines somebody has thrown out since were counted among them.
        assert_eq!(gained(100, 120, false), 0);
    }

    #[test]
    fn a_line_of_a_picture_knows_its_picture() {
        let of = |file: &str, key: &str| picture_of(&row(file, key, &[]).id).map(str::to_owned);
        let menu = "config/fancymenu/assets/menu.png";
        assert_eq!(of(menu, "ab12.3_text").as_deref(), Some("ab12"));
        assert_eq!(of(menu, "ab12.name_text"), None);
        assert_eq!(of("a!/assets/a/lang/en_us.json", "ab12.3_text"), None);
    }

    #[test]
    fn what_waits_for_nobody_is_on_its_way() {
        let step = |state, hold| StepView {
            state,
            hold,
            at_ms: None,
            since_ms: None,
            error: None,
        };
        assert!(matches!(follow(None), Follow::Off));
        assert!(matches!(
            follow(Some(&step("waiting", None))),
            Follow::Doing
        ));
        for state in ["waiting", "doing"] {
            assert!(matches!(
                follow(Some(&step(state, Some(translator::Hold::Game)))),
                Follow::Waiting {
                    hold: data::Hold::Game
                }
            ));
        }
    }
}
