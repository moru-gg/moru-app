//! What everything else works with: one folder, and the way to the network.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use moru_login::secret::{KeyringBackend, SecretBackend};
use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

use crate::catalog::Answers;
use crate::defaults::Defaults;
use crate::download::{Downloads, Limits};
use crate::error::Error;
use crate::files;
use crate::mangchi::Mangchi;
use crate::platform::Platform;
use crate::process::AsksWindows;
use crate::sites::Sites;
use crate::store::Store;

/// Clones are the same launcher.
#[derive(Clone)]
pub struct Launcher(pub(crate) Arc<Inner>);

/// What it has to be told. There is a key in it, so it is never printed.
#[derive(Clone)]
pub struct Config {
    /// The folder for the packs and everything they share, or the one it was
    /// in before [`Launcher::move_to`].
    pub root: PathBuf,
    /// What the sites hear: a name and a way to reach us.
    pub agent: String,
    /// The mod that shows the translations.
    pub mangchi: Option<Mangchi>,
    /// What opens CurseForge; without it moru does as if there were none.
    pub curseforge_key: Option<String>,
    /// Somebody who answers as CurseForge does, to try what needs its key. Its
    /// files are in `files/` there.
    pub curseforge: Option<String>,
    /// Where a scan keeps what it read of each archive, the translator's as
    /// well as ours.
    pub scans: Option<PathBuf>,
    /// Another address for translations than moru.gg's, to try them out.
    pub words: Option<String>,
    /// One address that answers as all sites do, each in a folder of its own,
    /// to try an installation without any of them.
    pub sites: Option<String>,
    /// How packs start that have no ways of their own.
    pub defaults: Defaults,
    /// What the person allows of his network.
    pub limits: Limits,
    /// Where the accounts keep what nobody else may see: the system's keychain.
    pub secrets: Arc<dyn SecretBackend>,
    /// How a game is asked to close on Windows, which takes unsafe code. None
    /// leaves it to `taskkill`, and that only takes the window of a game up to
    /// 1.12.2 away: it runs on without one and saves nothing.
    pub asks_windows: Option<AsksWindows>,
}

impl Config {
    /// One that has none of what it can do without.
    pub fn new(root: impl Into<PathBuf>, agent: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            agent: agent.into(),
            mangchi: None,
            curseforge_key: None,
            curseforge: None,
            scans: None,
            words: None,
            sites: None,
            defaults: Defaults::default(),
            limits: Limits::default(),
            secrets: Arc::new(KeyringBackend),
            asks_windows: None,
        }
    }
}

pub(crate) struct Inner {
    /// The folder it was told of, with a note when the packs are elsewhere.
    pub first: PathBuf,
    pub root: PathBuf,
    pub mangchi: Option<Mangchi>,
    pub store: Store,
    pub downloads: Downloads,
    pub platform: Platform,
    pub sites: Sites,
    pub scans: Option<PathBuf>,
    pub defaults: RwLock<Arc<Defaults>>,
    pub secrets: Arc<dyn SecretBackend>,
    pub asks_windows: Option<AsksWindows>,
    pub curseforge: Mutex<Answers>,
    /// Two packs may want the same loader, and its installer writes where
    /// both look.
    pub building: tokio::sync::Mutex<()>,
    /// What one count has found, the next one need not look for.
    pub counting: tokio::sync::Mutex<()>,
}

impl Launcher {
    pub fn new(config: Config) -> Result<Self, Error> {
        let sites = config.sites.as_deref();
        let sites = sites.map_or_else(Sites::default, Sites::at);
        Self::with(config, Platform::here(), sites)
    }

    pub(crate) fn with(
        config: Config,
        platform: Platform,
        mut sites: Sites,
    ) -> Result<Self, Error> {
        if let Some(words) = config.words {
            sites.words = words;
        }
        if let Some(curseforge) = config.curseforge {
            sites.curseforge_files = format!("{curseforge}/files");
            sites.curseforge = curseforge;
        }
        // Java runs in other folders than moru, so the way there is a whole one.
        let first = files::absolute(&config.root)?;
        let root = crate::moving::follow(first.clone())?;
        let key = config.curseforge_key.as_deref();
        let curseforge = [&*sites.curseforge, &*sites.curseforge_files];
        let key = key.map(|key| (&curseforge[..], key));
        let mut downloads = Downloads::with_key(&config.agent, key, config.limits)?;
        // Forge's has been seen to take 38 seconds before it sends anything.
        downloads.is_patient_with(&[&sites.forge, &sites.forge_promotions, &sites.neoforge]);
        Ok(Self(Arc::new(Inner {
            first,
            store: Store::new(root.join("store")),
            root,
            mangchi: config.mangchi,
            downloads,
            platform,
            sites,
            scans: config.scans,
            defaults: RwLock::new(Arc::new(config.defaults)),
            secrets: config.secrets,
            asks_windows: config.asks_windows,
            curseforge: Mutex::default(),
            building: tokio::sync::Mutex::new(()),
            counting: tokio::sync::Mutex::new(()),
        })))
    }

    /// How often each host has answered with which status since moru was
    /// opened. 0 is no answer.
    pub fn asked(&self) -> BTreeMap<(String, u16), u32> {
        self.0.downloads.asked()
    }

    /// Where the packs are unless the person moves them. Not in the app's own
    /// data: whoever removes the app keeps the worlds.
    pub fn default_root() -> Option<PathBuf> {
        let home = std::env::home_dir().filter(|home| home.is_absolute())?;
        Some(if cfg!(windows) {
            home.join("moru")
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support/moru-game")
        } else {
            let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
            data.filter(|data| data.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"))
                .join("moru-game")
        })
    }

    pub fn root(&self) -> &Path {
        &self.0.root
    }

    /// The folder it was told of: another one once the packs were moved.
    pub fn first_root(&self) -> &Path {
        &self.0.first
    }

    pub fn store(&self) -> &Store {
        &self.0.store
    }

    /// The person allows more of his network or less, from now on and for what
    /// is under way.
    pub fn limit(&self, limits: Limits) {
        self.0.downloads.limit(limits);
    }

    /// A list from the network, or the one from the last time.
    pub(crate) async fn list<T: DeserializeOwned>(
        &self,
        url: &str,
        name: &str,
        fresh: Duration,
        cancel: &CancellationToken,
    ) -> Result<T, Error> {
        let kept = self.0.store.lists().join(files::single(name)?);
        let list = self.0.downloads.document(url, &kept, fresh, cancel).await?;
        files::json(&list.bytes, url)
    }
}
