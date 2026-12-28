//! What a person hands over to translate, picked in a dialog or dropped on
//! the window: the folder of a modpack or a map, or either in one file.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use moru_cli::desktop_inputs::{directory, regular_file};
use moru_core::pack_zip::PackZip;
use moru_core::{scanner, world};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::locations::identity::GAME_DIRS;
use crate::locations::{InstanceMetadata, instance_metadata, thumbnail};
use crate::{Environment, Workbench, blocking, detail, lock, path_text, read_json, write_json};

const UNPACKED: &str = "unpacked";
/// Beside an unpacked pack, once all of it is there.
const NOTE: &str = "zip.json";
const UNKNOWN: &str = "pack-unknown: This is no modpack and no Minecraft Java world.";
/// Files of a folder that are counted while somebody waits.
const COUNTED: usize = 20_000;
/// How Bedrock shares its worlds.
const OF_BEDROCK: [&str; 2] = ["mcworld", "mctemplate"];
const BEDROCK: &str =
    "world-bedrock: This is a Bedrock world. moru translates Java Edition worlds.";

/// A pack that came in one file. There is no game to put its translation into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FromZip {
    /// Mods the file only names: their text is not there to translate.
    pub missing_mods: usize,
}

/// A drag over the window. The page never learns what was dropped, only
/// that it can have it opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DropEvent {
    Over,
    Left,
    Dropped { token: Uuid },
}

/// What a file or a folder is, told without reading its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Map,
    /// A resource pack by itself.
    Pack,
    /// A modpack: a folder, a `.mrpack` or a ZIP. There may be a map's
    /// resource pack in it.
    Modpack,
    Other,
}

/// What somebody hands over, before anything of it is opened.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Given {
    pub path: String,
    pub what: What,
    /// What its maker calls it, else its file's name.
    pub name: String,
    pub folder: bool,
    /// None for a folder with too many files to count at once.
    pub bytes: Option<u64>,
    pub minecraft: Option<String>,
    /// As in [`InstanceMetadata`].
    pub icon: Option<String>,
    /// The resource packs in a modpack's file, for a map that comes with it.
    pub packs: Vec<PackAt>,
    /// Why it can't be opened although it looks like something.
    pub error: Option<String>,
}

impl Given {
    /// Its icon as a PNG.
    pub fn picture(&self) -> Option<Vec<u8>> {
        let (_, icon) = self.icon.as_deref()?.split_once("base64,")?;
        STANDARD.decode(icon).ok()
    }
}

/// A resource pack for a map.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PackAt {
    /// What [`Workbench::open_given`] takes for it. One in a modpack's file
    /// has both: `/…/Castle.mrpack!/overrides/resourcepacks/Castle.zip`.
    pub path: String,
    pub name: String,
    pub bytes: u64,
}

impl From<world::PackAt> for PackAt {
    fn from(pack: world::PackAt) -> Self {
        PackAt {
            path: path_text(dunce::simplified(&pack.path)),
            name: pack.name,
            bytes: pack.bytes,
        }
    }
}

type Watch = Arc<dyn Fn(DropEvent) + Send + Sync>;

#[derive(Default)]
pub(crate) struct Drops {
    watch: Mutex<Option<Watch>>,
    /// The last ones, until the page opens them.
    dropped: Mutex<Option<(Uuid, Vec<PathBuf>)>>,
}

/// The folder the game runs in: `path`, or the one a launcher keeps in its
/// instance's.
fn game_folder(path: &Path) -> Option<PathBuf> {
    let played = |folder: &Path| {
        let mut folders = scanner::FOLDERS.iter();
        folders.any(|name| folder.join(name).is_dir())
    };
    if played(path) {
        return Some(path.to_owned());
    }
    let mut inside = GAME_DIRS.iter().map(|name| path.join(name));
    inside.find(|folder| played(folder))?.canonicalize().ok()
}

fn unreadable(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => format!("disk-full: {error}"),
        _ => format!("zip-unreadable: {error}"),
    }
}

/// What a file is known by as long as nobody changes it.
fn id_of(file: &Path) -> Result<String, String> {
    let info = file.metadata().map_err(detail)?;
    let modified = info.modified().ok();
    Ok(format!("{file:?} {} {modified:?}", info.len()))
}

/// How many bytes the files below `folder` take, if that is soon counted.
fn bytes_below(folder: &Path) -> Option<u64> {
    let (mut folders, mut files, mut bytes) = (vec![folder.to_owned()], 0, 0);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).ok()?.flatten() {
            let meta = entry.metadata().ok()?;
            files += 1;
            if files > COUNTED {
                return None;
            }
            match meta.is_dir() {
                true => folders.push(entry.path()),
                false => bytes += meta.len(),
            }
        }
    }
    Some(bytes)
}

fn told(path: &Path) -> Given {
    let folder = path.is_dir();
    let file_name = match folder {
        true => path.file_name(),
        false => path.file_stem(),
    };
    let mut given = Given {
        path: path_text(dunce::simplified(path)),
        what: What::Other,
        name: file_name.unwrap_or_default().to_string_lossy().into_owned(),
        folder,
        bytes: match folder {
            true => bytes_below(path),
            false => path.metadata().ok().map(|meta| meta.len()),
        },
        minecraft: None,
        icon: None,
        packs: Vec::new(),
        error: None,
    };
    let ext = path.extension().map(|ext| ext.to_ascii_lowercase());
    if ext.is_some_and(|ext| OF_BEDROCK.iter().any(|own| ext == *own)) {
        given.what = What::Map;
        given.error = Some(BEDROCK.into());
        return given;
    }
    let map = world::holds_save(path);
    let about = if map != Ok(false) {
        given.what = What::Map;
        given.error = map.err();
        crate::maps::metadata(path).unwrap_or_default()
    } else if world::check_pack(path).is_ok() {
        given.what = What::Pack;
        InstanceMetadata {
            icon: world::pack_icon(path).and_then(thumbnail),
            ..InstanceMetadata::default()
        }
    } else if folder {
        let Some(game) = game_folder(path) else {
            return given;
        };
        given.what = What::Modpack;
        instance_metadata(&game)
    } else {
        let Ok(Some(pack)) = PackZip::open(path) else {
            return given;
        };
        given.what = What::Modpack;
        let packs = world::packs_in(path).unwrap_or_default();
        given.packs = packs.into_iter().map(PackAt::from).collect();
        InstanceMetadata {
            name: pack.name,
            minecraft_version: pack.minecraft,
            ..InstanceMetadata::default()
        }
    };
    given.name = about.name.unwrap_or(given.name);
    given.minecraft = about.minecraft_version;
    given.icon = about.icon;
    given
}

impl Workbench {
    /// What these files and folders are, in the order they were given.
    pub async fn given(&self, paths: Vec<PathBuf>) -> Result<Vec<Given>, String> {
        blocking(move || Ok(paths.iter().map(|path| told(path)).collect())).await
    }

    /// Open a map, a map with its resource pack, or a resource pack alone.
    /// `pack` is a ZIP, a folder, a [`PackAt::path`] or a modpack's file: of
    /// several in that the scan takes the one the map asks for.
    pub async fn open_given(
        &self,
        map: Option<PathBuf>,
        pack: Option<PathBuf>,
    ) -> Result<String, String> {
        let this = self.clone();
        blocking(move || {
            let opened = match (&map, &pack) {
                (Some(map), _) => this.open_path(map)?,
                (None, Some(pack)) => return this.select(this.pack_alone(pack)?, false),
                (None, None) => return Err(UNKNOWN.into()),
            };
            if let Some(pack) = pack {
                let selection = this.selection()?;
                if !selection.metadata.map {
                    return Err("Only a map is translated with a resource pack.".into());
                }
                this.give_pack(&selection, &pack)?;
            }
            Ok(opened)
        })
        .await
    }

    /// The resource pack at `path` as a file or a folder of its own.
    fn pack_alone(&self, path: &Path) -> Result<PathBuf, String> {
        let pack = self.map_pack_at(path)?;
        if pack.exists() {
            return pack.canonicalize().map_err(detail);
        }
        let name = pack.file_name().unwrap_or_default();
        let mut name = PathBuf::from(name);
        name.set_extension("zip");
        let (file, _) = world::in_modpack(&pack).unwrap_or((&pack, ""));
        let id = format!("{} {pack:?}", id_of(file)?);
        self.lay_out(&id, &name, FromZip::default(), |out| {
            let bytes = world::pack_zip(&pack).map_err(io::Error::other)?;
            fs::write(out, bytes)
        })
    }

    /// Take `path` for the next job. What is in it says what it is, whatever
    /// the person was asked for.
    pub(crate) fn open_path(&self, path: &Path) -> Result<String, String> {
        // A desktop moved to another drive is a link to the person's folder.
        let path = path.canonicalize().map_err(detail)?;
        let is_example = match &self.0.environment {
            Environment::Native { example, .. } => example
                .canonicalize()
                .is_ok_and(|root| path.starts_with(root)),
            Environment::Portable { fixture, .. } if path.starts_with(fixture) => false,
            Environment::Portable { .. } => {
                return Err("The QA host can only open its configured fixture.".into());
            }
        };
        if path.is_file() {
            return self.open_file(&regular_file(&path)?);
        }
        let path = directory(&path)?;
        if !path.join("level.dat").is_file()
            && let Some(game) = game_folder(&path)
        {
            return self.select(game, is_example);
        }
        match world::holds_save(&path)? {
            true => self.select(path, false),
            false => Err(UNKNOWN.into()),
        }
    }

    fn open_file(&self, file: &Path) -> Result<String, String> {
        let Some(mut pack) = PackZip::open(file).map_err(unreadable)? else {
            return match world::holds_save(file)? {
                true => self.select(file.to_owned(), false),
                false => Err(UNKNOWN.into()),
            };
        };
        // A name Windows would cut short is no name for a folder.
        let name = file.file_stem().and_then(|name| name.to_str());
        let name = name.map(|name| name.trim_end_matches([' ', '.']));
        let name = name.filter(|name| !name.is_empty()).unwrap_or("modpack");
        let note = FromZip {
            missing_mods: pack.missing_mods,
        };
        let folder = self.lay_out(&id_of(file)?, Path::new(name), note, |folder| {
            fs::create_dir(folder)?;
            pack.unpack(folder)
        })?;
        if pack.missing_mods > 0
            && let Some((game, metadata)) = self.installed(&instance_metadata(&folder))?
        {
            // The same pack with its mods: the one that is played.
            return self.select_with(game, false, Some(metadata));
        }
        self.select(folder, false)
    }

    /// Have what `write` makes under the app's data as `name`. The same `id`
    /// always goes to the same folder, so that a pack handed over twice is one
    /// pack.
    fn lay_out(
        &self,
        id: &str,
        name: &Path,
        note: FromZip,
        write: impl FnOnce(&Path) -> io::Result<()>,
    ) -> Result<PathBuf, String> {
        let _one = lock(&self.0.unpacking);
        let id = ring::digest::digest(&ring::digest::SHA256, id.as_bytes());
        let home = self
            .0
            .data
            .join(UNPACKED)
            .join(URL_SAFE_NO_PAD.encode(&id.as_ref()[..12]));
        let out = home.join(name);
        if !home.join(NOTE).is_file() {
            self.forget_unpacked();
            let _ = fs::remove_dir_all(&home);
            fs::create_dir_all(&home).map_err(unreadable)?;
            let laid_out = write(&out).map_err(unreadable);
            if let Err(error) = laid_out.and_then(|()| write_json(&home.join(NOTE), &note)) {
                let _ = fs::remove_dir_all(&home);
                return Err(error);
            }
        }
        out.canonicalize().map_err(detail)
    }

    /// The note of the pack in `folder`, when it came in one file.
    pub(crate) fn zip_of(&self, folder: &Path) -> Option<FromZip> {
        let home = folder.strip_prefix(self.0.data.join(UNPACKED)).ok()?;
        let home = home.components().next()?;
        let note = self.0.data.join(UNPACKED).join(home).join(NOTE);
        read_json(&note).ok().flatten()
    }

    /// Unpacked packs that no job reads and nobody has open.
    pub(crate) fn spare_unpacked(&self) -> Vec<PathBuf> {
        let jobs = self.job_ids().into_iter().filter_map(|id| {
            let job = self.open_job(&id).ok()?;
            Some(PathBuf::from(job.record.modpack))
        });
        let open = lock(&self.0.selected)
            .as_ref()
            .map(|open| open.path.clone());
        let used: Vec<PathBuf> = jobs.chain(self.thrown_packs()).chain(open).collect();
        let folders = fs::read_dir(self.0.data.join(UNPACKED));
        folders
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|folder| !used.iter().any(|path| path.starts_with(folder)))
            .collect()
    }

    pub(crate) fn forget_unpacked(&self) {
        for folder in self.spare_unpacked() {
            if let Err(error) = fs::remove_dir_all(&folder) {
                moru_core::warn!("{} was not removed: {error}", path_text(&folder));
            }
        }
    }

    /// Tell `watch` of what is dragged over the window from now on.
    pub fn watch_drops(&self, watch: impl Fn(DropEvent) + Send + Sync + 'static) {
        *lock(&self.0.drops.watch) = Some(Arc::new(watch));
    }

    pub fn drag(&self, event: DropEvent) {
        let watch = lock(&self.0.drops.watch).clone();
        if let Some(watch) = watch {
            watch(event);
        }
    }

    /// The system says these were let go over the window.
    pub fn dropped(&self, paths: Vec<PathBuf>) {
        let token = Uuid::new_v4();
        *lock(&self.0.drops.dropped) = Some((token, paths));
        self.drag(DropEvent::Dropped { token });
    }

    /// The one thing that was dropped last, when `token` is still for it.
    pub(crate) fn last_dropped(&self, token: Uuid) -> Option<PathBuf> {
        let dropped = lock(&self.0.drops.dropped);
        let (_, paths) = dropped.as_ref().filter(|(last, _)| *last == token)?;
        match paths.as_slice() {
            [path] => Some(path.clone()),
            _ => None,
        }
    }

    pub(crate) fn forget_dropped(&self, token: Uuid) {
        lock(&self.0.drops.dropped).take_if(|(last, _)| *last == token);
    }

    /// Take what the program around this already has in hand: the game folder
    /// of a pack it plays, or what a person picked in a dialog of its own.
    pub async fn open(&self, path: PathBuf) -> Result<String, String> {
        let this = self.clone();
        blocking(move || this.open_path(&path)).await
    }

    pub async fn open_dropped(&self, token: Uuid) -> Result<String, String> {
        let this = self.clone();
        blocking(move || {
            let dropped = lock(&this.0.drops.dropped).take_if(|(last, _)| *last == token);
            let paths = dropped.map(|(_, paths)| paths).unwrap_or_default();
            match paths.as_slice() {
                [path] => this.open_path(path),
                [] => Err(UNKNOWN.into()),
                _ => Err("drop-several: Drop one modpack or map at a time.".into()),
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests;
