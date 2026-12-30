//! Before it begins: what would be translated, how well and by whom, how long that takes and for how much.

mod ais;
mod ask;
mod care;
pub mod details;
mod map;
pub mod what;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Window};
use moru_accounts::data::AiKind;
use moru_ui::{Breadth, Single, single};

use crate::{
    Workbench, bar,
    data::{Blocked, Cost, Offer, Preset, Purpose, Scope, Span, Start},
};

/// What is chosen on a page of its own before it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    What,
    /// What comes out of a map.
    Way,
    Care,
    /// Which AI translates.
    Who,
    /// One that isn't connected: its key, its address, or that somebody signs in to it in the browser.
    Connect,
}

/// What the green button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// Translates for the price that stands over it.
    Begin,
    /// The same, for as much as it takes: nobody knows the price, so no limit can be kept.
    BeginUnlimited,
    /// Nothing yet. What it takes is being worked out, or it is on its way.
    Wait,
    ChooseWhat,
    /// Shows the one that is under way.
    Show,
}

pub fn does(start: &Start) -> Does {
    match (start.runs, start.blocked, offer(start)) {
        (true, ..) => Does::Show,
        // Of a map everything there is to choose stands on the page itself.
        (_, Some(Blocked::Nothing), _) if start.map.is_none() => Does::ChooseWhat,
        (_, Some(_), _) | (_, _, None) => Does::Wait,
        (_, None, Some(offer)) => match quote(offer, start.slow).0.unpriced {
            Some(_) => Does::BeginUnlimited,
            None => Does::Begin,
        },
    }
}

/// The offer that is chosen, or the first one.
pub fn offer(start: &Start) -> Option<&Offer> {
    let offers = start.offers.as_ref()?;
    offers
        .iter()
        .find(|offer| offer.preset == start.chosen)
        .or(offers.first())
}

/// What an offer comes to and how long it takes, in batches where that is wanted.
pub fn quote(offer: &Offer, slow: bool) -> (&Cost, Option<Span>) {
    match &offer.slow {
        Some(in_batches) if slow => (&in_batches.cost, in_batches.minutes),
        _ => (&offer.cost, offer.minutes),
    }
}

/// Without an AI nothing can be said of what it takes, so that is asked first.
pub fn needs_ai(start: &Start) -> bool {
    start.blocked == Some(Blocked::NoAi) && !start.runs
}

/// Whether somebody has taken something out, other than the words in pictures. Those in the code of mods are out by
/// themselves wherever nobody would see them.
fn is_a_choice(scope: &Scope) -> bool {
    let is_chosen = |purpose: &Purpose| !matches!(purpose, Purpose::Pictures | Purpose::Code);
    !scope.mods.is_empty() || !scope.files.is_empty() || scope.purposes.iter().any(is_chosen)
}

/// It gives an earlier translation what has come since, and changes nothing about that.
fn only_new(start: &Start) -> bool {
    start.is_rest || start.kept > 0 && !start.kept_part
}

/// The AI that translates can't see pictures.
fn is_blind(start: &Start) -> bool {
    offer(start).is_some_and(|offer| offer.blind)
}

/// Somebody wants the words in pictures too, whether they can be read or not.
fn wants_pictures(start: &Start) -> bool {
    start.pictures > 0 && !start.scope.purposes.contains(&Purpose::Pictures)
}

pub fn view(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    if let (Some(Asks::Way), Some(map)) = (screen.asks(), &start.map) {
        return map::ways(screen, start, map, window, cx);
    }
    match (screen.asks(), &screen.what) {
        (Some(Asks::What), Some(what)) => page(
            "start-what",
            screen,
            start,
            Breadth::Scope,
            844.,
            window,
            cx,
        )
        .child(what.clone())
        .into_any_element(),
        (Some(Asks::Care), _) => care::view(screen, start, window, cx),
        (Some(Asks::Who), _) => ais::view(screen, start, window, cx),
        (Some(Asks::Connect), _) => connecting(screen, start, window, cx),
        _ if needs_ai(start) => connecting(screen, start, window, cx),
        _ => ask::view(screen, start, window, cx),
    }
}

/// How one comes to have an AI. That is a page of the settings too, and the same there.
fn connecting(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    page(
        "start-connect",
        screen,
        start,
        Breadth::Question,
        620.,
        window,
        cx,
    )
    .child(screen.ais.clone())
    .into_any_element()
}

/// One of the pages, with the pack it is about over it. `drawn` is how wide it is where the window isn't a wide one.
fn page(
    id: &'static str,
    screen: &Workbench,
    start: &Start,
    breadth: Breadth,
    drawn: f32,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    bare(id, screen, breadth, drawn, window).child(bar::line(&start.pack, window, cx))
}

fn bare(
    id: &'static str,
    screen: &Workbench,
    breadth: Breadth,
    drawn: f32,
    window: &Window,
) -> Single {
    let most = breadth.of(window).map_or(drawn, |(_, width)| width);
    let page = single(id, &screen.scroll).most(most);
    match screen.asks_turn {
        Some(turn) => page.turned(turn),
        None => page,
    }
}

/// Whether what an AI takes can be said in money at all.
fn is_priced(kind: AiKind) -> bool {
    kind == AiKind::Key
}

fn find(start: &Start, preset: Preset) -> Option<&Offer> {
    let mut offers = start.offers.iter().flatten();
    offers.find(|offer| offer.preset == preset)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{data::Stage, sample};

    fn start(name: &str) -> Arc<Start> {
        match sample::state(name) {
            Stage::Start(start) => start,
            _ => panic!("{name} is no pack before it begins"),
        }
    }

    #[test]
    fn nothing_begins_before_its_price_stands_there() {
        for (name, wanted) in [
            ("start", Does::Begin),
            ("start-pricing", Does::Wait),
            ("start-unpriced", Does::BeginUnlimited),
            ("start-nothing", Does::ChooseWhat),
            ("start-kept", Does::Begin),
            // All of it is there already, so nothing is paid.
            ("start-all-kept", Does::Begin),
            ("start-running", Does::Show),
        ] {
            assert_eq!(does(&start(name)), wanted, "{name}");
        }
        let mut unasked = start("start");
        Arc::make_mut(&mut unasked).offers = None;
        assert_eq!(does(&unasked), Does::Wait);
        Arc::make_mut(&mut unasked).offers = Some(Vec::new());
        assert_eq!(does(&unasked), Does::Wait);
    }

    #[test]
    fn a_role_with_a_missing_account_cannot_start_for_an_old_quote() {
        let mut missing = start("start");
        Arc::make_mut(&mut missing).blocked = Some(Blocked::RoleAccount);
        assert_eq!(does(&missing), Does::Wait);
        assert!(!needs_ai(&missing));
        Arc::make_mut(&mut missing).blocked = None;
        assert_eq!(does(&missing), Does::Begin);
    }

    #[test]
    fn nothing_is_called_chosen_that_nobody_chose() {
        let mut scope = Scope {
            purposes: vec![Purpose::Code, Purpose::Pictures],
            ..Scope::default()
        };
        assert!(!is_a_choice(&scope));
        scope.purposes.push(Purpose::Quests);
        assert!(is_a_choice(&scope));
        let one_mod = Scope {
            mods: vec!["create".into()],
            ..Scope::default()
        };
        assert!(is_a_choice(&one_mod));
    }
}
