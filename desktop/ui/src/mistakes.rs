//! Finds what is wrong with a picture without anybody looking at it. Every state of every screen is drawn in several sizes,
//! which is more than somebody sees through each time.
//!
//! Two controls with one id share what is known of them, so that only the first can be pressed, and nothing says why the
//! other can't. And words can stand where nobody can read them: cut off at an edge, without the room they take, or written
//! over others.

use std::{cell::RefCell, mem};

use gpui::{Bounds, ElementId, Pixels, SharedString, Window, px};

thread_local! {
    static DRAWN: RefCell<Drawn> = RefCell::default();
}

#[derive(Default)]
struct Drawn {
    frame: u64,
    twice: Vec<ElementId>,
    lines: Vec<Line>,
}

/// One line of a text.
struct Line {
    words: SharedString,
    letters: Bounds<Pixels>,
    /// What everything around it lets be seen of them.
    seen: Bounds<Pixels>,
    is_cramped: bool,
}

/// As much as this is the edge of a letter, or a pixel that layout rounded away.
const LITTLE: Pixels = px(1.5);

/// What is drawn from now on belongs to another frame.
pub fn begin_frame() {
    DRAWN.with_borrow_mut(|drawn| {
        drawn.frame += 1;
        drawn.twice.clear();
        drawn.lines.clear();
    });
}

/// Something was drawn that can be pressed. `last`: the frame in which one with this id was drawn before.
pub(crate) fn control(id: &ElementId, last: &mut u64) {
    DRAWN.with_borrow_mut(|drawn| {
        if mem::replace(last, drawn.frame) == drawn.frame && drawn.frame > 0 {
            drawn.twice.push(id.clone());
        }
    });
}

/// A line of `words` was drawn whose letters are in `letters`, in a place that is `room` wide.
pub(crate) fn line(words: &SharedString, letters: Bounds<Pixels>, room: Pixels, window: &Window) {
    let line = Line {
        words: words.clone(),
        letters,
        seen: letters.intersect(&window.content_mask().bounds),
        is_cramped: letters.size.width > room + LITTLE,
    };
    if line.seen.size.height > LITTLE {
        DRAWN.with_borrow_mut(|drawn| drawn.lines.push(line));
    }
}

/// Something that can't be seen through was drawn over what is in `place`.
pub(crate) fn cover(place: Bounds<Pixels>) {
    DRAWN.with_borrow_mut(|drawn| drawn.lines.retain(|line| !line.seen.intersects(&place)));
}

/// What is wrong with what was drawn since the frame began.
pub fn mistakes() -> Vec<String> {
    let drawn = DRAWN.with_borrow_mut(|drawn| Drawn {
        frame: drawn.frame,
        twice: mem::take(&mut drawn.twice),
        lines: mem::take(&mut drawn.lines),
    });
    let twice = drawn.twice.iter();
    let mut wrong: Vec<_> = twice
        .map(|id| format!("two controls are called {id}, and one can't be pressed"))
        .collect();
    for (ix, line) in drawn.lines.iter().enumerate() {
        let is_cut = line.letters.left() + LITTLE < line.seen.left()
            || line.seen.right() + LITTLE < line.letters.right();
        match (is_cut, line.is_cramped) {
            (true, _) => wrong.push(format!("「{}」 is cut off", line.words)),
            (false, true) => wrong.push(format!("「{}」 has less room than it takes", line.words)),
            (false, false) => {}
        }
        let over = drawn.lines[ix + 1..].iter().filter(|other| {
            let both = line.seen.intersect(&other.seen).size;
            both.width > LITTLE && both.height > LITTLE
        });
        wrong.extend(
            over.map(|other| format!("「{}」 is written over 「{}」", other.words, line.words)),
        );
    }
    wrong
}
