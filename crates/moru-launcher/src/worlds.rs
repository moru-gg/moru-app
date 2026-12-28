//! What one has played in a pack: its worlds and their backups, the servers
//! on its list, and its screenshots.

use std::cmp::{Ordering, Reverse};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use flate2::CrcReader;
use rayon::prelude::*;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::content::without_codes;
use crate::download::worker;
use crate::error::Error;
use crate::files::{self, inside, single};
use crate::instance::Instance;
use crate::nbt::{self, Compound};
use crate::process::runs_in;
use crate::progress::{Stage, Tell, aloud};
use crate::time::{for_a_name, from_a_name, millis};
use crate::trash::Removed;
use crate::version::compare;
use crate::{CancellationToken, Launcher};

pub(crate) const SAVES: &str = "saves";
pub(crate) const SERVERS: &str = "servers.dat";
const BACKUPS: &str = "backups";
/// What the names of all backups begin with.
const DATE: usize = "2026-12-26_16-30-00_".len();
const SCREENSHOTS: &str = "screenshots";
const LEVEL: &str = "level.dat";
/// The game holds a lock on it, and its content is nobody's business.
const LOCK: &str = "session.lock";
/// How deep in somebody's archive a world is looked for.
const DEPTH: usize = 3;
const TICKS: u64 = 20;
const PIECE: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    /// The name of its folder, which is how the game is told to open it.
    pub folder: String,
    pub name: String,
    pub mode: Mode,
    pub bytes: u64,
    pub played: Duration,
    /// In milliseconds since 1970; 0 for never.
    pub last_played: u64,
    /// The version of the game that saved it last.
    pub game: Option<String>,
    /// Files with a copy of it, the newest first.
    pub backups: Vec<PathBuf>,
    /// The first of them has it as it is now.
    pub is_kept: bool,
    pub icon: Option<PathBuf>,
}

/// A copy of a world as it was once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    /// In milliseconds since 1970.
    pub made: u64,
    pub bytes: u64,
    /// None when the file cannot be read: that one brings nothing back.
    pub was: Option<Was>,
    /// The world is still like this.
    pub is_now: bool,
}

/// How far a world was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Was {
    pub played: Duration,
    /// The version of the game that saved it last.
    pub game: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Survival,
    Creative,
    Adventure,
    Spectator,
    Hardcore,
}

/// A server on the game's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub address: String,
    /// When it was last played on from here; none if never.
    pub last_played: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screenshot {
    pub path: PathBuf,
    /// In milliseconds since 1970.
    pub taken: u64,
}

impl Launcher {
    /// The worlds of a pack, the one played last first.
    pub async fn worlds(&self, instance: &Instance) -> Result<Vec<World>, Error> {
        let game = self.game_folder(instance);
        worker(move || {
            let backups = backups(&game);
            let mut worlds: Vec<_> = folders(&game.join(SAVES))
                .into_par_iter()
                .filter_map(|folder| World::read(&folder, &backups))
                .collect();
            worlds.sort_by_key(|world| Reverse(world.last_played));
            Ok(worlds)
        })
        .await
    }

    /// The servers of a pack, in the order of its list.
    pub async fn servers(&self, instance: &Instance) -> Result<Vec<Server>, Error> {
        let runs = self.runs(&instance.id).await?;
        let list = self.game_folder(instance).join(SERVERS);
        worker(move || {
            let all = match fs::read(&list) {
                Ok(bytes) => nbt::read(&bytes, SERVERS)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(Error::file(list, error)),
            };
            let servers = all.list("servers").iter().filter_map(|server| {
                let server = server.compound()?;
                // Those one only typed in are there too, and not shown.
                if server.number("hidden") == Some(1) {
                    return None;
                }
                let address = server.text("ip")?.into_owned();
                let last = runs.iter().rev().find(|run| {
                    let on = run.server.as_deref();
                    on.is_some_and(|on| on.eq_ignore_ascii_case(plain_address(&address)))
                });
                Some(Server {
                    name: without_codes(&server.text("name").unwrap_or_default()),
                    last_played: last.map(|run| run.ended),
                    address,
                })
            });
            Ok(servers.collect())
        })
        .await
    }

    /// The pictures one took in a pack, the newest first.
    pub async fn screenshots(&self, instance: &Instance) -> Result<Vec<Screenshot>, Error> {
        let folder = self.game_folder(instance).join(SCREENSHOTS);
        worker(move || {
            let entries = fs::read_dir(&folder).into_iter().flatten().flatten();
            let mut all: Vec<_> = entries
                .filter_map(|entry| {
                    let path = entry.path();
                    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
                    let found = entry.metadata().ok()?;
                    let is_picture = matches!(kind.as_str(), "png" | "jpg" | "jpeg");
                    (is_picture && found.is_file()).then_some(Screenshot {
                        path,
                        taken: millis(found.modified().ok()?),
                    })
                })
                .collect();
            all.sort_by_key(|picture| Reverse(picture.taken));
            Ok(all)
        })
        .await
    }

    /// Keeps a copy of a world where the game keeps its own.
    pub async fn back_up(
        &self,
        instance: &Instance,
        world: &str,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<PathBuf, Error> {
        let game = self.game_folder(instance);
        let worlds = [single(world)?.to_owned()];
        let mut made = back_up(&game, &worlds, tell, cancel).await?;
        made.pop()
            .ok_or_else(|| Error::unreadable(world, "it is not a world"))
    }

    /// The same for a world by its folder, whichever launcher has it: beside
    /// the game's own backups, or beside the folder where that is in no game.
    /// One that has the world as it is now is as good as a new one.
    pub async fn back_up_folder(
        &self,
        folder: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<PathBuf, Error> {
        let nothing = || Error::unreadable(folder.display().to_string(), "it is not a world");
        let name = folder.file_name().and_then(|name| name.to_str());
        let (Some(beside), Some(name)) = (folder.parent(), name) else {
            return Err(nothing());
        };
        if !folder.join(LEVEL).is_file() {
            return Err(nothing());
        }
        if let (true, Some(game)) = (beside.ends_with(SAVES), beside.parent()) {
            let mut made = back_up_changed(game, &[name.to_owned()], tell, cancel).await?;
            return made.pop().ok_or_else(nothing);
        }
        let (beside, name, stop) = (beside.to_owned(), name.to_owned(), cancel.clone());
        aloud(tell, move |told| {
            let of = size(&beside.join(&name));
            let mut done = 0;
            pack(&beside, &name, &beside, &stop, &mut |bytes| {
                done += bytes;
                told(Stage::BackingUp { bytes: done, of });
            })
        })
        .await
    }

    /// The backups of a world, the newest first.
    pub async fn backups(&self, instance: &Instance, world: &str) -> Vec<Backup> {
        let (game, world) = (self.game_folder(instance), world.to_owned());
        worker(move || {
            let mut all = backups(&game);
            all.retain(|(of, _)| *of == world);
            let now = kept(&game, &world, &all);
            all.into_par_iter()
                .filter_map(|(_, path)| Backup::read(path, now.as_deref()))
                .collect()
        })
        .await
    }

    /// Has a world as it was when a backup was made. As it is now it is
    /// backed up first, so that nothing is lost: that backup is returned.
    pub async fn restore(
        &self,
        instance: &Instance,
        backup: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Option<PathBuf>, Error> {
        let game = self.game_folder(instance);
        let (folder, file) = (game.clone(), backup.to_owned());
        let looked = worker(move || {
            // What cannot be read is told before anything is done for it.
            let found = found_in(&file)?;
            let world = of_backup(&file).or_else(|| found.world_name());
            let nothing = || Error::unreadable(file.display().to_string(), "no world in it");
            match runs_in(&folder) {
                Some(_) => Err(Error::Running { folder }),
                None => world.ok_or_else(nothing),
            }
        });
        let world = looked.await?;
        let worlds = std::slice::from_ref(&world);
        let mut before = back_up_changed(&game, worlds, tell, cancel).await?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let backup = backup.to_owned();
        worker(move || replace(&game, &world, &backup)).await?;
        Ok(before.pop())
    }

    /// Adds a world from a folder or an archive somewhere on the computer, and
    /// says what its folder is called here.
    pub async fn bring_world(&self, instance: &Instance, from: &Path) -> Result<String, Error> {
        let (saves, from) = (
            self.game_folder(instance).join(SAVES),
            files::absolute(from)?,
        );
        worker(move || {
            let found = found_in(&from)?;
            let name = found.world_name().unwrap_or_else(|| "World".to_owned());
            let name = free_name(&saves, &name);
            found.lay(&saves.join(&name))?;
            Ok(name)
        })
        .await
    }

    pub async fn duplicate_world(&self, instance: &Instance, world: &str) -> Result<String, Error> {
        let from = self.game_folder(instance).join(SAVES).join(single(world)?);
        self.bring_world(instance, &from).await
    }

    /// Into the trash, from where it can be had back.
    pub async fn remove_world(&self, instance: &Instance, world: &str) -> Result<Removed, Error> {
        let folder = self.game_folder(instance).join(SAVES).join(single(world)?);
        self.throw_world(instance, &folder, world).await
    }

    /// Under the name it has in the game. Its folder keeps the first one it had.
    async fn throw_world(
        &self,
        instance: &Instance,
        folder: &Path,
        world: &str,
    ) -> Result<Removed, Error> {
        let called = {
            let folder = folder.to_owned();
            worker(move || about(&folder).0).await
        };
        let name = called.as_deref().unwrap_or(world);
        self.throw_away(instance, folder, name).await
    }
}

impl World {
    fn read(folder: &Path, backups: &[(String, PathBuf)]) -> Option<Self> {
        let level = level(folder)?;
        let data = level.get("Data")?.compound()?;
        let name = folder.file_name()?.to_string_lossy().into_owned();
        let Was { played, game } = Was::read(data);
        let (bytes, written) = weigh(folder);
        let backups = backups.iter().filter(|(of, _)| *of == name);
        let backups: Vec<PathBuf> = backups.map(|(_, path)| path.clone()).collect();
        let last = backups.first();
        let icon = folder.join("icon.png");
        Some(Self {
            name: title(data).unwrap_or_else(|| name.clone()),
            mode: mode(data),
            bytes,
            played,
            last_played: data.number("LastPlayed").unwrap_or(0).max(0) as u64,
            game,
            is_kept: last.is_some_and(|last| has_all(last, folder, written)),
            backups,
            icon: icon.is_file().then_some(icon),
            folder: name,
        })
    }
}

impl Was {
    /// Whether the world was saved in an older version of the game than this,
    /// or in a newer one.
    pub fn compared_to(&self, game: &str) -> Ordering {
        let was = self.game.as_deref();
        was.map_or(Ordering::Equal, |was| compare(was, game))
    }

    fn read(data: &Compound) -> Self {
        let ticks = data.number("Time").unwrap_or(0).max(0) as u64;
        Self {
            played: Duration::from_secs(ticks / TICKS),
            game: data
                .get("Version")
                .and_then(|version| Some(version.compound()?.text("Name")?.into_owned())),
        }
    }

    fn of_backup(path: &Path) -> Option<Self> {
        let level = nbt::read(&level_in(path)?, LEVEL).ok()?;
        Some(Self::read(level.get("Data")?.compound()?))
    }
}

impl Backup {
    /// When the one at `path` was made, as its name says.
    pub fn made_at(path: &Path) -> Option<u64> {
        let (date, _) = path.file_name()?.to_str()?.split_at_checked(DATE)?;
        from_a_name(date.trim_end_matches('_'))
    }

    fn read(path: PathBuf, now: Option<&Path>) -> Option<Self> {
        Some(Self {
            made: Self::made_at(&path)?,
            bytes: path.metadata().ok()?.len(),
            was: Was::of_backup(&path),
            is_now: now == Some(&path),
            path,
        })
    }
}

fn level(folder: &Path) -> Option<Compound> {
    // A crash while it was saved leaves the older one.
    [LEVEL, "level.dat_old"].into_iter().find_map(|name| {
        let bytes = fs::read(folder.join(name)).ok()?;
        nbt::read(&bytes, name).ok()
    })
}

/// The same file as it is in a backup.
fn level_in(backup: &Path) -> Option<Vec<u8>> {
    let within = found_in(backup).ok()?.within?;
    let mut archive = open(backup).ok()?;
    let mut level = archive.by_name(&format!("{within}{LEVEL}")).ok()?;
    let mut bytes = Vec::new();
    level.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// What the world is called, without the colours map makers write into it.
fn title(data: &Compound) -> Option<String> {
    let name = without_codes(&data.text("LevelName")?);
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// What the person called the world in this folder, and when he played it
/// last, in milliseconds since 1970.
pub(crate) fn about(folder: &Path) -> (Option<String>, u64) {
    let level = level(folder);
    let data = level
        .as_ref()
        .and_then(|level| level.get("Data")?.compound());
    let name = data.and_then(title);
    let played = data.and_then(|data| data.number("LastPlayed"));
    let written = || Some(millis(folder.join(LEVEL).metadata().ok()?.modified().ok()?));
    let played = played.filter(|at| *at > 0).map(|at| at as u64);
    (name, played.or_else(written).unwrap_or(0))
}

fn mode(data: &Compound) -> Mode {
    // Newer versions keep it with the difficulty.
    let settings = data
        .get("difficulty_settings")
        .and_then(|settings| settings.compound());
    let is_hardcore = [Some(data), settings]
        .into_iter()
        .flatten()
        .any(|all| all.number("hardcore") == Some(1));
    match data.number("GameType") {
        _ if is_hardcore => Mode::Hardcore,
        Some(1) => Mode::Creative,
        Some(2) => Mode::Adventure,
        Some(3) => Mode::Spectator,
        _ => Mode::Survival,
    }
}

/// Without the port when it is the usual one, as games that ran remember it.
fn plain_address(address: &str) -> &str {
    address.strip_suffix(":25565").unwrap_or(address)
}

fn folders(of: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(of).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// The bytes of all files in it.
pub(crate) fn size(folder: &Path) -> u64 {
    let all = files::all_in(folder).into_iter();
    let sizes = all.filter_map(|name| Some(folder.join(name).metadata().ok()?.len()));
    sizes.sum()
}

/// How much of the world in `folder` goes into a backup, and when some of
/// that was written last.
fn weigh(folder: &Path) -> (u64, Option<SystemTime>) {
    let all = files::all_in(folder)
        .into_iter()
        .filter(|name| name != LOCK);
    let found = all.filter_map(|name| {
        let found = folder.join(name).metadata().ok()?;
        Some((found.len(), found.modified().ok()))
    });
    found.fold((0, None), |(bytes, last), (more, written)| {
        (bytes + more, last.max(written))
    })
}

/// Which world each file among the backups has, the newest first.
fn backups(game: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(game.join(BACKUPS))
        .into_iter()
        .flatten()
        .flatten();
    let mut all: Vec<_> = entries
        .filter_map(|entry| Some((of_backup(&entry.path())?, entry.path())))
        .collect();
    // Their names begin with the date, and end with a number when there were
    // several at that moment.
    all.sort_by(|left, right| right.1.file_stem().cmp(&left.1.file_stem()));
    all
}

/// `2026-12-26_16-30-00_My World.zip`
fn backed_up(name: &str) -> Option<&str> {
    let (date, world) = name.strip_suffix(".zip")?.split_at_checked(DATE)?;
    let is_date = date
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'_'));
    is_date.then_some(world)
}

/// Whether it is what there is of a backup that moru was stopped in, by the
/// name [`files::part`] gives it. It can be as large as the world.
fn is_cut_off(name: &str) -> bool {
    let part = name.strip_suffix(".part");
    let Some((backup, by)) = part.and_then(|name| name.rsplit_once(".zip.")) else {
        return false;
    };
    let own = format!("{}-", std::process::id());
    backed_up(&format!("{backup}.zip")).is_some() && !by.starts_with(&own)
}

/// The folders of all worlds in a game folder.
pub(crate) fn names(game: &Path) -> Vec<String> {
    let all = folders(&game.join(SAVES)).into_iter();
    let mut names: Vec<String> = all
        .filter(|folder| folder.join(LEVEL).is_file())
        .filter_map(|folder| Some(folder.file_name()?.to_str()?.to_owned()))
        .collect();
    names.sort();
    names
}

/// Which world the backup at `path` has.
pub(crate) fn of_backup(path: &Path) -> Option<String> {
    let world = backed_up(path.file_name()?.to_str()?)?;
    let first = world.rsplit_once(" (").and_then(|(first, count)| {
        let count = count.strip_suffix(')')?;
        count.parse::<u32>().is_ok().then_some(first)
    });
    let Some(first) = first else {
        return Some(world.to_owned());
    };
    // `My World (2)` may be called so, or be the second one of that moment.
    let inside = found_in(path).ok().and_then(|found| found.world_name());
    Some(inside.unwrap_or_else(|| first.to_owned()))
}

/// The backup that has a world as it is now: the last one, when nothing was
/// written to it since, or the one it was brought back from.
fn kept(game: &Path, world: &str, backups: &[(String, PathBuf)]) -> Option<PathBuf> {
    let folder = game.join(SAVES).join(world);
    let all = backups.iter().filter(|(of, _)| of == world);
    let mut all = all.map(|(_, path)| path);
    let last = all.clone().next()?;
    if has_all(last, &folder, weigh(&folder).1) {
        return Some(last.clone());
    }
    all.find(|path| is_same(&folder, path).unwrap_or(false))
        .cloned()
}

/// Whether nothing went into the world in `folder` since this backup of it
/// was made: `written` is when something did last. Data packs and
/// translations go there without the game. A clock may have been wrong, and
/// whoever plays changes [`LEVEL`].
fn has_all(backup: &Path, folder: &Path, written: Option<SystemTime>) -> bool {
    let made = backup.metadata().and_then(|found| found.modified()).ok();
    let is_now = |had: Vec<u8>| fs::read(folder.join(LEVEL)).is_ok_and(|now| now == had);
    made > written && level_in(backup).is_some_and(is_now)
}

/// Whether a backup has every file of the world in `folder` just as it is.
fn is_same(folder: &Path, backup: &Path) -> Result<bool, Error> {
    let within = found_in(backup)?.within.unwrap_or_default();
    let mut archive = open(backup)?;
    let mut names = files::all_in(folder);
    names.retain(|name| name != LOCK);
    if names.len() != archive.len() {
        return Ok(false);
    }
    // It is another one whenever somebody was in the world, and the others
    // take long to read.
    names.sort_by_key(|name| name != LEVEL);
    for name in names {
        let Ok(member) = archive.by_name(&format!("{within}{name}")) else {
            return Ok(false);
        };
        let path = folder.join(name);
        let failed = |error| Error::file(&path, error);
        let file = fs::File::open(&path).map_err(failed)?;
        if file.metadata().map_err(failed)?.len() != member.size() {
            return Ok(false);
        }
        let mut file = CrcReader::new(io::BufReader::with_capacity(PIECE, file));
        io::copy(&mut file, &mut io::sink()).map_err(failed)?;
        if file.crc().sum() != member.crc32() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A copy of each of `worlds` as it is now: the one there is, where nothing
/// has changed since, and a new one of every other.
pub(crate) async fn back_up_changed(
    game: &Path,
    worlds: &[String],
    tell: Tell<'_>,
    cancel: &CancellationToken,
) -> Result<Vec<PathBuf>, Error> {
    let (folder, names) = (game.to_owned(), worlds.to_vec());
    let (mut all, changed) = worker(move || {
        let backups = backups(&folder);
        let (mut all, mut changed) = (Vec::new(), Vec::new());
        for world in names {
            match kept(&folder, &world, &backups) {
                Some(path) => all.push(path),
                None => changed.push(world),
            }
        }
        (all, changed)
    })
    .await;
    if !changed.is_empty() {
        all.extend(back_up(game, &changed, tell, cancel).await?);
    }
    Ok(all)
}

/// Lays the world out of a backup at `to`, where there is nothing.
pub(crate) fn unpack(backup: &Path, to: &Path) -> Result<(), Error> {
    found_in(backup)?.lay(to)
}

/// Has a world as it is in `backup`.
pub(crate) fn replace(game: &Path, world: &str, backup: &Path) -> Result<(), Error> {
    let here = game.join(SAVES).join(single(world)?);
    let new = files::part(&here);
    unpack(backup, &new)?;
    let old = files::part(&here);
    let failed = |error| Error::file(&here, error);
    if here.exists() {
        files::rename(&here, &old).map_err(failed)?;
    }
    if let Err(error) = files::rename(&new, &here) {
        let _ = files::rename(&old, &here);
        return Err(failed(error));
    }
    files::remove(&old).map_err(failed)
}

/// Puts each of `worlds` into an archive of its own, as the game does it.
/// What is no world is left out.
pub(crate) async fn back_up(
    game: &Path,
    worlds: &[String],
    tell: Tell<'_>,
    cancel: &CancellationToken,
) -> Result<Vec<PathBuf>, Error> {
    let (game, worlds, stop) = (game.to_owned(), worlds.to_vec(), cancel.clone());
    aloud(tell, move |told| {
        let saves = game.join(SAVES);
        let worlds: Vec<_> = worlds
            .iter()
            .filter(|world| saves.join(world).join(LEVEL).is_file())
            .collect();
        let sizes = worlds.iter().map(|world| weigh(&saves.join(world)).0);
        let of = sizes.sum();
        let to = game.join(BACKUPS);
        // A disk that runs full in the middle is full for everybody else, too.
        let free = fs4::available_space(&game).unwrap_or(u64::MAX);
        if of > free {
            let need = Some(of);
            return Err(Error::DiskFull {
                folder: to,
                need,
                free,
            });
        }
        let mut done = 0;
        let mut made = Vec::with_capacity(worlds.len());
        for world in worlds {
            made.push(pack(&saves, world, &to, &stop, &mut |bytes| {
                done += bytes;
                told(Stage::BackingUp { bytes: done, of });
            })?);
        }
        Ok(made)
    })
    .await
}

fn pack(
    saves: &Path,
    world: &str,
    to: &Path,
    stop: &CancellationToken,
    came: &mut dyn FnMut(u64),
) -> Result<PathBuf, Error> {
    fs::create_dir_all(to).map_err(|error| Error::file(to, error))?;
    let name = format!("{}_{world}", for_a_name());
    let path = to.join(free_file(to, &name, "zip"));
    for entry in fs::read_dir(to).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(is_cut_off) {
            let _ = fs::remove_file(entry.path());
        }
    }
    let part = files::part(&path);
    let failed = |error| match error {
        ZipError::Io(error) => Error::file(&path, error),
        error => Error::unreadable(path.to_string_lossy(), error),
    };
    let folder = saves.join(world);
    let done = (|| {
        let file = fs::File::create(&part).map_err(|error| Error::file(&part, error))?;
        let mut zip = ZipWriter::new(io::BufWriter::with_capacity(PIECE, file));
        let mut buffer = vec![0; PIECE];
        for name in files::all_in(&folder) {
            if name == LOCK {
                continue;
            }
            let from = folder.join(&name);
            let mut file = fs::File::open(&from).map_err(|error| Error::file(&from, error))?;
            let bytes = file.metadata().map_or(0, |found| found.len());
            // Nearly all of a world is packed already.
            let method = if name.ends_with(".mca") || name.ends_with(".dat") {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .large_file(bytes >= u64::from(u32::MAX));
            zip.start_file(format!("{world}/{name}"), options)
                .map_err(failed)?;
            loop {
                if stop.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let read = file
                    .read(&mut buffer)
                    .map_err(|error| Error::file(&from, error))?;
                if read == 0 {
                    break;
                }
                zip.write_all(&buffer[..read])
                    .map_err(|error| Error::file(&path, error))?;
                came(read as u64);
            }
        }
        let file = zip.finish().map_err(failed)?;
        let file = file
            .into_inner()
            .map_err(|error| Error::file(&path, error.into_error()))?;
        // It is what is left when the rest goes wrong.
        file.sync_all().map_err(|error| Error::file(&path, error))?;
        files::rename(&part, &path).map_err(|error| Error::file(&path, error))
    })();
    if let Err(error) = done {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    Ok(path)
}

/// A world somewhere on the computer.
struct Found {
    /// A folder, or an archive and where in it the world is.
    path: PathBuf,
    within: Option<String>,
}

fn found_in(path: &Path) -> Result<Found, Error> {
    let nothing = || Error::unreadable(path.display().to_string(), format!("no {LEVEL} in it"));
    if path.is_dir() {
        let mut level = vec![path.to_owned()];
        for _ in 0..DEPTH {
            if let Some(found) = level.iter().find(|folder| folder.join(LEVEL).is_file()) {
                return Ok(Found {
                    path: found.clone(),
                    within: None,
                });
            }
            level = level.iter().flat_map(|folder| folders(folder)).collect();
            level.sort();
        }
        return Err(nothing());
    }
    let archive = open(path)?;
    let shallowest = archive
        .file_names()
        .filter_map(Result::ok)
        .filter_map(|name| {
            let above = name.strip_suffix(LEVEL)?;
            (above.is_empty() || above.ends_with('/')).then(|| above.to_owned())
        })
        .min_by_key(|above| above.matches('/').count());
    Ok(Found {
        path: path.to_owned(),
        within: Some(shallowest.ok_or_else(nothing)?),
    })
}

fn open(path: &Path) -> Result<ZipArchive<io::BufReader<fs::File>>, Error> {
    let file = fs::File::open(path).map_err(|error| Error::file(path, error))?;
    ZipArchive::new(io::BufReader::new(file))
        .map_err(|error| Error::unreadable(path.display().to_string(), error))
}

impl Found {
    /// What the folder is called, or the archive when it has none.
    fn world_name(&self) -> Option<String> {
        let folder = match &self.within {
            None => self.path.file_name()?.to_str()?,
            Some(within) if within.is_empty() => {
                let name = self.path.file_name()?.to_str()?;
                backed_up(name).or(self.path.file_stem()?.to_str())?
            }
            Some(within) => within.trim_end_matches('/').rsplit('/').next()?,
        };
        let name = folder.trim_end_matches([' ', '.']);
        single(name).ok().map(str::to_owned)
    }

    fn lay(&self, to: &Path) -> Result<(), Error> {
        let part = files::part(to);
        let done = self
            .lay_out(&part)
            .and_then(|()| files::rename(&part, to).map_err(|error| Error::file(to, error)));
        if done.is_err() {
            let _ = fs::remove_dir_all(&part);
        }
        done
    }

    fn lay_out(&self, to: &Path) -> Result<(), Error> {
        let Some(within) = &self.within else {
            return files::copy_folder(&self.path, to, &|name| name != LOCK);
        };
        let mut archive = open(&self.path)?;
        let shown = self.path.display().to_string();
        for index in 0..archive.len() {
            let mut member = archive
                .by_index(index)
                .map_err(|error| Error::unreadable(&shown, error))?;
            let name = member
                .name()
                .map_err(|error| Error::unreadable(&shown, error))?;
            let Some(name) = name.strip_prefix(within.as_str()) else {
                continue;
            };
            if name.is_empty() || name == LOCK || member.is_dir() {
                continue;
            }
            let path = inside(to, name)?;
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
            }
            let mut out = fs::File::create(&path).map_err(|error| Error::file(&path, error))?;
            io::copy(&mut member, &mut out).map_err(|error| Error::file(&path, error))?;
        }
        Ok(())
    }
}

/// `name`, or with a number behind it when there is such a one.
pub(crate) fn free_name(folder: &Path, name: &str) -> String {
    let mut names =
        std::iter::once(name.to_owned()).chain((2..).map(|count| format!("{name} ({count})")));
    names
        .find(|name| !folder.join(name).exists())
        .expect("there are more numbers than files")
}

fn free_file(folder: &Path, name: &str, kind: &str) -> String {
    let mut names = std::iter::once(format!("{name}.{kind}"))
        .chain((1..).map(|count| format!("{name} ({count}).{kind}")));
    names
        .find(|name| !folder.join(name).exists())
        .expect("there are more numbers than files")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Tag;
    use crate::setup::Version;
    use crate::{Config, Launcher};

    fn level(name: &str, last_played: i64, hardcore: u8) -> Vec<u8> {
        let version = Compound::default().with("Name", Tag::Text("1.21.1".into()));
        let data = Compound::default()
            .with("LevelName", Tag::Text(name.into()))
            .with("GameType", Tag::Plain(3, vec![0, 0, 0, 1]))
            .with("hardcore", Tag::Plain(1, vec![hardcore]))
            .with("Time", Tag::Plain(4, 72_000_i64.to_be_bytes().to_vec()))
            .with(
                "LastPlayed",
                Tag::Plain(4, last_played.to_be_bytes().to_vec()),
            )
            .with("Version", Tag::Compound(version));
        nbt::write(&Compound::default().with("Data", Tag::Compound(data)))
    }

    struct Place {
        launcher: Launcher,
        instance: Instance,
        game: PathBuf,
        folder: tempfile::TempDir,
    }

    async fn place() -> Place {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(Config::new(folder.path().join("moru"), "test")).unwrap();
        let instance = Instance::new("Pack", &Version::vanilla("1.21.1")).unwrap();
        launcher.save(&instance).await.unwrap();
        let game = launcher.game_folder(&instance);
        for (name, at, hardcore) in [("Old", 1, 0), ("New", 2, 1)] {
            let world = game.join(SAVES).join(name);
            files::write(
                &world.join(LEVEL),
                &level(&format!("The {name}"), at, hardcore),
            )
            .unwrap();
            files::write(&world.join("region/r.0.0.mca"), &[7; 1000]).unwrap();
            files::write(&world.join(LOCK), "☃".as_bytes()).unwrap();
        }
        files::write(&game.join("saves/not a world/readme.txt"), b"").unwrap();
        Place {
            launcher,
            instance,
            game,
            folder,
        }
    }

    /// The clock that files get their times from is a little behind.
    async fn a_moment() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    #[test]
    fn a_name_comes_without_its_colours() {
        let named = |name: &str| {
            let data = Compound::default().with("LevelName", Tag::Text(name.into()));
            title(&data)
        };
        let alpine = named("§lPARKOUR §b§lALPINE");
        assert_eq!(alpine.as_deref(), Some("PARKOUR ALPINE"));
        assert_eq!(named("§l §r"), None);
    }

    #[tokio::test]
    async fn worlds_are_read_and_backed_up() {
        let Place {
            launcher,
            instance,
            game,
            folder: _folder,
        } = place().await;
        a_moment().await;
        let worlds = launcher.worlds(&instance).await.unwrap();
        let seen: Vec<_> = worlds
            .iter()
            .map(|world| (world.folder.as_str(), world.name.as_str(), world.mode))
            .collect();
        assert_eq!(
            seen,
            [
                ("New", "The New", Mode::Hardcore),
                ("Old", "The Old", Mode::Creative)
            ]
        );
        assert_eq!(worlds[0].played, Duration::from_secs(3600));
        assert_eq!(worlds[0].game.as_deref(), Some("1.21.1"));

        let cancel = CancellationToken::new();
        let told = std::sync::Mutex::new(None);
        let tell = |stage| *told.lock().unwrap() = Some(stage);
        // Moru was stopped in one, and somebody has a file of their own there.
        let backups = game.join(BACKUPS);
        let cut_off = backups.join("2026-12-26_16-30-00_Old.zip.4294967295-0.part");
        let theirs = backups.join("notes.zip.part");
        for file in [&cut_off, &theirs] {
            files::write(file, b"half").unwrap();
        }
        let backup = launcher
            .back_up(&instance, "Old", &tell, &cancel)
            .await
            .unwrap();
        assert!(!cut_off.exists() && theirs.exists());
        // All of it is told in the end, though the lock isn't in there.
        let bytes = worlds[1].bytes;
        let all = Stage::BackingUp { bytes, of: bytes };
        assert_eq!(told.lock().unwrap().take(), Some(all));
        let worlds = launcher.worlds(&instance).await.unwrap();
        assert_eq!(worlds[1].backups, std::slice::from_ref(&backup));
        assert_eq!([worlds[0].is_kept, worlds[1].is_kept], [false, true]);

        let is_kept = async || {
            let worlds = launcher.worlds(&instance).await.unwrap();
            worlds
                .iter()
                .any(|world| world.folder == "Old" && world.is_kept)
        };
        let world = game.join("saves/Old");
        a_moment().await;
        // The game runs there and writes nothing that matters.
        files::write(&world.join(LOCK), b"").unwrap();
        assert!(is_kept().await);
        // By a clock that was wrong when the backup was made.
        files::write(&world.join(LEVEL), &level("The Old", 3, 0)).unwrap();
        files::same_time(&world.join("region/r.0.0.mca"), &world.join(LEVEL)).unwrap();
        assert!(!is_kept().await);
        let second = launcher.back_up(&instance, "Old", &tell, &cancel);
        let second = second.await.unwrap();
        // The newest first, within one second as well.
        let made = launcher.backups(&instance, "Old").await;
        let made: Vec<_> = made.into_iter().map(|one| one.path).collect();
        assert_eq!(made, [second, backup]);
        assert!(is_kept().await);
        a_moment().await;
        files::write(&world.join("datapacks/words.zip"), b"").unwrap();
        assert!(!is_kept().await);
    }

    #[tokio::test]
    async fn a_world_is_kept_by_its_folder_wherever_that_is() {
        let Place {
            launcher,
            instance,
            game,
            folder,
        } = place().await;
        let cancel = CancellationToken::new();
        let keep = async |world: &Path| {
            let kept = launcher.back_up_folder(world, &|_| {}, &cancel).await;
            kept.map_err(|error| error.code())
        };
        let kept = keep(&game.join("saves/Old")).await.unwrap();
        let known = launcher.backups(&instance, "Old").await;
        assert_eq!(known[0].path, kept);

        // Of no game that anybody knows.
        let downloads = folder.path().join("Downloads");
        let world = downloads.join("Old");
        files::write(&world.join(LEVEL), &level("The Old", 1, 0)).unwrap();
        let kept = keep(&world).await.unwrap();
        assert_eq!(kept.parent(), Some(&*downloads));
        let again = folder.path().join("again");
        unpack(&kept, &again).unwrap();
        assert!(again.join(LEVEL).is_file());
        assert_eq!(keep(&downloads).await, Err("unreadable"));

        // Of one that is stopped nothing stays.
        let files = || fs::read_dir(&downloads).unwrap().count();
        let before = files();
        cancel.cancel();
        assert_eq!(keep(&world).await, Err("cancelled"));
        assert_eq!(files(), before);
    }

    #[tokio::test]
    async fn a_world_goes_back_to_a_backup_and_from_there_again() {
        let Place {
            launcher,
            instance,
            game,
            folder: _folder,
        } = place().await;
        let cancel = CancellationToken::new();
        let first = launcher
            .back_up(&instance, "Old", &|_| {}, &cancel)
            .await
            .unwrap();
        let (world, region) = (game.join("saves/Old"), "region/r.0.0.mca");
        let play = |at: i64, words: &[u8]| {
            files::write(&world.join(LEVEL), &level("The Old", at, 0)).unwrap();
            files::write(&world.join(region), words).unwrap();
        };
        play(5, b"later");
        files::write(&world.join("region/r.1.0.mca"), b"far away").unwrap();

        let restore = async |backup: &Path| {
            launcher
                .restore(&instance, backup, &|_| {}, &cancel)
                .await
                .map_err(|error| error.code())
        };
        let later = restore(&first).await.unwrap().unwrap();
        assert_ne!(later, first);
        assert_eq!(fs::read(world.join(region)).unwrap(), [7; 1000]);
        assert!(!world.join("region/r.1.0.mca").exists());
        let all = launcher.backups(&instance, "Old").await;
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|one| one.is_now == (one.path == first)));
        let was = all[0].was.as_ref().unwrap();
        assert_eq!(was.played, Duration::from_secs(3600));
        assert!(was.compared_to("1.21.1").is_eq() && was.compared_to("1.20.1").is_gt());

        // Nobody was in it, so there is nothing new to keep.
        assert_eq!(restore(&later).await.unwrap(), Some(first.clone()));
        assert_eq!(fs::read(world.join(region)).unwrap(), b"later");
        assert!(world.join("region/r.1.0.mca").is_file());
        assert_eq!(launcher.backups(&instance, "Old").await.len(), 2);

        // One that broke changes nothing.
        let broken = game.join("backups/2026-12-01_10-00-00_Old.zip");
        files::write(&broken, b"PK").unwrap();
        assert_eq!(restore(&broken).await, Err("unreadable"));
        assert_eq!(fs::read(world.join(region)).unwrap(), b"later");
        let all = launcher.backups(&instance, "Old").await;
        assert_eq!(all.len(), 3);
        assert_eq!((&all[2].path, &all[2].was), (&broken, &None));

        // Nothing is lost for one that broke after the world was left either.
        play(6, b"much later");
        let broken = game.join("backups/2099-12-01_10-00-00_Old.zip");
        files::write(&broken, b"PK").unwrap();
        let latest = restore(&first).await.unwrap().unwrap();
        assert!(latest != broken && latest != later);

        // It does not matter that the world is gone.
        let removed = launcher.remove_world(&instance, "Old").await.unwrap();
        assert_eq!(removed.name, "The Old");
        restore(&first).await.unwrap();
        assert_eq!(fs::read(world.join(region)).unwrap(), [7; 1000]);
    }

    #[tokio::test]
    async fn a_world_comes_from_a_folder_or_an_archive_and_never_over_another() {
        let Place {
            launcher,
            instance,
            game,
            folder,
        } = place().await;
        let again = launcher.duplicate_world(&instance, "New").await.unwrap();
        assert_eq!(again, "New (2)");
        assert!(!game.join("saves/New (2)").join(LOCK).exists());

        let archive = folder.path().join("Map v2.zip");
        let level = level("Map", 5, 0);
        let members = [
            ("readme.txt", &b""[..]),
            ("Map/level.dat", &level),
            ("Map/data/a.dat", b"a"),
        ];
        fs::write(&archive, crate::fake::zipped(&members)).unwrap();
        let name = launcher.bring_world(&instance, &archive).await.unwrap();
        assert_eq!(name, "Map");
        assert!(game.join("saves/Map/data/a.dat").is_file());
        assert!(!game.join("saves/readme.txt").exists());

        fs::write(&archive, crate::fake::zipped(&members[..1])).unwrap();
        let error = launcher.bring_world(&instance, &archive).await;
        assert_eq!(error.unwrap_err().code(), "unreadable");
    }

    #[test]
    fn a_backup_says_which_world_it_has() {
        let folder = tempfile::tempdir().unwrap();
        let of = |name: &str| of_backup(&folder.path().join(name));
        let named = "2026-12-26_16-30-00_My World.zip";
        assert_eq!(of(named).as_deref(), Some("My World"));
        assert_eq!(of("My World.zip"), None);
        assert_eq!(of("notes about everything.txt"), None);
        // Two of one moment, and a world whose copy is called so.
        let second = "2026-12-26_16-30-00_My World (2).zip";
        for world in ["My World", "My World (2)"] {
            let level = format!("{world}/{LEVEL}");
            let bytes = crate::fake::zipped(&[(level.as_str(), b"")]);
            fs::write(folder.path().join(second), bytes).unwrap();
            assert_eq!(of(second).as_deref(), Some(world));
        }
    }
}
