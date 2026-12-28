//! The question whether moru's own mod goes into a pack: once for each, wherever it comes from.

use std::rc::Rc;

use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Icon, Leave, Room, Touch, Type, button, checkbox, dialog, icon, is_short, mix,
    pressable, text,
};
use serde::Deserialize;

use crate::{
    Shell,
    words::{CLOSE, Word, is_korean},
};

const QUESTION: Word = Word(
    "이 모드팩에 망치 모드를 넣을까요?",
    "Add Mangchi to this modpack?",
);
const WHAT: Word = Word(
    "게임에서 번역한 글을 보여 줘요",
    "It shows translated text in the game",
);
const WHERE: Word = Word(
    "망치 모드를 쓸 수 있는 모드팩에만 넣어요",
    "We’ll only add it to compatible modpacks",
);
const PUT: Word = Word("넣기", "Add");
const LEAVE: Word = Word("안 넣기", "Don’t add");
const ALWAYS: Word = Word(
    "다음부터 묻지 않고 넣기",
    "Always add Mangchi without asking",
);

/// What somebody says to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    pub put: bool,
    /// Every pack it runs in gets it from now on, and nobody is asked any more.
    pub always: bool,
}

impl Default for Answer {
    fn default() -> Self {
        Self {
            put: true,
            always: false,
        }
    }
}

type Say = Rc<dyn Fn(Answer, &mut Window, &mut App)>;

/// Among other things that are decided about a pack, `.mc-inline-ask`.
#[derive(IntoElement)]
pub struct AskMangchi {
    answer: Answer,
    packs: Option<usize>,
    is_cell: bool,
    say: Say,
}

/// `packs`: how many it is about, where several come at once.
pub fn ask_mangchi(
    answer: Answer,
    packs: Option<usize>,
    say: impl Fn(Answer, &mut Window, &mut App) + 'static,
) -> AskMangchi {
    AskMangchi {
        answer,
        packs,
        is_cell: false,
        say: Rc::new(say),
    }
}

impl AskMangchi {
    /// As one of several cells of the same height, on the ground they all have.
    pub fn cell(mut self) -> Self {
        self.is_cell = true;
        self
    }
}

fn in_either(cx: &App, korean: String, english: String) -> SharedString {
    if is_korean(cx) { korean } else { english }.into()
}

/// The question about several packs at once.
fn of_several(packs: usize, cx: &App) -> SharedString {
    let modpacks = if packs == 1 { "modpack" } else { "modpacks" };
    in_either(
        cx,
        format!("모드팩 {packs}개에 망치 모드를 넣을까요?"),
        format!("Add Mangchi to {packs} compatible {modpacks}?"),
    )
}

/// `.mc-hammer-badge`, so many pixels wide.
pub fn hammer(is_on: bool, side: f32, cx: &App) -> Div {
    let p = cx.colors();
    let (ground, edge, color) = match is_on {
        true => (mix(p.sage, 0.18, p.surface), mix(p.sage, 0.4, p.line), p.ok),
        false => (p.surface, p.line, p.fg_muted),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(if side > 30. { 8. } else { 6. }))
        .bg(ground)
        .border_1()
        .border_color(edge)
        .child(icon(
            Icon::Hammer,
            if side > 30. { 18. } else { 14. },
            color,
        ))
}

/// 「다음부터 묻지 않고 넣기」: whoever wants that wants it now, too.
fn always(answer: Answer, color: Hsla, say: Say, cx: &App) -> impl IntoElement + use<> {
    let turned = Answer {
        put: true,
        always: !answer.always,
    };
    let turn =
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| say(turned, window, cx);
    div()
        .id("always-line")
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .on_click(turn.clone())
        .child(
            checkbox("always", ALWAYS.say(cx), answer.always)
                .bold()
                .on_click(turn),
        )
        .child(text(ALWAYS.say(cx)).style(Type::SMALL).color(color))
}

impl RenderOnce for AskMangchi {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            answer,
            packs,
            is_cell,
            say,
        } = self;
        let small = Room::of(window).is_compact();
        let p = cx.colors();
        let question = match packs {
            Some(packs) => of_several(packs, cx),
            None => QUESTION.say(cx),
        };
        let (what, put) = match packs {
            Some(packs) => (
                SharedString::from(format!("{}. {}.", WHAT.say(cx), WHERE.say(cx))),
                in_either(cx, format!("넣기 ({packs}개)"), format!("Add ({packs})")),
            ),
            None => (WHAT.say(cx), PUT.say(cx)),
        };
        let (ground, edge) = match (is_cell, answer.put) {
            (true, _) => (p.surface, p.line_soft),
            (false, true) => (p.sage_soft, mix(p.sage, 0.42, p.line)),
            (false, false) => (p.bg_deep, p.line),
        };
        let (sides, ends) = match (is_cell, small) {
            (true, true) => (12., 10.),
            (true, false) => (16., 13.),
            (false, true) => (10., 9.),
            (false, false) => (13., 12.),
        };
        let choice = |id, label, is_on, put: bool, share: f32| Choice {
            id,
            label,
            is_on,
            share,
            small,
            answer: Answer {
                put,
                always: put && answer.always,
            },
            say: say.clone(),
        };
        div()
            .id("mangchi")
            .flex()
            .flex_col()
            .gap(px(if small { 7. } else { 9. }))
            .px(px(sides))
            .py(px(ends))
            .rounded(px(if is_cell { 8. } else { 9. }))
            .when(is_cell, |ask| ask.size_full())
            .bg(ground)
            .border_1()
            .border_color(edge)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(hammer(answer.put, 24., cx).mt(px(1.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(text(question).size(14.).leading(1.35).bold().wrap())
                            .child(
                                text(what)
                                    .style(Type::SMALL)
                                    .leading(1.35)
                                    .wrap()
                                    .color(p.fg_muted),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .when(is_cell, |row| row.mt_auto())
                    .child(choice("put", put, answer.put, true, 1.25))
                    .child(choice("leave", LEAVE.say(cx), !answer.put, false, 1.)),
            )
            .child(always(answer, p.fg_muted, say.clone(), cx))
    }
}

/// `.mc-seg-btn`: one of the two answers.
#[derive(IntoElement)]
struct Choice {
    id: &'static str,
    label: SharedString,
    is_on: bool,
    share: f32,
    small: bool,
    answer: Answer,
    say: Say,
}

impl RenderOnce for Choice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id, window, cx);
        let p = cx.colors();
        let is_over = touch.over > 0.;
        let is_yes = self.is_on && self.answer.put;
        let (ground, edge, color) = match (self.is_on, self.answer.put) {
            (true, true) if is_over => (p.surface_2, p.sage_strong, p.ok),
            (true, true) => (p.surface, p.sage, p.ok),
            (true, false) => (p.surface_2, p.cream, p.fg),
            (false, _) if is_over => (p.surface_2, p.line_strong, p.fg),
            (false, _) => (p.surface, p.line, p.fg_2),
        };
        let ring = mix(p.sage, 0.55, p.surface);
        let (say, answer) = (self.say, self.answer);
        let mut element = pressable(self.id, self.label.clone(), &touch, cx)
            .aria_selected(self.is_on)
            .on_click(move |_, window, cx| say(answer, window, cx))
            .relative()
            .flex()
            .flex_basis(px(0.))
            .items_center()
            .justify_center()
            .gap(px(5.))
            .h(px(if self.small { 28. } else { 30. }))
            .rounded(px(6.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .when(is_yes, |choice| {
                choice
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(ring),
                    )
                    .child(icon(Icon::Check, 13., color))
            })
            .child(text(self.label).style(Type::SMALL).semibold().color(color))
            .children(touch.ring(6., cx));
        element.style().flex_grow = Some(self.share);
        element
    }
}

/// What has to be known of a pack that Mangchi is offered for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Offer {
    /// The language it shows the texts in.
    pub to: SharedString,
    /// Whether there is a translation in the pack already.
    pub is_translated: bool,
}

impl Offer {
    fn shows(&self, cx: &App) -> SharedString {
        let to = &self.to;
        in_either(
            cx,
            format!("번역 파일로는 바꿀 수 없는 글도 게임 안에서 {to}로 보여 줘요"),
            format!("Shows text in {to} even when a translation file can’t change it"),
        )
    }

    /// What there is without it.
    fn keeps(&self, cx: &App) -> SharedString {
        match self.is_translated {
            true => KEEPS_TRANSLATION.say(cx),
            false => KEEPS_THE_REST.say(cx),
        }
    }
}

type GoOn = Box<dyn FnOnce(Answer, &mut App)>;

/// Asks it before a pack starts for the first time. Without an answer there is no start.
pub struct BeforeStart {
    offer: Offer,
    packs: Option<usize>,
    always: bool,
    shell: WeakEntity<Shell>,
    go_on: Option<GoOn>,
}

/// `packs`: how many it is about, where all of them are to start.
pub fn before_start(
    offer: Offer,
    packs: Option<usize>,
    shell: WeakEntity<Shell>,
    go_on: impl FnOnce(Answer, &mut App) + 'static,
    cx: &mut App,
) -> Entity<BeforeStart> {
    cx.new(|_| BeforeStart {
        offer,
        packs,
        always: false,
        shell,
        go_on: Some(Box::new(go_on)),
    })
}

impl BeforeStart {
    fn leave(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.ask(None, window, cx))
            .ok();
    }

    fn answer(&mut self, put: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        if let Some(go_on) = self.go_on.take() {
            let always = put && self.always;
            go_on(Answer { put, always }, cx);
        }
    }
}

impl Render for BeforeStart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let no = cx.listener(|ask, _: &ClickEvent, window, cx| ask.answer(false, window, cx));
        let yes = cx.listener(|ask, _: &ClickEvent, window, cx| ask.answer(true, window, cx));
        let no = button("no-mangchi", NO.say(cx)).on_click(no);
        let yes = button("put-mangchi", YES.say(cx))
            .primary()
            .icon(Icon::Plus)
            .on_click(yes);
        let ask = cx.entity();
        let turn = move |answer: Answer, _: &mut Window, cx: &mut App| {
            ask.update(cx, |ask, cx| {
                ask.always = answer.always;
                cx.notify();
            });
        };
        let answer = Answer {
            put: true,
            always: self.always,
        };
        let p = cx.colors();
        let shows = text(self.offer.shows(cx))
            .style(Type::of(15., 400, 24.))
            .balanced();
        let keeps = text(self.offer.keeps(cx))
            .style(Type::of(14., 430, 22.))
            .balanced()
            .color(p.fg_muted);
        let always = always(answer, p.fg_2, Rc::new(turn), cx);
        let question = match self.packs {
            Some(packs) => of_several(packs, cx),
            None => OFFER.say(cx),
        };
        dialog("before-start", question)
            .child(shows)
            .child(keeps)
            .child(div().flex().mt(px(8.)).child(always))
            .answer(no)
            .answer(yes)
            .on_close(
                CLOSE.say(cx),
                cx.listener(|ask, _: &Leave, window, cx| ask.leave(window, cx)),
            )
    }
}

type SayPut = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Offers it for one pack, beside other things. Nothing waits for the answer: without one it isn't put in, and is asked before
/// the pack starts.
#[derive(IntoElement)]
pub struct OfferMangchi {
    offer: Offer,
    say: SayPut,
}

pub fn offer_mangchi(
    offer: Offer,
    say: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> OfferMangchi {
    OfferMangchi {
        offer,
        say: Rc::new(say),
    }
}

impl RenderOnce for OfferMangchi {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let to = &self.offer.to;
        let what = match self.offer.is_translated {
            true => in_either(
                cx,
                format!("다음에 게임을 켜면 번역 파일로 바꿀 수 없던 글까지 {to}로 보여요"),
                format!(
                    "Next time you play, you’ll see text in {to} that translation files alone can’t change"
                ),
            ),
            false => self.offer.shows(cx),
        };
        let answer = |put: bool| {
            let say = self.say.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| say(put, window, cx)
        };
        let no = button("no-mangchi", NO.say(cx)).ghost();
        let yes = button("put-mangchi", YES.say(cx)).icon(Icon::Plus);
        let [no, yes] = [(no, false), (yes, true)]
            .map(|(button, put)| button.tall(34.).lettering(14.).on_click(answer(put)));
        let p = cx.colors();
        let says = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                text(OFFER.say(cx))
                    .style(Type::of(16., 630, 23.))
                    .wrap()
                    .color(p.fg),
            )
            .child(
                text(what)
                    .style(Type::of(14., 400, 20.))
                    .wrap()
                    .color(p.fg_2),
            )
            .child(
                text(self.offer.keeps(cx))
                    .style(Type::of(13., 500, 23.))
                    .wrap()
                    .color(p.fg_muted),
            )
            .gap(px(3.));
        let answers = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(no)
            .child(yes);
        let (ends, sides) = match is_short(window) {
            true => (10., 12.),
            false => (13., 16.),
        };
        div()
            .flex()
            .px(px(sides))
            .py(px(ends))
            .rounded(px(8.))
            .border_1()
            .border_color(p.line)
            .flex_col()
            .gap(px(8.))
            .bg(p.bg)
            .child(says)
            .child(answers)
    }
}

const OFFER: Word = Word(
    "이 모드팩에 망치 모드를 넣을까요?",
    "Add the Mangchi mod to this modpack?",
);
const KEEPS_TRANSLATION: Word = Word(
    "넣지 않아도 게임에 넣은 번역은 그대로예요",
    "Your existing translation works with or without it",
);
const KEEPS_THE_REST: Word = Word(
    "넣지 않아도 나머지 글은 번역할 수 있어요",
    "You can still translate the rest without it",
);
const YES: Word = Word("망치 모드 넣기", "Add Mangchi");
const NO: Word = Word("넣지 않기", "Don’t add");
