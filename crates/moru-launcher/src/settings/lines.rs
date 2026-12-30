//! Settings a line each: `key=value`, `key:value`, and what Forge had until
//! 1.12.2, which has categories in braces and lists over several lines.

use std::collections::BTreeMap;
use std::ops::Range;

use super::{Document, Path, Plain, Values, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Properties,
    Options,
    Config,
}

#[derive(Debug)]
struct Lines {
    form: Form,
    /// Without their ends.
    lines: Vec<String>,
    end: &'static str,
    /// Where each setting is.
    items: BTreeMap<Path, Range<usize>>,
    /// The line that ends each category.
    ends: BTreeMap<Path, usize>,
}

pub(super) struct Properties(Lines);
pub(super) struct Options(Lines);
pub(super) struct Config(Lines);

macro_rules! document {
    ($name:ident) => {
        impl Document for $name {
            fn read(bytes: &[u8]) -> Option<Self> {
                Lines::read(bytes, Form::$name).map(Self)
            }

            fn values(&self) -> Values {
                self.0.values()
            }

            fn take(&mut self, path: &[String], other: &Self) {
                self.0.take(path, &other.0);
            }

            fn remove(&mut self, path: &[String]) {
                self.0.remove(path);
            }

            fn write(&self) -> Vec<u8> {
                self.0.write()
            }
        }
    };
}

document!(Properties);
document!(Options);
document!(Config);

impl Lines {
    fn read(bytes: &[u8], form: Form) -> Option<Self> {
        let text = text(bytes)?;
        let mut lines = Self {
            form,
            end: if text.contains("\r\n") { "\r\n" } else { "\n" },
            lines: text.lines().map(str::to_owned).collect(),
            items: BTreeMap::new(),
            ends: BTreeMap::new(),
        };
        lines.look().then_some(lines)
    }

    /// Finds everything anew, and says whether all of it makes sense.
    fn look(&mut self) -> bool {
        self.items.clear();
        self.ends.clear();
        let mut above = Path::new();
        let mut index = 0;
        while index < self.lines.len() {
            let start = index;
            let line = self.lines[index].trim();
            index += 1;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if self.form != Form::Config {
                if let Some((key, _)) = self.split(line) {
                    self.items.insert(vec![key.to_owned()], start..index);
                }
                continue;
            }
            if let Some(name) = line.strip_suffix('{') {
                above.push(name.trim().to_owned());
            } else if line == "}" {
                self.ends.insert(above.clone(), start);
                if above.pop().is_none() {
                    return false;
                }
            } else if let Some(key) = line.strip_suffix('<') {
                while self.lines.get(index).is_some_and(|line| line.trim() != ">") {
                    index += 1;
                }
                if index == self.lines.len() {
                    return false;
                }
                index += 1;
                let path = above.iter().cloned().chain([key.trim().to_owned()]);
                self.items.insert(path.collect(), start..index);
            } else if let Some((key, _)) = self.split(line) {
                let path = above.iter().cloned().chain([key.to_owned()]);
                self.items.insert(path.collect(), start..index);
            }
        }
        above.is_empty()
    }

    fn split<'l>(&self, line: &'l str) -> Option<(&'l str, &'l str)> {
        let at = match self.form {
            Form::Properties => line.find(['=', ':'])?,
            Form::Options => line.find(':')?,
            // `B:"a name"=true`: the kind belongs to the name.
            Form::Config => line.find('=')?,
        };
        Some((line[..at].trim(), line[at + 1..].trim()))
    }

    fn values(&self) -> Values {
        let value = |range: &Range<usize>| {
            let lines = &self.lines[range.clone()];
            match lines {
                [line] => Plain::Text(self.split(line).map_or("", |(_, value)| value).to_owned()),
                lines => {
                    let inner = &lines[1..lines.len() - 1];
                    let all = inner.iter().map(|line| Plain::Text(line.trim().to_owned()));
                    Plain::List(all.collect())
                }
            }
        };
        self.items
            .iter()
            .map(|(path, range)| (path.clone(), value(range)))
            .collect()
    }

    fn take(&mut self, path: &[String], other: &Self) {
        let Some(range) = other.items.get(path) else {
            return;
        };
        let lines = other.lines[range.clone()].to_vec();
        if let Some(range) = self.items.get(path) {
            self.lines.splice(range.clone(), lines);
        } else {
            let above = &path[..path.len() - 1];
            // The innermost category that is here already.
            let here = (0..=above.len())
                .rev()
                .find(|depth| *depth == 0 || self.ends.contains_key(&above[..*depth]))
                .unwrap_or(0);
            let missing = &above[here..];
            let indent = |depth: usize| "    ".repeat(here + depth);
            let opened = missing
                .iter()
                .enumerate()
                .map(|(depth, name)| format!("{}{name} {{", indent(depth)));
            let closed = (0..missing.len())
                .rev()
                .map(|depth| format!("{}}}", indent(depth)));
            let mut added: Vec<String> = opened.chain(lines).chain(closed).collect();
            let at = match self.ends.get(&above[..here]) {
                Some(end) if here > 0 => *end,
                _ => {
                    if !missing.is_empty() && self.lines.last().is_some_and(|line| !line.is_empty())
                    {
                        added.insert(0, String::new());
                    }
                    self.lines.len()
                }
            };
            self.lines.splice(at..at, added);
        }
        self.look();
    }

    fn remove(&mut self, path: &[String]) {
        if let Some(range) = self.items.get(path) {
            self.lines.drain(range.clone());
            self.look();
        }
    }

    fn write(&self) -> Vec<u8> {
        let mut out = String::new();
        for line in &self.lines {
            out.push_str(line);
            out.push_str(self.end);
        }
        out.into_bytes()
    }
}
