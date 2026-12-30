//! A count, and beside it every line it was made of with its translation, for
//! who wants to read them. Those are ten megabytes in the largest packs, so
//! each mod's are packed by themselves.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use rayon::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::judge::Judged;
use super::{Languages, Purpose, Speech, Stands, Stays, Whose};
use crate::error::Error;
use crate::files;

/// The endings of the two files. Before them stands what language it is in.
const COUNTED: &str = "json";
const LINES: &str = "lines";
/// The stamp of the count they belong to.
const STAMP: usize = 8;

/// A line as it is and in the person's language.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Wording {
    pub purpose: Purpose,
    pub key: String,
    pub source: String,
    /// None where nobody has one, or only whole pages are known to be there.
    pub translation: Option<String>,
    pub stands: Stands,
}

/// A line that is left as it is.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Stayed {
    pub whose: Whose,
    pub key: String,
    pub source: String,
}

/// Lines of a file that Mangchi shows in the words of a translation on
/// moru.gg, which nobody has put into the pack, or would if the person had no
/// others for them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Shown {
    /// As a scan calls it.
    pub file: String,
    /// Each by its key, with the hash of its text and the words. None where
    /// they are only known to be there.
    pub lines: Vec<(String, u64, Option<String>)>,
}

/// Which lines those are.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Of {
    Whose(Whose),
    Stays(Stays),
    Shown,
}

/// Lines, packed, and where each list of them is.
#[derive(Default)]
pub(super) struct Pages {
    bytes: Vec<u8>,
    list: Vec<(Of, u64, u64)>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Counted {
    /// What it was made from.
    pub stamp: u64,
    pub speech: Speech,
    pages: Vec<(Of, u64, u64)>,
}

/// `speech-en_us-ko_kr.json`
fn file(home: &Path, languages: &Languages, ending: &str) -> PathBuf {
    let Languages { from, to } = languages;
    home.join(format!("speech-{from}-{to}.{ending}"))
}

impl Counted {
    pub(super) fn read(home: &Path, languages: &Languages) -> Result<Self, Error> {
        files::read_json(&file(home, languages, COUNTED))
    }
}

impl Pages {
    /// Of lists without their brackets, in as many parts as they came in.
    pub(super) fn pack(all: Vec<(Of, Vec<Vec<u8>>)>) -> Self {
        let packed = all.into_par_iter().map(|(of, parts)| {
            let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
            let mut before = b'[';
            for part in &parts {
                out.write_all(&[before])?;
                out.write_all(part)?;
                before = b',';
            }
            out.write_all(b"]")?;
            Ok((of, out.finish()?))
        });
        let packed: std::io::Result<Vec<(Of, Vec<u8>)>> = packed.collect();
        let mut pages = Self::default();
        for (of, bytes) in packed.expect("there is room in memory") {
            let from = (STAMP + pages.bytes.len()) as u64;
            pages.list.push((of, from, bytes.len() as u64));
            pages.bytes.extend(bytes);
        }
        pages
    }
}

pub(super) fn write(
    home: &Path,
    languages: &Languages,
    stamp: u64,
    judged: &Judged,
) -> Result<(), Error> {
    let mut lines = Vec::with_capacity(STAMP + judged.pages.bytes.len());
    lines.extend(stamp.to_le_bytes());
    lines.extend(&judged.pages.bytes);
    files::write(&file(home, languages, LINES), &lines)?;
    let counted = Counted {
        stamp,
        speech: judged.speech.clone(),
        pages: judged.pages.list.clone(),
    };
    files::write_json(&file(home, languages, COUNTED), &counted)
}

/// One of the lists. None of it when it is not in the count, or when that is
/// being made anew.
pub(super) fn read<T: DeserializeOwned>(
    home: &Path,
    languages: &Languages,
    wanted: &Of,
) -> Result<Vec<T>, Error> {
    let counted = Counted::read(home, languages)?;
    let page = counted.pages.iter().find(|(of, ..)| of == wanted);
    let Some((_, from, length)) = page else {
        return Ok(Vec::new());
    };
    let path = file(home, languages, LINES);
    let failed = |error| Error::file(&path, error);
    let mut file = File::open(&path).map_err(failed)?;
    let mut stamp = [0; STAMP];
    file.read_exact(&mut stamp).map_err(failed)?;
    if u64::from_le_bytes(stamp) != counted.stamp {
        return Ok(Vec::new());
    }
    file.seek(SeekFrom::Start(*from)).map_err(failed)?;
    let mut text = Vec::new();
    DeflateDecoder::new(file.take(*length))
        .read_to_end(&mut text)
        .map_err(failed)?;
    files::json(&text, LINES)
}
