//! What was thrown away: how it comes back, and how it goes for good.

use std::io::ErrorKind;

use gpui::{Context, SharedString};
use moru_launcher::{Error, Thing, Thrown};
use moru_settings::data;

use super::words;
use crate::{Changed, Engine, words as common};

#[derive(Default)]
pub(crate) struct Trash {
    /// What went last first. None as long as nobody has looked.
    things: Option<Vec<Thrown>>,
    /// The same for translations, which the translator keeps itself.
    jobs: Vec<translator::Thrown>,
    is_emptying: bool,
}

/// By which one of them is known: nobody throws away two things of a pack in the same moment.
fn id_of(thrown: &Thrown) -> String {
    format!("{}-{}", thrown.removed.at, thrown.pack)
}

/// What stands before the id of a translation.
const JOB: &str = "job:";

impl Trash {
    fn shown(&self, engine: &Engine) -> Option<data::Trash> {
        let things = self.things.as_ref()?;
        let now = jiff::Timestamp::now().as_millisecond() as u64;
        // A world may be from a pack that has gone since.
        let called = |id: &str| {
            let here = engine.pack(id).map(|pack| pack.record.name.clone());
            let is_it =
                |thrown: &&Thrown| matches!(thrown.what, Thing::Pack { .. }) && thrown.pack == id;
            let gone = || Some(things.iter().find(is_it)?.removed.name.clone());
            SharedString::from(here.or_else(gone).unwrap_or_else(|| id.to_owned()))
        };
        let ago = |at: u64| (now.saturating_sub(at) / 60_000) as u32;
        let jobs = self.jobs.iter().map(|job| data::Thrown {
            id: format!("{JOB}{}", job.id).into(),
            name: job.name.clone().into(),
            what: data::Thing::Translation {
                by_hand: job.by_hand.unwrap_or_default(),
            },
            bytes: job.bytes,
            ago: ago(job.at_ms),
        });
        let mut shown: Vec<_> = jobs.collect();
        let mut files = (0, 0);
        for thrown in things {
            let what = match thrown.what {
                Thing::Pack { worlds } => data::Thing::Pack { worlds },
                Thing::World => data::Thing::World {
                    pack: called(&thrown.pack),
                    is_pack_here: engine.pack(&thrown.pack).is_some(),
                },
                Thing::Content => {
                    files = (files.0 + 1, files.1 + thrown.bytes);
                    continue;
                }
            };
            shown.push(data::Thrown {
                id: id_of(thrown).into(),
                name: thrown.removed.name.clone().into(),
                what,
                bytes: thrown.bytes,
                ago: ago(thrown.removed.at),
            });
        }
        shown.sort_by_key(|thrown| thrown.ago);
        Some(data::Trash {
            things: shown.into(),
            files,
            is_emptying: self.is_emptying,
        })
    }
}

impl Engine {
    pub(super) fn trash(&self) -> Option<data::Trash> {
        self.trash.shown(self)
    }

    pub(crate) fn look_into_trash(&mut self, cx: &mut Context<Self>) {
        let (launcher, bench) = (self.launcher.clone(), self.bench());
        let look = async move || {
            let jobs = match bench {
                Some(bench) => bench.thrown_jobs().await,
                None => Ok(Vec::new()),
            };
            (launcher.thrown().await, jobs)
        };
        self.work(look, cx, |engine, (things, jobs), cx| {
            match things {
                Ok(things) => engine.trash.things = Some(things),
                Err(error) => log::warn!("what was thrown away can't be read: {error}"),
            }
            match jobs {
                Ok(jobs) => engine.trash.jobs = jobs,
                Err(error) => log::warn!("the deleted translations can't be read: {error}"),
            }
            cx.emit(Changed::Settings);
        });
    }

    /// Something that was thrown away, to where it was.
    pub(super) fn have_back(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(job) = id.strip_prefix(JOB) {
            return self.have_job_back(job, cx);
        }
        let mut things = self.trash.things.iter().flatten();
        let Some(thrown) = things.find(|thrown| id_of(thrown) == id).cloned() else {
            return;
        };
        let launcher = self.launcher.clone();
        let removed = thrown.removed.clone();
        self.work(
            async move || launcher.bring_back(&removed).await,
            cx,
            move |engine, back, cx| {
                let words = match &back {
                    Ok(()) => words::is_back(&thrown.removed.name, cx),
                    Err(Error::File { error, .. }) if error.kind() == ErrorKind::NotFound => {
                        let is_orphan =
                            thrown.what == Thing::World && engine.pack(&thrown.pack).is_none();
                        match is_orphan {
                            true => moru_settings::PACK_FIRST.say(cx),
                            false => words::EXPIRED.say(cx),
                        }
                    }
                    Err(error) => common::error(error, cx),
                };
                engine.say(words, cx);
                if back.is_ok() {
                    // The pack itself, or the one that has its world again.
                    engine.look_at(&thrown.pack, cx);
                }
                engine.look_into_trash(cx);
                engine.count_room(cx);
            },
        );
    }

    /// All of it, for good. Only for whoever has said so after being asked.
    pub(super) fn empty_trash(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.trash.is_emptying, true) {
            return;
        }
        // What a pack's page still offered to bring back isn't there any more.
        self.forget_removed();
        cx.emit(Changed::Settings);
        let (launcher, bench) = (self.launcher.clone(), self.bench());
        let empty = async move || {
            if let Some(bench) = bench
                && let Err(error) = bench.forget_thrown().await
            {
                log::warn!("a deleted translation is still there: {error}");
            }
            launcher.empty_trash().await
        };
        self.work(empty, cx, |engine, emptied, cx| {
            engine.trash.is_emptying = false;
            let words = match emptied {
                Ok(_) => words::EMPTIED.say(cx),
                Err(error) => common::error(&error, cx),
            };
            engine.say(words, cx);
            engine.look_into_trash(cx);
            engine.count_room(cx);
            cx.emit(Changed::Settings);
        });
    }
}
