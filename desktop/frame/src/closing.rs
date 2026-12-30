//! A game that was asked to close. moru ends none of its own accord, as what it hasn't saved would be lost: only the person does,
//! and is asked once more.

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, IntoElement, Render, Subscription,
    WeakEntity, Window,
};
use moru_ui::{Button, Icon, Leave, button, dialog};

use crate::{Shell, Word, words::CLOSE};

/// How far that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// It was asked to, and may be saving.
    Asked,
    /// It is still there after a while: it saves for long, or doesn't answer.
    Stays,
}

const CLOSES: Word = Word("끄는 중", "Stopping");
/// Of one that stays: how it is, and what can still be done in it.
pub const STAYS: Word = Word(
    "게임이 아직 저장하고 있거나 답하지 않아요",
    "The game is still saving or isn’t responding",
);
pub const LEAVE_THERE: Word = Word(
    "게임 안의 메뉴에서 나가 주세요",
    "Quit from the menu in the game",
);
const BY_FORCE: Word = Word("강제로 끄기", "Force quit");
const ASK: Word = Word("게임을 강제로 끌까요?", "Force quit the game?");
const LOSES: Word = Word(
    "아직 저장하고 있을 수 있어요. 저장하지 않은 내용은 사라져요.",
    "It may still be saving. Anything unsaved will be lost.",
);
const WAIT: Word = Word("더 기다리기", "Keep waiting");

/// Where the button was that asked it to, for as long as it may be closing because of that.
pub fn closes(cx: &App) -> Button {
    button("closes", CLOSES.say(cx))
        .icon(Icon::Square)
        .busy(true)
        .disabled(true)
}

/// What ends it all the same. Whoever presses it is asked with [`ask_by_force`].
pub fn by_force(cx: &App) -> Button {
    button("by-force", BY_FORCE.say(cx))
        .danger()
        .icon(Icon::Square)
}

type Stop = Box<dyn FnOnce(&mut App)>;

/// The question before that.
struct ByForce {
    shell: WeakEntity<Shell>,
    stop: Option<Stop>,
    _watch: Subscription,
}

/// Asks before a game is ended by force, and does it then. The question goes by itself when the game does: `is_there` is looked at
/// whenever something has changed in `of`.
pub fn ask_by_force<T: 'static>(
    of: &Entity<T>,
    is_there: impl Fn(&T) -> bool + 'static,
    stop: impl FnOnce(&mut App) + 'static,
    shell: &WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) {
    let question = cx.new(|cx| ByForce {
        shell: shell.clone(),
        stop: Some(Box::new(stop)),
        _watch: cx.observe_in(of, window, move |ask: &mut ByForce, of, window, cx| {
            if !is_there(of.read(cx)) {
                ask.leave(window, cx);
            }
        }),
    });
    shell
        .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
        .ok();
}

impl ByForce {
    fn leave(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell
            .update(cx, |shell, cx| shell.ask(None, window, cx))
            .ok();
    }
}

impl Render for ByForce {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stop = cx.listener(|ask, _: &ClickEvent, window, cx| {
            ask.leave(window, cx);
            if let Some(stop) = ask.stop.take() {
                stop(cx);
            }
        });
        let wait = cx.listener(|ask, _: &ClickEvent, window, cx| ask.leave(window, cx));
        dialog("stop-by-force", ASK.say(cx))
            .says(LOSES.say(cx))
            .answer(by_force(cx).on_click(stop))
            .answer(button("wait", WAIT.say(cx)).first().on_click(wait))
            .on_close(
                CLOSE.say(cx),
                cx.listener(|ask, _: &Leave, window, cx| ask.leave(window, cx)),
            )
    }
}
