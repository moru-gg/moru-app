//! What a button has room for, as far as its own words tell: whoever made it
//! made it wide enough for them. The game cuts off or slides what is longer.

use crate::font::advance;
use crate::placeholder::plain;
use crate::script::Script;

/// Pixels that are left beside the words of a button.
const SPARE: u32 = 12;
/// The narrowest button with a word on it.
const LEAST: u32 = 45;

/// How many letters of `locale` go on a button that says `source`.
pub fn room(locale: &str, source: &str) -> usize {
    ((width(source) + SPARE).max(LEAST) / letter(locale)) as usize
}

/// How many letters of `locale` are as wide as `text`, whose blanks and small
/// letters take less than one.
pub fn letters(locale: &str, text: &str) -> usize {
    width(text).div_ceil(letter(locale)) as usize
}

fn width(text: &str) -> u32 {
    plain(text).chars().map(advance).sum()
}

fn letter(locale: &str) -> u32 {
    advance(match Script::of(locale) {
        Some(Script::Hangul) => '가',
        Some(Script::Han | Script::Kana) => '字',
        _ => 'e',
    })
}
