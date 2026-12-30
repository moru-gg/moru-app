//! What the design has found on its computer.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{stage::Art, words as common};

use crate::data::{Act, Here, Offered, Popular, Source};

pub struct Sample(Arc<Here>);

impl Default for Sample {
    fn default() -> Self {
        let packs = moru_home::sample::Sample::default();
        let library = moru_home::data::Source::library(&packs);
        let covers = library.packs.iter().filter_map(|pack| pack.cover.clone());
        let covers: Vec<Art> = covers.take(crate::tiles::COUNT).collect();
        let icon = library.packs[0].icon.as_ref();
        Self(Arc::new(Here {
            language: Some(common::KOREAN.into()),
            has_translated: false,
            has_official: true,
            is_dressed: true,
            popular: covers,
            offered: Offered::One(Popular {
                name: "COBBLEVERSE".into(),
                author: "LUMYVERSE".into(),
                icon: icon.map(|icon| icon.path.clone()),
                is_translated: true,
            }),
        }))
    }
}

impl Sample {
    pub fn change(&mut self, change: impl FnOnce(&mut Here)) {
        change(Arc::make_mut(&mut self.0));
    }
}

impl Source for Sample {
    fn here(&self) -> Arc<Here> {
        self.0.clone()
    }

    fn act(&mut self, _: Act) -> Option<SharedString> {
        None
    }
}

/// Everything the questions are about.
#[derive(Default)]
pub struct All {
    pub first: Sample,
    pub packs: moru_home::sample::Sample,
    pub accounts: moru_accounts::sample::Sample,
}

impl All {
    /// Somebody has only what other launchers have.
    pub fn found(&mut self) {
        let packs = &mut self.packs.library_mut().packs;
        packs.retain(|pack| pack.theirs.is_some());
    }

    pub fn has_no_packs(&mut self) {
        self.packs.library_mut().packs.clear();
    }
}
