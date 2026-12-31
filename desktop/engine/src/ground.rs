//! What the engine stands on: the folder with the packs, the way to the network, and threads that aren't the window's.

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use moru_launcher::{Config, Error, Launcher};
use moru_web_client::{Site, WebClient};
use tokio::{
    runtime::{Builder, Handle, Runtime},
    sync::oneshot,
    task,
};

use crate::{
    closes::ASKS_WINDOWS, curseforge_key::curseforge_key, mangchi, settings::Kept,
    workbench::data_folder,
};

/// What the sites hear: a name and a way to reach us.
pub(crate) const AGENT: &str =
    concat!("moru-gg/moru-app/", env!("CARGO_PKG_VERSION"), " (moru.gg)");

/// Never put down: what a download has written is good for the next time, and nobody waits for it when the window closes.
static THREADS: LazyLock<Runtime> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .thread_name("moru-engine")
        .enable_all()
        .build()
        .expect("a computer that opens a window has threads")
});

/// Threads that only wait for what the others do. There are never more than so many of a kind: were they the same, enough
/// of them could wait at once that none is left to do anything, and all of moru would stand still for good.
static WAITING: LazyLock<Runtime> = LazyLock::new(|| {
    Builder::new_current_thread()
        .thread_name("moru-waits")
        .build()
        .expect("a computer that opens a window has threads")
});

pub(crate) fn threads() -> &'static Handle {
    THREADS.handle()
}

/// Does `work` on a thread of its own. The future is made there and stays there, so it may hold on to what can't be sent.
/// What there can be hundreds of at once, and can be sent, goes to [`threads`] instead.
pub(crate) fn spawn<Done: Send + 'static>(
    work: impl AsyncFnOnce() -> Done + Send + 'static,
) -> task::JoinHandle<Done> {
    WAITING.spawn_blocking(move || threads().block_on(work()))
}

/// Where translations are looked up and shared, and where a newer moru comes from: moru.gg, or whoever stands in for it, to
/// try things. Nothing here has another address than this.
pub(crate) static SITE: LazyLock<Site> = LazyLock::new(|| {
    let site = Site::told(env!("CARGO_PKG_VERSION"));
    if !site.takes_uploads() {
        log::info!(
            "this moru uploads nothing: it isn't built for that, and MORU_SITE names no site"
        );
    } else if !site.is_moru() {
        log::info!("{} stands in for moru.gg", site.address());
    }
    site
});

pub(crate) fn site() -> WebClient {
    WebClient::of(&SITE, env!("CARGO_PKG_VERSION"), None).expect("the version is one")
}

/// A preview has one of its own, with its translations in it as well, as the usual ones are the usual moru's.
fn usual() -> Option<PathBuf> {
    let root = Launcher::default_root();
    match cfg!(feature = "preview") {
        true => root.map(|root| root.with_file_name("moru-preview")),
        false => root,
    }
}

/// Where the program writes down what it does: beside itself, or where temporary files go if that can't be written to. On a
/// Mac the program is in a folder that is signed and goes with each update, and logs have one of their own.
pub fn log_files() -> impl Iterator<Item = PathBuf> {
    let usual = if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Logs/moru.log"))
    } else {
        let program = std::env::current_exe().ok();
        program.map(|program| program.with_extension("log"))
    };
    usual
        .into_iter()
        .chain([std::env::temp_dir().join("moru.log")])
}

pub struct Ground {
    folder: PathBuf,
    launcher: oneshot::Receiver<Result<Launcher, Error>>,
    settings: Kept,
}

/// What there is once the folder with the packs is open. It isn't when it can't be reached.
pub type Opened = Result<(Launcher, Kept), Error>;

impl Ground {
    /// The folder with everything in it; `MORU_ROOT` is it instead of the usual one.
    pub fn root() -> PathBuf {
        let root = std::env::var_os("MORU_ROOT").map(PathBuf::from);
        root.or_else(usual).unwrap_or_default()
    }

    /// The folder is opened on another thread, while the window is being made; only the settings are there at once, as the
    /// window needs them.
    pub fn at(root: PathBuf) -> Self {
        let settings = Kept::read(&root);
        let (defaults, limits) = (settings.now().packs, settings.now().limits);
        let folder = Launcher::moved_from(&root);
        let data = data_folder(&root, &folder);
        let (opened, launcher) = oneshot::channel();
        std::thread::spawn(move || {
            LazyLock::force(&THREADS);
            // Somebody who answers as CurseForge does, to try what needs its key. The real one is not for him.
            let curseforge = std::env::var("MORU_CURSEFORGE").ok();
            let trial = curseforge.as_ref().map(|_| "trial".to_owned());
            let launcher = Launcher::new(Config {
                defaults,
                limits,
                mangchi: mangchi::lay(&root, data.join(translator::FONTS)),
                // Where translations are taken from instead of moru.gg, to try them.
                words: std::env::var("MORU_WORDS").ok(),
                curseforge_key: trial.or_else(curseforge_key),
                curseforge,
                // What the translator reads of a mod need not be read again to count it.
                scans: Some(data.join(translator::SCANS)),
                asks_windows: ASKS_WINDOWS,
                ..Config::new(root, AGENT)
            });
            // Whoever has closed the window meanwhile doesn't want it any more.
            opened.send(launcher).ok();
        });
        Self {
            folder,
            launcher,
            settings,
        }
    }

    pub fn settings(&self) -> &Kept {
        &self.settings
    }

    /// Where the packs are.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// What there is by now, or itself, to be waited for.
    pub fn ready(mut self) -> Result<Opened, Self> {
        match self.launcher.try_recv() {
            Ok(launcher) => Ok(launcher.map(|launcher| (launcher, self.settings))),
            Err(_) => Err(self),
        }
    }

    /// Takes as long as the disk does.
    pub async fn open(self) -> Opened {
        let launcher = self.launcher.await.expect("nothing in it panics");
        Ok((launcher?, self.settings))
    }
}
