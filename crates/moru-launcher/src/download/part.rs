//! A file on its way: what is kept of it, and how it gets its name.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lzma_rust2::LzmaReader;

use super::checksum::{Checksum, Sum, is_right};
use super::{Fetch, Source, worker};
use crate::error::Error;
use crate::files;

const BUFFER: usize = 256 * 1024;
/// Mojang packs with a dictionary of 8 MB.
const LZMA_MEMORY_KB: u32 = 128 * 1024;

/// Where the bytes of a large file gather.
pub(super) fn beside(path: &Path, packed: bool) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(if packed { ".lzma.part" } else { ".part" });
    name.into()
}

pub(super) enum Opened {
    Mine(Box<Part>),
    /// Another download writes it.
    Held,
    /// Another download has just finished it.
    Done,
}

pub(super) struct Part {
    path: PathBuf,
    out: Arc<File>,
    /// What has come and is not in the file yet.
    waits: Vec<u8>,
    sum: Sum,
    /// The sum of nothing.
    empty: Sum,
    pub(super) have: u64,
    /// How long the site says it is, for want of a list that does.
    pub(super) promised: Option<u64>,
}

/// Whatever stops a download, what has come of it stays.
impl Drop for Part {
    fn drop(&mut self) {
        let _ = (&*self.out).write_all(&self.waits);
    }
}

impl Part {
    /// Opens it for this download alone and adds up what an earlier one left.
    pub(super) fn open(file: &Fetch, packed: bool) -> Result<Opened, Error> {
        let path = beside(&file.path, packed);
        let failed = |error| Error::file(&path, error);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
        }
        let mut out = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(failed)?;
        match out.try_lock() {
            Err(TryLockError::WouldBlock) => return Ok(Opened::Held),
            // Some network drives know no locks; two installs at once are rare.
            Ok(()) | Err(TryLockError::Error(_)) => {}
        }
        // Whoever held it renamed it before letting go: what is open here may
        // already be the finished file. Windows lets nobody else read that
        // while it is locked here, so it is looked at once more.
        if !path.exists() {
            return Ok(Opened::Held);
        }
        if is_right(&file.path, file.size, &file.checksums) {
            let _ = fs::remove_file(&path);
            return Ok(Opened::Done);
        }
        let (size, checksums) = match &file.packed {
            Some(packing) if packed => {
                (Some(packing.size), std::slice::from_ref(&packing.checksum))
            }
            _ => (file.size, file.checksums.as_slice()),
        };
        let empty = Sum::for_these(checksums);
        let mut sum = empty.clone();
        let mut have = out.metadata().map_err(failed)?.len();
        if size.is_some_and(|size| have > size) {
            out.set_len(0).map_err(failed)?;
            have = 0;
        } else {
            sum.read(&mut out).map_err(failed)?;
        }
        Ok(Opened::Mine(Box::new(Self {
            path,
            out: Arc::new(out),
            waits: Vec::with_capacity(BUFFER),
            sum,
            empty,
            have,
            promised: None,
        })))
    }

    pub(super) async fn write(&mut self, piece: &[u8]) -> Result<(), Error> {
        self.sum.update(piece);
        self.have += piece.len() as u64;
        self.waits.extend_from_slice(piece);
        if self.waits.len() < BUFFER {
            return Ok(());
        }
        self.put_down().await
    }

    async fn put_down(&mut self) -> Result<(), Error> {
        let (out, mut waits) = (self.out.clone(), std::mem::take(&mut self.waits));
        let written = worker(move || {
            (&*out).write_all(&waits)?;
            waits.clear();
            Ok(waits)
        });
        self.waits = written
            .await
            .map_err(|error| Error::file(&self.path, error))?;
        Ok(())
    }

    pub(super) async fn restart(&mut self) -> Result<(), Error> {
        self.waits.clear();
        let out = self.out.clone();
        let emptied = worker(move || {
            out.set_len(0)?;
            (&*out).rewind()
        });
        emptied
            .await
            .map_err(|error| Error::file(&self.path, error))?;
        self.sum = self.empty.clone();
        self.have = 0;
        self.promised = None;
        Ok(())
    }

    pub(super) fn is_whole(&self, size: Option<u64>, checksums: &[Checksum]) -> bool {
        let size = size.or(self.promised);
        // Half a file that nobody describes looks like a whole one.
        let is_known = size.is_some() || !checksums.is_empty();
        let is_long_enough = self.have > 0 && size.is_none_or(|size| size == self.have);
        is_known && is_long_enough && self.sum.clone().is(checksums)
    }

    /// Gives the file its name.
    pub(super) async fn finish(
        mut self,
        file: Arc<Fetch>,
        source: Source<'_>,
    ) -> Result<(), Error> {
        self.put_down().await?;
        // It stays open and held until it has its name.
        let held = self.out.clone();
        let part = self.path.clone();
        if !source.packed {
            return worker(move || {
                name(&part, &file)?;
                drop(held);
                Ok(())
            })
            .await;
        }
        let right = worker(move || {
            let raw = beside(&file.path, false);
            let right = unpack_file(&held, &raw, &file)?;
            if right {
                name(&raw, &file)?;
            } else {
                let _ = fs::remove_file(&raw);
            }
            drop(held);
            let _ = fs::remove_file(&part);
            Ok(right)
        })
        .await?;
        if right {
            Ok(())
        } else {
            Err(Error::WrongFile {
                url: super::shown(source.url),
            })
        }
    }
}

/// Unpacks, checks and writes a file that came whole into memory; false when
/// it is not the promised one.
pub(super) fn keep(body: Vec<u8>, file: &Fetch, packed: bool) -> Result<bool, Error> {
    let body = if packed {
        let mut raw = Vec::new();
        match unpack(&body[..], file.size, &mut raw) {
            Ok(()) => raw,
            Err(_) => return Ok(false),
        }
    } else {
        body
    };
    let mut sum = Sum::for_these(&file.checksums);
    sum.update(&body);
    if file.size.is_some_and(|size| size != body.len() as u64) || !sum.is(&file.checksums) {
        return Ok(false);
    }
    let part = files::part(&file.path);
    if let Some(folder) = file.path.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    let written = fs::write(&part, body).map_err(|error| Error::file(&part, error));
    let named = written.and_then(|()| name(&part, file));
    if named.is_err() {
        let _ = fs::remove_file(&part);
    }
    named.map(|()| true)
}

fn name(part: &Path, file: &Fetch) -> Result<(), Error> {
    #[cfg(unix)]
    if file.executable {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(part, fs::Permissions::from_mode(0o755))
            .map_err(|error| Error::file(part, error))?;
    }
    files::rename(part, &file.path).map_err(|error| Error::file(&file.path, error))
}

/// Whether what `packed` unpacks to is the promised file. It is read through
/// the handle that has it locked: Windows lets no other one.
fn unpack_file(mut packed: &File, to: &Path, file: &Fetch) -> Result<bool, Error> {
    packed.rewind().map_err(|error| Error::file(to, error))?;
    let raw = File::create(to).map_err(|error| Error::file(to, error))?;
    let mut raw = BufWriter::with_capacity(BUFFER, raw);
    let mut out = Summing(&mut raw, Sum::for_these(&file.checksums));
    match unpack(BufReader::new(packed), file.size, &mut out) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(false),
        Err(error) => return Err(Error::file(to, error)),
    }
    let sum = out.1;
    raw.flush().map_err(|error| Error::file(to, error))?;
    Ok(sum.is(&file.checksums))
}

/// Writes what `from` unpacks to, at most `size` bytes.
fn unpack(from: impl Read, size: Option<u64>, to: &mut impl Write) -> io::Result<()> {
    let damaged = |error: &dyn std::fmt::Display| {
        io::Error::new(io::ErrorKind::InvalidData, error.to_string())
    };
    let mut raw = LzmaReader::new_mem_limit(from, LZMA_MEMORY_KB, None)
        .map_err(|error| damaged(&error))?
        .take(size.map_or(u64::MAX, |size| size + 1));
    let mut buffer = vec![0; BUFFER];
    let mut came = 0;
    loop {
        let read = raw.read(&mut buffer).map_err(|error| damaged(&error))?;
        if read == 0 {
            break;
        }
        came += read as u64;
        to.write_all(&buffer[..read])?;
    }
    if size.is_some_and(|size| size != came) {
        return Err(damaged(&"another size"));
    }
    Ok(())
}

/// Adds up what it writes on.
struct Summing<'w, W>(&'w mut W, Sum);

impl<W: Write> Write for Summing<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let written = self.0.write(data)?;
        self.1.update(&data[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
