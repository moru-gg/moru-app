//! The design's own data, and what its buttons do to it.

use std::{collections::HashMap, sync::Arc};

use gpui::SharedString;
use moru_frame::Closing;

use crate::{
    data::{Act, App, Download, File, Source, State},
    details::List,
};

/// How many files come at once in the design, which names only the first of them.
const AT_ONCE: usize = 63;

pub struct Sample {
    downloads: Arc<[Download]>,
    is_detailed: bool,
    /// Which files are looked at, where that isn't the first list with something in it.
    pub list: Option<List>,
}

/// What there is in one of the design's states.
fn drawn(state: &str) -> Arc<[Download]> {
    let drawn = include_str!("../fixtures/downloads.json");
    let mut drawn: HashMap<String, Vec<Download>> =
        serde_json::from_str(drawn).expect("the fixture is checked in");
    let mut downloads = drawn.remove(state).expect("the design has such a state");
    for download in &mut downloads {
        let now = &mut download.files.now;
        if now.len() > 1 {
            let one_more = File {
                name: SharedString::default(),
                bytes: 0,
                of_bytes: 1,
            };
            now.resize(if state == "crowd" { 12 } else { AT_ONCE }, one_more);
        }
    }
    downloads.into()
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            downloads: drawn("busy"),
            is_detailed: false,
            list: None,
        }
    }
}

impl Sample {
    pub fn show(&mut self, state: &str) {
        self.downloads = drawn(state);
    }

    /// With its steps and files.
    pub fn unfold(&mut self) {
        self.is_detailed = true;
    }

    /// Whether Mangchi goes into the one that has just come is still to be said.
    pub fn offers_mangchi(&mut self) {
        self.show("done");
        self.change("prominence", |download| {
            download.mangchi = Some(moru_frame::Offer {
                to: "한국어".into(),
                is_translated: false,
            });
        });
    }

    /// A pack was being started, and was given up.
    pub fn closes(&mut self, closing: Closing) {
        self.show("launching");
        for download in Arc::make_mut(&mut self.downloads) {
            download.closing = Some(closing);
        }
    }

    fn change(&mut self, id: &str, change: impl FnOnce(&mut Download)) {
        let downloads = Arc::make_mut(&mut self.downloads);
        if let Some(download) = downloads.iter_mut().find(|download| &*download.id == id) {
            change(download);
        }
    }
}

impl Source for Sample {
    fn downloads(&self) -> Arc<[Download]> {
        self.downloads.clone()
    }

    fn is_detailed(&self) -> bool {
        self.is_detailed
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        let turn = |sample: &mut Self, from: State, to: State| {
            for download in Arc::make_mut(&mut sample.downloads) {
                if download.state == from {
                    download.state = to.clone();
                }
            }
        };
        match act {
            Act::Pause(id) => self.change(&id, |download| download.state = State::Paused),
            Act::PauseAll => turn(self, State::Active, State::Paused),
            Act::Resume(id) | Act::Retry(id) | Act::First(id) => {
                self.change(&id, |download| download.state = State::Active);
            }
            Act::ResumeAll => turn(self, State::Paused, State::Active),
            Act::Cancel(id) | Act::ForceStop(id) => {
                let rest = self.downloads.iter().filter(|download| download.id != id);
                self.downloads = rest.cloned().collect();
            }
            Act::OpenPage(id, name) => self.change(&id, |download| {
                if let State::ByHand(by_hand) = &mut download.state {
                    for file in by_hand.files.iter_mut().filter(|file| file.name == name) {
                        file.is_here = true;
                    }
                }
            }),
            Act::UseApp(id) => self.change(&id, |download| {
                if let State::ByHand(by_hand) = &mut download.state {
                    by_hand.app = App::AtWork;
                }
            }),
            Act::Mangchi(id, _) => self.change(&id, |download| download.mangchi = None),
            Act::Detail(is_detailed) => self.is_detailed = is_detailed,
            Act::Play(_) | Act::ChangeFolder(_) | Act::EmptyCache => {}
        }
        None
    }
}
