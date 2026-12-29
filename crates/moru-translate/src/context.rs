//! A job's rows as scenes: what a player reads together goes to one
//! translator and one reviewer, in the order it is read, with what the rows
//! don't say themselves.
//!
//! A map's scan makes its own scenes. Here the rest is read from the keys of
//! a modpack's files: a quest is its title, its text and its tasks, an item
//! its name and its tooltip.

mod quests;
mod values;
mod what;

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use indexmap::IndexMap;
use moru_core::batching::Entries;
use moru_core::glossary::miner::{clean_text, name_key_prefix};
use moru_core::handlers::Handler;
use moru_core::lines::{is_spoken, numbered};
use moru_core::placeholder::plain;
use moru_core::scene::{DataText, RowRef, SAID_BY, Scene, SceneKind, component_of};
use regex::Regex;

pub use quests::QuestOrder;
pub use values::Values;
use what::{LEFT_TO_DO, What};

use crate::graph::is_name_entry;
use crate::job::{JobDir, JobError, write_atomic};
use crate::lane::LaneFile;

/// Rows that go into one scene, unless one quest or book entry has more.
pub(crate) const MAX_ROWS: usize = 30;
const MAX_NOTE_CHARS: usize = 40;
/// The IDs of quests have at least so many digits.
const MIN_ID: usize = 8;
/// Things that two parts of a file have to share to be read side by side.
const MIN_SHARED: usize = 3;
/// Parts of a file that one thing is in at most.
const MAX_PARTS: usize = 6;

const SCENES_FILE: &str = "scenes.json";

/// Keep `known`, the scenes that a scan made, with the job: whoever asks for
/// some of its rows again tells the same of them.
pub(crate) fn save(job: &JobDir, known: &[Scene]) -> Result<(), JobError> {
    let path = job.dir.join(SCENES_FILE);
    if known.is_empty() && !path.exists() {
        return Ok(());
    }
    let mut scenes = known.to_vec();
    // Where they show is in the save.
    scenes.iter_mut().for_each(|scene| scene.shown.clear());
    let text = serde_json::to_vec(&scenes).expect("scenes serialize");
    write_atomic(&path, &text).map_err(|error| JobError::Io(path, error))
}

/// What [`save`] kept of the scenes with rows of `file`; none without any.
pub(crate) fn kept(job: &JobDir, file: &str) -> Vec<Scene> {
    let text = std::fs::read(job.dir.join(SCENES_FILE)).ok();
    let scenes = text.and_then(|text| serde_json::from_slice::<Vec<Scene>>(&text).ok());
    let mut scenes = scenes.unwrap_or_default();
    scenes
        .iter_mut()
        .for_each(|scene| scene.retain(|row| row.file == file));
    scenes.retain(|scene| !scene.rows.is_empty());
    scenes
}

/// Every row of `files` in one scene: `known`, which a map's scan made, and
/// for the rest scenes read from the files, quests in the `order` they have
/// in their book.
pub fn scenes(files: &[LaneFile], known: &[Scene], order: &QuestOrder) -> Vec<Scene> {
    let mut scenes = known.to_vec();
    if scenes.iter().any(|scene| !scene.texts.is_empty()) {
        // A text is one row by now, under the key of its first line.
        let rows: HashMap<&str, &Entries> = files
            .iter()
            .map(|file| (file.path.as_str(), &file.source))
            .collect();
        for scene in &mut scenes {
            scene.retain(|row| {
                let rows = rows.get(row.file.as_str());
                rows.is_none_or(|rows| rows.contains_key(&row.key))
            });
        }
        scenes.retain(|scene| !scene.rows.is_empty());
    }
    let taken: HashSet<(&str, &str)> = known
        .iter()
        .flat_map(|scene| &scene.rows)
        .map(|row| (row.file.as_str(), row.key.as_str()))
        .collect();
    let map = files
        .iter()
        .any(|file| file.handler == Handler::World.name());
    for file in files {
        let rows: Vec<(&str, &str)> = file
            .source
            .iter()
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .filter(|(key, _)| !taken.contains(&(file.path.as_str(), *key)))
            .collect();
        if !rows.is_empty() {
            FileScenes::of(file, order, map).read(&rows, &mut scenes);
        }
    }
    scenes
}

/// What a file is, as far as its path says.
struct FileScenes<'f> {
    file: &'f LaneFile,
    handler: Option<Handler>,
    /// The mod's ID; empty when the path does not say.
    space: String,
    /// `the mod create`, or the file.
    place: String,
    /// Where its quests stand, when they are in files of their own.
    order: Option<&'f QuestOrder>,
    quests: &'f QuestOrder,
    /// Who talks in it, as far as its keys say.
    speakers: HashSet<&'f str>,
}

/// Rows about one thing.
struct Subject<'f> {
    kind: SceneKind,
    /// The part of the key that names it.
    stem: String,
    /// Its chapter in the book and its place there, for a quest whose text
    /// stands apart; the last for any other.
    place: (usize, usize),
    rows: Vec<Placed<'f>>,
}

struct Placed<'f> {
    key: &'f str,
    text: &'f str,
    note: String,
}

impl<'f> FileScenes<'f> {
    fn of(file: &'f LaneFile, order: &'f QuestOrder, map: bool) -> Self {
        let handler = Handler::REGISTRY
            .into_iter()
            .chain([Handler::Other])
            .find(|handler| handler.name() == file.handler);
        let path = file.path.replace('\\', "/");
        let space = space(&path).to_owned();
        // A modpack calls its own datapack what it likes.
        let is_own = handler == Some(Handler::Datapack) && !path.contains(".jar!/");
        let place = match space.as_str() {
            "" => format!("the file {path}"),
            _ if map => "the map".to_owned(),
            "minecraft" => "the modpack".to_owned(),
            _ if is_own => "the modpack".to_owned(),
            space => format!("the mod {space}"),
        };
        let apart = handler == Some(Handler::FtbQuests) && quests::has_texts_apart(&path);
        let spoken = file.source.keys().filter(|key| is_spoken(key));
        let speakers = spoken.filter_map(|key| speaker(key, &space)).collect();
        FileScenes {
            file,
            handler,
            space,
            place,
            order: apart.then_some(order),
            quests: order,
            speakers,
        }
    }

    /// What the row is where its key hardly says so.
    fn what<'k>(&self, key: &'k str) -> Option<What<'k>> {
        What::of(self.handler, &self.file.path, key)
    }

    fn read(&self, rows: &[(&'f str, &'f str)], scenes: &mut Vec<Scene>) {
        // A line of several styles is a row for each of its pieces with words.
        let piece = |key: &'f str| match self.handler {
            Some(Handler::Datapack) => component_of(key),
            _ => piece(key),
        };
        let mut pieces: HashMap<&str, Vec<u64>> = HashMap::new();
        for (line, piece) in rows.iter().filter_map(|&(key, _)| piece(key)) {
            pieces.entry(line).or_default().push(piece);
        }
        let place = |key: &'f str| {
            let (line, piece) = piece(key)?;
            let all = &pieces[line];
            let before = all.iter().filter(|other| **other < piece).count();
            (all.len() > 1).then(|| format!("piece {} of {}", before + 1, all.len()))
        };
        let found: Vec<(SceneKind, String)> =
            rows.iter().map(|(key, _)| self.subject(key)).collect();
        let stems = found
            .iter()
            .filter(|(kind, _)| *kind == SceneKind::Interface)
            .map(|(_, stem)| stem.as_str());
        let beside = match self.handler {
            Some(Handler::Language) => beside(stems),
            _ => HashMap::new(),
        };
        let mut subjects: IndexMap<(SceneKind, String), Vec<(&'f str, &'f str)>> = IndexMap::new();
        for ((kind, stem), &row) in found.iter().zip(rows) {
            let stem = match stem.rsplit_once('.') {
                Some((part, id)) if let Some(with) = beside.get(part) => format!("{with}.{id}"),
                _ => stem.clone(),
            };
            subjects.entry((*kind, stem)).or_default().push(row);
        }
        // A tooltip alone is the interface's, a name alone just a name.
        let mut subjects: Vec<Subject<'f>> = subjects
            .into_iter()
            .map(|((kind, stem), mut rows)| {
                let kind = match kind {
                    SceneKind::Tooltip
                        if rows.iter().all(|(key, text)| is_name_entry(key, text)) =>
                    {
                        SceneKind::Names
                    }
                    kind => kind,
                };
                match self.handler {
                    // The mod's own order, its name first.
                    Some(Handler::Language) => {
                        rows.sort_by_key(|(key, text)| !is_title(key, text));
                    }
                    // The file's: nobody here knows what comes first.
                    Some(Handler::Other) => {}
                    _ if let Some(what) = self.what(rows[0].0) => {
                        rows.sort_by_cached_key(|(key, _)| (what.rank(key), order(key)));
                    }
                    // A quest's own text, then its tasks, as its file has them.
                    _ => rows.sort_by_cached_key(|(key, _)| {
                        let read = order(key);
                        (read[0].0, self.placed(key).1, read)
                    }),
                }
                let mut rows: Vec<Placed<'f>> = rows
                    .into_iter()
                    .map(|(key, text)| {
                        let note = self.note(kind, key, text);
                        let note = match place(key) {
                            Some(place) if note.is_empty() => place,
                            Some(place) => format!("{note}, {place}"),
                            None => note,
                        };
                        Placed { key, text, note }
                    })
                    .collect();
                // What stands beside a quest in the book tells what its title
                // is about.
                if kind == SceneKind::Quest
                    && let Some(about) = self.quests.about(&self.file.path, &stem)
                    && let Some(first) = rows.first_mut()
                {
                    let note = std::mem::take(&mut first.note);
                    let parts = [note.as_str(), about].into_iter();
                    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
                    first.note = parts.join("; ");
                }
                Subject {
                    kind,
                    place: self.placed(&stem),
                    stem,
                    rows,
                }
            })
            .collect();
        if !matches!(self.handler, Some(Handler::Language | Handler::Other)) {
            subjects.sort_by_cached_key(|subject| {
                // All signs of a building, then all it has in its chests.
                let kind = self.what(subject.rows[0].key).map(|_| subject.kind);
                (subject.place, kind, order(&subject.stem))
            });
        }
        let mut open: Vec<Subject<'f>> = Vec::new();
        for subject in subjects {
            let rows: usize = open.iter().map(|subject| subject.rows.len()).sum();
            let joins = open.last().is_some_and(|last| {
                let what = self.what(subject.rows[0].key);
                last.kind == subject.kind
                    && last.place.0 == subject.place.0
                    && subject.kind != SceneKind::Dialogue
                    && what == self.what(last.rows[0].key)
                    && what != Some(What::Data(DataText::Book))
                    && rows + subject.rows.len() <= MAX_ROWS
            });
            if !joins && !open.is_empty() {
                scenes.push(self.scene(std::mem::take(&mut open)));
            }
            open.push(subject);
        }
        if !open.is_empty() {
            scenes.push(self.scene(open));
        }
    }

    fn placed(&self, key: &str) -> (usize, usize) {
        self.order
            .and_then(|order| order.place(key))
            .map_or((usize::MAX, usize::MAX), |place| (place.chapter, place.at))
    }

    /// The kind of the scene a key's row belongs to, and the part of the key
    /// that every row about the same thing has.
    fn subject(&self, key: &str) -> (SceneKind, String) {
        if let Some(what) = self.what(key) {
            return (what.kind(), what.stem(key).to_owned());
        }
        match self.handler {
            Some(Handler::World) => (SceneKind::World, stem(key)),
            Some(Handler::FtbQuests) if let Some(order) = self.order => {
                let quest = order.place(key).and_then(|place| place.quest.as_ref());
                let stem = match quest {
                    Some(quest) => format!("quest.{quest}"),
                    None => key.splitn(3, '.').take(2).collect::<Vec<_>>().join("."),
                };
                (SceneKind::Quest, stem)
            }
            Some(
                Handler::FtbQuests
                | Handler::TheVaultQuest
                | Handler::BetterQuesting
                | Handler::Heracles,
            ) => (SceneKind::Quest, quest(key)),
            Some(Handler::Guide | Handler::Patchouli | Handler::TConstruct) => {
                (SceneKind::Book, String::new())
            }
            // Each script of Triumph makes one.
            Some(Handler::Other) if is_in_folder(&self.file.path, &["triumph/"]) => {
                (SceneKind::Advancement, String::new())
            }
            Some(Handler::Other) if is_of_a_book(&self.file.path, key) => {
                (SceneKind::Book, String::new())
            }
            Some(Handler::Other) if is_in_folder(&self.file.path, &["quest"]) => {
                (SceneKind::Quest, quest(key))
            }
            _ if is_name_kind(key) => (SceneKind::Tooltip, thing(key)),
            _ if ADVANCEMENT_RE.is_match(key) => (SceneKind::Advancement, stem(key)),
            _ if QUEST_TABLE_RE.is_match(key) => (SceneKind::Quest, stem(key)),
            _ if is_spoken(key) => (SceneKind::Dialogue, stem(key)),
            _ => (SceneKind::Interface, stem(key)),
        }
    }

    /// What is particular to a row, in a word or two.
    fn note(&self, kind: SceneKind, key: &str, text: &str) -> String {
        if let Some(what) = self.what(key) {
            return what.note(key);
        }
        let field = field(key);
        match kind {
            SceneKind::Names => match name_key_prefix(key).map(str::to_lowercase) {
                Some(kind) if kind == "entity" => "mob".to_owned(),
                kind => kind.unwrap_or_default(),
            },
            SceneKind::Quest => {
                if key.contains("tasks") || key.starts_with("task.") {
                    "task".to_owned()
                } else if key.contains("rewards") || key.starts_with("reward") {
                    "reward".to_owned()
                } else if key.contains("hover") {
                    "hover text".to_owned()
                } else {
                    match field.as_str() {
                        "title" | "name" => "title".to_owned(),
                        "subtitle" | "quest_subtitle" | "chapter_subtitle" => "subtitle".to_owned(),
                        _ => String::new(),
                    }
                }
            }
            SceneKind::Book => match field.as_str() {
                "name" => "title".to_owned(),
                "title" => "heading".to_owned(),
                _ => String::new(),
            },
            SceneKind::Advancement => match field.as_str() {
                "title" | "name" | "settitle" => "title".to_owned(),
                "addcriteria" => LEFT_TO_DO.to_owned(),
                _ => String::new(),
            },
            SceneKind::Tooltip if is_name_entry(key, text) => "name".to_owned(),
            SceneKind::Dialogue => {
                let own = speaker(key, &self.space);
                // `spouse.farewell/2`, who has a dialogue elsewhere.
                let first = || key.split(['.', '/']).next();
                own.or_else(|| first().filter(|first| self.speakers.contains(first)))
                    .map_or_else(
                        // Together these are one voice of the brief.
                        || format!("{SAID_BY}somebody"),
                        |who| format!("{SAID_BY}{}", spoken(who)),
                    )
            }
            // The line above it says what the thing is.
            SceneKind::Tooltip if words(text) > 4 => String::new(),
            SceneKind::Interface if let Some(sound) = sound(key) => {
                format!("sound, {}", self.tail(sound))
            }
            SceneKind::Tooltip | SceneKind::Interface => self.tail(key),
            _ => String::new(),
        }
    }

    fn scene(&self, subjects: Vec<Subject<'f>>) -> Scene {
        let kind = subjects[0].kind;
        let stem = &subjects[0].stem;
        let rows: Vec<&Placed<'f>> = subjects.iter().flat_map(|subject| &subject.rows).collect();
        let mut notes: Vec<String> = rows.iter().map(|row| row.note.clone()).collect();
        let about = match kind {
            _ if let Some(what) = self.what(rows[0].key) => {
                let title = (rows[0].note == "title").then(|| clean_text(rows[0].text));
                let path = self.file.path.replace('\\', "/");
                what.about(&self.place, &path, title.as_deref())
            }
            SceneKind::Names => {
                let mut kinds: Vec<&str> = notes.iter().map(String::as_str).collect();
                kinds.sort_unstable();
                kinds.dedup();
                match kinds[..] {
                    [kind] if !kind.is_empty() => {
                        let about = format!("Names of {}, all of the kind {kind}", self.place);
                        notes.clear();
                        about
                    }
                    _ => format!("Names of {}", self.place),
                }
            }
            SceneKind::Tooltip => format!(
                "Things of {}, each with the lines that explain it",
                self.place
            ),
            SceneKind::Advancement => format!(
                "Advancements of {}: a title, then what to do for it",
                self.place
            ),
            SceneKind::Quest => match self.chapter(subjects[0].place.0) {
                Some(chapter) => format!("Quests of the chapter \"{chapter}\""),
                None => "Quests".to_owned(),
            },
            SceneKind::Book => self.entry(&rows),
            SceneKind::Dialogue => format!(
                "Dialogue `{stem}` of {}, one of these lines at a time",
                self.place
            ),
            SceneKind::World => "Text in a map's world".to_owned(),
            SceneKind::Interface => match self.handler {
                Some(Handler::Origins) => {
                    "Origins a player chooses from, and their powers".to_owned()
                }
                Some(Handler::PuffishSkills) => "Skills a player learns".to_owned(),
                _ => format!("Interface and messages of {}", self.place),
            },
        };
        if notes.iter().all(String::is_empty) {
            notes.clear();
        }
        Scene {
            id: format!("{}#{}", self.file.path, rows[0].key),
            kind,
            rows: rows
                .iter()
                .map(|row| RowRef {
                    file: self.file.path.clone(),
                    key: row.key.to_owned(),
                })
                .collect(),
            about,
            notes,
            shown: Vec::new(),
            texts: Vec::new(),
        }
    }

    /// The end of a key, which says what its text is for or about.
    fn tail(&self, key: &str) -> String {
        // The mod is in the heading.
        let own = format!("{}:", self.space);
        let mut segments: Vec<&str> = key
            .split('.')
            .map(|segment| segment.strip_prefix(&own).unwrap_or(segment))
            .filter(|segment| *segment != self.space)
            .collect();
        while segments.len() > 2
            && matches!(
                segments[0],
                "gui" | "screen" | "text" | "tooltip" | "message" | "msg" | "container"
            )
        {
            segments.remove(0);
        }
        let from = segments.len().saturating_sub(3);
        let tail = segments[from..].join(".");
        match tail.char_indices().rev().nth(MAX_NOTE_CHARS) {
            Some((cut, _)) => tail[cut..].to_owned(),
            None => tail,
        }
    }

    /// The title of the chapter with `number` in a book, or of the one that
    /// the file is, which else is called what its file is.
    fn chapter(&self, number: usize) -> Option<String> {
        let title = |key: &str| self.file.source.get(key).map(|title| clean_text(title));
        match self.order {
            Some(order) => title(&format!("chapter.{}.title", order.chapter(number)?)),
            None => Some(
                title("title")
                    .or_else(|| title("name"))
                    .unwrap_or_else(|| spoken(file_name(&self.file.path))),
            ),
        }
    }

    /// `Guide book "black book", entry "Soul Energy"`.
    fn entry(&self, rows: &[&Placed<'f>]) -> String {
        let path = self.file.path.replace('\\', "/");
        let book = path
            .split_once("patchouli_books/")
            .and_then(|(_, rest)| rest.split('/').next())
            .map(|book| format!("Guide book \"{}\"", spoken(book)))
            .unwrap_or_else(|| format!("Guide book of {}", self.place));
        let titled = rows.iter().find(|row| row.note == "title");
        match titled {
            Some(title) => format!("{book}, entry \"{}\"", clean_text(title.text)),
            None => format!("{book}, {}", spoken(file_name(&path))),
        }
    }
}

// --- keys ---------------------------------------------------------------------

/// The ID of the mod whose file is at `path`, the innermost where one brings
/// along the files of another; nothing when it doesn't say.
fn space(path: &str) -> &str {
    let below = |folder: &str| path.rsplit_once(folder)?.1.split('/').next();
    let first = |root: &str| path.strip_prefix(root)?.split('/').next();
    below("assets/")
        .or_else(|| first("resources/"))
        .or_else(|| below("/data/"))
        .or_else(|| first("config/").filter(|_| path.contains("/lang/")))
        .unwrap_or_default()
}

/// Whether a row with this note is what a button says. What the note goes on
/// with behind a comma is about something else, and so is the class it is in.
pub(crate) fn is_button(note: &str) -> bool {
    const BESIDE: [&str; 7] = ["tooltip", "desc", "hint", "info", "hover", "lore", "narrat"];
    let own = note.split(',').next().unwrap_or(note).to_lowercase();
    let mut words = own.split(|c: char| !c.is_ascii_alphanumeric());
    words.any(|word| word.ends_with("button") || matches!(word, "buttons" | "btn"))
        && !own.starts_with("in ")
        && !BESIDE.iter().any(|other| own.contains(other))
}

/// What `file` is a part of, where the same words mean the same: the mod, the
/// pack or the quest book it is in, else itself.
pub(crate) fn home(file: &str) -> &str {
    let own = file.split_once('/').filter(|(own, _)| *own == "kubejs");
    let end = || {
        ["/assets/", "/data/", "/quests/"]
            .iter()
            .find_map(|part| file.find(part))
    };
    match own {
        Some((own, _)) => own,
        None => &file[..end().unwrap_or(file.len())],
    }
}

/// Who says the line at `key`: `guard` of `guard.dialogue.main/3`, `miller` of
/// `dialogue.mill.miller.2` in the mod `mill`.
fn speaker<'k>(key: &'k str, space: &str) -> Option<&'k str> {
    let segments: Vec<&str> = key.split(['.', '/']).collect();
    let at = segments.iter().position(|part| SPEECH_RE.is_match(part))?;
    let after = |steps: usize| segments.get(at + steps).copied();
    let who = match at.checked_sub(1).map(|at| segments[at]) {
        Some(who) if who != space => Some(who),
        Some(_) => after(1),
        None if after(1) == Some(space) => after(2),
        None => None,
    };
    who.filter(|who| !who.chars().all(|c| c.is_ascii_digit()))
}

static SPEECH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:dialog(?:ue)?s?|conversations?|speech|chatter)$").expect("speech pattern")
});
static ADVANCEMENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[.:])advancements?[.:]").expect("advancement pattern"));
/// FTB Quests' own language tables, `quest.3A…F0.title`.
static QUEST_TABLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\.)(?:quest|task|chapter|reward|chapter_group|file)\.[0-9A-F]{8,16}\.")
        .expect("quest table pattern")
});
static JSONSEG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"::jsonseg\[(\d+)\]$").expect("jsonseg pattern"));
/// Last key segments that name a field of a thing rather than a thing.
const FIELDS: [&str; 29] = [
    "title",
    "name",
    "subtitle",
    "description",
    "desc",
    "text",
    "tooltip",
    "tooltips",
    "lore",
    "info",
    "summary",
    "header",
    "hint",
    "usage",
    "flavor",
    "flavour",
    "details",
    "condition",
    "behaviour",
    "behavior",
    "control",
    "action",
    "landing_text",
    "quest_desc",
    "quest_subtitle",
    "chapter_subtitle",
    "hover",
    "message",
    "line",
];

/// What the key of a sound's subtitle says of the sound: `entity.ghoul.hurt`
/// of `subtitles.entity.ghoul.hurt`.
fn sound(key: &str) -> Option<&str> {
    let (before, sound) = key.split_once("subtitles.")?;
    (before.matches('.').count() < 2).then_some(sound)
}

/// The line a key's row is a piece of, and which one: `description[3]` and
/// 1 of `description[3]::jsonseg[1]`.
fn piece(key: &str) -> Option<(&str, u64)> {
    let found = JSONSEG_RE.captures(key)?;
    let line = &key[..found.get(0)?.start()];
    Some((line, found[1].parse().ok()?))
}

/// The last segment without its number: `description` of
/// `quests[0].description[3]::jsonseg[1]`.
fn field(key: &str) -> String {
    let base = piece(key).map_or(key, |(line, _)| line);
    let (base, _) = numbered(base);
    base.rsplit(['.', '/'])
        .next()
        .unwrap_or(base)
        .to_lowercase()
}

/// Whether the row names what the others are about.
fn is_title(key: &str, text: &str) -> bool {
    is_name_entry(key, text) || matches!(field(key).as_str(), "title" | "name")
}

/// What the rows of one thing have in common: the key without its number,
/// its fields and what tells `glyph_name.x` from `glyph_desc.x`.
fn stem(key: &str) -> String {
    let base = piece(key).map_or(key, |(line, _)| line);
    let (base, _) = numbered(base);
    let mut segments: Vec<&str> = base.split('.').collect();
    while segments.len() > 1
        && segments
            .last()
            .is_some_and(|last| FIELDS.contains(&numbered(last).0.to_lowercase().as_str()))
    {
        segments.pop();
    }
    let bare = segments.iter().map(|segment| {
        [
            "_name",
            "_desc",
            "_description",
            "_title",
            "_tooltip",
            "_text",
        ]
        .iter()
        .find_map(|suffix| segment.strip_suffix(suffix))
        .unwrap_or(segment)
    });
    bare.collect::<Vec<_>>().join(".")
}

/// Parts of a file that are about the same things, each with the first of
/// them: `guide.entry` for `guide.page.text` when most of `guide.entry.mill`,
/// `guide.entry.dam` and so on have a `guide.page.text.mill` too.
fn beside<'s>(stems: impl Iterator<Item = &'s str>) -> HashMap<&'s str, &'s str> {
    let mut parts: IndexMap<&str, usize> = IndexMap::new();
    let mut things: IndexMap<&str, Vec<usize>> = IndexMap::new();
    let mut seen = HashSet::new();
    for (part, thing) in stems.filter_map(|stem| stem.rsplit_once('.')) {
        if seen.insert((part, thing)) {
            let entry = parts.entry(part);
            let at = entry.index();
            *entry.or_default() += 1;
            things.entry(thing).or_default().push(at);
        }
    }
    let mut shared: HashMap<(usize, usize), usize> = HashMap::new();
    // What stands in more places is a word like `title`.
    for places in things.values().filter(|places| places.len() <= MAX_PARTS) {
        for (at, &part) in places.iter().enumerate() {
            for &with in &places[..at] {
                *shared.entry((part, with)).or_default() += 1;
            }
        }
    }
    let mut together: Vec<(usize, usize)> = shared
        .into_iter()
        .filter(|((part, with), both)| {
            *both >= MIN_SHARED && both * 2 >= parts[*part].min(parts[*with])
        })
        .map(|(pair, _)| pair)
        .collect();
    together.sort_unstable();
    let mut first: Vec<usize> = (0..parts.len()).collect();
    for (part, with) in together {
        if first[part] == part {
            first[part] = first[with];
        }
    }
    let of = |at: usize| *parts.get_index(at).expect("a part").0;
    let others = first
        .iter()
        .enumerate()
        .filter(|(part, with)| part != *with);
    others.map(|(part, &with)| (of(part), of(with))).collect()
}

/// What the keys of texts like the one at `key` have in common:
/// `quests.description` of `quests[3].description[0]`, `guide.page.text` of
/// `guide.page.text.old_mill.2`.
pub(crate) fn family(key: &str) -> String {
    let base = piece(key).map_or(key, |(line, _)| line);
    let segments = base.split(['.', '/', ':']).map(|part| numbered(part).0);
    let named = |part: &&str| !part.is_empty() && !part.chars().any(|c| c.is_ascii_digit());
    let mut segments: Vec<&str> = segments.filter(named).collect();
    match (segments.first(), segments.last()) {
        (Some(first), Some(last)) if FIELDS.contains(&last.to_lowercase().as_str()) => {
            format!("{first}.{last}")
        }
        _ => {
            segments.pop();
            segments.join(".")
        }
    }
}

/// Whether a row of a file that only its mod knows is of a page: a paragraph
/// of a text file, or anything from where the books are.
fn is_of_a_book(path: &str, key: &str) -> bool {
    let is_paragraph = ["text.", "heading.", "page."]
        .iter()
        .any(|of| key.starts_with(of));
    is_paragraph || is_in_folder(path, &["book", "guide", "manual", "wiki"])
}

/// Whether one of the folders or the name of the file has one of the words.
fn is_in_folder(path: &str, words: &[&str]) -> bool {
    let inside = path.rsplit("!/").next().unwrap_or(path).to_lowercase();
    words.iter().any(|word| inside.contains(word))
}

/// The quest a row is of: `quests[3]` of `quests[3].tasks[0].title`, nothing
/// for the chapter's own rows.
fn quest(key: &str) -> String {
    let mut stem = String::new();
    for segment in key.split('.') {
        if !stem.is_empty() {
            stem.push('.');
        }
        stem.push_str(segment);
        // The first thing that is one of many.
        if numbered(segment).1.is_some() && !FIELDS.contains(&numbered(segment).0) {
            return stem;
        }
    }
    String::new()
}

/// Whether `key` is under a kind of thing, its name or not.
fn is_name_kind(key: &str) -> bool {
    name_key_prefix(key).is_some()
}

/// `item.create.goggles` of `item.create.goggles.tooltip.condition1`.
fn thing(key: &str) -> String {
    let mut segments = key.split('.');
    let mut thing: Vec<&str> = segments.by_ref().take(3).collect();
    // `create.item.goggles` begins with the mod, and the game's own way is
    // `attribute.name.create.reach`.
    if thing
        .first()
        .is_some_and(|first| !is_name_kind(&format!("{first}.")))
        || thing.get(1) == Some(&"name")
    {
        thing.extend(segments.next());
    }
    let whole = thing.join(".");
    if thing.len() < 3 { stem(key) } else { whole }
}

/// The reading order of the keys of a structured file, whose own order is
/// often that of the alphabet: a title before its text, line 2 before 10.
fn order(key: &str) -> Vec<(u8, String, u64)> {
    let (base, segment) = piece(key).unwrap_or((key, 0));
    let mut parts: Vec<(u8, String, u64)> = base
        .split('.')
        .map(|part| {
            // An ID can be nothing but digits too.
            let number = part.parse().ok().filter(|_| part.len() < MIN_ID);
            let (name, index) = number.map_or_else(|| numbered(part), |at| ("", Some(at)));
            let rank = match name.split(':').next().unwrap_or(name) {
                "title" | "name" | "label" => 0,
                "subtitle" | "quest_subtitle" | "chapter_subtitle" | "hoverlabel" => 1,
                "description" | "desc" | "quest_desc" | "text" | "landing_text" => 2,
                "tasks" | "task" => 5,
                "rewards" | "reward" => 6,
                _ => 4,
            };
            (rank, name.to_owned(), index.unwrap_or(0))
        })
        .collect();
    if segment > 0 {
        parts.push((3, String::new(), segment));
    }
    parts
}

fn file_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// `farmers_delight` as `farmers delight`.
fn spoken(name: &str) -> String {
    name.replace(['_', '-'], " ")
}

fn words(text: &str) -> usize {
    let seen = plain(text);
    seen.split_whitespace().count()
}

#[cfg(test)]
mod tests;
