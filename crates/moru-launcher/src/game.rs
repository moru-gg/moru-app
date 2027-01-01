//! A game that runs: started so that it outlives moru, followed through what
//! it says, and stopped so that it saves.

mod command;
mod loading;
pub(crate) mod log;
pub(crate) mod memory;
mod mend;
mod token;
pub(crate) mod trouble;

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use moru_core::archive::Archive;
use serde::{Deserialize, Serialize};
use tokio::process::Child;

pub use command::Door;
pub use loading::{Loading, Phase};
pub use log::{At, Level, Line, last_lines};
pub use mend::{Computer, Memory, Remedy};
pub use trouble::{MissingMod, Trouble};

use crate::account::Player;
use crate::defaults::Ways;
use crate::download::worker;
use crate::errand::{Around, Errand};
use crate::error::Error;
use crate::files;
use crate::games::KEPT;
use crate::instance::{Instance, Run, add_run};
use crate::java::Java;
use crate::process::{AsksWindows, Found, Process, computer_mb, run_in, runs_in};
use crate::progress::{Stage, Tell};
use crate::settings::first_packs;
use crate::settings::options::{self, First};
use crate::setup::{How, Setup};
use crate::time::{millis, now};
use crate::{CancellationToken, Launcher};
use command::Start;
use log::Reader;
use trouble::Watcher;

const RUNNING: &str = "running.json";
const LOG: &str = "log.txt";
const LAST_LOG: &str = "log-before.txt";
/// How often a running game is looked at.
const LOOK: Duration = Duration::from_millis(100);
/// How often a loader's debug log is read, which grows fast.
const LISTEN: Duration = Duration::from_millis(500);
/// How often a game somebody else started is asked whether it still is, and a
/// loader that goes no further whether it closes.
const ASK: Duration = Duration::from_secs(1);
/// After so long, in milliseconds, all of it stands in the logs what a game
/// says of its start, also when nobody has seen its window.
const LATE: u64 = if cfg!(test) { 1_000 } else { 180_000 };
/// How much of a log is read in one go.
const PIECE: usize = 256 * 1024;

/// Who starts a pack, and where it opens.
#[derive(Clone, Debug)]
pub struct Play {
    pub player: Player,
    pub door: Door,
}

/// What happens in a running game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Line(Line),
    /// How far it is with loading, whenever that has changed.
    Loading(Loading),
    /// It has a window.
    Window,
    /// Everything is loaded: the title screen is there, or nearly.
    Ready,
    Trouble(Trouble),
}

/// How a game ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub how: Ending,
    /// Nobody knows it when moru did not run the whole time.
    pub code: Option<i32>,
    pub played: Duration,
    /// What it said, for a bug report.
    pub log: PathBuf,
    /// Its own report, if it wrote one.
    pub report: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The person closed it.
    Closed,
    /// Somebody used [`Control::ask_to_close`] or [`Control::kill`].
    Stopped,
    Crashed(Trouble),
}

/// Lies in the pack's folder while its game runs, for a moru that is opened
/// again in the meantime.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Note {
    pid: u32,
    /// When the system says that it started, in seconds.
    born: u64,
    /// In milliseconds since 1970.
    started: u64,
    memory_mb: u32,
    log: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<Errand>,
}

/// A game that has been started.
#[derive(Debug)]
pub struct Running {
    pub instance: String,
    pub pid: u32,
    /// In milliseconds since 1970.
    pub started: u64,
    pub memory_mb: u32,
    pub log: PathBuf,
    /// For stopping it while somebody follows it.
    pub control: Control,
    /// Why Mangchi is not in it, though the person wants that.
    pub without_mangchi: Option<Error>,
    /// What the person wants done once it has ended.
    pub after: Option<Errand>,
    home: PathBuf,
    game: PathBuf,
    /// None when another moru, or another launcher, started it.
    child: Option<Child>,
}

/// Everything a start needs, once it is here.
struct Ready {
    ways: Ways,
    setup: Setup,
    java: Java,
    after: Option<Errand>,
}

/// A hand on a running game. Clones are the same game.
#[derive(Clone, Debug)]
pub struct Control {
    process: Process,
    asks_windows: Option<AsksWindows>,
    stopped: Arc<AtomicBool>,
    /// Somebody ended it by force, as one does when a game hangs.
    forced: Arc<AtomicBool>,
}

impl Launcher {
    /// Starts a pack. It has to be told to wait for a game that already runs
    /// in the same folder, and says [`Stage::Waiting`] while it does.
    pub async fn play(
        &self,
        id: &str,
        play: &Play,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Running, Error> {
        if self.coming(id).await?.is_some_and(|coming| coming.is_new) {
            return Err(Error::Coming);
        }
        let _held = self.held(id, cancel).await?;
        let mut instance = self.instance(id).await?;
        let game = self.game_folder(&instance);
        if self.running(&instance).await?.is_some() {
            return Err(Error::Running { folder: game });
        }
        if instance.place.is_some() {
            self.wait_for_others(&game, tell, cancel).await?;
            self.look_again(&mut instance).await?;
        }
        // What cannot come to anything ends before something is got for it.
        let ways = self.ways(&instance);
        let has_mb = worker(computer_mb).await;
        if let Some(wants_mb) = ways.memory_mb.filter(|mb| u64::from(*mb) > has_mb) {
            return Err(Error::TooMuchMemory {
                wants_mb,
                has_mb: u32::try_from(has_mb).unwrap_or(u32::MAX),
            });
        }
        let own = self.own_java(&instance, cancel).await?;
        let languages: Vec<String> = instance.language.iter().cloned().collect();
        let how = How {
            languages: &languages,
            whole: false,
            fresh: KEPT,
            own: None,
        };
        let setup = self.setup(&instance.version(), how, tell, cancel).await?;
        let is_own = own.is_some() || ways.least_memory_mb.is_some() || !ways.java_args.is_empty();
        let java = own.unwrap_or_else(|| setup.java.clone());
        if is_own {
            let memory_mb = self.memory(&instance).await.mb;
            self.try_java(&java.program, Some(memory_mb), &ways).await?;
        }
        let around = Around {
            instance: &instance,
            ways: &ways,
            java: &java,
            home: &self.home(id)?,
            game: &game,
        };
        if let Some(before) = around.before() {
            before.begin()?.end(cancel).await?;
        }
        let after = around.after();
        // The game starts without it as well.
        let missed = self.bring_mangchi(&mut instance).await.err();
        let launcher = self.clone();
        let (play, id) = (play.clone(), id.to_owned());
        let ready = Ready {
            ways,
            setup,
            java,
            after,
        };
        let started = worker(move || {
            launcher.first(&instance).write(&game)?;
            launcher.start(id, &instance, ready, &play)
        });
        let mut started = started.await?;
        started.without_mangchi = missed;
        Ok(started)
    }

    fn first<'i>(&self, instance: &'i Instance) -> First<'i> {
        First {
            game: &instance.game,
            data: data_version(&self.store().version_jar(&instance.game)),
            language: instance.language.as_deref(),
            has_played: self.has_played(),
        }
    }

    /// Gives a pack that has never been started the options its first start
    /// would give it, for who has something to add to them before that.
    pub async fn lay_options(&self, instance: &Instance) -> Result<(), Error> {
        let (launcher, instance) = (self.clone(), instance.clone());
        let game = self.game_folder(&instance);
        worker(move || launcher.first(&instance).lay(&game)).await
    }

    /// Has the resource packs among these files, as paths from the game folder
    /// on, still be on after the first start of the game, whatever the pack
    /// switches on by itself then. With `are_in` unset they have gone.
    pub async fn keep_on(
        &self,
        instance: &Instance,
        files: &[String],
        are_in: bool,
    ) -> Result<(), Error> {
        let names = files.iter().filter_map(|path| {
            let name = path.strip_prefix("resourcepacks/")?;
            (!name.contains('/')).then(|| format!("{}{name}", options::FOLDER))
        });
        let names: Vec<_> = names.collect();
        if names.is_empty() || self.running(instance).await?.is_some() {
            return Ok(());
        }
        let game = self.game_folder(instance);
        worker(move || first_packs::keep(&game, &names, are_in)).await
    }

    fn start(
        &self,
        id: String,
        instance: &Instance,
        ready: Ready,
        play: &Play,
    ) -> Result<Running, Error> {
        let Ready {
            ways,
            setup,
            java,
            after,
        } = &ready;
        let inner = &self.0;
        let home = self.home(&id)?;
        let game = self.game_folder(instance);
        fs::create_dir_all(&game).map_err(|error| Error::file(&game, error))?;
        let assets = match &setup.assets {
            Some((index, assets)) => assets.folder(index, &inner.store, &game)?,
            None => inner.store.assets(),
        };
        let mods = mods(&game);
        let computer = computer_mb();
        // Mojang's own setting is made for the game alone.
        let is_plain = mods == 0
            && ways.memory_mb.is_none()
            && ways.least_memory_mb.is_none()
            && instance.advised_memory_mb.is_none()
            && has_own_memory(setup);
        let memory_mb = ways
            .memory_mb
            .unwrap_or_else(|| memory::enough(mods, instance.advised_memory_mb, computer));
        let start = Start {
            setup,
            player: &play.player,
            door: &play.door,
            window: ways.window,
            game: &game,
            store: inner.store.root(),
            assets: &assets,
            libraries: &inner.store.libraries(),
            memory_mb: (!is_plain).then_some(memory_mb),
            least_mb: ways.least_memory_mb,
            java_args: &ways.java_args,
            platform: &inner.platform,
        };
        let said = home.join(LOG);
        let _ = fs::rename(&said, home.join(LAST_LOG));
        let out = File::create(&said).map_err(|error| Error::file(&said, error))?;
        let err = out.try_clone().map_err(|error| Error::file(&said, error))?;
        let mut command = tokio::process::Command::new(&java.program);
        command
            .args(crate::platform::said(
                &[&inner.root, &game],
                start.arguments(),
            ))
            .current_dir(&game)
            // Settings for all of Java on a computer: an old guide's memory
            // limit, or an app image's own libraries.
            .env_remove("_JAVA_OPTIONS")
            .env_remove("JAVA_TOOL_OPTIONS")
            .env_remove("JDK_JAVA_OPTIONS")
            .env_remove("CLASSPATH")
            .env_remove("LD_LIBRARY_PATH")
            .envs(&ways.variables)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        crate::platform::on_its_own(&mut command, &java.program);
        let started = now();
        let child = command
            .spawn()
            .map_err(|error| Error::file(&java.program, error))?;
        let pid = child.id().unwrap_or_default();
        let note = Note {
            pid,
            born: Process::of(pid).map_or(started / 1000, |process| process.born),
            started,
            memory_mb,
            log: said.clone(),
            after: after.clone(),
        };
        files::write_json(&home.join(RUNNING), &note)?;
        Ok(Running {
            instance: id,
            pid,
            started,
            memory_mb,
            log: said,
            control: note.control(inner.asks_windows),
            without_mangchi: None,
            after: note.after,
            home,
            game,
            child: Some(child),
        })
    }

    /// The game of a pack, if it runs: started by this moru or an earlier one.
    pub async fn running(&self, instance: &Instance) -> Result<Option<Running>, Error> {
        let (id, home) = (instance.id.clone(), self.home(&instance.id)?);
        let (game, asks_windows) = (self.game_folder(instance), self.0.asks_windows);
        worker(move || {
            let path = home.join(RUNNING);
            let Ok(note) = files::read_json::<Note>(&path) else {
                return Ok(None);
            };
            let control = note.control(asks_windows);
            if control.process.is_alive() {
                return Ok(Some(Running::again(id, note, control, home, game)));
            }
            // It ended while nobody looked, and its log was the last to know.
            let ended = note.log.metadata().and_then(|found| found.modified());
            token::conceal(&note.log, &game, note.pid, note.started);
            let run = Run {
                started: note.started,
                ended: ended.map_or(note.started, millis).max(note.started),
                window: None,
                ready: None,
                server: None,
                crashed: false,
            };
            let _ = fs::remove_file(&path);
            add_run(&home, &run)?;
            Ok(None)
        })
        .await
    }

    /// The games that run in these packs, whoever started them: this moru, an
    /// earlier one, or another launcher such as the official one for us.
    pub async fn all_running(&self, instances: &[Instance]) -> Result<Vec<Running>, Error> {
        let (mut all, mut others) = (Vec::new(), Vec::new());
        for instance in instances {
            match self.running(instance).await? {
                Some(running) => all.push(running),
                None => others.push((
                    instance.id.clone(),
                    self.home(&instance.id)?,
                    self.game_folder(instance),
                )),
            }
        }
        let asks_windows = self.0.asks_windows;
        let found = worker(move || {
            let games: Vec<&Path> = others.iter().map(|(.., game)| game.as_path()).collect();
            let found = run_in(&games);
            let mut all = Vec::new();
            for ((id, home, game), found) in others.into_iter().zip(found) {
                let Some(Found { process, memory_mb }) = found else {
                    continue;
                };
                let note = Note {
                    pid: process.pid,
                    born: process.born,
                    started: process.born * 1000,
                    memory_mb,
                    log: game.join("logs/latest.log"),
                    after: None,
                };
                files::write_json(&home.join(RUNNING), &note)?;
                let control = note.control(asks_windows);
                all.push(Running::again(id, note, control, home, game));
            }
            Ok::<_, Error>(all)
        });
        all.extend(found.await?);
        Ok(all)
    }

    /// Another launcher's pack is left alone while its game runs.
    pub(crate) async fn wait_for_others(
        &self,
        game: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        loop {
            let folder = game.to_owned();
            if worker(move || runs_in(&folder)).await.is_none() {
                return Ok(());
            }
            tell(Stage::Waiting);
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(Error::Cancelled),
                () = tokio::time::sleep(ASK) => {}
            }
        }
    }
}

/// The number a version of the game gives to what it saves. Those before 1.14
/// do not say.
fn data_version(jar: &Path) -> Option<u64> {
    let mut jar = Archive::open(jar).ok()?;
    let about = jar.read_capped("version.json", 64 * 1024).ok()??;
    let about: serde_json::Value = serde_json::from_slice(&about).ok()?;
    about["world_version"].as_u64()
}

fn has_own_memory(setup: &Setup) -> bool {
    let arguments = setup.game.arguments.as_ref();
    arguments.is_some_and(|arguments| !arguments.default_user_jvm.is_empty())
}

pub(crate) fn mods(game: &Path) -> usize {
    let entries = fs::read_dir(game.join("mods"))
        .into_iter()
        .flatten()
        .flatten();
    entries
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "jar")
        })
        .count()
}

impl Note {
    fn control(&self, asks_windows: Option<AsksWindows>) -> Control {
        Control {
            process: Process {
                pid: self.pid,
                born: self.born,
            },
            asks_windows,
            stopped: Arc::default(),
            forced: Arc::default(),
        }
    }
}

impl Running {
    fn again(instance: String, note: Note, control: Control, home: PathBuf, game: PathBuf) -> Self {
        Self {
            instance,
            pid: note.pid,
            started: note.started,
            memory_mb: note.memory_mb,
            control,
            log: note.log,
            without_mangchi: None,
            after: note.after,
            home,
            game,
            child: None,
        }
    }

    /// Tells what happens until the game ends. Whoever drops this only stops
    /// hearing of it.
    pub async fn follow(mut self, hear: &(dyn Fn(Event) + Send + Sync)) -> Result<End, Error> {
        let mut heard = Heard::new(self.memory_mb, self.game.clone(), self.started);
        // A game somebody else has started may be found before it has a log
        // of its own, and the one before may have ended badly.
        let since = if self.child.is_some() {
            0
        } else {
            self.started
        };
        let mut follower = Follower::new(self.log.clone(), since);
        // The one from the last time stays there until the loader begins.
        let mut debug = Follower::new(self.game.join(loading::DEBUG_LOG), self.started);
        let mut asked = tokio::time::Instant::now();
        let mut listened = asked;
        // When a loader that goes no further is asked to close.
        let mut asks_at = None;
        let mut is_closing = false;
        let mut is_late = false;
        let code = loop {
            tokio::time::sleep(LOOK).await;
            // Looked at before the log is read, so that nothing it said last
            // is missed.
            let ended = match &mut self.child {
                Some(child) => {
                    let status = child.try_wait();
                    status
                        .map_err(|error| Error::file(&self.log, error))?
                        .map(code)
                }
                None if asked.elapsed() < ASK => None,
                None => {
                    asked = tokio::time::Instant::now();
                    let process = self.control.process;
                    (!worker(move || process.is_alive()).await).then_some(None)
                }
            };
            let before = heard.milestones();
            follower = follower
                .read(ended.is_some(), &mut |line| heard.line(line, hear))
                .await?;
            // By then it has said who plays, and it may run for days.
            let was_late = std::mem::replace(&mut is_late, now() >= self.started + LATE);
            if heard.milestones() != before || is_late != was_late {
                let (log, game) = (self.log.clone(), self.game.clone());
                let (pid, started) = (self.pid, self.started);
                tokio::spawn(worker(move || token::conceal(&log, &game, pid, started)));
            }
            if !heard.is_ready() && listened.elapsed() >= LISTEN {
                listened = tokio::time::Instant::now();
                let mut listen = |line: Line| heard.debug_line(&line, hear);
                debug = debug.read(false, &mut listen).await?;
            }
            if let Some(code) = ended {
                break code;
            }
            // Whoever started it here hears why from moru, and need not find
            // and close the loader's window first.
            if self.child.is_some() && heard.is_stuck() && !is_closing {
                let now = tokio::time::Instant::now();
                if now >= *asks_at.get_or_insert(now + LISTEN) {
                    is_closing = self.control.ask().await;
                    // That window may still be on its way.
                    asks_at = Some(now + ASK);
                }
            }
        };
        let ended = now();
        let was_stopped = self.control.stopped.load(Relaxed);
        let was_forced = self.control.forced.load(Relaxed);
        let (started, home, pid) = (self.started, self.home, self.pid);
        let (game, memory_mb, log) = (self.game, self.memory_mb, self.log);
        worker(move || {
            token::conceal(&log, &game, pid, started);
            let report = report(&game, pid, started);
            // Somebody ends a game that hangs, and wants to know why it did.
            let how = if was_stopped && !(was_forced && heard.serious().is_some()) {
                Ending::Stopped
            } else {
                heard.ending(code, report.as_deref(), memory_mb)
            };
            let run = Run {
                started,
                ended,
                window: heard.window,
                ready: heard.ready,
                server: heard.server,
                crashed: matches!(how, Ending::Crashed(_)),
            };
            add_run(&home, &run)?;
            let _ = fs::remove_file(home.join(RUNNING));
            Ok(End {
                how,
                code,
                played: Duration::from_millis(ended.saturating_sub(started)),
                log,
                report,
            })
        })
        .await
    }
}

impl Control {
    /// Memory it takes right now, in MB.
    pub async fn memory_mb(&self) -> Option<u64> {
        let process = self.process;
        worker(move || process.memory_mb()).await
    }

    pub async fn is_alive(&self) -> bool {
        let process = self.process;
        worker(move || process.is_alive()).await
    }

    /// Asks the game to close, which saves the world. That may take minutes,
    /// and nothing in here cuts it short. False when nobody could be asked: on
    /// Windows that is a game without a window.
    pub async fn ask_to_close(&self) -> bool {
        self.stopped.store(true, Relaxed);
        self.ask().await
    }

    async fn ask(&self) -> bool {
        let (process, windows) = (self.process, self.asks_windows);
        worker(move || process.ask_to_close(windows)).await
    }

    /// Ends the game at once. What it has not saved is lost, and a world that
    /// is just being saved may break: only for somebody who wants that anyway.
    pub async fn kill(&self) {
        self.stopped.store(true, Relaxed);
        self.forced.store(true, Relaxed);
        let process = self.process;
        worker(move || process.kill()).await;
    }
}

fn code(status: ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status
            .code()
            .or_else(|| status.signal().map(|signal| 128 + signal))
    }
    #[cfg(not(unix))]
    status.code()
}

/// What the game, or Java, wrote about its end since `started`.
fn report(game: &Path, pid: u32, started: u64) -> Option<PathBuf> {
    let java = game.join(token::java_report(pid));
    if java.is_file() {
        return Some(java);
    }
    let reports = fs::read_dir(game.join("crash-reports")).ok()?.flatten();
    reports
        .filter_map(|entry| {
            let written = millis(entry.metadata().ok()?.modified().ok()?);
            (written >= started).then_some((written, entry.path()))
        })
        .max()
        .map(|(_, path)| path)
}

/// What a game has said so far, as far as it matters.
struct Heard {
    watcher: Watcher,
    game: PathBuf,
    started: u64,
    listener: loading::Listener,
    /// How long it took until it had a window, and until everything was
    /// loaded, in milliseconds.
    window: Option<u64>,
    ready: Option<u64>,
    said_goodbye: bool,
    trouble: Option<Trouble>,
    server: Option<String>,
}

impl Heard {
    fn new(memory_mb: u32, game: PathBuf, started: u64) -> Self {
        Self {
            listener: loading::Listener::new(mods(&game) as u32),
            watcher: Watcher::new(memory_mb),
            game,
            started,
            window: None,
            ready: None,
            said_goodbye: false,
            trouble: None,
            server: None,
        }
    }

    fn is_ready(&self) -> bool {
        self.ready.is_some()
    }

    /// Whether it has a window, and whether it is ready.
    fn milestones(&self) -> (bool, bool) {
        (self.window.is_some(), self.is_ready())
    }

    /// What stops the game, if it has said so.
    fn serious(&self) -> Option<&Trouble> {
        self.trouble
            .as_ref()
            .filter(|trouble| !trouble.is_harmless())
    }

    /// Whether it will never be ready, though it still runs.
    fn is_stuck(&self) -> bool {
        !self.is_ready() && self.serious().is_some_and(Trouble::ends_a_start)
    }

    fn debug_line(&mut self, line: &Line, hear: &(dyn Fn(Event) + Send + Sync)) {
        if let Some(loading) = self.listener.hear_debug(line) {
            hear(Event::Loading(loading));
        }
    }

    fn line(&mut self, line: Line, hear: &(dyn Fn(Event) + Send + Sync)) {
        let text = line.text.as_str();
        // A game that was found running said it long ago.
        let took = match line.at {
            Some(at) => at.after(self.started),
            None => now().saturating_sub(self.started),
        };
        if !self.is_ready()
            && let Some(loading) = self.listener.hear(&line)
        {
            hear(Event::Loading(loading));
        }
        // The first is how 1.13 and later say it, the second older ones.
        let window = ["Backend library: LWJGL", "LWJGL Version: ", "EARLYDISPLAY"];
        if self.window.is_none()
            && (window.iter().any(|words| text.contains(words))
                || line.logger.ends_with("EARLYDISPLAY"))
        {
            self.window = Some(took);
            hear(Event::Window);
        }
        // The sound comes last. Where there is none, it says that, or
        // nothing before somebody is in a world.
        let ready = [
            "Sound engine started",
            "OpenAL initialized",
            "SoundSystem Author",
            "Error starting SoundSystem",
            "Starting integrated minecraft server",
        ];
        let server = server(text);
        let is_in = server.is_some() || ready.iter().any(|words| text.contains(words));
        if !self.is_ready() && is_in {
            self.ready = Some(took);
            if self.window.is_none() {
                self.window = Some(took);
                hear(Event::Window);
            }
            hear(Event::Ready);
        }
        if text == "Stopping!" {
            self.said_goodbye = true;
        }
        if server.is_some() {
            self.server = server;
        }
        if let Some(trouble) = self.watcher.hear(&line) {
            let trouble = self.placed(trouble);
            if self.trouble.as_ref() != Some(&trouble) {
                hear(Event::Trouble(trouble.clone()));
            }
            // What stops the game counts more than what it can do without.
            if self.trouble.as_ref().is_none_or(Trouble::is_harmless) || !trouble.is_harmless() {
                self.trouble = Some(trouble);
            }
        }
        hear(Event::Line(line));
    }

    /// Loaders name some files from the game folder on.
    fn placed(&self, trouble: Trouble) -> Trouble {
        let game = &self.game;
        match trouble {
            Trouble::BrokenFile { path } => Trouble::BrokenFile {
                path: game.join(path),
            },
            Trouble::WrongLoader { path, loader } => Trouble::WrongLoader {
                path: game.join(path),
                loader,
            },
            trouble => trouble,
        }
    }

    fn ending(&self, code: Option<i32>, report: Option<&Path>, memory_mb: u32) -> Ending {
        let serious = self.serious();
        let never_began = !self.is_ready() && serious.is_some();
        let is_fine = match code {
            Some(code) => code == 0,
            None => self.said_goodbye,
        };
        if is_fine && report.is_none() && !never_began {
            return Ending::Closed;
        }
        let from_report = || {
            let path = report?;
            let bytes = fs::read(path).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            trouble::from_java_report(&text)
                .or_else(|| trouble::from_crash_report(&text, memory_mb))
        };
        if code.is_none() && report.is_none() && serious.is_none() {
            // Another moru saw it end, or nobody did: nothing says it was bad.
            return Ending::Closed;
        }
        let trouble = serious.cloned().or_else(from_report);
        Ending::Crashed(trouble.unwrap_or(Trouble::Unknown))
    }
}

/// `Connecting to play.example.net, 25565`
fn server(text: &str) -> Option<String> {
    let (host, port) = text.strip_prefix("Connecting to ")?.rsplit_once(", ")?;
    let port: u16 = port.trim().parse().ok()?;
    if host.is_empty() || host.contains(' ') {
        return None;
    }
    Some(if port == 25565 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    })
}

/// Reads on in a log as it grows.
struct Follower {
    path: PathBuf,
    /// What was written before that, in milliseconds since 1970, is not it.
    since: u64,
    file: Option<File>,
    at: u64,
    reader: Reader,
}

impl Follower {
    fn new(path: PathBuf, since: u64) -> Self {
        Self {
            path,
            since,
            file: None,
            at: 0,
            reader: Reader::default(),
        }
    }

    /// Hands on what is new; `is_last` when there will be no more.
    async fn read(
        mut self,
        is_last: bool,
        hear: &mut (dyn FnMut(Line) + Send),
    ) -> Result<Self, Error> {
        loop {
            let (follower, lines, is_done) = worker(move || {
                let mut lines = Vec::new();
                let read = self.piece(&mut |line| lines.push(line))?;
                let is_done = read < PIECE;
                if is_done && is_last {
                    self.reader.finish(&mut |line| lines.push(line));
                }
                Ok((self, lines, is_done))
            })
            .await?;
            self = follower;
            lines.into_iter().for_each(&mut *hear);
            if is_done {
                return Ok(self);
            }
        }
    }

    fn piece(&mut self, hear: &mut dyn FnMut(Line)) -> Result<usize, Error> {
        let failed = |error| Error::file(&self.path, error);
        if self.file.is_none() {
            // Another launcher's game makes its log a moment after it started.
            let written = |file: &File| file.metadata().and_then(|found| found.modified());
            let is_it = |file: &File| written(file).is_ok_and(|at| millis(at) >= self.since);
            self.file = File::open(&self.path).ok().filter(is_it);
        }
        let Some(file) = &mut self.file else {
            return Ok(0);
        };
        file.seek(SeekFrom::Start(self.at)).map_err(failed)?;
        let mut bytes = vec![0; PIECE];
        let mut read = 0;
        while read < PIECE {
            match file.read(&mut bytes[read..]) {
                Ok(0) => break,
                Ok(more) => read += more,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(failed(error)),
            }
        }
        self.at += read as u64;
        self.reader.read(&bytes[..read], hear);
        // At midnight the game puts this one away and begins another.
        let is_another = |now: fs::Metadata| now.len() < self.at;
        if read == 0 && fs::metadata(&self.path).is_ok_and(is_another) {
            (self.file, self.at) = (None, 0);
            return self.piece(hear);
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests;
