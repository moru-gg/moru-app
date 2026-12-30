//! The translations of somebody who has made quite a few.

use std::sync::Arc;
#[cfg(test)]
use std::{cell::RefCell, rc::Rc};

use gpui::SharedString;
use serde::Deserialize;

use super::Sample;
#[cfg(test)]
use crate::data::{Act, Stage};
use crate::data::{Job, Status};

#[derive(Deserialize)]
struct All {
    now: Vec<Job>,
    need: Vec<Job>,
    past: Vec<Job>,
}

fn read() -> All {
    serde_json::from_str(include_str!("../../fixtures/jobs.json")).expect("the sample data fits")
}

/// Two that are under way, and all before them.
pub fn all_jobs() -> Arc<[Job]> {
    let All { now, past, .. } = read();
    now.into_iter().chain(past).collect()
}

/// What a test has in its hands: which translations there are, what was asked for, and how the one stands that is open.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Held {
    pub past: Rc<RefCell<Arc<[Job]>>>,
    pub asked: Rc<RefCell<Vec<Act>>>,
    pub stage: Rc<RefCell<Option<Stage>>>,
}

#[cfg(test)]
impl Sample {
    /// From now on nothing happens but what the test does.
    pub fn hold(&mut self, held: &Held) {
        self.held = Some(held.clone());
    }

    /// Whether it was only noted.
    pub(super) fn notes(&self, act: &Act) -> bool {
        // Every list asks for that by itself.
        if let Some(held) = self.held.as_ref().filter(|_| *act != Act::List) {
            held.asked.borrow_mut().push(act.clone());
        }
        self.held.is_some()
    }
}

impl Sample {
    /// Each of those under way waits for something.
    pub fn need(&mut self) {
        let All { need, past, .. } = read();
        self.past = need.into_iter().chain(past).collect();
    }

    /// Nothing is under way.
    pub fn rest(&mut self) {
        self.past = read().past.into();
    }

    /// Nobody has translated anything yet.
    pub fn forget(&mut self) {
        self.past = Arc::default();
    }

    fn change(&mut self, id: &str, change: impl FnOnce(&mut Job)) {
        let mut jobs = self.past.to_vec();
        if let Some(job) = jobs.iter_mut().find(|job| job.id == *id) {
            change(job);
        }
        self.past = jobs.into();
    }

    /// The last one that is through, which isn't in the game any more, with so many lines that somebody wrote.
    pub fn takes_last_out(&mut self, by_hand: usize) {
        if let Some(id) = self.last_done() {
            self.change(&id, |job| {
                (job.applied, job.shared) = (false, false);
                job.headway.get_or_insert_default().by_hand = by_hand;
            });
        }
    }

    pub fn last_done(&self) -> Option<SharedString> {
        let mut done = self.past.iter().filter(|job| job.status == Status::Done);
        done.next().map(|job| job.id.clone())
    }

    pub(super) fn take_out(&mut self, id: &str) -> Option<SharedString> {
        self.change(id, |job| job.applied = false);
        Some("번역을 게임에서 뺐어요".into())
    }
}
