//! Which packs moru.gg has a translation for, so that the first screen can say so. It is asked about one after the other behind
//! everything else, and what it said is good for a day: it answers only so often.

use std::{collections::HashMap, fs, path::Path, time::Duration};

use gpui::Context;
use serde::{Deserialize, Serialize};

use crate::{
    Changed, Engine, ground,
    play::now,
    shared::{self, Offer},
};

const FILE: &str = "offers.json";
/// Between two questions.
const APART: Duration = Duration::from_millis(400);
const DAY: u64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
pub(crate) struct Offered {
    /// Whether what is in the file is known.
    is_read: bool,
    is_asking: bool,
    /// When each was answered.
    at: HashMap<String, u64>,
}

/// What moru.gg said of a pack.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Answer {
    /// In milliseconds since 1970.
    at: u64,
    /// The version of the pack that was here. Others fit another one.
    version: String,
    language: String,
    offers: Vec<Offer>,
}

type Answers = HashMap<String, Answer>;

/// Those that are still good.
fn read(folder: &Path) -> Answers {
    let text = fs::read(folder.join(FILE)).unwrap_or_default();
    let mut answers: Answers = serde_json::from_slice(&text).unwrap_or_default();
    let since = now().saturating_sub(DAY);
    answers.retain(|_, answer| answer.at > since);
    answers
}

fn write(folder: &Path, answers: &Answers) -> std::io::Result<()> {
    let part = folder.join(format!("{FILE}.part"));
    fs::write(&part, serde_json::to_vec(answers)?)?;
    fs::rename(part, folder.join(FILE))
}

impl Engine {
    /// Finds out about every pack of which moru.gg hasn't said anything for a day.
    pub(crate) fn find_all_shared(&mut self, cx: &mut Context<Self>) {
        // Before that nobody knows about which packs, and in which language.
        let is_known = self.knows_packs() && self.translating.finds_shared();
        if !is_known || self.languages(cx).is_none() {
            return;
        }
        if std::mem::replace(&mut self.offered.is_asking, true) {
            return;
        }
        let folder = self.launcher.root().to_owned();
        let is_read = std::mem::replace(&mut self.offered.is_read, true);
        cx.spawn(async move |engine, cx| {
            let of = folder.clone();
            let known = match is_read {
                true => Answers::new(),
                false => ground::spawn(async move || read(&of))
                    .await
                    .unwrap_or_default(),
            };
            let recall = |engine: &mut Self, cx: &mut Context<Self>| {
                if !engine.translating.finds_shared() {
                    return;
                }
                let of = engine.languages(cx).map(|languages| languages.to);
                for (id, answer) in known {
                    let is_it = engine.version_of(&id) == Some(&answer.version);
                    if is_it && of.as_ref() == Some(&answer.language) {
                        engine.shares.recall(id.clone(), answer.offers);
                        engine.look_into_offer(&id, cx);
                        engine.offered.at.insert(id, answer.at);
                    }
                }
            };
            engine.update(cx, recall).ok();
            let mut has_asked = false;
            while let Ok(Some(id)) = engine.update(cx, |engine, cx| engine.ask_about_next(cx)) {
                has_asked = true;
                let is_asked =
                    |engine: &mut Self, _: &mut Context<Self>| engine.shares.is_asked(&id);
                while let Ok(true) = {
                    cx.background_executor().timer(APART).await;
                    engine.update(cx, is_asked)
                } {}
                // No other question is answered either right now. The next time is as good.
                if !matches!(
                    engine.update(cx, |engine, _| engine.asked_in_vain(&id)),
                    Ok(false)
                ) {
                    break;
                }
            }
            let answers = engine.update(cx, |engine, cx| {
                engine.offered.is_asking = false;
                let language = engine.languages(cx)?.to;
                let answers = has_asked.then(|| engine.answers(&language))?;
                let at = answers.iter().map(|(id, answer)| (id.clone(), answer.at));
                engine.offered.at = at.collect();
                Some(answers)
            });
            if let Ok(Some(answers)) = answers {
                let written = ground::spawn(async move || write(&folder, &answers)).await;
                if let Ok(Err(error)) = written {
                    log::warn!("what moru.gg has can't be written down: {error}");
                }
            }
        })
        .detach();
    }

    /// Somebody wants moru to look for them by itself, or not any more. Then nothing stays of what was said.
    pub(crate) fn turn_finding(&mut self, cx: &mut Context<Self>) {
        if self.translating.finds_shared() {
            self.find_all_shared(cx);
        } else {
            self.shares.forget_offers();
            self.offered.at.clear();
            self.forget_free(cx);
            let file = self.launcher.root().join(FILE);
            self.work(async move || fs::remove_file(file), cx, |_, _, _| {});
            cx.emit(Changed::Packs);
            cx.emit(Changed::Page);
        }
        cx.emit(Changed::Catalog);
    }

    /// Packs are translated into another language now, and nothing that was said is about that.
    pub(crate) fn ask_anew(&mut self, cx: &mut Context<Self>) {
        self.shares.forget_offers();
        self.offered.at.clear();
        self.find_all_shared(cx);
    }

    /// As its maker calls it, or the game's where nobody has made it.
    fn version_of(&self, id: &str) -> Option<&str> {
        let record = &self.pack(id)?.record;
        let source = record.source.as_ref();
        Some(source.map_or(&record.game, |source| &source.version_name))
    }

    /// Asks about the first one of which nothing is known. None when there is none, or when nobody wants to know any more.
    fn ask_about_next(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let languages = self.languages(cx);
        let language = languages.filter(|_| self.translating.finds_shared())?.to;
        let mut packs = self.packs().iter().filter(|pack| !pack.is_new());
        let next = packs.find(|pack| {
            let id = pack.id();
            self.translations_offered(id).is_none()
                && !self.shares.is_asked(id)
                && shared::question(&pack.record, &language).is_some()
        })?;
        let id = next.id().to_owned();
        self.find_shared(&id, cx);
        Some(id)
    }

    /// Everything that is known by now.
    fn answers(&self, language: &str) -> Answers {
        let answer = |pack: &crate::Pack| {
            let id = pack.id();
            let answer = Answer {
                at: self.offered.at.get(id).copied().unwrap_or_else(now),
                version: self.version_of(id)?.to_owned(),
                language: language.to_owned(),
                offers: self.translations_offered(id)?.to_vec(),
            };
            Some((id.to_owned(), answer))
        };
        self.packs().iter().filter_map(answer).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_moru_gg_said_is_good_for_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let said = |at: u64| Answer {
            at,
            version: "1.8.1".into(),
            language: "ko_kr".into(),
            offers: vec![Offer {
                id: "a".into(),
                version: "1.8.1".into(),
                fits: Some(true),
                downloads: 12,
                lines: Some(40_446),
                has_lock: true,
            }],
        };
        let all = [
            ("new".to_owned(), said(now() - DAY / 2)),
            ("old".to_owned(), said(now() - DAY - 1)),
        ];
        write(folder.path(), &all.clone().into()).unwrap();
        assert_eq!(read(folder.path()), Answers::from([all[0].clone()]));
        fs::write(folder.path().join(FILE), "{").unwrap();
        assert_eq!(read(folder.path()), Answers::new());
    }
}
