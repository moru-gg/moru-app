//! The translated copy of a save: what changes in it, and the zip of it. The
//! copies that go to the disk are in [`disk`].

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{self, Cursor, Read, Seek, Write};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::lines::{self, Shown};
use super::pictures::{self, MapTile};
use super::plan::{self, Left};
use super::region;
use super::resources::{Filled, is_own_font};
use super::rules;
use super::save::{Reader, Save, unread};
use super::scan::{
    self, Keeps, Kind, Piece, Scanned, Touched, World, beside, external_file, is_nbt,
};
use super::text::{Accepts, Answers, Unit};
use super::visit::Found;
use crate::archive::{self, NewMember};
use crate::handlers::is_picture;
use crate::parallel::*;
use crate::progress::{CopyStep, Observer, Tally};
use crate::structured::datapack::structure;
use crate::translated::{FileOutput, RefusedRow, replace_locale_in_path};

#[cfg(feature = "native")]
pub(super) mod disk;

type Result<T, E = String> = std::result::Result<T, E>;
/// New contents, by their path in the save.
type Files = Vec<(String, Vec<u8>)>;

/// A file larger than this goes into a zip as it is read.
const LARGE: u64 = if cfg!(test) { 1 } else { 64 } * 1024 * 1024;
/// What [`io::copy`] reads of a file at once.
const FILE_PIECE: usize = 8 * 1024;

/// New files of a map's resource packs, by their whole path as a scan names
/// it: `resources.zip!/assets/minecraft/textures/gui/title.png`.
pub type PackFiles = BTreeMap<String, Vec<u8>>;

/// All of `files`, to be passed on without copying them.
pub(super) fn borrowed(files: &PackFiles) -> impl Iterator<Item = (&str, Cow<'_, [u8]>)> {
    let files = files.iter();
    files.map(|(file, bytes)| (file.as_str(), Cow::Borrowed(bytes.as_slice())))
}

/// What a map and its resource packs have instead of their own.
#[derive(Clone, Copy)]
pub struct Changes<'c> {
    pub files: &'c [FileOutput],
    /// Of two for one map item the later counts.
    pub tiles: &'c [MapTile],
    pub packs: &'c PackFiles,
    /// The fonts of the map that stay as they are. Any other gets the game's
    /// letters behind its own when a translation has some that it doesn't.
    pub kept_fonts: &'c BTreeSet<String>,
    /// The source's language and the translation's.
    pub locales: (&'c str, &'c str),
}

/// What [`super::translate`] made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Copied {
    pub path: PathBuf,
    /// The resource pack that was chosen for the map, with its part of the
    /// translation; none when that has none.
    pub pack: Option<PathBuf>,
    /// Files that differ from the source's.
    pub changed: usize,
    /// Rows whose translation is in it.
    pub translated: usize,
    /// Rows whose translation has no place in the copy: they keep their source.
    pub refused: Vec<RefusedRow>,
    /// Texts the map keeps whatever is translated.
    pub left: Vec<Left>,
    /// Files of the zip that aren't in the copy: unpacked, their names would
    /// lead out of its folder, or they are damaged and beside the map.
    pub dropped: Vec<String>,
}

/// Where changed files wait for the rest of the copy.
trait Stage: Sync {
    fn store(&self, path: &str, bytes: Vec<u8>) -> Result<()>;
    fn content(&self, path: &str) -> Content<'static>;
    fn clear(&self) -> Result<()>;
}

#[derive(Default)]
struct InMemory(Mutex<BTreeMap<String, Vec<u8>>>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl Stage for InMemory {
    fn store(&self, path: &str, bytes: Vec<u8>) -> Result<()> {
        lock(&self.0).insert(path.to_owned(), bytes);
        Ok(())
    }

    fn content(&self, path: &str) -> Content<'static> {
        Content::Bytes(lock(&self.0).remove(path).unwrap_or_default().into())
    }

    fn clear(&self) -> Result<()> {
        lock(&self.0).clear();
        Ok(())
    }
}

/// The translated copy of a save to `out`, as the zip it was.
pub(super) fn write_to(
    save: &Save,
    scanned: &Scanned,
    changes: Changes<'_>,
    name: &str,
    out: impl Write + Seek,
    observer: &impl Observer,
) -> Result<Copied> {
    let unwritable = |error: io::Error| format!("world-destination: {error}");
    let stage = InMemory::default();
    let mut done = translated(save, scanned, changes, Accepts::Fitting, &stage, observer)?;
    if save.outer().is_some() {
        let mut inner = Cursor::new(room_for(save.packed()));
        archive_copy(save, &stage, &done.changed, name, &mut inner, observer)
            .map_err(unwritable)?;
        let inner = Content::Bytes(inner.into_inner().into());
        let dropped = wrap(save, inner, out).map_err(unwritable)?;
        done.dropped.extend(dropped);
    } else {
        archive_copy(save, &stage, &done.changed, name, out, observer).map_err(unwritable)?;
    }
    Ok(done.copied(PathBuf::from(name), None, save, scanned))
}

/// The files of the save that differ with `changes`, by their paths in it.
/// Those say what was there before.
#[cfg(feature = "native")]
pub(super) fn in_memory(
    save: &Save,
    scanned: &Scanned,
    changes: Changes<'_>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let stage = InMemory::default();
    let observer = &crate::progress::Inventory;
    translated(save, scanned, changes, Accepts::Former, &stage, observer)?;
    Ok(std::mem::take(&mut *lock(&stage.0)))
}

/// What [`translated`] left in its stage.
struct Done<'c> {
    changed: HashSet<String>,
    /// The pack that was chosen for the save, which is no part of it.
    pack: Option<NewPack<'c>>,
    translated: usize,
    refused: Vec<RefusedRow>,
    dropped: BTreeSet<String>,
}

/// A resource pack that is to say the translation.
struct NewPack<'c> {
    zip: scan::Packed,
    size: u64,
    /// Its files that are new or have changed.
    files: BTreeMap<String, Cow<'c, [u8]>>,
}

impl NewPack<'_> {
    /// All of it, and the names of the files it can't keep.
    fn into_zip(self) -> io::Result<(Vec<u8>, Vec<String>)> {
        with_members(self.zip, self.size, self.files)
    }
}

impl Done<'_> {
    fn copied(
        mut self,
        path: PathBuf,
        pack: Option<PathBuf>,
        save: &Save,
        scanned: &Scanned,
    ) -> Copied {
        self.dropped.extend(save.unsafe_names.iter().cloned());
        Copied {
            path,
            pack,
            changed: self.changed.len(),
            translated: self.translated,
            refused: self.refused,
            left: scanned.plan.left.clone(),
            dropped: self.dropped.into_iter().collect(),
        }
    }
}

/// Put every file of the save that changes into `stage`.
fn translated<'c>(
    save: &Save,
    scanned: &Scanned,
    changes: Changes<'c>,
    accepts: Accepts,
    stage: &dyn Stage,
    observer: &impl Observer,
) -> Result<Done<'c>> {
    let rows: BTreeMap<&str, &FileOutput> = changes
        .files
        .iter()
        .filter(|file| plan::is_rows(&file.source_path))
        .map(|file| (file.source_path.as_str(), file))
        .collect();
    let translated = |path: &str, key: &str| rows.get(path)?.full.get(key).map(String::as_str);
    // A translation with no spelling in one place stays out of all of them,
    // which is only known once the place is written.
    let mut unwritable = HashSet::new();
    loop {
        let (answers, refused) = scanned.plan.answers(&translated, &unwritable, accepts);
        let mut written = rewrite(save, scanned, &answers, changes.tiles, stage, observer)?;
        let texts = texts(save, scanned, &answers, &mut written.refused)?;
        let before = unwritable.len();
        unwritable.extend(written.refused);
        if unwritable.len() > before {
            stage.clear()?;
            continue;
        }
        let mut named = PackFiles::new();
        rules::both_names(save, scanned, &answers, &mut named)?;
        let (resources, kept) = (&scanned.resources, changes.kept_fonts);
        let filled = Filled::of(save, resources, Some(&answers), changes.files, kept)?;
        let made = resource_pack(save, changes, (&named, &filled), texts)?;
        let (mut pack, lines) = made.unzip();
        if save.chosen_pack().is_none()
            && let Some(pack) = pack.take()
        {
            let path = own_pack(save);
            let zip = pack.into_zip();
            let (bytes, names) = zip.map_err(|error| format!("{path}: {error}"))?;
            let names = names.iter().map(|name| archive::member_path(path, name));
            written.dropped.extend(names);
            stage.store(path, bytes)?;
            written.changed.push(path.to_owned());
        }
        return Ok(Done {
            changed: written.changed.into_iter().collect(),
            pack,
            translated: scanned.plan.used(&translated, &refused) + lines.unwrap_or(0),
            refused,
            dropped: written.dropped,
        });
    }
}

struct Written {
    changed: Vec<String>,
    refused: Vec<Unit>,
    dropped: BTreeSet<String>,
}

/// Write every file with translated text or other cells into `stage`.
fn rewrite(
    save: &Save,
    scanned: &Scanned,
    answers: &Answers,
    tiles: &[MapTile],
    stage: &dyn Stage,
    observer: &impl Observer,
) -> Result<Written> {
    // A zipped data pack is one file with many documents. The world's resource
    // pack has more to be put into it.
    let own = scan::resources(save);
    let mut files: BTreeMap<usize, (Vec<&Touched>, Option<&MapTile>)> = BTreeMap::new();
    for touched in &scanned.touched {
        if own == Some(touched.document.file) {
            continue;
        }
        let (documents, _) = files.entry(touched.document.file).or_default();
        documents.push(touched);
    }
    let items = match tiles.is_empty() {
        true => BTreeMap::new(),
        false => pictures::files(save),
    };
    for tile in tiles {
        let file = items.get(&tile.map);
        let file = file.ok_or_else(|| pictures::missing(tile.map))?;
        files.entry(*file).or_default().1 = Some(tile);
    }
    let files: Vec<_> = files.into_iter().collect();
    let size = |index: usize| save.files[index].size;
    let sizes = files.iter().map(|(index, _)| size(*index));
    let tally = Tally::new(observer, CopyStep::Translate, sizes.sum());
    let refused = Mutex::new(Vec::new());
    let dropped = Mutex::new(BTreeSet::new());
    let changed: Vec<Vec<String>> = files
        .par_iter()
        .map_init(
            || save.reader(),
            |reader, (index, (touched, tile))| {
                let path = &save.files[*index].path;
                let bytes = reader.read(*index).map_err(unread(path))?;
                let painted = match tile {
                    Some(tile) => pictures::repainted(&bytes, tile, save.version)
                        .map_err(|error| format!("world-changed: {path}: {error}"))?,
                    None => None,
                };
                let mut refuse = |found: Found| lock(&refused).extend(found.refused);
                let world = (save, &scanned.resources);
                let kind = touched.first().map(|touched| touched.document.kind);
                let written = match (touched.as_slice(), kind) {
                    (documents @ [first, ..], _) if first.document.member.is_some() => {
                        pack(world, path, bytes, documents, answers, &mut refuse)?.map(
                            |(bytes, names)| {
                                lock(&dropped).extend(names);
                                vec![(path.clone(), bytes)]
                            },
                        )
                    }
                    ([region], Some(Kind::Region { at })) => {
                        region_file(world, reader, region, at, bytes, answers, &mut refuse)?
                    }
                    (documents, _) => {
                        // A map item can have both, a picture and the names
                        // of banners.
                        let bytes = painted.as_deref().unwrap_or(&bytes);
                        let named = match documents {
                            [first, ..] => {
                                document(world, path, bytes, first, answers, &mut refuse)?
                            }
                            [] => None,
                        };
                        let new = named.or(painted);
                        new.map(|bytes| vec![(path.clone(), bytes)])
                    }
                };
                let mut changed = Vec::new();
                for (path, bytes) in written.into_iter().flatten() {
                    stage.store(&path, bytes)?;
                    changed.push(path);
                }
                tally.add(size(*index));
                Ok::<_, String>(changed)
            },
        )
        .collect::<Result<_>>()?;
    Ok(Written {
        changed: changed.into_iter().flatten().collect(),
        refused: std::mem::take(&mut *lock(&refused)),
        dropped: std::mem::take(&mut *lock(&dropped)),
    })
}

/// The files of the resource pack with text in them that changes, by name.
fn texts(
    save: &Save,
    scanned: &Scanned,
    answers: &Answers,
    refused: &mut Vec<Unit>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let own = scan::resources(save);
    let mut texts = BTreeMap::new();
    for touched in &scanned.touched {
        let Some((index, name)) = &touched.document.member else {
            continue;
        };
        let members = &scanned.resources.texts;
        let member = members.iter().find(|member| member.index == *index);
        let Some(member) = member.filter(|_| own == Some(touched.document.file)) else {
            continue;
        };
        let mut refuse = |found: Found| refused.extend(found.refused);
        let world = (save, &scanned.resources);
        let new = document(world, name, &member.bytes, touched, answers, &mut refuse)?;
        texts.extend(new.map(|new| (name.clone(), new)));
    }
    Ok(texts)
}

/// A document's new NBT or text; `None` when nothing in it changed. When the
/// result outgrew its format, everything translated in it is refused.
pub(super) fn visit(
    piece: &Piece<'_>,
    bytes: &[u8],
    answers: &Answers,
    refuse: &mut dyn FnMut(Found),
) -> Result<Option<Vec<u8>>> {
    let (found, edits) = piece.visit(bytes, Some(answers))?;
    if edits.is_empty() {
        refuse(found);
        return Ok(None);
    }
    let text = !(is_nbt(piece.kind) || matches!(piece.kind, Kind::Region { .. }));
    let written = if text {
        let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        Ok(edits.write_text(source).map(String::into_bytes))
    } else {
        edits.write_nbt(bytes)
    };
    match written {
        Ok(new) => {
            refuse(found);
            Ok(new)
        }
        Err(_) => {
            refuse(Found {
                refused: found.sites.into_iter().map(|site| site.unit).collect(),
                ..Found::default()
            });
            Ok(None)
        }
    }
}

fn document(
    (save, resources): World<'_>,
    path: &str,
    bytes: &[u8],
    touched: &Touched,
    answers: &Answers,
    refuse: &mut dyn FnMut(Found),
) -> Result<Option<Vec<u8>>> {
    let piece = Piece {
        kind: touched.document.kind,
        path,
        version: save.version,
        id: touched.document.id(),
        resources,
        looks: Keeps::Nothing,
    };
    if !is_nbt(piece.kind) {
        return visit(&piece, bytes, answers, refuse);
    }
    let (header, nbt) = scan::unpack(bytes)?;
    let Some(new) = visit(&piece, &nbt, answers, refuse)? else {
        return Ok(None);
    };
    match header {
        Some(header) => structure::deflate(header, &new).map(Some),
        None => Ok(Some(new)),
    }
}

fn region_file(
    (save, resources): World<'_>,
    reader: &mut Reader<'_>,
    touched: &Touched,
    at: (i64, i64),
    mut bytes: Vec<u8>,
    answers: &Answers,
    refuse: &mut dyn FnMut(Found),
) -> Result<Option<Files>> {
    let path = &save.files[touched.document.file].path;
    let mut piece = Piece {
        kind: touched.document.kind,
        path,
        version: save.version,
        id: touched.document.id(),
        resources,
        looks: Keeps::Nothing,
    };
    let unreadable = |error: io::Error| format!("{path}: {error}");
    let mut files = Vec::new();
    let mut changed = false;
    let mut buffer = Vec::new();
    for slot in region::slots(&bytes) {
        if !touched.chunks.contains(&slot.index) {
            continue;
        }
        let record = slot
            .record(&bytes)
            .map_err(|_| format!("world-changed: {path}"))?;
        let (compression, external) = (record.compression, record.external);
        piece.id.chunk = slot.index;
        let name = external_file(save, path, at, slot.index);
        let new = if external {
            let data = name
                .and_then(|index| reader.read(index).ok())
                .ok_or_else(|| format!("world-changed: {path}"))?;
            let nbt = region::inflate(compression, &data, &mut buffer)
                .map_err(|_| format!("world-changed: {path}"))?;
            visit(&piece, nbt, answers, refuse)?
        } else {
            let nbt = record
                .nbt(&mut buffer)
                .map_err(|_| format!("world-changed: {path}"))?;
            visit(&piece, nbt, answers, refuse)?
        };
        let Some(new) = new else { continue };
        let data = region::deflate(compression, &new).map_err(unreadable)?;
        let beside = beside(path, &region::external_name(at, slot.index));
        if external {
            files.push((beside, data.into_owned()));
        } else {
            changed = true;
            if let Some(data) =
                region::replace(&mut bytes, slot, compression, data).map_err(unreadable)?
            {
                files.push((beside, data));
            }
        }
    }
    if changed {
        files.push((path.clone(), bytes));
    }
    Ok((!files.is_empty()).then_some(files))
}

/// A zipped data pack with its changed members in their places, and the
/// members it can't keep.
fn pack(
    world: World<'_>,
    path: &str,
    bytes: Vec<u8>,
    documents: &[&Touched],
    answers: &Answers,
    refuse: &mut dyn FnMut(Found),
) -> Result<Option<(Vec<u8>, Vec<String>)>> {
    let unreadable = |error: io::Error| format!("{path}: {error}");
    let size = bytes.len() as u64;
    let mut archive = scan::open_pack(bytes).map_err(unreadable)?;
    let mut members = BTreeMap::new();
    for touched in documents {
        let Some((index, name)) = &touched.document.member else {
            continue;
        };
        let (index, name) = (*index, name.as_str());
        let bytes = scan::read_member(&mut archive, index).map_err(unreadable)?;
        if let Some(new) = document(world, name, &bytes, touched, answers, refuse)? {
            members.insert(name.to_owned(), new.into());
        }
    }
    if members.is_empty() {
        return Ok(None);
    }
    let (bytes, dropped) = with_members(archive, size, members).map_err(unreadable)?;
    let dropped = dropped.iter().map(|name| archive::member_path(path, name));
    Ok(Some((bytes, dropped.collect())))
}

/// `pack`, a zip of `size` bytes, with `new` in place of its members of those
/// names or after them all, and the names of the members it can't keep.
fn with_members(
    mut pack: scan::Packed,
    size: u64,
    mut new: BTreeMap<String, Cow<'_, [u8]>>,
) -> io::Result<(Vec<u8>, Vec<String>)> {
    let mut dropped = Vec::new();
    let mut writer = if (0..pack.len()).all(|index| pack.by_index_raw(index).is_ok()) {
        let added: usize = new.values().map(|bytes| bytes.len()).sum();
        let mut writer = ZipWriter::new(Cursor::new(room_for(size + added as u64)));
        dropped = copy_members(&mut pack, &mut writer, &mut |_, name| {
            (name.to_owned(), new.remove(name).map(Content::Bytes))
        })?;
        writer
    } else {
        // The game does without a damaged member, but nothing can copy one. So
        // all of them stay where they are, and what is new goes behind them.
        let bytes = pack.into_inner().into_inner().into();
        let mut writer = ZipWriter::new_append(Cursor::new(bytes))?;
        for name in new.keys() {
            match writer.hide_file(name) {
                Ok(()) | Err(ZipError::FileNotFound) => {}
                Err(error) => return Err(error.into()),
            }
        }
        writer
    };
    for (name, bytes) in new {
        writer.start_file(&name, options_for(&name))?;
        writer.write_all(&bytes)?;
    }
    Ok((writer.finish()?.into_inner(), dropped))
}

enum Content<'c> {
    Bytes(Cow<'c, [u8]>),
    #[cfg(feature = "native")]
    File(PathBuf),
    /// A file of the save, by its index.
    Same(usize),
}

impl Content<'_> {
    fn size(&self, save: Option<&Save>) -> io::Result<u64> {
        Ok(match self {
            Content::Bytes(bytes) => bytes.len() as u64,
            #[cfg(feature = "native")]
            Content::File(path) => std::fs::metadata(path)?.len(),
            Content::Same(index) => {
                let file = save.and_then(|save| save.own_file(*index));
                file.map_or(0, |file| file.size)
            }
        })
    }
}

/// A member still to be compressed.
struct Fresh<'c> {
    name: String,
    content: Content<'c>,
    options: SimpleFileOptions,
}

enum Member<'c> {
    /// One of the source zip's, under a name of its own when it moves.
    Kept {
        index: usize,
        name: Option<String>,
        size: u64,
    },
    Fresh(Fresh<'c>),
}

impl Member<'_> {
    /// How much there is to copy or to compress.
    fn size(&self, save: &Save) -> io::Result<u64> {
        match self {
            Member::Kept { size, .. } => Ok(*size),
            Member::Fresh(fresh) => fresh.content.size(Some(save)),
        }
    }
}

/// Memory for a zip of `size` bytes and a little, if there is any: one that
/// has to grow takes the room of two or three.
fn room_for(size: u64) -> Vec<u8> {
    let mut room = Vec::new();
    if let Ok(size) = usize::try_from(size.saturating_add(size / 8 + 1024)) {
        let _ = room.try_reserve_exact(size);
    }
    room
}

/// What becomes of a member, by its number and its name: the name it gets,
/// and its new content.
type Change<'f, 'c> = dyn FnMut(usize, &str) -> (String, Option<Content<'c>>) + 'f;

/// Every member of `archive` as `change` has it, and the names of those no
/// copy should have: a zip can name a file anywhere on the disk. What is too
/// damaged to copy is an error, or one of those when it is not `needed`.
fn members<'c, R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    needed: bool,
    change: &mut Change<'_, 'c>,
) -> io::Result<(Vec<Member<'c>>, Vec<String>)> {
    let mut members = Vec::with_capacity(archive.len());
    let mut dropped = Vec::new();
    for index in 0..archive.len() {
        let damaged = !needed
            && matches!(
                archive.by_index_raw(index),
                Err(ZipError::InvalidArchive(_))
            );
        if damaged {
            let name = archive.file_names_raw().nth(index).unwrap_or_default();
            dropped.push(String::from_utf8_lossy(name).into_owned());
            continue;
        }
        let member = archive.by_index_raw(index)?;
        let old = match member.name() {
            Ok(name) if archive::is_safe_name(&name) => name.into_owned(),
            _ => {
                dropped.push(String::from_utf8_lossy(member.name_raw()).into_owned());
                continue;
            }
        };
        let (name, content) = change(index, &old);
        let Some(content) = content else {
            members.push(Member::Kept {
                index,
                name: (name != old).then_some(name),
                size: member.compressed_size(),
            });
            continue;
        };
        let method = match member.compression() {
            CompressionMethod::Stored => CompressionMethod::Stored,
            _ => CompressionMethod::Deflated,
        };
        let mut options = SimpleFileOptions::default().compression_method(method);
        if let Some(modified) = member.last_modified() {
            options = options.last_modified_time(modified);
        }
        if let Some(mode) = member.unix_mode() {
            options = options.unix_permissions(mode);
        }
        members.push(Member::Fresh(Fresh {
            name,
            content,
            options,
        }));
    }
    Ok((members, dropped))
}

/// Copy a zip, its members' bytes, times and order kept but for what
/// `change` changes. The answer is what has no place in the copy.
fn copy_members<R: Read + Seek, W: Write + Seek>(
    archive: &mut zip::ZipArchive<R>,
    writer: &mut ZipWriter<W>,
    change: &mut Change<'_, '_>,
) -> io::Result<Vec<String>> {
    let (members, dropped) = members(archive, false, change)?;
    for member in members {
        match member {
            Member::Kept { index, name, .. } => keep(archive, writer, index, name)?,
            Member::Fresh(fresh) => fresh.write(writer, None)?,
        }
    }
    Ok(dropped)
}

/// The zip that was chosen, with `inner` in place of the save's own in it. The
/// answer is what of it has no place in the copy.
fn wrap(save: &Save, inner: Content<'_>, out: impl Write + Seek) -> io::Result<Vec<String>> {
    let Some((outer, member)) = save.outer() else {
        return Ok(Vec::new());
    };
    let mut inner = Some(inner);
    let mut writer = ZipWriter::new(out);
    let dropped = copy_members(&mut outer.archive()?, &mut writer, &mut |index, name| {
        let content = inner.take_if(|_| index == member);
        (name.to_owned(), content)
    })?;
    writer.finish()?.flush()?;
    Ok(dropped)
}

fn keep<R: Read + Seek, W: Write + Seek>(
    archive: &mut zip::ZipArchive<R>,
    writer: &mut ZipWriter<W>,
    index: usize,
    name: Option<String>,
) -> io::Result<()> {
    let member = archive.by_index_raw(index)?;
    match name {
        Some(name) => writer.raw_copy_file_rename(member, name)?,
        None => writer.raw_copy_file(member)?,
    }
    Ok(())
}

impl Fresh<'_> {
    fn write<W: Write + Seek>(
        self,
        writer: &mut ZipWriter<W>,
        reader: Option<&mut Reader<'_>>,
    ) -> io::Result<()> {
        let size = self
            .content
            .size(reader.as_ref().map(|reader| reader.save()))?;
        let options = self.options.large_file(size >= u64::from(u32::MAX));
        writer.start_file(&self.name, options)?;
        match (self.content, reader) {
            // Bytes are compressed by the pieces they come in: with a file's,
            // a copy is the same wherever it is made.
            (Content::Bytes(bytes), _) => bytes
                .chunks(FILE_PIECE)
                .try_for_each(|piece| writer.write_all(piece)),
            #[cfg(feature = "native")]
            (Content::File(path), _) => io::copy(&mut std::fs::File::open(path)?, writer).map(drop),
            (Content::Same(index), Some(reader)) => reader.copy(index, writer),
            (Content::Same(_), None) => Err(io::Error::other("a file of no save")),
        }
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", self.name)))
    }
}

/// Where the save's resource pack is, or where its version looks for one.
fn own_pack(save: &Save) -> &str {
    match scan::resources(save) {
        Some(index) => &save.files[index].path,
        None => scan::resources_path(save.version),
    }
}

/// The world's resource pack with the target language's files in it, next to
/// everything it had, and `texts` and its files of `changes` and `named` in
/// place of its own. What a pack beside the map has goes into it too, or into
/// a new one: the game puts the world's above all others. With it comes how
/// many lines of the language files are translated in it.
fn resource_pack<'c>(
    save: &Save,
    changes: Changes<'c>,
    (named, filled): (&PackFiles, &Filled),
    texts: BTreeMap<String, Vec<u8>>,
) -> Result<Option<(NewPack<'c>, usize)>> {
    let Changes { files, locales, .. } = changes;
    let drawn: Vec<_> = borrowed(changes.packs).collect();
    let mut packs: Vec<(&str, Cow<'c, [u8]>)> = drawn;
    let made = named.iter();
    packs.extend(made.map(|(file, bytes)| (file.as_str(), Cow::Owned(bytes.clone()))));
    let (source, target) = locales;
    let mut shown = Shown::default();
    let mut added = Vec::new();
    for (path, mut pack) in save.beside() {
        added.extend(shown.add(save, (&path, &mut pack), files, locales, filled));
        shown.put(save, (&path, &mut pack), &packs);
    }

    let (own, path) = (scan::resources(save), own_pack(save));
    let unreadable = |error: io::Error| format!("{path}: {error}");
    let outputs: Vec<(&FileOutput, &str)> = files
        .iter()
        .filter(|file| !file.fresh.is_empty())
        .filter_map(|file| {
            let (archive, member) = archive::split_member(&file.source_path)?;
            (archive == path).then_some((file, member))
        })
        .collect();
    let texts = texts.into_iter().map(|(name, text)| (name, text.into()));
    let mut contents: BTreeMap<String, Cow<'c, [u8]>> = texts.collect();
    contents.extend(packs.into_iter().filter_map(|(file, bytes)| {
        let (archive, member) = archive::split_member(file)?;
        (archive == path).then(|| (member.to_owned(), bytes))
    }));
    let same = outputs.is_empty() && contents.is_empty() && filled.is_empty();
    let bytes = match own {
        Some(_) if same && shown.is_empty() => return Ok(None),
        Some(index) => save.reader().read(index).map_err(unreadable)?,
        None if shown.is_empty() => return Ok(None),
        None => archive::write_zip(&[NewMember {
            name: "pack.mcmeta",
            data: &lines::about(save, target),
            deflate: true,
        }])
        .map_err(unreadable)?,
    };
    let size = bytes.len() as u64;
    // The game goes on without a pack it can't open.
    let Ok(mut pack) = scan::open_pack(bytes) else {
        return Ok(None);
    };
    shown.go_below(&mut pack, lines::format_of(save));
    let is_new = |file: &FileOutput, key: &str| file.source.get(key) != file.fresh.get(key);
    let new = added.iter().flat_map(|(name, file)| {
        let keys = file.fresh.keys();
        keys.filter(|key| is_new(file, key) && shown.has(name, key))
    });
    let mut count = new.count();
    let Shown {
        mut lines,
        fonts,
        files: theirs,
    } = shown;
    // What the world's pack has itself hides theirs.
    let fonts = fonts.into_iter();
    let fonts = fonts.map(|(name, font)| (name, font.into_bytes().into()));
    let theirs = theirs.into_iter().chain(fonts);
    let theirs = theirs.filter(|(name, _)| pack.index_for_name(name).is_none());
    contents.extend(theirs);
    let fonts: Vec<(usize, String)> = (0..pack.len())
        .filter_map(|index| {
            let name = pack.name_for_index(index)?.ok()?;
            is_own_font(&name).then(|| (index, name.into_owned()))
        })
        .collect();
    // A font or a language file nobody can read is one the game does without.
    for (index, name) in fonts {
        let font = match contents.get(&name) {
            Some(new) => Some(new.to_vec()),
            None => scan::read_member(&mut pack, index).ok(),
        };
        let font = font.and_then(|font| String::from_utf8(font).ok());
        let new = font.and_then(|font| filled.font(&name, &font, save.version));
        contents.extend(new.map(|new| (name, new.into_bytes().into())));
    }
    let mut text = |name: &str| {
        let index = pack.index_for_name(name)?;
        let bytes = scan::read_member(&mut pack, index).ok()?;
        Some(crate::text::decode(&bytes))
    };
    for (file, member) in outputs {
        let name = replace_locale_in_path(member, source, target, true);
        let (original, lines) = lines.entry(name).or_default();
        *original = text(member).ok_or_else(|| format!("world-changed: {member}"))?;
        let new = file.full.iter();
        lines.extend(new.map(|(key, text)| (key.clone(), text.clone())));
        count += file.fresh.keys().filter(|key| is_new(file, key)).count();
    }
    for (name, (original, lines)) in lines {
        if lines.is_empty() {
            continue;
        }
        let written = lines::written(&name, &original, &lines, text(&name).as_deref())
            .ok_or_else(|| format!("{name}: not a language file"))?;
        contents.insert(name, written.into_bytes().into());
    }
    let new = NewPack {
        zip: pack,
        size,
        files: contents,
    };
    Ok((!new.files.is_empty()).then_some((new, count)))
}

/// The letters of everything that is translated and written, not painted.
pub(super) fn letters<'f>(files: impl Iterator<Item = &'f FileOutput>) -> HashSet<char> {
    let written = |file: &&FileOutput| !is_picture(&file.source_path);
    let new = files.filter(written).flat_map(|file| {
        let new = file.full.iter();
        new.filter(|(key, text)| file.source.get(*key) != Some(text))
    });
    let letters = new.flat_map(|(_, text)| text.chars());
    letters.filter(|c| c.is_alphanumeric()).collect()
}

/// The copy as a zip: the save's own members with the changed ones in place,
/// or the world folder packed. The world in it is the folder `folder`.
fn archive_copy(
    save: &Save,
    stage: &dyn Stage,
    changed: &HashSet<String>,
    folder: &str,
    out: impl Write + Seek,
    observer: &impl Observer,
) -> io::Result<()> {
    let mut archive = None;
    let mut written = HashSet::new();
    let mut all = Vec::new();
    let prefix = match save.zip() {
        Some((zip, prefix)) => {
            // Only the save's own folder is renamed, not what holds it.
            let above = prefix
                .trim_end_matches('/')
                .rfind('/')
                .map_or("", |at| &prefix[..=at]);
            let new = if prefix.is_empty() {
                String::new()
            } else {
                format!("{above}{folder}/")
            };
            (all, _) = members(archive.insert(zip.archive()?), true, &mut |_, name| {
                let Some(inside) = name.strip_prefix(prefix) else {
                    return (name.to_owned(), None);
                };
                let content = changed.contains(inside).then(|| {
                    written.insert(inside.to_owned());
                    stage.content(inside)
                });
                (format!("{new}{inside}"), content)
            })?;
            new
        }
        None => format!("{folder}/"),
    };
    let mut writer = ZipWriter::new(out);
    if save.zip().is_none() {
        for folder in save.directories() {
            let name = format!("{prefix}{}/", folder.to_string_lossy().replace('\\', "/"));
            writer.add_directory(name, SimpleFileOptions::default())?;
        }
        all.extend(save.own_files().map(|(index, file)| {
            let content = if changed.contains(&file.path) {
                written.insert(file.path.clone());
                stage.content(&file.path)
            } else {
                Content::Same(index)
            };
            Member::Fresh(Fresh {
                name: format!("{prefix}{}", file.path),
                content,
                options: options_for(&file.path),
            })
        }));
    }
    // Chunks that no longer fit their region file.
    let mut added: Vec<&String> = changed
        .iter()
        .filter(|path| !written.contains(*path))
        .collect();
    added.sort_unstable();
    all.extend(added.into_iter().map(|path| {
        Member::Fresh(Fresh {
            name: format!("{prefix}{path}"),
            content: stage.content(path),
            options: options_for(path),
        })
    }));

    let sizes = all.iter().map(|member| member.size(save));
    let sizes: Vec<u64> = sizes.collect::<io::Result<_>>()?;
    let tally = Tally::new(observer, CopyStep::Write, sizes.iter().sum());
    let mut sizes = sizes.into_iter();
    // Compressed on every core, a few files at a time, and written in order;
    // what is too large to hold goes in as it is read.
    let mut reader = save.reader();
    let mut all = all.into_iter().peekable();
    while all.peek().is_some() {
        let packed: Vec<Packed> = all
            .by_ref()
            .take(2 * current_num_threads())
            .collect::<Vec<_>>()
            .into_par_iter()
            .map_init(
                || save.reader(),
                |reader, member| match member {
                    Member::Kept { index, name, .. } => Ok(Packed::Kept(index, name)),
                    Member::Fresh(fresh) => {
                        let size = fresh.content.size(Some(save))?;
                        if size > LARGE {
                            return Ok(Packed::Large(fresh));
                        }
                        let mut zip = ZipWriter::new(Cursor::new(room_for(size)));
                        fresh.write(&mut zip, Some(reader))?;
                        Ok(Packed::Zipped(zip.finish()?.into_inner()))
                    }
                },
            )
            .collect::<io::Result<_>>()?;
        for (member, size) in packed.into_iter().zip(&mut sizes) {
            match (member, &mut archive) {
                (Packed::Kept(index, name), Some(archive)) => {
                    keep(archive, &mut writer, index, name)?;
                }
                (Packed::Kept(..), None) => {}
                (Packed::Large(fresh), _) => fresh.write(&mut writer, Some(&mut reader))?,
                (Packed::Zipped(bytes), _) => {
                    let mut one = zip::ZipArchive::new(Cursor::new(bytes))?;
                    keep(&mut one, &mut writer, 0, None)?;
                }
            }
            tally.add(size);
        }
    }
    writer.finish()?.flush()
}

enum Packed<'c> {
    Kept(usize, Option<String>),
    /// A zip of the one member.
    Zipped(Vec<u8>),
    Large(Fresh<'c>),
}

/// How a member is stored that no zip had before. Chunks are compressed
/// already, but not the space a region file keeps around them.
fn options_for(path: &str) -> SimpleFileOptions {
    let packed = [".mcc", ".zip", ".dat", ".nbt", ".png", ".ogg"]
        .iter()
        .any(|ext| path.ends_with(ext));
    SimpleFileOptions::default().compression_method(if packed {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    })
}
