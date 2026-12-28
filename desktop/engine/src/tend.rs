//! What nobody asks for: what the packs run on is brought up to date, and what none of them needs is thrown away.

use std::time::Duration;

use gpui::Context;
use moru_launcher::CancellationToken;

use crate::{Engine, Job};

/// So long the program is open before it does that, and so long it waits when there is something else to do.
const QUIET: Duration = Duration::from_secs(60);

impl Engine {
    /// Once each time the program is open.
    pub(crate) fn tend_in_a_while(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            loop {
                cx.background_executor().timer(QUIET).await;
                let has_begun = engine.update(cx, Self::tend);
                if !matches!(has_begun, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Whether there was nothing else to do.
    fn tend(&mut self, cx: &mut Context<Self>) -> bool {
        let plays = self.packs().iter().any(|pack| pack.phase.is_on());
        let is_busy = plays || self.moving().is_some() || self.jobs().any(Job::is_active);
        if is_busy || self.is_offline() {
            return false;
        }
        let launcher = self.launcher.clone();
        let tend = async move || launcher.tend(&|_| {}, &CancellationToken::new()).await;
        self.work(tend, cx, |_, swept, _| match swept {
            Ok(swept) => log::info!("{swept:?}"),
            Err(error) => log::info!("nothing was brought up to date: {error}"),
        });
        true
    }
}
