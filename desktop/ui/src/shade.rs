//! Shades that lie on artwork so that words on it can be read. GPUI's gradients have two stops; these have as many as they
//! need, drawn as the stretches between them.

use gpui::{
    App, Bounds, Corners, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    Pixels, Refineable as _, Style, StyleRefinement, Styled, Window, linear_color_stop,
    linear_gradient, point, px, quad, size,
};
use smallvec::SmallVec;

use crate::color::hexa;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Down,
    Right,
}

/// A colour that changes on its way down or to the right.
pub struct Shade {
    way: Way,
    /// Where along the way, from 0 to 1, there is which colour.
    stops: SmallVec<[(f32, Hsla); 4]>,
    radii: Corners<Pixels>,
    style: StyleRefinement,
}

fn shade(way: Way, stops: &[(f32, Hsla)]) -> Shade {
    // Over all of what it is put in, unless told otherwise.
    Shade {
        way,
        stops: stops.iter().copied().collect(),
        radii: Corners::default(),
        style: StyleRefinement::default().absolute().inset_0(),
    }
}

pub fn shade_down(stops: &[(f32, Hsla)]) -> Shade {
    shade(Way::Down, stops)
}

pub fn shade_right(stops: &[(f32, Hsla)]) -> Shade {
    shade(Way::Right, stops)
}

/// `--scrim-side`: dark at the left, for a pack's cover.
pub fn scrim_side() -> Shade {
    shade_right(
        &[(0., 0.94), (0.44, 0.76), (0.84, 0.18), (1., 0.06)]
            .map(|(at, alpha)| (at, hexa(0x141311, alpha))),
    )
}

/// `--scrim-bottom`: dark below, for the picture of a card.
pub fn scrim_bottom() -> Shade {
    shade_down(
        &[(0., 0.05), (0.18, 0.05), (0.58, 0.65), (1., 0.94)]
            .map(|(at, alpha)| (at, hexa(0x141311, alpha))),
    )
}

impl Shade {
    pub fn round(mut self, radius: f32) -> Self {
        self.radii = Corners::all(px(radius));
        self
    }
    /// Only the upper corners.
    pub fn round_top(mut self, radius: f32) -> Self {
        self.radii = Corners {
            top_left: px(radius),
            top_right: px(radius),
            ..Corners::default()
        };
        self
    }
}

impl Styled for Shade {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Shade {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.refine(&self.style);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let (down, last) = (self.way == Way::Down, self.stops.len().saturating_sub(2));
        for (ix, pair) in self.stops.windows(2).enumerate() {
            let [(from, start), (to, end)] = [pair[0], pair[1]];
            let part = match self.way {
                Way::Right => Bounds {
                    origin: point(bounds.left() + bounds.size.width * from, bounds.top()),
                    size: size(bounds.size.width * (to - from), bounds.size.height),
                },
                Way::Down => Bounds {
                    origin: point(bounds.left(), bounds.top() + bounds.size.height * from),
                    size: size(bounds.size.width, bounds.size.height * (to - from)),
                },
            };
            let fill = linear_gradient(
                if down { 180. } else { 90. },
                linear_color_stop(start, 0.),
                linear_color_stop(end, 1.),
            );
            // Only the ends of the whole are round.
            let at = |start_of_way: bool, radius: Pixels| match start_of_way {
                true if ix == 0 => radius,
                false if ix == last => radius,
                _ => px(0.),
            };
            let radii = Corners {
                top_left: at(true, self.radii.top_left),
                top_right: at(down, self.radii.top_right),
                bottom_left: at(!down, self.radii.bottom_left),
                bottom_right: at(false, self.radii.bottom_right),
            };
            window.paint_quad(quad(
                part,
                radii,
                fill,
                px(0.),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }
    }
}
