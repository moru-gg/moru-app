//! What the person allows of his network: so much a second, and so many files
//! at once. It holds for all of moru together.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};

/// None leaves it to moru.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Limits {
    pub bytes_a_second: Option<u64>,
    /// Lists and pages are not counted: whoever looks for something need not
    /// wait for a file.
    pub at_once: Option<u32>,
}

pub(super) struct Pace {
    state: Mutex<State>,
    /// A file has come, or the limits are others.
    freed: Notify,
}

struct State {
    limits: Limits,
    running: u32,
    /// When all that has come so far would have come at the speed allowed.
    due: Option<Instant>,
}

/// Leave to get a file, until it is dropped.
pub(super) struct Leave(Arc<Pace>);

impl Pace {
    pub(super) fn new(limits: Limits) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                limits,
                running: 0,
                due: None,
            }),
            freed: Notify::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Also for what is under way.
    pub(super) fn change(&self, limits: Limits) {
        let mut state = self.state();
        (state.limits, state.due) = (limits, None);
        drop(state);
        self.freed.notify_waiters();
    }

    pub(super) async fn leave(self: &Arc<Self>) -> Leave {
        loop {
            let freed = self.freed.notified();
            {
                let mut state = self.state();
                let most = state.limits.at_once.map_or(u32::MAX, |most| most.max(1));
                if state.running < most {
                    state.running += 1;
                    return Leave(self.clone());
                }
            }
            freed.await;
        }
    }

    /// `bytes` have come: waits until the next may.
    pub(super) async fn take(&self, bytes: usize) {
        let changed = self.freed.notified();
        let due = {
            let mut state = self.state();
            let Some(allowed) = state.limits.bytes_a_second else {
                return;
            };
            let took = Duration::from_secs_f64(bytes as f64 / allowed.max(1) as f64);
            let now = Instant::now();
            let due = state.due.map_or(now, |due| due.max(now)) + took;
            state.due = Some(due);
            due
        };
        tokio::pin!(changed);
        loop {
            tokio::select! {
                () = sleep_until(due) => return,
                () = &mut changed => {
                    // It may only have been a file that is through.
                    if self.state().due.is_none_or(|now| now < due) {
                        return;
                    }
                    changed.set(self.freed.notified());
                }
            }
        }
    }
}

impl Drop for Leave {
    fn drop(&mut self) {
        self.0.state().running -= 1;
        self.0.freed.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: usize = 1_000_000;

    fn limits(bytes_a_second: Option<u64>, at_once: Option<u32>) -> Limits {
        Limits {
            bytes_a_second,
            at_once,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn all_together_come_as_fast_as_is_allowed_and_no_faster() {
        let pace = Pace::new(limits(Some(MB as u64), None));
        let began = Instant::now();
        let one = || async {
            for _ in 0..10 {
                pace.take(MB / 10).await;
            }
        };
        futures_util::future::join_all([one(), one(), one()]).await;
        let took = began.elapsed().as_secs_f64();
        assert!((2.9..3.1).contains(&took), "{took}");

        // Whoever takes the limit away need not wait for what it held back.
        let began = Instant::now();
        let slow = pace.take(100 * MB);
        let person = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            pace.change(Limits::default());
        };
        tokio::join!(slow, person);
        pace.take(100 * MB).await;
        assert_eq!(began.elapsed().as_secs(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn no_more_than_allowed_are_under_way() {
        let pace = Pace::new(limits(None, Some(2)));
        let (one, other) = (pace.leave().await, pace.leave().await);
        let wait = Duration::from_secs(5);
        assert!(tokio::time::timeout(wait, pace.leave()).await.is_err());
        drop(one);
        let one = tokio::time::timeout(wait, pace.leave()).await.unwrap();
        // More at once is good for those that wait already.
        let person = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            pace.change(limits(None, Some(3)));
        };
        let (third, ()) = tokio::join!(tokio::time::timeout(wait, pace.leave()), person);
        drop((one, other, third.unwrap()));
        assert_eq!(pace.state().running, 0);
    }
}
