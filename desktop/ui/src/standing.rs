//! What stands where in a frame, to find out what moves while more of a page becomes known. Whoever is about to press something
//! shouldn't find something else in its place.

use std::{cell::RefCell, collections::HashMap, mem};

use gpui::{Bounds, Pixels, Point, SharedString, Window, px};

/// Some words or a picture, and their place in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Stands {
    /// The words themselves, or the file of the picture.
    pub what: SharedString,
    pub at: Bounds<Pixels>,
}

/// What is different from one frame to another.
#[derive(Clone, Debug, Default)]
pub struct Between {
    /// It is in both, and where it is now.
    pub moved: Vec<(Stands, Bounds<Pixels>)>,
    pub new: Vec<Stands>,
    pub gone: Vec<Stands>,
}

/// As much as layout rounds away.
const LITTLE: Pixels = px(1.);

thread_local! {
    static DRAWN: RefCell<Vec<Stands>> = const { RefCell::new(Vec::new()) };
}

/// Something was drawn, as far as it can be seen.
pub(crate) fn drawn(what: &SharedString, at: Bounds<Pixels>, window: &Window) {
    let seen = at.intersect(&window.content_mask().bounds).size;
    if seen.width > LITTLE && seen.height > LITTLE {
        let stands = Stands {
            what: what.clone(),
            at,
        };
        DRAWN.with_borrow_mut(|drawn| drawn.push(stands));
    }
}

/// Everything that was drawn since this was asked the last time.
pub fn standing() -> Vec<Stands> {
    DRAWN.with_borrow_mut(mem::take)
}

impl Between {
    pub fn of(before: &[Stands], after: &[Stands]) -> Self {
        let mut left = HashMap::<&SharedString, Vec<&Stands>>::new();
        for one in before {
            left.entry(&one.what).or_default().push(one);
        }
        // The same words may be there more than once: those that stay are told apart from the others first.
        let mut others = Vec::new();
        for one in after {
            let same = left.entry(&one.what).or_default();
            match same.iter().position(|before| before.is_at(one)) {
                Some(ix) => drop(same.swap_remove(ix)),
                None => others.push(one),
            }
        }
        let mut between = Self::default();
        for one in others {
            let same = left.entry(&one.what).or_default();
            let nearest = (0..same.len()).min_by(|a, b| {
                let far = |ix: usize| same[ix].way_to(one).magnitude();
                far(*a).total_cmp(&far(*b))
            });
            match nearest {
                Some(ix) => between.moved.push((same.swap_remove(ix).clone(), one.at)),
                None => between.new.push(one.clone()),
            }
        }
        between.gone = left.into_values().flatten().cloned().collect();
        between
    }
}

impl Stands {
    fn way_to(&self, other: &Self) -> Point<Pixels> {
        other.at.origin - self.at.origin
    }

    fn is_at(&self, other: &Self) -> bool {
        let way = self.way_to(other);
        way.x.abs() <= LITTLE && way.y.abs() <= LITTLE
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    fn stands(what: &'static str, x: f32, y: f32) -> Stands {
        Stands {
            what: what.into(),
            at: Bounds {
                origin: point(px(x), px(y)),
                size: size(px(50.), px(10.)),
            },
        }
    }

    #[test]
    fn what_is_pushed_is_told_from_what_is_new() {
        let before = [
            stands("Worlds", 0., 0.),
            stands("Play", 0., 50.),
            stands("Play", 0., 90.),
            stands("Join", 0., 200.),
            stands("Join", 0., 300.),
            stands("Reading", 0., 120.),
        ];
        let after = [
            stands("Worlds", 0.4, 0.),
            stands("New World", 0., 50.),
            stands("Play", 0., 90.),
            stands("Play", 0., 134.),
            // Each has gone a little way, and hasn't become the other.
            stands("Join", 9., 300.),
            stands("Join", 9., 200.),
        ];
        let between = Between::of(&before, &after);
        let names = |all: &[Stands]| all.iter().map(|one| one.what.clone()).collect::<Vec<_>>();
        assert_eq!(names(&between.new), ["New World"]);
        assert_eq!(names(&between.gone), ["Reading"]);
        let moved = between.moved.iter();
        let moved = moved.map(|(one, now)| (&*one.what, one.at.origin.y, now.origin.y));
        let moved: Vec<_> = moved.collect();
        assert_eq!(
            moved,
            [
                ("Play", px(50.), px(134.)),
                ("Join", px(300.), px(300.)),
                ("Join", px(200.), px(200.)),
            ]
        );
    }
}
