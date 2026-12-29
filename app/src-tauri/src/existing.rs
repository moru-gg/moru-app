//! Whether moru.gg already has a pack in the target language, asked once the
//! pack is checked and before anything is spent. Of a pack that is on a site
//! its CurseForge id (else its name on Modrinth) and its version go out with
//! the language: never a path, a file, the person or the job. About a pack
//! somebody made nobody is asked, and what they call it stays here, until they
//! ask for it themselves. The offer is the translation made for the installed
//! version, else the newest one made for an older version, never one for a
//! newer version. A new translation starts from what comes nearest whatever its
//! version: it takes only lines that say the same.

use std::cmp::Ordering;
use std::path::PathBuf;
use std::time::Duration;

use moru_web_client::{CancellationToken, CompatibleQuery, CompatibleTranslation, Published};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::locations::identity::{pack_identity, version};
use crate::{Workbench, blocking, detail, lock, path_text};

#[cfg(test)]
mod tests;
mod versions;

pub(crate) use versions::order;

/// Long enough for a slow line, short enough that nobody waits on it.
const TIMEOUT: Duration = Duration::from_secs(5);
/// So many translations are asked how old they are, the most downloaded first.
const DATES_ASKED: usize = 10;

/// Why nobody was asked about a pack that is on no site.
pub(crate) const ON_NO_SITE: &str = "This modpack is on no site, so nobody was asked about it.";

/// A translation moru.gg published of a pack.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ExistingTranslation {
    /// The site's pack id.
    pub pack_id: String,
    /// The installed version it was matched against.
    pub version: String,
    /// The modpack version the translation was made for.
    pub modpack_version: String,
    /// Its language: the target asked for.
    pub target: String,
    /// Its page on the configured site.
    pub url: String,
    /// Made for the installed version; otherwise for an older one.
    pub exact: bool,
    /// Where the site serves its moru.lock; none when the site says it has none.
    pub lock: Option<String>,
    /// Archives a download brings, when the site says.
    pub files: Option<u32>,
    /// Downloads so far, when the site says.
    pub downloads: Option<u64>,
}

/// How the version a translation was made for stands to the installed one, the
/// best to start from first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MadeFor {
    This,
    Older,
    /// Their names don't say.
    Unknown,
    Newer,
}

/// The published translation that a new one takes lines from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Base {
    pub(crate) pack_id: String,
    pub(crate) version: String,
    pub(crate) made_for: MadeFor,
}

/// A candidate with a readable version and a page on this site.
struct Listed {
    candidate: CompatibleTranslation,
    version: String,
    page: Url,
}

impl Workbench {
    /// The renderer's lookup for the selected pack, which `folder` must still be.
    pub async fn existing_translation(
        &self,
        folder: String,
        target: String,
    ) -> Result<Option<ExistingTranslation>, String> {
        let selection = self.selection()?;
        if path_text(&selection.path) != folder {
            return Err("The selected modpack changed.".into());
        }
        if selection.is_example {
            return Err("The tutorial pack is never looked up.".into());
        }
        self.existing_translation_at(selection.path, target).await
    }

    /// The same by the name the pack has here, now that the person wants it
    /// asked for. Even one from a site may say no more than that: a file from
    /// CurseForge has no id in it.
    pub async fn existing_by_name(
        &self,
        folder: String,
        target: String,
    ) -> Result<Option<ExistingTranslation>, String> {
        if let Some(selection) = lock(&self.0.selected).as_mut() {
            selection.asks_by_name |= path_text(&selection.path) == folder;
        }
        self.existing_translation(folder, target).await
    }

    /// Open the page of a translation of a pack or a map that
    /// [`Workbench::existing_translation`] or [`Workbench::shared_map`]
    /// offered.
    pub async fn open_existing(&self, pack_id: String, url: String) -> Result<(), String> {
        let url = self
            .map_page(&url)
            .or_else(|_| self.pack_page(&pack_id, &url))?;
        let shell = self.0.shell.clone();
        blocking(move || shell.open_browser(&url)).await
    }

    /// What moru.gg has of the pack in `root` in `target`. `Ok(None)`: the site
    /// answered and nothing fits. An error: nothing was asked — the lookup is
    /// off, there is no site, or the pack is on none or has no version — or
    /// the site did not answer in time. Never prompts and never signs in.
    pub(crate) async fn existing_translation_at(
        &self,
        root: PathBuf,
        target: String,
    ) -> Result<Option<ExistingTranslation>, String> {
        self.look_up(root, target, TIMEOUT).await
    }

    /// The translation of the pack in `root` on moru.gg that a new one takes
    /// lines from: the one that comes nearest, of those that have a lock. An
    /// error as in [`Workbench::existing_translation_at`].
    pub(crate) async fn base_at(
        &self,
        root: PathBuf,
        target: String,
    ) -> Result<Option<Base>, String> {
        let (installed, found) = self.published_of(root, target, TIMEOUT).await?;
        let mut usable = self.usable(found);
        usable.retain(|listed| listed.candidate.has_lock != Some(false));
        let Some((made_for, nearest)) = nearest(&installed, &usable) else {
            return Ok(None);
        };
        let ids = nearest.iter().map(|&at| &*usable[at].candidate.pack_id);
        let last = self.last_published(&ids.collect::<Vec<_>>()).await;
        let Listed {
            candidate, version, ..
        } = usable.swap_remove(nearest[last]);
        Ok(Some(Base {
            pack_id: candidate.pack_id,
            version,
            made_for,
        }))
    }

    /// Which of these translations is the last one, as far as moru.gg says.
    async fn last_published(&self, ids: &[&str]) -> usize {
        let (Ok(web), true) = (self.web_client(None), ids.len() > 1) else {
            return 0;
        };
        let ask = async {
            let mut last = (None, 0);
            for (at, id) in ids.iter().enumerate().take(DATES_ASKED) {
                let answer = web.published(id, &CancellationToken::new()).await;
                if let Ok(Published::Here(pack)) = answer
                    && pack.updated_at > last.0
                {
                    last = (pack.updated_at, at);
                }
            }
            last.1
        };
        tokio::time::timeout(TIMEOUT, ask).await.unwrap_or(0)
    }

    async fn look_up(
        &self,
        root: PathBuf,
        target: String,
        limit: Duration,
    ) -> Result<Option<ExistingTranslation>, String> {
        let (installed, found) = self.published_of(root, target.clone(), limit).await?;
        let origin = self.web_origin().unwrap_or_default();
        Ok(self.offer(origin, installed, target, found))
    }

    /// The version of the pack in `root`, and all that moru.gg has of the pack
    /// in `target`.
    async fn published_of(
        &self,
        root: PathBuf,
        target: String,
        limit: Duration,
    ) -> Result<(String, Vec<CompatibleTranslation>), String> {
        if !self.settings().check_existing {
            return Err("Looking up moru.gg is turned off in settings.".into());
        }
        if self.web_origin().is_none() {
            return Err("No web origin is configured.".into());
        }
        let asks_by_name = lock(&self.0.selected)
            .as_ref()
            .is_some_and(|selection| selection.asks_by_name && selection.path == root);
        let pack = blocking(move || Ok(pack_identity(&root))).await?;
        let installed = pack
            .version
            .ok_or("The modpack's version is unknown, so nothing can be matched.")?;
        // The site finds a pack by its CurseForge id alone when it has one.
        let curseforge_id = pack.curseforge_id.filter(|&id| i32::try_from(id).is_ok());
        let its_own = pack.name.filter(|_| asks_by_name);
        let modpack_name = pack.modrinth_name.or(its_own);
        let modpack_name = modpack_name.filter(|_| curseforge_id.is_none());
        if curseforge_id.is_none() && modpack_name.is_none() {
            return Err(ON_NO_SITE.into());
        }
        let query = CompatibleQuery {
            target_lang: target,
            modpack_name,
            curseforge_id,
            modpack_version: Some(installed.clone()),
            mc_version: None,
        };
        let web = self.web_client(None)?;
        let found = tokio::time::timeout(limit, web.compatible(&query, &CancellationToken::new()))
            .await
            .map_err(|_| "moru.gg did not answer in time.")?
            .map_err(detail)?;
        Ok((installed, found))
    }

    fn usable(&self, found: Vec<CompatibleTranslation>) -> Vec<Listed> {
        let listed = |candidate: CompatibleTranslation| {
            Some(Listed {
                version: version(Some(&candidate.modpack_version))?,
                page: self.pack_page(&candidate.pack_id, &candidate.url).ok()?,
                candidate,
            })
        };
        found.into_iter().filter_map(listed).collect()
    }

    /// The candidate to show, the one made for `installed` first.
    fn offer(
        &self,
        origin: &str,
        installed: String,
        target: String,
        found: Vec<CompatibleTranslation>,
    ) -> Option<ExistingTranslation> {
        let mut usable = self.usable(found);
        let (made_for, nearest) = nearest(&installed, &usable)?;
        if made_for > MadeFor::Older {
            return None;
        }
        let Listed {
            candidate,
            version: modpack_version,
            page,
        } = usable.swap_remove(nearest[0]);
        let lock = (candidate.has_lock != Some(false))
            .then(|| Url::parse(origin).ok())
            .flatten()
            .map(|mut lock| {
                lock.set_path(&format!("/api/packs/{}/lock", candidate.pack_id));
                lock.to_string()
            });
        Some(ExistingTranslation {
            pack_id: candidate.pack_id,
            version: installed,
            modpack_version,
            target,
            url: page.to_string(),
            exact: made_for == MadeFor::This,
            lock,
            files: candidate.files,
            downloads: candidate.download_count,
        })
    }
}

/// Which of `published` come nearest to `installed`: the one made for it, else
/// the newest from before it, else all that nobody can place, else the first
/// after it. The site lists the most downloaded first, and a tie keeps that
/// order.
fn nearest(installed: &str, published: &[Listed]) -> Option<(MadeFor, Vec<usize>)> {
    let versions = || published.iter().map(|listed| &*listed.version);
    let written_alike = versions().position(|version| is_spelled_like(installed, version));
    let same = versions().position(|version| same_release(installed, version));
    if let Some(at) = written_alike.or(same) {
        return Some((MadeFor::This, vec![at]));
    }
    let placed = |wanted| {
        let all = versions().enumerate();
        all.filter(move |(_, version)| order(version, installed) == wanted)
    };
    // Of those on one side of it the one that is closest to it.
    let closest = |side: Ordering| {
        let is_closer = Some(side.reverse());
        let closest =
            placed(Some(side)).reduce(|one, other| match order(other.1, one.1) == is_closer {
                true => other,
                false => one,
            });
        closest.map(|(at, _)| vec![at])
    };
    let unknown: Vec<usize> = placed(None).map(|(at, _)| at).collect();
    let unknown = (!unknown.is_empty()).then_some(unknown);
    let older = closest(Ordering::Less).map(|at| (MadeFor::Older, at));
    older
        .or_else(|| Some((MadeFor::Unknown, unknown?)))
        .or_else(|| Some((MadeFor::Newer, closest(Ordering::Greater)?)))
}

/// The same release however it is written: "1.20.1-ETA-3" and
/// "1.20.1 ETA 3" as moru.gg matches them, "1.8.1-CF" and "1.8.1" by what they
/// say. Both are versions as [`version`] shows them.
pub(crate) fn same_release(a: &str, b: &str) -> bool {
    is_spelled_like(a, b) || order(a, b) == Some(Ordering::Equal)
}

/// The same in letters and digits, as moru.gg compares them.
pub(crate) fn is_spelled_like(a: &str, b: &str) -> bool {
    let key = spelling(a);
    !key.is_empty() && key == spelling(b)
}

/// moru.gg's `versionMatchKey`: lower case, and every run of anything but
/// letters and digits one dash, none at either end.
fn spelling(version: &str) -> String {
    let mut key = String::with_capacity(version.len());
    for c in version.chars() {
        if c.is_ascii_alphanumeric() {
            key.push(c.to_ascii_lowercase());
        } else if !key.is_empty() && !key.ends_with('-') {
            key.push('-');
        }
    }
    if key.ends_with('-') {
        key.pop();
    }
    key
}
