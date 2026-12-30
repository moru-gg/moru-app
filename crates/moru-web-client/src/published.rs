//! What a published translation is and where its modpack can be had, for the
//! launcher that a link on moru.gg has opened.

use reqwest::header::ACCEPT;
use serde::Deserialize;

use crate::stored::public_id;
use crate::{
    CancellationToken, Operation, WebClient, WebError, read_json, run, valid_curseforge_id,
};

/// The site adds fields as it likes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PublishedPack {
    pub id: String,
    pub kind: PublishedKind,
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub name_ko: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loader: Option<String>,
    #[serde(default)]
    pub curseforge: Option<AtCurseForge>,
    #[serde(default)]
    pub modrinth: Option<AtModrinth>,
    #[serde(default)]
    pub ftb: Option<AtFtb>,
    pub target_lang: String,
    /// The version of the pack it was made for, as whoever uploaded it wrote it.
    pub modpack_version: String,
    pub by: PublishedBy,
    #[serde(default)]
    pub uploader: Option<String>,
    /// `2026-12-30T00:24:00.000Z`, so the later of two is the greater one.
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub reviews: Option<PublishedReviews>,
    #[serde(default)]
    pub files: Vec<PublishedFile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishedKind {
    Modpack,
    #[serde(other)]
    Mod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishedBy {
    Hand,
    #[serde(other)]
    Model,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AtCurseForge {
    pub project: u32,
    #[serde(default)]
    pub file: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AtModrinth {
    pub project: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AtFtb {
    pub pack: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct PublishedReviews {
    pub count: u32,
    /// How many of them say that it works.
    pub works: u32,
    /// Out of five.
    pub stars: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PublishedFile {
    /// `resource_pack` or `overrides`.
    pub kind: String,
    /// Both are unknown until the site has read the file.
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// What the site says to the number of a translation.
#[derive(Clone, Debug, PartialEq)]
pub enum Published {
    Here(Box<PublishedPack>),
    /// There is no such number.
    Unknown,
    /// There was one, and it was taken down.
    Gone,
}

/// A version of a pack on CurseForge, as moru.gg knows it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeVersion {
    pub file_id: u32,
    pub version: String,
    #[serde(default)]
    pub file_name: String,
    /// One is a finished one.
    #[serde(default)]
    pub release_type: u8,
    #[serde(default)]
    pub loader: Option<String>,
    /// The newest first.
    #[serde(default)]
    pub minecraft_versions: Vec<String>,
}

#[derive(Deserialize)]
struct Versions {
    versions: Vec<CurseForgeVersion>,
}

impl WebClient {
    /// What the translation of this number is. [`WebError::NotOffered`] from a
    /// site that is older than the question. Counts nothing there.
    pub async fn published(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Published, WebError> {
        run(cancel, async {
            let operation = Operation::ReadPack;
            let url = self.endpoint(&format!("/api/packs/{}", public_id(id)?));
            let request = self.http.get(url).header(ACCEPT, "application/json");
            match read_json(request, operation, &[200]).await {
                Ok(pack) => Ok(Published::Here(pack)),
                Err(WebError::Http { status: 404, .. }) => Ok(Published::Unknown),
                Err(WebError::Http { status: 410, .. }) => Ok(Published::Gone),
                Err(WebError::Http { status: 405, .. }) => Err(WebError::NotOffered(operation)),
                Err(error) => Err(error),
            }
        })
        .await
    }

    /// The versions a pack has on CurseForge, the newest first, for who has no
    /// key to ask there himself.
    pub async fn curseforge_versions(
        &self,
        project: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<CurseForgeVersion>, WebError> {
        run(cancel, async {
            if !valid_curseforge_id(project) {
                return Err(WebError::InvalidInput("a CurseForge id is required"));
            }
            let url = self.endpoint(&format!("/api/modpacks/{project}/versions"));
            let request = self.http.get(url).header(ACCEPT, "application/json");
            let all: Versions = read_json(request, Operation::ReadVersions, &[200]).await?;
            Ok(all.versions)
        })
        .await
    }
}
