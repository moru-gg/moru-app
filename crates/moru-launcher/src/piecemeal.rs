//! An archive that is somewhere else, and of which only parts are read: its
//! end, where it lists what it has, and what somebody wants of it.

use std::io::Read;

use crate::CancellationToken;
use crate::download::Downloads;
use crate::error::Error;

/// Where the list of most mods fits in, and of most packs.
const END: usize = 64 * 1024;
const LARGE_END: usize = 512 * 1024;
/// From this size on it is a pack, or lists as much as one.
const LARGE: u64 = 64 * 1024 * 1024;
/// No list is so long, and nothing one reads this way.
const LARGEST: u64 = 64 * 1024 * 1024;
/// What lies between two parts is taken along up to here: to ask once more
/// takes longer.
const GAP: u64 = 128 * 1024;
/// What stands instead of a number that is somewhere else.
const ELSEWHERE: u64 = u32::MAX as u64;
/// Before each stands its name once more, and what nobody can know the length
/// of beforehand.
const HEAD: u64 = 30 + 1024;

pub(crate) struct Piecemeal<'u> {
    downloads: &'u Downloads,
    url: &'u str,
    pub(crate) entries: Vec<Entry>,
}

impl<'u> Piecemeal<'u> {
    /// None for what is no ZIP, and from a site that only has whole files.
    pub(crate) async fn open(
        downloads: &'u Downloads,
        url: &'u str,
        size: u64,
        cancel: &CancellationToken,
    ) -> Result<Option<Self>, Error> {
        let most = if size > LARGE { LARGE_END } else { END };
        let from = size.saturating_sub(most as u64);
        let Some(end) = downloads.part(url, from, most, cancel).await? else {
            return Ok(None);
        };
        let Some(list) = place_of_list(&end, from, size) else {
            return Ok(None);
        };
        let entries = if list.at >= from {
            entries(&end[(list.at - from) as usize..], &list)
        } else {
            let most = list.bytes as usize;
            let bytes = downloads.part(url, list.at, most, cancel).await?;
            bytes.and_then(|bytes| entries(&bytes, &list))
        };
        Ok(entries.map(|entries| Self {
            downloads,
            url,
            entries,
        }))
    }

    /// What is in some of its entries, those that lie together in one go. One
    /// that cannot be read is left out.
    pub(crate) async fn read<'e>(
        &self,
        wanted: impl Iterator<Item = &'e Entry>,
        cancel: &CancellationToken,
    ) -> Result<Vec<(String, Vec<u8>)>, Error> {
        let mut wanted: Vec<&Entry> = wanted.collect();
        wanted.sort_by_key(|entry| entry.at);
        let mut found = Vec::with_capacity(wanted.len());
        for near in wanted.chunk_by(|one, next| one.end() + GAP >= next.at) {
            let (Some(first), Some(last)) = (near.first(), near.last()) else {
                continue;
            };
            let most = (last.end() - first.at).min(LARGEST) as usize;
            let bytes = self.downloads.part(self.url, first.at, most, cancel);
            let Some(bytes) = bytes.await? else {
                continue;
            };
            for entry in near {
                let own = bytes.get((entry.at - first.at) as usize..);
                let own = own.and_then(|bytes| entry.unpack(bytes));
                found.extend(own.map(|own| (entry.name.clone(), own)));
            }
        }
        Ok(found)
    }
}

/// Where a ZIP has the list of what is in it.
struct List {
    at: u64,
    bytes: u64,
    entries: usize,
}

pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) size: u64,
    packed: u64,
    at: u64,
    is_deflated: bool,
}

fn short(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + 2)?;
    Some(u64::from(u16::from_le_bytes([bytes[0], bytes[1]])))
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + 4)?;
    let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
    Some(u64::from(u32::from_le_bytes(bytes)))
}

/// `end` is the last of a file of `size` bytes, from byte `from` on. None for
/// what is no ZIP, or one of more than four gigabytes.
fn place_of_list(end: &[u8], from: u64, size: u64) -> Option<List> {
    let mut starts = (0..end.len().saturating_sub(21)).rev();
    let start = starts.find(|start| {
        end[*start..].starts_with(b"PK\x05\x06")
            && short(end, start + 20)
                .is_some_and(|comment| from + *start as u64 + 22 + comment == size)
    })?;
    let list = List {
        at: long(end, start + 16)?,
        bytes: long(end, start + 12)?,
        entries: short(end, start + 10)? as usize,
    };
    let is_plain = list.bytes < LARGEST && list.at + list.bytes <= from + start as u64;
    (is_plain && list.entries < usize::from(u16::MAX)).then_some(list)
}

fn entries(bytes: &[u8], list: &List) -> Option<Vec<Entry>> {
    let mut all = Vec::with_capacity(list.entries);
    let mut at = 0;
    for _ in 0..list.entries {
        if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let name = short(bytes, at + 28)? as usize;
        let more = short(bytes, at + 30)? as usize;
        let (name, rest) = bytes.get(at + 46..at + 46 + name + more)?.split_at(name);
        let mut large = large(rest).as_chunks().0.iter();
        let mut number = |place: usize| match long(bytes, at + place)? {
            // One that really is so large is none of ours.
            ELSEWHERE => large
                .next()
                .map(|number| u64::from_le_bytes(*number))
                .filter(|number| *number < ELSEWHERE),
            number => Some(number),
        };
        all.push(Entry {
            size: number(24)?,
            packed: number(20)?,
            at: number(42)?,
            name: String::from_utf8_lossy(name).into_owned(),
            is_deflated: short(bytes, at + 10)? != 0,
        });
        at += 46 + name.len() + more + short(bytes, at + 32)? as usize;
    }
    Some(all)
}

/// The numbers for which there was no room in an entry: some write them there
/// however small they are. `rest` is all that comes after its name.
fn large(mut rest: &[u8]) -> &[u8] {
    while let (Some(kind), Some(bytes)) = (short(rest, 0), short(rest, 2)) {
        let Some((field, after)) = rest[4..].split_at_checked(bytes as usize) else {
            break;
        };
        if kind == 1 {
            return field;
        }
        rest = after;
    }
    &[]
}

impl Entry {
    fn end(&self) -> u64 {
        self.at + HEAD + self.name.len() as u64 + self.packed
    }

    /// `bytes` begin where it does.
    fn unpack(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        if !bytes.starts_with(b"PK\x03\x04") || self.size > LARGEST {
            return None;
        }
        let start = 30 + (short(bytes, 26)? + short(bytes, 28)?) as usize;
        let packed = bytes.get(start..start + self.packed as usize)?;
        if !self.is_deflated {
            return Some(packed.to_vec());
        }
        let mut out = Vec::with_capacity(self.size as usize);
        let packed = flate2::read::DeflateDecoder::new(packed);
        packed.take(LARGEST).read_to_end(&mut out).ok()?;
        (out.len() as u64 == self.size).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::zipped;

    #[test]
    fn what_is_no_zip_is_not_taken_for_one() {
        let zip = zipped(&[("a", b"b")]);
        let size = zip.len() as u64;
        assert!(place_of_list(&zip, 0, size).is_some());
        assert!(place_of_list(&zip, 0, size + 1).is_none());
        assert!(place_of_list(b"PK\x05\x06", 0, 4).is_none());
        assert!(place_of_list(&[], 0, 0).is_none());
        let cut = &zip[..zip.len() - 1];
        assert!(place_of_list(cut, 0, size).is_none());
    }

    #[test]
    fn sizes_may_stand_behind_the_name() {
        let zip = zipped(&[("a", b"some words")]);
        let list = place_of_list(&zip, 0, zip.len() as u64).unwrap();
        let mut own = zip[list.at as usize..][..list.bytes as usize].to_vec();
        let plain = &entries(&own, &list).unwrap()[0];
        assert_eq!(plain.size, 10);
        let numbers = [plain.size, plain.packed].map(u64::to_le_bytes).concat();
        // Before them there may be something else.
        let more = [&b"UT\x01\x00\x03\x01\x00\x10\x00"[..], &numbers].concat();
        own[20..28].fill(0xff);
        own[30] += more.len() as u8;
        own.splice(47..47, more);
        let moved = &entries(&own, &list).unwrap()[0];
        assert_eq!((moved.size, moved.packed), (plain.size, plain.packed));
        assert_eq!((moved.at, &*moved.name), (plain.at, "a"));
        // Without them nobody knows how long it is.
        own[52] = 2;
        assert!(entries(&own, &list).is_none());
    }
}
