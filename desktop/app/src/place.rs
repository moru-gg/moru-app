//! The window comes back where it was.

use std::rc::Rc;

use gpui::{
    App, Bounds, DisplayId, Pixels, PlatformDisplay, Window, WindowBounds, point, px, size,
};
use moru_engine::{Kept, Spot};

/// How far below its upper edge a window is taken hold of.
const GRIP: f32 = 16.;
/// What Windows puts beside and above the content counts as part of a window there.
const FRAME: (f32, f32) = if cfg!(windows) { (2., 32.) } else { (0., 0.) };

/// Where it opens, and on which screen: Windows puts it on the first one when it isn't told.
pub fn bounds(spot: Option<Spot>, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let place = spot.and_then(|spot| Some((spot, screen(&spot, &cx.displays())?)));
    // The screen it was on may be gone, and nobody could get at it.
    let Some((spot, screen)) = place else {
        return (WindowBounds::Windowed(usual(cx)), None);
    };
    let bounds = match spot.is_maximized {
        true => WindowBounds::Maximized(frame(&spot)),
        false => WindowBounds::Windowed(frame(&spot)),
    };
    (bounds, Some(screen))
}

/// In the middle of the first screen, as large as that has room for: many a laptop shows less than 800 points.
fn usual(cx: &App) -> Bounds<Pixels> {
    let wanted = size(px(1280. + FRAME.0), px(800. + FRAME.1));
    let room = cx.primary_display().map(|screen| screen.visible_bounds());
    let room = room.unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), wanted));
    Bounds::centered_at(room.center(), wanted.min(&room.size))
}

fn frame(spot: &Spot) -> Bounds<Pixels> {
    Bounds::new(
        point(px(spot.x), px(spot.y)),
        size(px(spot.width), px(spot.height)),
    )
}

/// The screen on which it can be taken hold of, before all others the one it was on.
fn screen(spot: &Spot, all: &[Rc<dyn PlatformDisplay>]) -> Option<DisplayId> {
    let frame = frame(spot);
    let grip = point(frame.center().x, frame.top() + px(GRIP));
    let has_grip = |screen: &&Rc<dyn PlatformDisplay>| screen.bounds().contains(&grip);
    let mut own = all
        .iter()
        .filter(|screen| screen.uuid().ok() == spot.screen);
    let found = own.find(has_grip).or_else(|| all.iter().find(has_grip));
    found.map(|screen| screen.id())
}

/// Notes where it is when it is closed. The program ends with its window, and nobody writes that down later.
pub fn keep(kept: &Kept, window: &Window, cx: &App) {
    note(kept, window, cx);
    kept.write();
}

pub fn note(kept: &Kept, window: &Window, cx: &App) {
    let (bounds, is_maximized) = match window.window_bounds() {
        WindowBounds::Windowed(bounds) => (bounds, false),
        WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
    };
    let screen = window.display(cx).and_then(|screen| screen.uuid().ok());
    kept.change(|settings| {
        settings.window = Some(Spot {
            x: bounds.left().into(),
            y: bounds.top().into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
            is_maximized,
            screen,
        });
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use uuid::Uuid;

    use super::*;

    #[derive(Debug)]
    struct Screen(u64, Bounds<Pixels>);

    impl PlatformDisplay for Screen {
        fn id(&self) -> DisplayId {
            DisplayId::new(self.0)
        }

        fn uuid(&self) -> gpui::Result<Uuid> {
            Ok(Uuid::from_u128(self.0.into()))
        }

        fn bounds(&self) -> Bounds<Pixels> {
            self.1
        }

        fn refresh_interval(&self) -> Option<Duration> {
            None
        }
    }

    #[test]
    fn a_window_comes_back_on_its_own_screen() {
        // As Windows counts them: the second one has 1920 dots as well, at 150 %, and begins where the first one ends.
        let first = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.)));
        let second = Bounds::new(point(px(1280.), px(0.)), size(px(1280.), px(720.)));
        let both: [Rc<dyn PlatformDisplay>; 2] =
            [Rc::new(Screen(1, first)), Rc::new(Screen(2, second))];
        let at = |x, screen: Option<u64>| Spot {
            x,
            y: 40.,
            width: 900.,
            height: 600.,
            is_maximized: false,
            screen: screen.map(|id| Uuid::from_u128(id.into())),
        };
        let found = |spot: Spot, all| screen(&spot, all).map(u64::from);
        // Both have this place.
        assert_eq!(found(at(1000., Some(1)), &both), Some(1));
        assert_eq!(found(at(1300., Some(2)), &both), Some(2));
        // Nobody has noted which one it was.
        assert_eq!(found(at(1300., None), &both), Some(1));
        // The second one is unplugged.
        assert_eq!(found(at(1300., Some(2)), &both[..1]), Some(1));
        assert_eq!(found(at(1600., Some(2)), &both[..1]), None);
    }
}
