//! The translations of a pack that people have shared on moru.gg, and showing another one than the best.

use gpui::{Context, SharedString};
use moru_launcher::{CancellationToken, Choice, Error, Instance, Launcher, Maker, WithMangchi};
use moru_pack::data::{State, Translation, Way};

use crate::{Changed, Engine, Pack, shared::Offer};

pub(super) struct Voices {
    pub state: State,
    /// The mod is in the pack and switched on, or comes in as soon as there is something for it to show.
    has_the_mod: bool,
    /// The best first: that is the one the game shows as long as nobody has chosen.
    all: Vec<Choice>,
}

impl Default for Voices {
    fn default() -> Self {
        Self {
            state: State::Looking,
            has_the_mod: false,
            all: Vec::new(),
        }
    }
}

/// So many of so many, in percent.
fn share((of, works): (u32, u32)) -> Option<u8> {
    (of > 0).then(|| (works.min(of) * 100 / of) as u8)
}

fn show(choice: &Choice) -> Translation {
    let reviews = choice.reviews.as_ref().filter(|reviews| reviews.count > 0);
    let said = reviews.map(|reviews| (reviews.count, reviews.works));
    Translation {
        id: choice.id.clone().into(),
        by: choice.uploader.clone().map(Into::into),
        way: Some(match choice.by {
            Maker::Hand => Way::Hand,
            Maker::Model => Way::Ai,
        }),
        model: None,
        version: choice.version.clone().into(),
        note: None,
        rating: reviews.map(|reviews| reviews.stars),
        reviews: reviews.map(|reviews| reviews.count),
        works: said.or(choice.checks).and_then(share),
        downloads: None,
        date: (!choice.date.is_empty()).then(|| choice.date.clone().into()),
        translated: None,
        lines: u32::try_from(choice.lines).ok(),
    }
}

/// One whose files can go in. Today's moru.gg says no more of it.
fn offered(offer: &Offer) -> Translation {
    Translation {
        id: offer.id.clone().into(),
        by: None,
        way: None,
        model: None,
        version: offer.version.clone().into(),
        note: None,
        rating: None,
        reviews: None,
        works: None,
        downloads: Some(offer.downloads),
        date: None,
        translated: None,
        lines: offer.lines.and_then(|lines| u32::try_from(lines).ok()),
    }
}

impl Voices {
    /// Whether it is the mod that shows them.
    pub fn is_by_mod(&self) -> bool {
        !self.all.is_empty()
    }

    /// Whether the mod has this one, and shows it as soon as it is told to.
    pub fn has(&self, id: &str) -> bool {
        self.all.iter().any(|choice| choice.id == id)
    }

    pub fn shown(&self) -> Vec<Translation> {
        self.all.iter().map(show).collect()
    }

    pub fn chosen(&self) -> Option<SharedString> {
        let chosen = self.all.iter().find(|choice| choice.is_chosen);
        let shown = chosen.or(self.all.first())?;
        Some(shown.id.clone().into())
    }
}

/// What was found out about a pack: whether it has the mod, and which translations that could show.
type Found = (bool, Result<Vec<Choice>, Error>);

impl Engine {
    pub(crate) fn has_the_mod(&self, id: &str) -> bool {
        self.page(id).is_some_and(|page| page.voices.has_the_mod)
    }

    /// Whether the mod can show this translation of moru.gg's at once, also in a game that runs.
    pub(crate) fn mod_has(&self, id: &str, translation: &str) -> bool {
        let page = self.page(id);
        self.shows_by_mod(id) && page.is_some_and(|page| page.voices.has(translation))
    }

    /// Those whose files can go in.
    pub(super) fn shown_offers(&self, id: &str) -> Vec<Translation> {
        let offers = self.translations_offered(id).unwrap_or_default();
        offers.iter().map(offered).collect()
    }

    pub(super) fn state_of_offers(&self, id: &str, cx: &gpui::App) -> State {
        match self.translations_offered(id) {
            Some(_) => State::Here,
            None if self.asked_in_vain(id) => State::Failed,
            None if self.translating.is_settled() && !self.translating.finds_shared() => {
                State::Here
            }
            // There is nothing to translate into in English, and nobody asks about a pack of one's own.
            None if !moru_frame::is_korean(cx) || !self.is_on_a_site(id) => State::Here,
            None => State::Looking,
        }
    }

    /// The one that is in the pack.
    pub(super) fn offer_in(&self, pack: &Pack) -> Option<SharedString> {
        let note = pack.note.as_ref().filter(|note| note.is_in)?;
        Some(note.meant.id.clone().into())
    }

    /// Asks which translations there are of a pack.
    pub(crate) fn find_translations(&mut self, id: &str, cx: &mut Context<Self>) {
        self.find_shared(id, cx);
        let languages = self.languages(cx);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                let has_the_mod = match launcher.with_mangchi(&record).await {
                    WithMangchi::Wanted { .. } => true,
                    WithMangchi::Theirs => launcher.has_mangchi(&record).await,
                    WithMangchi::Unsupported | WithMangchi::Unasked | WithMangchi::Unwanted => {
                        false
                    }
                };
                let all = match languages.filter(|_| has_the_mod) {
                    Some(languages) => launcher.translations(&record, &languages, &cancel).await,
                    // Nobody would show them.
                    None => Ok(Vec::new()),
                };
                (has_the_mod, all)
            },
            cx,
            |engine, id, (has_the_mod, all): Found, _| {
                let Some(voices) = engine.page_mut(id).map(|page| &mut page.voices) else {
                    return;
                };
                voices.has_the_mod = has_the_mod;
                match all {
                    Ok(all) => {
                        voices.all = all;
                        voices.state = State::Here;
                    }
                    Err(error) => {
                        log::info!("nobody says which translations {id} has: {error}");
                        if voices.all.is_empty() {
                            voices.state = State::Failed;
                        }
                    }
                }
            },
        );
    }

    /// Has a game show this translation of its pack before all others.
    pub(super) fn choose_translation(&mut self, id: &str, choice: &str, cx: &mut Context<Self>) {
        let Some(voices) = self.page_mut(id).map(|page| &mut page.voices) else {
            return;
        };
        let Some(wanted) = voices.all.iter().find(|one| one.id == choice).cloned() else {
            return self.apply_shared(id, Some(choice), cx);
        };
        for one in &mut voices.all {
            one.is_chosen = one.id == choice;
        }
        let (_, into) = self.usual_languages(cx);
        cx.emit(Changed::Page);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                let into = Some(into.as_str());
                launcher.choose(&record, Some(&wanted), into, &cancel).await
            },
            cx,
            |engine, id, chosen: Result<Instance, Error>, cx| match chosen {
                Ok(record) => {
                    if let Some(pack) = engine.pack_mut(id) {
                        pack.record = record;
                    }
                    engine.listen(id, cx);
                    engine.count_soon(id, cx);
                }
                Err(error) => {
                    engine.say(crate::words::error(&error, cx), cx);
                    engine.find_translations(id, cx);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_never_more_than_all() {
        assert_eq!(share((0, 0)), None);
        assert_eq!(share((3, 2)), Some(66));
        assert_eq!(share((2, 5)), Some(100));
    }
}
