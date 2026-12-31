//! A version of a pack as its maker put it together: what it runs on and
//! which files it puts into the game folder, wherever it comes from.

pub(crate) mod curseforge;
pub(crate) mod mrpack;
pub(crate) mod prism;

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::archive::{Member, Zip};
use crate::catalog::{Blocked, file_at, numbered, page_of};
use crate::download::{Checksum, Fetch, unless_cancelled, up_front, worker};
use crate::error::Error;
use crate::files;
use crate::instance::Source;
use crate::setup::Version;
use crate::sites::Site;
use crate::slow::watched;
use crate::{CancellationToken, Launcher};

pub(crate) type Pieces = BTreeMap<String, Piece>;

pub(crate) use curseforge::loader as loader_of;

/// Everything there is to know before any of its files is here.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub source: Source,
    pub version: Version,
    pub advised_memory_mb: Option<u32>,
    /// More arguments for Java that its maker gives it.
    pub java_args: Vec<String>,
    /// By their way from the game folder on.
    pub(crate) pieces: Pieces,
    /// The file it came in, by its SHA-1 in the store.
    pub(crate) archive: Option<String>,
    /// What only its number is known of.
    #[serde(skip)]
    pub(crate) numbers: Vec<Number>,
}

/// A file of a pack, or one the person added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Piece {
    pub sha1: String,
    pub size: u64,
    /// What it has to add up to instead, where nobody says its SHA-1: that one
    /// only stands for its number then. Empty when nobody says anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
    /// Where it can be had, the best first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub urls: Vec<String>,
    /// What it is called in the pack's own file, when it is from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Item>,
    /// Where a person can get it if nobody gives it to us.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Its maker leaves it to the person: it is there and switched off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_off: bool,
}

/// What a site calls a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct Item {
    pub site: Site,
    pub project: String,
    /// The site's id for the version or the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// A file of CurseForge's, which has to be asked what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Number {
    pub project: u32,
    pub file: u32,
    pub is_off: bool,
}

/// What a file on the computer says about a pack, before its files are looked
/// into.
pub(crate) struct Told {
    pub name: String,
    pub version_name: String,
    pub site: Site,
    pub version: Version,
    pub advised_memory_mb: Option<u32>,
    pub java_args: Vec<String>,
    pub pieces: Pieces,
    /// Folders in the archive that go over the game folder, one after the
    /// other.
    pub folders: Vec<String>,
    pub numbers: Vec<Number>,
}

/// The reading of a pack's file, which ends early when it is cancelled.
#[derive(Default)]
struct Reading {
    cancel: CancellationToken,
    step: AtomicU8,
    read: AtomicU32,
    of: AtomicU32,
}

impl Reading {
    /// It has a thread, and then the file.
    const BEGUN: u8 = 1;
    const OPEN: u8 = 2;

    fn is_at(&self, step: u8) {
        self.step.store(step, Relaxed);
    }

    fn open(&self, path: &Path) -> Result<Zip, Error> {
        let zip = Zip::open(path)?;
        self.is_at(Self::OPEN);
        Ok(zip)
    }

    fn unless_cancelled(&self) -> Result<(), Error> {
        match self.cancel.is_cancelled() {
            true => Err(Error::Cancelled),
            false => Ok(()),
        }
    }
}

impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [read, of] = [&self.read, &self.of].map(|count| count.load(Relaxed));
        match (self.step.load(Relaxed), of) {
            (0, _) => f.write_str("a pack waits for a thread to be read on"),
            (Self::BEGUN, _) => f.write_str("a pack's file is being opened"),
            (_, 0) => f.write_str("the list in a pack's file is read"),
            _ => write!(f, "{read} of {of} files in a pack are read"),
        }
    }
}

/// Reads a pack's file on another thread. When that hangs, as it can when
/// something else looks through a file that has just come, whoever waits can
/// still leave.
async fn reads<T: Send + 'static>(
    cancel: &CancellationToken,
    work: impl FnOnce(&Reading) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let reading = Arc::new(Reading {
        cancel: cancel.clone(),
        ..Reading::default()
    });
    let at = reading.clone();
    let work = worker(move || {
        reading.is_at(Reading::BEGUN);
        work(&reading)
    });
    watched(|| at.to_string(), unless_cancelled(cancel, work)).await
}

impl Launcher {
    /// Reads a pack out of a file: a `.mrpack`, a ZIP of CurseForge's, or one
    /// of Prism's or MultiMC's. moru keeps a copy, so the file may go.
    pub async fn open_file(&self, path: &Path, cancel: &CancellationToken) -> Result<Pack, Error> {
        let _hold = self.0.store.hold()?;
        let (store, from) = (self.0.store.clone(), files::absolute(path)?);
        let hosts = self.0.sites.pack_hosts.clone();
        let mut pack = reads(cancel, move |reading| {
            // Looked into first: whatever somebody drops here would be copied.
            let mut zip = reading.open(&from)?;
            let told = tell(&mut zip, &hosts)?;
            let sha1 = sha1_of(&from)?;
            let kept = store.file(&sha1);
            if !kept.is_file() {
                let part = files::part(&kept);
                files::copy(&from, &part)?;
                files::rename(&part, &kept).map_err(|error| Error::file(&kept, error))?;
            }
            told.into_pack(&zip, sha1, reading)
        })
        .await?;
        if !pack.numbers.is_empty() {
            self.ask_for_numbers(&mut pack, cancel).await?;
        }
        Ok(pack)
    }

    /// Reads a pack out of its file in the store.
    pub(crate) async fn open_kept(
        &self,
        sha1: &str,
        cancel: &CancellationToken,
    ) -> Result<Pack, Error> {
        let (path, sha1) = (self.0.store.file(sha1), sha1.to_owned());
        let hosts = self.0.sites.pack_hosts.clone();
        reads(cancel, move |reading| {
            let mut zip = reading.open(&path)?;
            tell(&mut zip, &hosts)?.into_pack(&zip, sha1, reading)
        })
        .await
    }
}

fn tell(zip: &mut Zip, hosts: &[String]) -> Result<Told, Error> {
    let members = zip.members()?;
    if let Some(index) = zip.read(mrpack::INDEX)? {
        return mrpack::read(&index, hosts);
    }
    if let Some(manifest) = zip.read(curseforge::MANIFEST)?
        && let Some(told) = curseforge::read(&manifest)?
    {
        return Ok(told);
    }
    if let Some(told) = prism::read(zip, &members)? {
        return Ok(told);
    }
    Err(zip.no_pack())
}

impl Told {
    /// Adds what the archive brings along.
    fn into_pack(self, zip: &Zip, sha1: String, reading: &Reading) -> Result<Pack, Error> {
        let mut pieces = self.pieces;
        let members = zip.members()?;
        for folder in &self.folders {
            let brought: Vec<(String, Member)> = members
                .iter()
                .filter_map(|member| {
                    let name = member.name.strip_prefix(folder.as_str())?;
                    (!name.is_empty()).then(|| (name.to_owned(), member.clone()))
                })
                .collect();
            reading.of.fetch_add(brought.len() as u32, Relaxed);
            let read = |zip: &mut Zip, (name, member): (String, Member)| {
                reading.unless_cancelled()?;
                let mut sum = Sum(Sha1::new());
                let size = zip.copy(member.index, &mut sum)?;
                reading.read.fetch_add(1, Relaxed);
                let (name, is_off) = switched(name);
                let piece = Piece {
                    sha1: sum.hex(),
                    size,
                    member: Some(member.name),
                    is_off,
                    ..Piece::default()
                };
                Ok((name, piece))
            };
            let brought: Result<Vec<(String, Piece)>, Error> = up_front(|| {
                let brought = brought.into_par_iter();
                brought.map_with(zip.clone(), read).collect()
            });
            pieces.extend(brought?);
        }
        Ok(Pack {
            source: Source {
                site: self.site,
                project: None,
                version: None,
                name: self.name,
                version_name: self.version_name,
            },
            version: self.version,
            advised_memory_mb: self.advised_memory_mb,
            java_args: self.java_args,
            pieces,
            archive: Some(sha1),
            numbers: self.numbers,
        })
    }
}

impl Pack {
    /// All it puts into the game folder, in bytes.
    pub fn bytes(&self) -> u64 {
        self.pieces.values().map(|piece| piece.size).sum()
    }

    /// How many of its files are mods.
    pub fn mods(&self) -> usize {
        self.pieces.keys().filter(|name| is_mod(name)).count()
    }

    /// What of it has to be downloaded. The archive's files are here already.
    pub(crate) fn fetches(&self, launcher: &Launcher) -> Result<Vec<Fetch>, Error> {
        let mut all = BTreeMap::new();
        for (name, piece) in &self.pieces {
            if piece.member.is_none() {
                all.insert(&piece.sha1, piece.fetch(name, launcher)?);
            }
        }
        Ok(all.into_values().collect())
    }
}

/// What a file has to add up to, all of it.
pub(crate) fn sums(
    name: &str,
    sha1: &str,
    sha512: &Option<String>,
    other: &Option<String>,
) -> Result<Vec<Checksum>, Error> {
    let all = match other {
        Some(other) if other.is_empty() => return Ok(Vec::new()),
        Some(other) => vec![other.as_str()],
        None => std::iter::once(sha1).chain(sha512.as_deref()).collect(),
    };
    let sums = all.into_iter().map(Checksum::parse);
    let sums: Option<Vec<_>> = sums.collect();
    sums.ok_or_else(|| Error::unreadable(name, "a bad checksum"))
}

impl Launcher {
    /// Where the file at `path` in a pack may be asked for, the best first.
    /// CurseForge wants a key with each of its own, so without one it is left
    /// alone. Who gives no address for it may still give it by its number.
    pub(crate) fn addresses(&self, path: &str, piece: &Piece) -> Vec<String> {
        // Nobody could say whether it is the right one.
        if piece.other.as_deref() == Some("") {
            return Vec::new();
        }
        let files = &self.0.sites.curseforge_files;
        let has_files = self.0.downloads.has_files();
        let open = piece.urls.iter().filter_map(|url| {
            let Some(file) = file_at(url, files) else {
                return Some(url.clone());
            };
            has_files.then(|| format!("{files}/{file}"))
        });
        let item = piece
            .curseforge()
            .filter(|_| piece.urls.is_empty() && has_files);
        let number = item.and_then(|item| item.version.as_ref()?.parse().ok());
        let by_number = number.map(|number| numbered(files, number, file_of(path)));
        open.chain(by_number).collect()
    }

    /// Whether CurseForge is asked for it.
    pub(crate) fn is_from_curseforge(&self, path: &str, piece: &Piece) -> bool {
        let files = &self.0.sites.curseforge_files;
        let is_its = |url: &String| file_at(url, files).is_some();
        piece.member.is_none() && self.addresses(path, piece).iter().any(is_its)
    }

    /// Whether there is any way to it, be it by a person.
    pub(crate) fn can_get(&self, path: &str, piece: &Piece) -> bool {
        let is_known = !piece.sha1.is_empty();
        let has_way = || !self.addresses(path, piece).is_empty() || piece.page().is_some();
        piece.member.is_some() || is_known && has_way()
    }
}

/// What a file is called, on or off.
fn file_of(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(OFF).unwrap_or(file)
}

impl Piece {
    /// What it is at CurseForge.
    fn curseforge(&self) -> Option<&Item> {
        let item = self.item.as_ref();
        item.filter(|item| item.site == Site::CurseForge)
    }

    /// Its page, or that of its project.
    fn page(&self) -> Option<String> {
        let of = || Some(page_of(&self.curseforge()?.project));
        self.page.clone().or_else(of)
    }

    /// The same as a file that somebody has to get.
    pub(crate) fn blocked(&self, path: &str) -> Blocked {
        Blocked {
            name: file_of(path).to_owned(),
            bytes: self.size,
            page: self.page().unwrap_or_default(),
            sha1: self.sha1.clone(),
            other: self.other.clone(),
            is_mod: is_mod(path),
        }
    }

    pub(crate) fn fetch(&self, name: &str, launcher: &Launcher) -> Result<Fetch, Error> {
        Ok(Fetch {
            urls: launcher.addresses(name, self),
            path: launcher.store().file(&self.sha1),
            size: Some(self.size),
            checksums: sums(name, &self.sha1, &self.sha512, &self.other)?,
            packed: None,
            executable: false,
            called: Some(name.into()),
            is_counted: is_mod(name),
            is_listed: false,
        })
    }
}

/// Adds up what is written to it.
struct Sum(Sha1);

impl Write for Sum {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Sum {
    fn hex(self) -> String {
        Checksum::Sha1(self.0.finalize().into()).to_string()
    }
}

pub(crate) fn sha1_of(path: &Path) -> Result<String, Error> {
    let failed = |error| Error::file(path, error);
    let mut file = std::fs::File::open(path).map_err(failed)?;
    let (mut sum, mut buffer) = (Sha1::new(), vec![0; 256 * 1024]);
    loop {
        match io::Read::read(&mut file, &mut buffer) {
            Ok(0) => return Ok(Checksum::Sha1(sum.finalize().into()).to_string()),
            Ok(read) => sum.update(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(failed(error)),
        }
    }
}

/// The words a name begins with, before its version: what stays when a pack
/// has a newer one.
pub(crate) fn stem(name: &str) -> String {
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    let name = name.to_lowercase();
    let words = name.split(|letter: char| !letter.is_alphanumeric());
    let mut words = words.filter(|word| !word.is_empty());
    let mut stem = words.next().unwrap_or_default().to_owned();
    let is_version = |word: &str| {
        let number = word.trim_start_matches(['v', 'r']);
        number.starts_with(|letter: char| letter.is_ascii_digit())
    };
    stem.extend(words.take_while(|word| !is_version(word)));
    stem
}

/// What a switched-off file has at its end.
pub(crate) const OFF: &str = ".disabled";

/// The name of a mod without the mark, and whether it had it.
pub(crate) fn switched(name: String) -> (String, bool) {
    match name.strip_suffix(OFF) {
        Some(plain) if is_mod(plain) => (plain.to_owned(), true),
        _ => (name, false),
    }
}

/// A jar in the folder of mods, switched on or off. Until 1.12 there is a
/// folder for a version of the game in it, `mods/1.12.2/`.
pub(crate) fn is_mod(name: &str) -> bool {
    let name = name.strip_suffix(OFF).unwrap_or(name);
    let Some(name) = name.strip_prefix("mods/") else {
        return false;
    };
    let is_there = match name.split_once('/') {
        Some((folder, name)) => folder.starts_with("1.") && !name.contains('/'),
        None => true,
    };
    let kind = name.rsplit_once('.').map(|(_, kind)| kind);
    is_there && kind.is_some_and(|kind| kind.eq_ignore_ascii_case("jar"))
}

/// The number of a loader without what some put around it: the game's version
/// before it or behind it.
pub(crate) fn loader_number(version: &str, game: &str) -> String {
    let plain = version
        .strip_prefix(game)
        .and_then(|rest| rest.strip_prefix('-'))
        .unwrap_or(version);
    let plain = plain
        .strip_suffix(game)
        .and_then(|rest| rest.strip_suffix('-'))
        .unwrap_or(plain);
    plain.to_owned()
}

impl Zip {
    fn no_pack(&self) -> Error {
        self.unreadable("it is not a pack that moru knows")
    }
}

#[cfg(test)]
mod tests;
