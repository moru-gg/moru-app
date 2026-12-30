//! How long the main thread takes for the frames of a screen while something is done on it again and again. There is no
//! display, so what the graphics card does isn't part of it.

use std::{
    fmt,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, Context, Render, Window};

use crate::shots::{Open, Shot, Stage};

/// A screen that shows 120 of them a second.
const FRAME: Duration = Duration::from_micros(8_333);

#[derive(Debug, Default)]
pub struct Pace {
    /// Each with what was done right before it.
    frames: Vec<Duration>,
    /// What other threads do, one step after the other.
    beside: Vec<Duration>,
}

impl fmt::Display for Pace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = |time: Duration| time.as_secs_f64() * 1000.;
        let of = |times: &[Duration], share: f64| {
            let mut times = times.to_vec();
            times.sort();
            let at = ((times.len() - 1) as f64 * share).round() as usize;
            ms(times[at])
        };
        if self.frames.is_empty() {
            return write!(f, "no frames");
        }
        let late = self.frames.iter().filter(|time| **time > FRAME).count();
        write!(
            f,
            "{} frames: {:.2} ms, 95 % under {:.2} ms, longest {:.2} ms, {late} over {:.1} ms; beside them {:.1} ms a step, longest {:.1} ms",
            self.frames.len(),
            of(&self.frames, 0.5),
            of(&self.frames, 0.95),
            of(&self.frames, 1.),
            ms(FRAME),
            of(&self.beside, 0.5),
            of(&self.beside, 1.),
        )
    }
}

/// Does something `steps` times, with so many frames from one time to the next.
pub fn pace<Sample: Default + 'static, Screen: Render + 'static>(
    shot: &Shot<Sample>,
    open: Open<Sample>,
    size: (u16, u16),
    (steps, frames): (usize, usize),
    act: impl Fn(&mut Screen, usize, &mut Window, &mut Context<Screen>),
) -> anyhow::Result<Pace> {
    let mut stage = Stage::usual(shot, open, size)?;
    stage.cx.update(|cx| cx.set_reduce_motion(false));
    let mut pace = Pace::default();
    for step in 0..steps {
        let mut before = stage.window.update(&mut stage.cx, |shell, window, cx| {
            let screen = shell.screen().downcast::<Screen>();
            let screen = screen.map_err(|_| anyhow::anyhow!("the shot is of another screen"))?;
            let began = Instant::now();
            screen.update(cx, |screen, cx| act(screen, step, window, cx));
            anyhow::Ok(began.elapsed())
        })??;
        let mut beside = Duration::ZERO;
        for _ in 0..frames {
            let window = stage.window.into();
            let drawing = stage.cx.update_window(window, |_, window, cx| {
                let began = Instant::now();
                let drawn = window.draw(cx);
                let took = began.elapsed();
                drawn.clear(cx);
                took
            })?;
            pace.frames.push(std::mem::take(&mut before) + drawing);
            let began = Instant::now();
            stage.cx.advance_clock(FRAME);
            stage.cx.run_until_parked();
            beside += began.elapsed();
        }
        pace.beside.push(beside);
    }
    stage.close()?;
    Ok(pace)
}
