//! The states of this screen.

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    ScrollHandle, WeakEntity, Window,
};
use moru_frame::{
    Desk, Offer, Place, Section, Shell, Side, before_start,
    shots::{Shot, shot},
    words::KOREAN,
};
use moru_ui::single;

use crate::{
    Accounts, Ais, Within,
    data::{Failed, Refusal, SignIn, Stands, Step, Why},
    sample::Sample,
};

/// A page that asks for an AI, as the start of a translation does.
struct Host {
    ais: Entity<Ais>,
    scroll: ScrollHandle,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        single("host", &self.scroll).child(self.ais.clone())
    }
}

pub fn open(
    sample: Sample,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    let mut ais = |within| cx.new(|cx| Ais::new(desk.clone(), shell.clone(), within, window, cx));
    match place {
        Place::Settings(_) => ais(Within::Settings).into(),
        Place::Ais => {
            let (ais, scroll) = (ais(Within::Start), ScrollHandle::new());
            cx.new(|_| Host { ais, scroll }).into()
        }
        _ => cx.new(|cx| Accounts::new(desk, shell, cx)).into(),
    }
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Accounts).side(Side::Translate)
}

/// Before Microsoft lets anybody sign in here.
fn officially(name: &'static str) -> Shot<Sample> {
    state(name).data(Sample::play_officially)
}

fn ai(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Settings(Section::Ais))
}

/// The question before all packs go to the official launcher.
fn ask_about_all(screen: &mut Accounts, window: &mut Window, cx: &mut Context<Accounts>) {
    let offer = Offer {
        to: KOREAN.say(cx),
        is_translated: true,
    };
    let question = before_start(offer, Some(7), screen.shell.clone(), |_, _| {}, cx);
    screen
        .shell
        .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
        .ok();
}

/// With what somebody has connected.
fn connected(name: &'static str) -> Shot<Sample> {
    ai(name).data(Sample::connect)
}

/// While somebody signs in for the first time, the official launcher is who plays.
fn signing_in(name: &'static str, sign_in: fn() -> SignIn) -> Shot<Sample> {
    state(name).data(move |sample| {
        sample.change(|accounts| {
            accounts.players.clear();
            accounts.sign_in = sign_in();
        })
    })
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        officially("settings-accounts").data(|sample| sample.change(|all| all.moru = None)),
        officially("settings-accounts-signed"),
        officially("settings-accounts-joining").data(|sample| {
            sample.change(|accounts| {
                accounts.joins_moru = true;
                accounts.moru = None;
            })
        }),
        state("settings-accounts-many").data(|sample| sample.change(|all| all.moru = None)),
        state("settings-accounts-asks").then(|_: &mut Accounts, window, cx| {
            // The window is still at work on its own.
            cx.defer_in(window, ask_about_all)
        }),
        state("settings-accounts-nobody").data(Sample::sign_out),
        signing_in("settings-accounts-browser", || SignIn::Browser),
        signing_in("settings-accounts-checking", || SignIn::Checking),
        signing_in("settings-accounts-code", Sample::code),
        signing_in("settings-accounts-not-yet", || SignIn::Refused {
            why: Refusal::NotYet,
            details: "".into(),
        }),
        signing_in("settings-accounts-minor", Sample::refusal),
        ai("ai"),
        ai("ai-found").data(found),
        ai("ai-more").then(|ais: &mut Ais, _, cx| ais.show_others(true, cx)),
        asks("ai-key", "google"),
        asks("ai-refused", "google").data(|sample| sample.connecting("google", Step::Refused)),
        asks("ai-unkept", "google").data(|sample| sample.connecting("google", Step::Unkept)),
        asks("ai-checking", "google").data(|sample| sample.connecting("google", Step::Checking)),
        asks("ai-server", "custom"),
        connected("ai-connected"),
        connected("ai-connected-more").then(|ais: &mut Ais, _, cx| ais.show_others(true, cx)),
        connected("ai-expired").data(|sample| sample.stand("chatgpt", Stands::SignedOut)),
        connected("ai-offline").data(|sample| sample.change(|accounts| accounts.offline = true)),
        with_dots(
            ai("ai-looking").data(|sample| sample.change(|accounts| accounts.looking = true)),
        ),
        signs_in("ai-browser", || Step::Browser),
        signs_in("ai-code", Sample::chatgpt_code),
        with_dots(signs_in("ai-code-coming", || Step::Code(None))),
        signs_in("ai-code-over", || Sample::code_failed(Why::TooLate)),
        signs_in("ai-code-denied", || Sample::code_failed(Why::Denied)),
        signs_in("ai-code-failed", || Sample::code_failed(Why::Other)),
        signs_in("ai-failed", || {
            Step::Failed(Failed {
                why: Why::TooLate,
                with_code: false,
                details: "signin-timed-out: nobody signed in".into(),
            })
        }),
    ]
}

/// The dots come after a second, which is counted from the last act.
fn with_dots(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|_: &mut Ais, _, _| ()).after(1200)
}

/// Somebody signs in to ChatGPT.
fn signs_in(name: &'static str, step: fn() -> Step) -> Shot<Sample> {
    ai(name).data(move |sample| sample.connecting("chatgpt", step()))
}

/// Somebody is signed in to both subscriptions on this computer.
fn found(sample: &mut Sample) {
    sample.stand("chatgpt", Stands::Ready);
    sample.stand("claude", Stands::Ready);
}

/// The page that asks for the key of one.
fn asks(name: &'static str, id: &'static str) -> Shot<Sample> {
    ai(name).then(move |ais: &mut Ais, window, cx| ais.ask_for(id.into(), window, cx))
}
