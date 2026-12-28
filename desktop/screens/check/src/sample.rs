//! The design's own check, and what its buttons do to it.

use std::sync::Arc;

use gpui::SharedString;

use crate::data::{Act, Check, LineState, Source, Stage};

pub struct Sample {
    check: Arc<Check>,
}

impl Default for Sample {
    fn default() -> Self {
        let mut check: Check = serde_json::from_str(include_str!("../fixtures/check.json"))
            .expect("the sample data fits");
        check.result = serde_json::from_str(include_str!("../fixtures/checked.json"))
            .expect("the sample data fits");
        Self {
            check: Arc::new(check),
        }
    }
}

impl Sample {
    pub fn check_mut(&mut self) -> &mut Check {
        Arc::make_mut(&mut self.check)
    }
}

impl Source for Sample {
    fn check(&self) -> Arc<Check> {
        self.check.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        let check = Arc::make_mut(&mut self.check);
        let line = |check: &mut Check, id: &SharedString, state: LineState| {
            let line = check
                .screens
                .iter_mut()
                .flat_map(|screen| &mut screen.lines)
                .find(|line| line.id == *id)?;
            line.state = state;
            Some(line.number)
        };
        match act {
            Act::Start => {
                check.stage = Stage::Running;
                None
            }
            Act::StartLater => Some("지금 실행 중인 게임이 끝나면 화면 검수를 시작해요".into()),
            Act::Pause => {
                check.paused = !check.paused;
                None
            }
            Act::Stop => {
                check.stage = Stage::Done;
                None
            }
            Act::Revert(id) => {
                let number = line(check, &id, LineState::Reverted)?;
                check.fixed = check.fixed.saturating_sub(1);
                Some(format!("#{number} 되돌렸어요").into())
            }
            Act::Apply(id) => {
                let number = line(check, &id, LineState::Fixed)?;
                check.fixed += 1;
                Some(format!("#{number} 반영했어요").into())
            }
            Act::Flip(id) => {
                let change = check
                    .result
                    .changes
                    .iter_mut()
                    .find(|change| change.id == id)?;
                change.reverted = !change.reverted;
                None
            }
            Act::RevertAll => {
                check
                    .result
                    .changes
                    .iter_mut()
                    .for_each(|change| change.reverted = true);
                Some("모든 수정을 되돌렸어요".into())
            }
        }
    }
}
