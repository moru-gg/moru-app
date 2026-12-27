//! The game's own font and those the map brings in its resource packs: how
//! wide their letters are, which they don't have, and which are no letters.
//! https://minecraft.wiki/w/Font

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek};

use zip::ZipArchive;

use super::shapes::Sight;
use crate::font::halves;
use crate::structured::datapack::node::Node;
use crate::structured::datapack::value::{self, Kind, Parse, Value};
use crate::world::resources::asset;
use crate::world::scan;
use crate::world::visit::id_of;

/// Java 1.16: a component can say which font it is in.
const IN_COMPONENTS: i32 = 2566;
/// Java 1.19, before which every font had the same space.
const SPACES: i32 = 3105;
const SPACE: f32 = 4.0;
/// The box in place of a letter that a font doesn't have.
const BOX: f32 = 6.0;
/// Fonts inside of fonts, which the game follows to no end.
const DEEP: usize = 8;
/// The game's own plain letters.
const PLAIN: &str = "include/unifont";
/// The game's own fonts of signs that nobody reads.
const SIGNS: [&str; 2] = ["alt", "illageralt"];
/// A font that has as many letters of one kind is there to be written with.
const ALPHABET: usize = 20;
/// Of as few letters none shows what the others are.
const FEW: usize = 3;

/// What a font draws for a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::world) enum Draws {
    Letter,
    /// Something else, or nothing at all.
    Picture,
    /// One of the two: its file doesn't tell which.
    Either,
}

#[derive(Default)]
pub(in crate::world) struct Fonts {
    /// By their IDs, without the game's own namespace.
    own: HashMap<String, Font>,
    /// Those the game's own font is made of here.
    in_games: HashSet<String>,
    /// The data version of the map.
    version: i32,
}

#[derive(Debug, Default)]
struct Font {
    letters: HashMap<char, Glyph>,
    /// Those that aren't [`Draws::Letter`].
    pictures: HashMap<char, Draws>,
    /// There is one letter in it, maybe drawn in a hundred ways: what is
    /// spelled with such fonts moves, and can't be written in any other word.
    is_single: bool,
    behind: Behind,
}

#[derive(Clone, Copy, Debug)]
struct Glyph {
    /// Pixels a line moves on after it.
    advance: f32,
    sight: Sight,
}

impl Glyph {
    /// One of the game's own pictures of letters.
    fn letter(advance: f32) -> Self {
        Glyph {
            advance,
            sight: Sight::Letter,
        }
    }

    fn space(advance: f32) -> Self {
        Glyph {
            advance,
            sight: Sight::Nothing,
        }
    }
}

/// How a font has a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Has {
    Letter,
    /// It has none, and the game draws a box.
    Box,
    /// Its file can't be measured, so it is as wide as in the game's own.
    Unknown,
}

/// Where a font has the letters from that it doesn't have itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Behind {
    #[default]
    Nothing,
    /// The game's own font.
    Games,
    /// A file that isn't measured here.
    Unknown,
}

/// A part of a font as its file has it.
enum Part {
    Letters(Vec<(char, Glyph)>),
    /// Another font.
    Font(String),
    Unknown,
}

/// The files of fonts, pack by pack and what is above first.
#[derive(Default)]
pub(in crate::world) struct Files(HashMap<String, Vec<Part>>);

impl Files {
    /// Add the fonts of `pack`, which is below those that were added before.
    pub fn read<R: Read + Seek>(&mut self, pack: &mut ZipArchive<R>) {
        let mut files = BTreeMap::new();
        let mut any = false;
        for index in 0..pack.len() {
            if let Some(Ok(name)) = pack.name_for_index(index)
                && let Some(name) = asset(&name)
            {
                any |= name.contains("/font/") && name.ends_with(".json");
                files.insert(name.to_owned(), index);
            }
        }
        for (name, index) in files.iter().filter(|_| any) {
            let font = name.split_once("/font/");
            let font =
                font.and_then(|(namespace, font)| Some((namespace, font.strip_suffix(".json")?)));
            let (Some((namespace, font)), Ok(source)) = (font, scan::read_member(pack, *index))
            else {
                continue;
            };
            let source = String::from_utf8_lossy(&source);
            let mut read = Vec::new();
            // The game leaves out a font it can't read.
            let whole = parse(&source).and_then(|root| providers(root, pack, &files, &mut read));
            if whole.is_ok() {
                let id = format!("{namespace}:{font}");
                let parts = self.0.entry(bare(&id).to_owned()).or_default();
                parts.extend(read);
            }
        }
    }
}

impl Fonts {
    /// Those in `files`, for a map of the data version `version`.
    pub fn of(files: Files, version: i32) -> Self {
        let Files(parts) = files;
        let whole = |id: &String| {
            let mut font = Font::default();
            gather(id, &parts, &mut font, DEEP);
            font.look();
            (id.clone(), font)
        };
        Fonts {
            own: parts.keys().map(whole).collect(),
            in_games: in_games(&parts),
            version,
        }
    }

    /// Whether the map's `font` has no letters but its own, so that the game
    /// draws a box for any other.
    pub fn has_boxes(&self, font: &str) -> bool {
        let own = self.own.get(bare(font));
        own.is_some_and(|own| own.behind != Behind::Games)
    }

    /// Whether any of them has.
    pub fn any_boxes(&self) -> bool {
        self.own.values().any(|font| font.behind != Behind::Games)
    }

    /// Whether the game's letters can go behind those of `font`. One that the
    /// game's own is made of would go round in a circle.
    pub fn takes_letters(&self, font: &str) -> bool {
        let id = bare(font);
        self.has_boxes(id) && !self.in_games.contains(id) && !SIGNS.contains(&id)
    }

    /// Whether all is known of which letters the map's `font` has.
    pub fn is_known(&self, font: &str) -> bool {
        let own = self.own.get(bare(font));
        own.is_some_and(|own| own.behind != Behind::Unknown)
    }

    /// The letters of `text` that nothing here knows the map's `font` to have,
    /// each once.
    pub fn lacks(&self, font: &str, text: &str) -> String {
        let mut found = String::new();
        let own = self.own.get(bare(font));
        let Some(own) = own.filter(|own| own.behind != Behind::Games) else {
            return found;
        };
        for c in shown(text) {
            let has = own.letters.contains_key(&c) || (c == ' ' && self.version < SPACES);
            if !has && !found.contains(c) {
                found.push(c);
            }
        }
        found
    }

    /// The fonts to write with that don't have all of `letters`. What the map
    /// puts into them while it is played may be translated too.
    pub fn alphabets_without(&self, letters: &HashSet<char>) -> impl Iterator<Item = &str> {
        let short = |(id, font): &(&String, &Font)| {
            let own = font.letters.keys().filter(|c| c.is_ascii_alphabetic());
            own.filter(|c| !font.pictures.contains_key(c)).count() >= ALPHABET
                && self.takes_letters(id)
                && letters.iter().any(|c| !font.letters.contains_key(c))
        };
        self.own.iter().filter(short).map(|(id, _)| id.as_str())
    }

    /// What the words of `text` are in `font`. Those of the game's own font
    /// are words, whatever a pack has in it.
    pub fn draws(&self, font: &str, text: &str) -> Draws {
        let id = bare(font);
        if self.version < IN_COMPONENTS || self.in_games.contains(id) {
            return Draws::Letter;
        }
        let own = self.own.get(id);
        let signs = own.is_none() && SIGNS.contains(&id);
        if !signs && own.is_none_or(|own| own.pictures.is_empty() && !own.is_single) {
            return Draws::Letter;
        }
        let mut all = None;
        for c in shown(text).filter(|c| c.is_alphabetic()) {
            let draws = match own {
                Some(own) if own.is_single && own.letters.contains_key(&c) => Some(Draws::Picture),
                Some(own) => own.pictures.get(&c).copied(),
                None => c.is_ascii().then_some(Draws::Picture),
            };
            match draws {
                None | Some(Draws::Letter) => return Draws::Letter,
                Some(Draws::Either) => all = Some(Draws::Either),
                Some(Draws::Picture) => all = all.or(Some(Draws::Picture)),
            }
        }
        match all {
            None => Draws::Letter,
            Some(Draws::Either) if says_nothing(text) => Draws::Picture,
            Some(draws) => draws,
        }
    }
}

/// The fonts as one look has them.
#[derive(Clone, Copy)]
pub(super) struct InUse<'f> {
    pub fonts: &'f Fonts,
    /// Those that stay without the game's letters. `None` where all of them
    /// do, as in the map before it is translated.
    pub kept: Option<&'f BTreeSet<String>>,
    /// Everything stands in the game's own.
    pub only_games: bool,
}

impl InUse<'_> {
    /// Pixels a line moves on after `c` in `font`, and what is drawn there.
    pub fn width(self, font: Option<&str>, c: char, bold: bool) -> (f32, Has) {
        let thicker = f32::from(u8::from(bold));
        if self.fonts.version < SPACES && c == ' ' {
            return (SPACE + thicker, Has::Letter);
        }
        let games = halves(c, bold) as f32 / 2.0;
        let id = font.map_or("default", bare);
        let Some(own) = self.fonts.own.get(id) else {
            let has = match id {
                "default" => Has::Letter,
                _ => Has::Unknown,
            };
            return (games, has);
        };
        let filled = || {
            let kept = self.kept.is_none_or(|kept| kept.contains(id));
            !kept && self.fonts.takes_letters(id)
        };
        match (own.letters.get(&c), own.behind) {
            (Some(glyph), _) => (glyph.advance + thicker, Has::Letter),
            (None, Behind::Games) => (games, Has::Letter),
            (None, Behind::Nothing) if filled() => (games, Has::Letter),
            (None, Behind::Nothing) => (BOX + thicker, Has::Box),
            (None, Behind::Unknown) => (games, Has::Unknown),
        }
    }
}

impl Font {
    /// Find out which of its letters are none. What can't be told by the
    /// drawing of one is by those beside it.
    fn look(&mut self) {
        let drawn = |ascii: bool| {
            let drawn = self.letters.iter().filter(move |(c, glyph)| {
                c.is_alphabetic() && c.is_ascii() == ascii && glyph.sight != Sight::Nothing
            });
            drawn.map(|(_, glyph)| glyph.sight)
        };
        let (latin, others) = (drawn(true).count(), drawn(false).count());
        let alike = drawn(true).filter(|sight| *sight == Sight::Letter).count();
        let is_latin = latin >= FEW && 2 * alike >= latin;
        let pictures = self.letters.iter().filter_map(|(c, glyph)| {
            let draws = match glyph.sight {
                _ if !c.is_alphabetic() => return None,
                Sight::Letter => return None,
                Sight::Nothing => Draws::Picture,
                Sight::Other { loud } if c.is_ascii() => match loud && latin < ALPHABET {
                    _ if is_latin => return None,
                    true => Draws::Picture,
                    false => Draws::Either,
                },
                Sight::Other { loud: true } if others < ALPHABET => Draws::Picture,
                Sight::Other { loud: false } if is_latin || others >= ALPHABET => return None,
                Sight::Other { .. } => Draws::Either,
            };
            Some((*c, draws))
        });
        self.pictures = pictures.collect();
        let letters = self.letters.keys().filter(|c| c.is_alphabetic());
        let letters: HashSet<char> = letters.flat_map(|c| c.to_lowercase()).collect();
        self.is_single = letters.len() == 1;
    }
}

/// The letters of a text, without the codes for how the rest of it looks and
/// without its breaks.
fn shown(text: &str) -> impl Iterator<Item = char> {
    let mut letters = text.chars();
    std::iter::from_fn(move || {
        loop {
            match letters.next()? {
                '§' => drop(letters.next()),
                '\n' => {}
                c => return Some(c),
            }
        }
    })
}

/// Whether nobody would write `text` to say something: one letter again and
/// again or letters in the order they have, as pictures are numbered, or two
/// and three that make no word.
fn says_nothing(text: &str) -> bool {
    let letters: Vec<char> = shown(text).filter(|c| c.is_alphabetic()).collect();
    let steps = |step: u32| {
        let mut pairs = letters.windows(2);
        pairs.all(|pair| pair[1] as u32 == pair[0] as u32 + step)
    };
    let vowel = |c: &char| "aeiouy".contains(c.to_ascii_lowercase());
    steps(0) || steps(1) || (letters.len() <= FEW && !letters.iter().any(vowel))
}

/// The fonts that the game's own ones are made of, all told.
fn in_games(parts: &HashMap<String, Vec<Part>>) -> HashSet<String> {
    let games = ["default", "uniform", "include/default", "include/space"];
    let mut found: HashSet<String> = games.map(str::to_owned).into();
    found.insert(PLAIN.to_owned());
    let mut open: Vec<String> = found.iter().cloned().collect();
    while let Some(id) = open.pop() {
        for part in parts.get(&id).into_iter().flatten() {
            if let Part::Font(id) = part
                && found.insert(id.clone())
            {
                open.push(id.clone());
            }
        }
    }
    found
}

/// An ID without the game's namespace, which it may leave out.
pub(in crate::world) fn bare(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

fn parse(source: &str) -> Parse<Value<'_>> {
    let source = source.trim_start_matches('\u{feff}');
    value::parse_json(source, 0).or_else(|_| value::parse_command(source, 0))
}

/// Put the letters of the font `id` into `font`: what is first there stays.
fn gather(id: &str, parts: &HashMap<String, Vec<Part>>, font: &mut Font, deep: usize) {
    let own = parts.get(id).filter(|_| deep > 0);
    for part in own.into_iter().flatten() {
        match part {
            Part::Letters(letters) => {
                for (c, glyph) in letters {
                    // Whatever the game has a letter for is in front of it.
                    let hidden = font.behind == Behind::Games && !is_private(*c);
                    if !hidden {
                        font.letters.entry(*c).or_insert(*glyph);
                    }
                }
            }
            Part::Font(id) => gather(id, parts, font, deep - 1),
            Part::Unknown if font.behind == Behind::Nothing => font.behind = Behind::Unknown,
            Part::Unknown => {}
        }
    }
    // The game's own letters are below those of a pack.
    match id {
        "include/space" => {
            for (c, advance) in [(' ', SPACE), ('\u{200c}', 0.0)] {
                font.letters.entry(c).or_insert(Glyph::space(advance));
            }
        }
        "default" | "include/default" | "include/unifont" | "uniform"
            if font.behind == Behind::Nothing =>
        {
            font.behind = Behind::Games;
        }
        _ if own.is_none() && font.behind == Behind::Nothing => font.behind = Behind::Unknown,
        _ => {}
    }
}

/// Characters nobody but a map's own font has.
fn is_private(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}')
}

fn providers<R: Read + Seek>(
    root: Value<'_>,
    pack: &mut ZipArchive<R>,
    files: &BTreeMap<String, usize>,
    parts: &mut Vec<Part>,
) -> Parse<()> {
    let [providers] = root.fields(["providers"])?;
    let Some(providers) = providers else {
        return Ok(());
    };
    providers.items(|provider| {
        let [kind, filter, id, advances, file, height, chars] = provider.fields([
            "type", "filter", "id", "advances", "file", "height", "chars",
        ])?;
        // Some are only for those who asked for other letters.
        let mut asked = false;
        if let Some(filter) = filter {
            filter.members(|_, wanted| {
                asked |= wanted.is_true();
                Ok(())
            })?;
        }
        if asked {
            return Ok(());
        }
        let kind = id_of(&kind)?.unwrap_or_default();
        parts.push(match (bare(&kind), id_of(&id)?, advances, chars) {
            ("reference", Some(id), ..) => Part::Font(bare(&id).to_owned()),
            ("space", _, Some(advances), _) => {
                let mut letters = Vec::new();
                advances.members(|c, advance| {
                    let mut chars = c.chars();
                    if let (Some(c), Ok(advance)) = (chars.next(), advance.raw().parse()) {
                        letters.push((c, Glyph::space(advance)));
                    }
                    Ok(())
                })?;
                Part::Letters(letters)
            }
            // The game's own plain letters.
            ("legacy_unicode" | "unihex", ..) => Part::Font(PLAIN.to_owned()),
            ("bitmap", _, _, Some(chars)) if chars.kind == Kind::List => {
                let mut rows = Vec::new();
                chars.items(|row| {
                    rows.push(row.string()?.unwrap_or_default().chars().collect());
                    Ok(())
                })?;
                let file = id_of(&file)?.unwrap_or_default();
                let (namespace, file) = file.split_once(':').unwrap_or(("minecraft", &file));
                let height = height.and_then(Node::number).unwrap_or(8) as f32;
                let own = files.get(&format!("{namespace}/textures/{file}"));
                let own = own.and_then(|index| scan::read_member(pack, *index).ok());
                let letters = match own {
                    Some(picture) => in_picture(&picture, height, &rows),
                    None => in_games_picture(file, height, &rows),
                };
                letters.map_or(Part::Unknown, Part::Letters)
            }
            _ => Part::Unknown,
        });
        Ok(())
    })
}

/// Pixels a line moves on after a letter of which `ink` columns are drawn on.
fn advance(ink: u32, scale: f32) -> f32 {
    ((0.5 + f64::from(ink as f32 * scale)) as i32 + 1) as f32
}

/// The letters of a picture with a cell for each, by the last column of the
/// cell that has anything on it.
#[cfg(feature = "native")]
fn in_picture(png: &[u8], height: f32, rows: &[Vec<char>]) -> Option<Vec<(char, Glyph)>> {
    use png::{Decoder, Transformations};

    let mut decoder = Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let picture = reader.next_frame(&mut pixels).ok()?;
    let (columns, lines) = (rows.first()?.len() as u32, rows.len() as u32);
    let across = picture.width.checked_div(columns)?;
    let down = picture.height.checked_div(lines).filter(|down| *down > 0)?;
    let size = picture.color_type.samples();
    let pixel = |x: u32, y: u32| {
        let at = y as usize * picture.line_size + x as usize * size;
        match pixels[at..at + size] {
            [grey, seen] => [grey, grey, grey, seen],
            [red, green, blue, seen] => [red, green, blue, seen],
            _ => [0; 4],
        }
    };
    let mut letters = Vec::new();
    for (row, cells) in (0..).zip(rows) {
        for (column, c) in (0..columns).zip(cells).filter(|(_, c)| **c != '\0') {
            let cell = |x: u32, y: u32| pixel(column * across + x, row * down + y);
            let ink = (0..across).rev().find(|x| {
                let mut lines = 0..down;
                lines.any(|y| cell(*x, y)[3] != 0)
            });
            let ink = ink.map_or(0, |x| x + 1);
            let sight = match c.is_alphabetic() {
                true => {
                    let size = (across as usize, down as usize);
                    Sight::of(*c, size, height, &|x, y| cell(x as u32, y as u32))
                }
                false => Sight::Letter,
            };
            let advance = advance(ink, height / down as f32);
            letters.push((*c, Glyph { advance, sight }));
        }
    }
    Some(letters)
}

#[cfg(not(feature = "native"))]
fn in_picture(_: &[u8], _: f32, _: &[Vec<char>]) -> Option<Vec<(char, Glyph)>> {
    None
}

/// [`in_picture`] for one of the game, whose letters are known by their widths
/// and in the cells where the game has them.
fn in_games_picture(file: &str, height: f32, rows: &[Vec<char>]) -> Option<Vec<(char, Glyph)>> {
    let (usual, by_code) = match file {
        "font/ascii.png" => (8.0, true),
        "font/nonlatin_european.png" => (8.0, false),
        "font/accented.png" => (12.0, false),
        _ => return None,
    };
    let mut letters = Vec::new();
    for (row, cells) in (0..).zip(rows) {
        for (column, c) in (0..).zip(cells).filter(|(_, c)| **c != '\0') {
            let code = char::from_u32(row * 16 + column);
            let games = code.filter(|code| by_code && code.is_ascii_graphic());
            let ink = halves(games.unwrap_or(*c), false) / 2 - 1;
            letters.push((*c, Glyph::letter(advance(ink, height / usual))));
        }
    }
    Some(letters)
}
