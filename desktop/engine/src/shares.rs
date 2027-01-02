//! One press for a translation that people have shared: which there are for a pack, getting one in, and out again.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui::{App, Context};
use moru_frame::Seen;
use moru_launcher::{CancellationToken, Error};
use moru_pack::data::{ByName, Gift, Given, Obstacle};

use crate::{
    Changed, Engine, Pack,
    rate::Tally,
    shared::{self, Meant, Note, Offer},
    words,
};

/// How long moru.gg isn't asked again about a pack.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// The same after it didn't answer.
const AGAIN: Duration = Duration::from_secs(30);

/// What is known of the packs, by their ids.
#[derive(Default)]
pub(crate) struct Shares(HashMap<String, Share>);

#[derive(Default)]
struct Share {
    /// The best first. None as long as nobody has answered.
    offers: Option<Vec<Offer>>,
    is_asked: bool,
    /// When there was an answer, or none.
    since: Option<Instant>,
    /// Something is being done to the pack.
    work: Option<Work>,
    /// One has gone in since somebody last came to the pack's page.
    is_new: bool,
    /// There are worlds that were made after it went in and don't have it.
    misses_a_world: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    PutsIn,
    TakesOut,
}

impl Shares {
    /// What was known of a pack the last time. It counts until somebody comes to the pack's page.
    pub(crate) fn recall(&mut self, id: String, offers: Vec<Offer>) {
        self.0.entry(id).or_default().offers.get_or_insert(offers);
    }

    pub(crate) fn is_asked(&self, id: &str) -> bool {
        self.0.get(id).is_some_and(|share| share.is_asked)
    }

    /// Which translations there are has to be asked anew, for another language. What is being done to a pack goes on.
    pub(crate) fn forget_offers(&mut self) {
        for share in self.0.values_mut() {
            (share.offers, share.since, share.is_asked) = (None, None, false);
        }
    }
}

impl Share {
    fn is_fresh(&self) -> bool {
        let lasts = match self.offers {
            Some(_) => FRESH,
            None => AGAIN,
        };
        self.is_asked || self.since.is_some_and(|since| since.elapsed() < lasts)
    }
}

/// So many of so many more can be read, where that is known.
fn more(before: Option<moru_launcher::Lines>, now: Option<moru_launcher::Lines>) -> Option<u32> {
    let more = now?.there().checked_sub(before?.there())?;
    u32::try_from(more).ok().filter(|more| *more > 0)
}

impl Engine {
    /// What moru.gg has for a pack, for its page. None as long as nobody knows, and where there is none.
    pub(crate) fn gift(&self, pack: &Pack, now: Option<moru_launcher::Lines>) -> Option<Gift> {
        let share = self.shares.0.get(pack.id());
        let offers = share.and_then(|share| share.offers.as_deref());
        let offers = offers.unwrap_or_default();
        let given_of = |offer: &Offer| Given {
            by: None,
            version: offer.version.clone().into(),
            fits: offer.fits != Some(false),
            lines: offer.lines.and_then(|lines| u32::try_from(lines).ok()),
            works: None,
            by_mod: self.mod_has(pack.id(), &offer.id),
        };
        let noted = |note: &Note| {
            let offer = offers.iter().find(|offer| offer.id == note.meant.id);
            let mut given = offer.map(given_of).unwrap_or_else(|| Given {
                by: None,
                version: note.meant.version.clone().into(),
                fits: true,
                lines: None,
                works: None,
                by_mod: false,
            });
            given.by = note.meant.by.clone().map(Into::into);
            if note.is_in {
                given.by_mod = note.meant.by_mod;
            }
            given
        };
        if let Some(work) = share.and_then(|share| share.work) {
            let goes_in = work == Work::PutsIn;
            // Before the first one has a note it is the best there is.
            let given = pack.note.as_ref().map(noted);
            let given = given.or_else(|| offers.first().filter(|_| goes_in).map(given_of));
            return Some(Gift::Working { goes_in, given });
        }
        match &pack.note {
            Some(note) if note.is_in => {
                let lines = more(note.before, now);
                Some(Gift::In {
                    given: noted(note),
                    is_new: share.is_some_and(|share| share.is_new),
                    // The count of before is still there as long as nobody has counted again.
                    before: lines.and_then(|_| note.before?.percent()),
                    after: lines.and_then(|_| now?.percent()),
                    lines,
                })
            }
            Some(note) if note.trouble.is_some() => Some(Gift::Failed {
                given: noted(note),
                why: note.obstacle.map(|obstacle| match obstacle {
                    shared::Obstacle::Game => Obstacle::Game,
                    shared::Obstacle::Network => Obstacle::Network,
                    shared::Obstacle::Disk => Obstacle::Disk,
                }),
            }),
            // Where all of it, or nearly, is in there already it doesn't matter who put it there.
            _ if self.tally(pack.id()).is_some_and(Tally::has_offer) => None,
            // Or it may be.
            _ if self.weighs_offer(pack.id()) => None,
            _ => offers.first().map(|best| Gift::Offered(given_of(best))),
        }
    }

    /// Somebody comes to the page of a pack: what was new the last time isn't any more.
    pub(crate) fn has_seen_shared(&mut self, id: &str) {
        if let Some(share) = self.shares.0.get_mut(id) {
            share.is_new = false;
        }
    }

    /// Those there are to choose from, the best first.
    pub(crate) fn translations_offered(&self, id: &str) -> Option<&[Offer]> {
        self.shares.0.get(id)?.offers.as_deref()
    }

    /// Whether moru.gg may be asked about a pack without anybody having said so.
    pub(crate) fn is_on_a_site(&self, id: &str) -> bool {
        let pack = self.pack(id);
        pack.is_some_and(|pack| shared::question(&pack.record, "").is_some())
    }

    /// Whether moru.gg has been asked about a pack in vain.
    pub(crate) fn asked_in_vain(&self, id: &str) -> bool {
        let share = self.shares.0.get(id);
        share.is_some_and(|share| share.offers.is_none() && share.since.is_some())
    }

    /// Asks moru.gg which there are for a pack, unless that is known or the pack is somebody's own.
    pub(crate) fn find_shared(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ask_moru(id, false, cx);
    }

    /// The same for a pack of one's own, by its name, because somebody has pressed for that.
    pub(crate) fn find_shared_by_name(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ask_moru(id, true, cx);
        cx.emit(Changed::Page);
    }

    /// What has come of that. None for a pack that isn't asked about by its name.
    pub(crate) fn asked_by_name(&self, id: &str, cx: &App) -> Option<ByName> {
        self.languages(cx)?;
        self.came_of_asking(id)
    }

    /// The same for the language that all packs are counted in.
    pub(crate) fn came_of_asking(&self, id: &str) -> Option<ByName> {
        if self.is_on_a_site(id) {
            return None;
        }
        let share = self.shares.0.get(id);
        Some(match share {
            Some(share) if share.is_asked || self.weighs_offer(id) => ByName::Asking,
            Some(share) if share.offers.is_some() => ByName::Nothing,
            Some(share) if share.since.is_some() => ByName::Unanswered,
            _ => ByName::Unasked,
        })
    }

    fn ask_moru(&mut self, id: &str, by_name: bool, cx: &mut Context<Self>) {
        // Whoever presses for it is answered in any case.
        let is_wanted = move |engine: &Self| by_name || engine.translating.finds_shared();
        let Some(languages) = self.languages(cx).filter(|_| is_wanted(self)) else {
            return;
        };
        let Some(pack) = self.pack(id).filter(|pack| !pack.is_new()) else {
            return;
        };
        let question = match by_name {
            true => Some(shared::by_name(&pack.record, &languages.to)),
            false => shared::question(&pack.record, &languages.to),
        };
        let Some(question) = question else {
            return;
        };
        let record = pack.record.clone();
        let share = self.shares.0.entry(id.to_owned()).or_default();
        // Whoever presses once more wants to know it now.
        if share.is_asked || !by_name && share.is_fresh() {
            return;
        }
        share.is_asked = true;
        let site = self.site.clone();
        let ask = async move || {
            let cancel = CancellationToken::new();
            let found = shared::offers(&site, &question, &record, &cancel).await;
            (record.id, languages, found)
        };
        self.work(ask, cx, move |engine, (id, languages, found), cx| {
            // Somebody has chosen another language in the meantime, and for that one it is asked anew.
            let is_another = engine.languages(cx).is_none_or(|now| now != languages);
            if is_another || !is_wanted(engine) {
                return;
            }
            let share = engine.shares.0.entry(id.clone()).or_default();
            share.is_asked = false;
            share.since = Some(Instant::now());
            match found {
                Ok(offers) => share.offers = Some(offers),
                Err(error) => log::info!("nobody says which translations {id} has: {error}"),
            }
            engine.look_into_offer(&id, cx);
            engine.show_translating(cx);
            cx.emit(Changed::Packs);
            cx.emit(Changed::Page);
        });
    }

    /// Puts one of them in, the best one if none is named.
    pub(crate) fn apply_shared(&mut self, id: &str, choice: Option<&str>, cx: &mut Context<Self>) {
        let Some(languages) = self.languages(cx) else {
            return;
        };
        let offers = self.translations_offered(id).unwrap_or_default();
        let offer = match choice {
            Some(choice) => offers.iter().find(|offer| offer.id == choice),
            None => offers.first(),
        };
        // After one didn't work, that one is meant.
        let noted = self.pack(id).and_then(|pack| pack.note.as_ref());
        let noted = noted.filter(|note| choice.is_none() && !note.is_in);
        let meant = noted.map(|note| note.meant.clone());
        if let Some(mut meant) = meant.or_else(|| offer.map(|offer| offer.meant(&languages.to))) {
            meant.by_mod = self.mod_has(id, &meant.id);
            self.put_shared(id, meant, cx);
        }
    }

    /// Puts the one that is in there in again, for the worlds that were made since.
    pub(crate) fn put_into_worlds(&mut self, id: &str, cx: &mut Context<Self>) {
        let note = self.pack(id).and_then(|pack| pack.note.as_ref());
        if let Some(note) = note.filter(|note| note.is_in) {
            let meant = note.meant.clone();
            self.put_shared(id, meant, cx);
        }
    }

    /// Whether there are worlds that the translation of a pack has to go into once more.
    pub(crate) fn misses_a_world(&self, id: &str) -> bool {
        let share = self.shares.0.get(id);
        share.is_some_and(|share| share.misses_a_world)
    }

    pub(crate) fn look_for_worlds(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_in = |pack: &Pack| pack.note.as_ref().is_some_and(|note| note.is_in);
        let Some(pack) = self.pack(id).filter(|pack| is_in(pack)) else {
            return;
        };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let look = async move || {
            let misses = shared::misses_a_world(&launcher, &record);
            (record.id, misses)
        };
        self.work(look, cx, |engine, (id, misses), cx| {
            let share = engine.shares.0.entry(id).or_default();
            if std::mem::replace(&mut share.misses_a_world, misses) != misses {
                cx.emit(Changed::Page);
            }
        });
    }

    /// Puts this one in, in place of the one that is there.
    pub(crate) fn put_shared(&mut self, id: &str, meant: Meant, cx: &mut Context<Self>) {
        if !self.begins(id, Work::PutsIn, meant.by_mod, cx) {
            return;
        }
        let (launcher, site, id) = (self.launcher.clone(), self.site.clone(), id.to_owned());
        let bench = self.bench();
        let put = async move || {
            let cancel = CancellationToken::new();
            let put = async {
                shared::take_out(&launcher, bench.as_ref(), &id).await?;
                shared::write(&launcher, &id, &Note::wanted(meant))?;
                shared::put_in(&launcher, &site, &id, &cancel).await
            };
            let put = put.await;
            (id, put)
        };
        self.work(put, cx, Self::has_worked);
    }

    /// Everything in the pack is as it was before.
    pub(crate) fn undo_shared(&mut self, id: &str, cx: &mut Context<Self>) {
        let note = self.pack(id).and_then(|pack| pack.note.as_ref());
        let shown = note.filter(|note| note.is_in && note.meant.by_mod);
        let shown_in = shown.map(|note| note.meant.language.clone());
        if !self.begins(id, Work::TakesOut, shown_in.is_some(), cx) {
            return;
        }
        let (launcher, bench, id) = (self.launcher.clone(), self.bench(), id.to_owned());
        let undo = async move || {
            let undone = shared::undo(&launcher, bench.as_ref(), &id).await;
            (id, undone)
        };
        self.work(undo, cx, move |engine, (id, undone), cx| {
            if let (Some(language), Ok(())) = (shown_in, &undone) {
                let words = match engine.when_seen(&id, &language, false) {
                    Seen::AtOnce => words::TAKEN_OUT_AT_ONCE,
                    _ => words::TAKEN_OUT,
                };
                engine.say(words.say(cx), cx);
            }
            engine.has_worked((id, undone), cx);
        });
    }

    /// Files of a game that runs can't be changed. What the mod shows can.
    fn begins(&mut self, id: &str, work: Work, by_mod: bool, cx: &mut Context<Self>) -> bool {
        let Some(pack) = self.pack(id) else {
            return false;
        };
        if pack.phase.is_on() && !(by_mod && self.is_only_by_mod(id)) {
            let folder = self.launcher.game_folder(&pack.record);
            self.say(words::why(&Error::Running { folder }, cx), cx);
            return false;
        }
        let share = self.shares.0.entry(id.to_owned()).or_default();
        if share.work.is_some() {
            return false;
        }
        share.work = Some(work);
        cx.emit(Changed::Packs);
        cx.emit(Changed::Page);
        true
    }

    /// Whether a translation from moru.gg goes into the pack just now, or comes out.
    pub(crate) fn changes_files(&self, id: &str) -> bool {
        let share = self.shares.0.get(id);
        share.is_some_and(|share| share.work.is_some())
    }

    /// Whether nothing of what is in the pack from moru.gg is in its files.
    fn is_only_by_mod(&self, id: &str) -> bool {
        let note = self.pack(id).and_then(|pack| pack.note.as_ref());
        note.is_none_or(|note| !note.is_in || note.meant.by_mod)
    }

    fn has_worked(&mut self, (id, done): (String, Result<(), Error>), cx: &mut Context<Self>) {
        if let Err(error) = done {
            self.say(words::error(&error, cx), cx);
        }
        self.look_at_then(&id, cx, |engine, id, cx| {
            let is_in = engine
                .pack(id)
                .and_then(|pack| pack.note.as_ref())
                .is_some_and(|note| note.is_in);
            if let Some(share) = engine.shares.0.get_mut(id) {
                share.work = None;
                share.is_new = is_in;
                share.misses_a_world = false;
            }
            engine.listen(id, cx);
            cx.emit(Changed::Packs);
            cx.emit(Changed::Page);
        });
    }
}
