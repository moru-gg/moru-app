//! JSON, and JSON with comments and all the liberties of JSON5. Comments are
//! gone when it is written; the mod puts its own back.

use serde_json::{Map, Value};

use super::{Document, Path, Plain, Values, text};

pub(super) struct Json(Map<String, Value>);

fn plain(value: &Value) -> Plain {
    match value {
        Value::Null => Plain::Nothing,
        Value::Bool(truth) => Plain::Truth(*truth),
        Value::Number(number) => Plain::Number(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => Plain::Text(text.clone()),
        Value::Array(all) => Plain::List(all.iter().map(plain).collect()),
        Value::Object(all) => Plain::Map(
            all.iter()
                .map(|(name, value)| (name.clone(), plain(value)))
                .collect(),
        ),
    }
}

fn look(all: &Map<String, Value>, above: &mut Path, values: &mut Values) {
    for (name, value) in all {
        above.push(name.clone());
        match value {
            Value::Object(below) if !below.is_empty() => look(below, above, values),
            value => drop(values.insert(above.clone(), plain(value))),
        }
        above.pop();
    }
}

impl Document for Json {
    fn read(bytes: &[u8]) -> Option<Self> {
        let text = text(bytes)?;
        let value = serde_json::from_str(text).ok();
        match value.or_else(|| json5::from_str(text).ok())? {
            Value::Object(all) => Some(Self(all)),
            _ => None,
        }
    }

    fn values(&self) -> Values {
        let mut all = Values::new();
        look(&self.0, &mut Vec::new(), &mut all);
        all
    }

    fn take(&mut self, path: &[String], other: &Self) {
        let mut value = None;
        let mut all = Some(&other.0);
        for name in path {
            value = all.and_then(|all| all.get(name));
            all = value.and_then(Value::as_object);
        }
        let (Some(value), Some((last, above))) = (value, path.split_last()) else {
            return;
        };
        let mut all = &mut self.0;
        for name in above {
            let below = all
                .entry(name.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if !below.is_object() {
                *below = Value::Object(Map::new());
            }
            all = below.as_object_mut().expect("it was just made one");
        }
        all.insert(last.clone(), value.clone());
    }

    fn remove(&mut self, path: &[String]) {
        let Some((last, above)) = path.split_last() else {
            return;
        };
        let mut all = &mut self.0;
        for name in above {
            match all.get_mut(name).and_then(Value::as_object_mut) {
                Some(below) => all = below,
                None => return,
            }
        }
        all.shift_remove(last);
    }

    fn write(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec_pretty(&self.0).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }
}
