//! How long a frame takes while somebody scrolls through twenty thousand lines, at 120 frames a second.

use moru_frame::pace::pace;
use moru_workbench::{Reading, shots};

fn main() -> anyhow::Result<()> {
    let states = shots::all();
    let many = states
        .iter()
        .find(|state| state.name() == "review-many")
        .expect("one of the states has twenty thousand lines");
    for size in [(1280, 800), (900, 600), (2560, 1440)] {
        let through = pace(
            many,
            shots::open,
            size,
            (600, 1),
            |screen: &mut Reading, step, window, cx| match step {
                0 => screen.show_all_lines(window, cx),
                _ => screen.scroll_lines(step as f32 * 40., window, cx),
            },
        );
        println!("{}x{}: {}", size.0, size.1, through?);
    }
    Ok(())
}
