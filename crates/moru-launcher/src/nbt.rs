//! The game's own binary format, for what a world says of itself and for the
//! list of servers. <https://minecraft.wiki/w/NBT_format>
//!
//! What is not looked at stays as its bytes were, so that a list can be
//! written back with a server more and everything else as it was.

use std::borrow::Cow;
use std::io::Read;

use simd_cesu8::mutf8;

use crate::error::Error;

/// The game's own limit.
const DEPTH: u32 = 512;
/// The two bytes a gzip file begins with.
const GZIP: [u8; 2] = [0x1f, 0x8b];
const LARGEST: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tag {
    /// A number of whatever kind, or an array of them: the kind and its bytes.
    Plain(u8, Vec<u8>),
    /// As the game writes it, which is not quite UTF-8.
    Text(Vec<u8>),
    /// The kind of all that are in it, and those.
    List(u8, Vec<Self>),
    Compound(Compound),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Compound(Vec<(Vec<u8>, Tag)>);

/// Reads `bytes`, packed with gzip or not.
pub(crate) fn read(bytes: &[u8], what: &str) -> Result<Compound, Error> {
    let mut unpacked = Vec::new();
    let bytes = if bytes.starts_with(&GZIP) {
        flate2::read::MultiGzDecoder::new(bytes)
            .take(LARGEST)
            .read_to_end(&mut unpacked)
            .map_err(|error| Error::unreadable(what, error))?;
        &unpacked[..]
    } else {
        bytes
    };
    let mut rest = bytes;
    let root = (|| {
        let kind = byte(&mut rest)?;
        text(&mut rest)?;
        match tag(&mut rest, kind, DEPTH)? {
            Tag::Compound(root) => Some(root),
            _ => None,
        }
    })();
    root.ok_or_else(|| Error::unreadable(what, "it is cut off or no NBT"))
}

/// Without packing, as the list of servers is.
pub(crate) fn write(root: &Compound) -> Vec<u8> {
    let mut out = vec![10, 0, 0];
    write_compound(root, &mut out);
    out
}

fn take<'b>(rest: &mut &'b [u8], length: usize) -> Option<&'b [u8]> {
    let (first, after) = rest.split_at_checked(length)?;
    *rest = after;
    Some(first)
}

fn byte(rest: &mut &[u8]) -> Option<u8> {
    Some(take(rest, 1)?[0])
}

fn text(rest: &mut &[u8]) -> Option<Vec<u8>> {
    let length = u16::from_be_bytes(take(rest, 2)?.try_into().ok()?);
    Some(take(rest, length.into())?.to_vec())
}

fn length(rest: &[u8]) -> Option<usize> {
    let length = i32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
    // A list may say that it has fewer than none, and has none then.
    Some(length.max(0) as usize)
}

fn tag(rest: &mut &[u8], kind: u8, depth: u32) -> Option<Tag> {
    let depth = depth.checked_sub(1)?;
    let array = |rest: &mut &[u8], size: usize| {
        let length = length(rest)?.checked_mul(size)?.checked_add(4)?;
        Some(Tag::Plain(kind, take(rest, length)?.to_vec()))
    };
    let plain = |rest: &mut &[u8], size| Some(Tag::Plain(kind, take(rest, size)?.to_vec()));
    match kind {
        1 => plain(rest, 1),
        2 => plain(rest, 2),
        3 | 5 => plain(rest, 4),
        4 | 6 => plain(rest, 8),
        7 => array(rest, 1),
        8 => text(rest).map(Tag::Text),
        9 => {
            let kind = byte(rest)?;
            let length = length(rest)?;
            take(rest, 4)?;
            let mut all = Vec::new();
            for _ in 0..length {
                all.push(tag(rest, kind, depth)?);
            }
            Some(Tag::List(kind, all))
        }
        10 => {
            let mut all = Vec::new();
            loop {
                let kind = byte(rest)?;
                if kind == 0 {
                    return Some(Tag::Compound(Compound(all)));
                }
                let name = text(rest)?;
                all.push((name, tag(rest, kind, depth)?));
            }
        }
        11 => array(rest, 4),
        12 => array(rest, 8),
        _ => None,
    }
}

fn write_text(text: &[u8], out: &mut Vec<u8>) {
    let length = u16::try_from(text.len()).unwrap_or(u16::MAX);
    out.extend(length.to_be_bytes());
    out.extend(&text[..length.into()]);
}

fn write_compound(all: &Compound, out: &mut Vec<u8>) {
    for (name, tag) in &all.0 {
        out.push(tag.kind());
        write_text(name, out);
        write_tag(tag, out);
    }
    out.push(0);
}

fn write_tag(tag: &Tag, out: &mut Vec<u8>) {
    match tag {
        Tag::Plain(_, bytes) => out.extend(bytes),
        Tag::Text(text) => write_text(text, out),
        Tag::List(kind, all) => {
            out.push(*kind);
            out.extend((all.len() as i32).to_be_bytes());
            all.iter().for_each(|tag| write_tag(tag, out));
        }
        Tag::Compound(all) => write_compound(all, out),
    }
}

impl Tag {
    fn kind(&self) -> u8 {
        match self {
            Self::Plain(kind, _) => *kind,
            Self::Text(_) => 8,
            Self::List(..) => 9,
            Self::Compound(_) => 10,
        }
    }

    /// Any whole number.
    pub(crate) fn number(&self) -> Option<i64> {
        let Self::Plain(1..=4, bytes) = self else {
            return None;
        };
        let negative = bytes.first()? & 0x80 != 0;
        let start = if negative { -1 } else { 0 };
        let number = bytes
            .iter()
            .fold(start, |sum: i64, byte| (sum << 8) | i64::from(*byte));
        Some(number)
    }

    pub(crate) fn text(&self) -> Option<Cow<'_, str>> {
        match self {
            Self::Text(text) => Some(mutf8::decode_lossy(text)),
            _ => None,
        }
    }

    pub(crate) fn compound(&self) -> Option<&Compound> {
        match self {
            Self::Compound(all) => Some(all),
            _ => None,
        }
    }
}

impl Compound {
    pub(crate) fn get(&self, name: &str) -> Option<&Tag> {
        let mut all = self.0.iter();
        all.find(|(known, _)| known == name.as_bytes())
            .map(|(_, tag)| tag)
    }

    pub(crate) fn number(&self, name: &str) -> Option<i64> {
        self.get(name)?.number()
    }

    pub(crate) fn text(&self, name: &str) -> Option<Cow<'_, str>> {
        self.get(name)?.text()
    }

    pub(crate) fn list(&self, name: &str) -> &[Tag] {
        match self.get(name) {
            Some(Tag::List(_, all)) => all,
            _ => &[],
        }
    }

    /// The list called `name`, made when there is none, for more compounds.
    pub(crate) fn compounds_mut(&mut self, name: &str) -> &mut Vec<Tag> {
        let place = self
            .0
            .iter()
            .position(|(known, _)| known == name.as_bytes());
        let place = place.unwrap_or_else(|| {
            let list = Tag::List(10, Vec::new());
            self.0.push((name.as_bytes().to_vec(), list));
            self.0.len() - 1
        });
        let tag = &mut self.0[place].1;
        if !matches!(tag, Tag::List(10, _)) {
            // An empty list has no kind.
            *tag = Tag::List(10, Vec::new());
        }
        match tag {
            Tag::List(_, all) => all,
            _ => unreachable!("it was just made one"),
        }
    }

    #[cfg(test)]
    pub(crate) fn with(mut self, name: &str, tag: Tag) -> Self {
        self.0.push((name.as_bytes().to_vec(), tag));
        self
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn server(name: &str, address: &str) -> Tag {
        let all = Compound::default()
            .with("ip", Tag::Text(address.into()))
            .with("name", Tag::Text(name.into()))
            .with("hidden", Tag::Plain(1, vec![0]))
            .with("weights", Tag::Plain(11, vec![0, 0, 0, 1, 0, 0, 0, 7]));
        Tag::Compound(all)
    }

    #[test]
    fn what_is_read_is_written_back_byte_for_byte() {
        let mut root = Compound::default().with("empty", Tag::List(0, Vec::new()));
        root.compounds_mut("servers")
            .push(server("서버", "a.example"));
        let bytes = write(&root);
        let mut again = read(&bytes, "servers.dat").unwrap();
        assert_eq!(write(&again), bytes);
        let first = again.list("servers")[0].compound().unwrap();
        assert_eq!(first.text("name").as_deref(), Some("서버"));
        again.compounds_mut("empty").push(server("b", "b.example"));
        assert_eq!(read(&write(&again), "").unwrap(), again);
    }

    #[test]
    fn numbers_of_every_width_and_packed_files_are_read() {
        let number = |kind, bytes: &[u8]| Tag::Plain(kind, bytes.to_vec()).number();
        assert_eq!(number(1, &[0xff]), Some(-1));
        assert_eq!(number(2, &[0x01, 0x00]), Some(256));
        assert_eq!(number(3, &[0xff, 0xff, 0xff, 0xfe]), Some(-2));
        assert_eq!(
            number(4, &1_798_206_763_595_i64.to_be_bytes()),
            Some(1_798_206_763_595)
        );
        assert_eq!(number(5, &[0, 0, 0, 0]), None);

        let bytes = write(&Compound::default().with("GameType", Tag::Plain(3, vec![0, 0, 0, 1])));
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(&bytes).unwrap();
        let packed = packed.finish().unwrap();
        assert_eq!(
            read(&packed, "level.dat").unwrap().number("GameType"),
            Some(1)
        );
        for end in 0..bytes.len() {
            assert!(read(&bytes[..end], "level.dat").is_err(), "cut at {end}");
        }
        // As deep as nobody means it.
        let deep = [&[10, 0, 0][..], &[9, 0, 0].repeat(3), &[9; 4000]].concat();
        assert!(read(&deep, "level.dat").is_err());
    }
}
