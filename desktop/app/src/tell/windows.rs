//! The boxes of Windows.
#![allow(unsafe_code)]

use std::{
    ptr::{self, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::{
            Controls::{
                TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TD_WARNING_ICON,
                TDF_ALLOW_DIALOG_CANCELLATION, TDF_CALLBACK_TIMER, TDF_SIZE_TO_CONTENT,
                TDM_CLICK_BUTTON, TDN_CREATED, TDN_TIMER, TaskDialogIndirect,
            },
            WindowsAndMessaging::{
                IDCANCEL, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW, SendMessageW,
                SetForegroundWindow,
            },
        },
    },
    core::HRESULT,
};

use crate::alone::Question;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn show(words: &str, why: &str) {
    let (text, title) = (wide(&format!("{words}\n\n{why}")), wide(crate::NAME));
    let looks = MB_OK | MB_ICONERROR | MB_SETFOREGROUND;
    // SAFETY: both texts end with a zero and are there until the box is gone.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), looks) };
}

/// A question on the screen. It is gone with this.
pub struct Asked {
    said: Receiver<bool>,
    over: Arc<AtomicBool>,
}

/// On a thread of its own, as it runs until it is answered.
pub fn ask(words: &str, yes: &str, no: &str) -> Option<Asked> {
    let (say, said) = mpsc::channel();
    let over = Arc::new(AtomicBool::new(false));
    let (is_over, words, yes, no) = (over.clone(), wide(words), wide(yes), wide(no));
    thread::spawn(move || say.send(question(&words, &yes, &no, &is_over)).ok());
    Some(Asked { said, over })
}

impl Question for Asked {
    fn answer(&mut self) -> Option<bool> {
        match self.said.try_recv() {
            Ok(said) => Some(said),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(false),
        }
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

fn question(words: &[u16], yes: &[u16], no: &[u16], is_over: &AtomicBool) -> bool {
    const YES: i32 = 100;
    let title = wide(crate::NAME);
    let buttons = [(YES, yes), (IDCANCEL, no)].map(|(id, text)| TASKDIALOG_BUTTON {
        nButtonID: id,
        pszButtonText: text.as_ptr(),
    });
    let mut config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_CALLBACK_TIMER | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: title.as_ptr(),
        pszMainInstruction: words.as_ptr(),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        // Whoever is typing when it comes up ends nothing.
        nDefaultButton: IDCANCEL,
        pfCallback: Some(happened),
        lpCallbackData: ptr::from_ref(is_over) as isize,
        ..TASKDIALOGCONFIG::default()
    };
    config.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    let mut pressed = 0;
    // SAFETY: the texts, the buttons and what the callback reads are there until the box is gone.
    unsafe { TaskDialogIndirect(&config, &mut pressed, null_mut(), null_mut()) };
    pressed == YES
}

/// The box is on the screen, or a fifth of a second has gone by.
unsafe extern "system" fn happened(
    window: HWND,
    what: u32,
    _: WPARAM,
    _: LPARAM,
    is_over: isize,
) -> HRESULT {
    // SAFETY: `question` holds it as long as there is a box, and the box is its window.
    unsafe {
        let is_over = &*(is_over as *const AtomicBool);
        if what == TDN_CREATED as u32 {
            SetForegroundWindow(window);
        } else if what == TDN_TIMER as u32 && is_over.load(Ordering::Relaxed) {
            SendMessageW(window, TDM_CLICK_BUTTON as u32, IDCANCEL as usize, 0);
        }
    }
    0
}
