//! What a script says: the texts in `setTitle("…")` and `item.displayName = "…"`.
//! Scripts are in a language of their own for each mod, but all of them have
//! this from C.

use std::borrow::Cow;
use std::collections::HashMap;

use super::{Value, Visit};
use crate::jar::code_text::ReadKey;

type Read = Result<(), &'static str>;

/// A call the reader is between the brackets of.
struct Call<'s> {
    /// The class it is called on, when that says which.
    on: Option<&'s str>,
    name: &'s str,
    arg: usize,
}

struct Script<'s> {
    source: &'s str,
    at: usize,
    /// The brackets around the reader, `None` for those of no call.
    open: Vec<Option<Call<'s>>>,
    /// What gets the value: `displayName` for `item.displayName = `.
    set: Option<&'s str>,
    /// The names up to the reader, `mods.jei.JEI.addDescription`, when nothing
    /// came behind them.
    names: &'s str,
    imports: HashMap<&'s str, &'s str>,
}

pub(super) fn visit(source: &str, visit: &mut Visit<'_>) -> Read {
    let mut script = Script {
        source,
        at: 0,
        open: Vec::new(),
        set: None,
        names: "",
        imports: imports(source),
    };
    let mut counts: HashMap<&str, usize> = HashMap::new();
    while let Some(next) = script.next()? {
        let Some(name) = script.around() else {
            continue;
        };
        let count = counts.entry(name).or_default();
        *count += 1;
        let asked = script.asked();
        let key = format!("{name}.{count}");
        if let Some(text) = next {
            visit(Value {
                key: &key,
                asked: &asked,
                text,
            });
        }
    }
    Ok(())
}

/// The classes a script names in short.
fn imports(source: &str) -> HashMap<&str, &str> {
    let lines = source.lines().map(str::trim);
    lines
        .filter_map(|line| {
            let mut words = line
                .strip_prefix("import ")?
                .trim_end_matches(';')
                .split_whitespace();
            let class = words.next()?;
            let name = match (words.next(), words.next()) {
                (Some("as"), Some(name)) => name,
                _ => class.rsplit('.').next()?,
            };
            Some((name, class))
        })
        .collect()
}

impl<'s> Script<'s> {
    fn rest(&self) -> &'s str {
        &self.source[self.at..]
    }

    /// The next string, `None` inside when only the running script knows what
    /// it says.
    fn next(&mut self) -> Result<Option<Option<Cow<'s, str>>>, &'static str> {
        while let Some(c) = self.rest().chars().next() {
            let start = self.at;
            if c.is_alphabetic() || c == '_' {
                self.name();
                continue;
            }
            self.at += c.len_utf8();
            match c {
                '\n' if self.open.is_empty() => {
                    (self.set, self.names) = (None, "");
                }
                _ if c.is_whitespace() => {}
                '/' if self.rest().starts_with('/') => self.skip("\n"),
                '/' if self.rest().starts_with('*') => self.skip("*/"),
                '#' if self.is_first(start) => self.skip("\n"),
                '"' | '\'' | '`' => {
                    let is_made = self.source[..start].trim_end().ends_with(['+', '~']);
                    let text = self.string(c)?;
                    self.names = "";
                    let is_made = is_made
                        || self.rest().trim_start().starts_with(['+', '~'])
                        || c != '\'' && text.contains("${");
                    return Ok(Some((!is_made).then_some(text)));
                }
                '(' => {
                    let call = self.call();
                    self.open.push(call);
                    self.names = "";
                }
                '[' | '{' => {
                    self.open.push(None);
                    self.names = "";
                }
                ')' | ']' | '}' => {
                    self.open.pop();
                    self.names = "";
                }
                ',' => {
                    if let Some(Some(call)) = self.open.last_mut() {
                        call.arg += 1;
                    }
                    self.names = "";
                }
                '=' if !self.rest().starts_with('=')
                    && !self.source[..start].ends_with(['=', '!', '<', '>']) =>
                {
                    self.set = self
                        .names
                        .rsplit('.')
                        .next()
                        .filter(|name| !name.is_empty());
                    self.names = "";
                }
                ';' => (self.set, self.names) = (None, ""),
                _ => self.names = "",
            }
        }
        Ok(None)
    }

    /// Whether only spaces are before `at` in its line.
    fn is_first(&self, at: usize) -> bool {
        let before = self.source[..at].rsplit('\n').next().unwrap_or_default();
        before.trim().is_empty()
    }

    fn skip(&mut self, end: &str) {
        let rest = self.rest();
        self.at += rest.find(end).map_or(rest.len(), |at| match end {
            "\n" => at,
            _ => at + end.len(),
        });
    }

    /// `a.b.c`, or `.c` behind something that has no name.
    fn name(&mut self) {
        let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        let rest = self.rest();
        let len = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
        self.names = &rest[..len];
        self.at += len;
    }

    fn call(&self) -> Option<Call<'s>> {
        let (on, name) = match self.names.rsplit_once('.') {
            Some((on, name)) => (on, name),
            None => ("", self.names),
        };
        if name.is_empty() {
            return None;
        }
        let class = on.rsplit('.').next().unwrap_or_default();
        let is_class = class.starts_with(char::is_uppercase);
        let on = match self.imports.get(on) {
            Some(class) => Some(*class),
            // A variable, or a class that was never said to be which.
            None => (is_class && on.contains('.')).then_some(on),
        };
        Some(Call { on, name, arg: 0 })
    }

    fn string(&mut self, quote: char) -> Result<Cow<'s, str>, &'static str> {
        let rest = self.rest();
        let triple = [quote; 2].iter().collect::<String>();
        let end = if rest.starts_with(&triple) && rest[2..].starts_with(quote) {
            let body = 3;
            let len = rest[body..]
                .find(&format!("{quote}{triple}"))
                .ok_or("no end")?;
            let text = &rest[body..body + len];
            self.at += body + len + 3;
            return Ok(unescaped(text));
        } else {
            let mut chars = rest.char_indices();
            loop {
                match chars.next() {
                    Some((at, c)) if c == quote => break at,
                    Some((_, '\\')) => {
                        chars.next();
                    }
                    // Only a mistake goes on without an end.
                    Some((_, '\n')) if quote != '`' => return Err("a text without an end"),
                    Some(_) => {}
                    None => return Err("a text without an end"),
                }
            }
        };
        self.at += end + 1;
        Ok(unescaped(&rest[..end]))
    }

    /// What the string the reader is behind is for.
    fn around(&self) -> Option<&'s str> {
        let call = self.open.iter().rev().flatten().next();
        call.map(|call| call.name).or(self.set)
    }

    fn asked(&self) -> Vec<ReadKey> {
        let calls = self.open.iter().rev().flatten().map(|call| ReadKey::Call {
            on: call.on.map(str::to_owned),
            name: call.name.to_owned(),
            arg: call.arg,
        });
        let set = self.set.map(|name| ReadKey::Call {
            on: None,
            name: format!("{name}="),
            arg: 0,
        });
        calls.chain(set).collect()
    }
}

fn unescaped(text: &str) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('u') => {
                let digits: String = chars.by_ref().take(4).collect();
                out.extend(
                    u32::from_str_radix(&digits, 16)
                        .ok()
                        .and_then(char::from_u32),
                );
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    Cow::Owned(out)
}
