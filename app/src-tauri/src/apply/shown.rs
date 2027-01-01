//! A translation the launcher's mod shows: it stays in its one file with the
//! job, and no file of the game changes. So it comes and goes while the game
//! runs, and a run shows what it has before it is through.
//!
//! One game has a translation in one way only. When the mod comes into it or
//! goes, what is in there goes in the other way ([`Workbench::settle`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use moru_core::glossary::LangPair;
use moru_core::mangchi::{FILE_NAME, Kind, Translation};
use moru_translate::{LaneEvent, LaneFile};

use super::*;

/// The job's note that the mod shows it in its instance.
const SHOWN: &str = "shown";
/// How long whoever reads the file may stand in the way of the next one.
const PATIENCE: [u64; 5] = [20, 60, 150, 300, 600];
/// How long the lines of a run wait for those after them: a game reads all of
/// them again each time.
const TOGETHER: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 120_000 });

#[derive(Serialize, Deserialize)]
struct ShownNote {
    grant: DirectoryGrant,
    shown_ms: u64,
    /// What the job held then; none while its run goes on.
    #[serde(default)]
    stamp: Option<String>,
    #[serde(default)]
    language: Option<String>,
    /// The language the game was in before a translation was shown there.
    /// Whichever takes that one's place has it from then on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turned: Option<options::Edit>,
}

/// The one file of a job that the mod reads.
fn file_of(job: &JobDir) -> PathBuf {
    job.dir.join(FILE_NAME)
}

/// Puts `bytes` in the place of what is there at once: a game may read it at
/// any moment. The same bytes are left alone, or it would read them again.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|there| there == bytes) {
        return Ok(());
    }
    let parent = path.parent().ok_or("Missing job directory.")?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(detail)?;
    file.write_all(bytes).map_err(detail)?;
    file.as_file().sync_all().map_err(detail)?;
    let mut waits = PATIENCE.iter();
    loop {
        match file.persist(path) {
            Ok(_) => return Ok(()),
            // Windows keeps a file somebody has open.
            Err(error) => match waits.next() {
                Some(ms) if error.error.kind() == io::ErrorKind::PermissionDenied => {
                    std::thread::sleep(Duration::from_millis(*ms));
                    file = error.file;
                }
                _ => return Err(detail(error.error)),
            },
        }
    }
}

impl Workbench {
    fn shown_note(&self, job: &JobDir) -> Option<ShownNote> {
        let note = Notes::new(self, job).and_then(|notes| notes.get::<Option<ShownNote>>(SHOWN));
        note.ok().flatten().flatten()
    }

    /// The job's instance is in `grant` now, and in it what the job has put
    /// there in either way.
    pub(crate) fn game_moved(&self, job: &JobDir, grant: &DirectoryGrant) -> Result<(), String> {
        let notes = Notes::new(self, job)?;
        if let Some(mut note) = notes.get::<Option<AppliedNote>>(NOTE)?.flatten() {
            note.grant = grant.clone();
            notes.put(NOTE, Some(&note))?;
        }
        if let Some(mut note) = self.shown_note(job) {
            note.grant = grant.clone();
            notes.put(SHOWN, Some(&note))?;
        }
        Ok(())
    }

    /// Whether the mod shows this job's translation in its instance.
    pub(super) fn is_shown(&self, job: &JobDir) -> bool {
        self.shown_note(job).is_some()
    }

    /// Whether that is all there is of it in a game: what a run that is not
    /// through had so far.
    pub(crate) fn shows_a_part(&self, job: &JobDir) -> bool {
        let note = Notes::new(self, job).and_then(|notes| notes.get::<Option<AppliedNote>>(NOTE));
        let has_files = note.is_ok_and(|note| note.flatten().is_some());
        self.is_shown(job) && !has_files && job.record.state != JobState::Completed
    }

    pub(super) fn shown_view(&self, job: &JobDir) -> Option<Applied> {
        let note = self.shown_note(job)?;
        let moved = note.stamp.is_some() && stamp(job).is_ok_and(|now| now != note.stamp);
        Some(Applied {
            applied_ms: note.shown_ms,
            resource_pack: None,
            enabled: true,
            language: note.language,
            created: 0,
            replaced: 0,
            behind: moved,
            datapack: None,
            by_mod: true,
        })
    }

    /// Has the mod show `bytes` as the job's translation in the game there.
    fn show(
        &self,
        job: &JobDir,
        grant: DirectoryGrant,
        game: &Path,
        bytes: &[u8],
        language: Option<String>,
        stamp: Option<String>,
    ) -> Result<(), String> {
        let (notes, file) = (Notes::new(self, job)?, file_of(job));
        let before = self.shown_note(job);
        replace(&file, bytes)?;
        let was = self.language_in(&grant);
        let mut note = ShownNote {
            turned: self.turned_in(&grant)?,
            grant,
            shown_ms: now_ms(),
            stamp,
            language,
        };
        // Known before it is seen: one nobody knew of would never go again.
        notes.put(SHOWN, Some(&note))?;
        match self.0.shell.show(game, &file, note.language.as_deref()) {
            Ok(false) => Ok(()),
            Ok(true) => {
                let lang = note.language.clone();
                let lang = lang.map(|after| options::Lang { before: was, after });
                note.turned = Some(options::Edit { pack: None, lang });
                notes.put(SHOWN, Some(&note))
            }
            Err(error) => {
                // One that was shown already still is.
                notes.put(SHOWN, before)?;
                Err(error)
            }
        }
    }

    /// What the options of a game say its language is.
    fn language_in(&self, grant: &DirectoryGrant) -> Option<String> {
        let root = open_root(grant).ok()?;
        let text = read_options(&root, game_folder(&root).ok()?)?;
        options::language(&text)
    }

    /// The language a game was in before what is shown there now.
    fn turned_in(&self, grant: &DirectoryGrant) -> Result<Option<options::Edit>, String> {
        let shown = self.all_jobs()?.into_iter();
        let mut notes = shown.filter_map(|job| self.shown_note(&job));
        Ok(notes.find_map(|note| note.turned.filter(|_| note.grant == *grant)))
    }

    /// A game goes back into its language, unless somebody has chosen another
    /// one in it since.
    fn turn_back(&self, grant: &DirectoryGrant, turned: &options::Edit) -> Result<(), String> {
        let Some(lang) = &turned.lang else {
            return Ok(());
        };
        let now = self.language_in(grant);
        if now.is_some() && now != lang.before && now.as_ref() != Some(&lang.after) {
            return Ok(());
        }
        let root = open_root(grant)?;
        let folder = game_folder(&root).map_err(detail)?;
        let game = grant.checked()?.join(folder);
        let before = lang.before.as_deref();
        self.0.shell.language_back(&game, before, &lang.after)?;
        // One that runs writes its options itself; the mod sees to it with the
        // next start.
        if !matches!(game::state(&game), GameState::Closed) {
            return Ok(());
        }
        let path = inside(folder, OPTIONS);
        match at(&root, &path, None, look) {
            Ok(Some(Now::File(_, keep))) => {
                unedit(&root, &path, turned, keep).map_err(|error| format!("{path}: {error}"))
            }
            _ => Ok(()),
        }
    }

    /// The finished translation in `made`, in place of what is shown there.
    pub(super) fn show_finished(
        &self,
        job: &JobDir,
        grant: DirectoryGrant,
        game: &Path,
        made: &Path,
        language: Option<String>,
    ) -> Result<Applied, String> {
        let bytes = fs::read(made).map_err(detail)?;
        let stamp = stamp(job)?;
        self.show(job, grant.clone(), game, &bytes, language, stamp)?;
        self.hide_others(job, &grant)?;
        self.shown_view(job)
            .ok_or_else(|| "The translation is not shown.".into())
    }

    /// The mod shows it no more, and the game goes back into its language
    /// unless another one is shown there. Whether it did. The file stays with
    /// the job.
    pub(crate) fn hide(&self, job: &JobDir) -> Result<bool, String> {
        let Some(note) = self.shown_note(job) else {
            return Ok(false);
        };
        self.0.shell.hide(&file_of(job))?;
        Notes::new(self, job)?.put(SHOWN, None::<ShownNote>)?;
        if let Some(turned) = &note.turned
            && self.turned_in(&note.grant)?.is_none()
        {
            self.turn_back(&note.grant, turned)?;
        }
        Ok(true)
    }

    /// What other jobs show in this instance goes: this one is there now.
    pub(super) fn hide_others(&self, job: &JobDir, grant: &DirectoryGrant) -> Result<(), String> {
        for other in self.all_jobs()? {
            let is_there = || {
                self.shown_note(&other)
                    .is_some_and(|note| note.grant == *grant)
            };
            if other.record.id == job.record.id || !is_there() {
                continue;
            }
            // One that is being worked on stays, below this one, and so does
            // one whose turn is still to come.
            let Ok(_lease) = self.lease(&other.record.id, None) else {
                continue;
            };
            if self.is_to_come(&other) {
                continue;
            }
            self.hide(&other)?;
            self.drop_step(&other, FinishStep::Place)?;
            self.tell_job(&other.record.id);
        }
        Ok(())
    }

    fn all_jobs(&self) -> Result<Vec<JobDir>, String> {
        let entries = fs::read_dir(self.jobs_dir()).map_err(detail)?;
        let ids = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        let ids = ids.filter(|id| safe_id(id));
        Ok(ids.filter_map(|id| self.open_job(&id).ok()).collect())
    }

    /// The folder of the game a job's translation goes into.
    fn game_at(&self, grant: &DirectoryGrant) -> Result<PathBuf, String> {
        let game = game_folder(&open_root(grant)?).map_err(detail)?;
        Ok(grant.checked()?.join(game))
    }

    /// How many of the job's lines nobody sees without the mod, by their kind.
    /// That it cannot be told keeps nothing else back.
    pub(crate) fn only_mod(&self, job: &JobDir) -> BTreeMap<String, usize> {
        let count = || {
            let (record, _originals) = (&job.record, self.lend_originals(job)?);
            let pair = LangPair::new(&record.source, &record.target);
            // What was kept of each mod is as good as reading it again.
            let scan = self.scan_current(job.map_source(None), &pair, None, None, &|_| {})?;
            let scan = scan.ok_or("The scan was stopped.")?;
            let files = scan.files.into_iter().chain(scan.left).collect();
            let root = Path::new(&record.modpack);
            let game = Dir::open(root).and_then(|root| game_folder(&root));
            moru_runtime::only_with_mod(job, files, &root.join(game.map_err(detail)?))
        };
        let kinds = count().unwrap_or_else(|error| {
            moru_core::warn!("{}: what only the mod shows: {error}", job.record.id);
            BTreeMap::new()
        });
        let named = kinds.into_iter().filter_map(|(kind, lines)| {
            let name = serde_json::to_value(kind).ok()?.as_str()?.to_owned();
            Some((name, lines))
        });
        named.collect()
    }

    /// Whether the job goes into the game without anybody closing it: the mod
    /// shows it, and no file that a translation changed has to go back first.
    pub(crate) fn goes_in_at_once(&self, job: &JobDir) -> bool {
        let at_once = || {
            let grant = self.instance_for(job, &Notes::new(self, job)?)?.grant;
            let shows = self.0.shell.shows(&self.game_at(&grant)?);
            Ok::<_, String>(shows && self.applied_in(grant.checked()?)?.is_none())
        };
        at_once().unwrap_or(false)
    }

    /// The mod has come into the game in `folder`, or has gone from it: what
    /// was translated there goes in the other way now, or as soon as the game
    /// is closed. Also to be called before that starts.
    pub async fn settle(&self, folder: PathBuf) -> Result<(), String> {
        let this = self.clone();
        let again = blocking(move || this.wrong_way_in(&folder)).await?;
        for id in again {
            self.place_now(&id).await;
        }
        Ok(())
    }

    /// The finished jobs whose translation has to go into this game the other
    /// way.
    fn wrong_way_in(&self, folder: &Path) -> Result<Vec<String>, String> {
        let folder = canonical_dir(folder)?;
        let mut again = Vec::new();
        for job in self.all_jobs()? {
            let applied = Notes::new(self, &job)?.get::<Option<AppliedNote>>(NOTE);
            let applied = applied.ok().flatten().flatten();
            let shown = self.shown_note(&job);
            let grants = applied.iter().map(|note| &note.grant);
            let Some(grant) = grants.chain(shown.iter().map(|note| &note.grant)).next() else {
                continue;
            };
            // A drive that is away has no game to start either.
            let (Ok(root), Ok(game)) = (grant.checked(), self.game_at(grant)) else {
                continue;
            };
            if root != folder && game != folder {
                continue;
            }
            let shows = self.0.shell.shows(&game);
            let stays = applied.as_ref().is_some_and(|note| note.too_large);
            match (applied.is_some() && !stays, &shown) {
                (true, _) if shows => {}
                (_, Some(note)) if shows => {
                    // The launcher may have been told otherwise since.
                    let language = note.language.as_deref();
                    self.0.shell.show(&game, &file_of(&job), language)?;
                    continue;
                }
                (_, Some(_)) if job.record.state == JobState::Completed => {}
                (_, Some(_)) => {
                    // Only what is finished goes in as files.
                    self.hide(&job)?;
                    continue;
                }
                _ => continue,
            }
            again.push(job.record.id);
        }
        Ok(again)
    }

    /// What it takes to show a run's translation in the game before it is
    /// through; none where the person wants none in there.
    pub(crate) fn so_far<'r>(&'r self, job: &JobDir, files: &'r [LaneFile]) -> Option<SoFar<'r>> {
        let options = &job.record.options;
        if self.is_example(job) || options.map || !(options.apply || self.is_shown(job)) {
            return None;
        }
        let job = self.open_job(&job.record.id).ok()?;
        if self.zip_of(Path::new(&job.record.modpack)).is_some() {
            return None;
        }
        let grant = self
            .instance_for(&job, &Notes::new(self, &job).ok()?)
            .ok()?
            .grant;
        let game = self.game_at(&grant).ok()?;
        let version = options.minecraft_version.as_deref();
        let format = moru_core::output::pack_format_for_minecraft_version(version, u32::MAX);
        let before = fs::read(file_of(&job)).ok();
        Some(SoFar {
            wb: self,
            files,
            grant,
            game,
            language: options::game_language(&job.record.target, format <= 2),
            before: before.and_then(|bytes| Translation::read(&bytes).ok()),
            is_over: AtomicBool::new(false),
            job,
        })
    }
}

/// Shows what a run has: at once when it is through with a kind of text, and
/// every other line before long.
pub(crate) struct SoFar<'r> {
    wb: &'r Workbench,
    job: JobDir,
    files: &'r [LaneFile],
    grant: DirectoryGrant,
    game: PathBuf,
    language: String,
    /// From an earlier run, with what the person corrected in it.
    before: Option<Translation>,
    is_over: AtomicBool,
}

impl SoFar<'_> {
    /// Until the run is over. Several kinds that end together are one time.
    pub(crate) fn keep_showing(&self, news: Receiver<News>) {
        let mut due = Instant::now() + TOGETHER;
        while waits_for(&news, due) {
            while news.try_recv().is_ok() {}
            if self.is_over.load(Ordering::Relaxed) {
                break;
            }
            if let Err(error) = self.show() {
                moru_core::warn!("{}: what it has is not shown: {error}", self.job.record.id);
            }
            due = Instant::now() + TOGETHER;
        }
    }

    /// What the run has now comes with its result.
    pub(crate) fn is_over(&self) {
        self.is_over.store(true, Ordering::Relaxed);
    }

    fn show(&self) -> Result<(), String> {
        // The mod may come and go meanwhile. What went in as files changes
        // only when all is done.
        if !self.wb.goes_in_at_once(&self.job) {
            return Ok(());
        }
        let new = moru_runtime::translation_so_far(&self.job, self.files)?;
        let mut all = self.before.clone().unwrap_or_default();
        all.add(new);
        if !all.fit() {
            return Err("it is too large for the mod".into());
        }
        let (grant, language) = (self.grant.clone(), Some(self.language.clone()));
        let bytes = all.write();
        self.wb
            .show(&self.job, grant, &self.game, &bytes, language, None)?;
        self.wb.placed(&self.job, FILE_NAME);
        Ok(())
    }
}

/// What a run has that no game shows yet.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum News {
    /// A kind of text it is through with.
    Kind,
    /// More lines of one it isn't.
    Lines,
}

/// Until there is something to show: lines wait for more of them until `due`,
/// a kind doesn't. False when the run is over.
fn waits_for(news: &Receiver<News>, due: Instant) -> bool {
    let mut next = news.recv().map_err(RecvTimeoutError::from);
    while next == Ok(News::Lines) {
        next = news.recv_timeout(due.saturating_duration_since(Instant::now()));
    }
    next != Err(RecvTimeoutError::Disconnected)
}

/// The kinds of text a run is not through with, by what it tells.
#[derive(Default)]
pub(crate) struct Kinds(Mutex<HashMap<String, Option<Kind>>>);

impl Kinds {
    pub(crate) fn news(&self, event: &LaneEvent) -> Option<News> {
        let LaneEvent::Progress { file, done, total } = event else {
            return None;
        };
        let mut open = crate::lock(&self.0);
        if done < total {
            if !open.contains_key(file) {
                open.insert(file.clone(), Kind::of_file(file));
            }
            return (*done > 0).then_some(News::Lines);
        }
        let kind = open.remove(file)?;
        let goes_on = open.values().any(|other| *other == kind);
        Some(if goes_on { News::Lines } else { News::Kind })
    }
}
