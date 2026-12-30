//! Who has the keyboard. What opens over a page takes it, keeps it for as long as it is open, and gives it back.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, FocusHandle, Global, WeakFocusHandle, Window};

/// Something that lies over a page is to go: by Escape, by its cross, or by a press beside it.
pub struct Leave;

pub(crate) type Leaving = Rc<dyn Fn(&Leave, &mut Window, &mut App)>;

/// What is open and keeps the keyboard, the last of them on top.
#[derive(Default)]
struct Open(Vec<WeakFocusHandle>);

impl Global for Open {}

pub(crate) struct Hold {
    pub place: FocusHandle,
    /// Who had the keyboard before, while this does.
    before: Option<Option<FocusHandle>>,
}

impl Hold {
    pub fn on(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.use_keyed_state(ElementId::from((id.clone(), "hold")), cx, |_, cx| Self {
            place: cx.focus_handle(),
            before: None,
        })
    }

    /// Takes the keyboard once there is something to take it, and gives it back if it is still in there. `first` is what
    /// in it has the keyboard then.
    pub fn follow(
        &mut self,
        open: bool,
        shown: bool,
        first: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let to = match (&self.before, open) {
            (None, true) if shown => {
                self.before = Some(window.focused(cx));
                cx.default_global::<Open>().0.push(self.place.downgrade());
                Some(first.unwrap_or_else(|| self.place.clone()))
            }
            (Some(_), false) => {
                let open = &mut cx.default_global::<Open>().0;
                open.retain(|place| *place != self.place);
                let before = self.before.take().flatten();
                before.filter(|_| self.place.contains_focused(window, cx))
            }
            _ => None,
        };
        if let Some(to) = to {
            // Not before this frame is there, as what isn't on the screen can't have the keyboard.
            window.defer(cx, move |window, cx| window.focus(&to, cx));
        }
    }
}

/// On to the next thing the keyboard can go to, without leaving what is open over the page.
pub fn focus_next(window: &mut Window, cx: &mut App) {
    step(Window::focus_next, window, cx)
}

/// The same the other way.
pub fn focus_previous(window: &mut Window, cx: &mut App) {
    step(Window::focus_prev, window, cx)
}

fn step(go: fn(&mut Window, &mut App), window: &mut Window, cx: &mut App) {
    go(window, cx);
    let open = &mut cx.default_global::<Open>().0;
    // What is gone without having been closed has let go of its place.
    open.retain(|place| place.upgrade().is_some());
    let Some(place) = open.last().and_then(WeakFocusHandle::upgrade) else {
        return;
    };
    // Past everything that lies behind it, and in again at its other end.
    let behind = window.focused(cx);
    while !place.contains_focused(window, cx) {
        go(window, cx);
        if window.focused(cx) == behind {
            return window.focus(&place, cx);
        }
    }
}
