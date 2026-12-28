//! How long a frame takes while a thousand packs go by: a line in every fourth of 120 frames a second, and in every one.

use moru_frame::pace::pace;
use moru_home::{Home, shots};

fn main() -> anyhow::Result<()> {
    let thousand = shots::thousand();
    for size in [(1280, 800), (1920, 1080), (2560, 1440)] {
        let through = |frames| {
            pace(
                &thousand,
                shots::open,
                size,
                (60, frames),
                // It asks the window how wide it is, and that is through with this only then.
                |_: &mut Home, _, window, cx| {
                    cx.defer_in(window, |home, window, cx| home.step_down(1, window, cx))
                },
            )
        };
        println!("{}x{} a line in four: {}", size.0, size.1, through(4)?);
        println!("{}x{} a line in one: {}", size.0, size.1, through(1)?);
    }
    Ok(())
}
