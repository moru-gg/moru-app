//! A newer moru: it is looked for now and then, comes by itself, and takes this one's place when the person says so.

use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

use gpui::{Context, SharedString};
use moru_launcher::{CancellationToken, Error, Feed, Launcher, Package, Then};

use crate::{Changed, Engine, ground, words};

const NEWEST: &str = "/api/app/latest.json?current=";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Two programs to try out can have the same version. A release has none of this.
const COMMIT: Option<&str> = option_env!("MORU_COMMIT");
const PAUSE: Duration = Duration::from_secs(6 * 60 * 60);
/// After it came to nothing.
const SHORT_PAUSE: Duration = Duration::from_secs(30 * 60);

/// The version of this moru, and the commit where its build has named one: 「3.0.0-dev.9 · 17b0edf」.
pub fn this_moru() -> SharedString {
    static SAYS: LazyLock<SharedString> = LazyLock::new(|| match COMMIT {
        Some(commit) => format!("{VERSION} · {commit}").into(),
        None => VERSION.into(),
    });
    SAYS.clone()
}

/// A newer moru that is here.
#[derive(Clone, Debug)]
pub struct Newest {
    pub version: SharedString,
    /// What is new in it.
    pub notes: SharedString,
    /// It takes this one's place just now.
    pub is_on: bool,
    package: Package,
}

/// What would be cut short if moru started again now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    Game,
    /// Something comes, is made or goes out.
    Work,
    Translating,
    /// The last two.
    WorkAndTranslating,
    /// A game, and one of the others.
    All,
}

/// Whose signature is trusted is said when the program is made. One that nobody hands out trusts nobody, and never looks.
fn feed() -> Option<Feed> {
    let key = option_env!("MORU_UPDATER_PUBKEY").filter(|key| !key.trim().is_empty())?;
    // Another address, to try it.
    let url = std::env::var("MORU_FEED");
    let url = url.unwrap_or_else(|_| format!("{}{NEWEST}", ground::SITE.address()));
    Some(Feed {
        url,
        key: key.into(),
    })
}

/// What the site has to say, given what is `here` already.
enum Found {
    New(Newest),
    Same,
    /// None, or not any more: one that was taken back isn't put in anybody's place.
    Nothing,
}

async fn look(launcher: &Launcher, feed: &Feed, here: Option<&str>) -> Result<Found, Error> {
    let Some(newer) = launcher.newer(feed, VERSION).await? else {
        launcher.forget_newer().await;
        return Ok(Found::Nothing);
    };
    if here == Some(&newer.version) {
        return Ok(Found::Same);
    }
    let cancel = CancellationToken::new();
    let package = launcher.fetch_newer(feed, &newer, &|_| {}, &cancel).await?;
    Ok(Found::New(Newest {
        version: newer.version.into(),
        notes: newer.notes.into(),
        is_on: false,
        package,
    }))
}

impl Engine {
    pub(crate) fn await_newer_moru(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = feed().map(Arc::new) else {
            return;
        };
        cx.spawn(async move |engine, cx| {
            while let Ok(looking) = engine.update(cx, |engine, _| {
                let here = engine.newest.as_ref().map(|newest| newest.version.clone());
                let (launcher, feed) = (engine.launcher.clone(), feed.clone());
                ground::spawn(async move || look(&launcher, &feed, here.as_deref()).await)
            }) {
                let pause = match looking.await {
                    Ok(Ok(found)) => {
                        engine.update(cx, |engine, cx| engine.found(found, cx)).ok();
                        PAUSE
                    }
                    Ok(Err(error)) => {
                        log::info!("no newer moru came: {error}");
                        SHORT_PAUSE
                    }
                    // What has panicked is in the log.
                    Err(_) => break,
                };
                cx.background_executor().timer(pause).await;
            }
        })
        .detach();
    }

    fn found(&mut self, found: Found, cx: &mut Context<Self>) {
        self.newest = match found {
            Found::New(newest) => Some(newest),
            Found::Same => return,
            Found::Nothing => None,
        };
        self.is_newest = self.newest.is_none();
        cx.emit(Changed::Newest);
    }

    /// moru.gg has said that there is none newer. False as long as nobody has asked, or nothing came of it.
    pub fn is_newest(&self) -> bool {
        self.is_newest
    }

    /// One that can take this one's place.
    pub fn newest(&self) -> Option<&Newest> {
        self.newest.as_ref()
    }

    /// What that has to wait for.
    pub fn newest_waits(&self) -> Option<Waits> {
        let plays = self.packs().iter().any(|pack| pack.phase.is_on());
        // What nobody waits for goes on afterwards.
        let works = self.jobs().any(|job| job.is_active() && !job.is_quiet());
        match (plays, works, self.translates()) {
            (false, false, false) => None,
            (true, false, false) => Some(Waits::Game),
            (true, ..) => Some(Waits::All),
            (false, true, false) => Some(Waits::Work),
            (false, false, true) => Some(Waits::Translating),
            (false, true, true) => Some(Waits::WorkAndTranslating),
        }
    }

    /// Has it take this one's place, and ends or starts again for that. While there is something to wait for, it is only
    /// said what.
    pub fn renew(&mut self, cx: &mut Context<Self>) {
        if let Some(waits) = self.newest_waits() {
            return self.say(words::renews_after(waits, cx), cx);
        }
        let Some(newest) = self.newest.as_mut().filter(|newest| !newest.is_on) else {
            return;
        };
        let package = newest.package.clone();
        newest.is_on = true;
        cx.emit(Changed::Newest);
        let bench = self.bench();
        let place = async move || {
            // From here on nothing begins in the translator, unless this comes to nothing.
            let gate = bench.map(|bench| bench.begin_restart()).transpose();
            let Ok(gate) = gate else {
                return Ok(None);
            };
            let program = std::env::current_exe().unwrap_or_default();
            let then = package.take_place(&program, &[]).await?;
            std::mem::forget(gate);
            Ok(Some(then))
        };
        self.work(place, cx, |engine, placed: Result<_, Error>, cx| {
            match placed {
                Ok(Some(Then::End)) => return cx.quit(),
                Ok(Some(Then::Restart(program))) => {
                    cx.set_restart_path(program);
                    return cx.restart();
                }
                Ok(None) => {}
                Err(Error::Installer { step, output }) => {
                    log::error!("the newer moru doesn't run here: {step}: {output}");
                    engine.say(words::DOES_NOT_RUN.say(cx), cx);
                }
                Err(error) => engine.say(words::error(&error, cx), cx),
            }
            if let Some(newest) = &mut engine.newest {
                newest.is_on = false;
            }
            cx.emit(Changed::Newest);
        });
    }
}
