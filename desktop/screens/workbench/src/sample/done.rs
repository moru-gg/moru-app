//! What the buttons do to a finished translation, and its files.

use std::sync::Arc;

use gpui::SharedString;

use super::Sample;
use crate::data::{Act, Behind, IfChanged, Output, Stage};

/// The files of a pack.
pub(super) fn output() -> Arc<Output> {
    let output = serde_json::from_str(include_str!("../../fixtures/output.json"));
    Arc::new(output.expect("the sample data fits"))
}

impl Sample {
    /// The files as they are once something was done with them.
    pub fn files(&mut self) -> &mut Output {
        Arc::make_mut(&mut self.output)
    }

    /// Somebody has played there since, so it asks how much of that goes.
    fn undo(&mut self, how: IfChanged) {
        self.turn(match how {
            IfChanged::Ask => "done-map-undo",
            IfChanged::Keep => "done-map-back",
            IfChanged::Lose => "done-map-restored",
        });
    }

    pub(super) fn act_on_done(&mut self, act: Act) -> Option<SharedString> {
        let Stage::Done(done) = &mut self.stage else {
            return None;
        };
        let done = Arc::make_mut(done);
        if let Some(map) = &mut done.map {
            match act {
                Act::Undo(how) => {
                    self.undo(how);
                    return None;
                }
                Act::KeepIn => {
                    map.undoing = None;
                    return None;
                }
                Act::PutIn { .. } => {
                    self.turn("done-map");
                    return None;
                }
                Act::TranslateWay(_) => {
                    self.turn("start-map-more");
                    return None;
                }
                Act::SaveMap(..) => return Some("번역한 줄로 리소스팩을 따로 저장했어요".into()),
                _ => {}
            }
        }
        match act {
            Act::PutIn { .. } | Act::FindFolder | Act::SkipSharing => self.turn("done"),
            Act::TakeOut => self.turn("done-taken-out"),
            Act::SendFixes => done.behind = Behind::default(),
            Act::RetryLeft => self.turn("done-retrying"),
            Act::ReviewAll => self.turn("work-review"),
            Act::ReadPictures => self.turn("work-pictures"),
            Act::Share | Act::ShareWith(_) => self.turn("done-shared"),
            Act::Name(name) => {
                done.named = true;
                Arc::make_mut(&mut done.pack).name = name;
            }
            Act::AlwaysShare(on) => done.always_shares = on,
            Act::JoinSite => done.joins = true,
            Act::StopJoining => done.joins = false,
            Act::LeaveSite => done.account = None,
            _ => {}
        }
        None
    }
}
