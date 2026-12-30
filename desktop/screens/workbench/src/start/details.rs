//! What is set for this one translation. What holds for all of them stays as it is.

use gpui::{App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use moru_frame::{Word, words as common};
use moru_ui::{Colors, Setting, Type, button, drawer, select, setting, settings, text};

use crate::{
    Workbench,
    data::{Act, Speech, Stage, TermStyle},
    words,
};

type Cx<'a> = Context<'a, Workbench>;

const SPEECHES: [(Speech, Word); 4] = [
    (Speech::Auto, words::AUTOMATIC),
    (Speech::Polite, words::POLITE),
    (Speech::Banmal, words::BANMAL),
    (Speech::Hage, words::HAGE),
];
const TERM_STYLES: [(TermStyle, Word); 3] = [
    (TermStyle::Auto, words::AUTOMATIC),
    (TermStyle::Translate, words::BY_MEANING),
    (TermStyle::Transliterate, words::BY_SOUND),
];

/// The languages alone while the pack is still being looked at, and how it is written once that can be said.
type Set<'a> = (
    &'a SharedString,
    &'a SharedString,
    Option<(Speech, TermStyle)>,
);

fn set(stage: &Stage) -> Option<Set<'_>> {
    match stage {
        Stage::Check(check) => Some((&check.source, &check.target, None)),
        // One that adds to an earlier translation is written as that is.
        Stage::Start(start) => {
            let tone = (!start.is_rest).then_some((start.speech, start.terms));
            Some((&start.source, &start.target, tone))
        }
        Stage::Work(_) | Stage::Done(_) => None,
    }
}

pub fn beside(
    screen: &Workbench,
    stage: &Stage,
    window: &mut Window,
    cx: &mut Cx,
) -> impl IntoElement + use<> {
    let set = set(stage);
    let is_narrow = f32::from(window.viewport_size().width) <= 1060.;
    let width = if is_narrow { 455. } else { 500. };
    let is_open = screen.shows_details && set.is_some();
    let close = cx.listener(|screen, _, _, cx| screen.open_details(false, cx));
    let inside = set.map(|(source, target, tone)| {
        let mut all = Vec::from(languages(source, target, cx));
        if let Some((speech, terms)) = tone {
            // How formal a line is can only be said of Korean.
            if target.starts_with("ko") {
                all.push(speeches(speech, terms, cx));
            }
            all.push(names(speech, terms, cx));
        }
        let crew = match stage {
            Stage::Start(start) => {
                super::offer(start)
                    .filter(|offer| offer.custom_roles)
                    .map(|offer| {
                        let rows = offer
                            .crew
                            .iter()
                            .map(|member| {
                                setting(member.role.say(cx))
                                    .what_for(member.ai.say(cx))
                                    .control(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .items_end()
                                            .child(
                                                text(member.model.clone())
                                                    .style(Type::of(14., 550, 20.)),
                                            )
                                            .child(
                                                text(member.effort.say(cx))
                                                    .style(Type::of(13., 450, 20.))
                                                    .color(cx.colors().fg_muted),
                                            ),
                                    )
                            })
                            .collect();
                        div()
                            .mt(px(20.))
                            .child(
                                div().mb(px(10.)).child(
                                    text(Word("모델과 추론 강도", "Models & reasoning").say(cx))
                                        .style(Type::of(17., 650, 24.)),
                                ),
                            )
                            .child(settings(rows).in_drawer())
                    })
            }
            _ => None,
        };
        let fg_2 = cx.colors().fg_2;
        div()
            .child(
                div().mt(px(7.)).mb(px(16.)).child(
                    text(words::ONLY_THIS_TIME.say(cx))
                        .style(Type::of(15., 400, 22.))
                        .wrap()
                        .color(fg_2),
                ),
            )
            .child(settings(all).in_drawer())
            .children(crew)
            .child(
                div().mt(px(16.)).child(
                    text(words::from_into(source, target, cx))
                        .style(Type::of(14., 400, 22.))
                        .color(fg_2),
                ),
            )
    });
    drawer("start-details", width, is_open)
        .titled(words::OPTIONS.say(cx), common::CLOSE.say(cx))
        .on_close(cx.listener(|screen, _, _, cx| screen.open_details(false, cx)))
        .children(inside)
        .foot(
            button("close-details", common::CLOSE.say(cx))
                .tall(42.)
                .on_click(close),
        )
}

/// Which language it is translated from and into.
pub fn languages(source: &SharedString, target: &SharedString, cx: &mut Cx) -> [Setting; 2] {
    let all = words::LANGUAGES_OF_THE_GAME;
    let row = |id: &'static str,
               title: Word,
               code: &SharedString,
               other: &SharedString,
               act: fn(SharedString, SharedString) -> Act,
               cx: &mut Cx| {
        let names = all.iter().map(|(_, name)| name.say(cx)).collect();
        let at = all.iter().position(|(known, _)| *known == code.as_ref());
        let other = other.clone();
        let choose = choose(cx, move |ix| {
            act(SharedString::new_static(all[ix].0), other.clone())
        });
        let title = title.say(cx);
        setting(title.clone()).control(
            select(id, title, names, at)
                .hint(code.clone())
                .on_choose(choose),
        )
    };
    [
        row(
            "from",
            words::SOURCE_LANGUAGE,
            source,
            target,
            Act::SetLanguages,
            cx,
        ),
        row(
            "into",
            words::TARGET_LANGUAGE,
            target,
            source,
            |code, other| Act::SetLanguages(other, code),
            cx,
        ),
    ]
}

fn choose(
    cx: &mut Cx,
    act: impl Fn(usize) -> Act + 'static,
) -> impl Fn(usize, &mut Window, &mut App) + 'static {
    let screen = cx.weak_entity();
    move |ix, _, cx| {
        screen.update(cx, |screen, cx| screen.act(act(ix), cx)).ok();
    }
}

fn speeches(speech: Speech, terms: TermStyle, cx: &mut Cx) -> Setting {
    // 하게체 was offered once, and only whom has it still sees it.
    let all: Vec<_> = SPEECHES
        .into_iter()
        .filter(|(known, _)| *known != Speech::Hage || speech == Speech::Hage)
        .collect();
    let names = all.iter().map(|(_, word)| word.say(cx)).collect();
    let at = all.iter().position(|(known, _)| *known == speech);
    let choose = choose(cx, move |ix| Act::SetTone(all[ix].0, terms));
    let title = words::TONE.say(cx);
    setting(title.clone()).control(select("speech", title, names, at).on_choose(choose))
}

fn names(speech: Speech, terms: TermStyle, cx: &mut Cx) -> Setting {
    let names = TERM_STYLES.iter().map(|(_, word)| word.say(cx)).collect();
    let at = TERM_STYLES.iter().position(|(known, _)| *known == terms);
    let choose = choose(cx, move |ix| Act::SetTone(speech, TERM_STYLES[ix].0));
    let title = words::NEW_NAMES.say(cx);
    setting(title.clone())
        .what_for(words::NEW_NAMES_ARE.say(cx))
        .control(select("terms", title, names, at).on_choose(choose))
}
