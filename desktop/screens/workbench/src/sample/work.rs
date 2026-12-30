//! What the buttons do to a translation at work.

use std::sync::Arc;

use gpui::SharedString;

use super::Sample;
use crate::data::{Act, Stage, Trouble};

#[cfg(feature = "shots")]
impl Sample {
    pub(crate) fn map_before_lines(&mut self, part: crate::data::Part) {
        use crate::data::{Progress, Span, Status};

        self.show("work-map-open");
        let Stage::Work(work) = &mut self.stage else {
            unreachable!()
        };
        let work = Arc::make_mut(work);
        work.status = Status::Running;
        work.at = Some(part);
        work.progress = (part == crate::data::Part::Terms).then_some(0.11);
        work.minutes_left = Some(Span(4., 4.));
        work.since = None;
        work.spent = 0.;
        work.game = None;
        work.waiting = None;
        if let Some(map) = &mut work.map {
            map.is_open = false;
        }
        let mut following = false;
        for step in &mut work.parts {
            step.state = if step.part == part {
                following = true;
                Progress::Doing
            } else if following {
                Progress::Todo
            } else {
                Progress::Done
            };
        }
    }
}

impl Sample {
    pub(super) fn act_on_work(&mut self, act: Act) -> Option<SharedString> {
        let Stage::Work(work) = &mut self.stage else {
            return None;
        };
        let work = Arc::make_mut(work);
        match act {
            Act::Pause => self.turn("work-paused"),
            Act::Stop => self.turn("work-stopped"),
            Act::Fix if work.need.as_ref().map(|need| need.what) == Some(Trouble::SignIn) => {
                self.turn("work-login-waiting")
            }
            Act::Resume | Act::ResumeWith(_) | Act::Fix => self.turn("work"),
            Act::SaveMap(..) => self.turn("done-map-copy"),
            Act::CancelSignIn => self.turn("work-login"),
            Act::SetAtOnce(number) => work.at_once = number,
            _ => {}
        }
        None
    }
}
