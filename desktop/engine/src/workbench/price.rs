//! What translating a few mods of a pack takes, for the page where they are picked. The translator says it, as it does on the
//! page where the translation begins: nobody should see another number there.

use std::collections::BTreeSet;

use gpui::Context;
use moru_rate::data::{Of, Price};
use moru_workbench::{
    data::{Offer, PayerKind},
    figures,
};
use translator::ScopePreview;

use super::{
    Only,
    looking::{both, usual_preset},
    say,
};
use crate::{Changed, Engine};

/// What somebody has picked on the page of a pack.
pub(super) struct Picked {
    page: String,
    of: BTreeSet<Of>,
    price: Price,
    /// When it was asked for last, by the number everything has that is looked at.
    asked: u64,
    /// The pack is looked at for this alone.
    looks: bool,
}

impl Engine {
    /// What is picked on which page, and what it takes.
    pub(crate) fn price_of_picked(&self) -> Option<(String, BTreeSet<Of>, Price)> {
        let picked = self.translating.picked.as_ref()?;
        Some((picked.page.clone(), picked.of.clone(), picked.price.clone()))
    }

    /// Works out what translating these would take. None of them: nobody wants to know any more.
    pub(crate) fn price_parts(&mut self, id: &str, of: BTreeSet<Of>, cx: &mut Context<Self>) {
        let translating = &mut self.translating;
        let before = translating.picked.take().filter(|picked| picked.page == id);
        let looks = before.is_some_and(|picked| picked.looks);
        let look = translating.look.as_ref().filter(|look| look.page == id);
        let (is_there, is_reading) = (look.is_some(), look.is_some_and(|look| look.is_reading()));
        if of.is_empty() {
            if looks && is_reading {
                self.leave_look(id);
            }
            return cx.emit(Changed::Translating);
        }
        // What is translated already has the place where the pack would be looked at.
        let is_busy = !is_there && translating.open_job_of(id).is_some();
        translating.picked = Some(Picked {
            page: id.to_owned(),
            of,
            price: if is_busy {
                Price::Unknown
            } else {
                Price::Counting
            },
            asked: 0,
            looks: looks || !is_there,
        });
        if is_there {
            self.price_again(cx);
        } else if !is_busy {
            self.look_for(id, None, None, cx);
            self.look_through(id, cx);
        }
        cx.emit(Changed::Translating);
    }

    /// The pack has been looked at, or something of what goes for all of it is another now.
    pub(super) fn price_again(&mut self, cx: &mut Context<Self>) {
        let bench = self.bench();
        let translating = &mut self.translating;
        let Some(picked) = &mut translating.picked else {
            return;
        };
        let look = translating.look.as_ref();
        let Some(look) = look.filter(|look| look.page == picked.page && !look.is_reading()) else {
            return;
        };
        let only = Only::Parts(picked.of.clone());
        let scope = look.found().and_then(|found| found.only(&only));
        let (Some(bench), Some(scope)) = (bench, scope) else {
            picked.price = Price::Unknown;
            return;
        };
        translating.turn += 1;
        let (turn, (source, target)) = (translating.turn, look.pair());
        picked.asked = turn;
        self.work(
            async move || bench.scope_price(source, target, scope).await,
            cx,
            move |engine, counted, cx| {
                let price = match counted {
                    Ok(counted) => engine.price_of(&counted),
                    Err(error) => {
                        log::info!("nobody knows what a part of it takes: {error}");
                        Price::Unknown
                    }
                };
                let picked = engine.translating.picked.as_mut();
                // Something else is picked by now, or the numbers are others.
                if let Some(picked) = picked.filter(|picked| picked.asked == turn) {
                    picked.price = price;
                    cx.emit(Changed::Translating);
                }
            },
        );
    }

    /// With the AI and in the way that somebody would get without choosing anything.
    fn price_of(&self, counted: &ScopePreview) -> Price {
        let settings = &self.translating.settings;
        let offers = self.offers_of(&counted.offers);
        let chosen = usual_preset(&offers, say::preset(settings.preset));
        let mut both_of = offers.iter().zip(&counted.offers);
        let Some((offer, of)) = both_of.find(|(offer, _)| offer.preset == chosen) else {
            return Price::Unknown;
        };
        let to = say::account(say::provider(&of.crew.translate));
        said(offer, to)
    }
}

/// 「약 2,000~3,200원」, and to whom.
fn said(offer: &Offer, to: gpui::SharedString) -> Price {
    let cost = &offer.cost;
    let word = |word| Price::Known {
        cost: both(|language| say::word(word, language)),
        to: None,
    };
    match (cost.payer.kind, cost.usd) {
        (PayerKind::Free, _) => word(say::FREE),
        (PayerKind::Plan, _) => word(say::NOT_MORE),
        (PayerKind::Key | PayerKind::Organization, None) => Price::Unknown,
        (PayerKind::Key | PayerKind::Organization, Some(usd)) => Price::Known {
            cost: both(|language| figures::about(usd, language)),
            to: Some(to),
        },
    }
}
