//! The design's own packs, and what its buttons do to them.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{Going, words as common};

use crate::data::{Act, Library, Pack, Puts, Source, Spoken, State};

pub struct Sample {
    library: Arc<Library>,
}

impl Default for Sample {
    fn default() -> Self {
        Self::of(30)
    }
}

impl Sample {
    /// Those of somebody who has collected them in three launchers for years: names of every length, pictures of every shape,
    /// and some without any.
    pub fn many() -> Self {
        let mut many = Self::of(0);
        many.library_mut().packs = serde_json::from_str(include_str!("../fixtures/many.json"))
            .expect("the sample data fits");
        many
    }

    /// So many packs. After the last there is they begin again, by other names.
    pub fn of(count: usize) -> Self {
        let mine: Vec<Pack> = serde_json::from_str(include_str!("../fixtures/mine.json"))
            .expect("the sample data fits");
        let packs = (0..count).map(|ix| {
            let mut pack = mine[ix % mine.len()].clone();
            if ix >= mine.len() {
                pack.id = format!("{}-{ix}", pack.id).into();
                pack.worked = Some(ix as u32);
                if let Some(theirs) = &mut pack.theirs {
                    theirs.place = pack.id.clone();
                }
            }
            pack
        });
        Self {
            library: Arc::new(Library {
                packs: packs.collect(),
                language: common::KOREAN.into(),
                ..Library::default()
            }),
        }
    }

    pub fn library_mut(&mut self) -> &mut Library {
        Arc::make_mut(&mut self.library)
    }

    pub fn pack_mut(&mut self, id: &str) -> &mut Pack {
        self.library_mut()
            .packs
            .iter_mut()
            .find(|pack| pack.id == id)
            .expect("the sample has this pack")
    }
}

impl Source for Sample {
    fn library(&self) -> Arc<Library> {
        self.library.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::Play(id) => self.pack_mut(&id).state = State::Running("00:00".into()),
            Act::GoOn(id) => {
                if let Some(translating) = &mut self.pack_mut(&id).translating {
                    translating.now = Going::Running;
                }
            }
            Act::PutFree(id) => {
                let pack = self.pack_mut(&id);
                let percent = pack.offer.take().and_then(|offer| offer.percent);
                pack.puts = Some(Puts::Done);
                if let (Some(spoken), Some(percent)) = (&mut pack.spoken, percent) {
                    *spoken = Spoken { percent, left: 596 };
                }
            }
            Act::Memory(id, gigabytes) => {
                let memory = &mut self.pack_mut(&id).memory;
                memory.is_own = gigabytes.is_some();
                memory.gigabytes = gigabytes.or(memory.gigabytes);
            }
            Act::Group(id, group) => self.pack_mut(&id).group = group,
            Act::Remove(id) => self.library_mut().packs.retain(|pack| pack.id != id),
            Act::Order(side, by) => self.library_mut().orders.put(side, by),
            Act::Size(size) => self.library_mut().card_size = size,
            Act::Result(_)
            | Act::OpenFolder(..)
            | Act::Duplicate(_)
            | Act::Link(_)
            | Act::LookAgain => {}
        }
        None
    }
}
