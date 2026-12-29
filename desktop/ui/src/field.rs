//! A field to type a line into, `.c-input`.
//!
//! Korean is typed by composing: the input method hands over a syllable again and again while it grows (`ㅇ`, `아`,
//! `안`) and then once for good. What is being composed is part of the words from the first moment, so a list that is
//! filtered by them follows every stroke, and it stays if the field is left in the middle of a syllable.

use std::{borrow::Cow, ops::Range, sync::Arc, time::Duration};

use gpui::{
    App, Bounds, ClipboardItem, ClipboardKind, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, InspectorElementId, InteractiveElement, IntoElement, KeyBinding, LayoutId,
    Length, LineLayout, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement, Style, Styled, Subscription,
    Task, TextRun, UTF16Selection, Window, accesskit::Role, actions, div, fill, point,
    prelude::FluentBuilder, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    button::icon_button,
    color::{Colors, clear},
    icon::{Icon, icon},
    native,
    text::{Baseline, Type, font_of, line_height, text},
    touch::in_sight,
};

mod tall;

use tall::{FieldRows, Tall};

actions!(
    field,
    [
        Left,
        Right,
        WordLeft,
        WordRight,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Submit,
        Leave,
        Return,
        Break,
        Up,
        Down,
        SelectUp,
        SelectDown,
    ]
);

const CONTEXT: &str = "Field";
/// A field of several lines, which is a field all the same.
const TALL: &str = "Field Tall";

pub(crate) fn init(cx: &mut App) {
    let on = Some(CONTEXT);
    // A word is jumped over with the option key on a Mac, with control elsewhere.
    macro_rules! word {
        ($key:literal) => {
            if cfg!(target_os = "macos") {
                concat!("alt-", $key)
            } else {
                concat!("ctrl-", $key)
            }
        };
    }
    macro_rules! main {
        ($key:literal) => {
            if cfg!(target_os = "macos") {
                concat!("cmd-", $key)
            } else {
                concat!("ctrl-", $key)
            }
        };
    }
    cx.bind_keys([
        KeyBinding::new("left", Left, on),
        KeyBinding::new("right", Right, on),
        KeyBinding::new("home", Home, on),
        KeyBinding::new("end", End, on),
        KeyBinding::new("shift-left", SelectLeft, on),
        KeyBinding::new("shift-right", SelectRight, on),
        KeyBinding::new("shift-home", SelectHome, on),
        KeyBinding::new("shift-end", SelectEnd, on),
        KeyBinding::new(word!("left"), WordLeft, on),
        KeyBinding::new(word!("right"), WordRight, on),
        KeyBinding::new(word!("shift-left"), SelectWordLeft, on),
        KeyBinding::new(word!("shift-right"), SelectWordRight, on),
        KeyBinding::new("backspace", Backspace, on),
        KeyBinding::new("shift-backspace", Backspace, on),
        KeyBinding::new("delete", Delete, on),
        KeyBinding::new(word!("backspace"), DeleteWordLeft, on),
        KeyBinding::new(word!("delete"), DeleteWordRight, on),
        KeyBinding::new(main!("a"), SelectAll, on),
        KeyBinding::new(main!("c"), Copy, on),
        KeyBinding::new(main!("x"), Cut, on),
        KeyBinding::new(main!("v"), Paste, on),
        KeyBinding::new(main!("z"), Undo, on),
        KeyBinding::new(main!("shift-z"), Redo, on),
        KeyBinding::new("enter", Submit, on),
        KeyBinding::new("escape", Leave, on),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-left", Home, on),
        KeyBinding::new("cmd-right", End, on),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-y", Redo, on),
        KeyBinding::new("ctrl-insert", Copy, on),
        KeyBinding::new("shift-insert", Paste, on),
        KeyBinding::new("shift-delete", Cut, on),
    ]);
    // Later than the others, as the enter key does something else here.
    let tall = Some("Tall");
    cx.bind_keys([
        KeyBinding::new("enter", Return, tall),
        KeyBinding::new("shift-enter", Break, tall),
        KeyBinding::new(main!("enter"), Submit, tall),
        KeyBinding::new("up", Up, tall),
        KeyBinding::new("down", Down, tall),
        KeyBinding::new("shift-up", SelectUp, tall),
        KeyBinding::new("shift-down", SelectDown, tall),
    ]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    /// The words are others than before, a syllable still being composed included.
    Changed,
    /// Enter, and not the one that ends a syllable.
    Submitted,
}

/// The words and where the caret is, without a window: what the keys and the input method change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Line {
    words: String,
    selected: Range<usize>,
    /// The caret stands at the start of what is selected.
    reversed: bool,
    composing: Option<Range<usize>>,
}

impl Line {
    fn caret(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn put(&mut self, caret: usize) {
        self.selected = caret..caret;
        self.reversed = false;
    }

    fn reach(&mut self, to: usize) {
        let fixed = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = to < fixed;
        self.selected = fixed.min(to)..fixed.max(to);
    }

    /// Replaces what the input method names, or what is being composed, or what is selected.
    fn replace(&mut self, range: Option<Range<usize>>, with: &str) -> Range<usize> {
        let range = range
            .or_else(|| self.composing.take())
            .unwrap_or_else(|| self.selected.clone());
        self.composing = None;
        self.words.replace_range(range.clone(), with);
        let put = range.start..range.start + with.len();
        self.put(put.end);
        put
    }

    fn compose(&mut self, range: Option<Range<usize>>, with: &str, caret: Option<Range<usize>>) {
        let put = self.replace(range, with);
        if let Some(caret) = caret {
            self.selected =
                put.start + from_utf16(with, caret.start)..put.start + from_utf16(with, caret.end);
        }
        self.composing = (!put.is_empty()).then_some(put);
    }

    fn before(&self, at: usize) -> usize {
        self.words[..at]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(ix, _)| ix)
    }

    fn after(&self, at: usize) -> usize {
        self.words[at..]
            .graphemes(true)
            .next()
            .map_or(at, |next| at + next.len())
    }

    fn word_before(&self, at: usize) -> usize {
        self.words[..at]
            .unicode_word_indices()
            .next_back()
            .map_or(0, |(ix, _)| ix)
    }

    fn word_after(&self, at: usize) -> usize {
        self.words[at..]
            .unicode_word_indices()
            .next()
            .map_or(self.words.len(), |(ix, word)| at + ix + word.len())
    }

    /// The word, the space or the sign at this place.
    fn piece_at(&self, at: usize) -> Range<usize> {
        self.words
            .split_word_bound_indices()
            .map(|(ix, piece)| ix..ix + piece.len())
            .find(|piece| at < piece.end)
            .unwrap_or(at..at)
    }
}

/// Where the `offset`th UTF-16 unit is, counted in bytes.
fn from_utf16(words: &str, offset: usize) -> usize {
    let mut units = 0;
    words
        .char_indices()
        .find(|(_, letter)| {
            let here = units >= offset;
            units += letter.len_utf16();
            here
        })
        .map_or(words.len(), |(ix, _)| ix)
}

fn to_utf16(words: &str, at: usize) -> usize {
    words[..at].encode_utf16().count()
}

/// How the line was drawn, for finding places in it.
struct Drawn {
    layout: Arc<LineLayout>,
    words: SharedString,
    /// Where the words begin, scrolled as they are.
    left: Pixels,
    bounds: Bounds<Pixels>,
}

/// What a drag goes on from.
struct Hold {
    piece: Range<usize>,
    by_word: bool,
}

const HISTORY: usize = 100;
const BLINK: Duration = Duration::from_millis(530);

pub struct Field {
    id: ElementId,
    focus: FocusHandle,
    line: Line,
    hint: SharedString,
    search: bool,
    roomy: bool,
    sides: Option<f32>,
    is_bare: bool,
    /// Nobody who looks over the shoulder is to read it.
    secret: bool,
    style: Type,
    height: f32,
    quiet: bool,
    sunk: bool,
    set_in: bool,
    /// Nothing else can be typed.
    only_figures: bool,
    /// Stands behind them.
    unit: Option<SharedString>,
    bad: bool,
    scrolled: Pixels,
    drawn: Option<Drawn>,
    hold: Option<Hold>,
    past: Vec<Line>,
    future: Vec<Line>,
    /// Whether the next letter goes on with what the last one began, so that both are undone together.
    typing: bool,
    lit: bool,
    blink: Option<Task<()>>,
    focused: bool,
    /// Whether the keyboard has just come to it, so that it should be brought into sight.
    arrived: bool,
    tall: Option<Tall>,
    _watch: Vec<Subscription>,
}

impl EventEmitter<FieldEvent> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(
        id: impl Into<ElementId>,
        hint: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let watch = vec![
            cx.on_focus(&focus, window, |field, window, cx| {
                field.arrived |= window.last_input_was_keyboard();
                field.focused = true;
                field.wake(cx);
            }),
            cx.on_blur(&focus, window, |field, window, cx| {
                field.focused = false;
                field.blink = None;
                field.hold = None;
                if field.line.composing.take().is_some() {
                    native::let_go(window);
                }
                cx.notify();
            }),
        ];
        Self {
            id: id.into(),
            focus,
            line: Line::default(),
            hint: hint.into(),
            search: false,
            roomy: false,
            sides: None,
            is_bare: false,
            secret: false,
            style: Type::of(14., 400, 20.),
            height: 34.,
            quiet: false,
            sunk: false,
            set_in: false,
            only_figures: false,
            unit: None,
            bad: false,
            scrolled: px(0.),
            drawn: None,
            hold: None,
            past: Vec::new(),
            future: Vec::new(),
            typing: false,
            lit: true,
            blink: None,
            focused: false,
            arrived: false,
            tall: None,
            _watch: watch,
        }
    }

    /// With a glass at its start and a cross at its end once there is something to take away.
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    /// With as much room at its sides as a box has around what is in it, where it is as wide as the page.
    pub fn roomy(mut self) -> Self {
        self.roomy = true;
        self
    }

    /// For a key or the like: only how long it is can be seen, and it can't be copied from here.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// What a page is there to be asked, such as a name.
    pub fn large(self) -> Self {
        self.high(44.)
    }

    /// Another height than most have, with letters as large as the page's.
    pub fn high(mut self, height: f32) -> Self {
        self.style = Type::BODY;
        self.height = height;
        self
    }

    /// With a softer edge, in a line of tools.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Darker than the plate it stands on.
    pub fn sunk(mut self) -> Self {
        self.sunk = true;
        self
    }

    /// Over the list it searches, on the same plate: with an edge only while the keyboard is in it.
    pub fn set_in(mut self) -> Self {
        self.set_in = true;
        self.roomy()
    }

    /// For a number like any other word.
    pub fn figures(mut self) -> Self {
        self.only_figures = true;
        self
    }

    /// For a number that matters, with what it counts behind it.
    pub fn number(self, unit: impl Into<SharedString>) -> Self {
        let mut field = self.figures();
        field.unit = Some(unit.into());
        field.height = 40.;
        field.style = Type {
            tabular: true,
            ..Type::of(19., 650, 22.)
        };
        field.sunk()
    }

    /// For several lines, and at least this high: enter breaks the line, and with the control key it submits. Escape is
    /// for the screen.
    pub fn tall(mut self, least: f32) -> Self {
        self.tall = Some(Tall::new(least));
        self
    }

    /// Enter submits here too, and breaks the line only with the shift key: for what is mostly one line.
    pub fn sends(mut self, sends: bool) -> Self {
        if let Some(tall) = &mut self.tall {
            tall.sends = sends
        }
        self
    }

    /// In another size than a field's own.
    pub fn lettering(mut self, style: Type) -> Self {
        self.style = style;
        self
    }

    /// For one that gives way to what stands beside it: other room at its sides than usual, and whether it does without the
    /// sign for a search.
    pub fn set_room(&mut self, sides: Option<f32>, is_bare: bool, cx: &mut Context<Self>) {
        if (self.sides, self.is_bare) != (sides, is_bare) {
            (self.sides, self.is_bare) = (sides, is_bare);
            cx.notify();
        }
    }

    pub fn words(&self) -> &str {
        &self.line.words
    }

    pub fn is_composing(&self) -> bool {
        self.line.composing.is_some()
    }

    pub fn set_words(&mut self, words: impl Into<String>, cx: &mut Context<Self>) {
        let words = words.into();
        if self.line.words != words {
            self.line = Line {
                selected: words.len()..words.len(),
                words,
                ..Line::default()
            };
            (self.past, self.future) = (Vec::new(), Vec::new());
            self.changed(cx);
        }
    }

    /// Shows how it begins, where what is in it is longer than the field and is there to be read first.
    pub fn show_start(&mut self, cx: &mut Context<Self>) {
        self.line.put(0);
        cx.notify();
    }

    /// Goes to it with all that is in it, to be written over. It comes into sight wherever it is.
    pub fn take_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.arrived = true;
        self.line.put(0);
        self.walk(|line| line.words.len(), true, window, cx);
    }

    pub fn set_hint(&mut self, hint: impl Into<SharedString>, cx: &mut Context<Self>) {
        let hint = hint.into();
        if self.hint != hint {
            self.hint = hint;
            cx.notify();
        }
    }

    /// Red while what is in it won't do.
    pub fn set_bad(&mut self, bad: bool, cx: &mut Context<Self>) {
        if self.bad != bad {
            self.bad = bad;
            cx.notify();
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.wake(cx);
        cx.emit(FieldEvent::Changed);
    }

    /// Lights the caret and starts its blinking over.
    fn wake(&mut self, cx: &mut Context<Self>) {
        self.lit = true;
        if let Some(tall) = &mut self.tall {
            tall.follow = self.focused
        }
        // One of many, whose words were put there, has no caret to show.
        self.blink = (self.focused && !cx.reduce_motion()).then(|| {
            cx.spawn(async move |field, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let gone = field.update(cx, |field, cx| {
                        field.lit = !field.lit;
                        cx.notify();
                    });
                    if gone.is_err() {
                        break;
                    }
                }
            })
        });
        cx.notify();
    }

    /// Remembers how the line was before a change that `goes_on` with the one before or begins a new one.
    fn remember(&mut self, goes_on: bool) {
        if !(goes_on && self.typing) {
            self.past.push(self.line.clone());
            if self.past.len() > HISTORY {
                self.past.remove(0);
            }
        }
        self.typing = goes_on;
        self.future.clear();
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        if let Some(line) = from.pop() {
            to.push(std::mem::replace(
                &mut self.line,
                Line {
                    composing: None,
                    ..line
                },
            ));
            self.typing = false;
            self.changed(cx);
        }
    }

    fn walk(
        &mut self,
        to: impl FnOnce(&Line) -> usize,
        select: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let to = to(&self.line);
        if select {
            self.line.reach(to)
        } else {
            self.line.put(to)
        }
        self.typing = false;
        if let Some(tall) = &mut self.tall {
            tall.along = None
        }
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    /// To the row above or below.
    fn climb(&mut self, down: bool, select: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(tall) = &self.tall else { return };
        let Some(set) = tall
            .set
            .as_ref()
            .filter(|set| *set.words == *self.line.words)
        else {
            return;
        };
        let (to, along) = set.step(self.line.caret(), down, tall.along);
        self.walk(|_| to, select, window, cx);
        if let Some(tall) = &mut self.tall {
            tall.along = Some(along)
        }
    }

    /// Where the row the caret is in begins or ends; the words themselves where they are one line.
    fn edge(&self, end: bool) -> usize {
        let set = self.tall.as_ref().and_then(|tall| tall.set.as_ref());
        match set.filter(|set| *set.words == *self.line.words) {
            Some(set) => set.edge(self.line.caret(), end),
            None if end => self.line.words.len(),
            None => 0,
        }
    }

    fn erase(&mut self, to: impl FnOnce(&Line) -> usize, window: &Window, cx: &mut Context<Self>) {
        let range = match self.line.selected.is_empty() {
            true => {
                let (at, to) = (self.line.caret(), to(&self.line));
                at.min(to)..at.max(to)
            }
            false => self.line.selected.clone(),
        };
        if !range.is_empty() {
            self.remember(false);
            self.line.replace(Some(range), "");
            window.notify_text_input_changed(&self.focus);
            self.changed(cx);
        }
    }

    /// What there is to see of the words. It is as long as they are, so that every place in one is the same in the other.
    fn seen(&self) -> Cow<'_, str> {
        match self.secret {
            true => "*".repeat(self.line.words.len()).into(),
            false => (&*self.line.words).into(),
        }
    }

    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let selected = &self.line.words[self.line.selected.clone()];
        if selected.is_empty() || self.secret {
            return false;
        }
        cx.write_clipboard(
            ClipboardKind::Standard,
            ClipboardItem::new_string(selected.to_owned()),
        );
        true
    }

    fn paste(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(words) = cx
            .read_clipboard(ClipboardKind::Standard)
            .and_then(|item| item.text())
        {
            // One line: what comes from several stands side by side.
            let words = match self.tall {
                Some(_) => words.replace("\r\n", "\n"),
                None => words
                    .split(['\r', '\n'])
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            };
            self.remember(false);
            self.line.replace(None, &words);
            window.notify_text_input_changed(&self.focus);
            self.changed(cx);
        }
    }

    /// The Enter that ends a syllable is not meant for the screen.
    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.is_composing() {
            cx.emit(FieldEvent::Submitted);
        }
    }

    /// Nor does that one break the line.
    fn break_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing() {
            self.remember(false);
            self.line.replace(None, "\n");
            window.notify_text_input_changed(&self.focus);
            self.changed(cx);
        }
    }

    fn place_at(&self, position: Point<Pixels>) -> usize {
        if let Some(tall) = &self.tall {
            return match &tall.set {
                Some(set) if *set.words == *self.line.words => set.at(position),
                _ => self.line.words.len(),
            };
        }
        match &self.drawn {
            Some(drawn) if *drawn.words == *self.seen() => {
                drawn.layout.closest_index_for_x(position.x - drawn.left)
            }
            _ => self.line.words.len(),
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.place_at(event.position);
        match event.click_count {
            1 if event.modifiers.shift => self.line.reach(at),
            1 => self.line.put(at),
            2 => {
                self.line.selected = self.line.piece_at(at);
                self.line.reversed = false;
            }
            _ => {
                self.line.selected = 0..self.line.words.len();
                self.line.reversed = false;
            }
        }
        self.hold = Some(Hold {
            piece: self.line.selected.clone(),
            by_word: event.click_count == 2,
        });
        self.typing = false;
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hold) = &self.hold else { return };
        let at = self.place_at(event.position);
        if hold.by_word {
            let here = self.line.piece_at(at);
            self.line.reversed = at < hold.piece.start;
            self.line.selected = hold.piece.start.min(here.start)..hold.piece.end.max(here.end);
        } else {
            self.line.reach(at);
        }
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }
}

/// What the input method asks and does. It counts in UTF-16.
impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let words = &self.line.words;
        let range = from_utf16(words, range.start)..from_utf16(words, range.end);
        *actual = Some(to_utf16(words, range.start)..to_utf16(words, range.end));
        Some(words[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let words = &self.line.words;
        let selected = &self.line.selected;
        Some(UTF16Selection {
            range: to_utf16(words, selected.start)..to_utf16(words, selected.end),
            reversed: self.line.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let words = &self.line.words;
        self.line.selected = from_utf16(words, range.start)..from_utf16(words, range.end);
        self.line.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.line.words.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let words = &self.line.words;
        self.line
            .composing
            .as_ref()
            .map(|range| to_utf16(words, range.start)..to_utf16(words, range.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.line.composing = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let figures: String;
        let text = match self.only_figures {
            true => {
                figures = text.chars().filter(char::is_ascii_digit).collect();
                figures.as_str()
            }
            false => text,
        };
        // Some input methods say goodbye with an empty text; a selection doesn't go for that.
        if text.is_empty() && range.is_none() && self.line.composing.is_none() {
            return;
        }
        if self.line.composing.is_none() {
            self.remember(!text.contains(' '));
        }
        let words = &self.line.words;
        let range = range.map(|range| from_utf16(words, range.start)..from_utf16(words, range.end));
        self.line.replace(range, text);
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        caret: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.line.composing.is_none() {
            if text.is_empty() && range.is_none() {
                return;
            }
            self.remember(true);
        }
        let words = &self.line.words;
        let range = range.map(|range| from_utf16(words, range.start)..from_utf16(words, range.end));
        self.line.compose(range, text, caret);
        window.notify_text_input_changed(&self.focus);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(tall) = &self.tall {
            let set = tall.set.as_ref()?;
            let place = |offset| from_utf16(&set.words, offset);
            return Some(set.bounds(place(range.start)..place(range.end)));
        }
        let drawn = self.drawn.as_ref()?;
        let words = &*drawn.words;
        let x = |offset| drawn.left + drawn.layout.x_for_index(from_utf16(words, offset));
        Some(Bounds::from_corners(
            point(x(range.start), drawn.bounds.top()),
            point(x(range.end), drawn.bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(to_utf16(&self.line.words, self.place_at(position)))
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let p = cx.colors();
        let edge = match (self.bad, focused) {
            (true, _) => p.danger,
            (false, true) => p.cream,
            (false, false) if self.set_in => clear(),
            (false, false) if self.quiet => p.line,
            (false, false) => p.line_strong,
        };
        let ground = if self.sunk { p.bg_deep } else { p.surface };
        let faint = p.fg_muted;
        let clear = self.search && !self.line.words.is_empty();
        let arrived = std::mem::take(&mut self.arrived);
        let tall = self.tall.as_ref().map(|tall| tall.least);
        let usual = match self.height > 34. || self.search {
            _ if self.roomy => 17.,
            true => 13.,
            false => 10.,
        };
        let side = self.sides.unwrap_or(usual);
        div()
            .id(self.id.clone())
            .key_context(if tall.is_some() { TALL } else { CONTEXT })
            .track_focus(&self.focus)
            .role(match tall {
                Some(_) => Role::MultilineTextInput,
                None => Role::TextInput,
            })
            .aria_label(self.hint.clone())
            .aria_value(self.seen().into_owned())
            .on_action(cx.listener(|field, _: &Left, window, cx| {
                let selected = field.line.selected.clone();
                field.walk(
                    |line| {
                        if selected.is_empty() {
                            line.before(selected.start)
                        } else {
                            selected.start
                        }
                    },
                    false,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|field, _: &Right, window, cx| {
                let selected = field.line.selected.clone();
                field.walk(
                    |line| {
                        if selected.is_empty() {
                            line.after(selected.end)
                        } else {
                            selected.end
                        }
                    },
                    false,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|field, _: &WordLeft, window, cx| {
                field.walk(|l| l.word_before(l.caret()), false, window, cx)
            }))
            .on_action(cx.listener(|field, _: &WordRight, window, cx| {
                field.walk(|l| l.word_after(l.caret()), false, window, cx)
            }))
            .on_action(cx.listener(|field, _: &Home, window, cx| {
                let to = field.edge(false);
                field.walk(|_| to, false, window, cx)
            }))
            .on_action(cx.listener(|field, _: &End, window, cx| {
                let to = field.edge(true);
                field.walk(|_| to, false, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectLeft, window, cx| {
                field.walk(|l| l.before(l.caret()), true, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectRight, window, cx| {
                field.walk(|l| l.after(l.caret()), true, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectWordLeft, window, cx| {
                field.walk(|l| l.word_before(l.caret()), true, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectWordRight, window, cx| {
                field.walk(|l| l.word_after(l.caret()), true, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectHome, window, cx| {
                let to = field.edge(false);
                field.walk(|_| to, true, window, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectEnd, window, cx| {
                let to = field.edge(true);
                field.walk(|_| to, true, window, cx)
            }))
            .on_action(
                cx.listener(|field, _: &Up, window, cx| field.climb(false, false, window, cx)),
            )
            .on_action(
                cx.listener(|field, _: &Down, window, cx| field.climb(true, false, window, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectUp, window, cx| field.climb(false, true, window, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectDown, window, cx| {
                    field.climb(true, true, window, cx)
                }),
            )
            .on_action(cx.listener(|field, _: &Return, window, cx| {
                match field.tall.as_ref().is_some_and(|tall| tall.sends) {
                    true => field.submit(cx),
                    false => field.break_line(window, cx),
                }
            }))
            .on_action(cx.listener(|field, _: &Break, window, cx| field.break_line(window, cx)))
            .on_action(cx.listener(|field, _: &SelectAll, window, cx| {
                field.line.put(0);
                field.walk(|l| l.words.len(), true, window, cx);
            }))
            .on_action(cx.listener(|field, _: &Backspace, window, cx| {
                field.erase(|l| l.before(l.caret()), window, cx)
            }))
            .on_action(cx.listener(|field, _: &Delete, window, cx| {
                field.erase(|l| l.after(l.caret()), window, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteWordLeft, window, cx| {
                field.erase(|l| l.word_before(l.caret()), window, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteWordRight, window, cx| {
                field.erase(|l| l.word_after(l.caret()), window, cx)
            }))
            .on_action(cx.listener(|field, _: &Copy, _, cx| {
                field.copy(cx);
            }))
            .on_action(cx.listener(|field, _: &Cut, window, cx| {
                if field.copy(cx) {
                    field.erase(|l| l.caret(), window, cx);
                }
            }))
            .on_action(cx.listener(|field, _: &Paste, window, cx| field.paste(window, cx)))
            .on_action(cx.listener(|field, _: &Undo, _, cx| field.step(true, cx)))
            .on_action(cx.listener(|field, _: &Redo, _, cx| field.step(false, cx)))
            .on_action(cx.listener(|field, _: &Submit, _, cx| field.submit(cx)))
            .on_action(cx.listener(|field, _: &Leave, _, cx| {
                // An empty one leaves it to what it stands in.
                match field.tall.is_some() || field.line.words.is_empty() {
                    true => cx.propagate(),
                    false => field.set_words("", cx),
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|field, _: &MouseUpEvent, _, _| field.hold = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|field, _: &MouseUpEvent, _, _| field.hold = None),
            )
            .cursor(CursorStyle::IBeam)
            .flex()
            .w_full()
            .map(|field| match tall {
                Some(least) => field.items_start().min_h(px(least)).py(px(7.)),
                None => field.items_center().h(px(self.height)),
            })
            .pl(px(side - 1.))
            .pr(px(if clear { side - 4. } else { side - 1. }))
            .rounded(px(6.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .when(self.search && !self.is_bare, |field| {
                field.child(div().mr(px(9.)).child(icon(Icon::Search, 16., faint)))
            })
            .map(|field| match tall {
                Some(_) => field.child(FieldRows { field: cx.entity() }),
                None => field.child(FieldLine { field: cx.entity() }),
            })
            .children(self.unit.clone().map(|unit| {
                div()
                    .flex_none()
                    .ml(px(6.))
                    .child(text(unit).style(Type::of(14., 500, 20.)).color(p.fg_2))
            }))
            .when(arrived, |field| field.child(in_sight()))
            .when(clear, |field| {
                field.child(
                    icon_button("clear", Icon::X, "지우기")
                        .small()
                        .on_click(cx.listener(|field, _, window, cx| {
                            field.set_words("", cx);
                            window.focus(&field.focus, cx);
                        })),
                )
            })
    }
}

/// The words themselves, with what is selected, what is being composed, and the caret.
struct FieldLine {
    field: Entity<Field>,
}

struct Prepared {
    layout: Arc<LineLayout>,
    words: SharedString,
    left: Pixels,
}

impl FieldLine {
    fn layout(style: &Type, words: &SharedString, window: &Window) -> Arc<LineLayout> {
        let run = TextRun {
            len: words.len(),
            font: font_of(style),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .layout_line(words.clone(), px(style.size), &[run], None)
    }
}

impl Element for FieldLine {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let height = line_height(&self.field.read(cx).style);
        let style = Style {
            flex_grow: 1.,
            flex_basis: px(0.).into(),
            min_size: size(px(0.).into(), Length::Auto),
            size: size(relative(1.).into(), height.into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let field = self.field.read(cx);
        let words: SharedString = if field.line.words.is_empty() {
            field.hint.clone()
        } else {
            field.seen().into_owned().into()
        };
        let layout = Self::layout(&field.style, &words, window);
        // The caret stays in sight, and no empty room opens behind the words.
        let caret = if field.line.words.is_empty() {
            px(0.)
        } else {
            layout.x_for_index(field.line.caret())
        };
        let room = bounds.size.width - px(1.);
        let scrolled = field
            .scrolled
            .max(caret - room)
            .min(caret)
            .min((layout.width - room).max(px(0.)))
            .max(px(0.));
        // Figures stand at their unit.
        let left = match field.unit.is_some() && layout.width < room {
            true => bounds.left() + room - layout.width,
            false => bounds.left() - scrolled,
        };
        if scrolled != field.scrolled {
            self.field.update(cx, |field, _| field.scrolled = scrolled);
        }
        Prepared {
            layout,
            words,
            left,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.field.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.field.clone()),
            cx,
        );

        let p = cx.colors();
        let (fg, hint, chosen, caret_color) =
            (p.fg, p.fg_muted, gpui::Hsla { a: 0.3, ..p.cream }, p.fg);
        let field = self.field.read(cx);
        let empty = field.line.words.is_empty();
        let focused = focus.is_focused(window);
        let Prepared { layout, left, .. } = prepared;
        let x = |ix: usize| *left + layout.x_for_index(ix);
        let baseline = Baseline::of(&field.style, window).at(bounds.top(), 0, window);
        let font_size = px(field.style.size);
        let across = |range: &Range<usize>| {
            Bounds::from_corners(
                point(x(range.start), bounds.top()),
                point(x(range.end), bounds.bottom()),
            )
        };

        window.with_content_mask(
            Some(gpui::ContentMask {
                bounds: Bounds::from_corners(
                    bounds.origin,
                    point(bounds.right() + px(1.), bounds.bottom()),
                ),
            }),
            |window| {
                if focused
                    && !empty
                    && !field.line.selected.is_empty()
                    && field.line.composing.is_none()
                {
                    window.paint_quad(fill(across(&field.line.selected), chosen));
                }
                window.paint_layer(|window| {
                    for run in &layout.runs {
                        for glyph in run.glyphs.iter() {
                            let origin =
                                point(*left + glyph.position.x, baseline + glyph.position.y);
                            let painted = match glyph.is_emoji {
                                true => {
                                    window.paint_emoji(origin, run.font_id, glyph.id, font_size)
                                }
                                false => window.paint_glyph(
                                    origin,
                                    run.font_id,
                                    glyph.id,
                                    font_size,
                                    if empty { hint } else { fg },
                                ),
                            };
                            if let Err(error) = painted {
                                log::error!("a glyph in a field can't be drawn: {error:#}");
                            }
                        }
                    }
                });
                if let Some(composing) = &field.line.composing {
                    let under = across(composing);
                    let line = Bounds {
                        origin: point(under.left(), baseline + px(2.)),
                        size: size(under.size.width, px(1.)),
                    };
                    window.paint_quad(fill(line, fg));
                }
                if focused && field.lit && (empty || field.line.selected.is_empty()) {
                    let at = if empty { *left } else { x(field.line.caret()) };
                    let caret = Bounds {
                        origin: point(window.pixel_snap(at), bounds.top()),
                        size: size(px(1.), bounds.size.height),
                    };
                    window.paint_quad(fill(caret, caret_color));
                }
            },
        );

        let drawn = Drawn {
            layout: layout.clone(),
            words: std::mem::take(&mut prepared.words),
            left: *left,
            bounds,
        };
        self.field.update(cx, |field, _| field.drawn = Some(drawn));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 「안녕」 as Microsoft's Korean input method hands it over: each stroke with what it makes of the syllable, and the
    /// syllable for good when the next one begins.
    #[test]
    fn syllables_grow_and_stay() {
        let mut line = Line::default();
        for (done, growing) in [
            ("", "ㅇ"),
            ("", "아"),
            ("", "안"),
            ("안", "ㄴ"),
            ("", "녀"),
            ("", "녕"),
        ] {
            if !done.is_empty() {
                line.replace(None, done);
            }
            line.compose(None, growing, Some(1..1));
        }
        assert_eq!(line.words, "안녕");
        assert_eq!(line.composing, Some(3..6));
        line.replace(None, "녕");
        assert_eq!(
            (line.words.as_str(), line.composing.clone(), line.caret()),
            ("안녕", None, 6)
        );
    }

    #[test]
    fn a_syllable_that_moves_its_last_letter_on() {
        // 「안」 and then a vowel: the ㄴ begins the next syllable.
        let mut line = Line::default();
        line.compose(None, "안", None);
        line.replace(None, "아");
        line.compose(None, "니", None);
        assert_eq!(
            (line.words.as_str(), line.composing.clone()),
            ("아니", Some(3..6))
        );
    }

    #[test]
    fn composing_in_the_middle_keeps_what_is_around() {
        let mut line = Line {
            words: "모드 찾기".into(),
            ..Line::default()
        };
        line.put("모드 ".len());
        line.compose(None, "ㅅ", None);
        line.compose(None, "새", None);
        line.replace(None, "새");
        line.replace(None, " ");
        assert_eq!(line.words, "모드 새 찾기");
        assert_eq!(line.caret(), "모드 새 ".len());
    }

    #[test]
    fn a_selection_gives_way_to_what_is_composed() {
        let mut line = Line {
            words: "create".into(),
            selected: 0..6,
            ..Line::default()
        };
        line.compose(None, "ㅋ", None);
        assert_eq!(
            (line.words.as_str(), line.composing.clone()),
            ("ㅋ", Some(0..3))
        );
        line.compose(None, "", None);
        assert_eq!((line.words.as_str(), line.composing.clone()), ("", None));
    }

    #[test]
    fn places_are_counted_in_utf16() {
        let words = "a한🙂b";
        for (units, at) in [(0, 0), (1, 1), (2, 4), (4, 8), (5, 9), (9, 9)] {
            assert_eq!(from_utf16(words, units), at);
        }
        assert_eq!(to_utf16(words, 8), 4);
        // The middle of a pair belongs to the letter after it, never into it.
        assert_eq!(from_utf16(words, 3), 8);
    }

    #[test]
    fn the_caret_walks_by_letters_and_words() {
        let line = Line {
            words: "모드 찾기 👨‍👩‍👧".into(),
            ..Line::default()
        };
        let end = line.words.len();
        assert_eq!(&line.words[line.before(end)..], "👨‍👩‍👧");
        assert_eq!(line.after(0), 3);
        assert_eq!(line.word_after(0), "모드".len());
        assert_eq!(line.word_before("모드 찾".len()), "모드 ".len());
        assert_eq!(line.piece_at(1), 0.."모드".len());
    }
}
