//! How long a frame takes while somebody scrolls through thousands of packs, at 120 frames a second.

use moru_browse::{Browse, shots};
use moru_frame::pace::pace;

fn main() -> anyhow::Result<()> {
    let states = shots::all();
    let thousands = states
        .iter()
        .find(|state| state.name() == "browse-thousands")
        .expect("one of the states has thousands of packs");
    for size in [(1280, 800), (2560, 1440)] {
        let through = pace(
            thousands,
            shots::open,
            size,
            (600, 1),
            |browse: &mut Browse, step, _, cx| browse.scroll_to(step as f32 * 40., cx),
        );
        println!("{}x{}: {}", size.0, size.1, through?);
    }
    Ok(())
}
