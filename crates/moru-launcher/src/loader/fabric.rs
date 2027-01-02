//! Fabric and Quilt give a ready version file. All that is missing in it are
//! some checksums.

use futures_util::{StreamExt, TryStreamExt};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Loader, LoaderKind, LoaderVersion, Plan};
use crate::error::Error;
use crate::files;
use crate::games::FRESH;
use crate::version::{Maven, compare};
use crate::{CancellationToken, Launcher};

/// Questions about libraries at the same time.
const AT_ONCE: usize = 16;

#[derive(Deserialize)]
struct Listed {
    loader: Build,
}

#[derive(Deserialize)]
struct Known {
    version: String,
}

#[derive(Deserialize)]
struct Build {
    version: String,
    /// Quilt does not say.
    #[serde(default)]
    stable: bool,
}

impl Launcher {
    fn fabric_site(&self, kind: LoaderKind, game: &str) -> &str {
        let sites = &self.0.sites;
        let is_old = game.starts_with("1.") && compare(game, "1.14").is_lt();
        match kind {
            LoaderKind::Quilt => &sites.quilt,
            _ if is_old => &sites.legacy_fabric,
            _ => &sites.fabric,
        }
    }

    pub(super) async fn fabric_versions(
        &self,
        kind: LoaderKind,
        game: &str,
        cancel: &CancellationToken,
    ) -> Result<Loader, Error> {
        let site = self.fabric_site(kind, game);
        if kind == LoaderKind::Quilt {
            // It lists its loaders for new versions of the game before any of
            // them runs there.
            let games = format!("{site}/game");
            let games: Vec<Known> = self.list(&games, "quilt.json", FRESH, cancel).await?;
            if !games.iter().any(|known| known.version == game) {
                return Ok(Loader::new(kind, Vec::new(), None));
            }
        }
        let url = format!("{site}/loader/{game}");
        let name = format!("{}-{game}.json", kind.name().to_lowercase());
        let listed: Vec<Listed> = match self.list(&url, &name, FRESH, cancel).await {
            Ok(listed) => listed,
            // For a version it does not know one of them says so with an
            // error, the other with an empty list.
            Err(Error::Refused {
                status: 400 | 404, ..
            }) => Vec::new(),
            Err(error) => return Err(error),
        };
        let stable = listed.iter().find(|listed| listed.loader.stable);
        let advised = stable.map(|listed| listed.loader.version.clone());
        let versions = listed.into_iter().map(|listed| listed.loader.version);
        Ok(Loader::new(kind, versions.collect(), advised))
    }

    pub(super) async fn fabric_plan(
        &self,
        game: &str,
        loader: &LoaderVersion,
        cancel: &CancellationToken,
    ) -> Result<Plan, Error> {
        let site = self.fabric_site(loader.kind, game);
        let url = format!("{site}/loader/{game}/{}/profile/json", loader.version);
        let answer = self.0.downloads.text(&url, cancel).await;
        let answer = answer.map_err(|error| match error {
            Error::Refused {
                status: 400 | 404, ..
            } => Error::NoVersion {
                what: format!("{} {} for {game}", loader.kind.name(), loader.version),
            },
            error => error,
        })?;
        let mut file: Value = files::json(&answer, &url)?;
        let libraries = file["libraries"].as_array_mut().map(std::mem::take);
        let libraries: Vec<Value> = futures_util::stream::iter(libraries.unwrap_or_default())
            .map(|library| self.with_address(library, cancel))
            .buffered(AT_ONCE)
            .try_collect()
            .await?;
        file["libraries"] = json!(libraries);
        Ok(Plan {
            id: loader.id(game)?,
            file,
            files: Vec::new(),
            steps: None,
            own: Vec::new(),
        })
    }

    /// The library with a full address, as Mojang's lists have it.
    pub(super) async fn with_address(
        &self,
        mut library: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, Error> {
        let name = library["name"].as_str().unwrap_or_default().to_owned();
        let maven = Maven::parse(&name)
            .ok_or_else(|| Error::unreadable(&name, "not the name of a library"))?;
        let base = library["url"].as_str().unwrap_or(&self.0.sites.libraries);
        let size = library["size"].as_u64();
        let (url, sha1, size) = match library["sha1"].as_str() {
            Some(sha1) => {
                let url = format!("{}/{}", base.trim_end_matches('/'), maven.path());
                let size = match size {
                    Some(size) => Some(size),
                    None => self.0.downloads.size(&url, cancel).await,
                };
                (url, sha1.to_owned(), size)
            }
            None => self.found(&maven, base, cancel).await?,
        };
        library["downloads"] = json!({"artifact": {
            "path": maven.path(),
            "url": url,
            "sha1": sha1,
            "size": size,
        }});
        Ok(library)
    }
}
