//! How long a frame takes while somebody scrolls through all mods of a pack, and through thousands of screenshots, at 120
//! frames a second.

use moru_frame::pace::pace;
use moru_pack::{PackScreen, shots};

fn main() -> anyhow::Result<()> {
    let states = shots::all();
    for name in ["mods", "mine", "pack-screenshots-thousands"] {
        let state = states
            .iter()
            .find(|state| state.name() == name)
            .expect("one of the states has this name");
        for size in [(1280, 800), (2560, 1440)] {
            let through = pace(
                state,
                shots::open,
                size,
                (600, 1),
                |screen: &mut PackScreen, step, _, cx| screen.scroll_to(step as f32 * 40., cx),
            );
            println!("{name} {}x{}: {}", size.0, size.1, through?);
        }
    }
    Ok(())
}
