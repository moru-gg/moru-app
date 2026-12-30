//! What moru does when nobody waits for it: newer lists and files, a newer
//! Java, and what no pack needs any more goes away.

use std::collections::HashMap;
use std::time::Duration;

use crate::change;
use crate::download::{SPARE, worker};
use crate::error::Error;
use crate::games::FRESH;
use crate::instance::Instance;
use crate::java::Wanted;
use crate::platform::Platform;
use crate::progress::{Amount, Lot, Tell, Together};
use crate::runtimes;
use crate::setup::{How, Version};
use crate::store::{Keep, Swept};
use crate::version::JavaVersion;
use crate::{CancellationToken, Launcher};

/// A file nobody needs may belong to something that is only half done.
const LEFT_ALONE: Duration = Duration::from_secs(24 * 60 * 60);
/// How long somebody can change his mind.
const REMEMBERED: Duration = Duration::from_secs(30 * 24 * 60 * 60);

impl Launcher {
    /// Brings everything the packs run on up to date, and deletes what none
    /// of them needs. Whoever has no network keeps what he has.
    pub async fn tend(&self, tell: Tell<'_>, cancel: &CancellationToken) -> Result<Swept, Error> {
        let first = self.0.first.clone();
        worker(move || crate::moving::clear(&first)).await?;
        let packs = self.instances().await?.all;
        let mut javas = HashMap::new();
        for (version, languages) in versions(&packs) {
            if !self.is_installed(&version).await {
                continue;
            }
            let how = How {
                languages: &languages,
                whole: false,
                fresh: FRESH,
                own: None,
            };
            match self.setup(&version, how, tell, cancel).await {
                Ok(setup) => {
                    javas.insert(setup.need.major_version, (setup.need, setup.platform));
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => {}
            }
        }
        for (need, platform) in javas.into_values() {
            let renewed = self.renew_java(&need, &platform, tell, cancel).await;
            if matches!(renewed, Err(Error::Cancelled)) {
                return Err(Error::Cancelled);
            }
        }
        let trash = self.forget(REMEMBERED).await?;
        Ok(trash + self.sweep(LEFT_ALONE).await?)
    }

    /// How much room is left where packs are kept, when so many bytes more are
    /// too many for it. A drive that cannot say has enough.
    pub async fn too_small_for(&self, bytes: u64) -> Option<u64> {
        let packs = self.packs();
        worker(move || {
            let there = packs.ancestors().find(|folder| folder.is_dir())?;
            let free = fs4::available_space(there).ok()?;
            (bytes + SPARE > free).then_some(free)
        })
        .await
    }

    /// Deletes everything that is only here to be quicker, for somebody whose
    /// disk is full. All of it can be got again; what he removed cannot, and
    /// stays in the trash.
    pub async fn free_up(&self) -> Result<Swept, Error> {
        self.sweep(Duration::ZERO).await
    }

    /// How much room there is where packs are kept, in bytes.
    pub async fn room(&self) -> Option<u64> {
        let root = self.0.root.clone();
        worker(move || fs4::available_space(root).ok()).await
    }

    /// What [`Launcher::free_up`] would delete.
    pub async fn to_free(&self) -> Result<Swept, Error> {
        let Some(keep) = self.needed().await? else {
            return Ok(Swept::default());
        };
        let store = self.0.store.clone();
        worker(move || store.unneeded(&keep)).await
    }

    async fn renew_java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let _hold = self.0.store.hold()?;
        let Wanted::Coming(coming) = self.newest_java(need, platform, cancel).await? else {
            return Ok(());
        };
        let together = Together::new(tell);
        let heard = together.batch(Lot::Java, Amount::default());
        let files = coming.files.clone();
        self.0.downloads.get(files, &heard, cancel).await?;
        let java = coming.finish(&self.0.store).await?;
        let store = self.0.store.clone();
        worker(move || runtimes::renew(&store, &java)).await
    }

    async fn sweep(&self, age: Duration) -> Result<Swept, Error> {
        let Some(keep) = self.needed().await? else {
            return Ok(Swept::default());
        };
        let store = self.0.store.clone();
        let swept = worker(move || store.sweep(&keep, age)).await?;
        Ok(swept.unwrap_or_default())
    }

    /// What of the store has to stay, if that can be told.
    async fn needed(&self) -> Result<Option<Keep>, Error> {
        let packs = self.instances().await?;
        // Who knows what a pack needs whose record cannot be read.
        if !packs.broken.is_empty() {
            return Ok(None);
        }
        let mut keep = Keep::default();
        for pack in &packs.all {
            // Java opens some of its own files only when it needs them.
            if self.running(pack).await?.is_some() {
                return Ok(None);
            }
        }
        for (version, _) in versions(&packs.all) {
            self.keep(&version, &mut keep).await?;
        }
        let defaults = self.defaults();
        let own = packs.all.iter().filter_map(|pack| pack.java.as_ref());
        let chosen: Vec<_> = own.chain(defaults.javas.values()).cloned().collect();
        let store = self.0.store.clone();
        keep = worker(move || {
            runtimes::keep(&store, &chosen, &mut keep);
            keep
        })
        .await;
        for pack in &packs.all {
            let (home, store) = (self.home(&pack.id)?, self.0.store.clone());
            let needed = worker(move || change::needs(&home)).await?;
            for sha1 in needed {
                keep.file(store.file(&sha1));
            }
        }
        for file in self.in_trash().await {
            keep.shared(&file);
        }
        Ok(Some(keep))
    }
}

/// Every version somebody plays, with the languages it is played in.
fn versions(packs: &[Instance]) -> HashMap<Version, Vec<String>> {
    let mut all: HashMap<Version, Vec<String>> = HashMap::new();
    for pack in packs {
        let languages = all.entry(pack.version()).or_default();
        if let Some(language) = &pack.language
            && !languages.contains(language)
        {
            languages.push(language.clone());
        }
    }
    all
}
