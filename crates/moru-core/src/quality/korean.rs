//! Particles, which have one form after a consonant and another after a
//! vowel, and the way a text addresses its reader.

use std::ops::Range;

use super::Registers;
use crate::placeholder::{Piece, pieces};

/// Particles as `after a consonant`, `after a vowel`, `for either`, the last
/// being how the game writes one behind a value it fills in.
const PAIRS: [(&str, &str, &str); 5] = [
    ("을", "를", "을(를)"),
    ("은", "는", "은(는)"),
    ("이", "가", "이(가)"),
    ("과", "와", "과(와)"),
    ("으로", "로", "(으)로"),
];

/// Other ways to write one for either.
const EITHER: [(&str, usize); 9] = [
    ("을(를)", 0),
    ("를(을)", 0),
    ("은(는)", 1),
    ("는(은)", 1),
    ("이(가)", 2),
    ("가(이)", 2),
    ("과(와)", 3),
    ("와(과)", 3),
    ("(으)로", 4),
];

/// Particles that stand behind a word whatever it ends in, and what things
/// are counted in.
const LEANING: [&str; 20] = [
    "의", "에", "에게", "에서", "께", "께서", "님", "까지", "부터", "마다", "처럼", "보다", "분",
    "초", "시간", "번", "회", "개", "명", "마리",
];
const BEHIND_UNITS: [&str; 14] = [
    "이", "가", "은", "는", "을", "를", "의", "에", "마다", "째", "간", "동안", "만", "씩",
];

/// Whether `text`, a piece of a line, begins with what has no blank before it.
pub(super) fn leans(text: &str) -> bool {
    if EITHER.iter().any(|(either, _)| text.starts_with(either)) {
        return true;
    }
    let end = text.find(|c: char| !matches!(c, '가'..='힣'));
    let word = &text[..end.unwrap_or(text.len())];
    LEANING.iter().any(|own| {
        let rest = word.strip_prefix(own);
        rest.is_some_and(|rest| rest.is_empty() || BEHIND_UNITS.contains(&rest))
    })
}

/// Words that end like a vowel with a wrong particle and are none: `마을`,
/// `수은`, and what a verb such as 짓다, 잇다 or 모으다 becomes, `지을` and
/// `모은`.
const NOT_PARTICLES: [&str; 21] = [
    "가을", "마을", "노을", "고을", "지을", "이을", "나을", "부을", "그을", "저을", "자을", "모을",
    "수은", "지은", "이은", "나은", "부은", "그은", "저은", "자은", "모은",
];

/// Forms no Korean word has, which models write all the same, and the ones
/// they stand for.
const SLIPS: [(&str, &str); 4] = [
    ("내 몰래 ", "나 몰래 "),
    (" 너가 ", " 네가 "),
    ("부습니다", "부숩니다"),
    ("부습니까", "부숩니까"),
];

/// `text` without the slips in it.
pub(super) fn mended(mut text: String) -> String {
    for (slip, right) in SLIPS {
        if text.contains(slip) {
            text = text.replace(slip, right);
        }
    }
    if text.starts_with("너가 ") {
        text.replace_range(.."너".len(), "네");
    }
    text
}

/// How a word sounds at its end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Vowel,
    /// ㄹ, which takes `로` as a vowel does.
    Rieul,
    Consonant,
}

/// What stands right in front of a particle.
#[derive(Clone, Copy)]
enum Before<'t> {
    Nothing,
    Value,
    /// A value that is only the colour of the words behind it. No particle can
    /// follow that, so what looks like one is a word: `%s이 문`, `%s은 주괴`.
    Colour,
    /// The word so far.
    Word(&'t str),
}

/// Where a sentence ends that has lost the full stop of its source.
pub(super) fn lost_stop(source: &str, text: &str) -> Option<usize> {
    const ENDS: [&str; 8] = [
        "니다", "세요", "아요", "어요", "여요", "해요", "예요", "시오",
    ];
    let (source, said) = (source.trim_end(), text.trim_end());
    let stops = source.ends_with('.') && !source.ends_with("..");
    (stops && ENDS.iter().any(|end| said.ends_with(end))).then_some(said.len())
}

/// What tells the values of a text apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which<'t> {
    /// `%s` and `%2$s`, by the places of what is put in.
    Place(usize),
    /// `{0}`, `%player%`.
    Name(&'t str),
}

/// Which of the values given to a text `literal` stands for.
fn which<'t>(literal: &'t str, next: &mut usize) -> Which<'t> {
    let form = literal.strip_prefix('%');
    let Some(form) = form.filter(|form| !form.ends_with('%')) else {
        return Which::Name(literal);
    };
    let place = form.split_once('$').map(|(place, _)| place.parse().ok());
    Which::Place(place.flatten().unwrap_or_else(|| {
        *next += 1;
        *next
    }))
}

/// The values that `source` has right in front of a word, `%sThis door`. Code
/// puts a colour there.
fn colours(source: &str) -> Vec<Which<'_>> {
    let (mut found, mut next, mut last) = (Vec::new(), 0, None);
    for piece in pieces(source) {
        match piece {
            Piece::Value(literal) => last = Some(which(literal, &mut next)),
            Piece::Code(_) => {}
            Piece::Break(_) => last = None,
            Piece::Text(text) => found.extend(last.take().filter(|_| is_coloured(text))),
        }
    }
    found
}

/// Whether the value right in front of `text` is only its colour.
fn is_coloured(text: &str) -> bool {
    /// Words somebody forgot the blank before: `%swas burned`.
    const FORGOTTEN: [&str; 22] = [
        "is", "are", "was", "were", "has", "have", "had", "will", "can", "at", "in", "on", "to",
        "of", "by", "for", "from", "with", "and", "or", "into", "per",
    ];
    let end = text.find(|c: char| !c.is_alphabetic());
    let word = &text[..end.unwrap_or(text.len())];
    if word.is_empty() {
        // Whoever puts `%s` before it with a blank has a sign there.
        return ["This ", "These "]
            .iter()
            .any(|this| text.trim_start().starts_with(this));
    }
    // `%ss` are seconds, and `mB`, `RF` or `km` are units too.
    let is_unit = word.len() <= 3
        && (word.chars().all(char::is_uppercase)
            || !word.contains(['a', 'e', 'i', 'o', 'u', 'y', 'A', 'E', 'I', 'O', 'U', 'Y']));
    !is_unit && word.chars().count() > 1 && !FORGOTTEN.contains(&word)
}

/// The text of each particle that is not the one its word takes, and the one
/// it does take.
pub(super) fn particles(source: &str, text: &str) -> Vec<(Range<usize>, &'static str)> {
    let colours = colours(source);
    let mut next = 0;
    let pieces = pieces(text);
    let mut edits = Vec::new();
    let mut before = Before::Nothing;
    // What stands before the last blank, and where that is.
    let (mut held, mut blank) = (Before::Nothing, 0..0);
    let mut at = 0;
    for (index, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Code(code) => {
                at += code.len();
                // `<powah:wrench>` shows the name of the item.
                if !code.starts_with(['§', '&']) {
                    held = Before::Nothing;
                }
            }
            Piece::Break(literal) => {
                at += literal.len();
                (before, held) = (Before::Nothing, Before::Nothing);
            }
            Piece::Value(literal) => {
                at += literal.len();
                before = match colours.contains(&which(literal, &mut next)) {
                    true => Before::Colour,
                    false => Before::Value,
                };
            }
            Piece::Text(words) => {
                // Whether a word goes on after this piece.
                let joined = pieces[index + 1..].iter().find_map(|next| match next {
                    Piece::Code(_) => None,
                    Piece::Text(text) => Some(text.chars().next().is_some_and(char::is_alphabetic)),
                    Piece::Value(_) | Piece::Break(_) => Some(false),
                });
                let joined = joined.unwrap_or(false);
                let mut start = 0;
                for (from, c) in words.char_indices() {
                    if from < start {
                        continue;
                    }
                    let found = match before {
                        Before::Nothing => {
                            let found = astray(held, &words[from..]);
                            edits.extend(found.map(|_| (blank.clone(), "")));
                            found
                        }
                        _ => wrong(before, &words[from..], joined),
                    };
                    if let Some((length, right)) = found {
                        edits.push((at + from..at + from + length, right));
                        start = from + length;
                        (before, held) = (Before::Nothing, Before::Nothing);
                        continue;
                    }
                    before = if c.is_whitespace() {
                        if !matches!(before, Before::Nothing) {
                            (held, blank) = (before, at + from..at + from);
                        }
                        if c == '\n' {
                            held = Before::Nothing;
                        }
                        blank.end = at + from + c.len_utf8();
                        Before::Nothing
                    } else {
                        let end = from + c.len_utf8();
                        let word = words[..end].rsplit(char::is_whitespace).next();
                        Before::Word(word.unwrap_or_default())
                    };
                }
                at += words.len();
            }
        }
    }
    edits
}

/// `text` with the particle behind each `mark` written for either, as it
/// follows what the mark stands for.
pub(super) fn either(text: &str, mark: char) -> String {
    let mut parts = text.split(mark);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for rest in parts {
        out.push(mark);
        let forms = PAIRS
            .iter()
            .flat_map(|(consonant, vowel, either)| [(consonant, either), (vowel, either)]);
        let particle = forms
            .filter_map(|(form, either)| Some((*either, rest.strip_prefix(*form)?)))
            .find(|(_, after)| ends(after, false));
        match particle {
            Some((either, after)) => out.extend([either, after]),
            None => out.push_str(rest),
        }
    }
    out
}

/// The length of the particle for either `rest` begins with and what it should
/// be, when only a blank keeps it from what stands `before` it: `경비원 은(는)`.
fn astray(before: Before<'_>, rest: &str) -> Option<(usize, &'static str)> {
    let end = match before {
        Before::Nothing | Before::Colour => return None,
        Before::Value => None,
        // Behind `나무는` or a comma it stands for something that isn't there.
        Before::Word(word) if word.ends_with(['는', '를', ',', '.', ':', ';', '!', '?']) => {
            return None;
        }
        Before::Word(word) => sound(word),
    };
    let (form, pair) = EITHER.iter().find(|(form, _)| rest.starts_with(form))?;
    let right = end.map_or(PAIRS[*pair].2, |end| choose(*pair, end));
    Some((form.len(), right))
}

/// The length of the particle `rest` begins with and what it should be, when
/// it should be something else.
fn wrong(before: Before<'_>, rest: &str, joined: bool) -> Option<(usize, &'static str)> {
    let word = match before {
        Before::Nothing => return None,
        Before::Colour => {
            // What moru 2.1 and 2.2 made of these words.
            const WORDS: [(&str, &str); 3] =
                [("이(가) ", "이"), ("은(는) ", "은"), ("과(와)", "와")];
            const GO: [&str; 6] = ["볼까", "볼게", "봐요", "보자", "보세요", "봅시다"];
            let &(form, word) = WORDS.iter().find(|(form, _)| rest.starts_with(form))?;
            let after = &rest[form.len()..];
            let goes = word == "이" && GO.iter().any(|see| after.starts_with(see));
            return Some((form.trim_end().len(), if goes { "가" } else { word }));
        }
        Before::Value => {
            // The game cannot choose for us, so both forms have to stand.
            if EITHER.iter().any(|(form, _)| rest.starts_with(form)) {
                return None;
            }
            return PAIRS.iter().find_map(|(consonant, vowel, either)| {
                let form = [consonant, vowel].into_iter().find(|form| {
                    rest.strip_prefix(**form)
                        .is_some_and(|after| ends(after, joined))
                })?;
                Some((form.len(), *either))
            });
        }
        Before::Word(word) => word,
    };
    let end = sound(word)?;
    if let Some((form, pair)) = EITHER.iter().find(|(form, _)| rest.starts_with(form)) {
        return Some((form.len(), choose(*pair, end)));
    }
    if let Some(after) = rest.strip_prefix("(이)")
        && after.chars().next().is_some_and(is_syllable)
    {
        return Some(("(이)".len(), if end == End::Vowel { "" } else { "이" }));
    }
    if rest.starts_with("으로") && end != End::Consonant {
        return Some(("으로".len(), "로"));
    }
    // Too many words end in `이`, `가`, `과` or `로` to tell, and `먹는` or
    // `있는` are right though they look like a wrong `은`.
    let (form, pair) = [("을", 0), ("를", 0), ("은", 1), ("와", 3)]
        .into_iter()
        .find(|(form, _)| rest.starts_with(form))?;
    let right = choose(pair, end);
    // Two syllables are more often a word or a person of their own.
    let syllables = word.chars().rev().take_while(|c| is_syllable(*c)).count();
    if matches!(form, "을" | "은") && syllables == 1 {
        return None;
    }
    let last = word.chars().next_back()?;
    let whole: String = [last, form.chars().next()?].iter().collect();
    let known = NOT_PARTICLES.contains(&whole.as_str());
    (right != form && ends(&rest[form.len()..], joined) && !known).then_some((form.len(), right))
}

fn choose(pair: usize, end: End) -> &'static str {
    let (consonant, vowel, _) = PAIRS[pair];
    match end {
        End::Consonant => consonant,
        End::Rieul if pair != 4 => consonant,
        _ => vowel,
    }
}

/// Whether a word ends where `after` begins.
fn ends(after: &str, joined: bool) -> bool {
    after
        .chars()
        .next()
        .map_or(!joined, |c| !c.is_alphanumeric())
}

fn is_syllable(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// How `word` sounds at its end, when that is certain.
fn sound(word: &str) -> Option<End> {
    let last = word.chars().next_back()?;
    if is_syllable(last) {
        return Some(match (last as u32 - '가' as u32) % 28 {
            0 => End::Vowel,
            8 => End::Rieul,
            _ => End::Consonant,
        });
    }
    match last {
        '1' | '7' | '8' => Some(End::Rieul),
        '0' | '3' | '6' => Some(End::Consonant),
        '2' | '4' | '5' | '9' => Some(End::Vowel),
        // 퍼센트, unless a name such as `%player%` ends here.
        '%' => word[..word.len() - 1]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_ascii_digit())
            .then_some(End::Vowel),
        // Read letter by letter, and only L, M, N and R end in a consonant.
        // With a vowel in it, it may be read as a word.
        'A'..='Z' => {
            let letters: Vec<char> = word
                .chars()
                .rev()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            let spelled = (2..=4).contains(&letters.len())
                && letters.iter().all(char::is_ascii_uppercase)
                && !(matches!(last, 'L' | 'M' | 'N' | 'R')
                    && letters.iter().any(|c| "AEIOU".contains(*c)));
            spelled.then_some(match last {
                'L' | 'R' => End::Rieul,
                'M' | 'N' => End::Consonant,
                _ => End::Vowel,
            })
        }
        _ => None,
    }
}

const POLITE: [&str; 4] = ["요", "죠", "시오", "십쇼"];

/// Ends of sentences without politeness that no noun has.
const PLAIN: [&str; 50] = [
    "한다", "된다", "는다", "이다", "있다", "없다", "았다", "었다", "였다", "했다", "겠다", "같다",
    "좋다", "싶다", "않다", "많다", "니라", "간다", "온다", "준다", "진다", "킨다", "린다", "하라",
    "마라", "어라", "아라", "거라", "해라", "하자", "거야", "이야", "잖아", "했어", "있어", "없어",
    "됐어", "겠어", "같아", "할게", "을게", "는군", "구나", "봐", "줘", "을걸", "할걸", "는걸",
    "을래", "할래",
];

fn is_polite(word: &str) -> bool {
    // `합니다` and `입니까`, but not `아니다`.
    let formal = ["니다", "니까"].iter().any(|end| {
        word.strip_suffix(end)
            .and_then(|stem| stem.chars().next_back())
            .is_some_and(|c| is_syllable(c) && (c as u32 - '가' as u32) % 28 == 17)
    });
    formal || POLITE.iter().any(|end| word.ends_with(end))
}

/// `말랐다`, `갔다`: no noun ends like a past.
fn is_past(word: &str) -> bool {
    word.strip_suffix('다')
        .and_then(|stem| stem.chars().next_back())
        .is_some_and(|c| is_syllable(c) && (c as u32 - '가' as u32) % 28 == 20)
}

/// The first polite and the first plain end of a sentence in `text`. A quote
/// may well speak another way than the text around it.
pub(super) fn registers(text: &str) -> Registers<'_> {
    if text.contains(['"', '“', '”', '「', '\'', '‘', '’']) {
        return (None, None);
    }
    let (mut polite, mut plain) = (None, None);
    for sentence in text.split_inclusive(['.', '!', '?', '\n', '。', '…']) {
        let word = sentence
            .trim_end_matches(|c: char| !c.is_alphanumeric())
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default();
        if is_polite(word) {
            polite.get_or_insert(word);
        } else if is_past(word) || PLAIN.iter().any(|end| word.ends_with(end)) {
            plain.get_or_insert(word);
        }
    }
    (polite, plain)
}
