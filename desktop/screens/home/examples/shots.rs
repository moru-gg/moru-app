//! Every state of the first screen, with the real downloads where they stand beside it.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_downloads::{Downloads, sample::Sample};
use moru_frame::{Desk, Shell};
use moru_home::shots;

fn downloads(shell: WeakEntity<Shell>, window: &mut Window, cx: &mut App) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::<Sample>::default() as _));
    cx.new(|cx| Downloads::new(desk, shell, window, cx)).into()
}

fn main() -> anyhow::Result<()> {
    let all = shots::all().into_iter().chain(shots::beside(downloads));
    moru_frame::shots::main(all.collect(), shots::open)
}
