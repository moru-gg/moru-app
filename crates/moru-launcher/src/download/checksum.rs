//! What a file's bytes have to add up to.

use std::fmt;
use std::io::{self, Cursor, Read};
use std::path::Path;

use md5::Md5;
use moru_core::jar::curseforge_fingerprint_of;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Checksum {
    Sha1([u8; 20]),
    Sha256([u8; 32]),
    Sha512([u8; 64]),
    Md5([u8; 16]),
    /// CurseForge's own. Two files in some billions have the same, so it goes
    /// with the length.
    CurseForge([u8; 4]),
}

impl Checksum {
    /// From its hex digits; their number says which it is.
    pub fn parse(hex: &str) -> Option<Self> {
        Some(match hex.len() {
            40 => Self::Sha1(bytes(hex)?),
            64 => Self::Sha256(bytes(hex)?),
            128 => Self::Sha512(bytes(hex)?),
            32 => Self::Md5(bytes(hex)?),
            8 => Self::CurseForge(bytes(hex)?),
            _ => return None,
        })
    }

    pub fn sha1_of(data: &[u8]) -> Self {
        Self::Sha1(Sha1::digest(data).into())
    }

    fn digits(&self) -> &[u8] {
        match self {
            Self::Sha1(digits) => digits,
            Self::Sha256(digits) => digits,
            Self::Sha512(digits) => digits,
            Self::Md5(digits) => digits,
            Self::CurseForge(digits) => digits,
        }
    }
}

/// The hex digits, in lower case.
impl fmt::Display for Checksum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.digits()
            .iter()
            .try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Checksum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

fn bytes<const N: usize>(hex: &str) -> Option<[u8; N]> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut out = [0; N];
    for (byte, [high, low]) in out.iter_mut().zip(hex.as_bytes().as_chunks().0) {
        *byte = (digit(*high)? * 16 + digit(*low)?) as u8;
    }
    Some(out)
}

/// Adds up a file as it comes, in every way it is checked.
#[derive(Clone)]
pub(super) struct Sum {
    sha1: Option<Sha1>,
    sha256: Option<Sha256>,
    sha512: Option<Sha512>,
    md5: Option<Md5>,
    /// CurseForge's begins with the length, so all of it has to be there.
    all: Option<Vec<u8>>,
}

impl Sum {
    pub(super) fn for_these(checksums: &[Checksum]) -> Self {
        let mut sum = Self {
            sha1: None,
            sha256: None,
            sha512: None,
            md5: None,
            all: None,
        };
        for checksum in checksums {
            match checksum {
                Checksum::Sha1(_) => sum.sha1 = Some(Sha1::new()),
                Checksum::Sha256(_) => sum.sha256 = Some(Sha256::new()),
                Checksum::Sha512(_) => sum.sha512 = Some(Sha512::new()),
                Checksum::Md5(_) => sum.md5 = Some(Md5::new()),
                Checksum::CurseForge(_) => sum.all = Some(Vec::new()),
            }
        }
        sum
    }

    pub(super) fn update(&mut self, data: &[u8]) {
        if let Some(sum) = &mut self.sha1 {
            sum.update(data);
        }
        if let Some(sum) = &mut self.sha256 {
            sum.update(data);
        }
        if let Some(sum) = &mut self.sha512 {
            sum.update(data);
        }
        if let Some(sum) = &mut self.md5 {
            sum.update(data);
        }
        if let Some(all) = &mut self.all {
            all.extend_from_slice(data);
        }
    }

    /// Adds what is left of `file`.
    pub(super) fn read(&mut self, file: &mut impl Read) -> io::Result<u64> {
        let mut buffer = vec![0; 128 * 1024];
        let mut size = 0;
        loop {
            match file.read(&mut buffer) {
                Ok(0) => return Ok(size),
                Ok(read) => {
                    self.update(&buffer[..read]);
                    size += read as u64;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) fn is(self, checksums: &[Checksum]) -> bool {
        let sha1 = self.sha1.map(|sum| Checksum::Sha1(sum.finalize().into()));
        let sha256 = self
            .sha256
            .map(|sum| Checksum::Sha256(sum.finalize().into()));
        let sha512 = self
            .sha512
            .map(|sum| Checksum::Sha512(sum.finalize().into()));
        let md5 = self.md5.map(|sum| Checksum::Md5(sum.finalize().into()));
        let own = self.all.and_then(|all| {
            let sum = curseforge_fingerprint_of(Cursor::new(all)).ok()?;
            Some(Checksum::CurseForge(sum.to_be_bytes()))
        });
        let found = [sha1, sha256, sha512, md5, own];
        checksums
            .iter()
            .all(|wanted| found.contains(&Some(*wanted)))
    }
}

/// Whether the file at `path` is the one these describe. Its length answers
/// first: most broken files need no reading.
pub fn is_right(path: &Path, size: Option<u64>, checksums: &[Checksum]) -> bool {
    let Ok(found) = path.metadata() else {
        return false;
    };
    if !found.is_file() || size.is_some_and(|size| size != found.len()) {
        return false;
    }
    let mut sum = Sum::for_these(checksums);
    std::fs::File::open(path).is_ok_and(|mut file| sum.read(&mut file).is_ok()) && sum.is(checksums)
}
