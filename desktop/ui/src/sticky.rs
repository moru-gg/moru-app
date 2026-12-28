//! What stays in sight while the column beside it scrolls past, as `position: sticky` does.

use gpui::{
    AlignSelf, AnyElement, App, Bounds, Display, Element, ElementId, FlexDirection,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Refineable as _, Style,
    StyleRefinement, Styled, Window, point, px,
};

pub struct Sticky {
    top: Pixels,
    child: AnyElement,
    style: StyleRefinement,
}

/// Stops `top` below the upper edge of what scrolls, and goes no further down than the row it stands in reaches. Its
/// width is for its style to say, as `.w(px(340.))`.
pub fn sticky(top: f32, child: impl IntoElement) -> Sticky {
    Sticky {
        top: px(top),
        child: child.into_any_element(),
        style: StyleRefinement::default(),
    }
}

impl Styled for Sticky {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// How far down it goes in a row from `row_top` to `row_bottom`, being `height` high, when what is seen begins at `edge`.
fn down(edge: Pixels, row_top: Pixels, row_bottom: Pixels, height: Pixels) -> Pixels {
    let room = (row_bottom - row_top - height).max(px(0.));
    (edge - row_top).max(px(0.)).min(room)
}

impl Element for Sticky {
    type RequestLayoutState = LayoutId;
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
    ) -> (LayoutId, LayoutId) {
        let child = self.child.request_layout(window, cx);
        // As high as its row, which is as far as it may go.
        let mut style = Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            align_self: Some(AlignSelf::Stretch),
            flex_shrink: 0.,
            ..Style::default()
        };
        style.refine(&self.style);
        (window.request_layout(style, [child], cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = window.layout_bounds(*child).size.height;
        let edge = window.content_mask().bounds.top() + self.top;
        let down = window.pixel_snap(down(edge, bounds.top(), bounds.bottom(), height));
        window.with_element_offset(point(px(0.), down), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_follows_until_its_row_ends() {
        let down = |edge: f32| f32::from(down(px(edge), px(100.), px(900.), px(300.)));
        // The row begins further down than it has to stop.
        assert_eq!(down(60.), 0.);
        assert_eq!(down(180.), 80.);
        assert_eq!(down(2_000.), 500.);
    }

    #[test]
    fn it_stays_where_it_is_when_it_is_the_higher_one() {
        assert_eq!(down(px(400.), px(100.), px(300.), px(500.)), px(0.));
    }
}
