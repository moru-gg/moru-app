//! Mangchi, the mod that shows the translations. It is in the program itself, so that both always understand each other.
//! No pack gets it before somebody has said so.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::{App, Context, EventEmitter, SharedString};
use moru_frame::{Answer, Offer, is_korean, words as common};
use moru_launcher::{Door, Error, Launcher, Mangchi, Trouble, Version, WithMangchi};
use translator::Workbench;

use crate::{Changed, Engine, words};

/// Its name and what is in it.
const JAR: Option<(&str, &[u8])> = include!(concat!(env!("OUT_DIR"), "/mangchi.rs"));

/// 「0.9.4」. None in a program that was made without it, which then never speaks of it.
pub fn mangchi_inside() -> Option<&'static str> {
    let (name, _) = JAR?;
    let name = name.strip_suffix(".jar").unwrap_or(name);
    Some(name.strip_prefix("mangchi-").unwrap_or(name))
}

/// Lays it down below `root`, from where it gets into the packs. `fonts` are the translator's.
pub(crate) fn lay(root: &Path, fonts: PathBuf) -> Option<Mangchi> {
    let Some((name, content)) = JAR else {
        log::warn!("this program was made without Mangchi, so no pack is offered it");
        return None;
    };
    let jar = root.join("mangchi").join(name);
    if let Err(error) = Mangchi::lay(&jar, content) {
        log::warn!("no pack gets Mangchi: {error}");
        return None;
    }
    Some(Mangchi {
        jar,
        files: None,
        fonts: Some(fonts),
    })
}

/// What is known of what the person wants.
#[derive(Default)]
pub(crate) struct Wish {
    /// Every pack gets it, and nobody is asked.
    for_all: bool,
    /// Packs of which nobody has said it yet, as far as that was looked for.
    open: HashSet<String>,
    /// The start that waits for an answer, until somebody shows the question.
    start: Option<Unanswered>,
}

/// A start with packs of which nobody has said it yet. It goes on with the answer ([`Engine::go_on_starting`]). When this is
/// dropped nothing has been started, and the next start asks again.
pub struct Unanswered {
    pub offer: Offer,
    pub of: StartOf,
}

pub enum StartOf {
    /// The game of this pack.
    Game {
        pack: SharedString,
        door: Door,
        trouble: Option<Trouble>,
    },
    /// The official launcher, with all packs there are. These are the ones it is asked about.
    Official { packs: Vec<String> },
}

/// There is such a start, for whoever can ask ([`Engine::unanswered`]).
#[derive(Clone, Copy, Debug)]
pub struct Asks;

impl EventEmitter<Asks> for Engine {}

/// Whether something that was translated here lies in the files of a pack, where nobody has said yet whether it gets Mangchi. None
/// for every other pack. It is looked up on the disk, as the last answer may only just have been written.
pub(crate) async fn unasked(
    launcher: &Launcher,
    bench: Option<&Workbench>,
    id: &str,
) -> Option<bool> {
    let pack = launcher.instance(id).await.ok()?;
    if launcher.with_mangchi(&pack).await != WithMangchi::Unasked {
        return None;
    }
    let game = launcher.game_folder(&pack);
    Some(bench.is_some_and(|bench| bench.placed_in(&game).is_some()))
}

/// Remembers it for these packs, and does it for those that are whole.
pub(crate) async fn remember(
    launcher: &Launcher,
    ids: &[String],
    answer: Answer,
) -> Result<(), Error> {
    if answer.put && answer.always {
        launcher.put_mangchi_unasked(true).await?;
    }
    launcher.answer_mangchi(ids, answer.put).await
}

impl Engine {
    /// Brings the one of this program into the packs that have one of an earlier moru's, except where a game runs. Nobody is
    /// asked, as they have said yes to it once.
    pub(crate) fn renew_mangchi(&self, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let renew = async move || {
            let mut renewed = Vec::new();
            for (pack, done) in launcher.renew_mangchi().await? {
                match (done, launcher.mangchi_in(&pack).await) {
                    (Ok(()), Some(build)) => log::info!("{}: has Mangchi {build} now", pack.name),
                    (Ok(()), None) => log::info!("{}: has another Mangchi now", pack.name),
                    (Err(error), _) => {
                        log::warn!("{}: its Mangchi stays as it was: {error}", pack.name);
                        continue;
                    }
                }
                renewed.push(pack.id);
            }
            Ok::<_, Error>(renewed)
        };
        self.work(renew, cx, |engine, renewed, cx| match renewed {
            Ok(renewed) => {
                for id in renewed {
                    engine.look_at(&id, cx);
                }
            }
            Err(error) => log::warn!("no pack's Mangchi was brought up to date: {error}"),
        });
    }

    /// Finds out what was said in an earlier moru.
    pub(crate) fn learn_wish(&mut self, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let look = async move || launcher.puts_mangchi_unasked().await;
        self.work(look, cx, |engine, for_all, cx| {
            engine.wish_for_all(for_all, cx)
        });
    }

    fn wish_for_all(&mut self, for_all: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.wish.for_all, for_all) != for_all {
            for changed in [Changed::Links, Changed::Settings, Changed::Work] {
                cx.emit(changed);
            }
        }
    }

    /// Whether every pack gets it without a question. None where there is nothing to choose: in English nobody is asked, though
    /// whoever has said it in Korean can still take it back.
    pub(crate) fn puts_unasked(&self, cx: &App) -> Option<bool> {
        let for_all = self.wish.for_all;
        let is_choice = self.launcher.brings_mangchi() && (is_korean(cx) || for_all);
        is_choice.then_some(for_all)
    }

    /// The packs that have it already keep it.
    pub(crate) fn put_unasked(&mut self, unasked: bool, cx: &mut Context<Self>) {
        self.wish_for_all(unasked, cx);
        let launcher = self.launcher.clone();
        let keep = async move || launcher.put_mangchi_unasked(unasked).await;
        self.work(keep, cx, |engine, kept, cx| {
            if let Err(error) = kept {
                engine.say(words::error(&error, cx), cx);
                engine.learn_wish(cx);
            }
        });
    }

    /// Whether somebody who gets such a pack has to be asked. There is nothing to translate into in English.
    pub(crate) fn asks_mangchi(&self, version: &Version, cx: &App) -> bool {
        is_korean(cx) && !self.wish.for_all && self.launcher.runs_mangchi(version)
    }

    /// Keeps a start back until somebody has said whether the pack gets it. `has_files`: something translated here lies in it.
    pub(crate) fn ask_first(
        &mut self,
        id: String,
        has_files: bool,
        door: Door,
        trouble: Option<Trouble>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut offer) = self.offer_of(&id, cx) else {
            return;
        };
        offer.is_translated |= has_files;
        let of = StartOf::Game {
            pack: id.into(),
            door,
            trouble,
        };
        self.keep_back(Unanswered { offer, of }, cx);
    }

    fn keep_back(&mut self, start: Unanswered, cx: &mut Context<Self>) {
        self.wish.start = Some(start);
        cx.emit(Asks);
    }

    /// Hands all packs to the official launcher once it is said of these whether they get it.
    pub(crate) fn ask_about_all(&mut self, packs: Vec<String>, cx: &mut Context<Self>) {
        let (launcher, bench) = (self.launcher.clone(), self.bench());
        let look = async move || {
            let (mut open, mut has_files) = (Vec::new(), false);
            for id in packs {
                if let Some(files) = unasked(&launcher, bench.as_ref(), &id).await {
                    open.push(id);
                    has_files |= files;
                }
            }
            (open, has_files)
        };
        self.work(look, cx, |engine, (packs, has_files), cx| {
            let offers = packs.iter().filter_map(|id| engine.offer_of(id, cx));
            let offer = offers.reduce(|all, one| Offer {
                is_translated: all.is_translated || one.is_translated,
                ..all
            });
            let Some(mut offer) = offer else {
                return engine.hand_over_all(Vec::new(), None, cx);
            };
            offer.is_translated |= has_files;
            let of = StartOf::Official { packs };
            engine.keep_back(Unanswered { offer, of }, cx);
        });
    }

    /// The start that waits for an answer, for whoever shows the question. While moru has no window it stays here and the next
    /// window asks: without an answer there is no start, least of all one that leaves Mangchi out and says nothing.
    pub fn unanswered(&mut self) -> Option<Unanswered> {
        self.wish.start.take()
    }

    pub fn go_on_starting(&mut self, start: Unanswered, answer: Answer, cx: &mut Context<Self>) {
        self.wish_for_all(self.wish.for_all || answer.put && answer.always, cx);
        match start.of {
            StartOf::Game {
                pack,
                door,
                trouble,
            } => {
                self.offer_no_more(&pack, cx);
                self.launch(&pack, door, trouble, Some(answer), cx);
            }
            StartOf::Official { packs } => {
                for pack in &packs {
                    self.offer_no_more(pack, cx);
                }
                self.hand_over_all(packs, Some(answer), cx);
            }
        }
    }

    fn offer_no_more(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.wish.open.remove(id) {
            cx.emit(Changed::Work);
        }
    }

    /// Offers it for a pack from now on, unless somebody has said something about it already.
    pub(crate) fn offer_mangchi(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        if !self.asks_mangchi(&pack.record.version(), cx) {
            return;
        }
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let look = async move || {
            let is_open = launcher.with_mangchi(&record).await == WithMangchi::Unasked;
            is_open.then_some(record.id)
        };
        self.work(look, cx, |engine, open, cx| {
            if let Some(id) = open {
                engine.wish.open.insert(id);
                cx.emit(Changed::Work);
            }
        });
    }

    /// What there is to say of a pack it is offered for, beside its download.
    pub(crate) fn offers_mangchi(&self, id: &str, cx: &App) -> Option<Offer> {
        let open = self.wish.open.get(id).filter(|_| !self.wish.for_all);
        self.offer_of(open?, cx)
    }

    fn offer_of(&self, id: &str, cx: &App) -> Option<Offer> {
        let pack = self.pack(id)?;
        Some(Offer {
            to: common::KOREAN.say(cx),
            is_translated: pack.note.as_ref().is_some_and(|note| note.is_in),
        })
    }

    pub(crate) fn answer_offer(&mut self, id: String, put: bool, cx: &mut Context<Self>) {
        self.offer_no_more(&id, cx);
        let answer = Answer { put, always: false };
        self.put_mangchi(vec![id], answer, cx, move |engine, cx| {
            let said = if put {
                words::MANGCHI_COMES
            } else {
                words::NO_MANGCHI
            };
            engine.say(said.say(cx), cx);
        });
    }

    /// What was said about a pack that is there now, if anything was.
    pub(crate) fn say_of_mangchi(
        &mut self,
        id: &str,
        answer: Option<Answer>,
        cx: &mut Context<Self>,
    ) {
        if let Some(answer) = answer {
            self.put_mangchi(vec![id.to_owned()], answer, cx, |_, _| {});
        }
    }

    /// Remembers it for these packs, and has what is translated in them follow.
    pub(crate) fn put_mangchi(
        &mut self,
        ids: Vec<String>,
        answer: Answer,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.wish_for_all(self.wish.for_all || answer.put && answer.always, cx);
        let launcher = self.launcher.clone();
        let tell = async move || {
            remember(&launcher, &ids, answer).await?;
            Ok::<_, Error>(ids)
        };
        self.work(tell, cx, |engine, told, cx| match told {
            Ok(ids) => {
                engine.settle(ids, cx);
                then(engine, cx);
            }
            Err(error) => engine.say(words::error(&error, cx), cx),
        });
    }
}
