//! Minecraft maps: a world folder, or the zip a map is shared as, goes
//! through the same jobs as a modpack and comes out in one of three ways
//! ([`MapWay`]).

use std::path::{Path, PathBuf};

use moru_cli::desktop_inputs::directory;
use moru_core::world::{self, Left, MadeKind, MapSource, MapWay};
use moru_runtime::pictures::FontShelf;
use moru_runtime::{MapPlaces, PackName};
use moru_translate::review::Withheld;
use moru_translate::{JobDir, JobOptions};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::jobs::{FinishStep, NEEDS_RUN, Taken};
use crate::locations::{DirectoryGrant, InstanceMetadata, NAME_UNITS, label, thumbnail};
use crate::{Environment, FolderPurpose, Selection, ToolPickKind, Workbench, blocking, path_text};

mod looks;
mod packs;
mod shared;

pub(crate) use looks::Kept as KeptLooks;
pub(crate) use packs::pack_among;
pub use packs::{PackFrom, PackInUse, PackOffer};
pub use shared::SharedMap;
pub(crate) use shared::{Kept as KeptPatch, keep_shared, kept_of};

/// Whether a translation may go into the world it is of, where that is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntoWorld {
    /// It does, unless somebody wants a copy.
    Usual,
    /// Only where somebody wants that. A copy is the usual.
    Wanted,
    /// There are only copies. What is in a world already can go out of it.
    Never,
}

#[cfg(not(test))]
pub const INTO_WORLD: IntoWorld = IntoWorld::Wanted;
/// Tests go every way there is.
#[cfg(test)]
pub const INTO_WORLD: IntoWorld = IntoWorld::Usual;

impl IntoWorld {
    /// Whether what comes out in this `way` does, as it is `wanted` or else
    /// usual.
    pub fn goes_in(self, way: MapWay, wanted: Option<bool>) -> bool {
        match self {
            // A resource pack alone changes no world: it goes to the game's.
            _ if way == MapWay::Pack => wanted.unwrap_or(true),
            Self::Usual => wanted.unwrap_or(true),
            Self::Wanted => wanted.unwrap_or(false),
            Self::Never => false,
        }
    }
}

/// Whether what a job with these `options` comes to goes into its world.
pub(crate) fn goes_into_world(options: &JobOptions) -> bool {
    INTO_WORLD.goes_in(options.map_way(), Some(options.in_place))
}

/// Something a job wrote for its map.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Made {
    pub what: MadeKind,
    pub path: String,
    /// The folder that opens: the map itself, or the one the file is in.
    pub directory: String,
    pub zip: bool,
    pub place: Place,
    /// Lines of the job changed since.
    pub behind: bool,
    /// The originals of what changed where it was. Some: it can be undone.
    pub backup: Option<Backup>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The original is changed where it is, and [`Workbench::undo_map`] puts
    /// it back.
    InPlace,
    /// A new file or folder; the original stays.
    #[default]
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Backup {
    pub files: usize,
    pub bytes: u64,
}

/// Where a person has a finished map saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveTo {
    /// Where the map and its pack are. Fails with `world-open` while the game
    /// has it.
    InPlace,
    /// Into a folder they pick, the map as a world's folder.
    Folder,
    /// The same with the map in one file.
    Zip,
}

/// What came out of a job's map.
#[derive(Debug, Serialize)]
pub struct SavedMap {
    pub made: Vec<Made>,
    /// Texts that differ from the map's, each counted once.
    pub translated: usize,
    /// Pictures with their words translated.
    pub pictures: usize,
    /// Rows it goes without, to fix in review.
    pub withheld: Withheld,
    /// Texts the map keeps whatever is translated.
    pub left: Vec<Left>,
    pub open_error: Option<String>,
}

/// A map as the launcher list and the start row show a pack; `None` when
/// `path` is no single map.
pub(crate) fn metadata(path: &Path) -> Option<InstanceMetadata> {
    let cover = world::cover(path)?;
    Some(InstanceMetadata {
        name: label(&cover.name, NAME_UNITS),
        minecraft_version: cover.release,
        icon: cover.icon.and_then(thumbnail),
        map: true,
        ..InstanceMetadata::default()
    })
}

/// What the map at `source` is called by its maker, and its own release when
/// that is part of the name. Never its folder's name, which is the person's.
pub(crate) fn title<'m>(source: impl Into<MapSource<'m>>) -> Option<PackName> {
    let cover = world::cover(source)?;
    let title = label(&cover.title?, NAME_UNITS)?;
    let release = title.rsplit_once(' ').and_then(|(name, last)| {
        let number = last.trim_matches(['(', ')', '[', ']']);
        let number = number.strip_prefix(['v', 'V']).unwrap_or(number);
        let dotted = number.contains('.')
            && number
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
        // Many are called after the game version they are for.
        let games = cover
            .release
            .as_deref()
            .is_some_and(|release| release == number || release.starts_with(&format!("{number}.")));
        let name = name.trim_end_matches([' ', '-', '–', '|']);
        (dotted && !games && !name.is_empty()).then(|| (name.to_owned(), number.to_owned()))
    });
    Some(match release {
        Some((name, version)) => PackName {
            name,
            version: Some(version),
        },
        None => PackName {
            name: title,
            version: None,
        },
    })
}

impl Workbench {
    /// What moru.gg lists the job's map under: what the person called it,
    /// else what its maker did.
    pub(crate) fn map_name(&self, job: &JobDir) -> Option<PackName> {
        let in_it = job.in_its_map();
        let made = title(job.map_source(in_it.as_deref()));
        match self.given_name(job) {
            Some(name) => Some(PackName {
                name,
                version: made.and_then(|made| made.version),
            }),
            None => made,
        }
    }

    /// The one of a dialog's titles in the person's language: Korean,
    /// English, Japanese, Chinese.
    pub(crate) fn title(&self, [ko, en, ja, zh]: [&'static str; 4]) -> &'static str {
        match self.settings().ui_locale.as_str() {
            "en" => en,
            "ja" => ja,
            "zh-CN" => zh,
            _ => ko,
        }
    }

    pub(crate) async fn pick_zip(&self) -> Result<Option<PathBuf>, String> {
        let title = self.title([
            "모드팩이나 맵의 ZIP 선택",
            "Choose the ZIP of a modpack or a map",
            "Modpack かマップの ZIP を選択",
            "选择整合包或地图的 ZIP",
        ]);
        self.pick_tool(ToolPickKind::Zip, title.into()).await
    }

    /// Pick a map for the next job by its world folder, or a map or a modpack
    /// that is one file.
    pub async fn choose_map(&self, zip: bool) -> Result<Option<String>, String> {
        let picked = match zip {
            true => self.pick_zip().await?,
            false => self.pick(FolderPurpose::Map).await?,
        };
        let Some(path) = picked else {
            return Ok(None);
        };
        let this = self.clone();
        blocking(move || this.open_path(&path).map(Some)).await
    }

    /// Pick the resource pack the open map is played with, for one that came
    /// apart from the map: its zip or its folder. It is used instead of what
    /// the map has itself.
    pub async fn choose_map_pack(&self, zip: bool) -> Result<Option<world::MapPack>, String> {
        let selection = self.selection()?;
        if !selection.metadata.map {
            return Err("Only a map is translated with a resource pack.".into());
        }
        let Some(path) = self.pick_map_pack(zip).await? else {
            return Ok(None);
        };
        let this = self.clone();
        blocking(move || this.use_map_pack(&selection, &path)).await
    }

    /// Ask for a map's resource pack, its zip or its folder.
    pub(crate) async fn pick_map_pack(&self, zip: bool) -> Result<Option<PathBuf>, String> {
        if !zip {
            return self.pick(FolderPurpose::ResourcePack).await;
        }
        let title = self.title([
            "맵의 리소스팩 ZIP 선택",
            "Choose the ZIP of the map's resource pack",
            "マップのリソースパックの ZIP を選択",
            "选择地图资源包的 ZIP",
        ]);
        self.pick_tool(ToolPickKind::Zip, title.into()).await
    }

    /// Use what was let go over the window as the open map's resource pack.
    /// `None` when it is something else, which can still be opened.
    pub async fn choose_dropped_map_pack(
        &self,
        token: Uuid,
    ) -> Result<Option<world::MapPack>, String> {
        let Some(path) = self.last_dropped(token) else {
            return Ok(None);
        };
        let pack = self.give_map_pack(path).await?;
        if pack.is_some() {
            self.forget_dropped(token);
        }
        Ok(pack)
    }

    /// Use what is at `path` as the open map's resource pack. `None` when it
    /// is none, or no map is open.
    pub async fn give_map_pack(&self, path: PathBuf) -> Result<Option<world::MapPack>, String> {
        let selection = self.selection()?;
        if !selection.metadata.map {
            return Ok(None);
        }
        let this = self.clone();
        blocking(move || {
            let map = world::holds_save(&path).unwrap_or(true);
            if map || world::find_pack(&path).is_err() {
                return Ok(None);
            }
            this.use_map_pack(&selection, &path)
        })
        .await
    }

    /// Go back to the resource pack the open map has itself.
    pub async fn clear_map_pack(&self) -> Result<(), String> {
        let map = self.selection()?.path;
        self.keep_map_pack(&map, None, true)
    }

    pub(crate) fn use_map_pack(
        &self,
        map: &Selection,
        pack: &Path,
    ) -> Result<Option<world::MapPack>, String> {
        let pack = self.map_pack_at(pack)?;
        let source = MapSource {
            pack: Some(&pack),
            ..(&map.path).into()
        };
        let told = world::map_pack(source)?;
        self.keep_map_pack(&map.path, Some(pack), true)?;
        Ok(told)
    }

    /// Have the open map read with what is at `path`, or with the one of the
    /// packs in that file that it asks for.
    pub(crate) fn give_pack(&self, map: &Selection, path: &Path) -> Result<(), String> {
        match world::packs_in(path) {
            Ok(packs) if packs.len() > 1 => {
                self.keep_map_pack(&map.path, None, false)?;
                let mut selected = crate::lock(&self.0.selected);
                let selected = selected.as_mut().filter(|open| open.path == map.path);
                selected.ok_or("The selected map changed.")?.pack_among = Some(path.to_owned());
                Ok(())
            }
            _ => self.use_map_pack(map, path).map(drop),
        }
    }

    /// The resource pack at `path`, where it really is.
    pub(crate) fn map_pack_at(&self, path: &Path) -> Result<PathBuf, String> {
        let pack = world::find_pack(path)?;
        if let Environment::Portable { fixture, .. } = &self.0.environment
            && !pack.starts_with(fixture)
        {
            return Err("The QA host can only open its configured fixture.".into());
        }
        Ok(pack)
    }

    /// `said`: the person did, and moru looks for none by itself.
    pub(crate) fn keep_map_pack(
        &self,
        map: &Path,
        pack: Option<PathBuf>,
        said: bool,
    ) -> Result<(), String> {
        let mut selected = crate::lock(&self.0.selected);
        let selected = selected.as_mut().filter(|open| open.path == map);
        let selected = selected.ok_or("The selected map changed.")?;
        selected.map_pack = pack;
        selected.pack_said = said;
        selected.pack_among = None;
        *crate::lock(&self.0.scanned) = None;
        Ok(())
    }

    /// Save the job's map in this `way` into a folder the person picks, once
    /// more or for the first time. `None` when they pick none. A way that
    /// needs lines nobody translated is one to go on with the job in
    /// ([`Workbench::resume_job`]).
    pub async fn save_map(
        &self,
        id: String,
        way: MapWay,
        to: SaveTo,
    ) -> Result<Option<SavedMap>, String> {
        let lease = self.lease_for_change(&id, None).await?;
        let (this, job) = (self.clone(), self.map_job(id).await?);
        let job = blocking(move || this.check_way(&job, way).map(|()| job)).await?;
        if INTO_WORLD.goes_in(way, Some(to == SaveTo::InPlace)) {
            let this = self.clone();
            return blocking(move || {
                let _lease = lease;
                this.save_in_place(&job, way).map(Some)
            })
            .await;
        }
        let purpose = match way.changes_map() {
            true => FolderPurpose::MapCopy,
            false => FolderPurpose::MapPack,
        };
        let Some(out) = self.pick(purpose).await? else {
            return Ok(None);
        };
        let this = self.clone();
        blocking(move || {
            let _lease = lease;
            let out = this.export_folder(&out)?;
            let (mut saved, kept) = this.write_map(&job, way, &out, to == SaveTo::Zip)?;
            saved.open_error = kept
                .and_then(|folder| this.0.shell.open_directory(folder.checked()?))
                .err();
            Ok(Some(saved))
        })
        .await
    }

    /// The person asks for it, so what it waits for is told, not waited for.
    fn save_in_place(&self, job: &JobDir, way: MapWay) -> Result<SavedMap, String> {
        match self.put_into_map(job, way, false)? {
            Taken::Saved(saved, stamp) => {
                self.keep_made(job, &saved, stamp)?;
                self.step_done(job, FinishStep::Place)?;
                self.tell_job(&job.record.id);
                Ok(saved)
            }
            Taken::Failed(error) => Err(error),
            _ => Err("world-open: Minecraft is running. Close it and try again.".into()),
        }
    }

    /// Whether the job has all of its map that `way` needs.
    fn check_way(&self, job: &JobDir, way: MapWay) -> Result<(), String> {
        let own = job.record.options.map_way();
        if way != own && moru_runtime::map_lines_left(job, way)? > 0 {
            return Err(NEEDS_RUN.into());
        }
        Ok(())
    }

    async fn map_job(&self, id: String) -> Result<JobDir, String> {
        let job = self.fetch_job(id).await?;
        if !job.record.options.map {
            return Err("This job does not translate a map.".into());
        }
        Ok(job)
    }

    /// The folder a person picked for an export.
    fn export_folder(&self, out: &Path) -> Result<PathBuf, String> {
        // A desktop moved to another drive is a link to the person's folder.
        let out = directory(&out.canonicalize().map_err(crate::detail)?)?;
        if self.0.environment.portable() && out != self.0.data.join("exports") {
            return Err("The QA host may export only under its disposable data directory.".into());
        }
        Ok(out)
    }

    /// Fonts for the words in pictures.
    pub(crate) fn fonts(&self) -> FontShelf<'_> {
        FontShelf {
            data: &self.0.data,
            offline: self.0.environment.portable(),
        }
    }

    /// Write what comes out of the job's map beside the map, where the game or
    /// the person looks for it.
    pub(crate) fn save_map_beside(&self, job: &JobDir) -> Result<SavedMap, String> {
        let map = Path::new(&job.record.modpack);
        let out = map.parent().ok_or("The map is in no folder.")?;
        let way = job.record.options.map_way();
        let (mut saved, kept) = self.write_map(job, way, out, map.is_file())?;
        saved.open_error = kept.err();
        Ok(saved)
    }

    /// Write what comes out of the job's map in this `way` into `out` under
    /// free names, and keep the folder that opens with the job.
    fn write_map(
        &self,
        job: &JobDir,
        way: MapWay,
        out: &Path,
        zip: bool,
    ) -> Result<(SavedMap, Result<DirectoryGrant, String>), String> {
        let picked = DirectoryGrant::capture(out)?;
        let name = self.export_name(job);
        let places = MapPlaces::new(job, way, &name, picked.checked()?, zip);
        let saved = self.save_places(job, &places)?;
        // All of it is there whatever happens to its folder from here on.
        let folder = match saved.made.as_slice() {
            [map] if !map.zip => self.keep_map_copy(job, Path::new(&map.path)),
            _ => self.keep_map_copy(job, out),
        };
        Ok((saved, folder))
    }

    /// Write what comes out of the job's map to `places`.
    pub(crate) fn save_places(&self, job: &JobDir, places: &MapPlaces) -> Result<SavedMap, String> {
        self.check_job_source(job)?;
        let wrote = |file: &str| self.placed(job, file);
        let saved = moru_runtime::save_map(job, self.fonts(), places, &wrote)?;
        let chosen = job.record.options.map_pack.as_deref().map(Path::new);
        let made = |what, path: &Path| {
            let is_original = match what {
                MadeKind::Map => saved.in_place,
                MadeKind::Pack => chosen == Some(path),
                MadeKind::Added => false,
            };
            let zip = path.is_file();
            let folder = if zip { path.parent() } else { None };
            Made {
                what,
                path: path_text(dunce::simplified(path)),
                directory: path_text(dunce::simplified(folder.unwrap_or(path))),
                zip,
                place: match is_original {
                    true => Place::InPlace,
                    false => Place::New,
                },
                behind: false,
                backup: None,
            }
        };
        let map = saved.map.as_ref().map(|map| made(MadeKind::Map, &map.path));
        let pack = saved.pack.as_ref().map(|pack| made(MadeKind::Pack, pack));
        let added = saved.added.as_ref();
        let added = added.map(|added| made(MadeKind::Added, &added.path));
        Ok(SavedMap {
            made: [map, pack, added].into_iter().flatten().collect(),
            translated: saved.translated,
            pictures: saved.pictures,
            withheld: saved.withheld,
            left: saved.left,
            open_error: None,
        })
    }
}
