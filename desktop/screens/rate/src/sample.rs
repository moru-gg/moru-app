//! The design's own data: the counts of three packs, and the lines of one mod.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use gpui::SharedString;
use moru_frame::Both;

use crate::data::{Act, Line, Lines, Now, Of, Pictures, Price, Rate, Source};

pub const PROMINENCE: &str = "prominence-2-fabric";
/// The same pack, translated into another language.
pub const IN_JAPANESE: &str = "in-japanese";
/// COBBLEVERSE, once the translation from moru.gg is in it.
pub const WITH_ITS_GIFT: &str = "cobbleverse-put";

pub struct Sample {
    pub rate: Option<Arc<Rate>>,
    pub lines: Lines,
    pub now: Now,
    pub pictures: Pictures,
    pub price: Price,
}

impl Default for Sample {
    fn default() -> Self {
        Self::of(PROMINENCE)
    }
}

impl Sample {
    /// The count of a pack, and none where the design has none.
    pub fn of(pack: &str) -> Self {
        let mut rates: BTreeMap<String, Rate> =
            serde_json::from_str(include_str!("../fixtures/rates.json"))
                .expect("the sample data fits");
        let lines: Vec<Line> = serde_json::from_str(include_str!("../fixtures/lines.json"))
            .expect("the sample data fits");
        Self {
            rate: rates.remove(pack).map(Arc::new),
            lines: Lines::Here(lines.into()),
            now: Now::Nothing,
            pictures: Pictures::Unread,
            price: Price::Known {
                cost: Both {
                    ko: "약 2,000~3,200원".into(),
                    en: "about ₩2,000–3,200".into(),
                },
                to: Some("Google".into()),
            },
        }
    }

    pub fn rate_mut(&mut self) -> &mut Rate {
        Arc::make_mut(self.rate.get_or_insert_default())
    }

    /// Nobody has translated anything of it.
    pub fn begin(&mut self) {
        let rate = self.rate_mut();
        rate.kinds.iter_mut().for_each(|kind| kind.count.done = 0);
        rate.parts.iter_mut().for_each(|part| part.count.done = 0);
    }

    /// All of it is translated.
    pub fn finish(&mut self) {
        let rate = self.rate_mut();
        for kind in &mut rate.kinds {
            kind.count.done = kind.count.all;
        }
        rate.parts.clear();
        self.pictures = Pictures::Read;
    }

    /// One kind of it is.
    pub fn finish_first(&mut self) {
        if let Some(kind) = self.rate_mut().kinds.first_mut() {
            kind.count.done = kind.count.all;
        }
    }
}

impl Source for Sample {
    fn rate(&self, _: &str) -> Option<Arc<Rate>> {
        self.rate.clone()
    }

    fn lines(&self, _: &str, _: &Of) -> Lines {
        self.lines.clone()
    }

    fn now(&self, _: &str) -> Now {
        self.now
    }

    fn pictures(&self, _: &str) -> Pictures {
        self.pictures
    }

    fn price(&self, _: &str, _: &BTreeSet<Of>) -> Price {
        self.price.clone()
    }

    fn act(&mut self, _: &str, _: Act) -> Option<SharedString> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packs_kinds_come_to_what_its_page_says() {
        let of = |pack: &str| {
            let rate = Sample::of(pack).rate.expect("there is one");
            let kinds = rate.kinds.iter().map(|kind| kind.count);
            kinds.fold((0, 0), |(done, all), count| {
                (done + count.done, all + count.all)
            })
        };
        assert_eq!(of(PROMINENCE), (29_863, 77_555));
        assert_eq!(of("cobbleverse"), (18_072, 40_175));
        assert_eq!(of(WITH_ITS_GIFT), (39_579, 40_175));
        assert_eq!(of("all-the-mods-10"), (54_667, 189_229));
        assert_eq!(of(IN_JAPANESE), (25_030, 77_555));
    }
}
