//! How much one site is asked for at once. A site that says "too many" is left
//! alone for as long as it asks, then gets half as many requests, and one more
//! for every round that goes well.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};

/// What the big file servers take without complaint.
pub(super) const AT_ONCE: usize = 64;
const LEAST: usize = 2;

pub(super) struct Host {
    state: Mutex<State>,
    freed: Notify,
    /// Its answers so far, and the bytes in them.
    heard: AtomicU64,
    /// How many files are to come from it now, also while it is not asked.
    awaited: AtomicU32,
}

struct State {
    limit: usize,
    running: usize,
    /// Answers since the limit last changed.
    calm: usize,
    slowed_at: Option<Instant>,
    resume_at: Option<Instant>,
}

/// Leave to ask the site for one thing, until it is dropped.
pub(super) struct Turn {
    host: Arc<Host>,
    since: Instant,
}

/// A file is to come from the site, until this is dropped.
pub(super) struct Awaited(Arc<Host>);

impl Host {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                limit: AT_ONCE,
                running: 0,
                calm: 0,
                slowed_at: None,
                resume_at: None,
            }),
            freed: Notify::new(),
            heard: AtomicU64::new(0),
            awaited: AtomicU32::new(0),
        })
    }

    pub(super) fn heard(&self) -> u64 {
        self.heard.load(Relaxed)
    }

    pub(super) fn is_awaited(&self) -> bool {
        self.awaited.load(Relaxed) > 0
    }

    pub(super) fn awaited(self: &Arc<Self>) -> Awaited {
        self.awaited.fetch_add(1, Relaxed);
        Awaited(self.clone())
    }

    pub(super) async fn turn(self: &Arc<Self>) -> Turn {
        loop {
            let resume_at = {
                let mut state = self.state();
                let now = Instant::now();
                match state.resume_at.filter(|at| *at > now) {
                    None if state.running < state.limit => {
                        state.running += 1;
                        return Turn {
                            host: self.clone(),
                            since: now,
                        };
                    }
                    resume_at => resume_at,
                }
            };
            match resume_at {
                Some(at) => sleep_until(at).await,
                None => self.freed.notified().await,
            }
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Awaited {
    fn drop(&mut self) {
        self.0.awaited.fetch_sub(1, Relaxed);
    }
}

impl Turn {
    /// The site has answered, or sent so many bytes more.
    pub(super) fn heard(&self, much: usize) {
        self.host.heard.fetch_add(much as u64, Relaxed);
    }

    /// The site asked for a pause.
    pub(super) fn slow_down(&self, pause: Duration) {
        let mut state = self.host.state();
        let now = Instant::now();
        state.resume_at = state.resume_at.max(Some(now + pause));
        // Requests already under way when it said so say it again.
        if state.slowed_at.is_none_or(|at| at < self.since) {
            state.limit = (state.limit / 2).max(LEAST);
            state.slowed_at = Some(now);
            state.calm = 0;
        }
    }

    /// The site answered as it should.
    pub(super) fn went_well(&self) {
        let mut state = self.host.state();
        if state.limit < AT_ONCE {
            state.calm += 1;
            if state.calm >= state.limit {
                state.limit += 1;
                state.calm = 0;
                self.host.freed.notify_one();
            }
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.host.state().running -= 1;
        self.host.freed.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_burst_of_refusals_halves_once_and_good_answers_bring_it_back() {
        let host = Host::new();
        let mut turns = Vec::new();
        for _ in 0..AT_ONCE {
            turns.push(host.turn().await);
        }
        tokio::time::advance(Duration::from_millis(1)).await;
        for turn in &turns {
            turn.slow_down(Duration::from_secs(5));
        }
        drop(turns);
        let asked = Instant::now();
        let mut turns = Vec::new();
        for _ in 0..AT_ONCE / 2 {
            turns.push(host.turn().await);
        }
        assert_eq!(asked.elapsed().as_secs(), 5);
        let more = tokio::time::timeout(Duration::from_secs(60), host.turn());
        assert!(more.await.is_err(), "more than half at once");
        for turn in &turns {
            turn.went_well();
        }
        host.turn().await;
    }
}
