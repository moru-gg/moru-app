//! The page a screen stands on: how much room there is, its margins, and what scrolls.

use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, GlobalElementId, InspectorElementId,
    InteractiveElement, IntoElement, LayoutId, MouseButton, ParentElement, Pixels, Point,
    RenderOnce, ScrollHandle, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder, px, size,
};

use crate::{color::Colors, wheel::gliding};

/// The three widths the design was drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    /// 1060 px and less.
    Compact,
    Normal,
    /// 1500 px and more.
    Wide,
}

impl Room {
    pub fn of(window: &Window) -> Self {
        let width = f32::from(window.viewport_size().width);
        if width <= 1060. {
            Self::Compact
        } else if width >= 1500. {
            Self::Wide
        } else {
            Self::Normal
        }
    }

    pub fn is_compact(self) -> bool {
        self == Self::Compact
    }

    /// One of three values, for what differs between them.
    pub fn pick<T>(self, compact: T, normal: T, wide: T) -> T {
        match self {
            Self::Compact => compact,
            Self::Normal => normal,
            Self::Wide => wide,
        }
    }
}

/// Whether the window is so low, 700 px and less, that what stands under each other has to stand closer together.
pub fn is_short(window: &Window) -> bool {
    f32::from(window.viewport_size().height) <= 700.
}

/// How far a wide window's pages stand from its edges, as the logo in the bar does.
const EDGE: f32 = 36.;

/// How wide the list beside the settings is in a wide window.
pub const RAIL: f32 = 224.;

/// What a page is for. In a window of 1600 px and more that alone decides where the page begins and how wide it is, so that
/// nothing jumps when one follows the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breadth {
    /// Cards to choose from, or two parts beside each other: all there is.
    Whole,
    /// One table. In a longer line the eye loses the way from a name to its number.
    Table,
    /// Something to decide or what has come of it, in the middle.
    Question,
    /// The same with two lists to choose from.
    Scope,
    /// The question at the first start, with its pictures.
    First,
    /// What goes on, in the middle.
    Progress,
    /// What is set, beside its list. In a pack it has only the width of this.
    Settings,
}

impl Breadth {
    /// Where it begins, and how wide it is. None in a narrower window, where each page is as wide as it was drawn.
    pub fn of(self, window: &Window) -> Option<(f32, f32)> {
        self.within(window.viewport_size().width.into())
    }

    fn within(self, window: f32) -> Option<(f32, f32)> {
        if window < 1600. {
            return None;
        }
        let whole = window - EDGE * 2.;
        let question = (480. + window / 8.).min(800.);
        let middle = |width: f32| ((window - width) / 2., width);
        Some(match self {
            Self::Whole => (EDGE, whole),
            Self::Table => (EDGE, whole.min(1760.)),
            Self::Question => middle(question),
            Self::Scope => middle(question + 224.),
            Self::First => middle(question + 240.),
            Self::Progress => middle(question + 400.),
            Self::Settings => (RAIL + EDGE, question + 400.),
        })
    }
}

/// Margins of a page: the most it is wide, at the sides, above, below, and between its parts.
#[derive(Clone, Copy, Debug)]
pub struct Margins {
    pub most: f32,
    pub sides: f32,
    pub top: f32,
    pub bottom: f32,
    pub gap: f32,
}

impl Margins {
    /// A page that scrolls.
    pub fn page(room: Room) -> Self {
        let normal = Self {
            most: 1440.,
            sides: 24.,
            top: 16.,
            bottom: 28.,
            gap: 15.,
        };
        let compact = Self {
            sides: 15.,
            top: 12.,
            bottom: 12.,
            ..normal
        };
        room.pick(compact, normal, normal)
    }

    /// A page that fills the window and never scrolls, `.c-main.is-fixed`.
    pub fn fixed(room: Room) -> Self {
        let normal = Self {
            most: 1600.,
            sides: 20.,
            top: 14.,
            bottom: 16.,
            gap: 10.,
        };
        room.pick(
            Self {
                sides: 12.,
                top: 10.,
                bottom: 12.,
                gap: 8.,
                ..normal
            },
            normal,
            normal,
        )
    }

    /// How wide the page's content is in this window.
    pub fn width(&self, window: &Window) -> Pixels {
        px(f32::from(window.viewport_size().width).min(self.most) - self.sides * 2.)
    }
}

/// A page that scrolls as a whole.
#[derive(IntoElement)]
pub struct Page {
    id: ElementId,
    handle: ScrollHandle,
    parts: Vec<AnyElement>,
    centered: bool,
    breadth: Option<Breadth>,
}

pub fn page(id: impl Into<ElementId>, handle: &ScrollHandle) -> Page {
    Page {
        id: id.into(),
        handle: handle.clone(),
        parts: Vec::new(),
        centered: false,
        breadth: None,
    }
}

impl Page {
    /// In a wide window it stands where this begins, and is as wide.
    pub fn broad(mut self, breadth: Breadth) -> Self {
        self.breadth = Some(breadth);
        self
    }
    /// What is on it stands halfway down while there is room to spare.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for Page {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let margins = Margins::page(Room::of(window));
        let parts = div()
            .flex()
            .flex_col()
            .pt(px(margins.top))
            .pb(px(margins.bottom))
            .gap(px(margins.gap))
            .when(self.centered, |page| page.min_h_full().justify_center())
            .children(self.parts);
        let place = self.breadth.and_then(|breadth| breadth.of(window));
        scroll(self.id, &self.handle).child(match place {
            Some((left, width)) => parts.ml(px(left)).w(px(width)),
            None => {
                let parts = parts.w_full().max_w(px(margins.most)).mx_auto();
                parts.px(px(margins.sides))
            }
        })
    }
}

/// Something that scrolls up and down when it has more than fits, with the thin bar over its right edge.
#[derive(IntoElement)]
pub struct Scroll {
    id: ElementId,
    handle: ScrollHandle,
    parts: Vec<AnyElement>,
    snug: bool,
}

pub fn scroll(id: impl Into<ElementId>, handle: &ScrollHandle) -> Scroll {
    Scroll {
        id: id.into(),
        handle: handle.clone(),
        parts: Vec::new(),
        snug: false,
    }
}

impl Scroll {
    /// In a column: only as high as what is in it, and scrolls once the column has less room than that.
    pub fn snug(mut self) -> Self {
        self.snug = true;
        self
    }
}

impl ParentElement for Scroll {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

#[derive(Default)]
struct Bar {
    over: bool,
    /// Where on the bar it was taken hold of.
    held: Option<Pixels>,
}

/// Shown while the pointer is over what scrolls; `false` in pictures that are laid over the design.
pub struct Bars(pub bool);

impl gpui::Global for Bars {}

impl RenderOnce for Scroll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let bar = window.use_keyed_state(ElementId::from((self.id.clone(), "bar")), cx, |_, _| {
            Bar::default()
        });
        let shown = cx.try_global::<Bars>().is_none_or(|bars| bars.0)
            && (bar.read(cx).over || bar.read(cx).held.is_some());
        let hover = bar.clone();
        div()
            .id(ElementId::from((self.id.clone(), "frame")))
            .relative()
            .map(|frame| match self.snug {
                true => frame.flex().flex_col().w_full().min_h_0(),
                false => frame.size_full(),
            })
            .on_hover(move |over, _, cx| {
                hover.update(cx, |bar, cx: &mut Context<Bar>| {
                    bar.over = *over;
                    cx.notify();
                });
            })
            .child(Following {
                child: gliding(
                    div()
                        .id(self.id)
                        .map(|content| match self.snug {
                            true => content.w_full().min_h_0(),
                            false => content.size_full(),
                        })
                        .children(self.parts),
                )
                .track(&self.handle)
                .into_any_element(),
                handle: self.handle.clone(),
            })
            .when(shown, |frame| frame.child(thumb(self.handle, bar)))
    }
}

/// Room between what the keyboard has gone to and the edge it came in over; its ring takes five of it.
const CLEAR: f32 = 12.;

/// How far what lies at `item` has to move to be seen in `view`.
fn into_sight(item: Bounds<Pixels>, view: Bounds<Pixels>) -> Pixels {
    let (top, bottom) = (view.top() + px(CLEAR), view.bottom() - px(CLEAR));
    if item.top() < top || item.size.height > bottom - top {
        top - item.top()
    } else {
        (bottom - item.bottom()).min(px(0.))
    }
}

/// What scrolls, following the keyboard to where it goes.
struct Following {
    child: AnyElement,
    handle: ScrollHandle,
}

impl Element for Following {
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // What was asked for outside of it is not for it to answer.
        let outside = window.take_autoscroll();
        self.child.prepaint(window, cx);
        if let Some(item) = window.take_autoscroll() {
            let way = into_sight(item, self.handle.bounds());
            if way != px(0.) {
                let offset = self.handle.offset();
                self.handle.set_offset(point(offset.x, offset.y + way));
                window.request_animation_frame();
            }
        }
        if let Some(item) = outside {
            window.request_autoscroll(item);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Where the bar is, for a view and content of these sizes.
fn thumb_bounds(track: Bounds<Pixels>, offset: Pixels, hidden: Pixels) -> Option<Bounds<Pixels>> {
    if hidden <= px(1.) {
        return None;
    }
    let whole = track.size.height + hidden;
    let height = (track.size.height * (track.size.height / whole)).max(px(28.));
    let along = (track.size.height - height) * (-offset / hidden).clamp(0., 1.);
    Some(Bounds {
        origin: point(track.right() - px(9.), track.top() + along),
        size: size(px(6.), height),
    })
}

fn thumb(handle: ScrollHandle, bar: gpui::Entity<Bar>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |track, _, window, cx| {
            let place = move |handle: &ScrollHandle| {
                thumb_bounds(track, handle.offset().y, handle.max_offset().y)
            };
            let Some(bounds) = place(&handle) else { return };
            let color = match bar.read(cx).held {
                Some(_) => cx.colors().fg_subtle,
                None => cx.colors().line_strong,
            };
            window.paint_quad(fill(bounds, color).corner_radii(px(3.)));

            let (hold, by) = (bar.clone(), handle.clone());
            window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, _, cx| {
                let Some(bounds) = place(&by) else { return };
                let near = event.position.x >= track.right() - px(12.)
                    && event.position.x <= track.right();
                if phase.bubble()
                    && event.button == MouseButton::Left
                    && near
                    && track.contains(&event.position)
                {
                    let at = match bounds.top() <= event.position.y
                        && event.position.y <= bounds.bottom()
                    {
                        true => event.position.y - bounds.top(),
                        false => bounds.size.height / 2.,
                    };
                    hold.update(cx, |bar, cx| {
                        bar.held = Some(at);
                        cx.notify();
                    });
                    pull(&by, track, bounds.size.height, event.position, at);
                    cx.stop_propagation();
                }
            });
            let (hold, by) = (bar.clone(), handle.clone());
            window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                if let (Some(at), Some(bounds)) = (hold.read(cx).held, place(&by)) {
                    pull(&by, track, bounds.size.height, event.position, at);
                    hold.update(cx, |_, cx| cx.notify());
                }
            });
            window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                if bar.read(cx).held.is_some() {
                    bar.update(cx, |bar, cx| {
                        bar.held = None;
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// Scrolls so that the bar, taken hold of at `at`, stays under the pointer.
fn pull(
    handle: &ScrollHandle,
    track: Bounds<Pixels>,
    height: Pixels,
    pointer: Point<Pixels>,
    at: Pixels,
) {
    let free = track.size.height - height;
    if free > px(0.) {
        let along = ((pointer.y - at - track.top()) / free).clamp(0., 1.);
        handle.set_offset(point(handle.offset().x, -handle.max_offset().y * along));
    }
}

/// In something that has just opened: brings it into sight with all that can be done about it.
pub fn come_into_sight() -> impl IntoElement {
    canvas(
        |bounds, window, cx| {
            let is_new = window.use_keyed_state("came-into-sight", cx, |_, _| true);
            if is_new.update(cx, |is_new, _| std::mem::take(is_new)) {
                window.request_autoscroll(bounds);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_keyboard_goes_to_comes_into_sight() {
        let across = |top: f32, height: f32| Bounds {
            origin: point(px(0.), px(top)),
            size: size(px(800.), px(height)),
        };
        let way = |top, height| f32::from(into_sight(across(top, height), across(50., 500.)));
        assert_eq!(way(300., 30.), 0.);
        assert_eq!(way(545., 30.), -37.);
        assert_eq!(way(-10., 30.), 72.);
        // Something higher than the window begins at its top.
        assert_eq!(way(200., 900.), -138.);
    }

    #[test]
    fn a_wide_window_has_one_place_for_each_kind_of_page() {
        use Breadth::*;
        // As drawn for 1920 and 2560.
        let drawn = [
            (Whole, (36., 1848.), (36., 2488.)),
            (Table, (36., 1760.), (36., 1760.)),
            (Question, (600., 720.), (880., 800.)),
            (Scope, (488., 944.), (768., 1024.)),
            (First, (480., 960.), (760., 1040.)),
            (Progress, (400., 1120.), (680., 1200.)),
            (Settings, (260., 1120.), (260., 1200.)),
        ];
        for (page, smaller, larger) in drawn {
            assert_eq!(page.within(1920.), Some(smaller), "{page:?}");
            assert_eq!(page.within(2560.), Some(larger), "{page:?}");
            assert_eq!(page.within(1599.), None);
            let (left, width) = page.within(1600.).unwrap();
            assert!(left + width <= 1600. - EDGE, "{page:?}");
        }
    }

    #[test]
    fn the_bar_shows_where_the_view_is() {
        let track = Bounds {
            origin: point(px(0.), px(100.)),
            size: size(px(800.), px(400.)),
        };
        assert_eq!(thumb_bounds(track, px(0.), px(0.)), None);
        let top = thumb_bounds(track, px(0.), px(400.)).unwrap();
        assert_eq!((top.top(), top.size.height), (px(100.), px(200.)));
        let end = thumb_bounds(track, px(-400.), px(400.)).unwrap();
        assert_eq!(end.bottom(), track.bottom());
        let long = thumb_bounds(track, px(-1_000_000.), px(2_000_000.)).unwrap();
        assert_eq!(long.size.height, px(28.));
    }
}
