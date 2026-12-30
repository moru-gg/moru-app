//! A place that follows a goal which may change at any time, as a row of covers does while one is chosen after another.
//! It keeps its speed when the goal changes, so holding a key down is one movement and not many.

use std::time::{Duration, Instant};

use gpui::{App, SpringConfig, SpringState, Window};

/// Comes to rest without swinging; after a quarter of a second it is as good as there.
const PULL: SpringConfig = SpringConfig::new(576., 48., 1.);
/// What is closer than this, and slower than ten times it a second, has arrived.
const THERE: f32 = 0.25;
/// After a pause between two frames it goes on from where it was, not from where it would have been.
const LONGEST: Duration = Duration::from_millis(40);

#[derive(Clone, Debug, Default)]
pub struct Glide {
    now: SpringState,
    goal: f32,
    drawn: Option<Instant>,
}

impl Glide {
    pub fn goal(&self) -> f32 {
        self.goal
    }

    pub fn go(&mut self, goal: f32) {
        self.goal = goal;
    }

    /// Is there at once.
    pub fn jump(&mut self, goal: f32) {
        *self = Self {
            goal,
            now: SpringState {
                position: goal,
                velocity: 0.,
            },
            drawn: None,
        };
    }

    /// The place for this frame; asks for another frame while there is a way to go.
    pub fn frame(&mut self, window: &Window, cx: &App) -> f32 {
        if cx.reduce_motion() {
            self.jump(self.goal);
        }
        if self.step(cx.background_executor().now()) {
            window.request_animation_frame();
        }
        self.now.position
    }

    /// Goes on to `time`; false once it has arrived.
    fn step(&mut self, time: Instant) -> bool {
        let since = self
            .drawn
            .map_or(Duration::ZERO, |drawn| time.duration_since(drawn));
        self.now = PULL.step(self.now, self.goal, since.min(LONGEST).as_secs_f32());
        let there =
            (self.now.position - self.goal).abs() < THERE && self.now.velocity.abs() < THERE * 10.;
        if there {
            self.jump(self.goal);
        } else {
            self.drawn = Some(time);
        }
        !there
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where it is in every frame of a 120 Hz screen until it has arrived.
    fn way(glide: &mut Glide, mut time: Instant) -> Vec<f32> {
        let mut way = Vec::new();
        while glide.step(time) {
            way.push(glide.now.position);
            time += Duration::from_micros(8_333);
        }
        way
    }

    #[test]
    fn it_arrives_soon_and_never_goes_too_far() {
        let mut glide = Glide::default();
        glide.go(200.);
        let way = way(&mut glide, Instant::now());
        assert!(way.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(way.iter().all(|place| *place <= 200.));
        // After a quarter of a second the rest can't be seen.
        assert!(way[30] > 196., "{}", way[30]);
        assert!(way.len() <= 54, "{} frames", way.len());
        assert_eq!(glide.now.position, 200.);
    }

    #[test]
    fn a_new_goal_doesnt_change_its_speed_at_once() {
        let mut glide = Glide::default();
        let mut time = Instant::now();
        let mut steps = Vec::new();
        let mut before = 0.;
        // A key held down: the next cover thirty times a second.
        for frame in 0..60 {
            if frame % 4 == 0 {
                glide.go(glide.goal() + 188.);
            }
            glide.step(time);
            steps.push(glide.now.position - before);
            before = glide.now.position;
            time += Duration::from_micros(8_333);
        }
        // Once it is under way, no frame moves it much further than the one before.
        let steady = &steps[24..];
        let (least, most) = (
            steady.iter().copied().fold(f32::MAX, f32::min),
            steady.iter().copied().fold(0., f32::max),
        );
        assert!(most / least < 1.35, "from {least} to {most}");
    }

    #[test]
    fn a_long_pause_doesnt_throw_it() {
        let mut glide = Glide::default();
        let began = Instant::now();
        glide.go(200.);
        glide.step(began);
        glide.step(began + Duration::from_secs(5));
        assert!(glide.now.position < 200.);
    }
}
