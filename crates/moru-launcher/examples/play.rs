//! Installs and starts a version without a window of our own:
//!
//! ```text
//! cargo run -p moru-launcher --features test-player --example play -- \
//!     <folder> <game> [<loader> [<version>]] [--no-start] [--world <folder>] [--picture <file>]
//!     <folder> --pack <id> […]
//! ```
//!
//! With `--picture` it takes one of the whole screen when the title is there,
//! and closes the game. A pack with many mods goes on loading for a while
//! after it says so: `--wait <seconds>`. `--mangchi <jar>` puts the translation
//! mod in, `--language` and `--translation <file>` tell it what to show. It
//! plays as somebody without an account, so it is for tests alone.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use moru_launcher::{
    CancellationToken, Config, Door, Error, Event, Instance, Launcher, Level, LoaderKind,
    LoaderVersion, Mangchi, Play, Player, Stage, Version, Window,
};

/// How long a picture waits for a title screen that never comes.
const LONGEST: Duration = Duration::from_secs(400);
/// How long it may take to close.
const PATIENCE: Duration = Duration::from_secs(20);
/// The title fades in after the last thing the log says.
const FADING: u64 = 6;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let mut words = Vec::new();
    let mut options = HashMap::new();
    let mut all = std::env::args().skip(1);
    while let Some(word) = all.next() {
        match word.strip_prefix("--") {
            Some("no-start") => drop(options.insert("no-start".to_owned(), String::new())),
            Some(name) => drop(options.insert(name.to_owned(), all.next().unwrap_or_default())),
            None => words.push(word),
        }
    }
    let [folder, version @ ..] = &words[..] else {
        eprintln!("play <folder> <game> [<loader> [<version>]]");
        return Ok(());
    };
    let jar = options.get("mangchi").map(PathBuf::from);
    let mangchi = jar.map(|jar| Mangchi {
        jar,
        files: None,
        fonts: None,
    });
    let launcher = Launcher::new(Config {
        mangchi,
        ..Config::new(folder, "moru-gg/moru-app/tests (moru.gg)")
    })?;
    let fading = options.get("wait").and_then(|wait| wait.parse().ok());
    let fading = Duration::from_secs(fading.unwrap_or(FADING));
    let cancel = CancellationToken::new();
    let mut instance = match (options.get("pack"), version) {
        (Some(id), _) => launcher.instance(id).await?,
        (None, [game, loader @ ..]) => instance(&launcher, game, loader, &cancel).await?,
        (None, []) => panic!("which version of the game?"),
    };
    if options.contains_key("mangchi") {
        instance.language = options.get("language").cloned();
        let translations = options.get("translation").map(PathBuf::from);
        instance.translations = translations.into_iter().collect();
        instance.wants_mangchi = Some(true);
    }
    if !options.contains_key("pack") {
        instance.window = Some(Window::Size {
            width: 1280,
            height: 720,
        });
    }
    launcher.save(&instance).await?;
    let version = instance.version();
    let began = Instant::now();
    let last = Mutex::new((Instant::now(), None));
    let tell = |stage: Stage| {
        let mut last = last.lock().unwrap();
        if last.1.is_none() || last.0.elapsed() > Duration::from_secs(2) {
            println!("[{:6.2}] {stage:?}", began.elapsed().as_secs_f64());
            *last = (Instant::now(), Some(stage));
        }
    };
    let languages = ["ko_kr".to_owned()];
    launcher
        .install(&version, &languages, &tell, &cancel)
        .await?;
    let took = began.elapsed().as_secs_f64();
    println!("[{took:6.2}] installed {version:?}");
    if options.contains_key("no-start") {
        return Ok(());
    }

    let play = Play {
        player: Player::for_tests("Moru"),
        door: options
            .get("world")
            .cloned()
            .map_or(Door::Title, Door::World),
    };
    let began = Instant::now();
    let running = launcher.play(&instance.id, &play, &tell, &cancel).await?;
    let took = began.elapsed().as_secs_f64();
    println!("[{took:6.2}] started as {}", running.pid);
    if let Some(error) = &running.without_mangchi {
        println!("[mangchi] {error}");
    }
    println!("[folder] {}", launcher.game_folder(&instance).display());

    let ready = tokio::sync::Notify::new();
    let control = running.control.clone();
    let hear = |event| match event {
        Event::Line(line) => {
            if line.level.is_none_or(|level| level >= Level::Warn) {
                println!("         {}", line.text.lines().next().unwrap_or_default());
            }
        }
        event => {
            println!("[{:6.2}] {event:?}", began.elapsed().as_secs_f64());
            if event == Event::Ready {
                ready.notify_one();
            }
        }
    };
    let picture = async {
        let Some(picture) = options.get("picture") else {
            return std::future::pending().await;
        };
        let seen = tokio::time::timeout(LONGEST, ready.notified()).await;
        if seen.is_ok() {
            tokio::time::sleep(fading).await;
        }
        let taken = Command::new("import")
            .args(["-window", "root", picture])
            .status();
        println!("[picture] {picture}: {taken:?}");
        println!("[memory] {:?} MB", control.memory_mb().await);
        println!("[close] asked: {}", control.ask_to_close().await);
        tokio::time::sleep(PATIENCE).await;
        println!("[close] by force");
        control.kill().await;
        std::future::pending::<()>().await;
    };
    let end = tokio::select! {
        end = running.follow(&hear) => end?,
        () = picture => unreachable!("only the game ends it"),
    };
    println!("[{:6.2}] {end:?}", began.elapsed().as_secs_f64());
    Ok(())
}

/// A pack with nothing but the version, the one of the last time if there is
/// one, so that a second start is one.
async fn instance(
    launcher: &Launcher,
    game: &str,
    loader: &[String],
    cancel: &CancellationToken,
) -> Result<Instance, Error> {
    let loader = match loader {
        [] => None,
        [kind, version @ ..] => {
            let kind = LoaderKind::parse(kind).expect("fabric, quilt, forge or neoforge");
            let version = match version {
                [version, ..] => version.clone(),
                [] => {
                    let known = launcher.loader(kind, game, cancel).await?;
                    known.recommended.expect("a loader for this version")
                }
            };
            Some(LoaderVersion { kind, version })
        }
    };
    let version = Version {
        game: game.to_owned(),
        loader,
    };
    let mut known = launcher.instances().await?.all.into_iter();
    if let Some(instance) = known.find(|instance| instance.version() == version) {
        return Ok(instance);
    }
    let loader = version.loader.as_ref();
    let loader = loader.map_or("", |loader| loader.kind.name());
    let instance = Instance::new(format!("{game} {loader}").trim(), &version)?;
    launcher.save(&instance).await?;
    Ok(instance)
}
