//! Pictures with words in them: what the file calls one, and how the mod is
//! told to draw it.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Serialize, Serializer};
use serde_json::{Map, Number, Value};

use crate::archive;
use crate::scanner::overrides;

/// By path, and there one for each original: a mod's picture may be another
/// one in another version.
pub type Pictures = BTreeMap<String, Vec<Recipe>>;

/// Pictures in one translation.
pub const MAX_PICTURES: usize = 2000;
pub const MAX_LETTERS: usize = 4000;
/// Originals of one picture.
const MAX_ORIGINALS: usize = 8;
const MAX_PIECES: usize = 200;
const MAX_NAME: usize = 204;

/// All that is cut out of a text: control characters but line breaks.
static UNSEEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x00-\x09\x0b-\x1f\x7f-\x9f]").expect("the pattern compiles"));

/// Where a picture lies for the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PicturePlace<'p> {
    /// `None` for one of a menu, which the game reads from its own folder.
    pub namespace: Option<&'p str>,
    /// Below the assets of the namespace, or the path in the game folder in
    /// small letters.
    pub name: Cow<'p, str>,
}

impl<'p> PicturePlace<'p> {
    /// That of the picture a scan calls `path`; `None` when the game can't
    /// open it.
    pub fn of(path: &'p str) -> Option<Self> {
        if let Some(asset) = overrides::asset(path) {
            let (namespace, name) = asset.split_once('/')?;
            return (can_open(namespace) && can_open(name)).then_some(PicturePlace {
                namespace: Some(namespace),
                name: Cow::Borrowed(name),
            });
        }
        // What a mod has beside its assets, as its logo, nobody asks for.
        let is_loose = archive::split_member(path).is_none();
        let is_name = |c: char| !c.is_control() && !"\\:*?\"<>|".contains(c);
        let can_be = is_loose && path.len() <= MAX_NAME && path.chars().all(is_name);
        can_be.then(|| PicturePlace {
            namespace: None,
            name: Cow::Owned(path.to_lowercase()),
        })
    }
}

/// Whether the game takes this as a part of an asset's name.
fn can_open(name: &str) -> bool {
    let is_plain = |c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'/' | b'-');
    let is_step = |step: &str| !matches!(step, "" | "." | "..");
    name.len() <= MAX_NAME && name.bytes().all(is_plain) && name.split('/').all(is_step)
}

/// How the words in a picture are drawn in another language. What is in it
/// only the crate `moru-recipe` knows, which the mod has as well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    /// The SHA-256 of the only file it is for.
    of: String,
    json: Map<String, Value>,
}

impl Serialize for Recipe {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.json.serialize(to)
    }
}

impl Recipe {
    /// Of what `moru-recipe` writes. `None` for more than the mod would draw.
    pub(super) fn new(recipe: &impl Serialize) -> Option<Self> {
        // By way of its text: a number has no more digits there than it needs.
        let json = serde_json::to_string(recipe).ok()?;
        Recipe::read(tidy(serde_json::from_str(&json).ok()?))
    }

    pub(super) fn read(json: Value) -> Option<Self> {
        let Value::Object(json) = json else {
            return None;
        };
        let of = json.get("of")?.as_str()?;
        let is_hash = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let pieces = json.get("pieces")?.as_array()?;
        let is_short = |piece: &Value| {
            let text = |name| piece.get(name).and_then(Value::as_str).unwrap_or_default();
            let count = |name| text(name).chars().count();
            count("was") <= MAX_LETTERS && count("text") <= MAX_LETTERS
        };
        let is_right = of.len() == 64
            && of.bytes().all(is_hash)
            && (1..=MAX_PIECES).contains(&pieces.len())
            && pieces.iter().all(is_short);
        let of = of.to_owned();
        is_right.then_some(Recipe { of, json })
    }

    pub fn of(&self) -> &str {
        &self.of
    }

    /// Adds it to those of the same picture, if there is none for this
    /// original yet. False when there are too many.
    pub(super) fn add_to(self, all: &mut Vec<Recipe>) -> bool {
        if all.iter().any(|other| other.of == self.of) {
            return true;
        }
        let has_room = all.len() < MAX_ORIGINALS;
        if has_room {
            all.push(self);
        }
        has_room
    }
}

/// Without what says nothing: no line around the letters, no text, a whole
/// number's `.0`.
fn tidy(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields.into_iter().map(|(name, value)| (name, tidy(value)));
            let says = |name: &str, value: &Value| {
                !(value.is_null()
                    || name == "coarse" && value == false
                    || name == "text" && value == "")
            };
            Value::Object(fields.filter(|(name, value)| says(name, value)).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(tidy).collect()),
        Value::String(text) => Value::String(UNSEEN.replace_all(&text, "").into_owned()),
        Value::Number(number) => {
            let whole = number.as_f64().filter(|number| number.fract() == 0.0);
            #[allow(clippy::cast_possible_truncation)]
            let whole = whole.map(|number| Number::from(number as i64));
            Value::Number(whole.unwrap_or(number))
        }
        other => other,
    }
}
