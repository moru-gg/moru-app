//! Minecraft Java maps: a save, as a folder or the zip it is shared as, is
//! read for every text a player meets, and written as a translated copy.

mod about;
#[cfg(feature = "native")]
mod applied;
#[cfg(feature = "native")]
mod asked;
#[cfg(feature = "native")]
mod back;
mod blocks;
mod command;
mod copy;
mod document;
mod flow;
mod graph;
mod lines;
pub mod look;
#[cfg(feature = "native")]
mod memory;
pub(crate) mod nbt;
pub mod patch;
pub mod pictures;
mod place;
mod plan;
mod redstone;
mod region;
mod resources;
mod rules;
mod save;
mod scan;
mod scenes;
mod scores;
mod sentence;
mod slots;
#[cfg(test)]
mod tests;
mod text;
mod typed;
mod visit;

use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "native")]
use std::path::Path;
use std::path::PathBuf;

use serde::Serialize;

#[cfg(feature = "native")]
use crate::{
    parsers::Entries,
    progress::{ControlledScanError, Inventory, Observer, ScanError},
    scene::Scene,
};
#[cfg(feature = "native")]
use {asked::Asking, resources::Resources, save::Save, save::disk::Access, scan::Asked};

#[cfg(feature = "native")]
pub use applied::{ChangedSince, IfChanged, MadeKind, MapUndo, Originals, Receipt};
#[cfg(feature = "native")]
pub use asked::pack_has;
#[cfg(feature = "native")]
pub use copy::disk::{InPlace, Place};
pub use copy::{Changes, Copied, PackFiles};
#[cfg(feature = "native")]
pub use lines::{LinePack, pack};
pub use lines::{MapWay, list_of, needs_copy};
#[cfg(feature = "native")]
pub use memory::remembers;
pub use plan::{
    Left, NAMES, PICTURES, ROWS_ROOT, Reason, conflicts, is_drawn, is_rows, over_by, refusal,
};
pub use resources::MapPack;
pub(crate) use resources::is_games;
#[cfg(feature = "native")]
pub use save::disk::{Cover, MapSource, cover, folder, holds_save, is_map, is_open, release};
#[cfg(feature = "native")]
pub use save::packs::{
    PackAt, check_pack, find_pack, in_modpack, pack_at, pack_icon, pack_zip, packs_in,
};
pub use save::{Storage, Stream};
pub use scan::Unreadable;
#[cfg(feature = "native")]
pub(crate) use scan::{drop_games_lines, drop_idle_lines};
pub use text::Refusal;

/// What a resource pack can have by a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asset {
    /// A line of its language files, by its key.
    Line,
    Font,
    /// How an item looks since Java 1.21.4.
    Look,
}

/// The names a map asks resource packs for that neither it nor the game has.
pub type AskedFor = BTreeSet<(Asset, String)>;

/// What a scan tells about a map besides its rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapInfo {
    /// The world's folder, or the zip's name when it has none.
    pub name: String,
    /// The game version that last saved it.
    pub release: Option<String>,
    pub regions: usize,
    pub chunks: usize,
    /// Places with text, by what holds it.
    pub sources: BTreeMap<&'static str, usize>,
    /// Rows whose translation a resource pack alone shows: lines of the map's
    /// language files.
    pub pack_rows: usize,
    /// All others, which only the map itself shows ([`needs_copy`]), by the
    /// list they are in ([`list_of`]).
    pub map_rows: BTreeMap<String, usize>,
    /// The resource pack it is read with, when it has one or somebody chose
    /// one for it.
    pub pack: Option<MapPack>,
    /// That is all there is: a resource pack without its map.
    pub alone: bool,
    pub unreadable: Unreadable,
    /// Text that stays in the source language whatever is translated.
    pub left: Vec<Left>,
    /// Texts by which a resource pack knows what to draw: only one that
    /// learns what they become draws the same.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub looks: BTreeSet<String>,
    /// Tells this map's text from any other's, whoever has played it: `1-` and
    /// 32 hex digits, or nothing for a map without text.
    pub fingerprint: String,
    /// The folder of the job whose translation is in it: it was read without
    /// that ([`MapSource::job`]).
    #[serde(skip)]
    pub job: Option<PathBuf>,
    /// What its files take on the disk, and those with text in them.
    #[serde(skip)]
    pub bytes: u64,
    #[serde(skip)]
    pub text_bytes: u64,
    /// What it asks a resource pack for that it doesn't have itself.
    #[serde(skip)]
    pub asks: AskedFor,
}

/// A map as rows: its own text, and its resource pack's language files.
#[cfg(feature = "native")]
pub(crate) struct MapScan {
    pub info: MapInfo,
    pub rows: Vec<(String, Entries)>,
    pub languages: Vec<(String, Vec<u8>)>,
    pub scenes: Vec<Scene>,
    pub documents: usize,
}

/// `locale`: the language the map is in.
#[cfg(feature = "native")]
pub(crate) fn scan<O: Observer>(
    source: MapSource<'_>,
    locale: &str,
    observer: &O,
) -> Result<MapScan, ControlledScanError> {
    let save = Save::of(source).map_err(ScanError)?;
    let mut resources = Resources::of(&save)?;
    resources.speak(locale);
    let asking = Asking::new(observer);
    let scanned = scan::scan(&save, resources, Asked::Scenes, &asking)?;
    let files: BTreeSet<usize> = scanned
        .touched
        .iter()
        .map(|touched| touched.document.file)
        .collect();
    Ok(MapScan {
        info: MapInfo {
            name: save.name.clone(),
            release: save.release.clone(),
            regions: scanned.regions,
            chunks: scanned.chunks,
            sources: scanned.plan.counts.clone(),
            // Which of the lines are the game's own is up to the scanner.
            pack_rows: 0,
            map_rows: BTreeMap::new(),
            pack: scanned.resources.pack.clone(),
            alone: save.is_pack(),
            fingerprint: scanned.fingerprint(),
            looks: scanned.plan.looks(),
            unreadable: scanned.unreadable,
            left: scanned.plan.left,
            job: source.job.map(Path::to_owned),
            bytes: save.files.iter().map(|file| file.size).sum(),
            text_bytes: files.iter().map(|file| save.files[*file].size).sum(),
            asks: asking.into_names(&scanned.resources),
        },
        rows: scanned
            .plan
            .lanes
            .into_iter()
            .map(|lane| (lane.path, lane.rows))
            .collect(),
        languages: [scanned.resources.languages, scanned.resources.beside].concat(),
        scenes: scanned.scenes,
        documents: scanned.documents,
    })
}

/// The resource pack that the map at `source` is read with: the one chosen for
/// it, or its own.
#[cfg(feature = "native")]
pub fn map_pack(source: MapSource<'_>) -> Result<Option<MapPack>, String> {
    let resources = Resources::of(&Save::of(source)?);
    resources
        .map(|resources| resources.pack)
        .map_err(|error| error.0)
}

/// Write the map at `source` with `changes` `to` a new place: a zip when its
/// name ends in `.zip`, a world folder otherwise. The source is read again, so
/// rows whose text changed since have to be left out by the caller. The game
/// may have it open. `wrote` is told each file that has its translation.
#[cfg(feature = "native")]
pub fn translate<'m>(
    source: impl Into<MapSource<'m>>,
    changes: Changes<'_>,
    to: impl Into<Place<'m>>,
    wrote: &(dyn Fn(&str) + Sync),
) -> Result<Copied, String> {
    let to = to.into();
    let tidy = || to.job.map(|job| Originals::of(job).settle());
    // Of a copy that moru was stopped in.
    let _ = tidy();
    let copied = copy::disk::open(source.into(), to).and_then(|(_taken, save, to)| {
        copy::disk::write(&save, &all_rows(&save)?, changes, to, wrote)
    });
    let _ = tidy();
    copied
}

/// Write the map at `source` with `changes` over the world folder it is in,
/// and its resource packs where `to` says. What is replaced is kept in the
/// job's folder ([`Originals::undo`]); when anything goes wrong all of it is as
/// it was. The game must not have the world open.
#[cfg(feature = "native")]
pub fn overwrite(
    source: MapSource<'_>,
    changes: Changes<'_>,
    to: InPlace<'_>,
    wrote: &(dyn Fn(&str) + Sync),
) -> Result<Copied, String> {
    Originals::of(to.job).settle()?;
    let source = MapSource {
        job: Some(to.job),
        ..source
    };
    let save = Save::open_for(source, Access::Change)?;
    copy::disk::overwrite(&save, &all_rows(&save)?, changes, to, wrote)
}

/// Put only the resource pack that is [`InPlace::added`] among the game's, for
/// a map in the language `source`, which stays as it is.
#[cfg(feature = "native")]
pub fn add_pack(source: &str, to: InPlace<'_>) -> Result<(), String> {
    copy::disk::add(source, to)
}

#[cfg(feature = "native")]
fn all_rows(save: &Save) -> Result<scan::Scanned, String> {
    let resources = Resources::of(save).map_err(|error| error.0)?;
    scan::scan(save, resources, Asked::Rows, &Inventory).map_err(|error| error.to_string())
}
