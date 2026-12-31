//! What takes long is written down with what it waits for: to whoever looks
//! from outside, everything that waits looks the same.

use std::pin::pin;
use std::time::Duration;

use tokio::time::{Instant, sleep};

/// From when on that is long, and how often it is looked at after that.
const LONG: Duration = Duration::from_secs(10);

/// Does `work`. When it takes long, `at` says what it is at, and again
/// whenever that has become something else.
pub(crate) async fn watched<T>(at: impl Fn() -> String, work: impl Future<Output = T>) -> T {
    let began = Instant::now();
    let mut work = pin!(work);
    let mut said = String::new();
    loop {
        tokio::select! {
            biased;
            done = &mut work => {
                if !said.is_empty() {
                    log::info!("over after {} s: {}", began.elapsed().as_secs(), at());
                }
                return done;
            }
            () = sleep(LONG) => {
                let now = at();
                if now != said {
                    log::warn!("{now}, for {} s already", began.elapsed().as_secs());
                    said = now;
                }
            }
        }
    }
}
