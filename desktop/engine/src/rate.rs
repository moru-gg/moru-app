//! How much of each pack speaks the player's language. It is counted behind everything else, one pack after the other and the
//! one that is looked at first. Every screen has its number from here, so that they all say the same.

mod screen;

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::Path,
    sync::Arc,
    time::Duration,
};

use gpui::{App, Context};
use moru_core::lock::{self, Lock};
use moru_launcher::{
    By, CancellationToken, Error, Instance, Languages, Launcher, Lines, Offered, Sources, Speech,
};
use moru_pack::data::Numbers;
use moru_rate::data;
use moru_web_client::WebClient;
use tokio::time::sleep;

use crate::{Changed, Engine, shared, workbench::Bench};
pub use screen::rate;

/// How long nothing has to change in a pack for its words to be counted anew: whoever switches one mod off often goes on with
/// the next.
const SETTLED: Duration = Duration::from_millis(600);
/// What moru.gg's best translation of a pack is made of, beside the pack's record.
const OFFER: &str = "offer";

/// The lines of a pack, and how many of them the game shows in the player's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub all: usize,
    pub done: usize,
    /// Of the others, those moru.gg has. None when nobody knows.
    pub free: Option<usize>,
}

impl Tally {
    fn of(speech: &Speech) -> Self {
        let lines = speech.all();
        Self {
            all: lines.all,
            done: lines.there(),
            free: speech.knows_free.then_some(lines.free),
        }
    }

    pub fn left(self) -> usize {
        self.all - self.done
    }

    /// Those nobody has translated, as far as anybody knows.
    pub fn nobodys(self) -> usize {
        self.left() - self.free.unwrap_or_default()
    }

    /// None when there is nothing to read.
    pub fn percent(self) -> Option<u8> {
        moru_launcher::percent(self.done, self.all)
    }

    /// What it would come to with the translation moru.gg has for it. None as long as nobody knows what is in that one.
    pub fn with_offer(self) -> Option<u8> {
        let more = self.free.filter(|free| *free > 0)?;
        moru_launcher::percent(self.done + more, self.all)
    }

    /// Whether that one wouldn't bring a percent more.
    pub fn has_offer(self) -> bool {
        self.free.is_some()
            && self
                .with_offer()
                .is_none_or(|then| self.percent() == Some(then))
    }
}

#[derive(Default)]
pub(crate) struct Rates {
    /// What the numbers are of: the languages, and which mods are left out.
    of: Option<(Languages, BTreeSet<String>)>,
    known: HashMap<String, Known>,
    /// Those whose number is out of date, the most wanted last.
    waiting: Vec<Wanted>,
    now: Option<Now>,
    /// The one whose lines somebody has unfolded, and in which pack.
    open: Option<Unfolded>,
}

/// What is known of one pack.
#[derive(Default)]
struct Known {
    speech: Option<Arc<Speech>>,
    sums: Option<Sums>,
    /// The same as the pack's page has it.
    rate: Option<Arc<data::Rate>>,
    has_failed: bool,
    /// By what it is called on moru.gg.
    offer: Option<(String, Offered)>,
    /// Whether that is still being read.
    reads_offer: bool,
}

/// What a count comes to. Every screen says something of it, each time that anything changes, and a large pack has hundreds of
/// mods to go through for it.
#[derive(Clone, Copy)]
pub(crate) struct Sums {
    pub tally: Tally,
    pub all: Lines,
    pub numbers: Numbers,
}

impl Sums {
    fn of(speech: &Speech) -> Self {
        Self {
            tally: Tally::of(speech),
            all: speech.all(),
            numbers: crate::pack::numbers(speech),
        }
    }
}

#[derive(PartialEq)]
struct Unfolded {
    pack: String,
    of: data::Of,
    lines: data::Lines,
}

struct Wanted {
    id: String,
    /// Something is just being changed in it.
    settles: bool,
}

/// The one that is being counted.
struct Now {
    id: String,
    languages: Languages,
    cancel: CancellationToken,
}

impl Rates {
    /// These as well, after all that are waited for.
    fn want_too(&mut self, ids: Vec<String>) {
        let waiting = &mut self.waiting;
        let new: Vec<_> = ids
            .into_iter()
            .filter(|id| !waiting.iter().any(|wanted| wanted.id == *id))
            .map(|id| Wanted { id, settles: false })
            .collect();
        waiting.splice(..0, new);
    }

    pub(crate) fn forget(&mut self, id: &str) {
        self.known.remove(id);
        self.waiting.retain(|wanted| wanted.id != id);
        if let Some(now) = self.now.as_ref().filter(|now| now.id == id) {
            now.cancel.cancel();
        }
    }
}

/// What translates a pack: who has put which of its files there, and where the answer to each line stands.
pub(crate) fn sources(
    launcher: &Launcher,
    record: &Instance,
    bench: Option<&Bench>,
    skips: BTreeSet<String>,
) -> Sources {
    let mut sources = Sources {
        skips,
        ..Sources::default()
    };
    let shared = shared::files_in(launcher, record);
    if !shared.is_empty() {
        let note = shared::read(launcher, &record.id);
        let home = launcher.home(&record.id).ok();
        let lock = note.zip(home);
        let lock = lock.map(|(note, home)| home.join(name_of_lock(&note.meant.id)));
        sources.locks.extend(lock.map(|lock| (lock, By::Site)));
        let shared = shared.into_iter().map(|file| (file, By::Site));
        sources.placed.extend(shared);
    }
    let folder = launcher.game_folder(record);
    if let Some(put) = bench.and_then(|bench| bench.placed_in(&folder)) {
        let by = if put.is_taken { By::Site } else { By::Here };
        let files = put.files.into_iter().map(|file| (file, by));
        sources.placed.extend(files);
        sources.locks.extend(put.lock.map(|lock| (lock, by)));
    }
    sources
}

/// The lock of a translation that moru.gg calls `id`, beside the pack's record.
fn name_of_lock(id: &str) -> String {
    format!("{OFFER}-{id}.lock")
}

/// What the translation of a pack called `id` on moru.gg says: all of it, where moru.gg has that for 망치.
async fn listed_offer(
    launcher: &Launcher,
    record: &Instance,
    languages: &Languages,
    id: &str,
) -> Option<Offered> {
    let cancel = CancellationToken::new();
    let all = launcher.translations(record, languages, &cancel);
    let all = all
        .await
        .inspect_err(|error| log::info!("no list for {id}: {error}"));
    let choice = all.ok()?.into_iter().find(|choice| choice.id == id)?;
    Some(Offered::Listed(choice))
}

/// The lines moru was asked for when it made that translation, from the last time or from there.
async fn locked_offer(site: &WebClient, home: &Path, id: &str) -> Option<Offered> {
    let path = home.join(name_of_lock(id));
    let kept = fs::read_to_string(&path).ok();
    let is_kept = kept.is_some();
    let text = match kept {
        Some(text) => text,
        None => {
            let read = site.pack_lock(id, &CancellationToken::new()).await;
            let read = read.inspect_err(|error| log::info!("no lock of {id}: {error}"));
            read.ok().flatten()?
        }
    };
    let offered = Offered::Locked {
        lock: Arc::new(Lock::parse(&text).ok()?),
        sum: lock::hash(text.as_bytes()),
    };
    if !is_kept {
        for old in fs::read_dir(home).into_iter().flatten().flatten() {
            let old_name = old.file_name();
            if old_name.to_string_lossy().starts_with(OFFER) {
                fs::remove_file(old.path()).ok();
            }
        }
        // Without it moru.gg is asked again the next time.
        fs::write(&path, text).ok();
    }
    Some(offered)
}

impl Engine {
    /// From what packs are written in into what they are translated into. None where that is the same.
    pub(crate) fn languages(&self, cx: &App) -> Option<Languages> {
        let (from, to) = self.usual_languages(cx);
        (from != to).then_some(Languages { from, to })
    }

    /// What the numbers are of that are there now.
    pub(crate) fn counted_for(&self) -> Option<&Languages> {
        self.rates.of.as_ref().map(|(languages, _)| languages)
    }

    /// Whether it is this language whose lines are counted.
    pub(crate) fn counts_in(&self, language: &str) -> bool {
        self.counted_for()
            .is_some_and(|languages| languages.to == language)
    }

    /// None as long as nobody has counted.
    pub fn tally(&self, id: &str) -> Option<Tally> {
        self.sums(id).map(|sums| sums.tally)
    }

    pub(crate) fn sums(&self, id: &str) -> Option<&Sums> {
        self.rates.known.get(id)?.sums.as_ref()
    }

    /// Whether what is said of it is how it is now.
    pub(crate) fn is_counted(&self, id: &str) -> bool {
        let rates = &self.rates;
        let is_now = rates.now.as_ref().is_some_and(|now| now.id == id);
        !is_now && !rates.waiting.iter().any(|wanted| wanted.id == id)
    }

    /// What moru.gg's best translation of a pack has, once that was read.
    pub(crate) fn known_offer(&self, id: &str) -> Option<&Offered> {
        let (_, offer) = self.rates.known.get(id)?.offer.as_ref()?;
        Some(offer)
    }

    /// Whether Mangchi may show the best translation moru.gg has for a pack already, and nobody can tell yet: that takes
    /// reading it, and counting the pack with it.
    pub(crate) fn weighs_offer(&self, id: &str) -> bool {
        let pack = self.pack(id);
        let has_mangchi = pack.is_some_and(|pack| pack.record.mangchi.is_some());
        let offers = self.translations_offered(id).unwrap_or_default();
        if !has_mangchi || offers.is_empty() {
            return false;
        }
        let reads = self.rates.known.get(id).is_some_and(|of| of.reads_offer);
        let is_told = self.tally(id).is_some_and(|tally| tally.free.is_some());
        reads || !is_told && !self.is_counted(id)
    }

    pub(crate) fn speech_of(&self, id: &str) -> Option<&Arc<Speech>> {
        self.rates.known.get(id)?.speech.as_ref()
    }

    /// Whether this one is being counted, or will be in a moment.
    pub(crate) fn is_counting(&self, id: &str) -> bool {
        let rates = &self.rates;
        rates.now.as_ref().is_some_and(|now| now.id == id)
            || rates.waiting.iter().any(|wanted| wanted.id == id)
    }

    /// Whether nobody could ever count it.
    pub(crate) fn is_uncountable(&self, id: &str) -> bool {
        let known = self.rates.known.get(id);
        known.is_some_and(|known| known.has_failed && known.speech.is_none())
    }

    /// Counts these when nobody waits for another one any more, the last of them first.
    pub(crate) fn count(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.rates.want_too(ids);
        self.count_next(cx);
    }

    /// Somebody looks at this one.
    pub(crate) fn count_first(&mut self, id: &str, cx: &mut Context<Self>) {
        self.want(id, false, cx);
    }

    /// Something in it is another now.
    pub(crate) fn count_soon(&mut self, id: &str, cx: &mut Context<Self>) {
        self.want(id, true, cx);
    }

    fn want(&mut self, id: &str, settles: bool, cx: &mut Context<Self>) {
        let rates = &mut self.rates;
        rates.waiting.retain(|wanted| wanted.id != id);
        // Whatever is being counted is out of date, or can wait. What was read of its mods until now is kept.
        if let Some(now) = rates.now.as_ref().filter(|now| !now.cancel.is_cancelled()) {
            now.cancel.cancel();
            if now.id != id {
                let id = now.id.clone();
                rates.waiting.retain(|wanted| wanted.id != id);
                rates.waiting.push(Wanted { id, settles: false });
            }
        }
        rates.waiting.push(Wanted {
            id: id.to_owned(),
            settles,
        });
        self.count_next(cx);
        cx.emit(Changed::Packs);
    }

    /// Packs are translated into another language now, or other mods are left out. Then every number is another.
    fn count_all(&mut self, of: Option<(Languages, BTreeSet<String>)>, cx: &mut Context<Self>) {
        let rates = &mut self.rates;
        let into =
            |of: &Option<(Languages, _)>| of.as_ref().map(|(languages, _)| languages.clone());
        let is_another = into(&rates.of) != into(&of);
        rates.of = of;
        if let Some(now) = &rates.now {
            now.cancel.cancel();
        }
        let last_first = self.packs().iter().rev();
        let ids: Vec<_> = last_first.map(|pack| pack.id().to_owned()).collect();
        if is_another {
            self.rates.known.clear();
            self.ask_anew(cx);
            for id in &ids {
                let pack = self.pack_mut(id).expect("it is one of them");
                pack.translated = None;
            }
        }
        self.rates.want_too(ids);
        cx.emit(Changed::Packs);
    }

    /// Begins with the next one, unless one is being counted.
    pub(crate) fn count_next(&mut self, cx: &mut Context<Self>) {
        let of = self.languages(cx);
        let of = of.map(|languages| (languages, self.translating.skips()));
        if self.translating.is_settled() && self.rates.of != of {
            self.count_all(of, cx);
        }
        // Only the translator knows what was translated here.
        if self.rates.now.is_some() || !self.translating.is_settled() {
            return;
        }
        let Some(Wanted { id, settles }) = self.rates.waiting.pop() else {
            return;
        };
        let pack = self.pack(&id).filter(|pack| !pack.is_new());
        let of = self.rates.of.clone();
        let (Some(pack), Some((languages, skips))) = (pack, of) else {
            return self.count_next(cx);
        };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let bench = self.bench();
        let known = self.rates.known.get(&id);
        let offer = known.and_then(|known| known.offer.as_ref());
        let offer = offer.map(|(_, offer)| offer.clone());
        let cancel = CancellationToken::new();
        self.rates.now = Some(Now {
            id,
            languages: languages.clone(),
            cancel: cancel.clone(),
        });
        let count = async move || {
            if settles {
                sleep(SETTLED).await;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let sources = Sources {
                offer,
                ..sources(&launcher, &record, bench.as_ref(), skips)
            };
            launcher
                .speech(&record, &languages, &sources, &cancel)
                .await
        };
        self.work(count, cx, Self::has_counted);
    }

    fn has_counted(&mut self, speech: Result<Speech, Error>, cx: &mut Context<Self>) {
        let now = self.rates.now.as_ref();
        let weighs = now.is_some_and(|now| self.weighs_offer(&now.id));
        let Some(Now { id, languages, .. }) = self.rates.now.take() else {
            return;
        };
        let is_wanted = self
            .rates
            .of
            .as_ref()
            .is_some_and(|(of, _)| *of == languages);
        let pack = self.pack(&id).filter(|_| is_wanted);
        if let Some(pack) = pack {
            let runs_mangchi = self.launcher.runs_mangchi(&pack.record.version());
            let known = self.rates.known.entry(id.clone()).or_default();
            match speech {
                Ok(speech) => {
                    let (sums, speech) = (Sums::of(&speech), Arc::new(speech));
                    (known.speech, known.has_failed) = (Some(speech.clone()), false);
                    known.sums = Some(sums);
                    known.rate = Some(Arc::new(screen::shown_of(
                        &speech,
                        &languages,
                        runs_mangchi,
                    )));
                    if let Some(pack) = self.pack_mut(&id) {
                        pack.translated = sums.all.percent();
                    }
                    self.speaks(&id, speech, cx);
                    self.read_lines_again(&id, cx);
                }
                // Whoever broke it off has put it in line again.
                Err(Error::Cancelled) => {}
                Err(error) => {
                    known.has_failed = true;
                    log::info!("how {id} speaks can't be told: {error}");
                }
            }
        }
        cx.emit(Changed::Packs);
        self.count_next(cx);
        // The page where a translation begins says what is offered, too.
        if weighs {
            self.show_translating(cx);
        }
    }

    /// Nothing is offered any more, and the lines that it would have brought are left like all others.
    pub(crate) fn forget_free(&mut self, cx: &mut Context<Self>) {
        let known = self.rates.known.iter_mut();
        let had = known.filter_map(|(id, known)| known.offer.take().map(|_| id.clone()));
        for id in had.collect::<Vec<_>>() {
            self.count_first(&id, cx);
        }
    }

    /// Finds out which lines the best translation has that moru.gg offers for a pack, where it says so.
    pub(crate) fn look_into_offer(&mut self, id: &str, cx: &mut Context<Self>) {
        let best = self.translations_offered(id);
        let Some(best) = best.and_then(|offers| offers.first()) else {
            return;
        };
        let known = self.rates.known.get(id);
        let known = known.and_then(|known| known.offer.as_ref());
        if known.is_some_and(|(id, _)| *id == best.id) {
            return;
        }
        let (Some(pack), Some(languages)) = (self.pack(id), self.languages(cx)) else {
            return;
        };
        let Ok(home) = self.launcher.home(id) else {
            return;
        };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let (site, id, offer) = (self.site.clone(), id.to_owned(), best.id.clone());
        let has_lock = best.has_lock;
        self.rates.known.entry(id.clone()).or_default().reads_offer = true;
        let read = async move || {
            let mut read = listed_offer(&launcher, &record, &languages, &offer).await;
            if read.is_none() && has_lock {
                read = locked_offer(&site, &home, &offer).await;
            }
            (id, offer, read)
        };
        self.work(read, cx, |engine, (id, offer, read), cx| {
            let best = engine.translations_offered(&id);
            let best = best.and_then(|offers| offers.first());
            let is_best = best.is_some_and(|best| best.id == offer);
            // It is gone with its pack, or with the language that was before.
            let Some(known) = engine.rates.known.get_mut(&id) else {
                return;
            };
            known.reads_offer = false;
            match read.filter(|_| is_best) {
                Some(offered) => {
                    known.offer = Some((offer, offered));
                    engine.count_first(&id, cx);
                }
                None => {
                    engine.show_translating(cx);
                    cx.emit(Changed::Packs);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_brings_no_percent_is_in_there_already() {
        let has = |done, free| {
            let tally = Tally {
                all: 57_107,
                done,
                free,
            };
            tally.has_offer()
        };
        assert!(has(57_107, Some(0)) && has(49_211, Some(40)));
        assert!(!has(19_648, Some(33_510)));
        // Nobody knows yet what is in it.
        assert!(!has(49_211, None));
    }
}
