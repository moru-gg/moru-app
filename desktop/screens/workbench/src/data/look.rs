//! How a line stands in the game: on a sign, in a book, in the chat. Lengths are the game's own pixels.

use std::sync::Arc;

use gpui::SharedString;
use serde::Deserialize;

use super::review::RowId;

/// How it stands with the look of a line.
#[derive(Clone, Debug, Default)]
pub enum Look {
    #[default]
    Loading,
    Ready {
        found: Arc<Found>,
        /// It is asked for anew, as something is being typed.
        refreshing: bool,
    },
    /// Nothing in the map shows it.
    Gone,
    Failed(SharedString),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Found {
    pub places: Vec<Place>,
    /// How many there are; `places` has the first of them.
    pub count: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Place {
    pub dimension: Option<SharedString>,
    pub at: Option<[i32; 3]>,
    pub file: Option<SharedString>,
    pub line: Option<u32>,
    /// The lines that stand here; a piece of text says by its number which one it is of.
    pub rows: Vec<RowId>,
    pub before: Shape,
    pub after: Option<Shape>,
    /// Lines the map can't take, and why.
    pub refused: Vec<Refused>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Refused {
    pub row: usize,
    pub why: SharedString,
}

/// Something the game puts in while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    Score,
    Selector,
    Nbt,
    Key,
    Argument,
    Translation,
    Object,
}

/// Text in one style.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub text: SharedString,
    /// `#ffffff`
    pub color: SharedString,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub strikethrough: bool,
    pub obfuscated: bool,
    /// A font of the map's own.
    pub font: Option<SharedString>,
    pub x: Option<f32>,
    pub width: Option<f32>,
    pub row: Option<usize>,
    pub value: Option<Value>,
    /// The letters its font doesn't have: the game draws a box for each.
    pub missing: SharedString,
    /// The font draws a picture for each of its letters, or may do so.
    pub pictures: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(rename = "spans")]
    pub pieces: Vec<Piece>,
    pub width: Option<f32>,
    /// What has no room any more.
    pub cut: Vec<Piece>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    Entity,
    Container,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Text,
    Boolean,
    SingleOption,
    NumberRange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    Task,
    Goal,
    Challenge,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Body {
    pub item: Option<SharedString>,
    pub width: f32,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub of: Input,
    pub width: f32,
    pub label: Option<Line>,
    #[serde(default)]
    pub options: Vec<Line>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Button {
    pub width: f32,
    pub label: Line,
}

/// What it stands on.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    Sign {
        wood: Option<SharedString>,
        hanging: bool,
        wall: bool,
        back: bool,
        glowing: bool,
        outline: Option<SharedString>,
        width: f32,
        line_height: f32,
        lines: Vec<Line>,
    },
    Book {
        signed: bool,
        title: Option<Line>,
        author: Option<Line>,
        generation: u8,
        page: Option<usize>,
        pages: usize,
        width: f32,
        line_height: f32,
        lines: Vec<Line>,
        #[serde(default)]
        over: Vec<Line>,
    },
    Item {
        id: Option<SharedString>,
        name: Option<Line>,
        lore: Vec<Line>,
        line_height: f32,
    },
    Display {
        width: f32,
        line_height: f32,
        align: Align,
        background: Option<SharedString>,
        opacity: f32,
        shadow: bool,
        lines: Vec<Line>,
    },
    Name {
        of: Named,
        id: Option<SharedString>,
        line: Line,
    },
    Chat {
        width: f32,
        line_height: f32,
        lines: Vec<Line>,
    },
    Title {
        title: Option<Line>,
        subtitle: Option<Line>,
    },
    ActionBar {
        line: Line,
    },
    BossBar {
        line: Line,
        color: SharedString,
        overlay: SharedString,
    },
    Sidebar {
        title: Option<Line>,
        entries: Vec<(Line, Option<Line>)>,
        width: Option<f32>,
        line_height: f32,
    },
    Dialog {
        title: Option<Line>,
        body: Vec<Body>,
        inputs: Vec<Entry>,
        buttons: Vec<Button>,
        columns: usize,
        exit: Option<Button>,
    },
    Advancement {
        frame: Goal,
        icon: Option<SharedString>,
        title: Vec<Line>,
        description: Vec<Line>,
        width: f32,
        description_width: f32,
    },
    Tooltip {
        width: f32,
        line_height: f32,
        lines: Vec<Line>,
    },
    Text {
        lines: Vec<Line>,
    },
}

impl Default for Shape {
    fn default() -> Self {
        Self::Text { lines: Vec::new() }
    }
}
