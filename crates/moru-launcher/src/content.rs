//! What is in a pack: mods, resource packs, shaders and data packs, whose
//! they are, and changing them one by one.

mod add;
mod list;
#[cfg(test)]
mod tests;

use std::path::Path;

use crate::catalog::{Kind, Release, runs_with};
use crate::download::worker;
use crate::elsewhere::surely_fits;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::jar::{self, ModInfo, Need};
use crate::loader::{LoaderKind, LoaderVersion};
use crate::pack::{Item, OFF, is_mod};
use crate::progress::Tell;
use crate::settings::options;
use crate::swap::Held;
use crate::trash::Removed;
use crate::version::compare;
use crate::worlds;
use crate::{
    CancellationToken, Launcher,
    base::{Base, whereabouts},
};

pub use add::{Offer, Old, Put};
pub(crate) use list::{plain_text, without_codes};

/// One of them, by the name of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub kind: Kind,
    /// From the game folder on, without the mark of a switched-off mod.
    pub path: String,
    /// What a mod calls itself for others, and all else it answers to.
    pub ids: Vec<String>,
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub about: String,
    pub bytes: u64,
    pub is_on: bool,
    /// What its site calls it, as far as that is known.
    pub item: Option<Item>,
    /// A newer version for this pack, once [`Launcher::look_up`] has asked.
    pub update: Option<Release>,
    pub origin: Origin,
    /// Names of mods that are on and do not start without it.
    pub needed_by: Vec<String>,
    pub problem: Option<Problem>,
    /// Those a mod says it is for; none for what every loader takes, or none.
    pub loaders: Vec<LoaderKind>,
    /// Blocks or items that a world loses once it is opened without it.
    pub has_things: bool,
    /// Where the picture is: in the file by this name, or nowhere.
    pub(crate) icon: Option<String>,
}

/// Who put it there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Pack,
    /// The person did.
    Mine,
    /// moru did: Mangchi. It keeps it up to date by itself.
    Moru,
    /// The pack has this version of it, and the person another one.
    Changed {
        pack: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It cannot be opened.
    Broken,
    /// It is made for another loader.
    OtherLoader,
    /// What it needs and is not there.
    Missing(Vec<Need>),
    /// The same mod is there in another file as well.
    Twice,
}

impl Launcher {
    /// What there is of `kind` in a pack. Resource packs come in the order
    /// they lie over each other, the one that wins first.
    pub async fn contents(&self, instance: &Instance, kind: Kind) -> Result<Vec<Content>, Error> {
        let (game, home) = (self.game_folder(instance), self.home(&instance.id)?);
        let (store, instance) = (self.0.store.clone(), instance.clone());
        worker(move || {
            let base = Base::read(&home)?;
            list::contents(&game, &base, &store, &instance, kind)
        })
        .await
    }

    /// How many mods there are in a pack, those that are switched off among them. None of them is opened for it.
    pub async fn count_mods(&self, instance: &Instance) -> Result<usize, Error> {
        let game = self.game_folder(instance);
        worker(move || Ok(list::mod_files(&game).len())).await
    }

    /// The picture of one, as its maker drew it.
    pub async fn picture(&self, instance: &Instance, content: &Content) -> Option<Vec<u8>> {
        let game = self.game_folder(instance);
        let (path, name) = (content.path.clone(), content.icon.clone()?);
        worker(move || {
            let (path, _) = crate::base::whereabouts(&game, &path)
                .or_else(|| Some((game.join(&path), true)))?;
            if path.is_dir() {
                return files::read(&path.join(name)).ok();
            }
            jar::icon(&path, &name)
        })
        .await
    }

    /// Switches some of them on or off, all of them or none. Resource packs
    /// and shaders are what the game itself has a list for. Before mods go,
    /// [`Launcher::keep_worlds`].
    pub async fn switch(
        &self,
        instance: &Instance,
        kind: Kind,
        paths: &[String],
        on: bool,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let _held = self.quiet(instance).await?;
        if kind == Kind::Mod && !on {
            self.keep_worlds(instance, paths, tell, cancel).await?;
        }
        let (game, paths) = (self.game_folder(instance), paths.to_vec());
        let is_old = compare(&instance.game, "1.13").is_lt();
        let first = shader_file(instance);
        let is_mangchi = is_mangchi(instance, &paths);
        let home = self.home(&instance.id)?;
        let record = instance.clone();
        worker(move || match kind {
            Kind::ResourcePack => change_packs(&game, &record, |packs| {
                for path in &paths {
                    let id = pack_id(path, is_old);
                    packs.retain(|name| *name != id);
                    if on {
                        packs.push(id);
                    }
                }
            }),
            Kind::Shader => choose_shader(&game, first, paths.first().filter(|_| on)),
            _ => {
                switch_files(&game, &paths, on)?;
                // It is as he wants it from now on, whatever moru did before.
                let mut base = Base::read(&home)?;
                let had = base.held_back.len();
                base.held_back.retain(|name, _| !paths.contains(name));
                if base.held_back.len() < had {
                    base.write(&home)?;
                }
                Ok(())
            }
        })
        .await?;
        if is_mangchi {
            let mut instance = self.instance(&instance.id).await?;
            instance.wants_mangchi = Some(on);
            self.save(&instance).await?;
        }
        Ok(())
    }

    /// Moves a resource pack one place up, over the next one, or down.
    pub async fn move_pack(&self, instance: &Instance, path: &str, up: bool) -> Result<(), Error> {
        let _held = self.quiet(instance).await?;
        let game = self.game_folder(instance);
        let id = pack_id(path, compare(&instance.game, "1.13").is_lt());
        let record = instance.clone();
        worker(move || {
            change_packs(&game, &record, |packs| {
                let Some(place) = packs.iter().position(|name| *name == id) else {
                    return;
                };
                // The last one in the file lies over all others.
                let other = if up { place + 1 } else { place.wrapping_sub(1) };
                if other < packs.len() {
                    packs.swap(place, other);
                }
            })
        })
        .await
    }

    /// Switches a resource pack on where it was before: right over `under`, or
    /// under all others.
    pub async fn lay_over(
        &self,
        instance: &Instance,
        path: &str,
        under: Option<&str>,
    ) -> Result<(), Error> {
        let _held = self.quiet(instance).await?;
        let game = self.game_folder(instance);
        let is_old = compare(&instance.game, "1.13").is_lt();
        let (id, under) = (
            pack_id(path, is_old),
            under.map(|path| pack_id(path, is_old)),
        );
        let record = instance.clone();
        worker(move || {
            change_packs(&game, &record, |packs| {
                packs.retain(|name| *name != id);
                let mut all = packs.iter();
                let place = match under {
                    Some(under) => all.position(|name| *name == under).map(|at| at + 1),
                    // What the game brings along itself lies under all files.
                    None => all.position(|name| is_old || name.starts_with(options::FOLDER)),
                };
                packs.insert(place.unwrap_or(packs.len()), id);
            })
        })
        .await
    }

    /// A world that is opened without a mod loses its blocks and items for
    /// good. So before these mods go, every world without a backup of how it
    /// is now gets one, if they have any.
    pub(crate) async fn keep_worlds(
        &self,
        instance: &Instance,
        mods: &[String],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let (game, mods) = (self.game_folder(instance), mods.to_vec());
        let version = instance.version();
        let misses = worker(move || {
            let mut mods = mods.iter().filter(|path| is_mod(path));
            mods.any(|path| {
                let on = whereabouts(&game, path).filter(|(_, is_on)| *is_on);
                let info = on.and_then(|(file, _)| ModInfo::read(&file, &version));
                info.is_some_and(|info| info.has_things)
            })
        });
        match misses.await {
            true => self
                .keep_all_worlds(instance, tell, cancel)
                .await
                .map(|_| ()),
            false => Ok(()),
        }
    }

    /// Says no when there are none.
    async fn keep_all_worlds(
        &self,
        instance: &Instance,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let game = self.game_folder(instance);
        let folder = game.clone();
        let worlds = worker(move || worlds::names(&folder)).await;
        let backups = worlds::back_up_changed(&game, &worlds, tell, cancel);
        Ok(!backups.await?.is_empty())
    }

    /// Has a pack run on this loader from now on. Where that leaves mods
    /// behind which worlds would miss, these are backed up before: then it
    /// says yes.
    pub async fn change_loader(
        &self,
        id: &str,
        loader: LoaderVersion,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<bool, Error> {
        let instance = self.instance(id).await?;
        let _held = self.quiet(&instance).await?;
        let had = instance.loader.as_ref().map(|loader| loader.kind);
        let mut are_kept = false;
        if let Some(had) = had.filter(|had| *had != loader.kind) {
            let mods = self.contents(&instance, Kind::Mod).await?;
            let mut left = left_behind(&mods, &instance.game, had, loader.kind);
            if left.any(|one| one.has_things) {
                are_kept = self.keep_all_worlds(&instance, tell, cancel).await?;
            }
        }
        // Something else may have been written into it in the meantime.
        let mut instance = self.instance(id).await?;
        instance.loader = Some(loader);
        self.save(&instance).await?;
        Ok(are_kept)
    }

    /// Takes some out of the pack and into the trash, all of them or none.
    /// Before mods go, [`Launcher::keep_worlds`].
    pub async fn remove_contents(
        &self,
        instance: &Instance,
        paths: &[String],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Removed>, Error> {
        let _held = self.quiet(instance).await?;
        self.keep_worlds(instance, paths, tell, cancel).await?;
        let game = self.game_folder(instance);
        let mut removed = Vec::with_capacity(paths.len());
        for path in paths {
            let throw = async {
                let file = files::inside(&game, path)?;
                let off = files::inside(&game, &format!("{path}{OFF}"))?;
                let file = if file.exists() { file } else { off };
                let name = path.rsplit('/').next().unwrap_or(path);
                self.throw_away(instance, &file, name).await
            };
            match throw.await {
                Ok(one) => removed.push(one),
                Err(error) => {
                    for one in &removed {
                        let _ = self.bring_back(one).await;
                    }
                    return Err(error);
                }
            }
        }
        let is_mangchi = is_mangchi(instance, paths);
        let (home, paths) = (self.home(&instance.id)?, paths.to_vec());
        worker(move || {
            let mut base = Base::read(&home)?;
            let had = base.added.len() + base.held_back.len();
            base.added.retain(|name, _| !paths.contains(name));
            base.held_back.retain(|name, _| !paths.contains(name));
            if base.added.len() + base.held_back.len() < had {
                base.write(&home)?;
            }
            Ok(())
        })
        .await?;
        if is_mangchi {
            let mut instance = self.instance(&instance.id).await?;
            instance.wants_mangchi = Some(false);
            instance.mangchi = None;
            self.save(&instance).await?;
        }
        Ok(removed)
    }
}

/// Of these mods those that run on `from` and not on `to`: the pack goes on
/// without them once it has that loader.
pub fn left_behind<'c>(
    mods: &'c [Content],
    game: &str,
    from: LoaderKind,
    to: LoaderKind,
) -> impl Iterator<Item = &'c Content> {
    let [from, to] = [from, to].map(|kind| runs_with(kind, game));
    let runs = |one: &Content, with: &[LoaderKind]| {
        one.loaders.is_empty() || one.loaders.iter().any(|kind| with.contains(kind))
    };
    let on = mods.iter().filter(|one| one.is_on);
    on.filter(move |one| runs(one, &from) && !runs(one, &to))
}

/// Whether Mangchi is among them, which is an answer to the question whether
/// the pack should have it.
fn is_mangchi(instance: &Instance, paths: &[String]) -> bool {
    let ours = instance.mangchi.as_deref();
    ours.is_some_and(|ours| {
        paths
            .iter()
            .any(|path| path.strip_prefix("mods/") == Some(ours))
    })
}

impl Launcher {
    /// Takes a pack's folder to change something in it. A game that runs has
    /// read all of it already, and writes its own settings when it ends.
    async fn quiet(&self, instance: &Instance) -> Result<Held, Error> {
        if self.running(instance).await?.is_some() {
            let folder = self.game_folder(instance);
            return Err(Error::Running { folder });
        }
        self.held(&instance.id, &CancellationToken::new()).await
    }
}

/// What the game's list of resource packs has a file as.
fn pack_id(path: &str, is_old: bool) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    if is_old {
        name.to_owned()
    } else {
        format!("{}{name}", options::FOLDER)
    }
}

fn change_packs(
    game: &Path,
    instance: &Instance,
    change: impl FnOnce(&mut Vec<String>),
) -> Result<(), Error> {
    let path = game.join(options::FILE);
    let text = std::fs::read(&path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let mut packs = options::packs(&text);
    change(&mut packs);
    let fits = |name: &str| {
        let name = name.strip_prefix(options::FOLDER).unwrap_or(name);
        surely_fits(instance, &game.join("resourcepacks").join(name))
    };
    let changed = options::with_packs(&text, &packs, fits);
    if changed == text {
        return Ok(());
    }
    files::write(&path, changed.as_bytes())
}

/// Where Iris, Oculus and OptiFine have the shader's name.
const SHADERS: [&str; 3] = [
    "config/iris.properties",
    "config/oculus.properties",
    "optionsshaders.txt",
];

/// The one of them that whoever draws shaders in this pack will read.
fn shader_file(instance: &Instance) -> &'static str {
    let is_forge = instance
        .loader
        .as_ref()
        .is_some_and(|loader| loader.kind == LoaderKind::Forge);
    match is_forge {
        true if compare(&instance.game, "1.16").is_lt() => SHADERS[2],
        true => SHADERS[1],
        false => SHADERS[0],
    }
}

fn choose_shader(game: &Path, first: &'static str, path: Option<&String>) -> Result<(), Error> {
    let name = path.map(|path| path.rsplit('/').next().unwrap_or(path));
    let is_there = |file: &&str| game.join(file).is_file();
    let mut there: Vec<&str> = SHADERS.into_iter().filter(|file| is_there(file)).collect();
    if there.is_empty() {
        there.push(first);
    }
    for name_of_file in there {
        let file = game.join(name_of_file);
        let text = std::fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let changed = options::with_shader(&text, name, name_of_file == SHADERS[2]);
        files::write(&file, changed.as_bytes())?;
    }
    Ok(())
}

/// The shader that is on, by the name of its file.
fn chosen_shader(game: &Path) -> Option<String> {
    let texts = SHADERS.iter().filter_map(|file| {
        let bytes = std::fs::read(game.join(file)).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    });
    texts.into_iter().find_map(|text| options::shader(&text))
}

/// All of them or none.
fn switch_files(game: &Path, paths: &[String], on: bool) -> Result<(), Error> {
    let others = paths.iter().filter(|path| game.join(path).exists() != on);
    let all: Vec<&String> = others.collect();
    for (place, path) in all.iter().enumerate() {
        if let Err(error) = switch_file(game, path, on) {
            for path in &all[..place] {
                let _ = switch_file(game, path, !on);
            }
            return Err(error);
        }
    }
    Ok(())
}

pub(crate) fn switch_file(game: &Path, path: &str, on: bool) -> Result<(), Error> {
    let (plain, off) = (
        files::inside(game, path)?,
        files::inside(game, &format!("{path}{OFF}"))?,
    );
    let (from, to) = if on { (off, plain) } else { (plain, off) };
    if !from.exists() && to.exists() {
        return Ok(());
    }
    files::rename(&from, &to).map_err(|error| Error::file(from, error))
}
