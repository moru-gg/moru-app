//! On X11 a window asks to be shown, and the window manager does it. One that is only starting itself, as when moru comes with
//! the desktop, can miss that. Then the window is there and nobody ever sees it, unless it asks again.

use std::{error::Error, time::Duration};

use gpui::{App, AppContext as _, WindowHandle};
use moru_frame::Shell;
use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use x11rb::{
    protocol::xproto::{AtomEnum, ConnectionExt as _, MapState},
    wrapper::ConnectionExt as _,
};

/// Between one look at it and the next.
const WAITS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

pub fn see_to(window: WindowHandle<Shell>, cx: &mut App) {
    cx.spawn(async move |cx| {
        for wait in WAITS {
            cx.background_executor().timer(wait).await;
            let hidden = window.update(cx, |_, window, _| {
                if window.is_visible() {
                    return None;
                }
                let handle = window.window_handle().ok()?.as_raw();
                match handle {
                    RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
                    // Elsewhere the system shows it by itself.
                    _ => None,
                }
            });
            let Ok(Some(id)) = hidden else { return };
            let asked =
                cx.background_spawn(async move { ask_again(id).map_err(|e| e.to_string()) });
            match asked.await {
                Ok(true) => log::warn!("nobody had shown the window, so it has asked once more"),
                Ok(false) => return,
                Err(error) => return log::warn!("whether the window is shown: {error}"),
            }
        }
    })
    .detach();
}

/// Whether it had to. A window that somebody has put away was shown before, and stays where it is.
fn ask_again(window: u32) -> Result<bool, Box<dyn Error>> {
    let (server, _) = x11rb::connect(None)?;
    let state = server.get_window_attributes(window)?.reply()?.map_state;
    // Whoever has taken care of a window has written so on it.
    let taken = server.intern_atom(false, b"WM_STATE")?.reply()?.atom;
    let taken = server.get_property(false, window, taken, AtomEnum::ANY, 0, 1)?;
    if state != MapState::UNMAPPED || taken.reply()?.type_ != u32::from(AtomEnum::NONE) {
        return Ok(false);
    }
    server.map_window(window)?;
    server.sync()?;
    Ok(true)
}
