//! How a screen gets at the engine: it is given a finished value and hands closures back.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{App, AppContext, Context, Entity};
use moru_frame::Desk;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::{Changed, Engine};

/// What was made for a screen: when, what, after which change and how long it took.
pub static MADE: Mutex<Vec<(Instant, &'static str, String, Duration)>> = Mutex::new(Vec::new());

type Deed = Box<dyn FnOnce(&mut Engine, &mut Context<Engine>)>;

/// Hands on what a person did. The engine does it right after, on the same thread.
#[derive(Clone)]
pub struct Ask(UnboundedSender<Deed>);

impl Ask {
    pub(crate) fn new() -> (Self, UnboundedReceiver<Deed>) {
        let (ask, asked) = unbounded_channel();
        (Self(ask), asked)
    }

    pub fn of(&self, deed: impl FnOnce(&mut Engine, &mut Context<Engine>) + 'static) {
        // Nobody hears it only while the program is being closed.
        self.0.send(Box::new(deed)).ok();
    }
}

/// What a screen shows, as it was made last.
pub struct Shows<T>(Rc<RefCell<Arc<T>>>);

impl<T> Shows<T> {
    pub fn now(&self) -> Arc<T> {
        self.0.borrow().clone()
    }
}

/// Makes the desk of a screen. `make` says what the screen shows; it is asked again whenever something of `of` has changed,
/// once for all that changes in one go, and only when it says something else is the screen drawn again.
pub fn connect<Source: ?Sized + 'static, T: PartialEq + 'static>(
    engine: &Entity<Engine>,
    cx: &mut App,
    of: &'static [Changed],
    make: impl Fn(&Engine, &App) -> T + 'static,
    source: impl FnOnce(Shows<T>, Ask) -> Box<Source>,
) -> Entity<Desk<Source>> {
    let shown = Rc::new(RefCell::new(Arc::new(make(engine.read(cx), cx))));
    let source = source(Shows(shown.clone()), engine.read(cx).ask.clone());
    let desk = cx.new(|_| Desk::new(source));
    let told = desk.downgrade();
    let is_due = Rc::new(Cell::new(false));
    let due = is_due.clone();
    let show = Rc::new(move |engine: &Entity<Engine>, cx: &mut App| {
        due.set(false);
        let began = Instant::now();
        let now = make(engine.read(cx), cx);
        let is_new = **shown.borrow() != now;
        let took = began.elapsed();
        if took > Duration::from_micros(100) {
            let what = std::any::type_name::<T>();
            let of = if is_new { "" } else { "same" }.to_owned();
            MADE.lock().unwrap().push((began, what, of, took));
        }
        if is_new {
            *shown.borrow_mut() = Arc::new(now);
            told.update(cx, |_, cx| cx.notify()).ok();
        }
    });
    cx.subscribe(engine, move |engine, changed: &Changed, cx| {
        if of.contains(changed) && !is_due.replace(true) {
            // After everything else that was said along with it.
            let show = show.clone();
            cx.defer(move |cx| show(&engine, cx));
        }
    })
    .detach();
    desk
}
