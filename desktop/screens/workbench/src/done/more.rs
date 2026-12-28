//! What an AI can still do about a translation that is through. All of it costs something, so it is folded away, and a
//! question comes before each.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::words as common;
use moru_ui::{Colors, Icon, Touch, Type, asking, button, dialog, icon, is_short, pressable, text};

use super::MORE;
use crate::{
    Workbench,
    data::{Act, Asked, Cost, Done, PayerKind, Reason},
    figures::{self, count},
    parts::{self, small_link},
    words,
    work::away,
};

/// What can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Retry,
    Pictures,
    Review,
}

struct Offer<'a> {
    task: Task,
    title: SharedString,
    says: SharedString,
    asked: &'a Asked,
    /// The AI in use can't do it.
    is_blind: bool,
}

fn lines_left(done: &Done) -> usize {
    match &done.quality {
        Some(quality) => quality.left,
        None => done.left.iter().map(|left| left.lines).sum(),
    }
}

fn offers<'a>(done: &'a Done, cx: &App) -> Vec<Offer<'a>> {
    if done.taken_from.is_some() {
        return Vec::new();
    }
    let retry = (!done.left.is_empty()).then(|| Offer {
        task: Task::Retry,
        title: words::counted(words::RETRY_LEFT, "n", lines_left(done), cx),
        says: words::RETRY_SAYS_WHY.say(cx),
        asked: &done.retry.asked,
        is_blind: false,
    });
    let unread = done.unread_pictures.as_ref();
    let pictures = unread
        .filter(|unread| unread.count > 0)
        .map(|unread| Offer {
            task: Task::Pictures,
            title: words::read_pictures(unread.count, cx),
            says: match unread.sees {
                true => words::counted(words::READ_PICTURES_SAYS, "n", unread.count, cx),
                false => words::AI_IS_BLIND.say(cx),
            },
            asked: &unread.asked,
            is_blind: !unread.sees,
        });
    let review = done.review.as_ref().map(|review| {
        let (title, says) = match review.rest {
            true => (
                words::counted(words::REVIEW_REST, "n", done.unread, cx),
                words::REVIEW_REST_SAYS,
            ),
            false => (words::REVIEW_ALL.say(cx), words::REVIEW_ALL_SAYS),
        };
        Offer {
            task: Task::Review,
            title,
            says: says.say(cx),
            asked: &review.asked,
            is_blind: false,
        }
    });
    retry.into_iter().chain(pictures).chain(review).collect()
}

pub(super) fn has_any(done: &Done) -> bool {
    let unread = done.unread_pictures.as_ref();
    let is_ours = done.taken_from.is_none() && done.retry.running.is_none();
    is_ours
        && (!done.left.is_empty()
            || unread.is_some_and(|unread| unread.count > 0)
            || done.review.is_some())
}

/// The reason, where it is the same for all that is left.
fn reason(done: &Done) -> Option<Reason> {
    let (first, rest) = done.left.split_first()?;
    let is_same = rest.iter().all(|left| left.reason == first.reason);
    is_same.then_some(first.reason)
}

/// One small line about what is left, with the way to what can be done about it. None when nothing is.
pub(super) fn line(
    done: &Done,
    is_open: bool,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Option<Div> {
    let left = lines_left(done);
    let above = if is_short(window) { 2. } else { 6. };
    if let Some((tried, all)) = done.retry.running {
        let words = match all {
            Some(all) => {
                let values = [("total", &*count(all)), ("done", &*count(tried))];
                words::fill(words::RETRYING, &values, cx)
            }
            None => words::counted(words::RETRY_BEGINS, "n", left, cx),
        };
        return Some(super::rest(words, above, cx));
    }
    let unread = done
        .unread_pictures
        .as_ref()
        .map_or(0, |unread| unread.count);
    let (words, more) = if left > 0 {
        let words = words::left(left, reason(done), &done.languages.0, cx);
        (words, words::DO_AGAIN)
    } else if unread > 0 {
        let words = words::counted(words::PICTURES_LEFT, "n", unread, cx);
        (words, words::DO_AGAIN)
    } else if done.review.is_none() {
        return None;
    } else if done.older {
        (words::NEVER_REVIEWED.say(cx), words::HAVE_REVIEWED)
    } else {
        let words = words::counted(words::NOT_REVIEWED, "n", done.unread, cx);
        (words, words::HAVE_REVIEWED)
    };
    let toggle = has_any(done).then(|| {
        let (label, sign) = match is_open {
            true => (common::LESS, Icon::ChevronUp),
            false => (more, Icon::ChevronDown),
        };
        let turn = cx.listener(|screen, _: &ClickEvent, _, cx| screen.turn_fold(MORE, cx));
        let style = Type::of(14., 600, 21.);
        small_link("more", label.say(cx), (sign, 14.), style, turn, window, cx)
            .gap(px(5.))
            .aria_expanded(is_open)
    });
    Some(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(super::rest(words, above, cx).min_w_0())
            .children(toggle.map(|toggle| div().flex_none().mt(px(above)).child(toggle))),
    )
}

/// All that can be done, each at its price.
pub(super) fn list(done: &Done, window: &mut Window, cx: &mut Context<Workbench>) -> Div {
    let offers = offers(done, cx);
    let last = offers.len().saturating_sub(1);
    let rows: Vec<_> = offers
        .into_iter()
        .enumerate()
        .map(|(ix, offer)| row(offer, done, (ix == 0, ix == last), window, cx))
        .collect();
    let p = cx.colors();
    div()
        .mt(px(if is_short(window) { 4. } else { 9. }))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .children(rows)
}

fn row(
    offer: Offer,
    done: &Done,
    (is_first, is_last): (bool, bool),
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let id = match offer.task {
        Task::Retry => "retry",
        Task::Pictures => "pictures",
        Task::Review => "review-all",
    };
    let waits = !offer.is_blind && offer.asked.cost.is_none() && offer.asked.problem.is_none();
    let touch = (!waits).then(|| Touch::on(id, window, cx));
    let short = is_short(window);
    let p = cx.colors();
    // Nobody can say yes to a price that isn't there yet; one that couldn't be found is looked for again.
    let price = match &offer.asked.cost {
        _ if offer.is_blind => words::CHANGE_AI.say(cx),
        Some(cost) => parts::price(cost, cx).0,
        None if waits => words::COUNTS_PRICE.say(cx),
        None => words::PRICE_AGAIN.say(cx),
    };
    let line = |words: SharedString, style: Type| text(words).style(style).wrap();
    let (title, note) = match short {
        true => (Type::of(14., 610, 18.), Type::of(13., 460, 16.)),
        false => (Type::of(15., 610, 22.), Type::of(13., 460, 18.)),
    };
    let price = text(price).style(Type::of(14., 580, 22.)).tabular();
    let inside = |row: Div| {
        row.flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line(offer.title.clone(), title).color(p.fg))
                    .child(
                        div()
                            .mt(px(2.))
                            .child(line(offer.says.clone(), note).color(p.fg_muted)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .child(price.color(if waits { p.fg_muted } else { p.fg })),
            )
            .child(icon(Icon::ChevronRight, 15., p.fg_muted))
    };
    let (sides, ends) = if short { (12., 6.) } else { (15., 10.) };
    let around = |row: Div| {
        row.px(px(sides))
            .py(px(ends))
            .when(!is_first, |row| row.border_t_1().border_color(p.line))
            .when(is_first, |row| row.rounded_t(px(7.)))
            .when(is_last, |row| row.rounded_b(px(7.)))
    };
    let Some(touch) = touch else {
        return around(inside(div())).into_any_element();
    };
    let ground = touch.shade(p.surface, p.surface_2);
    let question = offer.asked.cost.clone().filter(|_| !offer.is_blind);
    let question = question.map(|cost| Question {
        task: offer.task,
        title: offer.title.clone(),
        says: offer.says.clone(),
        model: done.model.clone(),
        cost,
    });
    let (task, is_blind) = (offer.task, offer.is_blind);
    pressable(id, offer.title.clone(), &touch, cx)
        .relative()
        .child(around(inside(div())).bg(ground))
        .children(touch.ring_inside(7., cx))
        .on_click(cx.listener(move |screen, _, window, cx| match &question {
            Some(question) => screen.ask_to_do(question.clone(), window, cx),
            None if is_blind => screen.connect_ai(window, cx),
            // The price is asked for once more.
            None => screen.act(task.act(), cx),
        }))
        .into_any_element()
}

impl Task {
    fn act(self) -> Act {
        match self {
            Self::Retry => Act::RetryLeft,
            Self::Pictures => Act::ReadPictures,
            Self::Review => Act::ReviewAll,
        }
    }
}

#[derive(Clone)]
struct Question {
    task: Task,
    title: SharedString,
    says: SharedString,
    model: SharedString,
    cost: Cost,
}

/// Who is paid for it.
fn payee(cost: &Cost, cx: &App) -> SharedString {
    let word = match cost.payer.kind {
        PayerKind::Free => words::PAID_BY_NOBODY,
        PayerKind::Plan => words::PAID_BY_PLAN,
        PayerKind::Key | PayerKind::Organization => words::PAID_BY_KEY,
    };
    words::fill(word, &[("name", &cost.payer.provider)], cx)
}

/// What it comes to and where it ends, or that nobody knows.
fn comes_to(cost: &Cost, cx: &App) -> Option<SharedString> {
    if !matches!(cost.payer.kind, PayerKind::Key | PayerKind::Organization) {
        return None;
    }
    let (Some(usd), Some(cap)) = (cost.usd, cost.cap) else {
        return parts::cap(cost, cx);
    };
    let language = common::language(cx);
    let price = figures::about(usd, language);
    let cap = figures::at_most(cap, language);
    let values = [("price", &*price), ("cap", &*cap)];
    Some(words::fill(words::COMES_TO, &values, cx))
}

impl Workbench {
    /// Asks before anything is sent that costs something.
    fn ask_to_do(&mut self, question: Question, window: &mut Window, cx: &mut Context<Self>) {
        let (screen, shell) = (cx.entity(), self.shell.clone());
        let ask = asking(cx, move |_, cx| {
            let away = away(&shell);
            let (starts, stays, closes) = (away.clone(), away.clone(), away);
            let (screen, task) = (screen.clone(), question.task);
            let start = button("start-it", words::START_IT.say(cx))
                .primary()
                .on_click(move |_, window, cx| {
                    starts(window, cx);
                    screen.update(cx, |screen, cx| {
                        screen.unfolded.remove(MORE);
                        screen.act(task.act(), cx);
                    });
                });
            let stay = button("stay", common::CLOSE.say(cx))
                .ghost()
                .on_click(move |_, window, cx| stays(window, cx));
            let title = text(question.title.clone()).style(Type::of(15., 650, 24.));
            let ask = dialog("start-task", words::START_ASK.say(cx))
                .child(title.wrap().color(cx.colors().fg))
                .says(question.says.clone());
            let ask = match question.model.is_empty() {
                true => ask,
                false => ask.says(question.model.clone()),
            };
            let ask = ask.says(payee(&question.cost, cx));
            match comes_to(&question.cost, cx) {
                Some(comes_to) => ask.says(comes_to),
                None => ask,
            }
            .answer(stay)
            .answer(start)
            .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                closes(window, cx)
            })
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(ask.into()), window, cx))
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Stage, sample};

    #[test]
    fn a_reason_is_told_only_where_it_is_the_same_for_all() {
        let Stage::Done(done) = sample::state("done-left") else {
            panic!("it isn't done")
        };
        let mut done = Done::clone(&done);
        assert_eq!(reason(&done), Some(Reason::Marks));
        done.left[1].reason = Reason::Length;
        assert_eq!(reason(&done), None);
        done.left.clear();
        assert_eq!(reason(&done), None);
    }
}
