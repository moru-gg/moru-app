//! The glossary: what somebody wants things to be called. The translator keeps it beside what it knows from moru.gg and
//! the games.

use std::sync::Arc;

use gpui::{App, Context, Entity, SharedString};
use moru_frame::{Desk, Word, words::KEPT};
use moru_workbench::terms::data::{Act, Pack, Source, Term, Terms};
use translator::OwnTerm;

use super::{Bench, say};
use crate::{Ask, Changed, Engine, Shows, connect};

pub fn glossary(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let show = |engine: &Engine, _: &App| {
        let translating = &engine.translating;
        let glossary = &translating.glossary;
        Shown {
            terms: glossary.terms.clone(),
            is_unreadable: glossary.is_unreadable || translating.trouble.is_some(),
            is_saving: glossary.asks > 0,
        }
    };
    connect::<dyn Source, _>(engine, cx, &[Changed::Translating], show, |shows, ask| {
        Box::new(Glossary { shows, ask })
    })
}

struct Glossary {
    shows: Shows<Shown>,
    ask: Ask,
}

#[derive(PartialEq)]
struct Shown {
    terms: Option<Arc<Terms>>,
    is_unreadable: bool,
    is_saving: bool,
}

impl Source for Glossary {
    fn terms(&self) -> Option<Arc<Terms>> {
        self.shows.now().terms.clone()
    }

    fn is_unreadable(&self) -> bool {
        self.shows.now().is_unreadable
    }

    fn is_saving(&self) -> bool {
        self.shows.now().is_saving
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| engine.act_on_terms(act, cx));
        None
    }
}

/// The glossary as it was read last.
#[derive(Default)]
pub(super) struct Kept {
    terms: Option<Arc<Terms>>,
    is_unreadable: bool,
    /// The packs a term can be for, the one played last first.
    packs: Vec<Pack>,
    /// How many questions have no answer yet.
    asks: usize,
    /// Two were asked at once, and nobody knows which of their answers is the newer one.
    is_mixed: bool,
    /// Somebody came before there was a translator.
    pub is_waited_for: bool,
}

fn shown(own: OwnTerm) -> Term {
    Term {
        source: own.source.into(),
        target: own.target.into(),
        scope: own.scope.into_iter().map(Into::into).collect(),
        pack: own.pack.map(Into::into),
        found: own.found,
        shared: own.shared.map(Into::into),
    }
}

fn own(term: &Term) -> OwnTerm {
    OwnTerm {
        source: term.source.to_string(),
        target: term.target.to_string(),
        scope: term.scope.iter().map(ToString::to_string).collect(),
        pack: term.pack.as_ref().map(ToString::to_string),
        found: term.found,
        shared: None,
    }
}

/// Copies of a pack go by the same name in the glossary: a term is for all of them.
fn packs(called: Vec<Option<String>>, names: Vec<SharedString>) -> Vec<Pack> {
    let mut packs: Vec<Pack> = Vec::with_capacity(names.len());
    for (key, name) in called.into_iter().zip(names) {
        if let Some(key) = key.map(SharedString::from)
            && packs.iter().all(|pack| pack.key != key)
        {
            packs.push(Pack { key, name });
        }
    }
    packs
}

impl Engine {
    fn act_on_terms(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::Come => self.read_terms(cx),
            Act::Set(term, was) => self.set_term(&term, was.as_ref(), KEPT, cx),
            Act::Drop(term) => self.drop_term(term, cx),
        }
    }

    pub(super) fn read_terms(&mut self, cx: &mut Context<Self>) {
        let (from, into) = self.usual_languages(cx);
        let has_bench = self.bench().is_some();
        let glossary = &mut self.translating.glossary;
        glossary.is_waited_for = !has_bench;
        // Those of other languages say nothing about these.
        let of = (from.into(), into.into());
        glossary.terms = glossary.terms.take().filter(|terms| terms.languages == of);
        let packs_here = self.packs().iter().map(|pack| {
            let folder = self.launcher.game_folder(&pack.record);
            (folder, SharedString::from(pack.record.name.clone()))
        });
        let (folders, names): (Vec<_>, Vec<_>) = packs_here.unzip();
        let read = async move |bench: Bench, from, into| {
            let terms = bench.own_terms(from, into).await?;
            Ok((terms, bench.packs_called(folders).await?))
        };
        self.ask_terms(read, cx, move |engine, called, _| {
            engine.translating.glossary.packs = packs(called, names);
        });
    }

    fn set_term(&mut self, term: &Term, was: Option<&Term>, says: Word, cx: &mut Context<Self>) {
        let (term, was) = (own(term), was.map(own));
        let set = async move |bench: Bench, from, into| {
            Ok((bench.set_term(from, into, term, was).await?, ()))
        };
        self.ask_terms(set, cx, move |engine, (), cx| engine.say(says.say(cx), cx));
    }

    fn drop_term(&mut self, term: Term, cx: &mut Context<Self>) {
        let gone = own(&term);
        let drop = async move |bench: Bench, from, into| {
            Ok((bench.drop_term(from, into, gone).await?, ()))
        };
        self.ask_terms(drop, cx, move |engine, (), cx| {
            let words = say::term_removed(&term.source, cx);
            let back = move |engine: &mut Self, cx: &mut Context<Self>| {
                engine.set_term(&term, None, say::UNDONE, cx);
            };
            engine.say_with_undo(words, back, cx);
        });
    }

    /// Asks for the terms, or to change one of them, and shows those there are then.
    fn ask_terms<More: Send + 'static>(
        &mut self,
        ask: impl AsyncFnOnce(Bench, String, String) -> Result<(Vec<OwnTerm>, More), String>
        + Send
        + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, More, &mut Context<Self>) + 'static,
    ) {
        let Some(bench) = self.bench() else { return };
        let (from, into) = self.usual_languages(cx);
        let languages = (from.clone().into(), into.clone().into());
        let glossary = &mut self.translating.glossary;
        glossary.asks += 1;
        glossary.is_mixed |= glossary.asks > 1;
        cx.emit(Changed::Translating);
        self.work(
            async move || ask(bench, from, into).await,
            cx,
            move |engine, answer, cx| {
                engine.translating.glossary.asks -= 1;
                let answer = answer.map(|(terms, more)| {
                    then(engine, more, cx);
                    terms
                });
                let glossary = &mut engine.translating.glossary;
                match answer {
                    Ok(_) if glossary.is_mixed => {}
                    Ok(terms) => {
                        glossary.is_unreadable = false;
                        glossary.terms = Some(Arc::new(Terms {
                            languages,
                            list: terms.into_iter().map(shown).collect(),
                            packs: glossary.packs.clone(),
                        }));
                    }
                    Err(error) => {
                        log::warn!("the glossary can't be read or written: {error}");
                        match glossary.terms {
                            Some(_) => engine.say(say::NO_TERMS.say(cx), cx),
                            None => glossary.is_unreadable = true,
                        }
                    }
                }
                let glossary = &mut engine.translating.glossary;
                if glossary.asks == 0 && std::mem::take(&mut glossary.is_mixed) {
                    return engine.read_terms(cx);
                }
                cx.emit(Changed::Translating);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_term_can_be_for_a_pack_once_however_many_copies_there_are() {
        let called = ["Prominence II", "All the Mods 10", "Prominence II"].map(str::to_owned);
        let mut called: Vec<_> = called.into_iter().map(Some).collect();
        // A folder that says nothing of itself has no name a term could go by.
        called.insert(1, None);
        let names = ["Prominence", "mods", "ATM10", "Prominence (2)"].map(SharedString::from);
        let packs = packs(called, names.into());
        let packs: Vec<_> = packs.iter().map(|pack| (&*pack.key, &*pack.name)).collect();
        assert_eq!(
            packs,
            [
                ("Prominence II", "Prominence"),
                ("All the Mods 10", "ATM10")
            ]
        );
    }
}
