//! The design's own data, and what its buttons do to it.

use std::{path::Path, sync::Arc};

use gpui::SharedString;
use moru_frame::NoCurseForge;

use crate::data::{Act, Found, Pack, Refusal, Shelf, Source};

pub struct Sample(Arc<Found>);

impl Default for Sample {
    fn default() -> Self {
        let shelves = serde_json::from_str(include_str!("../fixtures/found.json"))
            .unwrap_or_else(|error| panic!("found.json: {error}"));
        Self(Arc::new(Found {
            shelves,
            ..Found::default()
        }))
    }
}

impl Sample {
    pub fn change(&mut self, change: impl FnOnce(&mut Found)) {
        change(Arc::make_mut(&mut self.0));
    }

    pub fn give(&mut self, path: &Path) {
        let name = |name: Option<&std::ffi::OsStr>| -> SharedString {
            let name = name.unwrap_or_default().to_string_lossy();
            name.into_owned().into()
        };
        let is_archive = path.extension().is_some();
        let shelf = match is_archive {
            true => "Prism Launcher ZIP",
            false => "MultiMC",
        };
        let pack = Pack {
            id: path.to_string_lossy().into_owned().into(),
            name: name(path.file_stem()),
            minecraft: "1.20.1".into(),
            loader: "Fabric".into(),
            is_given: true,
            is_archive,
        };
        self.change(|found| {
            let shelf = Shelf {
                name: shelf.into(),
                packs: vec![pack],
            };
            found.shelves.insert(0, shelf);
        });
    }

    pub fn refuse(&mut self) {
        let details = "manifest.json: the mods are named by projectID and fileID";
        self.change(|found| found.refused = Some((Refusal::CurseForgeArchive, details.into())));
    }

    pub fn go_unanswered(&mut self) {
        let file = "All the Mods 10-4.14.zip".into();
        let why = Refusal::NoAnswer(NoCurseForge::Busy, file);
        let details = "too-often: CurseForge was asked too often";
        self.change(|found| found.refused = Some((why, details.into())));
    }
}

impl Source for Sample {
    fn found(&self) -> Arc<Found> {
        self.0.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::Begin(paths) | Act::Look(paths) => {
                for path in paths {
                    self.give(&path);
                }
            }
            Act::Import { .. } => {}
        }
        None
    }
}
