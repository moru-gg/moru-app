//! The design's own data, and what its buttons do to it.

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;

use crate::data::{Act, Pack, Source, Trouble, Work};

pub const CRAFT: &str = "craft-to-exile-2";

pub struct Sample(Arc<Pack>);

impl Default for Sample {
    fn default() -> Self {
        let pack = serde_json::from_str(include_str!("../fixtures/pack.json"))
            .unwrap_or_else(|error| panic!("pack.json: {error}"));
        Self(Arc::new(pack))
    }
}

impl Sample {
    pub fn change(&mut self, change: impl FnOnce(&mut Pack)) {
        change(Arc::make_mut(&mut self.0));
    }

    pub fn failure() -> Work {
        Work::Failed {
            why: Trouble::Forbidden,
            details: r"EACCES: permission denied, open 'C:\Program Files\Craft-to-Exile-2-2.1.4-ko_kr.mrpack'"
                .into(),
        }
    }
}

impl Source for Sample {
    fn pack(&self, _: &str) -> Arc<Pack> {
        self.0.clone()
    }

    fn folder(&self) -> PathBuf {
        std::env::temp_dir()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        let work = match act {
            Act::Look(_) => return None,
            Act::Export { .. } => Work::Exporting { percent: 0 },
            Act::Cancel(_) => Work::None,
        };
        self.change(|pack| pack.work = work);
        None
    }
}
