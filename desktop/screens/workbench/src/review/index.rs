//! What is worked out from the lines before they are shown: what a search looks through, what belongs together, what
//! wants to be looked at. Thousands of lines take a while, so all of it happens away from the main thread.

use std::{collections::HashMap, sync::Arc};

use gpui::SharedString;
use moru_frame::Language;

use super::names::{self, Name};
use crate::{
    data::{
        Fault, Kind,
        review::{Review, Row, RowId, RowStatus},
    },
    names::name_of,
};

/// A line by its place among all of them.
pub type Ix = u32;

/// The list of a map's pictures, which stand in no file of their own.
pub const MAP_PICTURES: &str = "level.dat!/pictures";

pub struct FileRows {
    pub path: SharedString,
    pub name: SharedString,
    /// The mod it is of, as that calls itself.
    pub of: Option<SharedString>,
    pub kind: Kind,
    pub rows: Vec<Ix>,
    pub failed: usize,
    pub warnings: usize,
}

/// A picture with words on it.
pub struct PictureRows {
    pub id: SharedString,
    pub file: u32,
    pub rows: Vec<Ix>,
    pub issues: usize,
}

/// How wide each line of a text is, in tenths of its letters' size.
type Widths = Box<[u16]>;

pub struct Sheet {
    pub review: Arc<Review>,
    pub files: Vec<FileRows>,
    file_of: Vec<u32>,
    at: HashMap<RowId, Ix>,
    hay: Vec<Box<str>>,
    widths: Vec<[Widths; 2]>,
    /// What the files are called, and how many lines each name has.
    pub names: Vec<(SharedString, usize)>,
    pub kinds: Vec<(Kind, usize)>,
    /// Those a person should look at, and hasn't.
    pub open: Vec<Ix>,
    pub failed: usize,
    pub warnings: usize,
    pub changed: usize,
    pub corrected: Vec<(Fault, Vec<Ix>)>,
    pub pictures: Vec<PictureRows>,
    picture_of: HashMap<Ix, u32>,
    scene_of: HashMap<Ix, u32>,
    pub uneven: Vec<Name>,
}

/// The picture a line is on, by what its key begins with.
fn picture_id(key: &str) -> Option<&str> {
    let (id, number) = key.strip_suffix("_text")?.rsplit_once('.')?;
    let counts = !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit());
    (counts && !id.is_empty()).then_some(id)
}

fn is_picture(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or(path);
    ["png", "webp", "jpg", "jpeg"]
        .iter()
        .any(|known| end.eq_ignore_ascii_case(known))
}

fn widths(text: &str) -> Widths {
    let line = |line: &str| {
        let tenths: u32 = line
            .chars()
            .map(|letter| match letter {
                'i' | 'l' | 'j' | 'f' | 't' | 'r' | 'I' | ' ' | '.' | ',' | '\'' | ':' | '!' => 3,
                'm' | 'w' | 'M' | 'W' => 9,
                'A'..='Z' => 7,
                ..'\u{1100}' => 6,
                _ => 9,
            })
            .sum();
        tenths.min(u32::from(u16::MAX)) as u16
    };
    text.split('\n').map(line).collect()
}

impl Sheet {
    pub fn of(review: Arc<Review>, language: Language) -> Self {
        let rows = &review.rows;
        let mut files: Vec<FileRows> = Vec::new();
        let mut file_at: HashMap<SharedString, u32> = HashMap::new();
        let mut file_of = Vec::with_capacity(rows.len());
        let mut at = HashMap::with_capacity(rows.len());
        let mut hay = Vec::with_capacity(rows.len());
        let mut wide = Vec::with_capacity(rows.len());
        let mut open = Vec::new();
        let (mut failed, mut warnings, mut changed) = (0, 0, 0);
        let mut corrected: Vec<(Fault, Vec<Ix>)> = Vec::new();
        let mut pictures: Vec<PictureRows> = Vec::new();
        let mut picture_at: HashMap<&str, u32> = HashMap::new();
        let mut picture_of = HashMap::new();
        for (ix, row) in rows.iter().enumerate() {
            let ix = ix as Ix;
            let file = *file_at.entry(row.id.file.clone()).or_insert_with(|| {
                files.push(FileRows::of(&row.id.file, &review, language));
                files.len() as u32 - 1
            });
            let of = &mut files[file as usize];
            of.rows.push(ix);
            let wants =
                matches!(row.status, RowStatus::Failed | RowStatus::Warning) || row.is_left_drawn();
            match row.status {
                RowStatus::Failed => (failed, of.failed) = (failed + 1, of.failed + 1),
                RowStatus::Warning => (warnings, of.warnings) = (warnings + 1, of.warnings + 1),
                _ => {}
            }
            if wants && !row.reviewed {
                open.push(ix)
            }
            changed += usize::from(row.changed);
            if let Some(fix) = &row.corrected {
                match corrected.iter_mut().find(|(fault, _)| *fault == fix.fault) {
                    Some((_, rows)) => rows.push(ix),
                    None => corrected.push((fix.fault, vec![ix])),
                }
            }
            if of.kind == Kind::Pictures
                && let Some(id) = picture_id(&row.id.key)
            {
                let picture = *picture_at.entry(id).or_insert_with(|| {
                    pictures.push(PictureRows {
                        id: id.to_owned().into(),
                        file,
                        rows: Vec::new(),
                        issues: 0,
                    });
                    pictures.len() as u32 - 1
                });
                let of = &mut pictures[picture as usize];
                of.rows.push(ix);
                of.issues += usize::from(wants);
                picture_of.insert(ix, picture);
            }
            file_of.push(file);
            at.insert(row.id.clone(), ix);
            let text = row.text.as_deref().unwrap_or_default();
            hay.push(searchable(row, text));
            wide.push([widths(&row.source), widths(text)]);
        }
        let mut scene_of = HashMap::new();
        for (scene, of) in review.scenes.iter().enumerate() {
            for row in &of.rows {
                if let Some(ix) = at.get(row) {
                    scene_of.insert(*ix, scene as u32);
                }
            }
        }
        let mut names: Vec<(SharedString, usize)> = Vec::new();
        let mut name_at: HashMap<SharedString, usize> = HashMap::new();
        let mut kinds: Vec<(Kind, usize)> = Vec::new();
        for file in &files {
            let name = *name_at.entry(file.name.clone()).or_insert_with(|| {
                names.push((file.name.clone(), 0));
                names.len() - 1
            });
            names[name].1 += file.rows.len();
            match kinds.iter_mut().find(|(kind, _)| *kind == file.kind) {
                Some((_, count)) => *count += file.rows.len(),
                None => kinds.push((file.kind, file.rows.len())),
            }
        }
        names.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        kinds.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let uneven = names::uneven(rows);
        Self {
            files,
            file_of,
            at,
            hay,
            widths: wide,
            names,
            kinds,
            open,
            failed,
            warnings,
            changed,
            corrected,
            pictures,
            picture_of,
            scene_of,
            uneven,
            review,
        }
    }

    pub fn row(&self, ix: Ix) -> &Row {
        &self.review.rows[ix as usize]
    }

    pub fn find(&self, id: &RowId) -> Option<Ix> {
        self.at.get(id).copied()
    }

    pub fn file(&self, ix: Ix) -> &FileRows {
        &self.files[self.file_of[ix as usize] as usize]
    }

    /// The picture a line is on.
    pub fn picture(&self, ix: Ix) -> Option<(usize, &PictureRows)> {
        let picture = *self.picture_of.get(&ix)? as usize;
        Some((picture, &self.pictures[picture]))
    }

    /// Where a map shows it.
    pub fn scene(&self, ix: Ix) -> Option<u32> {
        self.scene_of.get(&ix).copied()
    }

    /// Whether these words, in small letters, are in its key, its file or either text.
    pub fn has(&self, ix: Ix, needle: &str) -> bool {
        self.hay[ix as usize].contains(needle)
    }

    /// The lines before and after it, in its file or on its picture.
    pub fn beside(&self, ix: Ix) -> (Option<Ix>, Option<Ix>) {
        let rows = match self.picture(ix) {
            Some((_, picture)) => &picture.rows,
            None => &self.file(ix).rows,
        };
        let Ok(at) = rows.binary_search(&ix) else {
            return (None, None);
        };
        let before = at.checked_sub(1).map(|at| rows[at]);
        (before, rows.get(at + 1).copied())
    }

    /// How many lines the source and the translation take, where there is room for this much of them.
    pub fn lines(&self, ix: Ix, room: [f32; 2], size: f32) -> [usize; 2] {
        let lines = |side: usize| {
            let room = room[side] * 10. / size;
            self.widths[ix as usize][side]
                .iter()
                .map(|width| (f32::from(*width) / room).ceil().max(1.) as usize)
                .sum()
        };
        [lines(0), lines(1)]
    }
}

impl FileRows {
    fn of(path: &SharedString, review: &Review, language: Language) -> Self {
        let known = review.files.get(path);
        let of = known.and_then(|file| file.name.clone());
        let kind = known.map_or_else(
            || match path.as_ref() {
                MAP_PICTURES => Kind::Pictures,
                path if path.starts_with("level.dat!/") => Kind::World,
                path if is_picture(path) => Kind::Pictures,
                _ => Kind::Language,
            },
            |file| file.kind,
        );
        Self {
            path: path.clone(),
            name: of.clone().unwrap_or_else(|| name_of(path, language)),
            of,
            kind,
            rows: Vec::new(),
            failed: 0,
            warnings: 0,
        }
    }
}

fn searchable(row: &Row, text: &str) -> Box<str> {
    let (key, file, source) = (&row.id.key, &row.id.file, &row.source);
    let mut hay = String::with_capacity(key.len() + file.len() + source.len() + text.len() + 3);
    for part in [key, file, source, text] {
        hay.extend(part.chars().flat_map(char::to_lowercase));
        hay.push('\n');
    }
    hay.into()
}

// --- Which of them are shown ---

/// What the person looks for. Several states show the lines that are in any of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sieve {
    pub failed: bool,
    pub warnings: bool,
    pub changed: bool,
    pub name: Option<SharedString>,
    pub kind: Option<Kind>,
    pub words: String,
}

impl Sieve {
    pub fn has_state(&self) -> bool {
        self.failed || self.warnings || self.changed
    }

    fn takes(&self, row: &Row) -> bool {
        !self.has_state()
            || self.failed && row.status == RowStatus::Failed
            || self.warnings && row.status == RowStatus::Warning
            || self.changed && row.changed
    }
}

/// What lines stand together under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Head {
    File(u32),
    Picture(u32),
    /// Where a map shows them.
    Scene(u32),
}

pub struct Group {
    pub of: Head,
    pub rows: Vec<Ix>,
}

/// The lines that get through, by what they stand together under. A map's lines go by the scene they are in.
pub fn sift(sheet: &Sheet, sieve: &Sieve, by_scene: bool) -> Vec<Group> {
    let needle: String = sieve
        .words
        .trim()
        .chars()
        .flat_map(char::to_lowercase)
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut at: HashMap<Head, usize> = HashMap::new();
    for (ix, row) in sheet.review.rows.iter().enumerate() {
        let file = sheet.file_of[ix];
        let of = &sheet.files[file as usize];
        let fits = sieve.takes(row)
            && sieve.name.as_ref().is_none_or(|name| *name == of.name)
            && sieve.kind.is_none_or(|kind| kind == of.kind)
            && (needle.is_empty() || sheet.has(ix as Ix, &needle));
        if !fits {
            continue;
        }
        let ix = ix as Ix;
        let scene = || sheet.scene_of.get(&ix).filter(|_| by_scene);
        let head = match (sheet.picture_of.get(&ix), scene()) {
            (Some(picture), _) => Head::Picture(*picture),
            (None, Some(scene)) => Head::Scene(*scene),
            (None, None) => Head::File(file),
        };
        let group = *at.entry(head).or_insert_with(|| {
            groups.push(Group {
                of: head,
                rows: Vec::new(),
            });
            groups.len() - 1
        });
        groups[group].rows.push(ix);
    }
    groups
}

/// One line of the list: the head of a group, or a line under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Head(usize),
    Row(Ix),
}

/// The list as it stands, without what is folded away.
pub fn unfolded(groups: &[Group], folded: impl Fn(Head) -> bool) -> Vec<Item> {
    let mut items = Vec::new();
    for (ix, group) in groups.iter().enumerate() {
        items.push(Item::Head(ix));
        if !folded(group.of) {
            items.extend(group.rows.iter().copied().map(Item::Row));
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::review::{File, Scene};

    fn row(file: &str, key: &str, source: &str, text: &str, status: RowStatus) -> Row {
        Row {
            id: RowId {
                file: file.to_owned().into(),
                key: key.to_owned().into(),
            },
            source: source.to_owned().into(),
            text: Some(text.to_owned().into()),
            status,
            messages: Vec::new(),
            revision: 0,
            reviewed: false,
            changed: false,
            corrected: None,
            drawn: false,
        }
    }

    fn sheet() -> Sheet {
        let signs = "level.dat!/signs/overworld";
        let rows = vec![
            row(
                signs,
                "gate.0",
                "North Gate",
                "북쪽 성문",
                RowStatus::Passed,
            ),
            row(
                MAP_PICTURES,
                "pic.0_text",
                "LEVEL 1",
                "레벨 1",
                RowStatus::Passed,
            ),
            row(signs, "gate.1", "Keep Out", "출입 금지", RowStatus::Failed),
            row(
                MAP_PICTURES,
                "pic.1_text",
                "JUMP",
                "뛰세요",
                RowStatus::Warning,
            ),
            row("lang/en_us.json", "a", "Straße", "길", RowStatus::Warning),
        ];
        let scenes = vec![Scene {
            rows: vec![rows[0].id.clone(), rows[2].id.clone()],
            holder: None,
            dimension: None,
            at: None,
            file: None,
        }];
        let mod_file = File {
            name: Some("Roads".into()),
            kind: Kind::Language,
        };
        let review = Review {
            reading: 0,
            revision: 0,
            rows: rows.into(),
            files: Arc::new([("lang/en_us.json".into(), mod_file)].into()),
            scenes: scenes.into(),
            batches: Vec::new(),
            terms: Arc::new([]),
            languages: ("en_us".into(), "ko_kr".into()),
            model: None,
            busy: None,
            problem: None,
            draft: None,
            refused: None,
            retranslating: None,
            price: None,
            receipt: None,
            fonts: Arc::default(),
            map_waits: None,
            looks: 0,
        };
        Sheet::of(Arc::new(review), Language::Korean)
    }

    fn shown(sheet: &Sheet, sieve: &Sieve, by_scene: bool) -> Vec<(Head, Vec<Ix>)> {
        sift(sheet, sieve, by_scene)
            .into_iter()
            .map(|group| (group.of, group.rows))
            .collect()
    }

    #[test]
    fn lines_stand_by_their_picture_and_scene() {
        let sheet = sheet();
        let all = Sieve::default();
        assert_eq!(
            shown(&sheet, &all, true),
            [
                (Head::Scene(0), vec![0, 2]),
                (Head::Picture(0), vec![1, 3]),
                (Head::File(2), vec![4]),
            ]
        );
        assert_eq!(shown(&sheet, &all, false)[0], (Head::File(0), vec![0, 2]));
        assert_eq!(sheet.beside(2), (Some(0), None));
        assert_eq!(sheet.beside(1), (None, Some(3)));
        assert_eq!(sheet.open, [2, 3, 4]);
    }

    #[test]
    fn a_search_goes_through_words_keys_and_files() {
        let sheet = sheet();
        let look = |words: &str| {
            let sieve = Sieve {
                words: words.to_owned(),
                ..Sieve::default()
            };
            let groups = sift(&sheet, &sieve, false);
            groups
                .into_iter()
                .flat_map(|group| group.rows)
                .collect::<Vec<_>>()
        };
        assert_eq!(look(" keep "), [2]);
        assert_eq!(look("성문"), [0]);
        assert_eq!(look("GATE."), [0, 2]);
        assert_eq!(look("STRAße"), [4]);
        assert_eq!(look("없는 말"), [0u32; 0]);
    }

    #[test]
    fn states_add_up_and_the_rest_narrows() {
        let sheet = sheet();
        let mut sieve = Sieve {
            failed: true,
            warnings: true,
            ..Sieve::default()
        };
        let count = |sieve: &Sieve| -> usize {
            sift(&sheet, sieve, false)
                .iter()
                .map(|group| group.rows.len())
                .sum()
        };
        assert_eq!(count(&sieve), 3);
        sieve.kind = Some(Kind::World);
        assert_eq!(count(&sieve), 1);
        sieve.kind = None;
        sieve.name = Some("Roads".into());
        assert_eq!(count(&sieve), 1);
    }

    #[test]
    fn a_folded_group_leaves_its_head() {
        let sheet = sheet();
        let groups = sift(&sheet, &Sieve::default(), true);
        let items = unfolded(&groups, |head| head == Head::Scene(0));
        assert_eq!(
            items,
            [
                Item::Head(0),
                Item::Head(1),
                Item::Row(1),
                Item::Row(3),
                Item::Head(2),
                Item::Row(4),
            ]
        );
    }

    #[test]
    fn a_picture_is_told_by_its_key() {
        assert_eq!(picture_id("pic-left.12_text"), Some("pic-left"));
        assert_eq!(picture_id("a.b.0_text"), Some("a.b"));
        assert_eq!(picture_id("a.b_text"), None);
        assert_eq!(picture_id(".0_text"), None);
    }
}
