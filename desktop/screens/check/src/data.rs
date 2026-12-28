//! Looking over a game's screens: before it begins, while it runs, and what came of it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::Both;
use serde::Deserialize;

/// What the check's page wants to know, and what can be asked for on it.
pub trait Source: 'static {
    fn check(&self) -> Arc<Check>;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    Before,
    /// Another game is running and there is no memory for both.
    Queued,
    #[default]
    Running,
    Done,
}

/// How a line was found to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Ok,
    Warn,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineState {
    Fixed,
    /// A person should look.
    Doubt,
    Ok,
    /// The correction was taken back.
    Reverted,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Line {
    pub id: SharedString,
    pub number: u32,
    /// Where it is in the picture: left, top, width and height in percent.
    pub place: [f32; 4],
    pub key: SharedString,
    pub mod_name: SharedString,
    pub finding: Both,
    #[serde(rename = "mood")]
    pub look: Look,
    pub state: LineState,
    pub before: SharedString,
    pub after: SharedString,
    pub reason: Both,
    /// The colours of the place it stands in, `#rrggbb`, for showing the corrected line there.
    pub ground: SharedString,
    pub ink: SharedString,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Screen {
    pub id: SharedString,
    pub number: SharedString,
    pub title: Both,
    pub kind: Both,
    pub picture: SharedString,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Check {
    #[serde(skip)]
    pub stage: Stage,
    #[serde(skip)]
    pub paused: bool,
    pub pack: SharedString,
    pub version: SharedString,
    pub loader: SharedString,
    pub mods: usize,
    pub icon: SharedString,
    pub done: u32,
    pub total: u32,
    pub checked: u32,
    pub fixed: u32,
    pub doubtful: u32,
    pub elapsed: Both,
    pub cost: Both,
    pub screens: Vec<Screen>,
    #[serde(skip)]
    pub result: Checked,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Checked {
    pub screens: u32,
    pub checked: u32,
    pub fixed: u32,
    pub kept: u32,
    pub doubtful: u32,
    pub elapsed: Both,
    pub cost: Both,
    pub findings: Vec<Finding>,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Finding {
    pub label: Both,
    pub count: u32,
    #[serde(rename = "mood")]
    pub look: Look,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Change {
    pub id: SharedString,
    pub screen: SharedString,
    pub finding: Both,
    #[serde(rename = "mood")]
    pub look: Look,
    pub before: SharedString,
    pub after: SharedString,
    pub key: SharedString,
    pub mod_name: SharedString,
    #[serde(default)]
    pub reverted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Start,
    /// When the game that is running ends.
    StartLater,
    Pause,
    Stop,
    /// Takes the correction of a line back, or makes it.
    Revert(SharedString),
    Apply(SharedString),
    /// The same in the list of all changes.
    Flip(SharedString),
    RevertAll,
}
