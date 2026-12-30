//! Which version of a pack somebody means who writes it down. Hardly anybody
//! writes it as its maker does: `V3.9.17`, `1.8.1-CF`, `1.20.1 - 92.5.0`.

use std::cmp::{Ordering, Reverse};

use super::{Channel, Release};

/// The numbers of a version without zeros at the end, and what clings to them.
#[derive(PartialEq, Eq)]
struct Numbers {
    all: Vec<u64>,
    /// `hf` of `4.0.1hf`.
    tail: String,
}

/// The first in `text` that is not merely the game's own version. A number
/// alone may be a part of the name, as in `All the Mods 10-4.14`, so one with
/// dots goes before it.
fn numbers(text: &str, games: &[String]) -> Option<Numbers> {
    let is_number = |letter: char| letter.is_ascii_digit() || letter == '.';
    let (mut rest, mut alone) = (text, None);
    while let Some(start) = rest.find(|letter: char| letter.is_ascii_digit()) {
        rest = &rest[start..];
        let end = rest.find(|letter| !is_number(letter));
        let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        let number = number.trim_end_matches('.');
        if games.iter().any(|game| game == number) {
            continue;
        }
        if number.contains('.') {
            return read(number, after);
        }
        alone = alone.or(Some((number, after)));
    }
    let (number, after) = alone?;
    read(number, after)
}

fn read(number: &str, after: &str) -> Option<Numbers> {
    let all = number.split('.').map(|part| part.parse().ok());
    let mut all: Vec<u64> = all.collect::<Option<_>>()?;
    while all.len() > 1 && all.last() == Some(&0) {
        all.pop();
    }
    let word = after.find(|letter: char| !letter.is_ascii_alphanumeric());
    let tail = after[..word.unwrap_or(after.len())].to_ascii_lowercase();
    Some(Numbers { all, tail })
}

/// A version as its maker has written it down.
#[derive(Clone, Copy)]
pub struct Written<'a> {
    pub name: &'a str,
    pub games: &'a [String],
    pub is_finished: bool,
}

/// The one of `all`, the newest first, that somebody calls `name`. A finished
/// one with the same numbers will do where none is called that exactly.
pub fn version_called<'r, T>(
    name: &str,
    all: &'r [T],
    about: impl Fn(&T) -> Written,
) -> Option<&'r T> {
    let games = all.iter().flat_map(|one| about(one).games.iter().cloned());
    let games: Vec<String> = games.collect();
    let wanted = numbers(name, &games)?;
    let fits = all.iter().enumerate().filter_map(|(at, one)| {
        let written = about(one);
        let numbers = numbers(written.name, &games)?;
        let is_same = numbers.tail == wanted.tail;
        (numbers.all == wanted.all).then_some((is_same, written.is_finished, Reverse(at)))
    });
    let (.., Reverse(best)) = fits.max()?;
    Some(&all[best])
}

/// Which of two versions of a pack for this version of the game came first, as
/// different people have written them down. None when one of them says nothing
/// that could be told.
pub fn version_order(one: &str, other: &str, game: &str) -> Option<Ordering> {
    let games = [game.to_owned()];
    Some(numbers(one, &games)?.all.cmp(&numbers(other, &games)?.all))
}

impl Release {
    /// The one of `all`, the newest first, that somebody calls `name`.
    pub fn called<'r>(name: &str, all: &'r [Self]) -> Option<&'r Self> {
        version_called(name, all, |release| Written {
            name: &release.name,
            games: &release.games,
            is_finished: release.channel == Channel::Release,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Item;
    use crate::sites::Site;

    fn releases(names: &[&str]) -> Vec<Release> {
        let release = |name: &&str| Release {
            item: Item {
                site: Site::Modrinth,
                project: "pack".to_owned(),
                version: Some((*name).to_owned()),
            },
            name: (*name).to_owned(),
            games: vec!["1.20.1".to_owned()],
            loaders: Vec::new(),
            loader_version: None,
            channel: if name.contains("alpha") {
                Channel::Alpha
            } else {
                Channel::Release
            },
            published: 0,
            downloads: 0,
            bytes: 0,
            file: None,
            needs: Vec::new(),
        };
        names.iter().map(release).collect()
    }

    /// As people wrote them down on moru.gg, and as the makers call them.
    #[test]
    fn a_version_is_found_however_somebody_wrote_it() {
        let found = |name: &str, all: &[&str]| {
            let all = releases(all);
            Release::called(name, &all).map(|release| release.name.clone())
        };
        let same = [
            ("4.3.0", vec!["v4.3.0", "v4.2.0"], "v4.3.0"),
            ("V3.9.17", vec!["v3.9.17hf", "3.9.17"], "3.9.17"),
            ("4.0.1hf", vec!["v4.0.1", "v4.0.1hf"], "v4.0.1hf"),
            ("1.8.1-CF", vec!["1.8.2", "1.8.1"], "1.8.1"),
            ("1.7.41-CF", vec!["1.7.41b"], "1.7.41b"),
            ("4.1.5A", vec!["4.1.5B", "4.1.5a"], "4.1.5a"),
            ("3.2.2(v3)", vec!["3.2.2"], "3.2.2"),
            ("3.1.2(2차수정)", vec!["3.1.2"], "3.1.2"),
            ("1.20.1 - 92.5.0", vec!["1.20.1-92.5.0"], "1.20.1-92.5.0"),
            ("10.2.0\"", vec!["10.2.0"], "10.2.0"),
            (
                "5",
                vec!["Modrinth!-v5.0.5", "Modrinth!-v5"],
                "Modrinth!-v5",
            ),
            ("2.0", vec!["2.0.0-alpha", "2.0.0"], "2.0.0"),
            ("7", vec!["7.0.0", "7.0"], "7.0.0"),
            // As moru.gg calls the versions of All the Mods 10.
            ("10-4.13", vec!["4.14", "4.13"], "4.13"),
            ("4.13", vec!["10-4.14", "10-4.13"], "10-4.13"),
        ];
        for (name, all, right) in same {
            assert_eq!(found(name, &all).as_deref(), Some(right), "{name}");
        }
        // The game's own version, and words, say nothing.
        for name in ["1.20.1", "unknown", "", "18"] {
            assert_eq!(found(name, &["17", "1.20.1-3.0"]), None, "{name}");
        }
    }

    #[test]
    fn two_who_write_it_differently_can_mean_the_same() {
        let order = |one, other| version_order(one, other, "1.20.1");
        assert_eq!(order("1.8.1-CF", "v1.8.1"), Some(Ordering::Equal));
        assert_eq!(order("4.3", "4.3.0"), Some(Ordering::Equal));
        assert_eq!(order("v4.2.0", "4.10.1"), Some(Ordering::Less));
        assert_eq!(order("1.20.1 - 92.5.0", "51.0.0"), Some(Ordering::Greater));
        assert_eq!(order("1.20.1", "4.3.0"), None);
    }
}
