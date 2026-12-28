//! The pictures of the design's data. They are other people's, so they aren't in this repository: a program that is to
//! show them has them packed in, any other reads the folder `MORU_SAMPLE_ART`.

use std::{borrow::Cow, collections::HashMap, fs, path::PathBuf};

pub(crate) struct Pictures {
    packed: HashMap<&'static str, &'static [u8]>,
    folder: Option<PathBuf>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            packed: HashMap::new(),
            folder: std::env::var_os("MORU_SAMPLE_ART").map(Into::into),
        }
    }
}

impl Pictures {
    /// With those that `app/build.rs` has put in one file.
    pub fn pack(&mut self, pack: &'static [u8]) {
        self.packed = unpack(pack).unwrap_or_default();
    }

    pub fn read(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(content) = self.packed.get(path) {
            return Ok(Some(Cow::Borrowed(content)));
        }
        let file = self.folder.as_ref().map(|folder| folder.join(path));
        Ok(file.map(fs::read).transpose()?.map(Cow::Owned))
    }
}

/// The number of files; for each its name and size; then all of them one after the other.
fn unpack(pack: &'static [u8]) -> Option<HashMap<&'static str, &'static [u8]>> {
    let number = |bytes: &'static [u8]| {
        let (number, rest) = bytes.split_first_chunk()?;
        Some((u32::from_le_bytes(*number) as usize, rest))
    };
    let (count, mut rest) = number(pack)?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let (length, after) = number(rest)?;
        let (name, after) = after.split_at_checked(length)?;
        let (size, after) = number(after)?;
        names.push((std::str::from_utf8(name).ok()?, size));
        rest = after;
    }
    let mut files = HashMap::with_capacity(count);
    for (name, size) in names {
        let (content, after) = rest.split_at_checked(size)?;
        files.insert(name, content);
        rest = after;
    }
    Some(files)
}
