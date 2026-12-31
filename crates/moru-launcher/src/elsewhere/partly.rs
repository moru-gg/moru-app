//! A record of which only a few fields are read: the rest goes by, as it comes
//! from the disk, and is never held. It has to be as whole as if all were read.

use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use crate::error::Error;

/// What is kept of a value.
#[derive(Clone, Copy)]
pub(super) enum Keep {
    All,
    /// Of an object, or of each in a list, these fields.
    Only(&'static [(&'static str, Keep)]),
}

/// As [`crate::files::read_json`] reads it, without what isn't kept.
pub(super) fn read(path: &Path, keep: Keep) -> Result<Value, Error> {
    let failed = |error| Error::file(path, error);
    let mut file = BufReader::with_capacity(64 * 1024, File::open(path).map_err(failed)?);
    if file
        .fill_buf()
        .map_err(failed)?
        .starts_with(b"\xef\xbb\xbf")
    {
        file.consume(3);
    }
    let mut from = serde_json::Deserializer::from_reader(file);
    let read = keep.deserialize(&mut from);
    let read = read.and_then(|value| from.end().map(|()| value));
    read.map_err(|error| Error::unreadable(path.display().to_string(), error))
}

impl<'de> DeserializeSeed<'de> for Keep {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<Value, D::Error> {
        match self {
            Self::All => serde::Deserialize::deserialize(from),
            Self::Only(fields) => from.deserialize_any(Fields(fields)),
        }
    }
}

struct Fields(&'static [(&'static str, Keep)]);

/// Where fields are wanted and there is something else, there is nothing.
impl<'de> Visitor<'de> for Fields {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut all: A) -> Result<Value, A::Error> {
        let mut kept = Map::new();
        while let Some(name) = all.next_key::<String>()? {
            match self.0.iter().find(|(field, _)| *field == name) {
                Some((_, keep)) => {
                    kept.insert(name, all.next_value_seed(*keep)?);
                }
                None => {
                    all.next_value_seed(Keep::Only(&[]))?;
                }
            }
        }
        Ok(Value::Object(kept))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut all: A) -> Result<Value, A::Error> {
        let mut kept = Vec::new();
        while let Some(one) = all.next_element_seed(Keep::Only(self.0))? {
            if !self.0.is_empty() {
                kept.push(one);
            }
        }
        Ok(Value::Array(kept))
    }

    fn visit_bool<E>(self, _: bool) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_str<E>(self, _: &str) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}
