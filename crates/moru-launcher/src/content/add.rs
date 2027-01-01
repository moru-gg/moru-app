//! Adding to a pack from a site or from files, and bringing what is there to
//! a newer version: each with what it needs, and all of it to be taken back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use futures_util::{StreamExt, stream};
use moru_core::archive::Archive;
use rayon::prelude::*;

use super::{
    Content, Origin, Problem, change_packs, choose_shader, chosen_shader, pack_id, shader_file,
};
use crate::base::{Base, Stock, whereabouts};
use crate::catalog::{Blocked, Kind, Known, Release};
use crate::download::{Fetch, worker};
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar::ModInfo;
use crate::pack::{Item, OFF, Piece, is_mod, sha1_of, stem};
use crate::progress::{Amount, Lot, Tell, Together};
use crate::setup::Version;
use crate::sites::Site;
use crate::trash::Removed;
use crate::version::compare;
use crate::worlds::SAVES;
use crate::{CancellationToken, Launcher, MissingMod};

/// How many projects are asked about at once.
const AT_ONCE: usize = 8;

/// Something that can be added to a pack, with what comes along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub kind: Kind,
    pub release: Release,
    /// What it does not start without and the pack does not have.
    pub needs: Vec<Release>,
}

/// A file that was put into a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    pub kind: Kind,
    /// From the game folder on.
    pub path: String,
    pub name: String,
    pub version: String,
    /// It came because something else does not start without it.
    pub is_needed: bool,
    /// What it took the place of.
    pub instead: Option<Old>,
}

/// A file that another one took the place of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Old {
    pub path: String,
    pub version: String,
    /// It is in the trash.
    pub removed: Removed,
    piece: Option<Piece>,
    held_back: Option<Version>,
}

/// A file on its way into a pack.
struct Wanted {
    kind: Kind,
    /// Where it goes, from the game folder on.
    path: String,
    /// What of it is known, when it came from a site.
    piece: Option<Piece>,
    from: From,
    is_needed: bool,
    /// The one it is to take the place of, when that is known.
    instead: Option<String>,
}

enum From {
    Store,
    Here(PathBuf),
}

impl Wanted {
    /// A mod of the pack's own, for its old place.
    fn again(path: String, piece: Piece) -> Self {
        Self {
            kind: Kind::Mod,
            path,
            piece: Some(piece),
            from: From::Store,
            is_needed: true,
            instead: None,
        }
    }
}

/// A mod the pack has itself, and that is not on.
pub(crate) struct Own {
    /// All it answers to. What it calls itself comes first.
    ids: Vec<String>,
    name: String,
    /// From the game folder on.
    path: String,
    /// Its file, which is gone. None for one that is only switched off.
    piece: Option<Piece>,
}

impl Launcher {
    /// The newest release of a project that runs in this pack, and none when
    /// it has none.
    pub async fn offer(
        &self,
        instance: &Instance,
        kind: Kind,
        project: &Item,
        cancel: &CancellationToken,
    ) -> Result<Option<Offer>, Error> {
        let loader = instance.loader.as_ref().map(|loader| loader.kind);
        let best = self.best(project, kind, &instance.game, loader, cancel);
        let Some(release) = best.await? else {
            return Ok(None);
        };
        let needs = self
            .needs_of(instance, std::slice::from_ref(&release), cancel)
            .await?;
        Ok(Some(Offer {
            kind,
            release,
            needs,
        }))
    }

    /// Adds what was offered. If the pack has the same mod in another version,
    /// that one goes. A data pack goes into a world.
    pub async fn add(
        &self,
        instance: &Instance,
        offer: &Offer,
        world: Option<&str>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Put>, Error> {
        let mut wanted = vec![wanted(offer.kind, &offer.release, world, false)?];
        for needed in &offer.needs {
            wanted.push(self::wanted(Kind::Mod, needed, None, true)?);
        }
        self.put(instance, wanted, tell, cancel).await
    }

    /// Adds files of the person's, each to where such files go, whatever he
    /// took it for.
    pub async fn add_files(
        &self,
        instance: &Instance,
        kind: Kind,
        files: &[PathBuf],
        world: Option<&str>,
    ) -> Result<Vec<Put>, Error> {
        let files = files.to_vec();
        let kinds = worker(move || {
            let kinds = files.into_iter().map(|file| (kind_of(&file), file));
            kinds.collect::<Vec<_>>()
        });
        let mut all = Vec::new();
        for (found, file) in kinds.await {
            let name = file.file_name().and_then(|name| name.to_str());
            let unusable = || Error::unreadable(file.display().to_string(), "no mod and no pack");
            let kind = found.ok_or_else(unusable)?.unwrap_or(kind);
            all.push(Wanted {
                kind,
                path: folder(kind, world)? + files::single(name.ok_or_else(unusable)?)?,
                piece: None,
                from: From::Here(files::absolute(&file)?),
                is_needed: false,
                instead: None,
            });
        }
        self.put(instance, all, &|_| {}, &CancellationToken::new())
            .await
    }

    /// Asks the sites what these are, and whether there is something newer
    /// for this pack.
    pub async fn look_up(
        &self,
        instance: &Instance,
        contents: &mut [Content],
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let mut sums = self.sums(instance, contents).await?;
        for one in contents.iter().filter(|one| one.origin == Origin::Moru) {
            sums.remove(&one.path);
        }
        let all: Vec<String> = sums.values().cloned().collect();
        let known = self.known(&all, cancel).await?;
        let loader = instance.loader.as_ref().map(|loader| loader.kind);
        let game = instance.game.as_str();
        let sha1s: Vec<String> = known.keys().cloned().collect();
        let mut newest = self
            .modrinth_updates(&sha1s, game, loader, true, cancel)
            .await?;
        // Who only ever has betas is on one.
        let rest: Vec<String> = sha1s
            .into_iter()
            .filter(|sha1| !newest.contains_key(sha1))
            .collect();
        if !rest.is_empty() {
            let more = self.modrinth_updates(&rest, game, loader, false, cancel);
            newest.extend(more.await?);
        }
        let nameless = contents.iter().filter(|one| one.item.is_none());
        let nameless = nameless.filter_map(|one| Some((&one.path, sums.get(&one.path)?)));
        let found = self.known_of_rest(instance, nameless, &known, cancel);
        let found = found.await?;
        let mut others = Vec::new();
        for (place, content) in contents.iter_mut().enumerate() {
            let Some(sha1) = sums.get(&content.path) else {
                continue;
            };
            let Some(known) = known.get(sha1) else {
                if let Some(found) = found.get(sha1) {
                    content.item = Some(found.item.clone());
                }
                let item = content.item.clone();
                others.extend(
                    item.filter(|item| self.is_open(item.site))
                        .map(|item| (place, item)),
                );
                continue;
            };
            content.item = Some(known.item.clone());
            let newer = newest.remove(sha1).filter(|release| {
                release.published > known.published
                    && release.file.as_ref().is_some_and(|file| file.sha1 != *sha1)
            });
            content.update = newer;
        }
        others.retain(|(_, item)| item.site == Site::CurseForge);
        let items: Vec<Item> = others.iter().map(|(_, item)| item.clone()).collect();
        let newest = self.curseforge_updates(&items, game, loader, cancel);
        let newest = match newest.await {
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            newest => newest.unwrap_or_default(),
        };
        for (place, item) in others {
            let number = |item: &Item| item.version.as_ref()?.parse::<u64>().ok();
            let newer = newest.get(&item.project);
            let newer = newer.filter(|release| number(&release.item) > number(&item));
            contents[place].update = newer.cloned();
        }
        Ok(())
    }

    /// What CurseForge says of those files of a pack that are not in `known`,
    /// by their SHA-1. Without an answer they have no name.
    pub(crate) async fn known_of_rest(
        &self,
        instance: &Instance,
        files: impl Iterator<Item = (&String, &String)>,
        known: &HashMap<String, Known>,
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Known>, Error> {
        let files = files.filter(|(_, sha1)| !known.contains_key(*sha1));
        let files = files.map(|(path, sha1)| (path.clone(), sha1.clone()));
        let (game, files) = (self.game_folder(instance), files.collect());
        match self.curseforge_known(&game, files, cancel).await {
            Err(Error::Cancelled) => Err(Error::Cancelled),
            found => Ok(found.unwrap_or_default()),
        }
    }

    /// Brings some of what is in a pack to the versions [`Launcher::look_up`]
    /// found, with what those need.
    pub async fn update(
        &self,
        instance: &Instance,
        contents: &[Content],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Put>, Error> {
        let updates: Vec<(&Content, &Release)> = contents
            .iter()
            .filter_map(|content| Some((content, content.update.as_ref()?)))
            .collect();
        let releases: Vec<Release> = updates
            .iter()
            .filter(|(content, _)| content.kind == Kind::Mod)
            .map(|(_, release)| (*release).clone())
            .collect();
        let needs = self.needs_of(instance, &releases, cancel).await?;
        let mut all = Vec::with_capacity(updates.len() + needs.len());
        for (content, release) in updates {
            let mut wanted = wanted(content.kind, release, None, false)?;
            let folder = content
                .path
                .rfind('/')
                .map_or("", |at| &content.path[..=at]);
            let name = wanted.path.rsplit('/').next().unwrap_or_default();
            wanted.path = format!("{folder}{name}");
            wanted.instead = Some(content.path.clone());
            all.push(wanted);
        }
        for needed in &needs {
            all.push(wanted(Kind::Mod, needed, None, true)?);
        }
        self.put(instance, all, tell, cancel).await
    }

    /// Adds what mods of this pack do not start without. What nobody was found
    /// to have stays a [`Problem::Missing`].
    pub async fn add_missing(
        &self,
        instance: &Instance,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Put>, Error> {
        let contents = self.contents(instance, Kind::Mod).await?;
        let needing: Vec<(&Content, Vec<&str>)> = contents
            .iter()
            .filter_map(|content| match &content.problem {
                Some(Problem::Missing(needs)) => {
                    let ids = needs.iter().map(|need| need.id.as_str());
                    Some((content, ids.collect()))
                }
                _ => None,
            })
            .collect();
        if needing.is_empty() {
            return Ok(Vec::new());
        }
        let mods: Vec<Content> = needing.iter().map(|(one, _)| (*one).clone()).collect();
        let sums = self.sums(instance, &mods).await?;
        let all: Vec<String> = sums.values().cloned().collect();
        let known = self.known(&all, cancel).await?;
        // What their sites say that they need, and what is called the same.
        let mut projects: Vec<Item> = known.into_values().flat_map(|known| known.needs).collect();
        let mut missing: Vec<&str> = needing.into_iter().flat_map(|(_, ids)| ids).collect();
        missing.sort_unstable();
        missing.dedup();
        projects.extend(missing.iter().map(|id| Item {
            site: Site::Modrinth,
            project: (*id).to_owned(),
            version: None,
        }));
        let loader = instance.loader.as_ref().map(|loader| loader.kind);
        let mut have: HashSet<String> = HashSet::new();
        let asked = projects
            .iter()
            .map(|project| self.best(project, Kind::Mod, &instance.game, loader, cancel));
        let answers: Vec<_> = stream::iter(asked).buffered(AT_ONCE).collect().await;
        let mut releases = Vec::new();
        for answer in answers {
            match answer {
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Ok(Some(release)) if have.insert(release.item.project.clone()) => {
                    releases.push(release);
                }
                _ => {}
            }
        }
        self.fetch(&releases, tell, cancel).await?;
        // Only the file itself says whether it is what is missing.
        let (store, version) = (self.0.store.clone(), instance.version());
        let ids: Vec<String> = missing.into_iter().map(str::to_owned).collect();
        let releases = worker(move || {
            let mut ids = ids;
            releases.retain(|release| {
                let file = release.file.as_ref();
                let info = file.and_then(|file| ModInfo::read(&store.file(&file.sha1), &version));
                let Some(info) = info else {
                    return false;
                };
                let before = ids.len();
                ids.retain(|id| !info.answers_to(id));
                ids.len() < before
            });
            releases
        })
        .await;
        let more = self.needs_of(instance, &releases, cancel).await?;
        let all = releases.iter().chain(&more);
        let all = all.map(|release| wanted(Kind::Mod, release, None, true));
        let all = all.collect::<Result<Vec<_>, _>>()?;
        self.put(instance, all, tell, cancel).await
    }

    /// Says what these are called that the pack has itself.
    pub async fn name_missing(&self, instance: &Instance, missing: &mut [MissingMod]) {
        let Ok((own, _)) = self.own_of(instance, missing).await else {
            return;
        };
        for one in missing {
            let itself = own.iter().find(|own| own.ids.first() == Some(&one.id));
            one.name = itself.map(|own| own.name.clone());
        }
    }

    /// Switches those of these on that the pack has itself, and puts back the
    /// files of those that somebody took out of its folder. Says whether there
    /// were any, and which nobody gives us.
    pub(crate) async fn put_own_back(
        &self,
        instance: &Instance,
        missing: &[MissingMod],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(bool, Vec<Own>), Error> {
        let _hold = self.0.store.hold()?;
        let (mut own, archive) = self.own_of(instance, missing).await?;
        let listed = own.iter().filter_map(|own| {
            let piece = own.piece.as_ref().filter(|piece| piece.member.is_none())?;
            Some((&*own.path, piece))
        });
        let together = Together::new(tell);
        let rest = self.get_most(listed.collect(), &together, cancel).await?;
        let is_left = |own: &mut Own| {
            let piece = own.piece.as_ref();
            piece.is_some_and(|piece| rest.iter().any(|one| one.sha1 == piece.sha1))
        };
        let left: Vec<Own> = own.extract_if(.., is_left).collect();
        let is_any = !own.is_empty();
        let (mut off, mut gone) = (Vec::new(), Vec::new());
        for own in own {
            let Some(piece) = own.piece else {
                off.push(own.path);
                continue;
            };
            if piece.member.is_some() {
                let archive = archive.clone();
                self.stock_up(&own.path, &piece, archive, tell, cancel)
                    .await?;
            }
            gone.push(Wanted::again(own.path, piece));
        }
        if !off.is_empty() {
            let switch = self.switch(instance, Kind::Mod, &off, true, tell, cancel);
            switch.await?;
        }
        if !gone.is_empty() {
            self.place(instance, gone).await?;
        }
        Ok((is_any, left))
    }

    /// Has the person get those that nobody gives us, as far as they are still
    /// missing. Says whether there were any.
    pub(crate) async fn have_own_got(
        &self,
        instance: &Instance,
        mut own: Vec<Own>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        if own.is_empty() {
            return Ok(false);
        }
        let _hold = self.0.store.hold()?;
        let there = self.contents(instance, Kind::Mod).await?;
        own.retain(|own| {
            let is_it = |one: &Content| one.is_on && one.ids.contains(&own.ids[0]);
            !there.iter().any(is_it)
        });
        let own = own.into_iter();
        let gone: Vec<_> = own
            .filter_map(|own| Some(Wanted::again(own.path, own.piece?)))
            .collect();
        if gone.is_empty() {
            return Ok(false);
        }
        let files = gone.iter();
        let files = files.filter_map(|one| Some(one.piece.as_ref()?.blocked(&one.path)));
        self.get_by_hand(files.collect(), &Together::new(tell), cancel)
            .await?;
        self.place(instance, gone).await?;
        Ok(true)
    }

    /// Which of these the pack has itself, and its archive.
    async fn own_of(
        &self,
        instance: &Instance,
        missing: &[MissingMod],
    ) -> Result<(Vec<Own>, Option<String>), Error> {
        let missing = missing.iter().filter(|one| one.has.is_none());
        let ids: Vec<String> = missing.map(|one| one.id.clone()).collect();
        let contents = self.contents(instance, Kind::Mod).await?;
        let (home, game) = (self.home(&instance.id)?, self.game_folder(instance));
        let (store, version) = (self.0.store.clone(), instance.version());
        let launcher = self.clone();
        worker(move || {
            let base = Base::read(&home)?;
            // What moru switched off does not run in this version.
            let is_off = |one: &Content| !one.is_on && !base.held_back.contains_key(&one.path);
            let off = contents.into_iter().filter(is_off).map(|one| Own {
                ids: one.ids,
                name: one.name,
                path: one.path,
                piece: None,
            });
            let mut all: Vec<Own> = off.collect();
            let mut stock = Stock::open(&store, base.archive.as_deref());
            for (path, piece) in base.pieces.iter().chain(&base.added) {
                if !is_mod(path) || whereabouts(&game, path).is_some() {
                    continue;
                }
                let (ids, name) = match stock.info(piece, &version) {
                    Some(info) => {
                        let ids = std::iter::once(info.id).chain(info.also);
                        (ids.collect(), info.name)
                    }
                    // Another launcher has put it there: all that is known of
                    // it is what it was called.
                    None if base.is_partial && launcher.can_get(path, piece) => {
                        let Some(id) = ids.iter().find(|id| is_called(path, id)) else {
                            continue;
                        };
                        (vec![id.clone()], id.clone())
                    }
                    None => continue,
                };
                all.push(Own {
                    ids,
                    name,
                    path: path.clone(),
                    piece: Some(piece.clone()),
                });
            }
            let mut own = Vec::new();
            for id in &ids {
                // The mod itself comes before one that only has it inside.
                let itself = all.iter().position(|one| one.ids.first() == Some(id));
                let any = || all.iter().position(|one| one.ids.contains(id));
                if let Some(at) = itself.or_else(any) {
                    own.push(all.remove(at));
                }
            }
            Ok((own, base.archive))
        })
        .await
    }

    /// Brings a file of the pack to where all others come from.
    async fn stock_up(
        &self,
        path: &str,
        piece: &Piece,
        archive: Option<String>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        if piece.member.is_none() {
            return self.get_mods(vec![(path, piece)], tell, cancel).await;
        }
        let (store, piece) = (self.0.store.clone(), piece.clone());
        worker(move || {
            let kept = store.file(&piece.sha1);
            if kept.is_file() {
                return Ok(());
            }
            Stock::open(&store, archive.as_deref()).lay(&piece, &kept)
        })
        .await
    }

    /// Puts the pack's own version of a mod back in the place of the person's.
    pub async fn back_to_pack(
        &self,
        instance: &Instance,
        content: &Content,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Put, Error> {
        let _hold = self.0.store.hold()?;
        let (home, game) = (self.home(&instance.id)?, self.game_folder(instance));
        let (store, one) = (self.0.store.clone(), content.clone());
        let version = instance.version();
        let found = worker(move || {
            let base = Base::read(&home)?;
            let mut stock = Stock::open(&store, base.archive.as_deref());
            let named = base.pieces.get_key_value(&one.path);
            let found = named.or_else(|| {
                let mut gone = base
                    .pieces
                    .iter()
                    .filter(|(name, _)| is_mod(name) && whereabouts(&game, name).is_none());
                gone.find(|(_, piece)| {
                    let was = stock.info(piece, &version);
                    was.is_some_and(|was| one.ids.first().is_some_and(|id| was.answers_to(id)))
                })
            });
            let found = found.map(|(name, piece)| (name.clone(), piece.clone()));
            Ok::<_, Error>((found, base.archive))
        });
        let (found, archive) = found.await?;
        let (path, piece) = found.ok_or_else(|| Error::NoVersion {
            what: format!("{} in the pack", content.name),
        })?;
        self.stock_up(&path, &piece, archive, tell, cancel).await?;
        let wanted = Wanted {
            kind: content.kind,
            path,
            piece: Some(piece),
            from: From::Store,
            is_needed: false,
            instead: Some(content.path.clone()),
        };
        let mut put = self.place(instance, vec![wanted]).await?;
        put.pop().ok_or(Error::Cancelled)
    }

    /// The name and the origin of a file moru has put into a pack.
    pub(crate) async fn laid(&self, instance: &Instance, path: &Path) -> Option<(String, Piece)> {
        let (home, game) = (self.home(&instance.id).ok()?, self.game_folder(instance));
        let (launcher, path) = (self.clone(), path.to_owned());
        worker(move || {
            let name = path.strip_prefix(&game).ok()?.to_str()?.replace('\\', "/");
            let base = Base::read(&home).ok()?;
            let piece = base.added.get(&name).or_else(|| base.pieces.get(&name))?;
            launcher
                .can_get(&name, piece)
                .then(|| (name.clone(), piece.clone()))
        })
        .await
    }

    /// Gets a file that is broken once more, and puts it in its place.
    pub(crate) async fn lay_again(
        &self,
        instance: &Instance,
        path: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let _hold = self.store().hold()?;
        let Some((name, piece)) = self.laid(instance, path).await else {
            return Ok(false);
        };
        if piece.member.is_none() {
            // What is in the store is held against its checksum here.
            let (files, together) = (vec![(&*name, &piece)], Together::new(tell));
            let rest = self.get_most(files, &together, cancel).await?;
            self.get_by_hand(rest, &together, cancel).await?;
        }
        let _held = self.quiet(instance).await?;
        let (home, store, to) = (
            self.home(&instance.id)?,
            self.store().clone(),
            path.to_owned(),
        );
        worker(move || {
            let base = Base::read(&home)?;
            let part = files::part(&to);
            Stock::open(&store, base.archive.as_deref()).lay(&piece, &part)?;
            files::rename(&part, &to).map_err(|error| Error::file(to, error))?;
            Ok(true)
        })
        .await
    }

    /// Undoes what [`Launcher::add`], [`Launcher::update`] and the others did.
    pub async fn take_out(&self, instance: &Instance, puts: &[Put]) -> Result<(), Error> {
        let _held = self.quiet(instance).await?;
        let (launcher, instance, puts) = (self.clone(), instance.clone(), puts.to_vec());
        worker(move || {
            let (home, game) = (
                launcher.home(&instance.id)?,
                launcher.game_folder(&instance),
            );
            let mut base = Base::read(&home)?;
            for put in puts.into_iter().rev() {
                if let Some((there, _)) = whereabouts(&game, &put.path) {
                    launcher.throw_now(&instance, &there, &put.name)?;
                }
                base.added.remove(&put.path);
                let Some(old) = put.instead else {
                    continue;
                };
                launcher.bring_back_now(&old.removed)?;
                if let Some(piece) = old.piece {
                    base.added.insert(old.path.clone(), piece);
                }
                if let Some(ran_in) = old.held_back {
                    base.held_back.insert(old.path.clone(), ran_in);
                }
                rename_choice(&game, &instance, put.kind, &put.path, &old.path)?;
            }
            base.write(&home)
        })
        .await
    }

    /// Everything that the pack does not have and `releases` do not start
    /// without, and what that needs in turn.
    async fn needs_of(
        &self,
        instance: &Instance,
        releases: &[Release],
        cancel: &CancellationToken,
    ) -> Result<Vec<Release>, Error> {
        if releases.iter().all(|release| release.needs.is_empty()) {
            return Ok(Vec::new());
        }
        let mut there = self.contents(instance, Kind::Mod).await?;
        // A pack of CurseForge's has its mods by the numbers they have there.
        let mut seen: HashSet<String> = projects_on(&there).collect();
        // What came with a pack's file is not known by any name yet.
        let unknown: Vec<Content> = there
            .iter()
            .filter(|content| {
                let item = content.item.as_ref();
                item.is_none_or(|item| item.site != Site::Modrinth)
            })
            .cloned()
            .collect();
        let sums = self.sums(instance, &unknown).await?;
        let all: Vec<String> = sums.values().cloned().collect();
        let known = self.known(&all, cancel).await?;
        for content in &mut there {
            if let Some(known) = sums.get(&content.path).and_then(|sha1| known.get(sha1)) {
                content.item = Some(known.item.clone());
            }
        }
        seen.extend(projects_on(&there));
        seen.extend(releases.iter().map(|release| release.item.project.clone()));
        let loader = instance.loader.as_ref().map(|loader| loader.kind);
        let mut next: Vec<Item> = releases.iter().flat_map(|one| one.needs.clone()).collect();
        let mut all = Vec::new();
        while !next.is_empty() {
            next.retain(|item| seen.insert(item.project.clone()));
            let asked = next
                .iter()
                .map(|item| self.best(item, Kind::Mod, &instance.game, loader, cancel));
            let answers: Vec<_> = stream::iter(asked).buffered(AT_ONCE).collect().await;
            next = Vec::new();
            for answer in answers {
                // One that has nothing for this game is said to be missing by
                // the mod itself, if it is.
                if let Some(release) = answer? {
                    next.extend(release.needs.iter().cloned());
                    all.push(release);
                }
            }
        }
        Ok(all)
    }

    /// What their sites know of the files of these, by their paths.
    pub(crate) async fn known_of(
        &self,
        instance: &Instance,
        contents: &[Content],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, Known>, Error> {
        let sums = self.sums(instance, contents).await?;
        let all: Vec<String> = sums.values().cloned().collect();
        let mut known = self.known(&all, cancel).await?;
        let found = self.known_of_rest(instance, sums.iter(), &known, cancel);
        known.extend(found.await?);
        let of = |(path, sha1): (String, String)| Some((path, known.get(&sha1)?.clone()));
        Ok(sums.into_iter().filter_map(of).collect())
    }

    /// The SHA-1 of the files of these, by their paths. Folders have none.
    async fn sums(
        &self,
        instance: &Instance,
        contents: &[Content],
    ) -> Result<HashMap<String, String>, Error> {
        let (game, home) = (self.game_folder(instance), self.home(&instance.id)?);
        let paths: Vec<String> = contents.iter().map(|one| one.path.clone()).collect();
        worker(move || {
            let base = Base::read(&home)?;
            let sums = paths.into_par_iter().filter_map(|path| {
                if let Some(sha1) = base.as_noted(&game, &path) {
                    return Some((path, sha1));
                }
                let (file, _) = whereabouts(&game, &path)?;
                Some((path, sha1_of(&file).ok()?))
            });
            Ok(sums.collect())
        })
        .await
    }

    async fn fetch(
        &self,
        releases: &[Release],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let files = releases.iter().filter_map(|release| {
            let file = release.file.as_ref()?;
            Some((&*file.name, file.piece(release.item.clone())))
        });
        let files: Vec<(&str, Piece)> = files.collect();
        let files = files.iter().map(|(name, piece)| (*name, piece));
        self.get_mods(files.collect(), tell, cancel).await
    }

    async fn get_mods(
        &self,
        files: Vec<(&str, &Piece)>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let rest = self.get_most(files, &Together::new(tell), cancel).await?;
        match rest.len() {
            0 => Ok(()),
            files => Err(Error::Blocked { files }),
        }
    }

    /// Says which of them nobody gives us. Whatever kind they are of, all of
    /// these are counted.
    async fn get_most(
        &self,
        files: Vec<(&str, &Piece)>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Blocked>, Error> {
        let (mut fetches, mut its) = (Vec::with_capacity(files.len()), HashMap::new());
        for (name, piece) in files {
            let mut fetch = piece.fetch(name, self)?;
            fetch.is_counted = true;
            if fetch.urls.is_empty() || self.is_from_curseforge(name, piece) {
                its.insert(fetch.path.clone(), piece.blocked(name));
            }
            fetches.push(fetch);
        }
        let heard = together.batch(Lot::Mods, Amount::default());
        let has_ways = |file: &Fetch| its.contains_key(&file.path);
        let got = self
            .0
            .downloads
            .get_most(fetches, &has_ways, &heard, cancel);
        let (_, lacking) = got.await?;
        let lacking = lacking.iter().filter_map(|file| its.get(&file.path));
        self.get_from_modrinth(lacking.cloned().collect(), together, cancel)
            .await
    }

    async fn put(
        &self,
        instance: &Instance,
        wanted: Vec<Wanted>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Put>, Error> {
        let _hold = self.0.store.hold()?;
        let pieces = wanted
            .iter()
            .filter_map(|one| Some((&*one.path, one.piece.as_ref()?)));
        self.get_mods(pieces.collect(), tell, cancel).await?;
        self.place(instance, wanted).await
    }

    /// Puts files where they go once all of them are here.
    async fn place(&self, instance: &Instance, wanted: Vec<Wanted>) -> Result<Vec<Put>, Error> {
        let _held = self.quiet(instance).await?;
        let (launcher, instance) = (self.clone(), instance.clone());
        worker(move || launcher.place_now(&instance, wanted)).await
    }

    fn place_now(&self, instance: &Instance, wanted: Vec<Wanted>) -> Result<Vec<Put>, Error> {
        let (home, game) = (self.home(&instance.id)?, self.game_folder(instance));
        let mut base = Base::read(&home)?;
        let mut there = if wanted.iter().any(|one| one.kind == Kind::Mod) {
            super::list::contents(&game, &base, self.store(), instance, Kind::Mod)?
        } else {
            Vec::new()
        };
        let mut puts = Vec::with_capacity(wanted.len());
        let mut done = || {
            // What others need comes first: whoever starts the game in the
            // middle of this has too much rather than too little.
            for one in wanted.iter().rev() {
                let put = self.place_one(instance, &game, &mut base, &mut there, one)?;
                puts.extend(put);
            }
            Ok(())
        };
        let result: Result<(), Error> = done();
        base.write(&home)?;
        puts.reverse();
        match result {
            Ok(()) => Ok(puts),
            Err(error) => {
                for put in &puts {
                    let _ = files::remove(&game.join(&put.path));
                    if let Some(old) = &put.instead {
                        let _ = self.bring_back_now(&old.removed);
                    }
                }
                Err(error)
            }
        }
    }

    fn place_one(
        &self,
        instance: &Instance,
        game: &Path,
        base: &mut Base,
        there: &mut Vec<Content>,
        wanted: &Wanted,
    ) -> Result<Option<Put>, Error> {
        let from = match (&wanted.from, &wanted.piece) {
            (From::Here(path), _) => path.clone(),
            (From::Store, Some(piece)) => self.store().file(&piece.sha1),
            (From::Store, None) => return Ok(None),
        };
        let info = (wanted.kind == Kind::Mod)
            .then(|| ModInfo::read(&from, &instance.version()))
            .flatten()
            .unwrap_or_default();
        let same = there.iter().position(|content| {
            wanted.instead.as_ref() == Some(&content.path)
                || !info.id.is_empty() && content.ids.contains(&info.id)
        });
        // Somebody answers for it already, perhaps under another name.
        if wanted.is_needed && same.is_some_and(|place| there[place].is_on) {
            return Ok(None);
        }
        let same = same.map(|place| there.remove(place));
        let old = same
            .as_ref()
            .map(|content| content.path.clone())
            .or_else(|| wanted.instead.clone())
            .or_else(|| {
                let taken =
                    whereabouts(game, &wanted.path).is_some() || game.join(&wanted.path).exists();
                taken.then(|| wanted.path.clone())
            });
        if from == game.join(&wanted.path) {
            return Ok(None);
        }
        // The one that was off stays off, unless it is what somebody needs, or
        // moru switched it off because it did not run in this version.
        let held_back = old.as_ref().and_then(|path| base.held_back.remove(path));
        let is_on = wanted.is_needed
            || held_back.is_some()
            || same.as_ref().is_none_or(|content| content.is_on);
        let instead = match old {
            Some(path) => {
                let file =
                    whereabouts(game, &path).map_or_else(|| game.join(&path), |found| found.0);
                if file.symlink_metadata().is_ok() {
                    let name = path.rsplit('/').next().unwrap_or(&path);
                    Some(Old {
                        removed: self.throw_now(instance, &file, name)?,
                        version: same.map(|content| content.version).unwrap_or_default(),
                        piece: base.added.remove(&path),
                        held_back,
                        path,
                    })
                } else {
                    None
                }
            }
            None => None,
        };
        let mark = if is_on { "" } else { OFF };
        let to = files::inside(game, &format!("{}{mark}", wanted.path))?;
        let laid = match (&wanted.from, &wanted.piece) {
            (From::Store, Some(piece)) => {
                crate::store::place(&self.store().file(&piece.sha1), &to).map(|_| ())
            }
            _ => files::copy(&from, &to),
        };
        if let Err(error) = laid {
            if let Some(old) = &instead {
                let _ = self.bring_back_now(&old.removed);
            }
            return Err(error);
        }
        if let Some(old) = &instead {
            rename_choice(game, instance, wanted.kind, &old.path, &wanted.path)?;
        }
        // The pack's own file is the pack's again.
        let is_the_packs = base.pieces.get(&wanted.path).map(|piece| &piece.sha1)
            == wanted.piece.as_ref().map(|piece| &piece.sha1);
        if let Some(piece) = wanted.piece.as_ref().filter(|_| !is_the_packs) {
            base.added.insert(wanted.path.clone(), piece.clone());
        }
        let file = wanted.path.rsplit('/').next().unwrap_or_default();
        Ok(Some(Put {
            kind: wanted.kind,
            path: wanted.path.clone(),
            name: if info.name.is_empty() {
                file.rsplit_once('.')
                    .map_or(file, |(name, _)| name)
                    .to_owned()
            } else {
                info.name
            },
            version: info.version,
            is_needed: wanted.is_needed,
            instead,
        }))
    }
}

/// When a file with another name takes a pack's place, the game's lists have
/// to say so.
fn rename_choice(
    game: &Path,
    instance: &Instance,
    kind: Kind,
    old: &str,
    new: &str,
) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    match kind {
        Kind::ResourcePack => {
            let is_old = compare(&instance.game, "1.13").is_lt();
            let (old, new) = (pack_id(old, is_old), pack_id(new, is_old));
            change_packs(game, &instance.game, |packs| {
                for name in packs.iter_mut().filter(|name| **name == old) {
                    name.clone_from(&new);
                }
            })
        }
        Kind::Shader if chosen_shader(game).as_deref() == old.rsplit('/').next() => {
            choose_shader(game, shader_file(instance), Some(&new.to_owned()))
        }
        _ => Ok(()),
    }
}

/// The projects of those that are switched on.
fn projects_on(contents: &[Content]) -> impl Iterator<Item = String> {
    let on = contents.iter().filter(|content| content.is_on);
    on.filter_map(|content| Some(content.item.as_ref()?.project.clone()))
}

/// Whether a file is named after the mod others call `id`:
/// `mods/cloth-config-forge-11.1.136.jar` after `cloth_config`.
fn is_called(path: &str, id: &str) -> bool {
    let called = stem(path.rsplit('/').next().unwrap_or(path));
    let id = id.chars().filter(|letter| letter.is_alphanumeric());
    let id = id.collect::<String>().to_lowercase();
    let Some(rest) = called.strip_prefix(&*id) else {
        return false;
    };
    let loaders = ["neoforge", "forge", "fabric", "quilt"];
    let after = loaders.iter().find_map(|name| rest.strip_prefix(name));
    let rest = after.unwrap_or(rest);
    let game = rest.strip_prefix("mc").unwrap_or_default();
    rest.is_empty() || game.starts_with(|letter: char| letter.is_ascii_digit())
}

/// The folder for something new, with a slash at its end.
fn folder(kind: Kind, world: Option<&str>) -> Result<String, Error> {
    match world.filter(|_| kind == Kind::DataPack) {
        Some(world) => Ok(format!("{SAVES}/{}/datapacks/", files::single(world)?)),
        None => Ok(kind.folder().to_owned()),
    }
}

fn wanted(
    kind: Kind,
    release: &Release,
    world: Option<&str>,
    is_needed: bool,
) -> Result<Wanted, Error> {
    let file = release.file.as_ref().ok_or_else(|| Error::NoVersion {
        what: format!("file of {}", release.name),
    })?;
    if file.url.is_none() {
        return Err(Error::Blocked { files: 1 });
    }
    Ok(Wanted {
        kind,
        path: folder(kind, world)? + files::single(&file.name)?,
        piece: Some(file.piece(release.item.clone())),
        from: From::Store,
        is_needed,
        instead: None,
    })
}

/// What a file is, by what is in it. None for what is nothing of this, and
/// `Some(None)` for something it does not say.
fn kind_of(path: &Path) -> Option<Option<Kind>> {
    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(kind.as_str(), "jar" | "zip") {
        return None;
    }
    let zip = Archive::open(path).ok()?;
    let names = zip.names();
    let has = |start: &str| names.iter().any(|name| name.starts_with(start));
    if kind == "jar" || has("fabric.mod.json") || has("META-INF/mods.toml") {
        return Some(Some(Kind::Mod));
    }
    Some(if has("shaders/") {
        Some(Kind::Shader)
    } else if has("assets/") {
        Some(Kind::ResourcePack)
    } else if has("data/") {
        Some(Kind::DataPack)
    } else {
        None
    })
}

#[cfg(test)]
mod tests {
    use super::is_called;

    #[test]
    fn a_file_goes_by_the_name_of_its_mod_and_not_by_a_part_of_it() {
        for (file, id, is_it) in [
            ("cloth-config-11.1.136-forge.jar", "cloth_config", true),
            ("curios-forge-5.14.1+1.20.1.jar", "curios", true),
            ("sodium-fabric-mc1.20.1-0.5.8.jar", "sodium", true),
            ("kotlinforforge-4.11.0-all.jar", "kotlinforforge", true),
            ("fabric-api-0.92.6+1.20.1.jar", "fabric-api", true),
            ("fabric-api-0.92.6+1.20.1.jar", "fabric", false),
            ("create-stuff-additions-2.0.5.jar", "create", false),
        ] {
            assert_eq!(is_called(&format!("mods/{file}"), id), is_it, "{file} {id}");
        }
    }
}
