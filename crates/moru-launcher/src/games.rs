//! The versions of Minecraft there are, and Mojang's file for each.

use std::time::Duration;

use serde::Deserialize;

use crate::download::{Checksum, Fetch, worker};
use crate::error::Error;
use crate::version::VersionFile;
use crate::{CancellationToken, Launcher};

/// How old a list may be that a person chooses from.
pub(crate) const FRESH: Duration = Duration::from_secs(10 * 60);
/// Any age: a start does not wait for a site.
pub(crate) const KEPT: Duration = Duration::MAX;

/// All versions, the newest first.
#[derive(Clone, Debug, Deserialize)]
pub struct Games {
    pub latest: Latest,
    pub versions: Vec<Game>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: GameKind,
    /// `2024-08-08T12:24:45+00:00`
    pub release_time: String,
    url: String,
    /// It changes when Mojang replaces something in an old version, as it did
    /// for security more than once.
    sha1: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameKind {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
    #[serde(other)]
    Other,
}

impl Games {
    pub fn get(&self, id: &str) -> Option<&Game> {
        self.versions.iter().find(|game| game.id == id)
    }
}

impl Game {
    /// The Java it runs on. Its own file says so too, but a list of versions
    /// is shown before any of them is asked for.
    pub fn java(&self) -> u32 {
        /// The first release or snapshot of each change.
        const SINCE: [(&str, u32); 4] = [
            ("2025-12-10", 25),
            ("2024-04-03", 21),
            ("2021-11-01", 17),
            ("2021-05-12", 16),
        ];
        SINCE
            .iter()
            .find(|(day, _)| self.release_time.as_str() >= *day)
            .map_or(8, |(_, java)| *java)
    }
}

/// Each Java that the game asks for, with the first and the last release that
/// does. Empty where there is no such end.
pub const JAVAS: [(u32, &str, &str); 5] = [
    (25, "26.1", ""),
    (21, "1.20.5", "1.21.11"),
    (17, "1.18", "1.20.4"),
    (16, "1.17", "1.17.1"),
    (8, "", "1.16.5"),
];

impl Launcher {
    pub async fn games(&self, cancel: &CancellationToken) -> Result<Games, Error> {
        self.games_since(FRESH, cancel).await
    }

    pub(crate) async fn games_since(
        &self,
        fresh: Duration,
        cancel: &CancellationToken,
    ) -> Result<Games, Error> {
        self.list(&self.0.sites.games, "minecraft.json", fresh, cancel)
            .await
    }

    /// Mojang's file for a version. The one that is here is good for as long
    /// as the list has the same checksum, and when nobody answers.
    pub(crate) async fn game_file(
        &self,
        id: &str,
        fresh: Duration,
        cancel: &CancellationToken,
    ) -> Result<VersionFile, Error> {
        let path = self.0.store.version_file(id);
        let mut games = self.games_since(fresh, cancel).await;
        if fresh == KEPT && games.as_ref().is_ok_and(|games| games.get(id).is_none()) {
            games = self.games(cancel).await;
        }
        let listed = games.and_then(|games| {
            let game = games.get(id);
            game.cloned().ok_or_else(|| Error::NoVersion {
                what: format!("Minecraft {id}"),
            })
        });
        let come = match listed {
            Ok(game) => {
                let checksum = Checksum::parse(&game.sha1)
                    .ok_or_else(|| Error::unreadable(&self.0.sites.games, "a bad checksum"))?;
                let fetch = Fetch::new(game.url, &path, checksum).listed();
                self.0.downloads.get(vec![fetch], &|_| {}, cancel).await
            }
            Err(error) => Err(error),
        };
        match come {
            Ok(_) => {}
            Err(
                Error::Offline { .. }
                | Error::NoAnswer { .. }
                | Error::Busy { .. }
                | Error::Refused { .. },
            ) if path.is_file() => {}
            Err(error) => return Err(error),
        }
        worker(move || crate::files::read_json(&path)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance::Instance;
    use crate::loader::{LoaderKind, LoaderVersion};
    use crate::setup::Version;

    /// Alone, and with each of the loaders.
    fn runs_on(game: &str) -> impl Iterator<Item = Version> {
        let over = |kind| LoaderVersion {
            kind,
            version: "1.0".to_owned(),
        };
        let loaders = LoaderKind::ALL.map(|kind| Some(over(kind)));
        loaders.into_iter().chain([None]).map(|loader| Version {
            game: game.to_owned(),
            loader,
        })
    }

    /// All that Mojang, Prism and MultiMC had in their lists at the end of 2026.
    #[test]
    fn every_version_of_the_game_has_a_name_for_its_file() {
        let all = include_str!("games/fixtures/versions.txt").lines();
        assert!(all.clone().count() > 1000);
        for game in all {
            for version in runs_on(game) {
                version.id().unwrap_or_else(|error| panic!("{error}"));
            }
        }
    }

    #[test]
    fn what_leads_elsewhere_is_no_version_of_the_game() {
        for game in [
            "",
            ".",
            "..",
            "#/../../../a",
            "..\\a",
            "\\\\host\\a",
            "/a",
            "C:a",
            "1.21.1 ",
            "1.21.1\0",
        ] {
            for version in runs_on(game) {
                assert_eq!(version.id().unwrap_err().code(), "unreadable");
                assert!(Instance::new("Pack", &version).is_err());
            }
        }
    }

    #[test]
    fn a_version_is_known_to_need_its_java() {
        let java = |release_time: &str| {
            let game = Game {
                id: String::new(),
                kind: GameKind::Release,
                release_time: release_time.to_owned(),
                url: String::new(),
                sha1: String::new(),
            };
            game.java()
        };
        assert_eq!(java("2021-01-14T16:05:32+00:00"), 8, "1.16.5");
        assert_eq!(java("2021-07-06T12:01:34+00:00"), 16, "1.17.1");
        assert_eq!(java("2021-11-30T09:16:29+00:00"), 17, "1.18");
        assert_eq!(java("2023-12-07T12:56:20+00:00"), 17, "1.20.4");
        assert_eq!(java("2024-04-23T11:54:12+00:00"), 21, "1.20.5");
        assert_eq!(java("2025-12-09T12:23:30+00:00"), 21, "1.21.11");
        assert_eq!(java("2026-12-17T14:36:40+00:00"), 25, "26.4.1");
    }
}
