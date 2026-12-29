use std::sync::Arc;

use gpui::SharedString;
use moru_frame::Both;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Translate,
    Terms,
    Pictures,
    Review,
    Merge,
}

impl Role {
    pub const ALL: [Self; 5] = [
        Self::Translate,
        Self::Terms,
        Self::Pictures,
        Self::Review,
        Self::Merge,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Translate => "translate",
            Self::Terms => "terms",
            Self::Pictures => "pictures",
            Self::Review => "review",
            Self::Merge => "merge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billing {
    Plan,
    Usage,
    Local,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: SharedString,
    pub name: SharedString,
    pub ai: SharedString,
    pub billing: Billing,
    pub connected: bool,
    pub sees: bool,
    pub efforts: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assignment {
    pub role: Role,
    pub named: Option<SharedString>,
    /// The model this role would use if its own choice were cleared.
    pub default: Option<SharedString>,
    pub missing: bool,
    pub effort: Option<SharedString>,
    pub fallbacks: Vec<SharedString>,
}

impl Assignment {
    pub fn model(&self) -> Option<&SharedString> {
        self.named.as_ref().or(self.default.as_ref())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advanced {
    pub roles: Arc<[Assignment]>,
    pub models: Arc<[Model]>,
    pub loading: bool,
    pub saving: bool,
    pub problem: Option<Both>,
    pub cause: Option<SharedString>,
    pub tuning: Tuning,
}

impl Advanced {
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|model| *model.id == *id)
    }

    pub fn changed_roles(&self) -> bool {
        self.roles
            .iter()
            .any(|role| role.named.is_some() || role.effort.is_some() || !role.fallbacks.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    pub concurrent: Option<usize>,
    pub lines: usize,
    pub characters: usize,
    pub repairs: usize,
    pub names_first: bool,
    pub memory: bool,
    pub terms_first: bool,
    pub term_questions: bool,
    pub reuse: bool,
    pub compact: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            concurrent: None,
            lines: 30,
            characters: 8_000,
            repairs: 2,
            names_first: true,
            memory: true,
            terms_first: true,
            term_questions: true,
            reuse: true,
            compact: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tune {
    Concurrent(Option<usize>),
    Lines(usize),
    Characters(usize),
    Repairs(usize),
    NamesFirst(bool),
    Memory(bool),
    TermsFirst(bool),
    TermQuestions(bool),
    Reuse(bool),
    Compact(bool),
}

impl Tuning {
    pub fn change(&mut self, change: Tune) {
        match change {
            Tune::Concurrent(value) => self.concurrent = value,
            Tune::Lines(value) => self.lines = value,
            Tune::Characters(value) => self.characters = value,
            Tune::Repairs(value) => self.repairs = value,
            Tune::NamesFirst(value) => self.names_first = value,
            Tune::Memory(value) => self.memory = value,
            Tune::TermsFirst(value) => self.terms_first = value,
            Tune::TermQuestions(value) => self.term_questions = value,
            Tune::Reuse(value) => self.reuse = value,
            Tune::Compact(value) => self.compact = value,
        }
    }
}
