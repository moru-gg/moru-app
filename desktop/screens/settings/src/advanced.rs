use gpui::{App, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use moru_frame::{AmongSettings, Place, Section, Word, among_settings};
use moru_ui::{
    Breadth, Colors, Icon, Setting, Type, button, select, setting, settings, stuck, text, toggle,
};

use crate::{
    Cx, Settings, ask,
    data::{Act, Advanced, Assignment, Billing, Model, Role, Settings as Known, Tune, Tuning},
    parts::small,
    with, words,
};

const ADVANCED: Word = Word("고급", "Advanced");
const ROLES: Word = Word("역할별 AI", "AI by role");
const DEFAULT: Word = Word("기본", "Default");
const RESET: Word = Word("모두 기본으로", "Reset all roles");
const DETAILS: Word = Word("번역 세부", "Translation details");
const RESET_DETAILS: Word = Word("기본값으로", "Reset details");
const EFFORT: Word = Word("추론 강도", "Reasoning");
const FALLBACK: Word = Word("안 될 때", "If unavailable");
const REMOVE: Word = Word("빼기", "Remove");
const ADD: Word = Word("모델 추가", "Add model");
const MISSING: Word = Word("연결 끊김", "Disconnected");
const RECONNECT: Word = Word("다시 연결하기", "Reconnect");
const NO_AI: Word = Word("AI 연결 필요", "Connect an AI");
const LOADING: Word = Word("모델 목록 읽는 중", "Loading models");
const RETRY: Word = Word("모델 목록 다시 불러오기", "Reload models");

pub fn role_name(role: Role) -> Word {
    match role {
        Role::Translate => Word("번역", "Translation"),
        Role::Terms => Word("용어 정하기", "Terms"),
        Role::Pictures => Word("그림 읽기", "Pictures"),
        Role::Review => Word("검수", "Review"),
        Role::Merge => Word("검수 정리", "Review decisions"),
    }
}

pub fn effort_name(effort: &str) -> Word {
    match effort {
        "minimal" => Word("최소", "Minimal"),
        "low" => Word("낮음", "Low"),
        "medium" => Word("보통", "Medium"),
        "high" => Word("높음", "High"),
        "xhigh" => Word("매우 높음", "Extra high"),
        "max" => Word("최대", "Maximum"),
        _ => DEFAULT,
    }
}

fn billing(model: &Model) -> Word {
    match model.billing {
        Billing::Plan => Word("구독", "Subscription"),
        Billing::Usage => Word("사용량 결제", "Pay per use"),
        Billing::Local => Word("이 컴퓨터", "On this computer"),
    }
}

fn ai_name(model: &Model, cx: &App) -> SharedString {
    if model.id.starts_with("custom/") {
        Word("직접 추가한 AI 서버", "Custom AI server").say(cx)
    } else {
        model.ai.clone()
    }
}

fn label(model: &Model, cx: &App) -> SharedString {
    format!(
        "{} · {} · {}",
        ai_name(model, cx),
        billing(model).say(cx),
        model.name
    )
    .into()
}

fn model_name<'a>(now: &'a Advanced, id: &'a SharedString) -> &'a SharedString {
    now.model(id).map_or(id, |model| &model.name)
}

struct Widths {
    role: f32,
    ai: f32,
    model: f32,
    effort: f32,
    gap: f32,
    sides: f32,
}

impl Widths {
    fn of(window: &Window) -> Self {
        let width = f32::from(window.viewport_size().width);
        let (content, role, ai, effort, gap, sides) = match Breadth::Settings.of(window) {
            Some((_, content)) => (content, 164., 190., 164., 24., 18.),
            None if width <= 1060. => ((width - 202.).min(880.), 102., 105., 105., 7., 14.),
            None => ((width - 244.).min(880.), 132., 142., 134., 16., 18.),
        };
        Self {
            role,
            ai,
            effort,
            gap,
            sides,
            model: content - 2. - 2. * sides - role - ai - effort - 3. * gap,
        }
    }
}

impl Settings {
    pub(crate) fn open_advanced(&mut self, open: bool, window: &mut Window, cx: &mut Cx) {
        self.shows_advanced = open;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        if open {
            self.act(Act::LookAdvanced, cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(crate) fn advanced_entry(&self, cx: &Cx) -> Setting {
        setting(ADVANCED.say(cx)).control(
            small("advanced", words::OPEN.say(cx))
                .icon(Icon::ChevronRight)
                .on_click(
                    cx.listener(|screen, _, window, cx| screen.open_advanced(true, window, cx)),
                ),
        )
    }

    pub(crate) fn advanced(
        &self,
        known: &Known,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AmongSettings {
        let now = &known.advanced;
        let widths = Widths::of(window);
        let p = cx.colors();
        let mut heading = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(text(ROLES.say(cx)).style(Type::of(17., 650, 24.)));
        if let Some(translating) = &known.translating {
            let preset = words::care(translating.care).say(cx);
            heading = heading.child(
                text(format!("{}: {preset}", DEFAULT.say(cx)))
                    .style(Type::of(13., 450, 20.))
                    .color(p.fg_muted),
            );
        }
        let reset = button("reset-roles", RESET.say(cx))
            .in_row()
            .ghost()
            .disabled(now.saving || !now.changed_roles())
            .on_click(ask(Act::ResetRoles, cx));
        let heading = heading.child(div().flex_1()).child(reset);
        let columns = row(&widths)
            .h(px(38.))
            .rounded_t(px(9.))
            .bg(p.bg_deep)
            .child(column(
                widths.role,
                text(Word("역할", "Role").say(cx))
                    .style(Type::of(13., 500, 18.))
                    .color(p.fg_muted),
            ))
            .child(column(
                widths.ai,
                text("AI").style(Type::of(13., 500, 18.)).color(p.fg_muted),
            ))
            .child(column(
                widths.model,
                text(Word("모델", "Model").say(cx))
                    .style(Type::of(13., 500, 18.))
                    .color(p.fg_muted),
            ))
            .child(column(
                widths.effort,
                text(EFFORT.say(cx))
                    .style(Type::of(13., 500, 18.))
                    .color(p.fg_muted),
            ));
        let roles = now
            .roles
            .iter()
            .map(|role| self.role(now, role, &widths, cx));
        let table = div()
            .w_full()
            .rounded(px(10.))
            .border_1()
            .border_color(p.line)
            .bg(p.surface)
            .child(columns)
            .children(roles);
        let back = button("back-translation", moru_frame::words::TRANSLATION.say(cx))
            .in_row()
            .ghost()
            .icon(Icon::ArrowLeft)
            .on_click(cx.listener(|screen, _, window, cx| screen.open_advanced(false, window, cx)));
        let mut part = among_settings(
            Place::Settings(Section::Translating),
            &self.shell,
            &self.scroll,
            ADVANCED.say(cx),
        )
        .beside(back)
        .child(heading)
        .child(table);
        if now.loading {
            part = part.child(
                text(LOADING.say(cx))
                    .style(Type::of(13., 450, 20.))
                    .color(p.fg_muted),
            );
        }
        if let Some(problem) = &now.problem {
            let mut trouble = stuck("advanced-problem", Icon::Alert, problem.say(cx)).in_line();
            if let Some(cause) = &now.cause {
                trouble = trouble.raw_cause(moru_frame::words::DETAILS.say(cx), cause.clone());
            }
            part = part.child(trouble).child(
                small("reload-models", RETRY.say(cx))
                    .disabled(now.loading || now.saving)
                    .on_click(ask(Act::LookAdvanced, cx)),
            );
        }
        if now.roles.iter().all(|role| role.model().is_none()) && !now.loading {
            part = part.child(self.connect_button("connect-roles", NO_AI.say(cx), None, cx));
        }
        let detail_head = div()
            .flex()
            .items_center()
            .justify_between()
            .mt(px(12.))
            .child(text(DETAILS.say(cx)).style(Type::of(17., 650, 24.)))
            .child(
                button("reset-tuning", RESET_DETAILS.say(cx))
                    .in_row()
                    .ghost()
                    .disabled(now.saving || now.tuning == Tuning::default())
                    .on_click(ask(Act::ResetTuning, cx)),
            );
        part.child(detail_head)
            .child(settings(numbers(now, cx)))
            .child(settings(switches(now, cx)))
    }

    fn connect_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: SharedString,
        model: Option<SharedString>,
        cx: &Cx,
    ) -> moru_ui::Button {
        small(id, label).on_click(cx.listener(move |screen, _, window, cx| {
            if let Some(model) = &model {
                screen.act(Act::ReconnectModel(model.clone()), cx);
            }
            screen.go(Place::Settings(Section::Ais), window, cx)
        }))
    }

    fn role(&self, now: &Advanced, assignment: &Assignment, width: &Widths, cx: &Cx) -> Div {
        let p = cx.colors();
        let role = assignment.role;
        let key = role.key();
        let title = role_name(role).say(cx);
        let mut name = div().child(text(title.clone()).style(Type::of(15., 560, 22.)).wrap());
        if !assignment.fallbacks.is_empty() {
            name = name.child(
                text(FALLBACK.say(cx))
                    .style(Type::of(13., 450, 20.))
                    .color(p.fg_muted),
            );
        } else if role != Role::Pictures {
            let shown = self.fallbacks_open.contains(&role);
            name = name.child(
                button(
                    SharedString::from(format!("fallbacks-{key}")),
                    FALLBACK.say(cx),
                )
                .in_row()
                .ghost()
                .lettering(13.)
                .tall(26.)
                .sides(0.)
                .start()
                .icon(if shown {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
                .on_click(cx.listener(move |screen, _, _, cx| {
                    if shown {
                        screen.fallbacks_open.retain(|open| *open != role);
                    } else {
                        screen.fallbacks_open.push(role);
                    }
                    cx.notify();
                })),
            );
        }
        let actual = assignment.model().and_then(|id| now.model(id));
        let ai = match actual {
            Some(model) => {
                let blind = role == Role::Pictures && !model.sees;
                let state = if assignment.missing {
                    MISSING
                } else if blind {
                    Word("그림 읽기 불가", "Images unavailable")
                } else {
                    billing(model)
                };
                let mut ai = div()
                    .child(
                        text(ai_name(model, cx))
                            .style(Type::of(14., 500, 20.))
                            .ellipsis(),
                    )
                    .child(text(state.say(cx)).style(Type::of(13., 430, 18.)).color(
                        if assignment.missing || blind {
                            p.warn
                        } else {
                            p.fg_muted
                        },
                    ));
                if assignment.missing {
                    ai = ai.child(
                        self.connect_button(
                            SharedString::from(format!("connect-{key}")),
                            RECONNECT.say(cx),
                            Some(model.id.clone()),
                            cx,
                        )
                        .ghost()
                        .lettering(13.)
                        .tall(27.)
                        .sides(0.)
                        .start(),
                    );
                }
                ai
            }
            None => div().child(
                text(if now.loading {
                    "…".into()
                } else {
                    NO_AI.say(cx)
                })
                .style(Type::of(13., 430, 20.))
                .color(p.fg_muted),
            ),
        };
        let choices = model_choices(now, assignment);
        let default = assignment.default.as_ref().map(|id| model_name(now, id));
        let default = match default {
            Some(model) => format!("{} · {model}", DEFAULT.say(cx)).into(),
            None => DEFAULT.say(cx),
        };
        let labels = std::iter::once(default)
            .chain(choices.iter().map(|model| label(model, cx)))
            .collect();
        let chosen = assignment
            .named
            .as_ref()
            .and_then(|id| choices.iter().position(|model| model.id == *id))
            .map(|at| at + 1);
        let chosen = if assignment.named.is_none() {
            Some(0)
        } else {
            chosen
        };
        let ids: Vec<_> = choices.iter().map(|model| model.id.clone()).collect();
        let choose = with(
            move |at: usize| Act::SetRole(role, at.checked_sub(1).map(|at| ids[at].clone())),
            cx,
        );
        let models = select(
            SharedString::from(format!("model-{key}")),
            title.clone(),
            labels,
            chosen,
        )
        .width(width.model)
        .disabled(now.saving || now.loading)
        .hint(assignment.named.clone().unwrap_or_default())
        .on_choose(choose);
        let levels = effort_choices(actual, assignment.effort.as_ref());
        let level_labels = std::iter::once(DEFAULT.say(cx))
            .chain(levels.iter().map(|level| effort_name(level).say(cx)))
            .collect();
        let chosen = assignment
            .effort
            .as_ref()
            .and_then(|effort| levels.iter().position(|level| level == effort))
            .map_or(0, |at| at + 1);
        let no_levels =
            actual.is_none_or(|model| model.efforts.is_empty()) && assignment.effort.is_none();
        let effort = select(
            SharedString::from(format!("effort-{key}")),
            format!("{title} · {}", EFFORT.say(cx)),
            level_labels,
            Some(chosen),
        )
        .width(width.effort)
        .disabled(now.saving || now.loading || no_levels)
        .on_choose(with(
            move |at: usize| {
                Act::SetRoleEffort(role, at.checked_sub(1).map(|at| levels[at].clone()))
            },
            cx,
        ));
        let main = row(width)
            .min_h(px(62.))
            .py(px(10.))
            .child(column(width.role, name))
            .child(column(width.ai, ai))
            .child(column(width.model, models))
            .child(column(width.effort, effort));
        let mut row = div().border_t_1().border_color(p.line_soft).child(main);
        if !assignment.fallbacks.is_empty() || self.fallbacks_open.contains(&role) {
            row = row.child(self.fallbacks(now, assignment, width, cx));
        }
        row
    }

    fn fallbacks(&self, now: &Advanced, assignment: &Assignment, width: &Widths, cx: &Cx) -> Div {
        let role = assignment.role;
        let mut rows = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pl(px(width.sides + width.role + width.gap))
            .pr(px(width.sides))
            .pb(px(12.));
        for (at, id) in assignment.fallbacks.iter().enumerate() {
            let missing = now.model(id).is_none_or(|model| !model.connected);
            let name = now
                .model(id)
                .map(|model| label(model, cx))
                .unwrap_or_else(|| id.clone());
            let mut left = assignment.fallbacks.clone();
            left.remove(at);
            let mut row = div().flex().items_center().gap(px(12.)).child(
                text(name)
                    .style(Type::of(13., 450, 20.))
                    .color(cx.colors().fg_2),
            );
            if missing {
                row = row.child(
                    text(MISSING.say(cx))
                        .style(Type::of(13., 450, 20.))
                        .color(cx.colors().warn),
                );
            }
            rows = rows.child(
                row.child(
                    button(
                        SharedString::from(format!("remove-{}-{at}", role.key())),
                        REMOVE.say(cx),
                    )
                    .in_row()
                    .ghost()
                    .lettering(13.)
                    .tall(28.)
                    .disabled(now.saving)
                    .on_click(ask(Act::SetFallbacks(role, left), cx)),
                ),
            );
        }
        if assignment.fallbacks.len() < 2 && role != Role::Pictures {
            let own = assignment.model().and_then(|id| now.model(id));
            let choices: Vec<_> = now
                .models
                .iter()
                .filter(|model| {
                    model.connected
                        && Some(&model.id) != assignment.model()
                        && !assignment.fallbacks.contains(&model.id)
                        && own.is_some_and(|own| {
                            (own.billing == Billing::Local) == (model.billing == Billing::Local)
                        })
                })
                .collect();
            let names = choices.iter().map(|model| label(model, cx)).collect();
            let ids: Vec<_> = choices.iter().map(|model| model.id.clone()).collect();
            let all = assignment.fallbacks.clone();
            let disabled = now.saving || now.loading || ids.is_empty();
            rows = rows.child(
                select(
                    SharedString::from(format!("add-fallback-{}", role.key())),
                    FALLBACK.say(cx),
                    names,
                    None,
                )
                .width((width.ai + width.gap + width.model).min(480.))
                .hint(ADD.say(cx))
                .disabled(disabled)
                .on_choose(with(
                    move |at: usize| {
                        let mut all = all.clone();
                        all.push(ids[at].clone());
                        Act::SetFallbacks(role, all)
                    },
                    cx,
                )),
            );
        }
        rows
    }
}

fn row(width: &Widths) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(width.gap))
        .px(px(width.sides))
}

fn column(width: f32, content: impl IntoElement) -> Div {
    div().flex_none().w(px(width)).min_w_0().child(content)
}

fn model_choices<'a>(now: &'a Advanced, assignment: &Assignment) -> Vec<&'a Model> {
    now.models
        .iter()
        .filter(|model| {
            assignment.named.as_ref() == Some(&model.id)
                || model.connected && (assignment.role != Role::Pictures || model.sees)
        })
        .collect()
}

fn effort_choices(model: Option<&Model>, chosen: Option<&SharedString>) -> Vec<SharedString> {
    let mut all = model.map(|model| model.efforts.clone()).unwrap_or_default();
    if let Some(chosen) = chosen.filter(|chosen| !all.contains(chosen)) {
        all.push(chosen.clone());
    }
    all
}

fn numbers(now: &Advanced, cx: &Cx) -> Vec<Setting> {
    let ways = &now.tuning;
    let automatic = Word("자동 · 최대 15", "Auto · up to 15").say(cx);
    let names = std::iter::once(automatic)
        .chain((1..=32).map(|n| n.to_string().into()))
        .collect();
    let concurrent = Word("동시 요청", "Requests at once").say(cx);
    let concurrent = setting(concurrent.clone()).control(
        select(
            "concurrent",
            concurrent,
            names,
            Some(ways.concurrent.unwrap_or(0)),
        )
        .width(170.)
        .disabled(now.saving)
        .on_choose(with(
            |n| Act::Tune(Tune::Concurrent((n > 0).then_some(n))),
            cx,
        )),
    );
    let mut characters: Vec<_> = (1_000..=8_000).step_by(500).collect();
    if !characters.contains(&ways.characters) {
        characters.push(ways.characters);
        characters.sort_unstable();
    }
    vec![
        concurrent,
        number(
            "lines",
            Word("요청당 줄 수", "Lines per request"),
            ways.lines,
            (1..=30).collect(),
            Tune::Lines,
            now.saving,
            cx,
        ),
        number(
            "characters",
            Word("요청당 글자 수", "Characters per request"),
            ways.characters,
            characters,
            Tune::Characters,
            now.saving,
            cx,
        ),
        number(
            "repairs",
            Word("번역 수정 횟수", "Revision passes"),
            ways.repairs,
            (0..=2).collect(),
            Tune::Repairs,
            now.saving,
            cx,
        ),
    ]
}

fn number(
    id: &'static str,
    title: Word,
    value: usize,
    values: Vec<usize>,
    change: fn(usize) -> Tune,
    busy: bool,
    cx: &Cx,
) -> Setting {
    let chosen = values.iter().position(|known| *known == value);
    let labels = values
        .iter()
        .map(|value| value.to_string().into())
        .collect();
    let title = title.say(cx);
    setting(title.clone()).control(
        select(id, title, labels, chosen)
            .width(170.)
            .disabled(busy)
            .on_choose(with(move |at: usize| Act::Tune(change(values[at])), cx)),
    )
}

type SwitchRow = (&'static str, Word, bool, fn(bool) -> Tune);

fn switches(now: &Advanced, cx: &Cx) -> Vec<Setting> {
    let ways = &now.tuning;
    let rows: [SwitchRow; 6] = [
        (
            "names-first",
            Word("이름 먼저 번역", "Names first"),
            ways.names_first,
            Tune::NamesFirst,
        ),
        (
            "memory",
            Word("번역 메모리", "Translation memory"),
            ways.memory,
            Tune::Memory,
        ),
        (
            "terms-first",
            Word("번역 전 용어 정하기", "Settle terms first"),
            ways.terms_first,
            Tune::TermsFirst,
        ),
        (
            "term-questions",
            Word("번역 중 용어 질문", "Ask about terms"),
            ways.term_questions,
            Tune::TermQuestions,
        ),
        (
            "reuse",
            Word("이전 버전 번역 재사용", "Reuse previous translations"),
            ways.reuse,
            Tune::Reuse,
        ),
        (
            "compact",
            Word("짧은 줄 묶어 번역", "Batch short lines"),
            ways.compact,
            Tune::Compact,
        ),
    ];
    rows.into_iter()
        .map(|(id, title, on, change)| {
            let title = title.say(cx);
            let toggle =
                toggle(id, title.clone(), on).says(if on { words::ON } else { words::OFF }.say(cx));
            setting(title).control(if now.saving {
                toggle.still()
            } else {
                toggle.on_click(ask(Act::Tune(change(!on)), cx))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Source;

    #[test]
    fn a_disconnected_choice_stays_visible_but_cannot_be_assigned_to_another_role() {
        let sample = crate::sample::Sample::default();
        let mut now = sample.settings().advanced.clone();
        let gone: SharedString = "google/gemini-3.8-flash".into();
        for model in std::sync::Arc::make_mut(&mut now.models) {
            if model.id == gone {
                model.connected = false;
            }
        }
        let mut chosen = now.roles[1].clone();
        chosen.named = Some(gone.clone());
        assert!(
            model_choices(&now, &chosen)
                .iter()
                .any(|model| model.id == gone)
        );
        assert!(
            !model_choices(&now, &now.roles[0])
                .iter()
                .any(|model| model.id == gone)
        );
    }

    #[test]
    fn pictures_offer_only_models_that_can_read_them() {
        let sample = crate::sample::Sample::default();
        let mut now = sample.settings().advanced.clone();
        let blind = now.models[0].id.clone();
        std::sync::Arc::make_mut(&mut now.models)[0].sees = false;
        let pictures = now
            .roles
            .iter()
            .find(|role| role.role == Role::Pictures)
            .unwrap();
        assert!(
            !model_choices(&now, pictures)
                .iter()
                .any(|model| model.id == blind)
        );
        assert!(
            model_choices(&now, &now.roles[0])
                .iter()
                .any(|model| model.id == blind)
        );
    }
}
