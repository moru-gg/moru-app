//! What the start is at. Whoever waits for a window can't tell why none comes, so the log says it.

use std::{
    fmt,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use gpui::{App, GpuSpecs, Window};
use moru_frame::measure;

/// So long after the start it is looked whether everything is there.
const LOOKS: [Duration; 4] = [
    Duration::from_secs(2),
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

static NOW: Mutex<Start> = Mutex::new(Start {
    step: Step::Own,
    has_window: false,
    has_packs: false,
});

#[derive(Clone, Copy)]
struct Start {
    step: Step,
    /// It has shown something.
    has_window: bool,
    /// Their folder is open, or known to stay closed.
    has_packs: bool,
}

/// On the way to the window, one after the other.
#[derive(Clone, Copy)]
pub enum Step {
    /// The lock and the settings, in the program's own folder.
    Own,
    /// What the system draws windows with.
    System,
    Fonts,
    Window,
}

impl fmt::Display for Start {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.has_window {
            return f.write_str("the window waits for the folder with the packs");
        }
        let step = match self.step {
            Step::Own => "its own folder",
            Step::System => "the system's windows",
            Step::Fonts => "the fonts",
            Step::Window => "the window itself",
        };
        write!(f, "there is no window yet, and it is at {step}")
    }
}

/// What comes next.
pub fn at(step: Step) {
    now(|start| start.step = step);
}

pub fn has_window() {
    now(|start| start.has_window = true);
}

pub fn has_packs() {
    now(|start| start.has_packs = true);
}

pub fn is_seen() -> bool {
    now(|start| start.has_window)
}

fn now<T>(with: impl FnOnce(&mut Start) -> T) -> T {
    with(&mut NOW.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Looks on beside it, as whatever is waited for may hold everything else.
pub fn watch() {
    let began = Instant::now();
    thread::spawn(move || {
        for look in LOOKS {
            thread::sleep(look.saturating_sub(began.elapsed()));
            let start = now(|start| *start);
            if start.has_window && start.has_packs {
                return;
            }
            log::warn!("{} s after the start {start}", look.as_secs());
        }
    });
}

/// When something was on the screen, counted from the moment the program was started.
#[derive(Debug, Default, PartialEq)]
struct Took {
    window: Duration,
    packs: usize,
    names: Duration,
    all: Duration,
}

impl fmt::Display for Took {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [window, names, all] = [self.window, self.names, self.all].map(|at| at.as_secs_f32());
        let packs = self.packs;
        write!(
            f,
            "window {window:.2} s, names of {packs} packs {names:.2} s, everything drawn {all:.2} s"
        )
    }
}

/// What the frames of a start have shown so far.
#[derive(Default)]
struct Seen {
    took: Took,
    /// What the last frame drew: that is on the screen when the next one begins.
    last: Option<Drew>,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Drew {
    Window,
    Names,
    All,
}

impl Seen {
    /// A frame begins `age` after the start, and draws the `packs` that are known, with whether those are all. The cards ask for
    /// their pictures when they are drawn for the first time.
    fn frame(
        &mut self,
        age: Duration,
        (packs, are_all): (usize, bool),
        pictures_come: bool,
    ) -> bool {
        let unset = |at: &mut Duration| {
            if at.is_zero() {
                *at = age;
            }
        };
        let last = self.last;
        if last.is_some() {
            unset(&mut self.took.window);
        }
        if last >= Some(Drew::Names) {
            unset(&mut self.took.names);
        }
        if last == Some(Drew::All) {
            self.took.all = age;
            return true;
        }
        self.took.packs = packs;
        let has_names = last >= Some(Drew::Names);
        self.last = Some(match packs > 0 || are_all {
            true if are_all && has_names && !pictures_come => Drew::All,
            true => Drew::Names,
            false => Drew::Window,
        });
        false
    }
}

/// Writes one line about the start once everything is drawn, so that a log says how long it takes on somebody's computer.
pub fn tell(window: &Window, packs: impl Fn(&App) -> (usize, bool) + 'static) {
    look(window, Seen::default(), packs);
}

fn look(window: &Window, mut seen: Seen, packs: impl Fn(&App) -> (usize, bool) + 'static) {
    window.on_next_frame(move |window, cx| {
        // Whoever has waited that long has been told of by `watch`.
        let Some(age) = measure::age().filter(|age| *age < LOOKS[3]) else {
            return;
        };
        if !seen.frame(age, packs(cx), moru_ui::are_pictures_coming(cx)) {
            return look(window, seen, packs);
        }
        let memory = measure::memory().unwrap_or_default();
        let graphics = graphics(window.gpu_specs());
        let version = env!("CARGO_PKG_VERSION");
        log::info!("moru {version}: {}; {memory}; {graphics}", seen.took);
    });
}

fn graphics(specs: Option<GpuSpecs>) -> String {
    let Some(specs) = specs else {
        return "nobody knows which graphics card".to_owned();
    };
    let without = match specs.is_software_emulated {
        true => ", without a graphics card",
        false => "",
    };
    format!(
        "{} ({}, {}){without}",
        specs.device_name, specs.driver_name, specs.driver_info
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of ten milliseconds, one after the other, until the line is written.
    fn start(frames: &[((usize, bool), bool)]) -> Option<[u128; 3]> {
        let mut seen = Seen::default();
        let mut ages = (1..).map(|frame| Duration::from_millis(10 * frame));
        let mut each = frames.iter().zip(&mut ages);
        let is_told = each.any(|((packs, come), age)| seen.frame(age, *packs, *come));
        let Took {
            window, names, all, ..
        } = seen.took;
        is_told.then(|| [window, names, all].map(|at| at.as_millis()))
    }

    #[test]
    fn what_a_frame_draws_counts_when_the_next_one_begins() {
        // Nothing is known, then the packs of moru, then those of the other launchers; their pictures come one frame later.
        let frames = [
            ((0, false), false),
            ((3, false), false),
            ((30, true), true),
            ((30, true), true),
            ((30, true), false),
            ((30, true), false),
        ];
        assert_eq!(start(&frames), Some([20, 30, 60]));
    }

    #[test]
    fn without_a_pack_the_start_ends_as_well() {
        let frames = [((0, true), false); 3];
        assert_eq!(start(&frames), Some([20, 20, 30]));
        // Somebody whose packs are never known has no such line.
        assert_eq!(start(&[((0, false), false); 9]), None);
    }
}
