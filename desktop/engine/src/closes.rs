//! Closes the window of a game as the X in its corner does.

use moru_launcher::AsksWindows;

/// Elsewhere it is the game itself that is told.
#[cfg(not(windows))]
pub const ASKS_WINDOWS: Option<AsksWindows> = None;

#[cfg(windows)]
pub const ASKS_WINDOWS: Option<AsksWindows> = Some(system::ask);

#[cfg(windows)]
#[allow(unsafe_code)]
mod system {
    use windows_sys::{
        Win32::{
            Foundation::{HWND, LPARAM, TRUE},
            UI::WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SC_CLOSE,
                WM_SYSCOMMAND,
            },
        },
        core::BOOL,
    };

    struct Asked {
        process: u32,
        windows: usize,
    }

    /// This is the only word a game up to 1.12.2 knows for it. The newer ones make of it what the others would have said.
    pub fn ask(process: u32) -> usize {
        let mut asked = Asked {
            process,
            windows: 0,
        };
        // SAFETY: `asked` is there until all windows have been gone through, which is when this comes back.
        unsafe { EnumWindows(Some(ask_one), &raw mut asked as LPARAM) };
        if asked.windows > 0 {
            log::info!("{} windows of {process} are asked to close", asked.windows);
        }
        asked.windows
    }

    unsafe extern "system" fn ask_one(window: HWND, asked: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: `asked` is the one of `ask`, which doesn't touch it meanwhile. A window may go at any time, and is an error then.
        unsafe {
            let asked = &mut *(asked as *mut Asked);
            GetWindowThreadProcessId(window, &raw mut process);
            if process == asked.process
                && IsWindowVisible(window) != 0
                && PostMessageW(window, WM_SYSCOMMAND, SC_CLOSE as usize, 0) != 0
            {
                asked.windows += 1;
            }
        }
        TRUE
    }
}
