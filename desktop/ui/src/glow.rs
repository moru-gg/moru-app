//! Light or shade that thins out around a point, `radial-gradient(ellipse …)`. GPUI has none, so it is a small picture
//! drawn as large as the ellipse is: between its pixels the graphics card goes in steps finer than a screen can show.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    App, Bounds, ContentMask, Corners, Element, ElementId, Global, GlobalElementId, Hsla,
    ImageFrame, InspectorElementId, LayoutId, Pixels, Refineable as _, RenderImage, Rgba, Style,
    StyleRefinement, Styled, Window, point, size,
};
use smallvec::SmallVec;

pub struct Glow {
    middle: (f32, f32),
    reach: (f32, f32),
    /// How far out, from 0 to 1, there is which colour.
    stops: SmallVec<[(f32, Hsla); 4]>,
    style: StyleRefinement,
}

/// `middle` and `reach` are shares of the width and the height of what it is put in, all of which it lies over unless
/// told otherwise. The colours have to be one colour, more and less of it.
pub fn glow(middle: (f32, f32), reach: (f32, f32), stops: &[(f32, Hsla)]) -> Glow {
    Glow {
        middle,
        reach,
        stops: stops.iter().copied().collect(),
        style: StyleRefinement::default().absolute().inset_0(),
    }
}

/// How wide and high the picture is. Only the bends at the stops need as many.
const SIDE: u32 = 128;

/// What tells one picture from another: its colour, and how much of it there is where.
type Look = ([u8; 3], SmallVec<[(u16, u16); 4]>);

#[derive(Default)]
struct Made(HashMap<Look, Arc<RenderImage>>);

impl Global for Made {}

fn share_at(stops: &[(f32, Hsla)], way: f32) -> f32 {
    let after = stops.partition_point(|(at, _)| *at <= way);
    match (stops.get(after.wrapping_sub(1)), stops.get(after)) {
        (Some((from, start)), Some((to, end))) => {
            start.a + (end.a - start.a) * (way - from) / (to - from)
        }
        (Some((_, only)), None) | (None, Some((_, only))) => only.a,
        (None, None) => 0.,
    }
}

impl Glow {
    fn picture(&self, cx: &mut App) -> gpui::Result<Arc<RenderImage>> {
        let ink = Rgba::from(
            self.stops
                .first()
                .map_or(gpui::black(), |(_, color)| *color),
        );
        let ink = [ink.r, ink.g, ink.b].map(|channel| (channel * 255.).round() as u8);
        let fine = |share: f32| (share * 10_000.).round() as u16;
        let look = (
            ink,
            self.stops
                .iter()
                .map(|(at, color)| (fine(*at), fine(color.a)))
                .collect(),
        );
        if let Some(made) = cx.default_global::<Made>().0.get(&look) {
            return Ok(made.clone());
        }
        let [red, green, blue] = ink;
        let out = |pixel: u32| (pixel as f32 + 0.5) / SIDE as f32 * 2. - 1.;
        let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for down in 0..SIDE {
            for across in 0..SIDE {
                let share = share_at(&self.stops, out(across).hypot(out(down)));
                pixels.extend([blue, green, red, (share * 255.).round() as u8]);
            }
        }
        let frame = ImageFrame::from_bgra(SIDE, SIDE, pixels, Duration::ZERO)?;
        let made = Arc::new(RenderImage::from_frames([frame]));
        cx.default_global::<Made>().0.insert(look, made.clone());
        Ok(made)
    }
}

impl Styled for Glow {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Glow {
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
        cx: &mut App,
    ) {
        let picture = match self.picture(cx) {
            Ok(picture) => picture,
            Err(error) => {
                log::error!("a glow can't be made: {error:#}");
                return;
            }
        };
        let (width, height) = (bounds.size.width, bounds.size.height);
        let ellipse = Bounds {
            origin: bounds.origin
                + point(
                    width * (self.middle.0 - self.reach.0),
                    height * (self.middle.1 - self.reach.1),
                ),
            size: size(width * (self.reach.0 * 2.), height * (self.reach.1 * 2.)),
        };
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Err(error) =
                window.paint_image(ellipse, ellipse, Corners::default(), picture, 0, false)
            {
                log::error!("a glow can't be drawn: {error:#}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_thins_out_between_its_stops() {
        let ink = |share| Hsla {
            a: share,
            ..gpui::black()
        };
        let stops = [(0., ink(0.72)), (0.55, ink(0.24)), (1., ink(0.))];
        for (way, share) in [(0., 0.72), (0.275, 0.48), (0.55, 0.24), (1., 0.), (1.4, 0.)] {
            assert!((share_at(&stops, way) - share).abs() < 0.0001, "at {way}");
        }
    }
}
