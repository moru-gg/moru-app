//! Something that is built once it is known how much room it has.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Refineable as _, Size, Style, StyleRefinement, Styled,
    Window,
};

type Build = Box<dyn FnOnce(Size<Pixels>, &mut Window, &mut App) -> AnyElement>;

pub struct Fitted {
    style: StyleRefinement,
    build: Option<Build>,
}

/// Its own size comes from its style and what it stands in, never from what is built.
pub fn fitted(
    build: impl FnOnce(Size<Pixels>, &mut Window, &mut App) -> AnyElement + 'static,
) -> Fitted {
    Fitted {
        style: StyleRefinement::default(),
        build: Some(Box::new(build)),
    }
}

impl Styled for Fitted {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Fitted {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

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
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let mut built = self.build.take()?(bounds.size, window, cx);
        built.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
        built.prepaint_at(bounds.origin, window, cx);
        Some(built)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        built: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(built) = built {
            built.paint(window, cx);
        }
    }
}
