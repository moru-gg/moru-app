//! Pictures for packs that came without: that of the launcher a pack is from, that of its page, or one it brings along
//! itself. Every pack is gone through once, behind everything else, and what was found is kept with it.
//!
//! A pack that is on no site is somebody's own, and nobody is asked about it: a site only hears the number that it has given
//! a pack itself.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use gpui::Context;
use moru_launcher::{CancellationToken, Error, Instance, Launcher, Site, Theirs};

use crate::{
    Changed, Engine,
    look::{self, Look, Picture},
    pictures::Getter,
    play::now,
};

/// How many are gone through side by side.
const AT_ONCE: usize = 4;
/// After so long there may be a picture where there was none, in milliseconds.
const AGAIN: u64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Default)]
pub(crate) struct Dressing {
    /// How many are being gone through.
    now: usize,
    /// Those that had their turn since moru was started.
    had: HashSet<String>,
}

/// A pack that lacks a picture.
struct Bare {
    record: Instance,
    look: Look,
    theirs: Option<Arc<Theirs>>,
}

impl Engine {
    /// Looks for the pictures of all packs that lack one, those first that were played last.
    pub(crate) fn find_pictures(&mut self, cx: &mut Context<Self>) {
        // For a pack of another launcher, that is asked first.
        if !self.knows_packs() || !self.knows_theirs() {
            return;
        }
        while self.dressing.now < AT_ONCE {
            let Some(bare) = self.next_bare() else { return };
            let id = bare.record.id.clone();
            self.dressing.now += 1;
            self.dressing.had.insert(id.clone());
            let (launcher, pictures) = (self.launcher.clone(), self.pictures.getter());
            let find = async move || bare.dress(&launcher, &pictures).await;
            self.work(find, cx, move |engine, look, cx| {
                engine.dressing.now -= 1;
                match look {
                    Ok(look) => {
                        if let Some(pack) = engine.pack_mut(&id) {
                            pack.look = look;
                            cx.emit(Changed::Packs);
                        }
                        engine.find_pictures(cx);
                    }
                    // The others would find the same. All go on when the network is back.
                    Err(error) => {
                        engine.dressing.had.remove(&id);
                        engine.met(&error, cx);
                    }
                }
            });
        }
    }

    /// Whether every pack has the pictures by now that can be had.
    pub(crate) fn has_pictures(&self) -> bool {
        self.knows_packs() && self.knows_theirs() && self.dressing.now == 0
    }

    fn next_bare(&self) -> Option<Bare> {
        let mut packs = self.packs().iter();
        let pack = packs.find(|pack| {
            let has_page = page(&pack.record).is_some_and(|(site, _)| self.launcher.is_open(site));
            !pack.is_new() && pack.look.is_bare(has_page) && !self.dressing.had.contains(pack.id())
        })?;
        let place = pack.record.place.as_ref();
        Some(Bare {
            record: pack.record.clone(),
            look: pack.look.clone(),
            theirs: place.and_then(|place| self.there(place)).cloned(),
        })
    }
}

impl Look {
    /// Whether a picture is missing that wasn't looked for lately. Only a page has a wide one.
    fn is_bare(&self, has_page: bool) -> bool {
        let is_known = |at| now().saturating_sub(at) < AGAIN;
        !self.looked.is_some_and(is_known)
            && (self.icon.is_none() || (has_page && self.cover.is_none()))
    }
}

/// The site a pack is on, and its number there.
fn page(record: &Instance) -> Option<(Site, &str)> {
    let source = record.source.as_ref()?;
    Some((source.site, source.project.as_deref()?))
}

impl Bare {
    /// Goes from one to the next until there is an icon. An error means that there is no network.
    async fn dress(&self, launcher: &Launcher, pictures: &Getter) -> Result<Look, Error> {
        let (mut icon, mut cover) = (None, None);
        // Somebody didn't answer, so that there may be more than was found.
        let mut is_unsure = false;
        let lacks_icon = self.look.icon.is_none();
        if lacks_icon && let Some(theirs) = &self.theirs {
            icon = shown_there(theirs, pictures).await?;
        }
        if let Some((site, id)) = page(&self.record).filter(|(site, _)| launcher.is_open(*site)) {
            match launcher.project(site, id, &CancellationToken::new()).await {
                Ok(page) => {
                    if lacks_icon && icon.is_none() {
                        icon = first(pictures, &page.icon).await?;
                    }
                    if self.look.cover.is_none() {
                        cover = first(pictures, &page.cover).await?;
                    }
                }
                Err(error @ Error::Offline { .. }) => return Err(error),
                Err(error) => {
                    log::info!("the page of {}: {error}", self.record.id);
                    is_unsure = true;
                }
            }
        }
        if lacks_icon && icon.is_none() {
            icon = launcher.own_icon(&self.record).await;
        }
        let looked = (!is_unsure).then(now);
        let icon = icon.map(|icon| (Picture::Icon, icon));
        let cover = cover.map(|cover| (Picture::Cover, cover));
        let found = icon.into_iter().chain(cover);
        Ok(look::keep_found(launcher, &self.record.id, found, looked))
    }
}

/// What the launcher a pack is in shows for it: a file, or the address of one.
pub(crate) async fn shown_there(
    theirs: &Theirs,
    pictures: &Getter,
) -> Result<Option<PathBuf>, Error> {
    match &theirs.icon {
        Some(icon) => Ok(Some(icon.clone())),
        None => first(pictures, &theirs.pictures).await,
    }
}

/// The first of these pictures that can be had.
async fn first(
    pictures: &Getter,
    addresses: impl IntoIterator<Item = &String>,
) -> Result<Option<PathBuf>, Error> {
    for address in addresses {
        match pictures.get(address).await {
            Ok(file) => return Ok(Some(file)),
            Err(error @ Error::Offline { .. }) => return Err(error),
            Err(error) => log::info!("a picture doesn't come: {error}"),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_looked_for_once() {
        let mut look = Look::default();
        assert!(look.is_bare(false));
        look.looked = Some(now());
        assert!(!look.is_bare(true));
        // Perhaps it has one by now.
        look.looked = Some(now() - AGAIN - 1);
        assert!(look.is_bare(false));
        look.icon = Some("icon".into());
        assert!(!look.is_bare(false));
        // There is a page that may have a wide one too.
        assert!(look.is_bare(true));
        look.cover = Some("cover".into());
        assert!(!look.is_bare(true));
    }
}
