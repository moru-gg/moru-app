//! A long list: hundreds of thousands of rows, of which only those in sight are built.
//!
//! It stands in the page like anything else and scrolls with it. Rows may differ in height; a row's true height is
//! taken when it is first seen, until then it has the one the screen expects. The pictures of one that is scrolled out stay
//! as long as it is no more than a screen away.

use std::{collections::HashMap, ops::Range};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Style, Styled, Window, div,
    point, px, relative, size,
};
use smallvec::SmallVec;

use crate::picture::OfRow;

type Expect = Box<dyn Fn(usize) -> Pixels>;
type Build = Box<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

pub struct Rows {
    id: ElementId,
    count: usize,
    revision: u64,
    show: Option<usize>,
    expect: Expect,
    build: Build,
}

/// `revision` changes whenever a number stands for another row than before; `expect` says how high a row should be.
pub fn rows(
    id: impl Into<ElementId>,
    count: usize,
    revision: u64,
    expect: impl Fn(usize) -> Pixels + 'static,
    build: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> Rows {
    Rows {
        id: id.into(),
        count,
        revision,
        show: None,
        expect: Box::new(expect),
        build: Box::new(build),
    }
}

impl Rows {
    /// Has what scrolls around them bring this row into sight, built or not. For the frames after somebody went there:
    /// as long as it is asked for, the list can't be scrolled away.
    pub fn show(mut self, row: Option<usize>) -> Self {
        self.show = row.filter(|ix| *ix < self.count);
        self
    }
}

/// Where each row begins, and at the end where the last one ends.
#[derive(Default)]
struct Heights {
    revision: u64,
    width: Pixels,
    starts: Vec<f32>,
    /// What those that were built have to show.
    pictures: HashMap<usize, OfRow>,
}

impl Heights {
    fn update(&mut self, count: usize, revision: u64, expect: &Expect) {
        if self.starts.len() == count + 1 && self.revision == revision {
            return;
        }
        self.revision = revision;
        self.pictures.clear();
        self.starts.clear();
        self.starts.reserve(count + 1);
        let mut at = 0.;
        self.starts.push(at);
        for ix in 0..count {
            at += f32::from(expect(ix));
            self.starts.push(at);
        }
    }

    fn total(&self) -> f32 {
        self.starts.last().copied().unwrap_or(0.)
    }

    /// The rows that touch `from..to`.
    fn seen(&self, from: f32, to: f32) -> Range<usize> {
        let count = self.starts.len() - 1;
        let first = self
            .starts
            .partition_point(|start| *start <= from)
            .saturating_sub(1);
        let last = self.starts.partition_point(|start| *start < to);
        first.min(count)..last.min(count)
    }

    fn of(&self, ix: usize) -> f32 {
        self.starts[ix + 1] - self.starts[ix]
    }

    fn correct(&mut self, ix: usize, height: f32) -> bool {
        let change = height - self.of(ix);
        if change.abs() < 0.02 {
            return false;
        }
        for start in &mut self.starts[ix + 1..] {
            *start += change;
        }
        true
    }
}

/// How far beyond the window rows are already built, so that a fast wheel finds them there.
const AHEAD: f32 = 120.;

impl Element for Rows {
    type RequestLayoutState = ();
    type PrepaintState = SmallVec<[AnyElement; 24]>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let total = window.with_element_state_mut::<Heights, _>(
            id.expect("rows have an id"),
            |heights, _| {
                let heights = heights.get_or_insert_default();
                heights.update(self.count, self.revision, &self.expect);
                heights.total()
            },
        );
        let style = Style {
            size: size(relative(1.).into(), px(total).into()),
            flex_shrink: 0.,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let id = id.expect("rows have an id");
        if let Some(ix) = self.show {
            let row = window.with_element_state_mut::<Heights, _>(id, |heights, _| {
                let heights = heights.get_or_insert_default();
                Bounds {
                    origin: point(bounds.left(), bounds.top() + px(heights.starts[ix])),
                    size: size(bounds.size.width, px(heights.of(ix))),
                }
            });
            window.request_autoscroll(row);
        }
        let sight = window.content_mask().bounds.intersect(&bounds);
        if sight.size.height <= px(0.) || self.count == 0 {
            return SmallVec::new();
        }
        let mut heights = window.with_element_state_mut::<Heights, _>(id, |heights, _| {
            std::mem::take(heights.get_or_insert_default())
        });
        if heights.width != bounds.size.width {
            // Another width breaks lines elsewhere: what was seen may have another height now.
            heights = Heights {
                width: bounds.size.width,
                ..Heights::default()
            };
        }
        heights.update(self.count, self.revision, &self.expect);
        let top = f32::from(sight.top() - bounds.top());
        let screen = f32::from(sight.size.height);
        let seen = heights.seen(top - AHEAD, top + screen + AHEAD);
        let near = heights.seen(top - screen, top + screen * 2.);
        for ix in near.filter(|ix| !seen.contains(ix)) {
            if let Some(pictures) = heights.pictures.get(&ix) {
                pictures.stay(cx);
            }
        }

        let mut built = SmallVec::new();
        let mut corrected = false;
        for ix in seen {
            let at = point(bounds.left(), bounds.top() + px(heights.starts[ix]));
            let ((row, height), pictures) = OfRow::of(cx, |cx| {
                // As wide as the list, however little is in it.
                let mut row = div()
                    .w_full()
                    .child((self.build)(ix, window, cx))
                    .into_any_element();
                let space = size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::MinContent,
                );
                let height = f32::from(row.layout_as_root(space, window, cx).height);
                row.prepaint_at(at, window, cx);
                (row, height)
            });
            match pictures {
                Some(pictures) => heights.pictures.insert(ix, pictures),
                None => heights.pictures.remove(&ix),
            };
            // Less than a pixel is layout's rounding, which would add up over the rows.
            if (height - heights.of(ix)).abs() >= 1. {
                corrected |= heights.correct(ix, height);
            }
            built.push(row);
        }
        window.with_element_state_mut::<Heights, _>(id, |slot, _| *slot = Some(heights));
        if corrected {
            window.request_animation_frame();
        }
        built
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        built: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in built {
            row.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(count: usize) -> Heights {
        let mut heights = Heights::default();
        heights.update(count, 1, &(Box::new(|_| px(50.)) as Expect));
        heights
    }

    #[test]
    fn only_rows_in_sight_are_seen() {
        let heights = heights(110_000);
        assert_eq!(heights.total(), 5_500_000.);
        assert_eq!(heights.seen(0., 100.), 0..2);
        assert_eq!(heights.seen(149., 301.), 2..7);
        assert_eq!(heights.seen(5_499_990., 5_600_000.), 109_999..110_000);
    }

    #[test]
    fn a_higher_row_moves_those_below_it() {
        let mut heights = heights(4);
        assert!(heights.correct(1, 80.));
        assert_eq!(heights.starts, [0., 50., 130., 180., 230.]);
        assert!(!heights.correct(1, 80.));
        assert_eq!(heights.seen(60., 70.), 1..2);
    }
}
