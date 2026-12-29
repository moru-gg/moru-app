//! Which of two versions of a pack came first, as far as their names say:
//! `1.8.1-CF`, `2-1.2.2.1`, `1.20.1-5.2b`, `16.1.0-alpha.2 for 26.4.1`. In
//! the lists of 120 packs' makers one pair in fifty comes out the wrong way
//! round, mostly where they have two lines of versions side by side or have
//! begun to count again.

use std::cmp::Ordering;
use std::iter;

/// Some makers count in these, and `alpha` and `beta` come before a release.
const GREEK: [&str; 24] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi",
    "psi", "omega",
];

/// Which of two versions came first. `None`: their names don't say.
pub(crate) fn order(one: &str, other: &str) -> Option<Ordering> {
    let (one, other) = (one.to_lowercase(), other.to_lowercase());
    let (one, other) = (read(&one)?, read(&other)?);
    let games = one.game.zip(other.game);
    let games = games.map_or(Ordering::Equal, |(one, other)| by_parts(one, other));
    if games.is_ne() {
        return Some(games);
    }
    let numbers = match (one.number, other.number) {
        (None, None) => Ordering::Equal,
        (one, other) => by_parts(one?, other?),
    };
    let series = one.series.cmp(&other.series);
    let marks = || by_marks(&one.after, &other.after);
    Some(series.then(numbers).then_with(marks))
}

/// What a version says of when it came.
struct Read<'v> {
    /// The version of the game it is for, where it is more than that.
    game: Option<&'v str>,
    series: Series,
    /// None where words count: `1.20.1 ETA 3`.
    number: Option<&'v str>,
    after: Vec<Mark<'v>>,
}

/// `B17.1` came before `6.1`, whatever its number.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Series {
    Alpha,
    Beta,
    Release,
}

/// What stands behind the number.
enum Mark<'v> {
    /// `1.2-rc` came before `1.2`.
    Early(usize),
    /// Nothing more.
    End,
    /// `1.2b` came after it, and so did `1.2 hotfix`.
    Late(char),
    Number(&'v str),
}

/// A number with its dots, or a word.
struct Token<'v> {
    text: &'v str,
    /// It follows the one before without anything between them.
    clings: bool,
}

impl Token<'_> {
    fn is_number(&self) -> bool {
        self.text
            .starts_with(|letter: char| letter.is_ascii_digit())
    }
}

/// How long the number is that `text` starts with. A dot belongs to it only
/// between two digits.
fn number_at(text: &str) -> usize {
    let bytes = text.as_bytes();
    let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut end = 0;
    while is_digit(end) || bytes.get(end) == Some(&b'.') && is_digit(end + 1) {
        end += 1;
    }
    end
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut all = Vec::new();
    let (mut rest, mut clings) = (text, false);
    while let Some(first) = rest.chars().next() {
        let length = if first.is_ascii_digit() {
            number_at(rest)
        } else if first.is_alphabetic() {
            let end = rest.find(|letter: char| !letter.is_alphabetic());
            end.unwrap_or(rest.len())
        } else {
            (rest, clings) = (&rest[first.len_utf8()..], false);
            continue;
        };
        let (text, after) = rest.split_at(length);
        all.push(Token { text, clings });
        (rest, clings) = (after, true);
    }
    all
}

/// Whether the game has versions like this one.
fn is_of_game(number: &str) -> bool {
    let mut parts = number.split('.').map(|part| part.parse().unwrap_or(0));
    let is_known = matches!(
        (parts.next(), parts.next()),
        (Some(1), Some(7..=21)) | (Some(26..=29), Some(_))
    );
    is_known && parts.nth(1).is_none()
}

/// What a word says of when the version came. Most say nothing, like `CF`.
fn mark(word: &str) -> Option<Mark<'_>> {
    Some(match word {
        "dev" | "snapshot" | "test" => Mark::Early(0),
        "pre" | "prerelease" | "preview" => Mark::Early(GREEK.len() + 1),
        "rc" => Mark::Early(GREEK.len() + 2),
        // After every letter.
        "hotfix" | "hf" | "fix" | "patch" | "bugfix" => Mark::Late(char::MAX),
        _ => Mark::Early(1 + GREEK.iter().position(|letter| *letter == word)?),
    })
}

fn read(version: &str) -> Option<Read<'_>> {
    let all = tokens(version);
    let word = |at: usize| {
        let token = all.get(at).filter(|token| !token.is_number());
        token.map_or("", |token| token.text)
    };
    let before = |at: usize| at.checked_sub(1).map_or("", word);
    let counts_in_words = |game: usize| GREEK.contains(&word(game + 1));
    let numbers = (0..all.len()).filter(|&at| all[at].is_number());
    let numbers: Vec<usize> = numbers.collect();
    // `[MC1.20.1]`, `for 26.4.1`, `1.20MC-2.4`
    let is_said = |at: usize| {
        let clings = all.get(at + 1).is_some_and(|next| next.clings);
        matches!(before(at), "mc" | "minecraft" | "for") || clings && word(at + 1) == "mc"
    };
    // `1.20.1-5.2b`, but not `1.12 hotfix 3`
    let leads = |first: usize| {
        let has_own = numbers.get(1).is_some_and(|&next| {
            let mut between = (first + 1..next).filter_map(|at| mark(word(at)));
            between.next().is_none()
        });
        has_own || counts_in_words(first)
    };
    let could_be = |at: &usize| is_of_game(all[*at].text);
    let said = numbers.iter().copied().filter(could_be);
    let first = numbers.first().copied().filter(could_be);
    let game = said.clone().find(|&at| is_said(at));
    let game = game.or(first.filter(|&at| leads(at)));

    let mut own = numbers.iter().copied().filter(|&at| Some(at) != game);
    let number = match game.is_some_and(counts_in_words) {
        true => None,
        // The 2 of `2-1.2.2.1` is of the pack's name.
        false => {
            let dotted = own.clone().find(|&at| all[at].text.contains('.'));
            Some(dotted.or_else(|| own.next())?)
        }
    };
    let series = number.map_or(Series::Release, |at| match (before(at), all[at].clings) {
        ("alpha", _) | ("a", true) => Series::Alpha,
        ("beta", _) | ("b", true) => Series::Beta,
        _ => Series::Release,
    });
    let start = number.or(game)? + 1;
    let after = all.iter().enumerate().skip(start);
    let after = after.filter_map(|(at, token)| {
        let mut letters = token.text.chars();
        match (letters.next()?, letters.next()) {
            _ if Some(at) == game => None,
            _ if token.is_number() => Some(Mark::Number(token.text)),
            (letter, None) if token.clings || at == start => Some(Mark::Late(letter)),
            _ => mark(token.text),
        }
    });
    Some(Read {
        game: game.map(|at| all[at].text),
        series,
        number: number.map(|at| all[at].text),
        after: after.collect(),
    })
}

/// `1.9` came before `1.10`, `4.3` is `4.3.0`, and `1.04` came before `1.2`.
fn by_parts(one: &str, other: &str) -> Ordering {
    let (mut one, mut other) = (one.split('.'), other.split('.'));
    loop {
        let (one, other) = match (one.next(), other.next()) {
            (None, None) => return Ordering::Equal,
            (one, other) => (one.unwrap_or(""), other.unwrap_or("")),
        };
        let bare = |part: &'_ str| part.trim_start_matches('0').len();
        let (size, other_size) = (bare(one), bare(other));
        let (end, other_end) = (&one[one.len() - size..], &other[other.len() - other_size..]);
        let is_decimal =
            size > 0 && other_size > 0 && (size < one.len() || other_size < other.len());
        let order = match end == other_end {
            true => Ordering::Equal,
            false if is_decimal => one.cmp(other),
            false => (size, end).cmp(&(other_size, other_end)),
        };
        if order.is_ne() {
            return order;
        }
    }
}

impl Mark<'_> {
    fn order(&self, other: &Self) -> Ordering {
        let place = |mark: &Self| match mark {
            Mark::Early(word) => (0, *word),
            Mark::End => (1, 0),
            Mark::Late(letter) => (2, *letter as usize),
            Mark::Number(_) => (3, 0),
        };
        match (self, other) {
            (Mark::Number(one), Mark::Number(other)) => by_parts(one, other),
            (one, other) => place(one).cmp(&place(other)),
        }
    }
}

fn by_marks(one: &[Mark], other: &[Mark]) -> Ordering {
    let longest = one.len().max(other.len());
    let then_ends = |marks| Iterator::chain(marks, iter::repeat(&Mark::End));
    let pairs = then_ends(one.iter()).zip(then_ends(other.iter()));
    let orders = pairs.take(longest).map(|(one, other)| one.order(other));
    orders.fold(Ordering::Equal, Ordering::then)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As packs' makers have written them on CurseForge and Modrinth, and as
    /// people have on moru.gg.
    #[test]
    fn versions_come_in_the_order_their_makers_brought_them_out() {
        for older_first in [
            // COBBLEVERSE
            &[
                "1.7.41-CF",
                "1.7.41b",
                "1.7.42",
                "1.8",
                "1.8.1-CF",
                "1.8.2-CF",
            ][..],
            // Prominence II
            &[
                "2.7.7hf", "3.1.1", "3.9.17", "3.9.17hf", "3.9.18", "4.0.1", "4.0.1hf",
            ],
            // Craft to Exile 2, whose own 2 stands in front
            &[
                "2-0.9.4", "2-0.9.4b", "2-0.9.5", "1.0.7", "2-1.1.3", "2-2.0.1", "2-2.1.4",
            ],
            // MC Eternal 2
            &["2-1.04.5", "2-1.04.6", "2-1.2.1.5", "2-1.2.2.0"],
            // FTB Skies 2: its versions could be those of the game
            &["2 1.19.0", "2 1.20.0", "2 1.20.1", "2 1.21.1", "2 1.26.2"],
            // Better MC and Medieval MC, behind the version of the game
            &[
                "1.20.1 v32.5",
                "1.20.1 v41",
                "1.20.1 v41 HF",
                "1.20.1 v64.2",
                "1.20.1 v66",
            ],
            &["1.16.5-5.2", "1.16.5-5.2b", "1.20.1-1.9", "1.20.1-2.0"],
            &[
                "2 MC 1.21.1-1.9.0",
                "2 MC 1.21.1-2.0.0",
                "2 MC 1.21.1-6.4.0",
            ],
            &[
                "0.85[MC1.16.5]",
                "0.85a[MC1.16.5]",
                "1.6 [MC1.16.5]",
                "1.16 [MC1.16.5]",
            ],
            &["1.20MC-1.9", "1.20MC-2.3", "1.20MC-2.4"],
            // Fabulously Optimized
            &[
                "16.0.0-alpha.3 for 26.4",
                "16.0.0-beta.1 for 26.4",
                "16.0.0 for 26.4",
                "16.1.0-alpha.2 for 26.4.1",
            ],
            // Star Technology counts in Greek
            &[
                "1.20.1 DELTA HOTFIX 4",
                "1.20.1 EPSILON",
                "1.20.1 ETA 3",
                "1.20.1 ETA 3 HOTFIX 2",
                "1.20.1 THETA",
            ],
            // Cursed Walking
            &[
                "1.20.1 Version 3 - Public Beta 1",
                "1.20.1 Version 3 - Public Beta 2",
                "1.20.1 Version 3",
            ],
            // The Winter Rescue
            &[
                "0.5.6-rc1",
                "0.5.6-rc2",
                "0.5.6-rc2-hf2",
                "0.5.6-rc2-hf9",
                "0.5.6",
            ],
            // Mystical Block, Industrial Village, Ascendra, DawnCraft
            &["1.8a", "1.9", "1.9a", "1.10"],
            &["2.5.2a", "2.5.3", "2.5.3a", "2.6"],
            &["8.9", "8.9fix", "8.9fix2", "8.10"],
            &["2.0.4 beta", "2.0.4", "2.0.4_f", "2.0.11"],
            // Contained Opolis, Mechanical Mastery, Tensura: a whole series of betas
            &["Contained-B9.0", "Contained-B9.1", "3.5", "3.7"],
            &[
                "Mechanical Mastery-b1.0.9",
                "Mechanical Mastery-b1.0.12",
                "Mechanical Mastery-r1.0.6",
            ],
            &["Tensura Neo Otherworld-BETA9.7", "1.0.4", "1.0.5"],
            // Prodigium Reforged reads its last part as a decimal
            &["4.2.04156", "4.2.04159", "4.2.0426"],
            &["1.1.1e", "1.1.1f", "1.1.2"],
            &[
                "3.0-alpha",
                "3.0-beta1",
                "3.0-beta2",
                "3.0-pre1",
                "3.0-rc1",
                "3.0",
                "3.0 hotfix 1",
                "3.0 hotfix 2",
            ],
            &["1.12", "1.12 hotfix 2", "1.12 hotfix 3", "1.12.1"],
        ] {
            for (at, older) in older_first.iter().enumerate() {
                assert_eq!(order(older, older), Some(Ordering::Equal), "{older}");
                for newer in &older_first[at + 1..] {
                    assert_eq!(
                        order(older, newer),
                        Some(Ordering::Less),
                        "{older} < {newer}"
                    );
                    assert_eq!(
                        order(newer, older),
                        Some(Ordering::Greater),
                        "{newer} > {older}"
                    );
                }
            }
        }
    }

    #[test]
    fn one_version_may_be_written_in_many_ways() {
        for (one, other) in [
            ("1.8.1-CF", "1.8.1"),
            ("4.3", "4.3.0"),
            ("4.01.2", "4.1.2"),
            ("1.20.1 - 92.5.0", "92.5.0"),
            ("2-2.1.4", "2.1.4"),
            ("1.5.7-curseforge", "1.5.7"),
            ("0.2.1-bap", "0.2.1"),
        ] {
            assert_eq!(order(one, other), Some(Ordering::Equal), "{one} = {other}");
        }
    }

    #[test]
    fn some_names_say_nothing() {
        for (one, other) in [
            ("unknown", "3.0.5"),
            ("epicfight edition", "2.2.1"),
            ("10 HOTFIX 4", "1.20.1 EPSILON"),
            ("[MC1.20.1]", "1.0"),
            ("", "1.0"),
        ] {
            assert_eq!(order(one, other), None, "{one} and {other}");
            assert_eq!(order(other, one), None, "{other} and {one}");
        }
    }
}
