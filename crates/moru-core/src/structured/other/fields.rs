//! Values that have a name: JSON, SNBT, TOML and the settings files of Forge.

use std::borrow::Cow;
use std::fmt::{self, Write};

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};

use super::{Value, Visit};
use crate::jar::code_text::ReadKey;
use crate::structured::datapack::value::{self, Kind};
use crate::structured::ftb;

type Read = Result<(), &'static str>;

/// Where a reader is in a file.
struct Walk<'v, 'f> {
    key: String,
    /// The names around the value, without the numbers of lists.
    asked: [ReadKey; 1],
    visit: &'v mut Visit<'f>,
}

impl<'v, 'f> Walk<'v, 'f> {
    fn new(visit: &'v mut Visit<'f>) -> Self {
        Walk {
            key: String::new(),
            asked: [ReadKey::Field(Vec::new())],
            visit,
        }
    }

    fn names(&mut self) -> &mut Vec<String> {
        match &mut self.asked {
            [ReadKey::Field(names)] => names,
            _ => unreachable!("a walk is among fields"),
        }
    }

    fn field<T>(&mut self, name: &str, inside: impl FnOnce(&mut Self) -> T) -> T {
        let len = self.key.len();
        if len > 0 {
            self.key.push('.');
        }
        self.key.push_str(name);
        self.names().push(name.to_owned());
        let result = inside(self);
        self.names().pop();
        self.key.truncate(len);
        result
    }

    fn item<T>(&mut self, at: usize, inside: impl FnOnce(&mut Self) -> T) -> T {
        let len = self.key.len();
        let _ = write!(self.key, "[{at}]");
        let result = inside(self);
        self.key.truncate(len);
        result
    }

    fn text(&mut self, text: Cow<'_, str>) {
        (self.visit)(Value {
            key: &self.key,
            asked: &self.asked,
            text,
        });
    }

    fn json(&mut self, value: value::Value<'_>) -> Read {
        match value.kind {
            Kind::Object => value.members(|name, value| self.field(&name, |walk| walk.json(value))),
            Kind::List => {
                let mut at = 0;
                value.items(|item| {
                    at += 1;
                    self.item(at - 1, |walk| walk.json(item))
                })
            }
            Kind::String => match value.text()? {
                Some(text) => self.string(text),
                None => Ok(()),
            },
            Kind::Other => Ok(()),
        }
    }

    /// A text, or a component or the data of an item written into one.
    fn string(&mut self, text: Cow<'_, str>) -> Read {
        if text.starts_with(['{', '['])
            && let Ok(inner) = value::parse_document(&text)
            && matches!(inner.kind, Kind::Object | Kind::List)
        {
            return self.json(inner);
        }
        self.text(text);
        Ok(())
    }

    fn toml(&mut self, value: &toml::Value) {
        match value {
            toml::Value::String(text) => self.text(text.into()),
            toml::Value::Array(items) => {
                for (at, item) in items.iter().enumerate() {
                    self.item(at, |walk| walk.toml(item));
                }
            }
            toml::Value::Table(table) => {
                for (name, value) in table {
                    self.field(name, |walk| walk.toml(value));
                }
            }
            _ => {}
        }
    }
}

/// Right JSON in one go: the models of one mod are 45 MB.
impl<'de> DeserializeSeed<'de> for &mut Walk<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<(), D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for &mut Walk<'_, '_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            self.field(&name, |walk| map.next_value_seed(walk))?;
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        let mut at = 0;
        while self
            .item(at, |walk| items.next_element_seed(walk))?
            .is_some()
        {
            at += 1;
        }
        Ok(())
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<(), E> {
        self.string(text.into()).map_err(E::custom)
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

pub(super) fn json(source: &str, visit: &mut Visit<'_>) -> Read {
    let mut walk = Walk::new(visit);
    let mut right = serde_json::Deserializer::from_str(source);
    let read = walk.deserialize(&mut right).and_then(|()| right.end());
    // What people write by hand is read once more, with all that is in it.
    read.or_else(|_| walk.json(value::parse_document(source)?))
}

pub(super) fn toml(source: &str, visit: &mut Visit<'_>) -> Read {
    let table: toml::Table = source.parse().map_err(|_| "no TOML")?;
    Walk::new(visit).toml(&toml::Value::Table(table));
    Ok(())
}

/// As FTB writes it, with or without commas.
pub(super) fn snbt(source: &str, visit: &mut Visit<'_>) -> Read {
    let mut walk = Walk::new(visit);
    let mut read = Ok(());
    ftb::strings(source, &mut |key, text| {
        let names = key.split('.').filter_map(|name| name.split('[').next());
        let names = names.filter(|name| !name.is_empty()).map(str::to_owned);
        *walk.names() = names.collect();
        key.clone_into(&mut walk.key);
        read = read.and(walk.string(text));
    })
    .map_err(|_| "no SNBT")?;
    read
}

/// The settings of a mod before Java 1.13: `S:title=…`, and `S:tips <` with a
/// line for each until `>`, in groups with a name.
pub(super) fn cfg(source: &str, visit: &mut Visit<'_>) -> Read {
    let mut walk = Walk::new(visit);
    let mut groups: Vec<usize> = Vec::new();
    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let unquoted = |name: &str| name.trim().trim_matches('"').to_owned();
        if let Some(name) = line.strip_suffix('{') {
            let name = unquoted(name);
            groups.push(walk.key.len());
            if !walk.key.is_empty() {
                walk.key.push('.');
            }
            walk.key.push_str(&name);
            walk.names().push(name);
        } else if line == "}" {
            let len = groups.pop().ok_or("a group without a start")?;
            walk.key.truncate(len);
            walk.names().pop();
        } else if let Some(setting) = line.strip_prefix("S:") {
            // A name in quotes can have either in it.
            let quoted = setting.strip_prefix('"').and_then(|name| name.find('"'));
            let end = quoted.map_or(0, |end| end + 2);
            let Some(at) = setting[end..].find(['=', '<']).map(|at| end + at) else {
                continue;
            };
            let name = unquoted(&setting[..at]);
            if setting[at..].starts_with('=') {
                walk.field(&name, |walk| walk.text(setting[at + 1..].into()));
            } else {
                walk.field(&name, |walk| {
                    let items = lines.by_ref().take_while(|line| *line != ">");
                    for (at, item) in items.enumerate() {
                        walk.item(at, |walk| walk.text(item.into()));
                    }
                });
            }
        }
    }
    Ok(())
}

pub(super) fn properties(source: &str, visit: &mut Visit<'_>) -> Read {
    let mut walk = Walk::new(visit);
    for line in source.lines().map(str::trim_start) {
        if let Some((name, text)) = line.split_once(['=', ':'])
            && !line.starts_with(['#', '!'])
        {
            walk.field(name.trim_end(), |walk| walk.text(text.trim_start().into()));
        }
    }
    Ok(())
}
