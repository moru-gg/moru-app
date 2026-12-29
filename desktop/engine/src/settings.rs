//! What is remembered of the person's ways from one time to the next, in a file beside the packs.

mod advanced;
pub(crate) use advanced::{Advanced, work as role_work};
mod folder;
mod inherited;
mod javas;
mod screen;
mod trash;
mod ways;
mod words;

pub(crate) use words::EXPIRED;

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use moru_frame::Side;
use moru_home::data::{CardSize, Orders};
use moru_launcher::{Defaults, Limits};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

pub use screen::settings;
pub use ways::{InForce, JavaShown, Memory, NoGood};

pub(crate) use folder::PackFolder;
pub(crate) use javas::{Javas, called};
pub(crate) use screen::{arguments_of, line_of};
pub(crate) use trash::Trash;
pub(crate) use ways::{Ways, frame_of, kept_variables, shown_variables, window_of};

use crate::ground::threads;

const FILE: &str = "settings.json";

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub is_light: bool,
    /// `ko` or `en`. None: what moru 2 spoke, or what the system does.
    pub language: Option<String>,
    /// Where the window was the last time.
    pub window: Option<Spot>,
    /// It stays while a game runs.
    pub keeps_window: bool,
    /// Packs go to the official launcher, though somebody has signed in here who could play them.
    pub plays_officially: bool,
    /// How packs start that have nothing of their own.
    pub packs: Defaults,
    /// What only somebody who knows about it changes is unfolded.
    pub shows_all: bool,
    /// Javas that aren't where they usually are.
    pub javas: Vec<PathBuf>,
    /// What is on its way is shown with its steps and files.
    pub details_downloads: bool,
    /// Folders with packs of other launchers that aren't where they usually are.
    pub folders: Vec<PathBuf>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    inherited_folders: bool,
    /// What moru may take of the network.
    pub limits: Limits,
    /// The packs have gone to another folder, and nobody has been told that they are there.
    pub has_moved: bool,
    /// What comes first among the packs.
    pub packs_order: Orders,
    pub card_size: CardSize,
    /// Where somebody was the last time. None before the first question is answered.
    pub side: Option<Side>,
    /// AIs that this computer is signed in to, and that shan't translate here.
    pub left_ais: Vec<String>,
    /// Versions of the game that do without their music: somebody has stopped it, and hasn't started one of them since.
    pub silent_games: Vec<String>,
    /// What a newer moru wrote and this one doesn't know.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// In the points of the screen it was on. On Windows each screen has its own, and the same place may be on two of them.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub is_maximized: bool,
    #[serde(default)]
    pub screen: Option<Uuid>,
}

/// The settings and their file. Clones are the same settings.
#[derive(Clone)]
pub struct Kept(Arc<Inner>);

struct Inner {
    file: PathBuf,
    is_new: bool,
    now: Mutex<Settings>,
    /// Held by whoever writes the file, so that nobody puts something older over it.
    writing: Mutex<()>,
}

fn hold<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kept {
    pub fn read(root: &Path) -> Self {
        let file = root.join(FILE);
        let read = fs::read(&file).map(|text| serde_json::from_slice(&text));
        let is_new = read.is_err();
        let mut now = match read {
            Ok(Ok(settings)) => settings,
            Ok(Err(error)) => {
                log::warn!("{}: {error}", file.display());
                Settings::default()
            }
            Err(_) => Settings::default(),
        };
        if !now.inherited_folders {
            let moved = moru_launcher::Launcher::moved_from(root);
            let data = crate::workbench::data_folder(root, &moved);
            match inherited::folders(&data, &mut now) {
                Ok(true) => {
                    if let Err(error) = write(&file, &now) {
                        log::warn!("the inherited launcher folders could not be kept: {error}");
                    }
                }
                Ok(false) => {}
                Err(error) => log::warn!("the earlier launcher folders could not be read: {error}"),
            }
        }
        Self(Arc::new(Inner {
            file,
            is_new,
            now: Mutex::new(now),
            writing: Mutex::default(),
        }))
    }

    /// Whether nothing was kept when the program started, as it is the first time.
    pub fn is_new(&self) -> bool {
        self.0.is_new
    }

    pub fn now(&self) -> Settings {
        hold(&self.0.now).clone()
    }

    pub(crate) fn with<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(&hold(&self.0.now))
    }

    /// Changes them, and has that written when it is something new.
    pub fn change(&self, change: impl FnOnce(&mut Settings)) {
        let is_new = {
            let mut now = hold(&self.0.now);
            let before = now.clone();
            change(&mut now);
            *now != before
        };
        if is_new {
            let kept = self.clone();
            threads().spawn_blocking(move || kept.write());
        }
    }

    /// At once: for the moment when the program ends.
    pub fn write(&self) {
        let _writing = hold(&self.0.writing);
        let now = self.now();
        if let Err(error) = write(&self.0.file, &now) {
            log::warn!("{}: {error}", self.0.file.display());
        }
    }
}

fn write(file: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("part");
    fs::write(&part, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(part, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_newer_moru_wrote_stays() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        fs::write(&file, r#"{ "isLight": true, "shine": { "on": 1 } }"#).unwrap();
        let kept = Kept::read(folder.path());
        assert!(!kept.is_new());
        assert!(kept.now().is_light);
        kept.change(|settings| settings.folders.push("/packs".into()));
        kept.write();
        let written: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(written["shine"]["on"], 1);
        assert_eq!(written["folders"][0], "/packs");
        assert_eq!(Kept::read(folder.path()).now(), kept.now());
    }

    #[test]
    fn a_broken_file_is_as_good_as_none() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{ \"isLight\": tr").unwrap();
        assert_eq!(Kept::read(folder.path()).now(), Settings::default());
    }
}
