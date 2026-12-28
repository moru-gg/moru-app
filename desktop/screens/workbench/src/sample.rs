//! A pack and a map as the design shows them, in every state, and what the buttons do to them.

mod done;
mod lists;
mod review;
mod start;
mod work;

use std::sync::Arc;

use gpui::{App, AppContext as _, Entity, SharedString};
use moru_accounts::data::{Source as Accounts, Step};
use moru_frame::Desk;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use self::done::output;
#[cfg(test)]
pub use self::lists::Held;
#[cfg(feature = "shots")]
pub use self::review::all_looks;
pub use self::{lists::all_jobs, review::Lines};
use crate::{
    data::{
        Act, Check, Done, Job, Letters, MapWay, Output, Source, Stage, Start, Status, Work,
        look::Look,
        review::{Picture, Review, RowId},
    },
    terms,
};

/// The states of one step: the first is whole, the others say only what is different.
struct States {
    first: Map<String, Value>,
    all: Map<String, Value>,
}

impl States {
    fn read(json: &str) -> Self {
        let all: Map<String, Value> = serde_json::from_str(json).expect("the sample data fits");
        let first = all.values().next().and_then(Value::as_object);
        Self {
            first: first.cloned().expect("there is a first state"),
            all,
        }
    }

    fn get<T: DeserializeOwned>(&self, name: &str) -> T {
        let mut state = self.first.clone();
        let own = self.all.get(name).and_then(Value::as_object);
        let own = own.unwrap_or_else(|| panic!("there is no state {name}"));
        state.extend(own.clone());
        serde_json::from_value(Value::Object(state))
            .unwrap_or_else(|error| panic!("{name} doesn't fit: {error}"))
    }
}

pub struct Sample {
    stage: Stage,
    lines: Lines,
    output: Arc<Output>,
    past: Arc<[Job]>,
    /// How far somebody has come who signs in to ChatGPT.
    pub signs_in: Option<Step>,
    /// What things are to be called, which is behind a desk of its own.
    pub glossary: terms::sample::Sample,
    #[cfg(test)]
    held: Option<Held>,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            stage: state("start"),
            lines: Lines::of("pack"),
            output: output(),
            past: all_jobs(),
            signs_in: None,
            glossary: terms::sample::Sample::default(),
            #[cfg(test)]
            held: None,
        }
    }
}

/// Which AIs there are to connect, and how far that has come.
pub fn accounts(signs_in: Option<Step>, cx: &mut App) -> Entity<Desk<dyn Accounts>> {
    let mut accounts = moru_accounts::sample::Sample::default();
    if let Some(step) = signs_in {
        accounts.connecting("chatgpt", step)
    }
    cx.new(|_| Desk::new(Box::new(accounts) as _))
}

/// The screen itself, for a test of what stands on it.
#[cfg(test)]
pub fn screen(
    desk: Entity<Desk<dyn Source>>,
    window: &mut gpui::Window,
    cx: &mut App,
) -> Entity<crate::Workbench> {
    let accounts = accounts(None, cx);
    let shell = gpui::WeakEntity::new_invalid();
    cx.new(|cx| crate::Workbench::new(desk, accounts, shell, "pack".into(), window, cx))
}

/// A state by its name in the design.
pub(crate) fn state(name: &str) -> Stage {
    let step = name.split('-').next().unwrap_or(name);
    match step {
        "check" | "start"
            if matches!(name, "start-file" | "start-file-comes") || step == "check" =>
        {
            let states = States::read(include_str!("../fixtures/check.json"));
            Stage::Check(Arc::new(states.get::<Check>(name)))
        }
        "start" => {
            let states = States::read(include_str!("../fixtures/start.json"));
            Stage::Start(Arc::new(states.get::<Start>(name)))
        }
        "work" => {
            let states = States::read(include_str!("../fixtures/work.json"));
            Stage::Work(Arc::new(states.get::<Work>(name)))
        }
        "done" => {
            let states = States::read(include_str!("../fixtures/done.json"));
            Stage::Done(Arc::new(states.get::<Done>(name)))
        }
        _ => panic!("there is no step {step}"),
    }
}

impl Sample {
    pub fn show(&mut self, name: &str) {
        self.stage = state(name);
    }

    /// The lines as they are once something was done with them.
    pub fn review(&mut self) -> &mut Review {
        self.lines.now()
    }

    /// Another state of the same pack.
    fn turn(&mut self, name: &str) {
        let pack = self.stage.pack().clone();
        self.stage = state(name);
        match &mut self.stage {
            Stage::Check(check) => Arc::make_mut(check).pack = pack,
            Stage::Start(start) => Arc::make_mut(start).pack = pack,
            Stage::Work(work) => Arc::make_mut(work).pack = pack,
            Stage::Done(done) => Arc::make_mut(done).pack = pack,
        }
    }

    fn open(&mut self, id: &str) -> Option<SharedString> {
        let job = self.past.iter().find(|job| job.id == *id)?;
        let (status, pack, way) = (job.status, job.pack.clone(), job.way);
        self.stage = state(match (status, way) {
            (Status::Done, Some(MapWay::Pack)) => "done-map-pack",
            (Status::Done, Some(MapWay::Overwrite | MapWay::Both)) => "done-map",
            (Status::Done, None) => "done",
            (Status::Waiting, _) => "work-limit",
            (Status::Paused, _) => "work-paused",
            _ => "work",
        });
        match &mut self.stage {
            Stage::Work(work) => Arc::make_mut(work).pack = pack,
            Stage::Done(done) => Arc::make_mut(done).pack = pack,
            _ => {}
        }
        None
    }

    /// A finished translation with some of the lines the design shows.
    pub fn go_over(&mut self, lines: &str) {
        self.stage = state(match lines {
            "map" | "states" | "scenes" => "done-map",
            _ => "done",
        });
        self.lines = Lines::of(lines);
    }

    /// The same with as many lines as a large pack has.
    pub fn go_over_many(&mut self, count: usize) {
        self.go_over("pack");
        self.lines = Lines::many(count);
    }
}

impl Source for Sample {
    fn stage(&self, _: &str) -> Stage {
        #[cfg(test)]
        if let Some(stage) = self
            .held
            .as_ref()
            .and_then(|held| held.stage.borrow().clone())
        {
            return stage;
        }
        self.stage.clone()
    }

    fn past(&self) -> Arc<[Job]> {
        #[cfg(test)]
        if let Some(held) = &self.held {
            return held.past.borrow().clone();
        }
        self.past.clone()
    }

    fn knows_past(&self) -> bool {
        true
    }

    fn language(&self) -> SharedString {
        "ko_kr".into()
    }

    fn review(&self, _: &str) -> Option<Arc<Review>> {
        Some(self.lines.review())
    }

    fn look(&self, _: &str, row: &RowId, letters: Letters) -> Look {
        self.lines.look(row, letters)
    }

    fn picture(&self, _: &str, picture: &str) -> Picture {
        self.lines.picture(picture)
    }

    fn output(&self, _: &str) -> Arc<Output> {
        self.output.clone()
    }

    fn act(&mut self, _: &str, act: Act) -> Option<SharedString> {
        #[cfg(test)]
        if self.notes(&act) {
            return None;
        }
        match act {
            Act::Save(_)
            | Act::Prepare(_)
            | Act::Apply(_)
            | Act::DropDraft
            | Act::StopRetranslating
            | Act::UndoBatch(_)
            | Act::AskPrice(_)
            | Act::ReadAgain
            | Act::Look(..)
            | Act::FillFont(..)
            | Act::Picture(_) => {
                self.lines.act(act);
                return None;
            }
            Act::Open(id) | Act::Read(id) => return self.open(&id),
            Act::List => return None,
            Act::Detach(id) => return self.take_out(&id),
            Act::SaveLog => return Some("번역 기록을 저장했어요".into()),
            Act::SaveFiles { .. } => {
                self.files().saves += 1;
                return Some("문서 폴더에 내보냈어요".into());
            }
            Act::Delete(id) => {
                let left = self.past.iter().filter(|job| job.id != id).cloned();
                self.past = left.collect();
                return None;
            }
            _ => {}
        }
        match self.stage {
            Stage::Check(_) => self.act_on_check(act),
            Stage::Start(_) => self.act_on_start(act),
            Stage::Work(_) => self.act_on_work(act),
            Stage::Done(_) => self.act_on_done(act),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_can_be_shown() {
        for states in [
            include_str!("../fixtures/check.json"),
            include_str!("../fixtures/start.json"),
            include_str!("../fixtures/work.json"),
            include_str!("../fixtures/done.json"),
        ] {
            for name in States::read(states).all.keys() {
                state(name);
            }
        }
    }
}
