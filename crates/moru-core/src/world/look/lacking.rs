//! Which letters of a translation the map's fonts don't have, where it stands
//! in them.

use std::borrow::Cow;

use super::fonts::Fonts;
use super::sketch::{InFont, Which};
use crate::world::text::Answers;

/// A line of a language file: the map's own words, and the translation.
type Line<'l> = dyn Fn(&str) -> Option<(&'l str, &'l str)> + 'l;

/// Tell `found` of the words among `in_fonts` whose translation has letters
/// that their font doesn't have, with those, each once. What the map's own
/// words lack there too is no fault of a translation.
pub(in crate::world) fn lacking<'f>(
    fonts: &Fonts,
    in_fonts: &'f [InFont],
    (answers, line): (Option<&Answers>, &Line<'_>),
    found: &mut dyn FnMut(&'f InFont, String),
) {
    for words in in_fonts {
        if !fonts.has_boxes(&words.font) {
            continue;
        }
        let (own, new) = match &words.words {
            Which::Piece {
                site,
                unit,
                loose,
                line,
                piece,
            } => {
                let new = answers.and_then(|answers| answers.of(unit, *site, *loose));
                let new = new.and_then(|mut new| new.get_mut(*line)?.texts.get_mut(*piece)?.take());
                let Some(new) = new else { continue };
                let own = unit.lines[*line][*piece].text().unwrap_or_default();
                (own, Cow::Owned(new))
            }
            Which::Line(key) => match line(key) {
                Some((own, new)) => (own, Cow::Borrowed(new)),
                None => continue,
            },
        };
        let mut letters = fonts.lacks(&words.font, &new);
        letters.retain(|letter| !own.contains(letter));
        if !letters.is_empty() {
            found(words, letters);
        }
    }
}
