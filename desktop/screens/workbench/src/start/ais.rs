//! Which AI translates: those that are connected with what they take, and how one comes to have the others.

use gpui::{AnyElement, App, Context, IntoElement, ParentElement, SharedString, Window};
use moru_accounts::data::{Ai, AiKind, Stands};
use moru_frame::words::language;
use moru_ui::{Breadth, Choice, Icon, choice, choices, question};

use super::{find, page, quote};
use crate::{
    Workbench,
    data::{Act, Blocked, Cost, Offer, OneAi, Preset, Span, Start},
    figures, words,
};

/// 「Gemini 3.5 Flash Lite」, or behind what somebody signs in to or has at home: 「ChatGPT (GPT-6 Luna)」.
pub fn called(ai: &Ai, model: Option<&str>, cx: &App) -> SharedString {
    let behind = |name: SharedString| match model {
        Some(model) => format!("{name} ({model})").into(),
        None => name,
    };
    match ai.kind {
        AiKind::Plan => behind(ai.name.clone()),
        AiKind::Local => behind(words::HERE.say(cx)),
        AiKind::Server => words::OWN_SERVER.say(cx),
        AiKind::Key => model.map_or(ai.name.clone(), |model| model.to_owned().into()),
    }
}

/// Who is paid for it.
pub fn pays(ai: &Ai, cx: &App) -> SharedString {
    match ai.kind {
        AiKind::Plan => words::ON_A_PLAN.say(cx),
        AiKind::Local => words::FREE.say(cx),
        AiKind::Server => words::LIKE_OPENAI.say(cx),
        AiKind::Key => words::fill(words::PAYS_PER_USE, &[("name", &ai.maker)], cx),
    }
}

pub fn view(
    screen: &Workbench,
    start: &Start,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let mut rows = Vec::new();
    for one in &start.ais {
        let stronger = one.ai.in_use.then(|| stronger(start, &one.ai)).flatten();
        rows.push(row(start, one, stronger.is_some(), cx));
        rows.extend(stronger.map(|offer| strong_row(start, &one.ai, offer, cx)));
    }
    page(
        "start-ai",
        screen,
        start,
        Breadth::Question,
        684.,
        window,
        cx,
    )
    .child(question(words::WHO_TITLE.say(cx), window))
    .child(choices(rows, window))
    .into_any_element()
}

/// The best it has, where that is another model than the one that usually translates.
fn stronger<'a>(start: &'a Start, ai: &Ai) -> Option<&'a Offer> {
    let best = find(start, Preset::Best)?;
    let usual = find(start, Preset::Balanced)?;
    (ai.kind != AiKind::Server && best.model != usual.model).then_some(best)
}

/// How thorough it is with the model that usually translates.
fn usual(start: &Start) -> Preset {
    match start.chosen {
        Preset::Best => Preset::Balanced,
        chosen => chosen,
    }
}

fn price(cost: &Cost, cx: &App) -> Option<SharedString> {
    let usd = cost.usd?;
    Some(figures::about(usd, language(cx)).into())
}

fn row(start: &Start, one: &OneAi, has_stronger: bool, cx: &mut Context<Workbench>) -> Choice {
    let ai = &one.ai;
    let is_connected = ai.is_connected();
    let is_counting = start.blocked == Some(Blocked::Counting);
    let on = ai.in_use && !(has_stronger && start.chosen == Preset::Best);
    let model = match ai.in_use {
        true => find(start, usual(start)).map(|offer| &offer.model),
        false => None,
    };
    let model = model.or(ai.model.as_ref()).map(|model| &**model);
    let note = match ai.kind {
        AiKind::Local => words::fill(words::LOCAL_IS, &[("name", &ai.name)], cx),
        AiKind::Plan if is_connected => words::NOTHING_EXTRA.say(cx),
        AiKind::Plan => words::IF_SUBSCRIBED.say(cx),
        AiKind::Server => words::NO_PRICE.say(cx),
        AiKind::Key => pays(ai, cx),
    };
    let (state, sign) = match (ai.stands, ai.kind) {
        (Stands::Connected | Stands::Silent, _) => (words::CONNECTED, Icon::Check),
        (Stands::SignedOut, _) => (words::SIGN_IN_AGAIN, Icon::ChevronRight),
        (Stands::Ready, _) | (_, AiKind::Local) => (words::USE_AI, Icon::ChevronRight),
        (Stands::Away, AiKind::Plan) => (words::SIGN_IN, Icon::ChevronRight),
        (Stands::Away, AiKind::Key) => (words::ADD_KEY, Icon::ChevronRight),
        (Stands::Away, AiKind::Server) => (words::ADD_SERVER, Icon::ChevronRight),
    };
    let cost = match ai.in_use {
        true => find(start, usual(start)).map(|offer| quote(offer, start.slow).0),
        false => one.cost.as_ref(),
    };
    let price = cost
        .filter(|_| !is_counting)
        .and_then(|cost| price(cost, cx));
    let (id, kind, stands, is_used) = (ai.id.clone(), ai.kind, ai.stands, ai.in_use);
    let is_best = start.chosen == Preset::Best;
    let row = choice(format!("ai-{id}"), called(ai, model, cx), on)
        .tight()
        .note(note)
        .stands(state.say(cx), sign, sign == Icon::Check)
        .on_click(cx.listener(move |screen, _, window, cx| match stands {
            Stands::Away | Stands::SignedOut => screen.connect(id.clone(), kind, window, cx),
            _ => {
                if !is_used {
                    screen.act(Act::UseAi(id.clone()), cx)
                } else if has_stronger && is_best {
                    screen.act(Act::Choose(Preset::Balanced), cx)
                }
                screen.step_back_from_page(window, cx);
            }
        }));
    match price {
        Some(price) => row.price(price, ""),
        None => row,
    }
}

/// The same AI with the best model it has, which at other times only settles names and reads what was translated.
fn strong_row(start: &Start, ai: &Ai, best: &Offer, cx: &mut Context<Workbench>) -> Choice {
    let on = start.chosen == Preset::Best;
    let row = choice("ai-best", called(ai, Some(&best.model), cx), on)
        .tight()
        .praise(words::BEST.say(cx))
        .note(words::STRONGER_IS.say(cx))
        .on_click(cx.listener(move |screen, _, window, cx| {
            if !on {
                screen.act(Act::Choose(Preset::Best), cx)
            }
            screen.step_back_from_page(window, cx);
        }));
    let (cost, _) = quote(best, start.slow);
    let price = price(cost, cx).filter(|_| start.blocked != Some(Blocked::Counting));
    let Some(price) = price else {
        return row.stands(words::CONNECTED.say(cx), Icon::Check, true);
    };
    let usual = find(start, usual(start)).and_then(|offer| quote(offer, start.slow).0.usd);
    let more = match (cost.usd, usual) {
        (Some(Span(low, high)), Some(Span(from, until))) if !on && low > from && high > until => {
            let more = figures::about(Span(low - from, high - until), language(cx));
            words::fill(words::COSTS_MORE, &[("about", &more)], cx)
        }
        _ => SharedString::default(),
    };
    row.price(price, more)
}
