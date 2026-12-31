//! What other launchers on this computer have, and taking it in: played where it is, or copied.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::Context;
use moru_launcher::{Error, Launcher, Place, Theirs};

use crate::{
    Changed, Engine, Pack,
    look::{self, Picture},
    words,
};

/// Whoever goes from window to window doesn't have all launchers looked through each time.
const PAUSE: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(crate) struct Elsewhere {
    /// Those played last come first.
    packs: Vec<Arc<Theirs>>,
    /// Whether they have been looked for at all, and what was found taken in.
    are_known: bool,
    is_looking: bool,
    since: Option<Instant>,
    /// Folders of packs here that their launcher doesn't have any more. They may be on a disk that comes back.
    gone: HashSet<PathBuf>,
}

impl Engine {
    /// The packs other launchers have, those played last first.
    pub(crate) fn elsewhere(&self) -> &[Arc<Theirs>] {
        &self.elsewhere.packs
    }

    /// Those of them that aren't here yet.
    pub fn theirs(&self) -> impl Iterator<Item = &Arc<Theirs>> + Clone {
        self.elsewhere.packs.iter().filter(|theirs| {
            let mut here = self
                .packs()
                .iter()
                .filter_map(|pack| pack.record.place.as_ref());
            !here.any(|place| place.home == theirs.place.home)
        })
    }

    /// What its own launcher knows of a pack that is played where that has it.
    pub fn there(&self, place: &Place) -> Option<&Arc<Theirs>> {
        self.elsewhere
            .packs
            .iter()
            .find(|theirs| theirs.place == *place)
    }

    /// Whether a pack was deleted in the launcher it is from, or its disk isn't there.
    pub(crate) fn is_gone(&self, pack: &Pack) -> bool {
        let place = pack.record.place.as_ref();
        place.is_some_and(|place| self.elsewhere.gone.contains(&place.home))
    }

    /// Whether other launchers have been looked at; before that they only seem to have nothing.
    pub fn knows_theirs(&self) -> bool {
        self.elsewhere.are_known
    }

    /// Looks for them, and from now on in this folder too.
    pub(crate) fn look_in(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.settings.change(|settings| {
            if !settings.folders.contains(&folder) {
                settings.folders.push(folder);
            }
        });
        self.look_elsewhere(cx);
    }

    pub(crate) fn forget_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        self.settings
            .change(|settings| settings.folders.retain(|known| known != folder));
        self.look_elsewhere(cx);
        cx.emit(Changed::Settings);
    }

    pub(crate) fn look_elsewhere(&mut self, cx: &mut Context<Self>) {
        self.elsewhere.are_known = false;
        self.elsewhere.is_looking = false;
        cx.emit(Changed::Elsewhere);
        self.look_through_launchers(cx);
    }

    /// Somebody is back from another window, where a pack may have been added or deleted.
    pub(crate) fn look_elsewhere_again(&mut self, cx: &mut Context<Self>) {
        let is_new = self
            .elsewhere
            .since
            .is_some_and(|since| since.elapsed() < PAUSE);
        if self.elsewhere.are_known && !is_new {
            self.look_through_launchers(cx);
        }
    }

    /// All that is found is taken in where it is: nothing is copied for that, and only what is here has a page, can be counted
    /// and may be known on moru.gg.
    fn look_through_launchers(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.elsewhere.is_looking, true) {
            return;
        }
        let (launcher, also) = (self.launcher.clone(), self.settings.now().folders);
        let known = self.elsewhere.packs.clone();
        let here = self
            .packs()
            .iter()
            .filter_map(|pack| pack.record.place.as_ref());
        let here: HashSet<_> = here.map(|place| place.home.clone()).collect();
        let look = async move || {
            let found = launcher.elsewhere_again(&also, known).await?;
            // One in a folder that nobody looks in any more is still played from here.
            let gone = here.iter().filter(|home| !home.exists()).cloned().collect();
            let packs: Vec<_> = found.packs.into_iter().map(Arc::new).collect();
            let new = packs
                .iter()
                .filter(|theirs| !here.contains(&theirs.place.home));
            let mut linked = Vec::new();
            for theirs in new {
                match take_in(&launcher, theirs).await {
                    Ok(id) => linked.push(id),
                    Err(error) => log::info!("{} can't be taken in: {error}", theirs.name),
                }
            }
            for error in found.broken {
                log::info!("a pack of another launcher can't be read: {error}");
            }
            Ok::<(_, HashSet<PathBuf>, _), Error>((packs, gone, linked))
        };
        self.work(look, cx, |engine, found, cx| {
            engine.elsewhere.is_looking = false;
            engine.elsewhere.since = Some(Instant::now());
            match found {
                Ok((packs, gone, linked)) => {
                    engine.elsewhere.packs = packs;
                    engine.elsewhere.gone = gone;
                    if !linked.is_empty() {
                        return engine.add_packs(linked, cx, |engine, cx| {
                            engine.elsewhere.are_known = true;
                            engine.find_pictures(cx);
                            cx.emit(Changed::Elsewhere);
                        });
                    }
                }
                Err(error) => log::warn!("other launchers can't be looked at: {error}"),
            }
            engine.elsewhere.are_known = true;
            engine.find_pictures(cx);
            cx.emit(Changed::Elsewhere);
        });
    }

    /// Tries once more what didn't work by itself, and says why it doesn't.
    pub(crate) fn link(&mut self, theirs: Arc<Theirs>, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let link = async move || take_in(&launcher, &theirs).await;
        self.work(link, cx, |engine, linked, cx| match linked {
            Ok(id) => engine.add_packs(vec![id], cx, |_, _| {}),
            Err(error) => engine.say(words::error(&error, cx), cx),
        });
    }
}

/// Into the list of packs here, played where it is.
pub(crate) async fn take_in(launcher: &Launcher, theirs: &Theirs) -> Result<String, Error> {
    let instance = launcher.link(theirs).await?;
    if let Some(icon) = &theirs.icon {
        look::give(launcher, &instance.id, &Picture::Icon, icon);
    }
    Ok(instance.id)
}
