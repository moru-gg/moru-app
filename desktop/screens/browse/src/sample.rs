//! The design's own data, and what its buttons do to it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{NoCurseForge, Site};
use serde::Deserialize;

use crate::data::{Act, Besides, Found, Pack, Query, Source, State};

/// What the loader takes of each, in megabytes.
const LOADER: u32 = 12;

#[derive(Deserialize)]
struct Drawn {
    id: SharedString,
    name: SharedString,
    author: SharedString,
    minecraft: SharedString,
    loader: SharedString,
    version: SharedString,
    mods: u32,
    size_mb: u32,
    translated: bool,
    installed: bool,
}

impl From<Drawn> for Pack {
    fn from(drawn: Drawn) -> Self {
        Self {
            art: Some(format!("packs/{}-cover.webp", drawn.id).into()),
            installed: drawn.installed.then(|| drawn.id.clone()),
            id: drawn.id,
            name: drawn.name,
            author: drawn.author,
            minecraft: vec![drawn.minecraft],
            loaders: vec![drawn.loader],
            version: Some(drawn.version),
            mods: Some(drawn.mods),
            size_mb: Some(drawn.size_mb),
            besides: Some(Besides {
                megabytes: LOADER,
                with_game: false,
            }),
            whole_mb: Some(drawn.size_mb + LOADER),
            is_translated: Some(drawn.translated),
            ..Self::default()
        }
    }
}

pub struct Sample {
    all: Vec<Pack>,
    has_choice: bool,
    query: Query,
    found: Arc<Found>,
    /// Whoever is asked says nothing.
    is_silent: bool,
}

impl Default for Sample {
    fn default() -> Self {
        let all = include_str!("../fixtures/browse.json");
        let all: Vec<Drawn> = serde_json::from_str(all).expect("the fixture is checked in");
        let mut sample = Self {
            all: all.into_iter().map(Pack::from).collect(),
            has_choice: false,
            query: Query::default(),
            found: Arc::default(),
            is_silent: false,
        };
        sample.look();
        sample
    }
}

impl Sample {
    pub fn ask(&mut self, change: impl FnOnce(&mut Query)) {
        change(&mut self.query);
        self.look();
    }

    pub fn become_state(&mut self, state: State) {
        self.is_silent = true;
        Arc::make_mut(&mut self.found).state = state;
    }

    /// CurseForge is open, and looked at.
    pub fn at_curseforge(&mut self) {
        (self.has_choice, self.query.site) = (true, Site::CurseForge);
    }

    /// The same, and it gives nothing.
    pub fn without_curseforge(&mut self, why: NoCurseForge) {
        self.at_curseforge();
        self.become_state(State::Failed);
        Arc::make_mut(&mut self.found).why = Some(why);
    }

    /// Nothing has come yet.
    pub fn know_nothing(&mut self) {
        self.is_silent = true;
        self.found = Arc::new(Found {
            state: State::Looking,
            ..Found::default()
        });
    }

    /// As Modrinth lists them, before anybody has looked into one.
    pub fn know_little(&mut self) {
        for pack in &mut self.all {
            *pack = Pack {
                version: None,
                mods: None,
                size_mb: None,
                besides: None,
                whole_mb: None,
                is_translated: None,
                ..pack.clone()
            };
        }
        self.look();
    }

    /// As many packs as Modrinth has.
    pub fn thousands(&mut self) {
        let few = std::mem::take(&mut self.all);
        self.all = (0..8_000)
            .map(|ix| {
                let mut pack = few[ix % few.len()].clone();
                pack.id = format!("{}-{ix}", pack.id).into();
                pack.name = format!("{} {}", pack.name, ix + 1).into();
                pack
            })
            .collect();
        self.look();
    }

    /// The one that is offered first is on its way.
    pub fn install_first(&mut self) {
        self.act(Act::Install("cobblemon-fabric".into()));
    }

    fn look(&mut self) {
        let query = &self.query;
        let words = query.words.trim().to_lowercase();
        let is_asked_for = |pack: &&Pack| {
            let (minecraft, loader) = (query.minecraft.as_ref(), query.loader.as_ref());
            minecraft.is_none_or(|version| pack.minecraft.contains(version))
                && loader.is_none_or(|loader| pack.loaders.contains(loader))
                && pack.name.to_lowercase().contains(&words)
        };
        let packs: Vec<_> = self.all.iter().filter(is_asked_for).cloned().collect();
        self.found = Arc::new(Found {
            total: packs.len(),
            packs,
            ..Found::default()
        });
    }
}

impl Source for Sample {
    fn has_choice(&self) -> bool {
        self.has_choice
    }

    fn query(&self) -> Query {
        self.query.clone()
    }

    fn found(&self) -> Arc<Found> {
        self.found.clone()
    }

    fn minecrafts(&self) -> Arc<[SharedString]> {
        ["26.4.1", "26.3", "1.21.1", "1.20.1"]
            .map(SharedString::new_static)
            .into()
    }

    fn picture(&self, name: &SharedString) -> Option<SharedString> {
        Some(name.clone())
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::Look(query) => {
                self.query = query;
                if !self.is_silent {
                    self.look();
                }
            }
            Act::More | Act::LookInto(_) => {}
            Act::Install(id) => {
                if let Some(pack) = self.all.iter_mut().find(|pack| pack.id == id) {
                    pack.coming = true;
                    self.look();
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_add_up() {
        let names = |sample: &Sample| -> Vec<SharedString> {
            let packs = sample.found.packs.iter();
            packs.map(|pack| pack.id.clone()).collect()
        };
        let mut sample = Sample::default();
        assert_eq!(sample.found.total, 10);
        sample.ask(|query| {
            query.loader = Some("Fabric".into());
            query.words = "BETTER".into();
        });
        assert_eq!(names(&sample), ["better-mc-fabric-bmc2"]);
        sample.ask(|query| query.minecraft = Some("26.4.1".into()));
        assert_eq!(names(&sample), [""; 0]);
    }
}
