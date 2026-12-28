//! The design's own data, and what its buttons do to it.

use std::sync::Arc;

use gpui::SharedString;

use crate::data::{Act, Choices, Kind, Loader, Source, Trouble, Work};

pub struct Sample {
    choices: Arc<Choices>,
    loaders: Arc<[Loader]>,
}

impl Default for Sample {
    fn default() -> Self {
        let loader = |kind: Kind, version: &'static str| Loader {
            kind,
            version: version.into(),
        };
        let versions = ["1.21.1", "1.20.1", "26.4.1", "26.3", "26.4", "1.21.11"];
        Self {
            choices: Arc::new(Choices {
                minecraft: versions.map(Into::into).into(),
                work: Work::None,
            }),
            loaders: Arc::new([
                loader(Kind::Fabric, "0.19.3"),
                loader(Kind::Forge, "52.1.0"),
                loader(Kind::NeoForge, "21.1.215"),
            ]),
        }
    }
}

impl Sample {
    pub fn set_work(&mut self, work: Work) {
        Arc::make_mut(&mut self.choices).work = work;
    }

    pub fn failure() -> Work {
        Work::Failed {
            why: Trouble::Offline,
            details: "GET https://meta.fabricmc.net/v2/versions/loader/1.21.1 failed (network unreachable)"
                .into(),
        }
    }
}

impl Source for Sample {
    fn choices(&self) -> Arc<Choices> {
        self.choices.clone()
    }

    fn loaders(&self, _: &str) -> Option<Arc<[Loader]>> {
        Some(self.loaders.clone())
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.set_work(match act {
            Act::Make(_) => Work::Making,
            Act::Retry => Work::None,
        });
        None
    }
}
