//! What GPUI leaves undone on Windows, most of it around an input method. Elsewhere there is nothing to do.

use gpui::Window;

/// Lets what a key leads to arrive before the next key does. For every window, once, when it opens.
///
/// An input method answers a key with messages it posts to the window (`WM_IME_COMPOSITION`, `WM_CHAR`), and what it has
/// composed can be asked for only until it is given the next key. GPUI takes keys out of turn while its queue is long, so
/// a syllable finished while the program was busy came out empty. Here each key waits for its own messages.
pub fn keep_keys_in_order(window: &Window) {
    #[cfg(target_os = "windows")]
    windows::keep_keys_in_order(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// Leaves keys to GPUI again, to see what it does with them.
#[cfg(feature = "proof")]
pub fn take_keys_out_of_order(out_of_order: bool) {
    OUT_OF_ORDER.store(out_of_order, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(feature = "proof")]
static OUT_OF_ORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Has the input method let go of the syllable it is at, which stays where it was typed. Without this it would go on with
/// it in the field that is entered next.
pub(crate) fn let_go(window: &Window) {
    #[cfg(target_os = "windows")]
    windows::let_go(window);
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// Whether the person has told the system that nothing should move.
pub(crate) fn wants_stillness() -> bool {
    #[cfg(target_os = "windows")]
    return windows::wants_stillness();
    #[cfg(not(target_os = "windows"))]
    false
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod windows {
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            UI::{
                Input::Ime::{
                    CPS_CANCEL, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR,
                },
                Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
                WindowsAndMessaging::{
                    DispatchMessageW, MSG, PM_QS_POSTMESSAGE, PM_REMOVE, PeekMessageW,
                    PostQuitMessage, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW, WM_CHAR,
                    WM_IME_KEYLAST, WM_KEYDOWN, WM_NCDESTROY, WM_QUIT,
                },
            },
        },
        core::BOOL,
    };

    const IN_ORDER: usize = 1;

    fn handle(window: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        }
    }

    pub(super) fn keep_keys_in_order(window: &Window) {
        let Some(handle) = handle(window) else { return };
        // SAFETY: the window belongs to this thread, and `in_order` takes itself off before the window is gone.
        if !unsafe { SetWindowSubclass(handle, Some(in_order), IN_ORDER, 0) }.as_bool() {
            log::error!("the window's keys can't be kept in order");
        }
    }

    unsafe extern "system" fn in_order(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        // SAFETY: these are the arguments this was called with.
        let answer = unsafe { DefSubclassProc(window, message, wparam, lparam) };
        match message {
            WM_KEYDOWN => arrive(window),
            WM_NCDESTROY => {
                // SAFETY: as in `keep_keys_in_order`.
                _ = unsafe { RemoveWindowSubclass(window, Some(in_order), IN_ORDER) };
            }
            _ => {}
        }
        answer
    }

    /// Hands the window the letters and syllables that are waiting for it, in the order they were posted.
    fn arrive(window: HWND) {
        #[cfg(feature = "proof")]
        if super::OUT_OF_ORDER.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut message = MSG::default();
        // The keys among these numbers come from the keyboard and not from a post, so none is taken here.
        // SAFETY: `message` can be written to, and the window belongs to this thread.
        while unsafe {
            PeekMessageW(
                &mut message,
                Some(window),
                WM_CHAR,
                WM_IME_KEYLAST,
                PM_REMOVE | PM_QS_POSTMESSAGE,
            )
        }
        .as_bool()
        {
            if message.message == WM_QUIT {
                // Comes whatever is asked for; it is for the program's own loop.
                // SAFETY: it says no more than what was just taken.
                unsafe { PostQuitMessage(message.wParam.0 as i32) };
                return;
            }
            // SAFETY: the message was just taken from this thread's queue.
            unsafe { DispatchMessageW(&message) };
        }
    }

    pub(super) fn wants_stillness() -> bool {
        let mut moves = BOOL::from(true);
        // SAFETY: the setting is a BOOL, and `moves` can be written to.
        let told = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut moves).cast()),
                Default::default(),
            )
        };
        told.is_ok() && !moves.as_bool()
    }

    pub(super) fn let_go(window: &Window) {
        let Some(handle) = handle(window) else { return };
        // SAFETY: the window belongs to this thread, and the context is released as it was got.
        unsafe {
            let context = ImmGetContext(handle);
            if !context.is_invalid() {
                _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                _ = ImmReleaseContext(handle, context);
            }
        }
    }
}
