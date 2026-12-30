//! The states of the first questions.

use gpui::{AnyView, App, AppContext as _, Context, WeakEntity, Window};
use moru_accounts::{
    data::{Stands, Step, Why},
    sample::Sample as Accounts,
};
use moru_frame::{
    Desk, Place, Shell, Side,
    shots::{Shot, shot},
};

use crate::{Desks, First, data::Offered, sample::All};

pub fn open(
    All {
        first,
        packs,
        accounts,
    }: All,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desks = Desks {
        first: cx.new(|_| Desk::new(Box::new(first) as _)),
        packs: cx.new(|_| Desk::new(Box::new(packs) as _)),
        accounts: cx.new(|_| Desk::new(Box::new(accounts) as _)),
    };
    let link = match place {
        Place::First(link) => link.clone(),
        _ => None,
    };
    cx.new(|cx| First::new(desks, shell, link, window, cx))
        .into()
}

/// With the packs of three other launchers. Nobody has signed in to play.
fn state(name: &'static str) -> Shot<All> {
    shot(name, Place::First(None)).data(|all: &mut All| {
        all.found();
        all.accounts.sign_out();
    })
}

/// Does something on the page. It asks the window to go somewhere, which has to be through with this first.
fn does(
    shot: Shot<All>,
    act: impl Fn(&mut First, &mut Window, &mut Context<First>) + Copy + 'static,
) -> Shot<All> {
    shot.then(move |_: &mut First, window, cx| cx.defer_in(window, act))
}

/// Somebody wants to play.
fn plays(shot: Shot<All>) -> Shot<All> {
    does(shot, |first, window, cx| {
        first.choose(Side::Play, window, cx)
    })
}

/// Somebody wants to translate.
fn translates(shot: Shot<All>) -> Shot<All> {
    does(shot, |first, window, cx| {
        first.choose(Side::Translate, window, cx)
    })
}

/// He signs in to ChatGPT for it.
fn signs_in(name: &'static str, step: fn() -> Step) -> Shot<All> {
    translates(state(name)).data(move |all| all.accounts.connecting("chatgpt", step()))
}

fn without_packs(name: &'static str) -> Shot<All> {
    plays(state(name).data(All::has_no_packs))
}

/// Somebody is signed in to both subscriptions on this computer.
fn signed_in(all: &mut All) {
    all.accounts.stand("chatgpt", Stands::Ready);
    all.accounts.stand("claude", Stands::Ready);
}

pub fn all() -> Vec<Shot<All>> {
    vec![
        state("first"),
        state("first-moru2").data(|all| all.first.change(|here| here.has_translated = true)),
        // Before the other launchers have been looked at.
        state("first-looking").data(|all| {
            all.has_no_packs();
            all.packs.library_mut().looking = true;
        }),
        state("first-nothing").data(All::has_no_packs),
        // Packs are played in the language they are written in.
        state("first-as-written").data(|all| all.first.change(|here| here.language = None)),
        plays(state("first-packs")),
        plays(state("first-packs-no-official"))
            .data(|all| all.first.change(|here| here.has_official = false)),
        does(plays(state("first-packs-last")), |first, _, cx| {
            first.show_leaf(5, cx)
        }),
        plays(state("first-packs-few")).data(|all| all.packs.library_mut().packs.truncate(3)),
        plays(state("first-packs-looking"))
            .data(|all| all.packs.library_mut().looking = true)
            .after(1200),
        without_packs("first-no-packs"),
        without_packs("first-no-packs-looking")
            .data(|all| all.first.change(|here| here.offered = Offered::Looking))
            .after(1200),
        without_packs("first-no-packs-offline")
            .data(|all| all.first.change(|here| here.offered = Offered::Nothing))
            .bar(|bar| bar.offline = true),
        translates(state("first-ai")),
        translates(state("first-ai-looking"))
            .data(|all| all.accounts.change(|accounts| accounts.looking = true))
            .after(1200),
        translates(state("first-ai-found").data(signed_in)),
        signs_in("first-browser", || Step::Browser),
        signs_in("first-code", Accounts::chatgpt_code),
        signs_in("first-code-over", || Accounts::code_failed(Why::TooLate)),
    ]
}
