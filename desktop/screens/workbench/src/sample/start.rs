//! What the buttons do to a pack that is looked at, and before it begins.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::ByName;

use super::Sample;
use crate::{
    data::{
        Act, Blocked, Cost, Draft, Instead, Looked, Purpose, Scope, Span, Stage, Start, Usually,
    },
    scope::lines_in,
};

impl Sample {
    pub(super) fn act_on_check(&mut self, act: Act) -> Option<SharedString> {
        let Stage::Check(check) = &mut self.stage else {
            return None;
        };
        let check = Arc::make_mut(check);
        match act {
            Act::SetLanguages(source, target) => (check.source, check.target) = (source, target),
            Act::CheckAgain => self.turn("check"),
            Act::Install => {
                if let Looked::File { comes, .. } = &mut check.looked {
                    *comes = Some(0);
                }
            }
            Act::TranslateFile => self.turn("start-file-only"),
            Act::TakeShared => self.turn("check-map-taking"),
            Act::TranslateAnyway | Act::TranslateRest => self.turn("start-map"),
            _ => {}
        }
        None
    }

    pub(super) fn act_on_start(&mut self, act: Act) -> Option<SharedString> {
        let Stage::Start(start) = &mut self.stage else {
            return None;
        };
        let start = Arc::make_mut(start);
        match act {
            Act::Choose(preset) => start.chosen = preset,
            Act::SetSlow(on) => start.slow = on,
            Act::SetScope(scope) => choose(start, scope),
            Act::PriceScope(scope) => {
                let share = share_of(start, &scope);
                let cost = crate::start::offer(start).map(|offer| part_of(&offer.cost, share));
                start.draft = Some(Draft { scope, cost });
            }
            Act::SetInPlace(here) => {
                if let Some(map) = &mut start.map {
                    map.in_place = Some(here);
                }
            }
            Act::TakeOffered | Act::ChooseMap { .. } | Act::ChooseMapPack { .. } | Act::Give(_) => {
                self.turn("start-map")
            }
            Act::ClearMapPack => self.turn("start-map-beside"),
            Act::UseAi(id) => {
                for one in &mut start.ais {
                    one.ai.in_use = one.ai.id == id;
                }
            }
            Act::SetTone(speech, terms) => (start.speech, start.terms) = (speech, terms),
            Act::SetLanguages(source, target) => {
                let before = start.instead_of.take().map(|instead| instead.language);
                let language = before.unwrap_or(start.target.clone());
                let is_other = language != target;
                start.instead_of = is_other.then_some(Instead {
                    language,
                    is_in: true,
                });
                (start.source, start.target) = (source, target);
            }
            Act::TranslateAnyway => self.turn("start-anew"),
            Act::TranslateRest => self.turn("start-kept"),
            Act::Begin(_) | Act::Watch => self.turn("work"),
            Act::FindByName => start.by_name = Some(ByName::Asking),
            _ => {}
        }
        None
    }

    /// As it is for a pack that says of no site that it is from there.
    pub fn asks_by_name(&mut self, asked: ByName) {
        if let Stage::Start(start) = &mut self.stage {
            Arc::make_mut(start).by_name = Some(asked)
        }
    }

    pub fn with_roles(&mut self, missing: bool) {
        use crate::data::{CrewMember, PayerKind};
        use moru_frame::Word;
        let Stage::Start(start) = &mut self.stage else {
            return;
        };
        let start = Arc::make_mut(start);
        start.blocked = missing.then_some(Blocked::RoleAccount);
        for offer in start.offers.iter_mut().flatten() {
            offer.custom_roles = true;
            offer.cost.payer.kind = PayerKind::Key;
            offer.cost.payer.provider = "API".into();
            offer.cost.payer.account = None;
            offer.crew = [
                (
                    "translate",
                    Word("번역", "Translation"),
                    Word("ChatGPT · 구독", "ChatGPT · Subscription"),
                    "GPT-6 Luna",
                    Word("기본", "Default"),
                ),
                (
                    "terms",
                    Word("용어 정하기", "Terms"),
                    Word("Google Gemini · 사용량 결제", "Google Gemini · Pay per use"),
                    "Gemini 3.8 Flash",
                    Word("높음", "High"),
                ),
                (
                    "review",
                    Word("검수", "Review"),
                    Word("ChatGPT · 구독", "ChatGPT · Subscription"),
                    "GPT-6.1 Terra",
                    Word("기본", "Default"),
                ),
                (
                    "merge",
                    Word("검수 정리", "Review decisions"),
                    Word("ChatGPT · 구독", "ChatGPT · Subscription"),
                    "GPT-6.1 Terra",
                    Word("기본", "Default"),
                ),
            ]
            .map(|(key, role, ai, model, effort)| CrewMember {
                key: key.into(),
                id: if key == "terms" {
                    "google/gemini-3.8-flash"
                } else {
                    "openai-codex/gpt-6-luna"
                }
                .into(),
                role: role.into(),
                ai: ai.into(),
                model: model.into(),
                effort: effort.into(),
                missing: missing && key == "terms",
            })
            .into();
        }
    }

    pub fn goes_usually(&mut self, usually: Usually) {
        if let Stage::Start(start) = &mut self.stage
            && let Some(map) = &mut Arc::make_mut(start).map
        {
            map.usually = usually
        }
    }
}

/// How much of the pack is in it.
fn share_of(start: &Start, scope: &Scope) -> f64 {
    let all = lines_in(&start.units, &Scope::default());
    lines_in(&start.units, scope) as f64 / all.max(1) as f64
}

fn part_of(cost: &Cost, share: f64) -> Cost {
    Cost {
        usd: cost
            .usd
            .map(|Span(low, high)| Span(low * share, high * share)),
        cap: cost.cap.map(|cap| cap * share),
        ..cost.clone()
    }
}

/// What leaving something out does to what there is to translate, and to what that takes.
fn choose(start: &mut Start, scope: Scope) {
    let change = share_of(start, &scope) / share_of(start, &start.scope).max(0.001);
    for offer in start.offers.iter_mut().flatten() {
        offer.cost = part_of(&offer.cost, change);
        let minutes = offer.minutes.as_mut();
        if let Some(Span(low, high)) = minutes {
            (*low, *high) = (*low * change, *high * change);
        }
        if let Some(slow) = &mut offer.slow {
            slow.cost = part_of(&slow.cost, change);
        }
    }
    start.lines = match start.ways.iter().find(|way| Some(way.way) == scope.way) {
        Some(way) => way.lines,
        None if start.units.is_empty() => start.lines,
        None => lines_in(&start.units, &scope),
    };
    let reads_pictures = start.pictures > 0 && !scope.purposes.contains(&Purpose::Pictures);
    start.blocked = (start.lines == 0 && !reads_pictures).then_some(Blocked::Nothing);
    start.scope = scope;
}
