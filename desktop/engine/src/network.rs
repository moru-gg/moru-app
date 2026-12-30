//! Whether there is a network. Who meets none says so; from then on it is asked for now and then, and what has to wait for
//! it goes on by itself once it is back.

use std::time::Duration;

use gpui::Context;
use moru_frame::NoCurseForge;
use moru_launcher::{CancellationToken, Error, Query, Site};

use crate::{Changed, Engine};

const PAUSE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct Network {
    is_gone: bool,
    is_asked_for: bool,
}

impl Engine {
    pub fn is_offline(&self) -> bool {
        self.network.is_gone
    }

    /// Why there was nothing from CurseForge, as far as that is known by now: whose fault silence is shows a little later.
    pub(crate) fn by_now(&self, why: NoCurseForge) -> NoCurseForge {
        match why {
            NoCurseForge::Silent if self.is_offline() => NoCurseForge::Offline,
            why => why,
        }
    }

    /// To be told of errors that may come from there being no network.
    pub(crate) fn met(&mut self, error: &Error, cx: &mut Context<Self>) {
        if matches!(error, Error::Offline { .. }) {
            self.miss_network(cx);
        }
    }

    /// Something waits for the network, which may be gone.
    pub(crate) fn miss_network(&mut self, cx: &mut Context<Self>) {
        if !self.network.is_asked_for {
            self.network.is_asked_for = true;
            self.ask_for_network(true, cx);
        }
    }

    /// To know at once whether it is back.
    pub(crate) fn look_for_network(&mut self, cx: &mut Context<Self>) {
        if self.network.is_gone {
            self.ask_for_network(false, cx);
        }
    }

    /// Asks somebody else: one site that doesn't answer is not the network. `goes_on`: until it is there.
    fn ask_for_network(&mut self, goes_on: bool, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let ask = async move || {
            let query = Query {
                limit: 1,
                ..Query::default()
            };
            let cancel = CancellationToken::new();
            let found = launcher.search(Site::Modrinth, &query, &cancel).await;
            !matches!(found, Err(Error::Offline { .. }))
        };
        self.work(ask, cx, move |engine, is_there, cx| {
            let was_gone = std::mem::replace(&mut engine.network.is_gone, !is_there);
            engine.network.is_asked_for = !is_there;
            if !is_there {
                engine.wait_for_network(cx);
                if goes_on {
                    cx.spawn(async move |engine, cx| {
                        cx.background_executor().timer(PAUSE).await;
                        let ask = |engine: &mut Self, cx: &mut Context<Self>| {
                            engine.ask_for_network(true, cx)
                        };
                        engine.update(cx, ask).ok();
                    })
                    .detach();
                }
            } else if was_gone {
                engine.forget_missed(cx);
                engine.retry_games(cx);
                engine.go_on_with_network(cx);
                engine.translate_with_network(cx);
                engine.find_all_shared(cx);
                engine.find_pictures(cx);
            }
            if was_gone == is_there {
                cx.emit(Changed::Network);
            }
        });
    }
}
