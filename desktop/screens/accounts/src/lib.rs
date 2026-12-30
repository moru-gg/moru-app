//! 「계정」: who plays, and who is known at moru.gg. And 「AI 연결」, what translates.

mod ais;
pub mod data;
#[cfg(test)]
mod errand;
mod parts;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, ClipboardKind, Context, Entity, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window,
    div, px, size,
};
use moru_frame::{Account, Desk, Place, Shell, Word, among_settings, say, words as common};
use moru_ui::{
    Colors, Icon, Setting, Type, button, heading, icon, icon_button, picture, setting, settings,
    stuck, text, waits,
};

pub use ais::{Ais, Chosen, SERVER, Within};
pub use words::refusal;

use crate::{
    data::{Accounts as Known, Act, Player, Refusal, SignIn, Source},
    parts::{WithCode, code_entry, signing_in, small},
};

pub struct Accounts {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    scroll: ScrollHandle,
    /// How often a sign-in was over when this was looked at last, as [`sign_ins`] counts them.
    signed_in: usize,
    _watch: [Subscription; 2],
}

type Cx<'a> = Context<'a, Accounts>;

/// Keeps the mark in the bar at who plays, whether this screen is open or not.
pub fn follow(
    desk: &Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    cx: &mut App,
) -> Subscription {
    let change = move |desk: &Entity<Desk<dyn Source>>, cx: &mut App| {
        let accounts = desk.read(cx).accounts();
        let account = accounts
            .players
            .iter()
            .find(|player| player.in_use)
            .map(|player| Account {
                name: player.name.clone(),
                head: player.head.clone(),
            });
        shell
            .update(cx, |shell, cx| {
                shell.change_bar(|bar| bar.account = account, cx)
            })
            .ok();
    };
    let watch = cx.observe(desk, {
        let change = change.clone();
        move |desk, cx| change(&desk, cx)
    });
    // The window may be in the middle of being made.
    let desk = desk.clone();
    cx.defer(move |cx| change(&desk, cx));
    watch
}

impl Accounts {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.follow(window, cx)
            }),
            say(&desk, &shell, cx),
        ];
        Self {
            signed_in: sign_ins(&desk.read(cx).accounts()),
            desk,
            shell,
            scroll: ScrollHandle::new(),
            _watch: watch,
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Cx) {
        let now = sign_ins(&self.desk.read(cx).accounts());
        if std::mem::replace(&mut self.signed_in, now) != now {
            let shell = self.shell.clone();
            // The desk is still in the middle of telling everybody. Whoever came only for this goes on where it was needed.
            window.defer(cx, move |window, cx| {
                shell.update(cx, |shell, cx| shell.is_done(window, cx)).ok();
            });
        }
        cx.notify();
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn copy(&mut self, code: &SharedString, cx: &mut Cx) {
        cx.write_clipboard(
            ClipboardKind::Standard,
            ClipboardItem::new_string(code.to_string()),
        );
        self.shell
            .update(cx, |shell, cx| shell.say(words::COPIED.say(cx), cx))
            .ok();
    }
}

/// How many came to something, or to nothing that is said better where somebody came from.
fn sign_ins(known: &Known) -> usize {
    known.signed_in + known.turned_back
}

fn ask(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

impl Render for Accounts {
    fn render(&mut self, _: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let known = self.desk.read(cx).accounts();
        let title = words::ACCOUNTS.say(cx);
        let page = among_settings(Place::Accounts, &self.shell, &self.scroll, title)
            .for_experts(known.for_experts)
            .note(words::PICK.say(cx));
        let is_idle = matches!(known.sign_in, SignIn::None | SignIn::Refused { .. });
        // The first one has a row of his own for it.
        let page = match is_idle && !known.players.is_empty() {
            true => page.beside(
                button("add", words::ADD.say(cx))
                    .in_row()
                    .icon(Icon::Plus)
                    .on_click(ask(Act::SignIn(None), cx)),
            ),
            false => page,
        };
        let play = match &known.sign_in {
            SignIn::Code { code, .. } => vec![self.code(code, cx)],
            SignIn::Browser => vec![waiting(words::GOES_ON_THERE.say(cx), true, cx)],
            SignIn::Checking => vec![waiting(words::LOOKS_FOR_GAME.say(cx), false, cx)],
            SignIn::Refused { why, details } => {
                vec![refused(*why, details, cx), who_plays(&known, cx)]
            }
            SignIn::None => vec![who_plays(&known, cx)],
        };
        page.children(play)
            .child(heading(words::MORU.say(cx), None, cx))
            .child(settings(vec![member(&known, cx)]))
            .child(
                div().mt(px(12.)).child(
                    text(words::LEGAL)
                        .style(Type::of(13., 400, 20.))
                        .wrap()
                        .color(cx.colors().fg_muted),
                ),
            )
    }
}

impl Accounts {
    fn code(&self, code: &SharedString, cx: &mut Cx) -> AnyElement {
        let copied = code.clone();
        let copy =
            cx.listener(move |screen: &mut Self, _: &ClickEvent, _, cx| screen.copy(&copied, cx));
        let does = WithCode {
            copy: Box::new(copy),
            open: Box::new(ask(Act::OpenLink, cx)),
            stop: Some(Box::new(ask(Act::CancelSignIn, cx))),
        };
        code_entry(words::MICROSOFT.say(cx), Some(code.clone()), does, cx).into_any_element()
    }
}

/// While somebody signs in without having to do anything here.
fn waiting(what: SharedString, in_browser: bool, cx: &mut Cx) -> AnyElement {
    let p = cx.colors();
    let what = text(what).style(Type::of(15., 400, 22.)).wrap();
    let with_code = in_browser.then(|| {
        button("with-code", words::WITH_CODE.say(cx))
            .in_row()
            .on_click(ask(Act::SignInWithCode, cx))
    });
    signing_in(words::MICROSOFT.say(cx), cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(waits("signing-in").at_once())
                .child(what.color(p.fg)),
        )
        .child(
            div().flex().gap(px(8.)).children(with_code).child(
                button("stop", words::STOP.say(cx))
                    .in_row()
                    .ghost()
                    .on_click(ask(Act::CancelSignIn, cx)),
            ),
        )
        .into_any_element()
}

/// Why an account can't play, and what can be done about it.
fn refused(why: Refusal, details: &SharedString, cx: &mut Cx) -> AnyElement {
    let (what, then) = words::refusal(why);
    let other = match why {
        Refusal::Minor | Refusal::Guardian => {
            small("family", words::FAMILY.say(cx)).on_click(ask(Act::OpenFamily, cx))
        }
        _ => small("again", words::AGAIN.say(cx)).on_click(ask(Act::SignIn(None), cx)),
    };
    let line = stuck("refused", Icon::Alert, what.say(cx))
        .in_line()
        .says(then.say(cx));
    let line = match details.is_empty() {
        true => line,
        false => line.raw_cause(common::DETAILS.say(cx), details.clone()),
    };
    line.action(other).into_any_element()
}

/// Those who can play, and the official launcher after them.
fn who_plays(known: &Known, cx: &mut Cx) -> AnyElement {
    let players = known.players.iter().enumerate();
    let mut all: Vec<_> = players.map(|(ix, one)| player(ix, one, cx)).collect();
    if all.is_empty() {
        let sign_in = small("sign-in", words::SIGN_IN.say(cx));
        all.push(
            setting(words::NOBODY.say(cx))
                .what_for(words::PLAYS_HERE.say(cx))
                .control(sign_in.on_click(ask(Act::SignIn(None), cx))),
        );
    }
    let officially = setting(words::OFFICIALLY.say(cx))
        .what_for(words::OFFICIAL_IS.say(cx))
        .control(match known.officially {
            true => in_use(words::OFFICIAL_IN_USE, cx).into_any_element(),
            false => small("officially", words::PICK_THERE.say(cx))
                .on_click(ask(Act::PlayOfficially, cx))
                .into_any_element(),
        });
    all.push(officially);
    settings(all).into_any_element()
}

/// What starts the game now.
fn in_use(words: Word, cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(Icon::Check, 16., p.ok))
        .child(
            text(words.say(cx))
                .style(Type::of(15., 400, 22.))
                .color(p.ok),
        )
}

fn player(ix: usize, player: &Player, cx: &mut Cx) -> Setting {
    let face = match &player.head {
        Some(head) => picture(head.clone())
            .pixelated()
            .made_for(size(px(20.), px(20.)))
            .round(3.)
            .size(px(20.))
            .into_any_element(),
        None => icon(Icon::User, 20., cx.colors().fg_2).into_any_element(),
    };
    let id = player.id.clone();
    let does = if player.signed_out.is_some() {
        small(("again", ix), words::AGAIN.say(cx))
            .on_click(ask(Act::SignIn(Some(id.clone())), cx))
            .into_any_element()
    } else if player.in_use {
        in_use(words::IN_USE, cx).into_any_element()
    } else {
        small(("use", ix), words::SWITCH.say(cx))
            .on_click(ask(Act::Use(id.clone()), cx))
            .into_any_element()
    };
    let leave = icon_button(("sign-out", ix), Icon::X, words::SIGN_OUT.say(cx));
    let what_for = match player.signed_out {
        Some(_) => words::SIGNED_OUT,
        None => words::OFFLINE_TOO,
    };
    setting(player.name.clone())
        .mark(face)
        .what_for(what_for.say(cx))
        .control(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(does)
                .child(leave.on_click(ask(Act::SignOut(id), cx))),
        )
}

/// Who somebody is at moru.gg.
fn member(known: &Known, cx: &mut Cx) -> Setting {
    let of = |name: SharedString, cx: &App| setting(name).what_for(words::TO_SHARE.say(cx));
    match &known.moru {
        Some(member) => of(member.handle.clone(), cx)
            .control(small("leave", words::SIGN_OUT.say(cx)).on_click(ask(Act::LeaveMoru, cx))),
        None if known.joins_moru => of(words::IN_BROWSER.say(cx), cx)
            .control(small("leave", words::STOP.say(cx)).on_click(ask(Act::CancelMoru, cx))),
        None => of("Discord".into(), cx).control(
            small("join", words::WITH_DISCORD.say(cx))
                .icon(Icon::External)
                .on_click(ask(Act::ConnectMoru, cx)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::sample::Sample;

    #[test]
    fn there_is_always_somebody_to_play_after_one_leaves() {
        let mut sample = Sample::default();
        let players = |sample: &Sample| -> Arc<Known> { sample.accounts() };
        let first = players(&sample).players[0].id.clone();
        sample.act(Act::SignOut(first));
        let left = players(&sample);
        assert_eq!(
            left.players.iter().filter(|player| player.in_use).count(),
            1
        );
    }
}
