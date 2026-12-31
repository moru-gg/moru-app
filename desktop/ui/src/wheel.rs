//! The wheel of a mouse. To the system each of its clicks is a jump of some lines; here what it is turned over glides there, as
//! in a browser.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Div, Element, ElementId, Entity,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, InteractiveElement as _,
    IntoElement, LayoutId, MouseDownEvent, Pixels, RenderOnce, ScrollDelta, ScrollEvent,
    ScrollHandle, SpringConfig, SpringState, Stateful, StatefulInteractiveElement as _,
    Subscription, Window, point, px,
};

/// Comes to rest without swinging; after a seventh of a second it is as good as there.
const PULL: SpringConfig = SpringConfig::new(1600., 80., 1.);
/// What is closer than this has arrived.
const THERE: f32 = 0.5;
/// The first step comes with the click itself, and is as long as if a frame had passed.
const FRAME: Duration = Duration::from_millis(16);
/// After a pause between two frames it goes on from where it was, not from where it would have been.
const LONGEST: Duration = Duration::from_millis(40);
/// A click is three lines, unless somebody has told his system otherwise, and a hundred pixels in a browser.
const LINE: f32 = 100. / 3.;

/// How far there is to go, and how far it has come.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    goal: f32,
    now: SpringState,
}

impl Way {
    /// Another click. Whoever turns back doesn't want to see the rest first.
    fn turn(&mut self, by: f32) {
        if (self.goal - self.now.position) * by < 0. {
            *self = Self::default();
        }
        self.goal += by;
    }

    /// How far it goes in this frame.
    fn step(&mut self, since: Duration) -> f32 {
        let before = self.now.position;
        self.now = PULL.step(self.now, self.goal, since.min(LONGEST).as_secs_f32());
        if (self.goal - self.now.position).abs() >= THERE {
            return self.now.position - before;
        }
        let rest = self.goal - before;
        *self = Self::default();
        rest
    }

    fn is_over(&self) -> bool {
        self.goal == 0. && self.now.position == 0.
    }
}

/// What the wheel still does to something that scrolls. Once that isn't drawn any more, this is gone too.
struct Turned {
    handle: ScrollHandle,
    way: Way,
    /// Where the last step has left it.
    left: Pixels,
    /// When that was, as long as there is another one to come.
    drawn: Option<Instant>,
    _keys: Subscription,
}

impl Turned {
    fn new(cx: &mut Context<Self>) -> Self {
        let turned = cx.weak_entity();
        // What the keys go to is not to be carried off again.
        let keys = cx.intercept_keystrokes(move |_, _, cx| {
            turned.update(cx, |turned, _| turned.stop()).ok();
        });
        Self {
            handle: ScrollHandle::new(),
            way: Way::default(),
            left: px(0.),
            drawn: None,
            _keys: keys,
        }
    }

    /// How far it has to go for this. Two fingers on a touchpad are as smooth as they are, and so is a wheel without clicks,
    /// until it is turned fast. With Ctrl it isn't there to go anywhere.
    fn asked(&self, wheel: &ScrollEvent, cx: &App) -> Option<f32> {
        let ScrollDelta::Lines(lines) = wheel.delta else {
            return None;
        };
        // With Shift the lines come from the side.
        let lines = if lines.y == 0. { lines.x } else { lines.y };
        let glides = lines.abs() >= 1. || self.drawn.is_some();
        (glides && !wheel.modifiers.control && !cx.reduce_motion()).then_some(lines * LINE)
    }

    fn turn(&mut self, by: f32, window: &Window, cx: &mut Context<Self>) {
        self.look();
        self.way.turn(by);
        if self.drawn.is_none() {
            self.drawn = Some(cx.background_executor().now() - FRAME);
            self.step(window, cx);
        }
    }

    /// When it isn't where it was left, somebody else has put it there, and there it stays.
    fn look(&mut self) {
        let at = self.handle.offset().y;
        if std::mem::replace(&mut self.left, at) != at {
            self.stop();
        }
    }

    fn stop(&mut self) {
        self.way = Way::default();
    }

    fn step(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.look();
        let now = cx.background_executor().now();
        let since = now.duration_since(self.drawn.unwrap_or(now));
        let at = self.handle.offset();
        let goal = at.y + px(self.way.step(since));
        let to = goal.clamp(-self.handle.max_offset().y, px(0.));
        if to != goal {
            // What comes after its end is not for this turn of the wheel.
            self.stop();
        }
        if to != at.y {
            self.handle.set_offset(point(at.x, to));
            self.left = to;
            cx.notify();
        }
        self.drawn = (!self.way.is_over()).then_some(now);
        if self.drawn.is_some() {
            let turned = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                turned.update(cx, |turned, cx| turned.step(window, cx)).ok();
            });
        }
    }
}

/// Something that scrolls up and down when it has more than fits, and glides where the wheel turns it.
#[derive(IntoElement)]
pub struct Gliding {
    content: Stateful<Div>,
    handle: Option<ScrollHandle>,
}

pub fn gliding(content: Stateful<Div>) -> Gliding {
    Gliding {
        content,
        handle: None,
    }
}

impl Gliding {
    /// For whoever wants to know where it stands, or to put it somewhere.
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl RenderOnce for Gliding {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.content.interactivity().element_id.clone();
        let id = ElementId::from((id.expect("what scrolls has an id"), "wheel"));
        let turned = window.use_keyed_state(id, cx, |_, cx| Turned::new(cx));
        let handle = turned.update(cx, |turned, _| {
            if let Some(handle) = self.handle {
                turned.handle = handle;
            }
            turned.handle.clone()
        });
        let content = self.content.overflow_y_scroll().track_scroll(&handle);
        Turning {
            content: content.into_any_element(),
            turned,
        }
    }
}

struct Turning {
    content: AnyElement,
    turned: Entity<Turned>,
}

impl Element for Turning {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        (self.content.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.content.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
        let presses = self.turned.clone();
        window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
            if phase.capture() {
                presses.update(cx, |turned, _| turned.stop());
            }
        });
        let (turned, hitbox) = (self.turned.clone(), hitbox.clone());
        window.on_mouse_event(move |wheel: &ScrollEvent, phase, window, cx| {
            if !hitbox.should_handle_scroll(window) {
                return;
            }
            turned.update(cx, |turned, cx| {
                let Some(by) = turned.asked(wheel, cx) else {
                    return;
                };
                match phase {
                    // A list in a page and the page both go, as they do by themselves.
                    DispatchPhase::Capture => turned.turn(by, window, cx),
                    // Painted after what is in it, this hears of it before that, which would jump.
                    DispatchPhase::Bubble => cx.stop_propagation(),
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Modifiers, MouseButton, ParentElement as _, Point, Render, Styled as _, TestAppContext,
        VisualTestContext, div, prelude::FluentBuilder as _, size,
    };

    use super::*;

    const HERE: Point<Pixels> = point(px(50.), px(50.));

    fn clicks(count: f32) -> ScrollDelta {
        ScrollDelta::Lines(point(0., -3. * count))
    }

    /// Two pages beside each other, each 200 wide and 600 high, and a list that lies over the first or in it.
    struct Pages {
        pages: [ScrollHandle; 2],
        list: ScrollHandle,
        is_over: bool,
        is_inside: bool,
        /// How high all of a page is.
        high: f32,
        drawn: usize,
    }

    impl Render for Pages {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.drawn += 1;
            let list = || {
                let rows = div().flex_none().h(px(5000.));
                gliding(div().id("list").w_full().h(px(300.)).child(rows)).track(&self.list)
            };
            let page = |(ix, handle): (usize, &ScrollHandle)| {
                let page = div()
                    .id(ix)
                    .w(px(200.))
                    .h_full()
                    .when(self.is_inside && ix == 0, |page| page.child(list()))
                    .child(div().h(px(self.high)));
                gliding(page).track(handle)
            };
            let over = || div().absolute().top_0().left_0().w(px(100.)).occlude();
            div()
                .size_full()
                .flex()
                .children(self.pages.iter().enumerate().map(page))
                .when(self.is_over, |pages| pages.child(over().child(list())))
        }
    }

    struct Seat {
        pages: Entity<Pages>,
        cx: VisualTestContext,
    }

    impl Seat {
        fn new(cx: &mut TestAppContext) -> Self {
            cx.update(|cx| cx.set_reduce_motion(false));
            let (pages, cx) = cx.add_window_view(|_, _| Pages {
                pages: Default::default(),
                list: ScrollHandle::new(),
                is_over: false,
                is_inside: false,
                high: 5000.,
                drawn: 0,
            });
            cx.simulate_resize(size(px(400.), px(600.)));
            cx.run_until_parked_with_frame();
            Self { pages, cx }
        }

        fn change(&mut self, change: impl FnOnce(&mut Pages)) {
            self.pages.update(&mut self.cx, |pages, cx| {
                change(pages);
                cx.notify();
            });
        }

        fn see<R>(&self, see: impl FnOnce(&Pages) -> R) -> R {
            self.pages.read_with(&self.cx, |pages, _| see(pages))
        }

        /// Over the first page.
        fn turn(&mut self, delta: ScrollDelta) {
            self.cx.simulate_event(ScrollEvent {
                position: HERE,
                delta,
                ..ScrollEvent::default()
            });
        }

        /// How far down each page is after each of these frames.
        fn frames(&mut self, count: usize) -> Vec<[f32; 2]> {
            let frame = |_| {
                self.cx.advance_clock(Duration::from_millis(10));
                self.cx.run_until_parked_with_frame();
                self.see(|pages| pages.pages.each_ref().map(down))
            };
            (0..count).map(frame).collect()
        }
    }

    fn down(handle: &ScrollHandle) -> f32 {
        -f32::from(handle.offset().y)
    }

    #[track_caller]
    fn is_at(at: f32, expected: f32) {
        assert!((at - expected).abs() < 0.1, "{at}, not {expected}");
    }

    #[gpui::test]
    fn a_page_glides_as_far_as_the_wheel_was_turned_and_stands_still(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.turn(clicks(1.));
        let mut down: Vec<f32> = seat.frames(4).into_iter().map(|[down, _]| down).collect();
        // Another click on the way there makes it one longer way.
        seat.turn(clicks(1.));
        down.extend(seat.frames(30).into_iter().map(|[down, _]| down));
        let steps: Vec<f32> = down.windows(2).map(|two| two[1] - two[0]).collect();
        assert!(
            steps.iter().all(|step| (0. ..50.).contains(step)),
            "{down:?}"
        );
        is_at(down[33], 200.);
        let drawn = seat.see(|pages| pages.drawn);
        seat.frames(10);
        assert_eq!(seat.see(|pages| pages.drawn), drawn);
    }

    #[gpui::test]
    fn it_goes_on_where_it_was_turned_and_back_at_once(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.turn(clicks(3.));
        seat.frames(3);
        let elsewhere = point(px(250.), px(50.));
        seat.cx
            .simulate_mouse_move(elsewhere, None, Modifiers::none());
        let [down, far] = seat.frames(2)[..] else {
            unreachable!()
        };
        assert!(far[0] > down[0] && far[1] == 0., "{down:?} {far:?}");
        seat.turn(clicks(-1.));
        let up = seat.frames(30);
        assert!(up[0][0] < far[0], "{far:?} {up:?}");
        is_at(up[29][0], (far[0] - 100.).max(0.));
    }

    #[gpui::test]
    fn a_press_a_key_and_two_fingers_end_it(cx: &mut TestAppContext) {
        let ends: [fn(&mut Seat); 3] = [
            |seat| {
                let press = MouseButton::Left;
                seat.cx.simulate_mouse_down(HERE, press, Modifiers::none());
            },
            |seat| seat.cx.simulate_keystrokes("down"),
            |seat| seat.turn(ScrollDelta::Pixels(point(px(0.), px(-30.)))),
        ];
        for (end, more) in ends.into_iter().zip([0., 0., 30.]) {
            let mut seat = Seat::new(cx);
            seat.turn(clicks(3.));
            let [down, _] = seat.frames(3)[2];
            end(&mut seat);
            is_at(seat.frames(20)[19][0], down + more);
            // The next click begins from there.
            seat.turn(clicks(1.));
            is_at(seat.frames(30)[29][0], down + more + 100.);
        }
    }

    #[gpui::test]
    fn no_turn_of_a_wheel_without_clicks_is_lost(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.turn(clicks(0.25));
        let line = seat.see(|pages| down(&pages.pages[0]));
        assert!(line > 0., "{line}");
        assert_eq!(seat.frames(5)[4][0], line);
        // Fast, slowly and fast again.
        for count in [1., 0.25, 0.25, 1., 0.25] {
            seat.turn(clicks(count));
            seat.frames(1);
        }
        is_at(seat.frames(30)[29][0], line + 275.);
    }

    /// A search that begins at its top, whatever the keyboard goes to, the bar.
    #[gpui::test]
    fn whoever_puts_it_elsewhere_ends_it(cx: &mut TestAppContext) {
        for frames in 0..12 {
            let mut seat = Seat::new(cx);
            seat.turn(clicks(3.));
            seat.frames(frames);
            seat.see(|pages| pages.pages[0].set_offset(point(px(0.), px(0.))));
            assert_eq!(seat.frames(20)[19][0], 0., "after {frames} frames");
        }
    }

    #[gpui::test]
    fn what_comes_after_its_end_stays_there(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.change(|pages| pages.high = 650.);
        seat.frames(1);
        seat.turn(clicks(3.));
        seat.frames(3);
        // The next part of a list, while the wheel would still go on.
        seat.change(|pages| pages.high = 5000.);
        is_at(seat.frames(20)[19][0], 50.);
        // One that was filled anew and is shorter now.
        seat.turn(clicks(6.));
        seat.frames(3);
        seat.change(|pages| pages.high = 700.);
        seat.frames(1);
        seat.change(|pages| pages.high = 5000.);
        is_at(seat.frames(20)[19][0], 100.);
    }

    /// A menu that is closed leaves nothing to what lies under it.
    #[gpui::test]
    fn what_is_gone_takes_the_rest_along(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.change(|pages| pages.is_over = true);
        seat.frames(1);
        seat.turn(clicks(5.));
        seat.frames(3);
        assert!(seat.see(|pages| down(&pages.list)) > 0.);
        seat.change(|pages| pages.is_over = false);
        assert_eq!(seat.frames(20)[19][0], 0.);
    }

    #[gpui::test]
    fn a_list_in_a_page_takes_that_along(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.change(|pages| pages.is_inside = true);
        seat.frames(1);
        let both = |seat: &Seat| seat.see(|pages| (down(&pages.list), down(&pages.pages[0])));
        seat.turn(ScrollDelta::Pixels(point(px(0.), px(-30.))));
        assert_eq!(both(&seat), (30., 30.));
        seat.turn(clicks(1.));
        seat.frames(30);
        let (list, page) = both(&seat);
        is_at(list, 130.);
        is_at(page, 130.);
    }

    /// A step of something with several of them begins with a place of its own.
    #[gpui::test]
    fn it_turns_the_one_that_is_there_now(cx: &mut TestAppContext) {
        let mut seat = Seat::new(cx);
        seat.turn(clicks(3.));
        seat.frames(3);
        seat.change(|pages| pages.pages[0] = ScrollHandle::new());
        assert_eq!(seat.frames(20)[19][0], 0.);
        seat.turn(clicks(1.));
        is_at(seat.frames(30)[29][0], 100.);
    }
}
