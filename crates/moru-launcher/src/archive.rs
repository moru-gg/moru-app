//! A pack's archive, that many threads read from at once.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use moru_core::archive::is_safe_name;
use zip::ZipArchive;

use crate::error::Error;

/// A file with a place of its own in it for everyone who reads it.
#[derive(Clone)]
struct Shared {
    file: Arc<File>,
    at: u64,
    length: u64,
}

impl Read for Shared {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at(&*self.file, buffer, self.at)?;
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read(&*self.file, buffer, self.at)?;
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Shared {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.length.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// The same, reading ahead: an archive's table comes in pieces of some fifty
/// bytes, thousands of them.
struct Ahead(BufReader<Shared>);

impl Clone for Ahead {
    /// Goes on from the same place, which is before what has been read ahead.
    fn clone(&self) -> Self {
        let mut shared = self.0.get_ref().clone();
        shared.at -= self.0.buffer().len() as u64;
        Self(BufReader::new(shared))
    }
}

impl Read for Ahead {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Seek for Ahead {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// Clones read on their own.
#[derive(Clone)]
pub(crate) struct Zip {
    zip: ZipArchive<Ahead>,
    path: Arc<PathBuf>,
}

/// A file in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Member {
    pub index: usize,
    /// With `/` between folders, whatever its maker used.
    pub name: String,
    pub size: u64,
}

impl Zip {
    pub(crate) fn open(path: &Path) -> Result<Self, Error> {
        let failed = |error| Error::file(path, error);
        let file = File::open(path).map_err(failed)?;
        let length = file.metadata().map_err(failed)?.len();
        let shared = Shared {
            file: Arc::new(file),
            at: 0,
            length,
        };
        let zip = ZipArchive::new(Ahead(BufReader::new(shared)))
            .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
        Ok(Self {
            zip,
            path: Arc::new(path.to_owned()),
        })
    }

    fn damaged(&self, error: impl std::fmt::Display) -> Error {
        Error::unreadable(self.path.display().to_string(), error)
    }

    pub(crate) fn unreadable(&self, why: &str) -> Error {
        self.damaged(why)
    }

    /// Its files; those whose names lead out of the folder they are laid out
    /// in are not among them.
    pub(crate) fn members(&self) -> Result<Vec<Member>, Error> {
        let mut all = Vec::with_capacity(self.zip.len());
        for index in 0..self.zip.len() {
            let entry = self
                .zip
                .by_index_data(index)
                .map_err(|error| self.damaged(error))?;
            let Ok(name) = entry.name() else {
                continue;
            };
            let name = name.replace('\\', "/");
            if name.ends_with('/') || entry.is_symlink() || !is_safe_name(&name) {
                continue;
            }
            all.push(Member {
                index,
                name,
                size: entry.size(),
            });
        }
        Ok(all)
    }

    pub(crate) fn copy(&mut self, index: usize, to: &mut impl Write) -> Result<u64, Error> {
        let path = self.path.clone();
        let damaged =
            |error: &dyn std::fmt::Display| Error::unreadable(path.display().to_string(), error);
        let mut member = self.zip.by_index(index).map_err(|error| damaged(&error))?;
        io::copy(&mut member, to).map_err(|error| damaged(&error))
    }

    /// None when there is no such file, or one that is larger than anything
    /// of its kind.
    pub(crate) fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        const LARGEST: u64 = 64 * 1024 * 1024;
        let Some(index) = self.zip.index_for_name(name) else {
            return Ok(None);
        };
        let size = self.zip.by_index_data(index).map(|entry| entry.size());
        let size = size.map_err(|error| self.damaged(error))?;
        if size > LARGEST {
            return Ok(None);
        }
        let mut bytes = Vec::with_capacity(size as usize);
        self.copy(index, &mut bytes)?;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_goes_on_from_the_same_place() {
        let all: Vec<u8> = (0..20_000u32).flat_map(u32::to_le_bytes).collect();
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(&file, &all).unwrap();
        let shared = Shared {
            file: Arc::new(file.reopen().unwrap()),
            at: 0,
            length: all.len() as u64,
        };
        let mut first = Ahead(BufReader::new(shared));
        first.seek(SeekFrom::Start(20_000)).unwrap();
        first.read_exact(&mut [0; 10]).unwrap();
        let mut second = first.clone();
        for one in [&mut first, &mut second] {
            let mut rest = Vec::new();
            one.read_to_end(&mut rest).unwrap();
            assert!(rest == all[20_010..]);
        }
    }
}
