//! Locate component arguments without scanning for words inside unrelated commands.

use super::value::{self, Layer, Value};
use std::ops::Range;

pub(crate) struct Piece {
    pub(crate) logical: Range<usize>,
    pub(crate) original: usize,
}

/// Where a parsed value's offsets point in the file.
#[derive(Clone, Copy)]
pub(crate) enum SourceMap<'a> {
    Direct(usize),
    Continued(&'a [Piece]),
    /// Inside the decoded text of a string token.
    Nested(&'a Layer<'a>),
}

/// What of a command a player reads.
pub(super) enum Argument<'a> {
    /// A text component.
    Text(Value<'a>),
    /// An item with what it has, `id[component=value]` or `id{tag}`, and where
    /// it starts in the line.
    Item(&'a str, usize),
    /// What an entity has, and its kind where the command says that.
    Entity(Option<&'a str>, Value<'a>),
    /// What an entity is called from now on.
    Name(Value<'a>),
    /// A dialog, or the ID of one.
    Dialog(Value<'a>),
}

pub(super) fn visit(
    source: &str,
    mut visit: impl FnMut(usize, Argument<'_>, SourceMap<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut broken = None;
    lines(source, |number, line, map, whole| {
        let Some((kind, argument)) = argument(line) else {
            return Ok(());
        };
        if !whole {
            broken = Some(number);
            return Ok(());
        }
        let at = argument.as_ptr() as usize - line.as_ptr() as usize;
        let value = || value::parse_command(argument, at);
        let argument = match kind {
            Of::Text => {
                let text = value().map_err(|error| format!("mcfunction line {number}: {error}"))?;
                Argument::Text(text)
            }
            Of::Item => Argument::Item(argument, at),
            // Data this reader can't follow stays as it is.
            Of::Entity(id) => match value() {
                Ok(data) => Argument::Entity(id, data),
                Err(_) => return Ok(()),
            },
            Of::Name => match value() {
                Ok(name) => Argument::Name(name),
                Err(_) => return Ok(()),
            },
            Of::Dialog => match value() {
                Ok(dialog) => Argument::Dialog(dialog),
                Err(_) => return Ok(()),
            },
        };
        visit(number, argument, map)
    })?;
    match broken {
        Some(number) => Err(format!(
            "mcfunction line {number}: unterminated line continuation"
        )),
        None => Ok(()),
    }
}

/// Every command line, joined over its continuations: its first line's
/// number, its text without the space around it, where that text lies in
/// `source`, and whether it is whole or runs past the end of the file.
pub(crate) fn lines(
    source: &str,
    mut visit: impl FnMut(usize, &str, SourceMap<'_>, bool) -> Result<(), String>,
) -> Result<(), String> {
    let mut rest = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut number = 0;
    let mut first_line = 0;
    let mut joined = String::new();
    let mut pieces = Vec::new();
    while !rest.is_empty() {
        number += 1;
        let base = source.len() - rest.len();
        let (line, tail) = physical_line(rest);
        rest = tail;
        let trimmed = line.trim_start_matches(command_whitespace);
        let original = base + line.len() - trimmed.len();
        let trimmed = trimmed.trim_end_matches(command_whitespace);

        // Java 1.20.2 introduced line continuations. Only copy the uncommon
        // joined command; keep the backslashes, line endings and indentation
        // mapped to the original, even if a string crosses a line boundary.
        let continuation = trimmed.strip_suffix('\\');
        if pieces.is_empty() && continuation.is_none() {
            visit(number, trimmed, SourceMap::Direct(original), true)?;
            continue;
        }
        if pieces.is_empty() {
            first_line = number;
        }
        let start = joined.len();
        joined.push_str(continuation.unwrap_or(trimmed));
        pieces.push(Piece {
            logical: start..joined.len(),
            original,
        });
        if continuation.is_none() {
            visit(first_line, &joined, SourceMap::Continued(&pieces), true)?;
            joined.clear();
            pieces.clear();
        }
    }
    if pieces.is_empty() {
        return Ok(());
    }
    visit(first_line, &joined, SourceMap::Continued(&pieces), false)
}

fn command_whitespace(ch: char) -> bool {
    ch <= ' '
}

fn physical_line(source: &str) -> (&str, &str) {
    let end = source.find(['\r', '\n']).unwrap_or(source.len());
    let line = &source[..end];
    let ending = &source[end..];
    let tail = ending
        .strip_prefix("\r\n")
        .or_else(|| ending.strip_prefix(['\r', '\n']))
        .unwrap_or(ending);
    (line, tail)
}

/// What the words of an [`Argument`] are.
enum Of<'a> {
    Text,
    Item,
    Entity(Option<&'a str>),
    Name,
    Dialog,
}

/// The part of a command that a player reads or that has something to read.
fn argument(line: &str) -> Option<(Of<'_>, &str)> {
    if line.starts_with(['#', '$']) {
        return None;
    }
    let mut args = Arguments(line);
    let kind = loop {
        match args.take()? {
            "execute" => args.execute_prefix()?,
            "tellraw" => {
                args.take()?;
                break Of::Text;
            }
            "title" => {
                args.take()?;
                if !matches!(args.take()?, "title" | "subtitle" | "actionbar") {
                    return None;
                }
                break Of::Text;
            }
            "bossbar" => {
                match args.take()? {
                    "add" => {
                        args.take()?;
                    }
                    "set" => {
                        args.take()?;
                        if args.take()? != "name" {
                            return None;
                        }
                    }
                    _ => return None,
                }
                break Of::Text;
            }
            "dialog" => {
                if args.take()? != "show" {
                    return None;
                }
                args.take()?;
                break Of::Dialog;
            }
            "give" => {
                args.take()?;
                return Some((Of::Item, args.take()?));
            }
            "item" => {
                if args.take()? != "replace" {
                    return None;
                }
                args.place()?;
                args.take()?;
                return (args.take()? == "with").then_some((Of::Item, args.take()?));
            }
            "replaceitem" => {
                args.place()?;
                args.take()?;
                return Some((Of::Item, args.take()?));
            }
            "summon" => {
                let id = args.take()?;
                args.skip(3)?;
                break Of::Entity(Some(id));
            }
            "data" => match (args.take()?, args.take()?) {
                ("merge", "entity") => {
                    args.take()?;
                    break Of::Entity(None);
                }
                ("modify", "entity") => {
                    args.take()?;
                    if args.take()? != "CustomName" {
                        return None;
                    }
                    if (args.take()?, args.take()?) != ("set", "value") {
                        return None;
                    }
                    break Of::Name;
                }
                _ => return None,
            },
            _ => return None,
        }
    };
    let argument = args.0.trim_ascii_start();
    (!argument.is_empty() && !argument.starts_with('$')).then_some((kind, argument))
}

/// A command's arguments, taken one at a time.
#[derive(Clone, Copy)]
pub(crate) struct Arguments<'a>(pub(crate) &'a str);

impl<'a> Arguments<'a> {
    pub(crate) fn take(&mut self) -> Option<&'a str> {
        let rest = self.0.trim_ascii_start();
        let bytes = rest.as_bytes();
        let mut end = 0;
        while let Some(&byte) = bytes.get(end) {
            if byte.is_ascii_whitespace() {
                break;
            }
            end = after_fragment(bytes, end, 0)?;
        }
        if end == 0 {
            return None;
        }
        let (arg, tail) = rest.split_at(end);
        self.0 = tail;
        Some(arg)
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        for _ in 0..count {
            self.take()?;
        }
        Some(())
    }

    /// Whose slot an item goes to.
    fn place(&mut self) -> Option<()> {
        match self.take()? {
            "block" => self.skip(3),
            "entity" => self.skip(1),
            _ => None,
        }
    }

    // Consume operands in their actual positions: `run` can be the name of
    // a score holder/objective, an NBT path, a dimension or other operand.
    // Source: https://github.com/misode/mcmeta/blob/1.21.5-summary/commands/data.json
    fn execute_prefix(&mut self) -> Option<()> {
        loop {
            match self.take()? {
                "run" => return Some(()),
                "align" | "anchored" | "as" | "at" | "in" | "on" | "summon" => self.skip(1)?,
                "facing" => self.skip(3)?,
                "positioned" => match self.take()? {
                    "as" | "over" => self.skip(1)?,
                    _ => self.skip(2)?,
                },
                "rotated" => self.skip(2)?,
                "if" | "unless" => self.condition()?,
                "store" => self.store()?,
                _ => return None,
            }
        }
    }

    fn condition(&mut self) -> Option<()> {
        let operands = match self.take()? {
            "biome" | "block" => 4,
            "blocks" => 10,
            "dimension" | "entity" | "function" | "predicate" => 1,
            "stopwatch" => 2,
            "loaded" => 3,
            "data" => self.data_source(true)? + 1,
            "slots" => self.data_source(false)? + 1,
            "items" => self.data_source(false)? + 2,
            "score" => {
                self.skip(2)?;
                match self.take()? {
                    "matches" => 1,
                    "<" | "<=" | "=" | ">" | ">=" => 2,
                    _ => return None,
                }
            }
            _ => return None,
        };
        self.skip(operands)
    }

    fn store(&mut self) -> Option<()> {
        if !matches!(self.take()?, "result" | "success") {
            return None;
        }
        match self.take()? {
            "block" => self.skip(6),
            "entity" | "storage" => self.skip(4),
            "score" => self.skip(2),
            "bossbar" => {
                self.take()?;
                matches!(self.take()?, "max" | "value").then_some(())
            }
            _ => None,
        }
    }

    fn data_source(&mut self, storage: bool) -> Option<usize> {
        match self.take()? {
            "block" => Some(3),
            "entity" => Some(1),
            "storage" if storage => Some(1),
            _ => None,
        }
    }
}

// Selectors, NBT paths and inline predicates/items can all contain spaces
// and quote the word `run`. Never interpret their contents as command tokens.
pub(crate) fn after_fragment(bytes: &[u8], at: usize, depth: usize) -> Option<usize> {
    if depth > 128 {
        return None;
    }
    let end = match bytes[at] {
        b'"' | b'\'' => return value::quoted_len(&bytes[at..]).map(|len| at + len),
        b'{' => b'}',
        b'[' => b']',
        b'(' => b')',
        b'}' | b']' | b')' => return None,
        _ => return Some(at + 1),
    };
    let mut at = at + 1;
    while *bytes.get(at)? != end {
        at = after_fragment(bytes, at, depth + 1)?;
    }
    Some(at + 1)
}
