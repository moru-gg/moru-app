//! The glossary of somebody who has translated a few packs.

use std::sync::Arc;

use gpui::SharedString;

use super::data::{Act, Source, Term, Terms};

pub struct Sample(Option<Arc<Terms>>);

impl Default for Sample {
    fn default() -> Self {
        let terms = serde_json::from_str(include_str!("../../fixtures/terms.json"));
        Self(Some(Arc::new(terms.expect("the sample data fits"))))
    }
}

impl Sample {
    /// Nobody has written anything yet.
    pub fn clear(&mut self) {
        if let Some(terms) = &mut self.0 {
            Arc::make_mut(terms).list.clear();
        }
    }
}

impl Source for Sample {
    fn terms(&self) -> Option<Arc<Terms>> {
        self.0.clone()
    }

    fn is_unreadable(&self) -> bool {
        false
    }

    fn is_saving(&self) -> bool {
        false
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        if act == Act::Come {
            return None;
        }
        let list = &mut Arc::make_mut(self.0.as_mut()?).list;
        let find = |list: &[Term], term: &Term| list.iter().position(|known| known.is_same(term));
        match act {
            Act::Come => {}
            Act::Set(term, was) => {
                let at = was.and_then(|was| find(list, &was));
                match at {
                    Some(at) => list[at] = term,
                    None => list.insert(0, term),
                }
                return Some("저장했어요".into());
            }
            Act::Drop(term) => {
                let at = find(list, &term)?;
                list.remove(at);
            }
        }
        None
    }
}
