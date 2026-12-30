//! Starting packs, following their games, and helping when one ended badly.

use std::{
    collections::VecDeque,
    future::pending,
    path::PathBuf,
    pin::pin,
    slice,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui::{Context, SharedString};
use moru_frame::{Answer, Closing};
use moru_launcher::{
    AccountError, Begun, CancellationToken, Control, Course, Door, Ending, Error, Event, Instance,
    Line, Loading, Official, Play, Running, Speaks, Stage, Trouble,
};
use tokio::{
    sync::{
        mpsc::{UnboundedSender, unbounded_channel},
        watch,
    },
    time::sleep,
};

use crate::{
    Changed, Engine, Pack, Phase,
    ground::spawn,
    jobs,
    mangchi::{remember, unasked},
    packs::Start,
    words,
};

/// How long a game that was asked to close may take before somebody is told that it is still there.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often a game without a window is asked again.
const AGAIN: Duration = Duration::from_secs(1);
const SECOND: u64 = 1000;
/// How many lines of its log are shown while it loads.
const LINES: usize = 4;
/// After so long a game can be played even if nobody has understood from what it says that it has a window.
const LATE: Duration = Duration::from_secs(180);
/// How often it is looked whether another launcher has started a pack.
const LOOK: Duration = Duration::from_secs(3);
/// How often it is looked which language a game is in.
const LISTEN: Duration = Duration::from_secs(5);
/// So many seconds the official launcher may take until its window is there. After that it is taken for open.
const OPENS: u64 = 20;

/// What is heard of a start.
enum Heard {
    /// What was said about Mangchi is done, and what is translated has followed it.
    Answered,
    /// Mangchi couldn't be put in, and why.
    WithoutMangchi(SharedString),
    /// There is a game, long before anybody sees it.
    Launched(Control),
    /// The game has its window.
    Started { since: u64, control: Control },
    /// Everything in it is loaded.
    Loaded,
    /// It is over, and the person's command for that runs, or doesn't.
    After(Result<Begun, Error>),
}

/// How far a start is, as it was said last.
#[derive(Clone, Default)]
struct Said {
    /// Everything that comes before the game.
    course: Course,
    launched: Option<Instant>,
    loading: Option<Loading>,
    /// The last lines of its log.
    lines: VecDeque<SharedString>,
}

struct Told {
    events: UnboundedSender<Heard>,
    said: watch::Sender<Said>,
}

impl Told {
    fn say(&self, heard: Heard) {
        self.events.send(heard).ok();
    }

    fn lacks_mangchi(&self, missed: Option<&Error>) {
        if let Some(why) = missed {
            self.say(Heard::WithoutMangchi(why.to_string().into()));
        }
    }

    /// Hears what the launcher says of a start.
    fn tell(&self) -> impl Fn(Stage) + Send + Sync {
        let said = self.said.clone();
        move |stage| said.send_modify(|said| said.course.hear(stage, Instant::now()))
    }

    fn line(&self, line: &Line) {
        let words = line.text.lines().next().unwrap_or_default();
        let words = match line.at {
            Some(at) => format!("{at} {words}"),
            None => words.to_owned(),
        };
        self.said.send_modify(|said| {
            if said.lines.len() == LINES {
                said.lines.pop_front();
            }
            said.lines.push_back(words.into());
        });
    }
}

/// How it went with a game.
enum Went {
    Ended {
        how: Ending,
        /// Where it stands what the game said. None if there never was one.
        log: Option<PathBuf>,
    },
    /// The official launcher has the pack now, and is open.
    HandedOver,
}

/// What the window has to know of games.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    /// One that was started here has its window.
    Began,
    Over {
        crashed: bool,
    },
}

/// moru doesn't start a pack itself: the official launcher gets it, or nobody can play it yet. What is to be done then is said on
/// its page, wherever that was asked for.
#[derive(Clone, Debug)]
pub struct HandsOver(pub SharedString);

impl gpui::EventEmitter<HandsOver> for Engine {}

/// How somebody wants a pack to start.
#[derive(Clone, Default)]
pub(crate) struct Wanted {
    pub door: Door,
    /// What is to be put right first.
    pub trouble: Option<Trouble>,
    /// By the official launcher this time, whoever could play it here.
    pub officially: bool,
}

/// Why there was no start.
pub(crate) enum NoStart {
    Error(Error),
    Account(AccountError),
    /// The official launcher isn't on this computer either.
    NoOfficial,
    /// Nor is it for somebody who hasn't asked for it, and could sign in here to go there.
    Nobody(Door),
}

impl From<Error> for NoStart {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

pub(crate) fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    u64::try_from(now.unwrap_or_default().as_millis()).unwrap_or(u64::MAX)
}

fn ago(since: u64) -> Duration {
    Duration::from_millis(now().saturating_sub(since))
}

/// 「03:07」, and 「1:02:33」 after an hour.
pub(crate) fn clock(since: u64) -> SharedString {
    time(ago(since).as_secs()).into()
}

fn time(seconds: u64) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes / 60 {
        0 => format!("{minutes:02}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

/// Is there until a game ends, and tells when it has its window and when everything in it is loaded.
async fn follow(running: Running, told: &Told) -> Result<Went, NoStart> {
    let since = running.started;
    let (control, after) = (running.control.clone(), running.after.clone());
    told.say(Heard::Launched(control.clone()));
    let begun = || {
        let control = control.clone();
        told.say(Heard::Started { since, control });
    };
    let runs = ago(since);
    told.said
        .send_modify(|said| said.launched = Instant::now().checked_sub(runs));
    let is_loaded = AtomicBool::new(runs >= LATE);
    let has_window = AtomicBool::new(false);
    let loaded = || {
        is_loaded.store(true, Relaxed);
        told.say(Heard::Loaded);
    };
    let hear = |event| match event {
        Event::Window => {
            has_window.store(true, Relaxed);
            begun();
        }
        Event::Ready => loaded(),
        Event::Loading(loading) => told.said.send_modify(|said| said.loading = Some(loading)),
        Event::Line(line) if !is_loaded.load(Relaxed) => told.line(&line),
        Event::Line(_) | Event::Trouble(_) => {}
    };
    let mut game = pin!(running.follow(&hear));
    let late = async {
        sleep(LATE.saturating_sub(runs)).await;
        if !has_window.load(Relaxed) {
            begun();
            loaded();
        }
        pending::<()>().await;
    };
    let end = tokio::select! {
        end = &mut game => end,
        () = late => unreachable!("it only waits"),
    };
    // Now, as the program may end with its last game.
    if let Some(after) = after {
        told.say(Heard::After(after.begin()));
    }
    let end = end?;
    Ok(Went::Ended {
        how: end.how,
        log: Some(end.log),
    })
}

/// Something about the pack or its settings that has to be put right is shown with it, as after a crash.
fn stopped(record: &Instance, error: Error) -> Result<Went, NoStart> {
    let Some(trouble) = error.trouble() else {
        return Err(error.into());
    };
    log::warn!("{}: {error}", record.name);
    Ok(Went::Ended {
        how: Ending::Crashed(trouble),
        log: None,
    })
}

/// Is there until the official launcher is.
async fn opened(official: &Official) {
    for _ in 0..OPENS {
        if official.is_open_with_packs().await {
            break;
        }
        sleep(Duration::from_secs(1)).await;
    }
}

impl Engine {
    /// Starts a pack. When nobody here can play, the official launcher gets it and is opened.
    pub fn play(&mut self, id: &str, door: Door, cx: &mut Context<Self>) {
        let wanted = Wanted {
            door,
            ..Wanted::default()
        };
        self.start(id, wanted, cx);
    }

    /// Has the official launcher play it this time.
    pub(crate) fn play_there(&mut self, id: &str, cx: &mut Context<Self>) {
        let wanted = Wanted {
            officially: true,
            ..Wanted::default()
        };
        self.start(id, wanted, cx);
    }

    /// The same from outside the window, where somebody may be faster than the packs are read.
    pub fn play_once_known(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.knows_packs() {
            self.packs.wanted = Some(id);
        } else if self.pack(&id).is_some() {
            self.play(&id, Door::Title, cx);
        } else {
            self.say(words::NO_SUCH_PACK.say(cx), cx);
        }
    }

    /// Does what helps against a pack's trouble, and starts it.
    pub fn mend(&mut self, id: &str, cx: &mut Context<Self>) {
        let trouble = self.pack(id).and_then(|pack| match &pack.phase {
            Phase::Trouble(trouble) => Some(trouble.clone()),
            _ => None,
        });
        let wanted = Wanted {
            trouble,
            ..Wanted::default()
        };
        self.start(id, wanted, cx);
    }

    /// Every start comes through here, from wherever it is asked for. Before the first one of a pack that Mangchi runs in, somebody
    /// has to say whether it gets it: the official launcher's window covers anything that is asked later.
    fn start(&mut self, id: &str, wanted: Wanted, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id).filter(|pack| !pack.phase.is_on()) else {
            return;
        };
        if self.moving().is_some() || !self.asks_mangchi(&pack.record.version(), cx) {
            return self.launch(id, wanted, None, cx);
        }
        let (launcher, bench, id) = (self.launcher.clone(), self.bench(), id.to_owned());
        let look = async move || (unasked(&launcher, bench.as_ref(), &id).await, id);
        self.work(look, cx, |engine, (unasked, id), cx| match unasked {
            Some(has_files) => engine.ask_first(id, has_files, wanted, cx),
            None => engine.launch(&id, wanted, None, cx),
        });
    }

    /// `answer` is what was only just said about Mangchi. It is done before anybody gets the pack.
    pub(crate) fn launch(
        &mut self,
        id: &str,
        wanted: Wanted,
        answer: Option<Answer>,
        cx: &mut Context<Self>,
    ) {
        // It would be written into the place all of it is leaving.
        if self.moving().is_some() {
            return self.say(words::MOVING.say(cx), cx);
        }
        let Wanted {
            door,
            trouble,
            officially,
        } = wanted;
        let own = self
            .pack(id)
            .and_then(|pack| pack.record.account.as_deref());
        let who = self.who_plays(own).filter(|_| !officially);
        let hands_over = who.is_none();
        let could_sign_in = hands_over && !officially && self.players().is_empty();
        let has_nobody = could_sign_in && Official::find().is_none();
        let place = self.name_behind(id, &door).filter(|_| !hands_over);
        let Some(pack) = self.pack_mut(id).filter(|pack| !pack.phase.is_on()) else {
            return;
        };
        let cancel = CancellationToken::new();
        let before = std::mem::replace(&mut pack.phase, Phase::Starting(cancel.clone()));
        (pack.without_mangchi, pack.place) = (None, place);
        pack.start = Some(Start::new(hands_over && !has_nobody));
        let record = pack.record.clone();
        self.make_way();
        cx.emit(Changed::Packs);
        if hands_over {
            cx.emit(HandsOver(record.id.clone().into()));
        } else {
            self.wants_whole(&record.game);
        }

        let (launcher, settling) = (self.launcher.clone(), self.settling(cx));
        self.attend(id, before, cx, async move |told| {
            if let Some(answer) = answer {
                remember(&launcher, slice::from_ref(&record.id), answer).await?;
            }
            if let Some(trouble) = trouble {
                // Whatever comes of it: a person may have put right himself what moru can't.
                let tell = told.tell();
                launcher.mend(&record.id, &trouble, &tell, &cancel).await?;
            }
            // The mod may have come or gone since: what was translated is in the game one way, whoever starts it.
            settling.settle(&record.id, &cancel).await;
            if answer.is_some() {
                told.say(Heard::Answered);
            }
            let Some(who) = who else {
                let without = |door| match could_sign_in {
                    true => NoStart::Nobody(door),
                    false => NoStart::NoOfficial,
                };
                let Some(official) = Official::find() else {
                    return Err(without(door));
                };
                let tell = told.tell();
                let handed = launcher.hand_over(&record.id, &official, &tell, &cancel);
                match handed.await {
                    Ok(missed) => told.lacks_mangchi(missed.as_ref()),
                    Err(error) => return stopped(&record, error),
                }
                if !official.open() {
                    return Err(without(door));
                }
                opened(&official).await;
                return Ok(Went::HandedOver);
            };
            let player = who.player(record.account.as_deref(), &cancel).await;
            let play = Play {
                player: player.map_err(NoStart::Account)?,
                door,
            };
            let started = {
                let tell = told.tell();
                launcher.play(&record.id, &play, &tell, &cancel).await
            };
            let running = match started {
                Ok(running) => running,
                Err(error) => return stopped(&record, error),
            };
            told.lacks_mangchi(running.without_mangchi.as_ref());
            follow(running, &told).await
        });
    }

    /// Looks from now on whether a game runs in a pack that nobody has started here: an earlier moru, or the official launcher.
    pub(crate) fn look_for_other_games(cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            loop {
                let look = engine.update(cx, |engine, cx| {
                    let quiet = engine.packs().iter().filter(|pack| !pack.phase.is_on());
                    let quiet: Vec<_> = quiet.map(|pack| pack.record.clone()).collect();
                    let launcher = engine.launcher.clone();
                    let look = async move || launcher.all_running(&quiet).await;
                    engine.work(look, cx, |engine, found, cx| match found {
                        Ok(found) => {
                            for running in found {
                                engine.follow_other(running, cx);
                            }
                        }
                        Err(error) => log::warn!("nobody knows which games run: {error}"),
                    });
                });
                if look.is_err() {
                    break;
                }
                cx.background_executor().timer(LOOK).await;
            }
        })
        .detach();
    }

    fn follow_other(&mut self, running: Running, cx: &mut Context<Self>) {
        let id = running.instance.clone();
        // It may have been started here while it was looked for.
        let Some(pack) = self.pack_mut(&id).filter(|pack| !pack.phase.is_on()) else {
            return;
        };
        // The official launcher's is found while it loads, and one that ran before this moru has long done that.
        pack.start = (ago(running.started) < LATE).then(|| Start::new(false));
        self.has_started(&id, running.started, running.control.clone(), cx);
        self.attend(&id, Phase::Off, cx, async move |told| {
            follow(running, &told).await
        });
    }

    /// `before` is how the pack was, and is again when there is no start.
    fn attend(
        &mut self,
        id: &str,
        before: Phase,
        cx: &mut Context<Self>,
        work: impl AsyncFnOnce(Told) -> Result<Went, NoStart> + Send + 'static,
    ) {
        let (events, mut heard) = unbounded_channel();
        let (said, mut far) = watch::channel(Said::default());
        let told = Told { events, said };
        let work = spawn(async move || work(told).await);
        let id = id.to_owned();
        let mut is_starting = self.pack(&id).is_some_and(|pack| pack.start.is_some());
        cx.spawn(async move |engine, cx| {
            // Until the work is over, which takes the other end with it.
            loop {
                let heard = tokio::select! {
                    heard = heard.recv() => heard,
                    // Its times go on when nothing is said.
                    () = cx.background_executor().timer(jobs::SECOND), if is_starting => {
                        let said = far.borrow_and_update().clone();
                        engine
                            .update(cx, |engine, cx| engine.starts(&id, said, cx))
                            .ok();
                        continue;
                    }
                    Ok(()) = far.changed() => {
                        let said = far.borrow_and_update().clone();
                        engine
                            .update(cx, |engine, cx| engine.starts(&id, said, cx))
                            .ok();
                        cx.background_executor().timer(jobs::OFTEN).await;
                        continue;
                    }
                };
                let Some(heard) = heard else {
                    break;
                };
                is_starting &= !matches!(heard, Heard::Loaded);
                let hear = |engine: &mut Self, cx: &mut Context<Self>| match heard {
                    Heard::Answered => {
                        engine.look_at(&id, cx);
                        engine.find_translations(&id, cx);
                    }
                    Heard::WithoutMangchi(why) => engine.lacks_mangchi(&id, why, cx),
                    Heard::Launched(control) => engine.has_launched(&id, control, cx),
                    Heard::Started { since, control } => {
                        engine.has_started(&id, since, control, cx);
                    }
                    Heard::Loaded => engine.has_loaded(&id, cx),
                    Heard::After(begun) => engine.runs_after_game(begun, cx),
                };
                engine.update(cx, hear).ok();
            }
            if let Ok(went) = work.await {
                engine
                    .update(cx, |engine, cx| engine.has_ended(&id, went, before, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Mangchi couldn't be put into a pack that is to have it. The pack's page says so.
    pub(crate) fn lacks_mangchi(&mut self, id: &str, why: SharedString, cx: &mut Context<Self>) {
        if let Some(pack) = self.pack_mut(id) {
            log::warn!("{}: Mangchi couldn't be put in: {why}", pack.record.name);
            pack.without_mangchi = Some(why);
            cx.emit(Changed::Packs);
        }
    }

    /// Says so when the person's command for the end of a game comes to nothing.
    fn runs_after_game(&mut self, begun: Result<Begun, Error>, cx: &mut Context<Self>) {
        let end = async move || begun?.end(&CancellationToken::new()).await;
        self.work(end, cx, |engine, ended, cx| {
            if let Err(error) = ended {
                engine.say(words::error(&error, cx), cx);
            }
        });
    }

    fn starts(&mut self, id: &str, said: Said, cx: &mut Context<Self>) {
        let start = self.pack_mut(id).and_then(|pack| pack.start.as_mut());
        if let Some(start) = start {
            let has_everything = start.launched.is_none() && said.launched.is_some();
            start.far.hear_course(&said.course, (0., 100.));
            (start.launched, start.loading) = (said.launched, said.loading);
            start.says = said.lines;
            cx.emit(Changed::Packs);
            cx.emit(Changed::Work);
            if has_everything {
                self.complete_games(cx);
            }
        }
    }

    fn has_loaded(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pack) = self.pack_mut(id) {
            pack.start = None;
            pack.speaks.now = None;
            cx.emit(Changed::Packs);
            cx.emit(Changed::Work);
            self.listen(id, cx);
        }
    }

    fn has_launched(&mut self, id: &str, control: Control, cx: &mut Context<Self>) {
        let Some(pack) = self.pack_mut(id) else {
            return;
        };
        if let Some(start) = &mut pack.start {
            start.control = Some(control.clone());
        }
        // Somebody has stopped the start just when it was too late to.
        if matches!(&pack.phase, Phase::Starting(cancel) if cancel.is_cancelled()) {
            self.close(id, control, cx);
        }
    }

    fn has_started(&mut self, id: &str, since: u64, control: Control, cx: &mut Context<Self>) {
        let Some(pack) = self.pack_mut(id) else {
            return log::warn!("{id} runs, and is not among the packs");
        };
        if matches!(pack.phase, Phase::Running { .. }) {
            return;
        }
        let is_ours = matches!(pack.phase, Phase::Starting(_));
        pack.phase = Phase::Running { since, control };
        self.make_way();
        cx.emit(Changed::Packs);
        cx.emit(Changed::Translating);
        // The other games ran before this moru, or belong to the official launcher.
        if is_ours {
            cx.emit(Game::Began);
        }
        Self::follow_language(id.to_owned(), since, cx);
        Self::count_time(id.to_owned(), since, cx);
    }

    /// Follows the language a game is in, which can be changed in there at any time.
    fn follow_language(id: String, since: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            loop {
                let runs = engine.update(cx, |engine, cx| {
                    engine.listen(&id, cx);
                    engine.runs_since(&id, since)
                });
                if !matches!(runs, Ok(true)) {
                    break;
                }
                cx.background_executor().timer(LISTEN).await;
            }
        })
        .detach();
    }

    /// Asks which language the game of a pack is in, and starts in.
    pub(crate) fn listen(&self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else {
            return;
        };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let ask = async move || (launcher.speaks(&record).await, record.id);
        self.work(ask, cx, |engine, (speaks, id), cx| {
            engine.has_heard(&id, speaks, cx)
        });
    }

    fn runs_since(&self, id: &str, since: u64) -> bool {
        let phase = self.pack(id).map(|pack| &pack.phase);
        matches!(phase, Some(Phase::Running { since: at, .. }) if *at == since)
    }

    fn has_heard(&mut self, id: &str, speaks: Speaks, cx: &mut Context<Self>) {
        let Some(pack) = self.pack_mut(id) else {
            return;
        };
        if pack.speaks != speaks {
            pack.speaks = speaks;
            cx.emit(Changed::Packs);
            cx.emit(Changed::Translating);
        }
    }

    /// Says with every full second that a game runs for longer.
    fn count_time(id: String, since: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            loop {
                let rest = SECOND - now().saturating_sub(since) % SECOND;
                let next = Duration::from_millis(rest);
                cx.background_executor().timer(next).await;
                let runs = engine.update(cx, |engine, cx| {
                    let runs = engine.runs_since(&id, since);
                    if runs {
                        cx.emit(Changed::Clock);
                    }
                    runs
                });
                if !matches!(runs, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn has_ended(
        &mut self,
        id: &str,
        went: Result<Went, NoStart>,
        before: Phase,
        cx: &mut Context<Self>,
    ) {
        let (mut crashed, mut ended) = (false, None);
        let phase = match went {
            Ok(Went::Ended { how, log }) => {
                ended = Some(log);
                match how {
                    Ending::Crashed(trouble) => {
                        crashed = true;
                        Phase::Trouble(trouble)
                    }
                    Ending::Closed | Ending::Stopped => Phase::Off,
                }
            }
            Ok(Went::HandedOver) => Phase::HandedOver,
            Err(NoStart::Error(Error::Cancelled) | NoStart::Account(AccountError::Cancelled)) => {
                before
            }
            Err(NoStart::NoOfficial) => {
                Self::open_official_page(cx);
                Phase::NoLauncher
            }
            Err(NoStart::Nobody(door)) => Phase::Nobody {
                door,
                missed: None,
                told: Instant::now(),
            },
            Err(why) => {
                // Whoever has looked away in the meantime finds it on the pack's page.
                let said = words::no_start(&why, cx);
                self.say(said.clone(), cx);
                match why {
                    NoStart::Account(why) => {
                        log::warn!("this account doesn't play: {why:?}");
                        // It may have to sign in again.
                        cx.emit(Changed::Accounts);
                        Phase::NoPlayer(why)
                    }
                    why => {
                        if let NoStart::Error(error) = &why {
                            self.met(error, cx);
                        }
                        Phase::NoStart(said)
                    }
                }
            }
        };
        let lacked = self
            .pack(id)
            .is_some_and(|pack| pack.without_mangchi.is_some());
        if lacked && !crashed {
            self.say(words::WITHOUT_MANGCHI.say(cx), cx);
        }
        if let Some(pack) = self.pack_mut(id) {
            pack.phase = phase;
            if let Some(log) = ended {
                pack.log = log;
            }
            (pack.start, pack.place, pack.closing) = (None, None, None);
            cx.emit(Changed::Packs);
            cx.emit(Changed::Translating);
            cx.emit(Changed::Work);
            cx.emit(Game::Over { crashed });
            // moru may have been updated while it ran.
            self.renew_mangchi(cx);
            self.look_at(id, cx);
            self.look_for_remedy(id, cx);
            self.read_log(id, cx);
            self.listen(id, cx);
        }
        self.complete_games(cx);
    }

    /// Finds out what could be done about a pack's trouble. All of its mods may have to be read for that, and nobody should
    /// wait so long to hear that the game has ended.
    fn look_for_remedy(&mut self, id: &str, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let Some(pack) = self.pack_mut(id) else {
            return;
        };
        let Phase::Trouble(trouble) = &pack.phase else {
            return;
        };
        let (before, mut trouble) = (trouble.clone(), trouble.clone());
        (pack.remedy, pack.seeks_remedy) = (None, true);
        let record = id.to_owned();
        let look = async move || {
            let Ok(record) = launcher.instance(&record).await else {
                return (trouble, None);
            };
            if let Trouble::MissingMods(missing) = &mut trouble {
                launcher.name_missing(&record, missing).await;
            }
            let remedy = launcher.remedy(&record, &trouble).await;
            (trouble, remedy)
        };
        let id = id.to_owned();
        self.work(look, cx, move |engine, (trouble, remedy), cx| {
            let Some(pack) = engine.pack_mut(&id) else {
                return;
            };
            // It may have been started again meanwhile.
            if matches!(&pack.phase, Phase::Trouble(now) if *now == before) {
                pack.phase = Phase::Trouble(trouble);
                (pack.remedy, pack.seeks_remedy) = (remedy, false);
                cx.emit(Changed::Packs);
            }
        });
    }

    pub fn is_playing(&self) -> bool {
        let mut all = self.packs().iter();
        all.any(|pack| matches!(pack.phase, Phase::Running { .. }))
    }

    /// Whether the window stays while a game runs.
    pub fn keeps_window(&self) -> bool {
        self.settings.now().keeps_window
    }

    pub fn keep_window(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.settings
            .change(|settings| settings.keeps_window = keep);
        cx.emit(Changed::Page);
        cx.emit(Changed::Settings);
    }

    /// Has a game save and close, or keeps one from starting. A game may take as long as it needs for that: only
    /// [`Self::stop_by_force`] ends one.
    pub fn stop(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else {
            return;
        };
        if let Some(control) = pack.control().cloned() {
            self.close(id, control, cx);
        } else if let Phase::Starting(cancel) = &pack.phase {
            cancel.cancel();
        }
    }

    /// Ends a game at once. What it hasn't saved is lost, so this is for somebody who has just been told that.
    pub fn stop_by_force(&self, id: &str) {
        let Some(control) = self.pack(id).and_then(Pack::control).cloned() else {
            return;
        };
        log::warn!("the game of {id} is ended by force");
        spawn(async move || control.kill().await);
    }

    fn close(&mut self, id: &str, control: Control, cx: &mut Context<Self>) {
        let pack = self.pack_mut(id);
        let Some(pack) = pack.filter(|pack| pack.closing != Some(Closing::Asked)) else {
            return;
        };
        pack.closing = Some(Closing::Asked);
        let loads = matches!(pack.phase, Phase::Starting(_));
        cx.emit(Changed::Packs);
        log::info!("the game of {id} is asked to close");
        let asked = control.clone();
        spawn(async move || {
            while !asked.ask_to_close().await {
                // Nobody is in a world yet when there isn't even a window.
                if loads {
                    return asked.kill().await;
                }
                if !asked.is_alive().await {
                    return;
                }
                sleep(AGAIN).await;
            }
        });
        let id = id.to_owned();
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(PATIENCE).await;
            // The pack may have another game by now.
            let is_there = spawn(async move || control.is_alive().await).await;
            if is_there.unwrap_or_default() {
                engine.update(cx, |engine, cx| engine.stays(&id, cx)).ok();
            }
        })
        .detach();
    }

    fn stays(&mut self, id: &str, cx: &mut Context<Self>) {
        let pack = self.pack_mut(id);
        if let Some(pack) = pack.filter(|pack| pack.closing == Some(Closing::Asked)) {
            pack.closing = Some(Closing::Stays);
            log::warn!("the game of {id} is still there");
            cx.emit(Changed::Packs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_counts_seconds_and_after_an_hour_hours() {
        let times = [0, 42, 187, 3599, 3600, 3753, 36_061].map(time);
        let shown = [
            "00:00", "00:42", "03:07", "59:59", "1:00:00", "1:02:33", "10:01:01",
        ];
        assert_eq!(times, shown);
    }
}
