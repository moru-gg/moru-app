//! Resource packs on the disk, for a map that came without its own: a zip, a
//! folder, or one in the file of a modpack.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::disk::{Entry, ZipFile, folder_name, inventory, slashed};
use super::{Archive, Held, MAX_FILE, Result, Save, Storage, is_zip};
use crate::archive::{MEMBER_SEPARATOR, NewMember, is_safe_name, write_zip};
use crate::cause::at;
use crate::mcmeta::release_of_format;
use crate::scanner::FOLDERS;
use crate::world::applied::Before;
use crate::world::lines;
use crate::world::resources::is_resource_pack;

const ABOUT: &str = "pack.mcmeta";
const MAX_ICON: u64 = 1024 * 1024;
/// Where a game has its packs.
const FOLDER: &str = "resourcepacks/";
const NONE: &str =
    "map-pack-invalid: This is no resource pack: it has no pack.mcmeta with its assets.";
const LARGE: &str = "map-pack-large: A resource pack for a map can have at most 2 GiB.";
const SEVERAL: &str = "map-pack-several: There is more than one resource pack in this file. \
                       Choose one:";

fn gone(path: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |error| format!("map-pack-gone: {}", at(path.display(), error))
}

/// A resource pack in the file of a modpack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PackAt {
    /// The file, and where it is in that:
    /// `Castle.mrpack!/overrides/resourcepacks/Castle.zip`.
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
}

/// The resource packs in the file of a modpack at `path`, a `.mrpack` or a
/// zip: those it puts into the game's `resourcepacks`, zipped or not.
pub fn packs_in(path: &Path) -> io::Result<Vec<PackAt>> {
    let mut archive = ZipFile::at(path.to_owned(), None).archive()?;
    let mut sizes: BTreeMap<String, u64> = BTreeMap::new();
    let mut packs: HashSet<String> = HashSet::new();
    for index in 0..archive.len() {
        let member = archive.by_index_raw(index)?;
        let Ok(name) = member.name() else { continue };
        let Some(pack) = in_packs(&name).filter(|_| is_safe_name(&name)) else {
            continue;
        };
        let is_pack = match &name[pack.len()..] {
            "" => is_zip(Path::new(pack)),
            inside => inside == "/pack.mcmeta",
        };
        if is_pack {
            packs.insert(pack.to_owned());
        }
        *sizes.entry(pack.to_owned()).or_default() += member.size();
    }
    let packs = sizes.into_iter().filter(|(pack, _)| packs.contains(pack));
    let packs = packs.map(|(pack, bytes)| PackAt {
        path: member_of(path, &pack),
        name: pack.rsplit('/').next().unwrap_or(&pack).to_owned(),
        bytes,
    });
    Ok(packs.collect())
}

/// The resource pack at `path`, a zip or a folder.
pub fn pack_at(path: &Path) -> Option<PackAt> {
    check_pack(path).ok()?;
    let bytes = match path.is_dir() {
        true => inventory(path)
            .ok()?
            .iter()
            .map(|entry| entry.stamp.len)
            .sum(),
        false => path.metadata().ok()?.len(),
    };
    Some(PackAt {
        path: path.to_owned(),
        name: folder_name(path),
        bytes,
    })
}

/// What in a game's `resourcepacks` the file `name` is, or is in.
fn in_packs(name: &str) -> Option<&str> {
    let folder = match name.starts_with(FOLDER) {
        true => 0,
        false => name.find(&format!("/{FOLDER}"))? + 1,
    };
    let start = folder + FOLDER.len();
    let end = name[start..].find('/').map_or(name.len(), |at| start + at);
    (end > start).then(|| &name[..end])
}

fn member_of(file: &Path, member: &str) -> PathBuf {
    let mut path = file.as_os_str().to_owned();
    path.push(MEMBER_SEPARATOR);
    path.push(member);
    path.into()
}

/// The file of a modpack that `path` names something in, and that.
pub fn in_modpack(path: &Path) -> Option<(&Path, &str)> {
    let path = path.to_str()?;
    // A folder can be called `Wow!` as well.
    path.match_indices(MEMBER_SEPARATOR).find_map(|(at, end)| {
        let file = Path::new(&path[..at]);
        file.is_file().then(|| (file, &path[at + end.len()..]))
    })
}

/// The resource pack somebody means by `path`, where it really is: a zip, a
/// folder, or the one in the file of a modpack.
pub fn find_pack(path: &Path) -> Result<PathBuf> {
    if let Some((file, member)) = in_modpack(path) {
        let found = member_of(&file.canonicalize().map_err(gone(path))?, member);
        return check_pack(&found).map(|()| found);
    }
    let path = path.canonicalize().map_err(gone(path))?;
    let none = match check_pack(&path) {
        Ok(()) => return Ok(path),
        Err(error) => error,
    };
    let packs = packs_in(&path).unwrap_or_default();
    match packs.as_slice() {
        [] => Err(none),
        [one] => check_pack(&one.path).map(|()| one.path.clone()),
        several => {
            let names: Vec<&str> = several.iter().map(|pack| pack.name.as_str()).collect();
            Err(format!("{SEVERAL} {}", names.join(", ")))
        }
    }
}

/// Whether `path` is a resource pack a map can have, itself or in the one
/// folder of it that is a pack; an error says why it is none.
pub fn check_pack(path: &Path) -> Result<()> {
    if in_modpack(path).is_some() {
        return read_pack(path, &Before::new()).map(drop);
    }
    let meta = fs::metadata(path).map_err(gone(path))?;
    let is_pack = if meta.is_dir() {
        let folder = folder_of(path)?;
        folder.join(ABOUT).is_file() && folder.join("assets").is_dir()
    } else if meta.len() > MAX_FILE {
        return Err(LARGE.into());
    } else {
        let zip = ZipFile::at(path.to_owned(), None).archive();
        zip.is_ok_and(|zip| is_resource_pack(&zip) || only_folder(&zip).is_some())
    };
    is_pack.then_some(()).ok_or_else(|| NONE.into())
}

/// The picture the game shows for the pack at `path`, a PNG file.
pub fn pack_icon(path: &Path) -> Option<Vec<u8>> {
    const ICON: &str = "pack.png";
    if path.is_dir() {
        return fs::read(folder_of(path).ok()?.join(ICON)).ok();
    }
    let mut pack = open_pack(path).ok()?;
    let folder = only_folder(&pack).unwrap_or_default();
    let mut icon = Vec::new();
    let member = pack.by_name(&format!("{folder}{ICON}")).ok()?;
    member.take(MAX_ICON).read_to_end(&mut icon).ok()?;
    Some(icon)
}

/// The files of the pack at `path`, a zip or one in a modpack's file.
pub(in crate::world) fn open_pack(path: &Path) -> Result<Archive> {
    let zip = match in_modpack(path) {
        Some(_) => (&read_pack(path, &Before::new())? as &dyn Storage).archive(),
        None => ZipFile::at(path.to_owned(), None).archive(),
    };
    zip.map_err(|_| NONE.into())
}

/// The folder of the pack at `path`: that itself, or the one in it. A modpack
/// can have one in it as well, which is not what its folder is for.
pub(in crate::world) fn folder_of(path: &Path) -> Result<PathBuf> {
    if path.join(ABOUT).is_file() {
        return Ok(path.to_owned());
    }
    let below = fs::read_dir(path).map_err(gone(path))?.flatten();
    let mut below = below
        .map(|entry| entry.path())
        .filter(|path| path.join(ABOUT).is_file());
    let one = below.next().filter(|_| below.next().is_none());
    let is_played = |pack: &PathBuf| {
        let mut folders = FOLDERS.iter().map(|name| path.join(name));
        folders.any(|folder| folder != *pack && folder.is_dir())
    };
    let one = one.filter(|pack| !is_played(pack));
    Ok(one.unwrap_or_else(|| path.to_owned()))
}

/// The resource pack at `path`, as a zip, where `before` says what some files
/// were.
pub(super) fn read_pack(path: &Path, before: &Before) -> Result<Held> {
    if let Some((file, member)) = in_modpack(path) {
        return whole(read_in_modpack(file, member).map_err(gone(path))?);
    }
    let meta = fs::metadata(path).map_err(gone(path))?;
    if meta.is_dir() {
        return whole(zip_of(&folder_of(path)?, before)?);
    }
    let original = before.get(path).and_then(Option::as_deref);
    let file = original.unwrap_or(path);
    if fs::metadata(file).map_err(gone(file))?.len() > MAX_FILE {
        return Err(LARGE.into());
    }
    whole(Held::from(fs::read(file).map_err(gone(file))?))
}

/// The resource pack at `path` as one zip.
pub fn pack_zip(path: &Path) -> Result<Vec<u8>> {
    read_pack(path, &Before::new()).map(Vec::from)
}

/// What is at `member` in the file of a modpack: a zip, or a folder as one.
fn read_in_modpack(file: &Path, member: &str) -> io::Result<Held> {
    let mut archive = ZipFile::at(file.to_owned(), None).archive()?;
    let Some(index) = archive.index_for_name(member) else {
        return below_folder(archive, &format!("{member}/"));
    };
    let mut member = archive.by_index(index)?;
    if member.size() > MAX_FILE {
        return Err(io::Error::other(LARGE));
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(member.size() as usize)?;
    member.read_to_end(&mut bytes)?;
    Ok(Held::from(bytes))
}

/// The first game that reads packs of a format, by its data version, as far
/// as a map is read differently for it.
const GAMES: [(u64, i32); 6] = [
    (84, 4786),
    (15, 3463),
    (6, 2578),
    (4, 1519),
    (2, 169),
    (0, 0),
];

impl Save {
    /// The resource pack at `path` without its map: there is nothing else in
    /// the save.
    pub(super) fn of_pack(path: &Path, before: &Before) -> Result<Self> {
        let pack = read_pack(path, before)?;
        let mut zip = (&pack as &dyn Storage).archive().map_err(|_| NONE)?;
        let format = lines::made_for(&mut zip).unwrap_or(0);
        let game = GAMES.iter().find(|(first, _)| *first <= format);
        let version = game.map_or(0, |(_, version)| *version);
        let mut save = Save::empty(name_of(path), version, release_of_format(format))?;
        save.choose(folder_name(path), pack);
        Ok(save)
    }
}

/// What a pack is called: its folder, or its file without `.zip`.
pub(super) fn name_of(path: &Path) -> String {
    let name = folder_name(path);
    if path.is_dir() {
        return name;
    }
    let stem = Path::new(&name).file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// The files of the folder `path` as a zip, without the hidden ones.
fn zip_of(path: &Path, before: &Before) -> Result<Held> {
    let hidden = |entry: &Entry| {
        let mut parts = entry.path.iter();
        parts.any(|part| part.as_encoded_bytes().starts_with(b"."))
    };
    let files = inventory(path).map_err(|_| NONE)?;
    let files = files
        .into_iter()
        .filter(|entry| !entry.stamp.directory && !hidden(entry));
    let files: Vec<Entry> = files.collect();
    if files.iter().map(|entry| entry.stamp.len).sum::<u64>() > MAX_FILE {
        return Err(LARGE.into());
    }
    let read = files.iter().filter_map(|entry| {
        let file = path.join(&entry.path);
        // One without an original is new.
        let file = match before.get(&file) {
            Some(original) => original.clone()?,
            None => file,
        };
        Some(fs::read(file).map(|bytes| (slashed(&entry.path), bytes)))
    });
    let read: Vec<(String, Vec<u8>)> = read.collect::<io::Result<_>>().map_err(gone(path))?;
    let packed = |name: &str| name.ends_with(".png") || name.ends_with(".ogg");
    let members = read.iter().map(|(name, data)| NewMember {
        name,
        data,
        deflate: !packed(name),
    });
    let zip = write_zip(&members.collect::<Vec<_>>()).map_err(gone(path))?;
    Ok(Held::from(zip))
}

/// The pack that `zip` is, or that the one folder in it is.
fn whole(zip: Held) -> Result<Held> {
    let pack = (&zip as &dyn Storage).archive().map_err(|_| NONE)?;
    if is_resource_pack(&pack) {
        return Ok(zip);
    }
    let folder = only_folder(&pack).ok_or(NONE)?;
    below_folder(pack, &folder).map_err(|_| NONE.into())
}

/// The one folder in `pack` that is a resource pack, with its slash; none in a
/// modpack, as for [`folder_of`].
fn only_folder(pack: &Archive) -> Option<String> {
    let names = || pack.file_names().filter_map(std::result::Result::ok);
    let mut below = names().filter_map(|name| Some(name.strip_suffix(ABOUT)?.to_owned()));
    let mut below = below
        .by_ref()
        .filter(|folder| folder.ends_with('/') && folder.matches('/').count() == 1);
    let folder = below.next().filter(|_| below.next().is_none())?;
    let is_played = names().any(|name| {
        let top = name.split_once('/').map_or("", |(top, _)| top);
        FOLDERS.contains(&top) && folder.strip_suffix('/') != Some(top)
    });
    let assets = format!("{folder}assets/");
    let is_pack = !is_played && names().any(|name| name.starts_with(&assets));
    is_pack.then_some(folder)
}

/// What `folder` in `pack` holds, as a zip of its own.
fn below_folder(mut pack: Archive, folder: &str) -> io::Result<Held> {
    let mut writer = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for index in 0..pack.len() {
        let name = pack.name_for_index(index).and_then(std::result::Result::ok);
        let name = name.and_then(|name| Some(name.strip_prefix(folder)?.to_owned()));
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            writer.raw_copy_file_rename(pack.by_index_raw(index)?, name)?;
        }
    }
    Ok(Held::from(writer.finish()?.into_inner()))
}
