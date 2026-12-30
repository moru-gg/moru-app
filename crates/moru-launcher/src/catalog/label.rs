//! CurseForge has no versions, only files: `Jade-1.20.1-Forge-11.13.3.jar`,
//! `All the Mods 10-4.14.zip`. What of such a name is the version is told in
//! the same way as moru.gg does it.

use std::collections::HashMap;

/// What a maker calls one of his files.
#[derive(Clone, Copy)]
pub(super) struct Named<'n> {
    pub file: &'n str,
    /// On its page. Often the same.
    pub shown: &'n str,
    /// The versions of the game it is for.
    pub games: &'n [String],
}

impl<'n> Named<'n> {
    /// What to call its version: the maker's whole name where that says none.
    pub fn version(self) -> &'n str {
        let version = version_in(self.file, self.games);
        let version = version.or_else(|| version_in(self.shown, self.games));
        version.unwrap_or_else(|| self.whole())
    }

    fn whole(self) -> &'n str {
        match bare(self.shown) {
            "" => bare(self.file),
            shown => shown,
        }
    }
}

/// What to call the versions of one project. Several that would be called the
/// same keep their whole names, or nobody could tell them apart.
pub(super) fn versions(files: &[Named]) -> Vec<String> {
    let mut times: HashMap<&str, usize> = HashMap::with_capacity(files.len());
    for file in files {
        *times.entry(file.version()).or_default() += 1;
    }
    let called = files.iter().map(|file| match file.version() {
        version if times[version] == 1 => version,
        _ => file.whole(),
    });
    called.map(str::to_owned).collect()
}

/// A name without the kind of its file.
fn bare(name: &str) -> &str {
    let name = name.trim();
    let end = name.len().saturating_sub(4);
    let is_file = name.get(end..).is_some_and(|kind| {
        let mut kinds = [".jar", ".zip"].into_iter();
        kinds.any(|one| one.eq_ignore_ascii_case(kind))
    });
    if is_file { &name[..end] } else { name }
}

/// The last number with dots in it that isn't the version of the game. What
/// stands behind a `+` only says more of it.
fn version_in<'n>(name: &'n str, games: &[String]) -> Option<&'n str> {
    let parts = bare(name).split(|letter: char| {
        letter.is_whitespace() || matches!(letter, '-' | '_' | '[' | ']' | '(' | ')')
    });
    parts.rev().find_map(|part| {
        let word = part.split('+').next()?;
        let word = match word.get(..2) {
            Some(start) if start.eq_ignore_ascii_case("mc") => &word[2..],
            _ => word.strip_prefix(['v', 'V']).unwrap_or(word),
        };
        let is_game = games.iter().any(|game| game == word);
        (!is_game && is_version(word)).then_some(word)
    })
}

/// `11.13.3` and `4.2.0hf`. A number without dots may count anything.
fn is_version(word: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|one| one.is_ascii_digit());
    word.rsplit_once('.').is_some_and(|(first, last)| {
        let mut letters = last.bytes();
        first.split('.').all(is_number)
            && letters.next().is_some_and(|one| one.is_ascii_digit())
            && letters.all(|one| one.is_ascii_alphanumeric())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn games() -> Vec<String> {
        ["1.20.1", "1.20"].map(str::to_owned).into()
    }

    /// As their makers have written them.
    #[test]
    fn a_file_is_called_by_its_version() {
        let named = [
            (
                "Jade-1.20.1-Forge-11.13.3.jar",
                "[Forge 1.20.1] 11.13.3",
                "11.13.3",
            ),
            (
                "jei-1.20.1-forge-15.59.0.210.jar",
                "15.59.0.210 for Forge 1.20.1",
                "15.59.0.210",
            ),
            ("appleskin-forge-mc1.20.1-2.5.1.jar", "", "2.5.1"),
            ("nightly.jar", "[Forge 1.20(.1)] v9.2.14", "9.2.14"),
            ("fabric-api-0.92.6+1.20.1.jar", "", "0.92.6"),
            ("All the Mods 9-0.3.2.zip", "", "0.3.2"),
            ("Better MC [FORGE] 1.20.1 v42.5.zip", "", "42.5"),
            ("Prominence II RPG v3.1.51hf.zip", "", "3.1.51hf"),
        ];
        let games = games();
        for (file, shown, version) in named {
            let named = Named {
                file,
                shown,
                games: &games,
            };
            assert_eq!(named.version(), version, "{file}");
        }
    }

    #[test]
    fn one_that_says_no_version_keeps_its_name() {
        let games = games();
        let called = |file, shown| {
            let named = Named {
                file,
                shown,
                games: &games,
            };
            named.version()
        };
        assert_eq!(called("mod-nightly.jar", "Nightly build"), "Nightly build");
        assert_eq!(called("BMC4_1.20.1_v33.zip", " "), "BMC4_1.20.1_v33");
        assert_eq!(called("모드팩.ZIP", "모드팩.ZIP"), "모드팩");
    }

    #[test]
    fn two_of_one_version_can_be_told_apart() {
        let games = games();
        let all = ["Pack 1.20.1 v42.5 HF", "Pack 1.20.1 v42.5", "Pack v42.4"];
        let all = all.map(|shown| Named {
            file: "",
            shown,
            games: &games,
        });
        assert_eq!(
            versions(&all),
            ["Pack 1.20.1 v42.5 HF", "Pack 1.20.1 v42.5", "42.4"]
        );
    }
}
