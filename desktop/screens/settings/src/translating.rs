//! 「번역」: what new translations go by.

use gpui::{
    AppContext as _, Entity, Focusable as _, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use moru_frame::{AmongSettings, Place, Section, Word};
use moru_ui::{
    Colors as _, Field, FieldEvent, Icon, Setting, Touch, Type, icon, one_of, pressable, select,
    setting, settings, text,
};

use crate::{
    Cx, Settings, ask,
    data::{Act, Care, Names, Settings as Known, Speech, Translating},
    parts::{on_off, small},
    with, words,
};

/// What is typed on this part.
pub struct Typed {
    budget: Entity<Field>,
    skip: Entity<Field>,
}

const FIELD: Type = Type {
    tabular: true,
    ..Type::of(15., 400, 22.)
};

impl Typed {
    pub fn new(
        now: Option<&Translating>,
        watch: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let (limit, id) = (words::LIMIT.say(cx), words::MOD_ID.say(cx));
        let budget = cx.new(|cx| {
            let field = Field::new("budget-number", limit, window, cx).high(34.);
            field.lettering(FIELD).sunk().figures()
        });
        let skip = cx.new(|cx| {
            let field = Field::new("skip", id, window, cx).high(34.);
            field.lettering(FIELD).sunk()
        });
        if let Some(limit) = now.and_then(|now| now.budget.limit) {
            budget.update(cx, |field, cx| field.set_words(limit.to_string(), cx));
        }
        let place = budget.focus_handle(cx);
        watch.extend([
            cx.on_blur(&place, window, |screen, _, cx| screen.keep_budget(cx)),
            cx.subscribe(&budget, |screen, _, event, cx| match event {
                FieldEvent::Submitted => screen.keep_budget(cx),
                FieldEvent::Changed => screen.mark_budget(cx),
            }),
            cx.subscribe(&skip, |screen, _, event, cx| match event {
                FieldEvent::Submitted => screen.skip(cx),
                // Without a word in it there is nothing to add.
                FieldEvent::Changed => cx.notify(),
            }),
        ]);
        Self { budget, skip }
    }
}

impl Settings {
    /// The limit as it is typed. None while it can't be one.
    fn budget(&self, cx: &Cx) -> Option<u32> {
        let known = self.known(cx);
        let (least, most) = known.translating.as_ref()?.budget.bounds;
        let typed: u32 = self.typed.budget.read(cx).words().parse().ok()?;
        (least..=most).contains(&typed).then_some(typed)
    }

    fn mark_budget(&mut self, cx: &mut Cx) {
        let is_bad = self.budget(cx).is_none();
        let field = &self.typed.budget;
        field.update(cx, |field, cx| field.set_bad(is_bad, cx));
    }

    fn keep_budget(&mut self, cx: &mut Cx) {
        let known = self.known(cx);
        let kept = known.translating.as_ref().and_then(|now| now.budget.limit);
        let Some(kept) = kept else { return };
        match self.budget(cx) {
            Some(limit) if limit != kept => self.act(Act::SetBudget(Some(limit)), cx),
            Some(_) => {}
            // What can't be a limit makes way for the one there was.
            None => self.typed.budget.update(cx, |field, cx| {
                field.set_words(kept.to_string(), cx);
                field.set_bad(false, cx);
            }),
        }
    }

    /// It may have been changed elsewhere, or be said in another currency now.
    pub(crate) fn show_budget(&mut self, window: &Window, cx: &mut Cx) {
        let known = self.known(cx);
        let limit = known.translating.as_ref().and_then(|now| now.budget.limit);
        let field = &self.typed.budget;
        let is_typed_in = field.focus_handle(cx).is_focused(window);
        if let Some(limit) = limit.filter(|_| !is_typed_in) {
            let words = limit.to_string();
            if field.read(cx).words() != words {
                field.update(cx, |field, cx| field.set_words(words, cx));
            }
        }
    }

    fn skip(&mut self, cx: &mut Cx) {
        let id = self.typed.skip.read(cx).words().trim().to_owned();
        if id.is_empty() {
            return;
        }
        let empty = |field: &mut Field, cx: &mut gpui::Context<Field>| field.set_words("", cx);
        self.typed.skip.update(cx, empty);
        self.act(Act::Skip(id.into()), cx);
    }

    pub(crate) fn translating(
        &self,
        known: &Known,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AmongSettings {
        let title = moru_frame::words::TRANSLATION.say(cx);
        let part = self.part(title, words::FOR_NEXT.say(cx));
        let Some(now) = &known.translating else {
            return part.child(
                text(words::WAKING.say(cx))
                    .style(Type::BODY)
                    .color(cx.colors().fg_muted),
            );
        };
        let mut how = vec![into(now, cx), ai(now, cx), care(now, cx)];
        how.extend(speech(now, cx));
        how.extend([names(now, cx), self.limit(now, cx)]);
        let by_itself = vec![
            turn(
                "looks-first",
                (words::LOOKS_FIRST, words::LOOKS_FIRST_FOR),
                now.looks_first,
                Act::LookFirst,
                cx,
            ),
            turn(
                "puts-in",
                (words::PUTS_IN, words::PUTS_IN_FOR),
                now.puts_in,
                Act::PutIn,
                cx,
            ),
            turn(
                "goes-on",
                (words::GOES_ON, words::GOES_ON_FOR),
                now.goes_on,
                Act::GoOn,
                cx,
            ),
            shares(now, cx),
        ];
        let reports = vec![
            turn(
                "share-mods",
                (words::SHARE_MODS, words::WHEN_SIGNED_IN),
                now.share_mods,
                Act::ShareMods,
                cx,
            ),
            turn(
                "propose-terms",
                (words::PROPOSE_TERMS, words::WHEN_PUBLIC),
                now.propose_terms,
                Act::ProposeTerms,
                cx,
            ),
            turn(
                "report-errors",
                (words::REPORT_ERRORS, words::REPORT_SCOPE),
                now.report_errors,
                Act::ReportErrors,
                cx,
            ),
            turn(
                "report-untranslatable",
                (words::REPORT_UNTRANSLATABLE, words::REPORT_SCOPE),
                now.report_untranslatable,
                Act::ReportUntranslatable,
                cx,
            ),
        ];
        part.child(settings(how))
            .child(settings(vec![self.advanced_entry(cx)]))
            .child(settings(by_itself))
            .child(text(words::SHARING_REPORTS.say(cx)).style(Type::of(17., 650, 24.)))
            .child(settings(reports))
            .child(settings(vec![self.skips(now, window, cx)]))
    }

    fn limit(&self, now: &Translating, cx: &Cx) -> Setting {
        let choices = vec![words::AS_SAID.say(cx), words::OWN_LIMIT.say(cx)];
        let (limit, first) = (now.budget.limit, now.budget.first);
        let chosen = usize::from(limit.is_some());
        let set = with(
            move |at: usize| Act::SetBudget((at == 1).then(|| limit.unwrap_or(first))),
            cx,
        );
        let select = select("budget", words::BUDGET.say(cx), choices, Some(chosen)).on_choose(set);
        let number = limit.is_some().then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().w(px(100.)).child(self.typed.budget.clone()))
                .child(text(words::COINS.say(cx)).style(Type::of(15., 400, 22.)))
        });
        setting(words::BUDGET.say(cx))
            .what_for(words::BUDGET_FOR.say(cx))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(select)
                    .children(number),
            )
    }

    /// The mods that are left out, and a field for one more.
    fn skips(&self, now: &Translating, window: &mut Window, cx: &mut Cx) -> Setting {
        let is_empty = self.typed.skip.read(cx).words().trim().is_empty();
        let add = small("add-skip", words::ADD.say(cx))
            .icon(Icon::Plus)
            .disabled(is_empty)
            .on_click(cx.listener(|screen, _, _, cx| screen.skip(cx)));
        let row = setting(words::SKIPS.say(cx))
            .what_for(words::SKIPS_FOR.say(cx))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(div().w(px(180.)).child(self.typed.skip.clone()))
                    .child(add),
            );
        if now.skips.is_empty() {
            return row;
        }
        let all: Vec<_> = now
            .skips
            .iter()
            .map(|id| left_out(id, window, cx))
            .collect();
        row.below(
            div()
                .flex()
                .flex_wrap()
                .gap(px(7.))
                .pb(px(3.))
                .children(all),
        )
    }
}

fn turn(
    id: &'static str,
    (title, what_for): (Word, Word),
    on: bool,
    act: fn(bool) -> Act,
    cx: &Cx,
) -> Setting {
    let title = title.say(cx);
    setting(title.clone())
        .what_for(what_for.say(cx))
        .control(on_off(id, title, on, act(!on), cx))
}

fn into(now: &Translating, cx: &Cx) -> Setting {
    let languages = now.languages.iter().map(|name| name.say(cx)).collect();
    setting(words::INTO.say(cx))
        .what_for(words::INTO_FOR.say(cx))
        .control(
            select("into", words::INTO.say(cx), languages, now.into)
                .on_choose(with(Act::TranslateInto, cx)),
        )
}

fn ai(now: &Translating, cx: &mut Cx) -> Setting {
    let to_them = cx.listener(|screen: &mut Settings, _, window, cx| {
        screen.go(Place::Settings(Section::Ais), window, cx)
    });
    let model = now.ai.clone().unwrap_or_else(|| words::NO_AI.say(cx));
    setting(words::AI.say(cx)).what_for(model).control(
        small("to-ais", words::AIS.say(cx))
            .icon(Icon::Monitor)
            .on_click(to_them),
    )
}

fn care(now: &Translating, cx: &Cx) -> Setting {
    let choices = [Care::Fast, Care::Even, Care::Best];
    let choices = choices.map(|care| (care, words::care(care).say(cx)));
    setting(words::CARE.say(cx))
        .what_for(words::care_for(now.care).say(cx))
        .control(one_of(
            "care",
            choices.into(),
            now.care,
            with(Act::TranslateWith, cx),
            cx,
        ))
}

fn speech(now: &Translating, cx: &Cx) -> Option<Setting> {
    let chosen = now.speech?;
    let mut all = vec![Speech::Automatic, Speech::Polite, Speech::Casual];
    all.extend((chosen == Speech::Familiar).then_some(chosen));
    let all = all.into_iter();
    let all = all.map(|speech| (speech, words::speech(speech).say(cx)));
    let row = setting(words::SPEECH.say(cx)).what_for(words::SPEECH_FOR.say(cx));
    Some(row.control(one_of(
        "speech",
        all.collect(),
        chosen,
        with(Act::Speak, cx),
        cx,
    )))
}

fn names(now: &Translating, cx: &Cx) -> Setting {
    let choices = [Names::Automatic, Names::Meaning, Names::Sound];
    let choices = choices.map(|names| (names, words::names(names).say(cx)));
    setting(words::NAMES.say(cx))
        .what_for(words::NAMES_FOR.say(cx))
        .control(one_of(
            "names",
            choices.into(),
            now.names,
            with(Act::WriteNames, cx),
            cx,
        ))
}

/// It can be turned off here. It is turned on where one sees what others will see of it.
fn shares(now: &Translating, cx: &Cx) -> Setting {
    let title = words::SHARES.say(cx);
    let row = setting(title.clone());
    match (now.shares, now.is_named) {
        (true, true) => row.what_for(words::SHARES_NAMED.say(cx)),
        (true, false) => row.what_for(words::SHARES_UNNAMED.say(cx)),
        (false, _) => {
            let off = text(words::OFF.say(cx)).style(Type::of(15., 400, 22.));
            return row
                .what_for(words::SHARES_FROM_THERE.say(cx))
                .control(off.color(cx.colors().fg));
        }
    }
    .control(on_off("shares", title, true, Act::Share(false), cx))
}

/// A mod that is left out. A press on it takes it off the list.
fn left_out(id: &SharedString, window: &mut Window, cx: &mut Cx) -> impl IntoElement + use<> {
    let key = SharedString::from(format!("skips-{id}"));
    let touch = Touch::on(key.clone(), window, cx);
    let p = cx.colors();
    let color = touch.shade(p.fg_2, p.fg);
    pressable(key, words::translate_again(id, cx), &touch, cx)
        .on_click(ask(Act::SkipNoMore(id.clone()), cx))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .px(px(9.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(touch.shade(p.bg_deep, p.surface_2))
        .child(text(id.clone()).style(Type::of(13., 550, 22.)).color(color))
        .child(icon(Icon::X, 13., color))
        .children(touch.ring(6., cx))
}
