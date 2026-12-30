//! TOML, as Forge, NeoForge and many mods write their settings.

use std::collections::BTreeMap;

use toml_edit::{Array, DocumentMut, Item, Table, TableLike, Value};

use super::{Document, Path, Plain, Values, text};

pub(super) struct Toml(DocumentMut);

fn plain(value: &Value) -> Plain {
    match value {
        Value::String(text) => Plain::Text(text.value().clone()),
        Value::Integer(number) => Plain::Number(*number.value() as f64),
        Value::Float(number) => Plain::Number(*number.value()),
        Value::Boolean(truth) => Plain::Truth(*truth.value()),
        Value::Datetime(at) => Plain::Text(at.value().to_string()),
        Value::Array(all) => list(all),
        Value::InlineTable(all) => map(all),
    }
}

fn list(all: &Array) -> Plain {
    Plain::List(all.iter().map(plain).collect())
}

fn map(all: &dyn TableLike) -> Plain {
    let all = all.iter().filter_map(|(name, item)| {
        let value = match item {
            Item::Value(value) => plain(value),
            Item::Table(table) => map(table),
            Item::ArrayOfTables(tables) => Plain::List(tables.iter().map(|all| map(all)).collect()),
            Item::None => return None,
        };
        Some((name.to_owned(), value))
    });
    Plain::Map(all.collect::<BTreeMap<_, _>>())
}

fn look(table: &dyn TableLike, above: &mut Path, all: &mut Values) {
    for (name, item) in table.iter() {
        above.push(name.to_owned());
        match item {
            Item::Value(Value::InlineTable(table)) => look(table, above, all),
            Item::Table(table) => look(table, above, all),
            Item::Value(value) => drop(all.insert(above.clone(), plain(value))),
            // One thing, like a list: its tables have no names to tell them by.
            Item::ArrayOfTables(tables) => {
                let list = tables.iter().map(|table| map(table)).collect();
                all.insert(above.clone(), Plain::List(list));
            }
            Item::None => {}
        }
        above.pop();
    }
}

fn find<'t>(table: &'t dyn TableLike, path: &[String]) -> Option<&'t Item> {
    let (name, rest) = path.split_first()?;
    let item = table.get(name)?;
    if rest.is_empty() {
        return Some(item);
    }
    find(item.as_table_like()?, rest)
}

impl Document for Toml {
    fn read(bytes: &[u8]) -> Option<Self> {
        text(bytes)?.parse().ok().map(Self)
    }

    fn values(&self) -> Values {
        let mut all = Values::new();
        look(self.0.as_table(), &mut Vec::new(), &mut all);
        all
    }

    fn take(&mut self, path: &[String], other: &Self) {
        let (Some(item), Some((last, above))) = (find(other.0.as_table(), path), path.split_last())
        else {
            return;
        };
        let mut table: &mut dyn TableLike = self.0.as_table_mut();
        for name in above {
            let below = table.entry(name).or_insert_with(|| {
                let mut table = Table::new();
                table.set_implicit(true);
                Item::Table(table)
            });
            if !below.is_table_like() {
                // What was one value has become a group of them.
                *below = Item::Table(Table::new());
            }
            table = below.as_table_like_mut().expect("it was just made one");
        }
        match (table.get_mut(last), item) {
            // The comment before it and the spaces around it stay.
            (Some(Item::Value(old)), Item::Value(new)) => {
                let decor = old.decor().clone();
                *old = new.clone();
                *old.decor_mut() = decor;
            }
            _ => drop(table.insert(last, item.clone())),
        }
    }

    fn remove(&mut self, path: &[String]) {
        let Some((last, above)) = path.split_last() else {
            return;
        };
        let mut table: &mut dyn TableLike = self.0.as_table_mut();
        for name in above {
            match table.get_mut(name).and_then(Item::as_table_like_mut) {
                Some(below) => table = below,
                None => return,
            }
        }
        table.remove(last);
    }

    fn write(&self) -> Vec<u8> {
        self.0.to_string().into_bytes()
    }
}
