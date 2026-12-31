//! Bringing a pack to another version, newer or older, and a new pack into
//! its folder, which is the same from nothing. What the person added,
//! switched off, changed or played stays his.

mod plan;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::base::{Base, Stock};
use crate::catalog::{Blocked, Kind, Known, Release};
use crate::download::{self, Fetch, worker};
use crate::error::Error;
use crate::files;
use crate::games::FRESH;
use crate::instance::{BASE, GAME, Instance, RECORD, Source};
use crate::pack::{Item, Pack, is_mod};
use crate::process::runs_in;
use crate::progress::{Amount, Getting, Lot, Lots, Stage, Tell, Together, aloud};
use crate::setup::{self, How, Listed, Version, absent};
use crate::sites::Site;
use crate::slow::watched;
use crate::swap::{self, Change, Held, Swap};
use crate::time::now;
use crate::version::compare;
use crate::worlds::{self, Backup, SAVES};
use crate::{CancellationToken, Launcher};

pub(crate) use plan::Lay;
use plan::Plan;

/// What is to be done with a pack, until it is done.
const COMING: &str = "coming.json";
const PAUSE: Duration = Duration::from_millis(200);
/// Questions about mods at the same time.
const AT_ONCE: usize = 8;

/// What another version of a pack would change, before anything is changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub from: Option<Source>,
    pub to: Source,
    /// What it runs on now, and then.
    pub was: Version,
    pub will: Version,
    /// How many mods there are now, and how many there will be, whoever put
    /// them there.
    pub mods: (usize, usize),
    /// Mods that come, go, and come in another version.
    pub adds: Vec<Named>,
    pub drops: Vec<Named>,
    pub updates: Vec<Update>,
    /// The person's own mods, and what becomes of each.
    pub mine: Vec<Mine>,
    /// The pack's mods that he had switched off or deleted, and that stay so.
    pub off: Vec<Named>,
    /// Settings he had changed.
    pub settings: Vec<Setting>,
    /// How many files come or change that are no mods.
    pub others: usize,
    /// What has to be downloaded for it, without the game and its loader.
    pub files: usize,
    pub bytes: u64,
    /// Worlds that were played with the version there is now, which an older
    /// one may not open any more.
    pub worlds: Vec<Opened>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// The name of its folder, and what the person called it.
    pub folder: String,
    pub name: String,
    /// In milliseconds since 1970.
    pub last_played: u64,
    /// When it was copied before the last change; none if it is newer.
    pub backed_up: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub name: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mine {
    pub name: String,
    pub version: String,
    pub fate: Fate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    Stays,
    /// The pack brings it by now, and two of the same do not start.
    InThePack,
    /// It is newer than the pack's, which stays away.
    Newer {
        than: String,
    },
    /// One for the other version of the game comes in its place.
    Updated {
        to: String,
    },
    /// Switched off: there is none for the other version of the game.
    Off,
    /// moru had switched it off for a version it did not run in.
    OnAgain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// From the game folder on.
    pub path: String,
    /// How many of the person's changes in it stay.
    pub kept: usize,
    /// How many the new version makes beside those.
    pub new: usize,
    /// Where his file is, when the new version's had to take its place.
    pub beside: Option<String>,
}

/// What to do with worlds that a newer version has opened when the pack goes
/// back to an older one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Worlds {
    #[default]
    AsTheyAre,
    /// As they were before the last change.
    AsBefore,
}

/// A pack that is on its way: a new one, or another version of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coming {
    pub to: Source,
    pub version: Version,
    /// There is nothing yet that could be played.
    pub is_new: bool,
}

#[derive(Deserialize, Serialize)]
struct Note {
    /// None until it is known what the pack consists of.
    pack: Option<Pack>,
    /// A new pack's version at its site, to be asked for that. Without one
    /// there is nothing in the pack but the game and its loader.
    #[serde(default)]
    wanted: Option<Wanted>,
    is_new: bool,
    #[serde(default)]
    worlds: Worlds,
    /// All that had to come when it was begun. What of it is not missing any
    /// more counts as done, whenever that came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lots: Option<Lots>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Wanted {
    item: Item,
    /// As its maker counts.
    version: String,
    /// The SHA-1 of the file with the list, which can be large by itself.
    file: Option<String>,
}

impl Note {
    /// For a new pack.
    fn new(pack: Option<Pack>, wanted: Option<Wanted>) -> Self {
        Self {
            pack,
            wanted,
            is_new: true,
            worlds: Worlds::AsTheyAre,
            lots: None,
        }
    }
}

/// All of what a pack is made of, and what of that is not here yet.
struct Whole {
    listed: Listed,
    /// None where there is only the game and its loader.
    pack: Option<Pack>,
    knowledge: Knowledge,
    /// The pack's own files that are missing and may be downloaded, and how
    /// much of that is still to come.
    files: Vec<Fetch>,
    open: Amount,
    /// Those of them that CurseForge is asked for, by their places in the
    /// store: if it doesn't give them there are other ways.
    curseforge: HashMap<PathBuf, Blocked>,
    /// All that is still to come, also what the person has to get.
    left: Lots,
}

/// What sites know about files, by SHA-1.
#[derive(Debug, Default)]
struct Knowledge {
    files: HashMap<String, Known>,
    /// Names of projects, by their ids.
    names: HashMap<String, String>,
    /// For the person's mods that do not run in the other version of the
    /// game: the release that does, if there is one.
    others: HashMap<String, Option<Release>>,
}

impl Launcher {
    /// Makes a place for a new pack. It is there from now on, and can be
    /// played once [`Launcher::go_on`] is through.
    pub async fn begin_new(
        &self,
        name: &str,
        pack: &Pack,
        language: Option<&str>,
    ) -> Result<Instance, Error> {
        let mut instance = Instance::new(name, &pack.version)?;
        instance.source = Some(pack.source.clone());
        instance.language = language.map(str::to_owned);
        self.save(&instance).await?;
        self.note(&instance.id, pack, true, Worlds::AsTheyAre)
            .await?;
        Ok(instance)
    }

    /// The same for a version of a pack that nothing is here of. What it
    /// consists of is the first that [`Launcher::go_on`] gets, and until then
    /// its loader is not known. `lots` is what the person was told that it
    /// takes, [`Inside::lots`] and [`Besides::lots`]: from then on he sees how
    /// much of that is here.
    ///
    /// [`Inside::lots`]: crate::Inside::lots
    /// [`Besides::lots`]: crate::Besides::lots
    pub async fn begin_release(
        &self,
        name: &str,
        release: &Release,
        language: Option<&str>,
        lots: Option<Lots>,
    ) -> Result<Instance, Error> {
        let games = release.games.iter();
        let game = games.max_by(|left, right| compare(left, right));
        let nowhere = || Error::NoVersion {
            what: format!("version of the game for {name} {}", release.name),
        };
        let mut instance = Instance::new(name, &Version::vanilla(game.ok_or_else(nowhere)?))?;
        instance.language = language.map(str::to_owned);
        self.save(&instance).await?;
        let wanted = Wanted {
            item: release.item.clone(),
            version: release.name.clone(),
            file: release.file.as_ref().map(|file| file.sha1.clone()),
        };
        let note = Note {
            lots,
            ..Note::new(None, Some(wanted))
        };
        self.write_note(&instance.id, note).await?;
        Ok(instance)
    }

    /// The same for a pack somebody makes himself, with nothing in it yet but
    /// the game and its loader.
    pub async fn begin_made(&self, instance: &Instance) -> Result<(), Error> {
        self.save(instance).await?;
        self.write_note(&instance.id, Note::new(None, None)).await
    }

    /// Notes that a pack is to become `pack`. It stays as it is, and can be
    /// played, until [`Launcher::go_on`] has everything.
    pub async fn begin_change(&self, id: &str, pack: &Pack, worlds: Worlds) -> Result<(), Error> {
        if self.instance(id).await?.place.is_some() {
            return Err(Error::Elsewhere);
        }
        self.note(id, pack, false, worlds).await
    }

    async fn note(&self, id: &str, pack: &Pack, is_new: bool, worlds: Worlds) -> Result<(), Error> {
        let note = Note {
            is_new,
            worlds,
            ..Note::new(Some(pack.clone()), None)
        };
        self.write_note(id, note).await
    }

    async fn write_note(&self, id: &str, note: Note) -> Result<(), Error> {
        let path = self.home(id)?.join(COMING);
        worker(move || files::write_json(&path, &note)).await
    }

    async fn read_note(&self, id: &str) -> Result<Note, Error> {
        let path = self.home(id)?.join(COMING);
        worker(move || files::read_json(&path)).await
    }

    /// What is on its way for a pack, also after moru was closed.
    pub async fn coming(&self, id: &str) -> Result<Option<Coming>, Error> {
        let path = self.home(id)?.join(COMING);
        if !worker(move || path.is_file()).await {
            return Ok(None);
        }
        let note = self.read_note(id).await?;
        let is_new = note.is_new;
        if let Some(pack) = note.pack {
            return Ok(Some(Coming {
                to: pack.source,
                version: pack.version,
                is_new,
            }));
        }
        let instance = self.instance(id).await?;
        let to = match note.wanted {
            Some(wanted) => Source {
                site: wanted.item.site,
                project: Some(wanted.item.project),
                version: wanted.item.version,
                name: instance.name.clone(),
                version_name: wanted.version,
            },
            None => Source {
                site: Site::File,
                project: None,
                version: None,
                name: instance.name.clone(),
                version_name: instance.game.clone(),
            },
        };
        Ok(Some(Coming {
            to,
            version: instance.version(),
            is_new,
        }))
    }

    /// How far a pack on its way is, as [`Launcher::go_on`] will say when it
    /// goes on. None as long as nobody can tell.
    pub async fn so_far(
        &self,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<Getting>, Error> {
        let note = self.read_note(id).await?;
        let _hold = self.0.store.hold()?;
        let left = match (&note.wanted, note.lots) {
            (Some(wanted), Some(lots)) => self.left_of_wanted(wanted, lots).await,
            (Some(_), None) => return Ok(None),
            (None, _) => {
                let instance = self.instance(id).await?;
                let nobody = &Together::new(&|_| {});
                match self.whole(&instance, note.pack, nobody, cancel).await {
                    Err(Error::Offline { .. } | Error::NoAnswer { .. }) => return Ok(None),
                    whole => whole?.left,
                }
            }
        };
        let told = Mutex::new(None);
        let hear = |stage| {
            if let Stage::Getting(getting) = stage {
                *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(*getting);
            }
        };
        Together::new(&hear).expect(note.lots.unwrap_or(left), left);
        Ok(told.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// Of a pack whose own file is not here yet, or only a part of it.
    async fn left_of_wanted(&self, wanted: &Wanted, lots: Lots) -> Lots {
        let Some(sha1) = &wanted.file else {
            return lots;
        };
        let (path, size) = (self.store().file(sha1), lots.pack.bytes);
        let here = worker(move || download::here(&path, size)).await;
        let mut left = lots;
        left.pack.bytes = size.saturating_sub(here);
        left.pack.count = u32::from(left.pack.bytes > 0);
        left
    }

    /// Leaves a pack as it is, or says that it is gone: one that was never
    /// there, in which nobody has made anything yet.
    pub async fn give_up(&self, id: &str) -> Result<bool, Error> {
        let is_new = self.coming(id).await?.is_some_and(|coming| coming.is_new);
        let home = self.home(id)?;
        if is_new {
            let instance = self.instance(id).await?;
            // It goes all at once, or not at all.
            let removed = self.throw_away(&instance, &home, &instance.name).await?;
            self.let_go(removed).await;
            return Ok(true);
        }
        worker(move || {
            for name in [COMING, swap::NEXT] {
                let path = home.join(name);
                files::remove(&path).map_err(|error| Error::file(path, error))?;
            }
            Ok(false)
        })
        .await
    }

    /// What becoming `pack` would change. The names of what is not here yet
    /// come from Modrinth, or from the files' own names. Of a pack that
    /// another launcher put there, the file of its own version may have to
    /// come first, which `tell` hears.
    pub async fn preview(
        &self,
        id: &str,
        pack: &Pack,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Preview, Error> {
        let instance = self.instance(id).await?;
        self.whole_base(&instance, tell, cancel).await?;
        let knowledge = self.knowledge(&instance, pack, true, cancel).await?;
        let launcher = self.clone();
        let pack = pack.clone();
        worker(move || {
            let plan = launcher.plan_change(&instance, &pack, &knowledge)?;
            let store = launcher.store();
            let mine = plan.lays.values().filter_map(|lay| match lay {
                Lay::Piece(piece) => Some(piece),
                _ => None,
            });
            // All of the pack's come: its mods are looked into to tell which
            // of them are here in another version.
            let missing: BTreeMap<&str, u64> = pack
                .pieces
                .values()
                .chain(mine)
                .filter(|piece| piece.member.is_none() && !store.file(&piece.sha1).is_file())
                .map(|piece| (piece.sha1.as_str(), piece.size))
                .collect();
            Ok(Preview {
                files: missing.len(),
                bytes: missing.values().sum(),
                ..plan.preview
            })
        })
        .await
    }

    /// What would go from a pack's folder and what would come, if it became
    /// `pack`.
    pub(crate) async fn lays_of(
        &self,
        instance: &Instance,
        pack: &Pack,
        cancel: &CancellationToken,
    ) -> Result<(BTreeSet<String>, BTreeMap<String, Lay>), Error> {
        self.whole_base(instance, &|_| {}, cancel).await?;
        let knowledge = self.knowledge(instance, pack, false, cancel).await?;
        let (launcher, instance, pack) = (self.clone(), instance.clone(), pack.clone());
        worker(move || {
            let plan = launcher.plan_change(&instance, &pack, &knowledge)?;
            Ok((plan.takes, plan.lays))
        })
        .await
    }

    /// Does what was noted for a pack: gets everything, and when all of it is
    /// here and right, changes the folder at once. For files that nobody gives
    /// us it waits until the person has got them ([`Stage::ByHand`]).
    /// Stopped at any time, also by ending the program, it goes on from there
    /// the next time.
    pub async fn go_on(
        &self,
        id: &str,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let path = self.home(id)?.join(COMING);
        if !path.is_file() {
            return Ok(());
        }
        let Note {
            pack,
            wanted,
            worlds,
            is_new,
            mut lots,
        } = self.read_note(id).await?;
        let _hold = self.0.store.hold()?;
        let together = &Together::new(tell);
        // Of any but a pack that is opened now, nobody knows how much there
        // is before all of it is listed.
        let nobody = &Together::new(&|_| {});
        let hears = match pack.is_none() && wanted.is_some() {
            true => together,
            false => nobody,
        };
        let pack = match wanted {
            Some(wanted) if pack.is_none() => {
                let opened = self.open_wanted(id, &wanted, &mut lots, together, cancel);
                Some(opened.await?)
            }
            _ => pack,
        };
        let instance = self.instance(id).await?;
        if let Some(loader) = &instance.loader {
            together.lists(loader.kind);
        }
        if pack.is_some() {
            self.whole_base(&instance, &|_| {}, cancel).await?;
        }
        let Whole {
            listed,
            pack,
            knowledge,
            files,
            open,
            curseforge,
            left,
        } = self.whole(&instance, pack, hears, cancel).await?;
        let of = match lots {
            Some(lots) => lots,
            None => {
                let mods = pack.as_ref().map_or(0, Pack::mods) as u32;
                let mut of = left;
                of.mods.count = mods.max(left.mods.count);
                // That came just now, and is part of it.
                of.pack = together.of(Lot::Pack);
                let note = Note {
                    pack: pack.clone(),
                    wanted: None,
                    is_new,
                    worlds,
                    lots: Some(of),
                };
                self.write_note(id, note).await?;
                of
            }
        };
        together.expect(of, left);
        let heard = together.batch(Lot::Mods, open);
        let game = self.gather(listed, together, cancel);
        let has_ways = |file: &Fetch| curseforge.contains_key(&file.path);
        let files = self.0.downloads.get_most(files, &has_ways, &heard, cancel);
        let blocked = pack.as_ref().map(|pack| pack.blocked(self));
        let by_hand = self.get_by_hand(blocked.unwrap_or_default(), together, cancel);
        let (_, (_, lacking), ()) = futures_util::future::try_join3(game, files, by_hand).await?;
        let lacking = lacking.iter().filter_map(|file| curseforge.get(&file.path));
        self.get_elsewhere(lacking.cloned().collect(), together, cancel)
            .await?;
        let Some(pack) = pack else {
            let remove = move || files::remove(&path).map_err(|error| Error::file(path, error));
            return worker(remove).await;
        };
        let change = Next {
            pack,
            knowledge,
            worlds,
            is_new,
        };
        self.change_folder(id, change, tell, cancel).await
    }

    /// Finds out what has to come for a pack, and what of that is missing.
    async fn whole(
        &self,
        instance: &Instance,
        pack: Option<Pack>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Whole, Error> {
        let languages: Vec<String> = instance.language.iter().cloned().collect();
        let how = How {
            languages: &languages,
            whole: false,
            fresh: FRESH,
            own: None,
        };
        let version = match &pack {
            Some(pack) => pack.version.clone(),
            None => instance.version(),
        };
        let listed = self.listed(&version, how, together, cancel);
        let knowledge = async {
            match &pack {
                Some(pack) => self.knowledge(instance, pack, false, cancel).await,
                None => Ok(Knowledge::default()),
            }
        };
        let (listed, knowledge) = futures_util::future::try_join(listed, knowledge).await?;
        let own = pack.as_ref().map(|pack| pack.fetches(self));
        let mut files = own.transpose()?.unwrap_or_default();
        let curseforge = pack.as_ref().map(|pack| pack.curseforge_files(self));
        let mut curseforge = curseforge.unwrap_or_default();
        // His own mods in the versions that go with the pack's.
        for release in knowledge.others.values().flatten() {
            let Some(file) = &release.file else {
                continue;
            };
            let piece = file.piece(release.item.clone());
            let path = format!("mods/{}", file.name);
            let fetch = piece.fetch(&path, self)?;
            if self.is_from_curseforge(&path, &piece) {
                curseforge.insert(fetch.path.clone(), piece.blocked(&path));
            }
            files.push(fetch);
        }
        let (files, open, closed) = worker(move || {
            let missing = absent(files, false).into_iter();
            // What has no address the person gets.
            let (files, closed): (Vec<_>, Vec<_>) = missing.partition(|file| !file.urls.is_empty());
            let (open, closed) = (setup::left(&files), setup::left(&closed));
            (files, open, closed)
        })
        .await;
        let left = Lots {
            mods: open + closed,
            ..listed.left()
        };
        Ok(Whole {
            listed,
            pack,
            knowledge,
            files,
            open,
            curseforge,
            left,
        })
    }

    /// Finds out what a new pack consists of, and notes that. `lots` are what
    /// all of it takes; if nobody has said that before, it is found out while
    /// the pack's own file comes.
    async fn open_wanted(
        &self,
        id: &str,
        wanted: &Wanted,
        lots: &mut Option<Lots>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let instance = self.instance(id).await?;
        let known = *lots;
        match known {
            Some(lots) => {
                let left = self.left_of_wanted(wanted, lots).await;
                together.expect(lots, left);
            }
            None => together.expect_anything(),
        }
        let ahead = async {
            let languages: Vec<String> = instance.language.iter().cloned().collect();
            let lots = match known {
                Some(_) => return None,
                None => self.takes(&wanted.item, &languages, cancel).await.ok()??,
            };
            let left = self.left_of_wanted(wanted, lots).await;
            together.expect(lots, left);
            Some(lots)
        };
        let open = self.open_among(&wanted.item, together, cancel);
        let (mut open, mut ahead) = (pin!(open), pin!(ahead));
        let pack = tokio::select! {
            biased;
            // It is all known now, and need not be guessed from afar.
            pack = &mut open => pack?,
            found = &mut ahead => {
                *lots = lots.or(found);
                open.await?
            }
        };
        let _held = self.held(id, cancel).await?;
        let mut instance = self.instance(id).await?;
        instance.game.clone_from(&pack.version.game);
        instance.loader.clone_from(&pack.version.loader);
        instance.source = Some(pack.source.clone());
        self.save(&instance).await?;
        let note = Note {
            lots: *lots,
            ..Note::new(Some(pack.clone()), None)
        };
        self.write_note(id, note).await?;
        Ok(pack)
    }

    /// Takes a pack's folder for itself, so that nobody else changes it or
    /// starts its game.
    pub(crate) async fn held(&self, id: &str, cancel: &CancellationToken) -> Result<Held, Error> {
        let home = self.home(id)?;
        let held = async {
            loop {
                let folder = home.clone();
                if let Some(held) = worker(move || swap::hold(&folder)).await? {
                    return Ok(held);
                }
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(Error::Cancelled),
                    () = tokio::time::sleep(PAUSE) => {}
                }
            }
        };
        watched(|| format!("something else is at the folder of {id}"), held).await
    }

    /// The same, once no game runs in it.
    async fn held_alone(
        &self,
        id: &str,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Held, Error> {
        let game = self.home(id)?.join(GAME);
        loop {
            let held = self.held(id, cancel).await?;
            let folder = game.clone();
            if worker(move || runs_in(&folder)).await.is_none() {
                return Ok(held);
            }
            drop(held);
            self.wait_for_others(&game, tell, cancel).await?;
        }
    }

    async fn change_folder(
        &self,
        id: &str,
        next: Next,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let held = self.held_alone(id, tell, cancel).await?;
        let instance = self.instance(id).await?;
        let home = self.home(id)?;
        let game = home.join(GAME);
        // Before anything of the new version has seen them. Those of a new
        // pack are copies themselves.
        let saves = worlds::names(&game);
        let backups = if next.is_new || saves.is_empty() {
            Vec::new()
        } else {
            worlds::back_up_changed(&game, &saves, tell, cancel).await?
        };
        let launcher = self.clone();
        let stop = cancel.clone();
        aloud(tell, move |told| {
            launcher.swap(instance, next, backups, &held, &stop, told)
        })
        .await
    }

    fn swap(
        &self,
        mut instance: Instance,
        next: Next,
        backups: Vec<PathBuf>,
        held: &Held,
        cancel: &CancellationToken,
        tell: &(dyn Fn(Stage) + Sync),
    ) -> Result<(), Error> {
        let home = self.home(&instance.id)?;
        let game = home.join(GAME);
        let Next {
            pack,
            knowledge,
            worlds,
            is_new,
        } = next;
        let mut plan = self.plan_change(&instance, &pack, &knowledge)?;
        let folder = swap::next(&home)?;
        let stock = Stock::open(self.store(), pack.archive.as_deref());
        let (laid, of) = (AtomicU32::new(0), plan.lays.len() as u32);
        plan.lays
            .par_iter()
            .try_for_each_with(stock, |stock, (name, lay)| {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let to = files::inside(&folder, name)?;
                match lay {
                    Lay::Piece(piece) => stock.lay(piece, &to)?,
                    Lay::Bytes(bytes) => files::write(&to, bytes)?,
                    Lay::Copy(from) => files::copy_with_time(&files::inside(&game, from)?, &to)?,
                }
                let done = laid.fetch_add(1, Relaxed) + 1;
                if done % 64 == 0 || done == of {
                    tell(Stage::Placing { done, of });
                }
                Ok(())
            })?;
        if worlds == Worlds::AsBefore {
            for (world, backup) in swap::last(&home).map(backed_up).unwrap_or_default() {
                worlds::unpack(&backup, &folder.join(SAVES).join(&world))?;
                plan.takes.insert(format!("{SAVES}/{world}"));
                plan.folders.push(format!("{SAVES}/{world}"));
            }
        }
        let coming = home.join(COMING);
        let is_done = |path: &std::path::Path| {
            fs::remove_file(path).map_err(|error| Error::file(path, error))
        };
        let is_it_already = plan.takes.is_empty()
            && plan.lays.is_empty()
            && plan.folders.is_empty()
            && instance.source.as_ref() == Some(&pack.source)
            && instance.version() == pack.version;
        if is_it_already {
            // What it was before its last change can still be had back.
            return is_done(&coming);
        }
        let from = instance.source.replace(pack.source.clone());
        instance.game.clone_from(&pack.version.game);
        instance.loader.clone_from(&pack.version.loader);
        instance.advised_memory_mb = pack.advised_memory_mb;
        instance.java_args.clone_from(&pack.java_args);
        plan.base.note_times(&[&folder, &game]);
        let record = self.record(&instance)?;
        let puts = plan.lays.into_keys().chain(plan.folders);
        let change = Change {
            at: now(),
            from,
            to: Some(pack.source),
            backups,
            mods: swap::mods(&game),
        };
        let swap = Swap {
            home: &home,
            takes: plan.takes,
            puts: puts.collect(),
            records: vec![(BASE, plan.base.bytes()?), (RECORD, record)],
            // The version that a pack was made beside is not one of its own.
            change: (!is_new).then_some(change),
        };
        // They only change their folder now, which takes no time.
        swap.run(held, &mut |_| {})?;
        is_done(&coming)
    }

    fn plan_change(
        &self,
        instance: &Instance,
        pack: &Pack,
        knowledge: &Knowledge,
    ) -> Result<Plan, Error> {
        let home = self.home(&instance.id)?;
        let base = Base::read(&home)?;
        let last = swap::last(&home);
        let since = last.as_ref().map_or(instance.created, |change| change.at);
        let backups = last.map(backed_up).unwrap_or_default();
        let backups = backups.into_iter().filter_map(|(world, path)| {
            let written = path.metadata().ok()?.modified().ok()?;
            Some((world, crate::time::millis(written)))
        });
        plan::Maker {
            game: &self.game_folder(instance),
            instance,
            base: &base,
            pack,
            old: Stock::open(self.store(), base.archive.as_deref()),
            new: Stock::open(self.store(), pack.archive.as_deref()),
            knowledge,
            since,
            backups: backups.collect(),
        }
        .make()
    }

    /// A pack that came from another launcher has only that one's list of what
    /// the pack brought. Its site has all of it.
    async fn whole_base(
        &self,
        instance: &Instance,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let home = self.home(&instance.id)?;
        let folder = home.clone();
        let base = worker(move || Base::read(&folder)).await?;
        let of = instance.source.as_ref().and_then(|source| {
            Some(Item {
                site: source.site,
                project: source.project.clone()?,
                version: Some(source.version.clone()?),
            })
        });
        let Some(of) = of.filter(|of| base.is_partial && self.is_open(of.site)) else {
            return Ok(());
        };
        let pack = self.open_release(&of, tell, cancel).await?;
        let whole = base.of_version(pack.archive, pack.pieces);
        worker(move || whole.write(&home)).await
    }

    /// Asks what the files are that decide about something: the person's own
    /// mods, and with `names` those of the pack that are not here yet.
    async fn knowledge(
        &self,
        instance: &Instance,
        pack: &Pack,
        names: bool,
        cancel: &CancellationToken,
    ) -> Result<Knowledge, Error> {
        let (launcher, asked) = (self.clone(), instance.clone());
        let mine = worker(move || launcher.my_mods(&asked)).await?;
        let mut sha1s: Vec<String> = mine.values().cloned().collect();
        if names {
            let coming = pack.pieces.iter().filter(|(name, piece)| {
                is_mod(name) && piece.member.is_none() && !self.store().file(&piece.sha1).is_file()
            });
            sha1s.extend(coming.map(|(_, piece)| piece.sha1.clone()));
        }
        sha1s.sort();
        sha1s.dedup();
        let mut knowledge = Knowledge::default();
        if sha1s.is_empty() {
            return Ok(knowledge);
        }
        // Without the network it goes by what the files say of themselves.
        let known = self.known(&sha1s, cancel);
        let at = || format!("Modrinth is asked what {} files are", sha1s.len());
        knowledge.files = match watched(at, known).await {
            Ok(files) => files,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => return Ok(knowledge),
        };
        let found = self.known_of_rest(instance, mine.iter(), &knowledge.files, cancel);
        let at = || format!("CurseForge is asked what mods of {} are", instance.id);
        let found = watched(at, found).await?;
        knowledge.files.extend(found);
        if names {
            let mut ids: Vec<String> = knowledge
                .files
                .values()
                .filter(|known| known.item.site == Site::Modrinth)
                .map(|known| known.item.project.clone())
                .collect();
            ids.sort();
            ids.dedup();
            match self.modrinth_titles(&ids, cancel).await {
                Ok(titles) => {
                    let titles = titles.into_iter().map(|(id, (name, _))| (id, name));
                    knowledge.names = titles.collect();
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => {}
            }
        }
        if instance.version().is_like(&pack.version) {
            return Ok(knowledge);
        }
        let loader = pack.version.loader.as_ref().map(|loader| loader.kind);
        let game = &pack.version.game;
        let others = mine.values().filter_map(|sha1| {
            let known = knowledge.files.get(sha1)?;
            let project = Item {
                version: None,
                ..known.item.clone()
            };
            (!known.runs_in(game, loader)).then_some((sha1, project))
        });
        let others: BTreeMap<_, _> = others.collect();
        let count = others.len();
        let best = others.into_iter().map(|(sha1, project)| async move {
            let best = self.best(&project, Kind::Mod, game, loader, cancel);
            match best.await {
                Ok(best) => Ok(Some((sha1.clone(), best))),
                Err(Error::Cancelled) => Err(Error::Cancelled),
                Err(_) => Ok(None),
            }
        });
        let best = stream::iter(best).buffer_unordered(AT_ONCE).try_collect();
        let at = || format!("{count} mods are looked for in another version");
        let best: Vec<_> = watched(at, best).await?;
        knowledge.others = best.into_iter().flatten().collect();
        Ok(knowledge)
    }

    /// The SHA-1 of every mod the pack did not bring, by its name.
    fn my_mods(&self, instance: &Instance) -> Result<BTreeMap<String, String>, Error> {
        let base = Base::read(&self.home(&instance.id)?)?;
        let game = self.game_folder(instance);
        let mine = plan::my_mods(&game, &base, instance.mangchi.as_deref());
        mine.into_par_iter()
            .map(|(name, on_disk)| Ok((name, crate::pack::sha1_of(&game.join(on_disk))?)))
            .collect()
    }

    /// The last change of a pack, which [`Launcher::undo_change`] undoes. None
    /// for one that is as it came.
    pub async fn last_change(&self, id: &str) -> Result<Option<LastChange>, Error> {
        let home = self.home(id)?;
        let last = worker(move || {
            let change = swap::last(&home)?;
            let (at, from, to) = (change.at, change.from.clone(), change.to.clone());
            let worlds = backed_up(change).into_iter();
            let made = |(world, path): (String, PathBuf)| Some((world, Backup::made_at(&path)?));
            Some(LastChange {
                at,
                from,
                to,
                worlds: worlds.filter_map(made).collect(),
            })
        });
        Ok(last.await)
    }

    /// Goes back to what a pack was before its last change, file by file.
    /// Undoing this does the change again.
    ///
    /// What the person added since stays, unless it does not go with the
    /// version that is there then: those mods are switched off, and told.
    /// Undoing that, too, switches them on again.
    pub async fn undo_change(
        &self,
        id: &str,
        worlds: Worlds,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Named>, Error> {
        let held = self.held_alone(id, tell, cancel).await?;
        let left = self.instance(id).await?.version();
        let home = self.home(id)?;
        let game = home.join(GAME);
        let saves = worlds::names(&game);
        // What the version of now has opened may not survive the one before.
        let backups = match saves.is_empty() {
            true => Vec::new(),
            false => worlds::back_up_changed(&game, &saves, tell, cancel).await?,
        };
        let (folder, had) = (home.clone(), game.clone());
        let later = worker(move || {
            let last = swap::last(&folder);
            let held_back = Base::read(&folder)?.held_back;
            swap::undo(&folder, &held, now(), backups, &mut |_| {})?;
            let before = last.as_ref().map(|last| last.mods.clone());
            if worlds == Worlds::AsBefore {
                for (world, backup) in last.map(backed_up).unwrap_or_default() {
                    worlds::replace(&had, &world, &backup)?;
                }
            }
            // One that was changed before moru noted this has none.
            let before = before.filter(|before| !before.is_empty());
            let mut later = swap::mods(&had);
            later.retain(|name| before.as_ref().is_some_and(|before| !before.contains(name)));
            Ok::<_, Error>((held, Left { later, held_back }))
        });
        let (_held, mods) = later.await?;
        if mods.later.is_empty() && mods.held_back.is_empty() {
            return Ok(Vec::new());
        }
        let instance = self.instance(id).await?;
        self.settle_mods(&instance, &left, mods, cancel).await
    }

    /// Off go those of the later mods that do not run in the pack's version,
    /// or are there twice: they are returned. On come those that were off
    /// only because the version it had until now, `left`, was not theirs.
    async fn settle_mods(
        &self,
        instance: &Instance,
        left: &Version,
        Left { later, held_back }: Left,
        cancel: &CancellationToken,
    ) -> Result<Vec<Named>, Error> {
        let mods = self.contents(instance, Kind::Mod).await?;
        let mut asked: Vec<crate::Content> = mods
            .iter()
            .filter(|one| one.is_on && one.origin != crate::Origin::Moru)
            .filter(|one| later.contains(&one.path))
            .cloned()
            .collect();
        // Without the network it goes by what the files say of themselves.
        let known = match self.known_of(instance, &asked, cancel).await {
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            known => known.unwrap_or_default(),
        };
        let loader = instance.loader.as_ref().map(|loader| loader.kind);
        let (home, game) = (self.home(&instance.id)?, self.game_folder(instance));
        let (left, now) = (left.clone(), instance.version());
        worker(move || {
            let is_same = |one: &crate::Content, other: &crate::Content| {
                !one.ids.is_empty() && other.ids.first() == one.ids.first()
            };
            asked.retain(|one| {
                let mut others = mods.iter().filter(|other| other.path != one.path);
                others.any(|other| other.is_on && is_same(one, other))
                    || known.get(&one.path).map_or_else(
                        || !may_run(&game.join(&one.path), &now),
                        |known| !known.runs_in(&now.game, loader),
                    )
            });
            let mut base = Base::read(&home)?;
            for (name, ran_in) in held_back {
                base.held_back.entry(name).or_insert(ran_in);
            }
            base.held_back.retain(|name, ran_in| {
                let is_off = |one: &&crate::Content| one.path == *name && !one.is_on;
                let Some(one) = mods.iter().find(is_off) else {
                    return false;
                };
                let goes = |other: &crate::Content| asked.iter().any(|one| one.path == other.path);
                let mut on = mods.iter().filter(|other| other.is_on && !goes(other));
                let is_replaced = on.any(|other| other.path == *name || is_same(one, other));
                let comes = ran_in.is_like(&now) && !is_replaced;
                !(comes && crate::content::switch_file(&game, name, true).is_ok())
            });
            let mut off = Vec::with_capacity(asked.len());
            let switched = asked.into_iter().try_for_each(|one| {
                crate::content::switch_file(&game, &one.path, false)?;
                base.held_back.insert(one.path, left.clone());
                off.push(Named {
                    name: one.name,
                    version: one.version,
                });
                Ok(())
            });
            base.write(&home)?;
            switched.map(|()| off)
        })
        .await
    }

    /// Makes another pack beside this one that is to become `pack`, for going
    /// back to an older version without touching what there is. What the
    /// person did goes along; of his worlds only those that were copied before
    /// the last change, since what a newer version has opened may not open in
    /// an older one. It can be played once [`Launcher::go_on`] is through.
    /// Nothing is left of one that was cancelled on the way.
    pub async fn begin_beside(
        &self,
        id: &str,
        name: &str,
        pack: &Pack,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Instance, Error> {
        let first = self.instance(id).await?;
        let not_along = [SAVES, "backups", "screenshots"].map(|folder| format!("{folder}/"));
        let goes_along = move |file: &str| {
            let mut not_along = not_along.iter();
            !not_along.any(|folder| file.starts_with(folder.as_str()))
        };
        let copy = self.copy_pack(&first, name, goes_along, tell, cancel);
        let copy = copy.await?;
        let (from, saves) = (self.home(id)?, self.game_folder(&copy).join(SAVES));
        let unpacked = worker(move || {
            let backups = swap::last(&from).map(backed_up).unwrap_or_default();
            backups
                .iter()
                .try_for_each(|(world, backup)| worlds::unpack(backup, &saves.join(world)))
        });
        let noted = match unpacked.await {
            Ok(()) if cancel.is_cancelled() => Err(Error::Cancelled),
            Ok(()) => self.note(&copy.id, pack, true, Worlds::AsTheyAre).await,
            Err(error) => Err(error),
        };
        if let Err(error) = noted {
            let home = self.home(&copy.id)?;
            let _ = worker(move || files::remove(&home)).await;
            return Err(error);
        }
        Ok(copy)
    }
}

/// What the version a pack goes back from leaves behind among its mods.
struct Left {
    /// Those that came since the change that is undone.
    later: Vec<String>,
    held_back: BTreeMap<String, Version>,
}

struct Next {
    pack: Pack,
    knowledge: Knowledge,
    worlds: Worlds,
    is_new: bool,
}

/// What was changed last in a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastChange {
    /// In milliseconds since 1970.
    pub at: u64,
    pub from: Option<Source>,
    pub to: Option<Source>,
    /// The worlds there are copies of from just before, by their folders, and
    /// when those were made, in milliseconds since 1970.
    pub worlds: Vec<(String, u64)>,
}

/// The worlds a change made copies of, and where those are.
fn backed_up(change: Change) -> Vec<(String, PathBuf)> {
    let worlds = change.backups.into_iter().filter(|path| path.is_file());
    worlds
        .filter_map(|path| Some((worlds::of_backup(&path)?, path)))
        .collect()
}

/// Whether nothing in a mod's file says that it does not run.
fn may_run(path: &std::path::Path, version: &Version) -> bool {
    let Some(info) = crate::ModInfo::read(path, version) else {
        return true;
    };
    let Version { game, loader } = version;
    let runs = loader.as_ref().map_or_else(Vec::new, |loader| {
        crate::catalog::runs_with(loader.kind, game)
    });
    let has_loader = info.loaders.is_empty()
        || runs.is_empty()
        || info.loaders.iter().any(|kind| runs.contains(kind));
    has_loader && info.fits_game(game).unwrap_or(true)
}

impl Known {
    fn runs_in(&self, game: &str, loader: Option<crate::LoaderKind>) -> bool {
        let has_loader = |loader| {
            let runs = crate::catalog::runs_with(loader, game);
            self.loaders.iter().any(|kind| runs.contains(kind))
        };
        self.games.iter().any(|known| known == game) && loader.is_none_or(has_loader)
    }
}

impl Launcher {
    /// A new pack from its file or its site to the first start, for whoever
    /// has nothing else to do meanwhile.
    pub async fn bring(
        &self,
        name: &str,
        pack: &Pack,
        language: Option<&str>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Instance, Error> {
        let instance = self.begin_new(name, pack, language).await?;
        self.go_on(&instance.id, tell, cancel).await?;
        self.instance(&instance.id).await
    }

    /// Brings a pack to another version in one go.
    pub async fn change(
        &self,
        id: &str,
        pack: &Pack,
        worlds: Worlds,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        self.begin_change(id, pack, worlds).await?;
        self.go_on(id, tell, cancel).await
    }
}

/// Every file in the store, by SHA-1, that the pack in `home` needs: for what
/// it is, for what it was before its last change, and for what is coming.
pub(crate) fn needs(home: &std::path::Path) -> Result<Vec<String>, Error> {
    let mut all: Vec<String> = Vec::new();
    for base in [Base::read(home)?, swap::base_before(home)?] {
        all.extend(base.needs().map(str::to_owned));
    }
    let coming = home.join(COMING);
    if coming.is_file() {
        let note: Note = files::read_json(&coming)?;
        all.extend(note.wanted.and_then(|wanted| wanted.file));
        if let Some(pack) = note.pack {
            let pieces = pack.pieces.into_values().map(|piece| piece.sha1);
            all.extend(pieces.chain(pack.archive));
        }
    }
    Ok(all)
}
