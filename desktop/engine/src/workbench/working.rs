//! A job that isn't through: what is shown of it, and what somebody does with it.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use gpui::{Context, SharedString};
use moru_frame::Seen;
use moru_translate::{LaneEvent, PauseReason, ReviewDepth, Stage, lane::WorkerStage};
use moru_workbench::data::{
    self, Fresh, Game, LastStep, Need, OtherAi, Pack, Part, PartState, PayerKind, Progress, Remedy,
    Span, Status, StepNow, Stopping, Waiting, Work,
};
use translator::{AfterView, Hold, Job, Now, Order, ProviderPage, RunSays, StepView};

use super::{Bench, ais::is_same, heard::Heard, maps, say};
use crate::{
    Engine,
    pack::{behind, language_name},
    packs::Phase,
};

/// Putting it into the game and sharing it are what is left at the end.
const NEARLY: f32 = 0.97;

pub(super) fn at(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}

/// It is on its way, or will be in a moment. One that waits for something isn't, also while it is tried once more.
fn is_going(step: &StepView) -> bool {
    matches!(step.state, "doing" | "waiting") && step.hold.is_none()
}

/// Translated, and on its way to where it is used. Of one that is only still being shared nobody has to wait for anything.
pub(super) fn is_placing(job: &Job) -> bool {
    let after = job.after.as_ref();
    after.is_some_and(|after| is_going(&after.files) || is_going(&after.place))
}

/// It goes on without anybody saying a word of it: into the game, or once an AI does more again.
pub(super) fn is_lasting(job: &Job) -> bool {
    is_placing(job) || matches!(job.now, Now::Waiting { .. })
}

/// It runs, or will in a moment. The first word of one that has just begun can still be that it is queued, until its AI answers.
pub(super) fn is_at_work(now: &Now) -> bool {
    matches!(now, Now::Running | Now::Queued)
}

pub(super) fn is_done(job: &Job) -> bool {
    matches!(job.now, Now::Done) && !is_placing(job)
}

/// All of it is translated, and goes in by itself once nobody plays any more.
pub(super) fn waits_for_game(job: &Job) -> bool {
    let place = job.after.as_ref().map(|after| &after.place);
    is_done(job)
        && place.is_some_and(|place| {
            matches!(place.state, "doing" | "waiting")
                && matches!(place.hold, Some(Hold::Game | Hold::World))
        })
}

/// Nothing is left of it but what somebody makes of it.
pub(super) fn is_through(job: &Job) -> bool {
    is_done(job) && !waits_for_game(job)
}

pub(super) fn needs_price(job: &Job) -> bool {
    use translator::Need::{Approval, Budget};
    matches!(
        job.now,
        Now::Needs {
            what: Approval | Budget,
            ..
        }
    )
}

pub(super) fn needs_room(job: &Job) -> bool {
    use translator::Need::Disk;
    matches!(job.now, Now::Needs { what: Disk, .. })
}

pub(super) fn way(job: &Job) -> Option<data::MapWay> {
    job.is_map.then(|| say::way(maps::chosen_way(job)))
}

/// The parts it goes through.
pub(super) fn parts(job: &Job, heard: &Heard, says: &RunSays) -> Vec<Part> {
    let begins_pictures = match says {
        RunSays::Lane(LaneEvent::Stage { stage, .. }) => *stage == Stage::Pictures,
        RunSays::Lane(LaneEvent::BatchStarted { stage, .. }) => *stage == WorkerStage::Pictures,
        _ => false,
    };
    parts_with(job, heard.has_pictures() || begins_pictures)
}

fn parts_with(job: &Job, has_pictures: bool) -> Vec<Part> {
    let mut parts = Vec::with_capacity(8);
    // One that is only read over has the others behind it.
    if !job.again {
        if has_pictures {
            parts.push(Part::Pictures);
        }
        parts.extend([Part::Brief, Part::Terms, Part::Translate]);
    }
    if job.crew.depth != ReviewDepth::Off {
        parts.extend([Part::Review, Part::Redo]);
    }
    if job.apply && !job.is_example {
        parts.push(Part::Place);
    }
    if job.auto_publish && !job.is_example {
        parts.push(Part::Share);
    }
    parts
}

fn status(job: &Job) -> Status {
    let is_busy = |job: &Job| {
        let share = job.after.as_ref().map(|after| &after.share);
        is_placing(job) || share.is_some_and(is_going)
    };
    match &job.now {
        Now::Queued => Status::Queued,
        Now::Running => Status::Running,
        Now::Waiting { .. } => Status::Waiting,
        Now::Paused { .. } => Status::Paused,
        Now::Needs { .. } => Status::Needs,
        Now::Stopped => Status::Stopped,
        Now::Done if is_busy(job) => Status::Finishing,
        Now::Done => Status::Done,
    }
}

/// What the page of a translation says of the pack it is for, as that is right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Around {
    pub art: Option<SharedString>,
    /// None for what is no pack that could be started here.
    pub game: Option<Game>,
    /// moru's own mod shows translations in it.
    pub is_by_mod: bool,
    /// When somebody sees in the game what the mod has.
    pub seen: Seen,
    /// How many percent of it are in the language, once that is counted.
    pub percent: Option<u8>,
}

impl Engine {
    pub(super) fn around(&self, job: &Job) -> Around {
        let place = self.translating.place_at(&job.modpack);
        let Some(pack) = self.pack(place) else {
            return Around::default();
        };
        Around {
            art: behind(pack),
            game: Some(match pack.phase {
                Phase::Starting(_) => Game::Starting,
                // Its window is there long before anybody can play.
                Phase::Running { .. } if pack.start.is_some() => Game::Starting,
                Phase::Running { .. } => Game::Running,
                _ => Game::Off,
            }),
            is_by_mod: self.shows_by_mod(place),
            seen: self.when_seen(place, &job.target, !is_through(job)),
            percent: self.percent_in(place, &job.target),
        }
    }

    /// Nobody counts a pack in any other language than the one packs are translated into.
    pub(super) fn percent_in(&self, pack: &str, language: &str) -> Option<u8> {
        let is_known = self.counts_in(language) && self.is_counted(pack);
        self.tally(pack).filter(|_| is_known)?.percent()
    }

    /// What was translated, as somebody knows it here.
    pub(super) fn pack_of(&self, job: &Job) -> Arc<Pack> {
        let place = self.translating.place_of(&job.modpack);
        let instance = job.instance.as_ref();
        let known = self.known_of(&place, None);
        let is_known = self.pack(&place).is_some();
        let said = |text: Option<&String>| text.map(SharedString::from);
        let name = said(job.display_name.as_ref())
            .or_else(|| said(instance.and_then(|of| of.name.as_ref())))
            .filter(|_| !is_known);
        let version = said(instance.and_then(|of| of.version.as_ref()));
        let minecraft = said(instance.and_then(|of| of.minecraft_version.as_ref()));
        let loader = instance.and_then(|of| say::loader(of.loader.as_deref()?));
        let zip = instance.and_then(|of| of.zip);
        Arc::new(Pack {
            name: name.unwrap_or(known.name),
            // The version that was translated; the pack may be another by now.
            version: version.or(known.version),
            minecraft: minecraft.or(known.minecraft),
            loader: loader.or(known.loader),
            path: job.modpack.clone().into(),
            map: job.is_map,
            thing: known.thing,
            missing_mods: zip.map(|zip| zip.missing_mods),
            icon: known.icon,
            launcher: None,
        })
    }

    /// Whether there is no network for what a job asks of its AI. One on this computer needs none.
    pub(super) fn is_cut_off(&self, job: &Job) -> bool {
        self.is_offline() && !say::LOCAL.contains(&say::provider(&job.crew.translate))
    }

    /// A job among all of them.
    pub(super) fn listed(&self, job: &Job) -> data::Job {
        let heard = self.translating.heard.get(&job.id);
        let status = match status(job) {
            // Who is at work already waits for no turn, whatever was read of the job last.
            Status::Queued if heard.is_some_and(|heard| heard.control().is_some()) => {
                Status::Running
            }
            status => status,
        };
        let far = heard.and_then(|heard| heard.progress);
        let after = job.after.as_ref().filter(|_| status == Status::Done);
        let hold = after.and_then(|after| after.place.hold.or(after.share.hold));
        let (need, waits, until) = match &job.now {
            Now::Needs { what, .. } => (Some(say::need(*what).0), None, None),
            Now::Waiting { why, at_ms, .. } => {
                let waits = say::waits(*why, self.is_cut_off(job));
                (None, Some(waits), Some(at(*at_ms)))
            }
            _ => (None, None, None),
        };
        let is_running = status == Status::Running;
        let notes = self.translating.notes.get(&job.id);
        data::Job {
            id: job.id.clone().into(),
            pack: self.pack_of(job),
            place: self.translating.place_of(&job.modpack),
            status,
            progress: match status {
                Status::Done => Some(1.),
                Status::Finishing => Some(far.unwrap_or_default().max(NEARLY)),
                _ => far,
            },
            need,
            waits,
            hold: hold.map(say::hold),
            applied: job.applied,
            shared: job.publication.is_some(),
            left: job
                .quality
                .as_ref()
                .map_or(0, |quality| quality.kept_source),
            way: way(job),
            changed: at(job.updated_ms),
            lines: heard.and_then(|heard| heard.count(Part::Translate)),
            minutes_left: heard
                .filter(|_| is_running)
                .and_then(|heard| heard.minutes_left)
                .map(|left| Span(left, left)),
            until,
            stopping: notes.and_then(|notes| notes.stopping),
            problem: notes.and_then(|notes| notes.problem.clone()),
            signs_in: say::is_account(say::provider(&job.crew.translate)),
            languages: (job.source.clone().into(), job.target.clone().into()),
            extent: self.extent(job),
            headway: self.headway(&job.id),
        }
    }

    pub(super) fn work_on(&self, job: &Job, around: &Around) -> Work {
        let translating = &self.translating;
        let nothing = (Heard::default(), super::Notes::default());
        let heard = translating.heard.get(&job.id).unwrap_or(&nothing.0);
        let notes = translating.notes.get(&job.id).unwrap_or(&nothing.1);
        let listed = self.listed(job);
        let waits_for_game = waits_for_game(job);
        let is_running = listed.status == Status::Running;
        let model = heard.switched.as_ref().unwrap_or(&job.crew.translate);
        let ai = say::provider(model);
        let payer = |ai: &str| say::payer(ai, &translating.ais);
        let mut others: Vec<_> = notes.others.iter().flatten().collect();
        // What costs nothing more comes first.
        others.sort_by_key(|other| {
            let kind = payer(&other.ai.provider).kind;
            matches!(kind, PayerKind::Key | PayerKind::Organization)
        });
        let goes_in = job.apply && !job.is_example;
        Work {
            pack: listed.pack,
            art: around.art.clone(),
            way: listed.way,
            map: self.map_work(job, notes),
            status: match waits_for_game {
                true => Status::Waiting,
                false => listed.status,
            },
            progress: listed.progress.filter(|_| !waits_for_game),
            minutes_left: listed.minutes_left,
            since: heard.since().filter(|_| is_running),
            stopping: notes.stopping,
            parts: self.parts_of(job, heard),
            at: match &job.now {
                Now::Done => Some(Part::Place),
                _ => heard.at.filter(|_| is_running),
            },
            model: say::model(model),
            ai: say::account(ai),
            payer: payer(ai).kind,
            slow: job.slow,
            at_once: heard.at_once.unwrap_or(job.max_concurrent),
            slowed: heard.slowed,
            files: heard.files(),
            live: heard.live.iter().cloned().collect(),
            goes_in,
            by_mod: (goes_in && around.is_by_mod)
                .then(|| (around.seen, language_name(&job.target))),
            ready: heard.shown.map(say::kind),
            game: around.game,
            last: job.after.as_ref().and_then(last_step),
            spent: job.usage.cost.max(heard.spent),
            waiting: match &job.now {
                Now::Waiting {
                    why,
                    at_ms,
                    sure,
                    error,
                } => Some(Waiting {
                    why: say::waits(*why, self.is_cut_off(job)),
                    until: at(*at_ms),
                    sure: *sure,
                    detail: error.clone().unwrap_or_default().into(),
                }),
                _ => None,
            },
            paused_by_limit: matches!(
                &job.now,
                Now::Paused {
                    why: Some(PauseReason::Quota | PauseReason::RateLimit)
                }
            ),
            need: match &job.now {
                Now::Needs { what, error } => {
                    let (what, remedy) = say::need(*what);
                    let is_key = remedy == Remedy::SignIn && !say::is_account(ai);
                    Some(Need {
                        what,
                        remedy: if is_key { Remedy::ChooseAi } else { remedy },
                        detail: error.clone().unwrap_or_default().into(),
                    })
                }
                _ => None,
            },
            cap: job.budget.map(|budget| budget.cap_usd),
            rest: notes.rest.as_ref().map(|rest| Fresh {
                lines: rest.lines,
                cost: say::cost(rest, payer(ai)),
            }),
            extra: notes.rest.as_ref().and_then(|rest| {
                let more = rest.cap_usd? - rest.spent_usd;
                Some(more.max(0.))
            }),
            others: others
                .into_iter()
                .map(|other| OtherAi {
                    id: other.ai.provider.clone().into(),
                    name: say::ai(&other.ai.provider),
                    cost: say::cost(&other.quote, payer(&other.ai.provider)),
                    minutes: say::minutes(other.quote.minutes),
                })
                .collect(),
            disk: notes.disk.clone(),
            sign_in: self.signing_in(ai).filter(|_| needs_sign_in(&job.now)),
            problem: notes.problem_of(job),
        }
    }

    fn parts_of(&self, job: &Job, heard: &Heard) -> Vec<PartState> {
        let is_over = matches!(job.now, Now::Done);
        let mut parts = heard.parts(&parts_with(job, heard.has_pictures()), is_over);
        let shared = job.after.as_ref().map(|after| after.share.state);
        for part in parts.iter_mut().filter(|_| is_over) {
            match part.part {
                Part::Place => part.state = Progress::Doing,
                Part::Share if shared != Some("done") => part.state = Progress::Todo,
                _ => {}
            }
        }
        parts
    }

    /// Asks how much is free where the files of a job go.
    pub(super) fn ask_room(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let id = id.to_owned();
        let ask = async move || bench.free_space();
        self.work(ask, cx, move |engine, room, cx| {
            engine.translating.notes(&id).disk =
                room.map(|(folder, free)| (disk_of(&folder), free));
            engine.show_translating(cx);
        });
    }

    /// Asks what the rest of a job comes to, which has to be on the button that goes on.
    pub(super) fn ask_price(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        self.translating.notes(id).rest = None;
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || bench.job_quote(asked, None, false).await,
            cx,
            move |engine, quote, cx| match quote {
                Ok(quote) => {
                    let notes = engine.translating.notes(&id);
                    (notes.rest, notes.problem) = (Some(quote), None);
                    engine.show_translating(cx);
                }
                // The button asks once more.
                Err(error) => {
                    log::info!("job {id} has no price: {error}");
                    engine.translating.notes(&id).problem = Some(say::problem(&error));
                    engine.show_translating(cx);
                }
            },
        );
    }

    /// Asks who else could go on with a job that stands still.
    pub(super) fn ask_others(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let job = self.translating.job(id);
        if job.is_none_or(|job| job.is_mock || job.taken.is_some()) {
            return;
        }
        // It is only asked once at a time.
        self.translating.notes(id).others = Some(Vec::new());
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || bench.job_ais(asked).await,
            cx,
            move |engine, others, cx| {
                let others = others.unwrap_or_default();
                engine.translating.notes(&id).others = Some(others);
                engine.show_translating(cx);
            },
        );
    }

    pub(super) fn stop_job(&mut self, id: &str, how: Stopping, cx: &mut Context<Self>) {
        let stop = async move |bench: Bench, id: String| match how {
            Stopping::Pause => bench.pause_job(&id),
            Stopping::Cancel => bench.cancel_job(&id),
        };
        self.tell(id, stop, cx, |_, _, (), _| {});
        // Until it has stopped: a request that is out is waited for.
        self.translating.notes(id).stopping = Some(how);
    }

    pub(super) fn go_on_with(&mut self, id: &str, order: Order, cx: &mut Context<Self>) {
        let order = self.taken_up(id, order);
        let go_on = async move |bench: Bench, id: String| bench.resume_job(id, order).await;
        self.tell_and_keep(id, go_on, cx);
    }

    /// What was shown of its price is what is agreed to.
    pub(super) fn resume_job(&mut self, id: &str, cx: &mut Context<Self>) {
        let rest = self.translating.notes(id).rest.as_ref();
        let order = Order {
            price: rest.map(say::price).unwrap_or_default(),
            ..Order::default()
        };
        self.go_on_with(id, order, cx);
    }

    pub(super) fn resume_with(&mut self, id: &str, ai: &str, cx: &mut Context<Self>) {
        let mut others = self.translating.notes(id).others.iter().flatten();
        let Some(other) = others.find(|other| other.ai.provider == ai) else {
            return;
        };
        let order = Order {
            ai: Some(ai.to_owned()),
            price: say::price(&other.quote),
            ..Order::default()
        };
        self.go_on_with(id, order, cx);
    }

    /// Does the one thing that puts right what keeps it.
    pub(super) fn put_right(&mut self, page: &str, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.translating.job(id) else {
            return;
        };
        let Now::Needs { what, .. } = job.now else {
            return self.resume_job(id, cx);
        };
        let ai = say::provider(&job.crew.translate).to_owned();
        match say::need(what).1 {
            // Signed in again, it goes on by itself with the models somebody chose for it.
            Remedy::SignIn => self.sign_in(&ai, false, cx),
            Remedy::TopUp => {
                let Some(page) = billing(&ai) else {
                    return self.resume_job(id, cx);
                };
                let open = async move |bench: Bench, _| bench.open_provider_page(page).await;
                self.tell(id, open, cx, |_, _, (), _| {});
            }
            Remedy::FindFolder | Remedy::FindPack => self.find_folder(id, cx),
            Remedy::CheckAgain if what == translator::Need::Version => self.look_through(page, cx),
            _ => self.resume_job(id, cx),
        }
    }

    pub(super) fn find_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        let find = async |bench: Bench, id: String| bench.relocate_job(id).await;
        self.tell(id, find, cx, |engine, _, found, cx| {
            // What waited for it goes on by itself.
            if let Some(job) = found {
                engine.follow(job, cx);
            }
        });
    }

    /// How many requests a run makes at once from now on.
    pub(super) fn set_at_once(&mut self, id: &str, requests: usize, cx: &mut Context<Self>) {
        let Some(heard) = self.translating.heard.get_mut(id) else {
            return;
        };
        // Only a run that goes on can be told.
        let Some(control) = heard.control().map(str::to_owned) else {
            return;
        };
        let before = heard.at_once.replace(requests);
        let Some(bench) = self.bench() else { return };
        let id = id.to_owned();
        self.work(
            async move || bench.set_job_concurrency(&control, requests),
            cx,
            move |engine, set, cx| {
                if let Err(error) = set {
                    log::warn!("job {id}: {error}");
                    if let Some(heard) = engine.translating.heard.get_mut(&id) {
                        heard.at_once = before;
                    }
                    engine.show_translating(cx);
                }
            },
        );
    }

    pub(super) fn save_log(&mut self, id: &str, cx: &mut Context<Self>) {
        let save = async |bench: Bench, id: String| bench.save_job_log(id).await;
        self.tell(id, save, cx, |engine, _, is_saved, cx| {
            if is_saved {
                engine.say(say::LOG_SAVED.say(cx), cx);
            }
        });
    }
}

/// What is done with it right now, once all of it is translated.
fn last_step(after: &AfterView) -> Option<StepNow> {
    let steps = [
        (LastStep::Files, &after.files),
        (LastStep::Place, &after.place),
        (LastStep::Share, &after.share),
    ];
    steps.into_iter().find_map(|(step, of)| {
        let since = at(of.since_ms?);
        Some(StepNow { step, since })
    })
}

/// 「C:」, where disks go by letters.
fn disk_of(folder: &str) -> Option<SharedString> {
    let (disk, _) = folder.split_at_checked(2)?;
    let is_disk = disk.ends_with(':') && disk.starts_with(|name: char| name.is_ascii_alphabetic());
    is_disk.then(|| disk.to_owned().into())
}

fn needs_sign_in(now: &Now) -> bool {
    let sign_in = translator::Need::SignIn;
    matches!(now, Now::Needs { what, .. } if *what == sign_in)
}

/// Signed in to `ai`, what only waited for that goes on.
pub(super) fn goes_on_with<'a>(ai: &str, jobs: impl Iterator<Item = (&'a str, &'a mut Now)>) {
    goes_on(jobs.map(|(provider, now)| (is_same(provider, ai) && needs_sign_in(now), now)));
}

/// What has waited goes on, now that this is there. It says so itself once its first answer is there, which can take a
/// minute: until then nobody shall read that it still waits.
pub(super) fn goes_on<'a>(jobs: impl Iterator<Item = (bool, &'a mut Now)>) {
    let (waited, others): (Vec<_>, Vec<_>) = jobs.partition(|(waited, _)| *waited);
    let is_next = waited.len() == 1 && !others.iter().any(|(_, now)| is_at_work(now));
    for (_, now) in waited {
        *now = if is_next { Now::Running } else { Now::Queued };
    }
}

/// Where the account behind an AI is topped up, when that is known.
fn billing(ai: &str) -> Option<ProviderPage> {
    Some(match ai {
        // Claude Code only ever lacks credit where Anthropic bills it.
        "anthropic" | say::CLAUDE_CODE => ProviderPage::AnthropicBilling,
        "deepseek" => ProviderPage::DeepseekBilling,
        "google" => ProviderPage::GoogleBilling,
        "groq" => ProviderPage::GroqBilling,
        "huggingface" => ProviderPage::HuggingfaceBilling,
        "openai" => ProviderPage::OpenaiBilling,
        "openrouter" => ProviderPage::OpenrouterBilling,
        "together" => ProviderPage::TogetherBilling,
        "xai" => ProviderPage::XaiBilling,
        "zai" => ProviderPage::ZaiBilling,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::slice;

    use translator::{Hold, Need, WaitsFor};

    use super::*;

    #[test]
    fn only_what_goes_on_right_now_keeps_the_page_of_the_work() {
        let step = |state, hold| StepView {
            state,
            hold,
            at_ms: None,
            since_ms: None,
            error: None,
        };
        assert!(is_going(&step("doing", None)));
        assert!(is_going(&step("waiting", None)));
        // Such a page once said that it was going in, and never came to an end.
        for hold in [Hold::Folder, Hold::Busy, Hold::Game] {
            assert!(!is_going(&step("waiting", Some(hold))));
            assert!(!is_going(&step("doing", Some(hold))));
        }
        assert!(!is_going(&step("failed", None)));
    }

    #[test]
    fn nobody_is_asked_to_sign_in_again_right_after_doing_so() {
        let needs = |what| Now::Needs { what, error: None };
        let after = |jobs: &[(&str, Now)]| {
            let mut jobs = jobs.to_vec();
            let each = jobs.iter_mut().map(|(provider, now)| (*provider, now));
            goes_on_with("openai-codex", each);
            jobs.into_iter().map(|(_, now)| now).collect::<Vec<_>>()
        };
        let waits = ("openai-codex", needs(Need::SignIn));
        assert_eq!(after(slice::from_ref(&waits)), [Now::Running]);
        // Others are at work, wait for another account, or for something else.
        let several = [
            ("openai-codex", Now::Running),
            waits,
            ("claude-code", needs(Need::SignIn)),
            ("openai-codex", needs(Need::Budget)),
        ];
        let stands = [
            Now::Running,
            Now::Queued,
            needs(Need::SignIn),
            needs(Need::Budget),
        ];
        assert_eq!(after(&several), stands);
    }

    #[test]
    fn what_waits_for_the_network_goes_on_once_it_is_back() {
        let waits = |why| Now::Waiting {
            why,
            at_ms: 0,
            sure: false,
            error: None,
        };
        let mut jobs = [waits(WaitsFor::Network), waits(WaitsFor::Limit)];
        goes_on(
            jobs.iter_mut()
                .map(|now| (now.waits_for_network(), &mut *now)),
        );
        assert_eq!(jobs, [Now::Running, waits(WaitsFor::Limit)]);
    }

    #[test]
    fn a_job_that_has_just_begun_is_at_work_before_its_ai_answers() {
        assert!(is_at_work(&Now::Queued));
        assert!(is_at_work(&Now::Running));
        for now in [Now::Paused { why: None }, Now::Stopped, Now::Done] {
            assert!(!is_at_work(&now));
        }
    }
}
