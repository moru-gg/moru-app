//! What a job leaves out, and where the text a scan found belongs.
//!
//! A job translates everything the scan found, less the mods, kinds of text
//! and files the person leaves out. A scope names what is left out, so what
//! an updated pack adds is work again, and names a mod by the ids it
//! declares, so the mod stays out when its jar changes version.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use moru_core::archive;
use moru_core::entry::{EntryAction, classify_entry};
use moru_core::handlers::{self, Handler, is_picture};
use moru_core::jar::code_text;
use moru_core::mangchi::Kind;
use moru_core::parsers::Entries;
use moru_core::purpose::{File, Purpose};
use moru_core::scanner::{ModJar, PACK_ROOTS, ScanResult, normalize_mod_id};
use moru_core::world::{self, MapInfo, MapWay};
use serde::{Deserialize, Serialize};

use crate::job::JobOptions;
use crate::lane::LaneFile;

/// What a file's text is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    /// Language tables: names, tooltips, settings.
    Language,
    Quests,
    /// Guide books and guide pages.
    Books,
    Scripts,
    Menus,
    /// Advancements, loot, structures, functions and other data files.
    Data,
    /// What a map itself says: its signs, books, items and commands.
    World,
    /// Words drawn into pictures.
    Pictures,
    /// Text in the code of mods, which has its rows in their language tables.
    /// Only the game mod can show it.
    Code,
}

impl TextKind {
    /// Never [`Self::Code`], which [`Self::of_line`] tells by the key.
    pub fn of(path: &str) -> Self {
        if is_picture(path) {
            return Self::Pictures;
        }
        // The mod has nothing to do with the world of a map.
        Kind::of_file(path).map_or(Self::World, Self::from)
    }

    pub fn of_line(path: &str, key: &str) -> Self {
        match code_text::is_key(key) {
            true => Self::Code,
            false => Self::of(path),
        }
    }

    pub fn read_by(handler: Handler) -> Self {
        match handler {
            Handler::FtbQuests
            | Handler::TheVaultQuest
            | Handler::BetterQuesting
            | Handler::Heracles => Self::Quests,
            Handler::Patchouli | Handler::TConstruct | Handler::Guide => Self::Books,
            Handler::KubeJsDisplayName => Self::Scripts,
            Handler::Menu => Self::Menus,
            Handler::Datapack | Handler::Origins | Handler::PuffishSkills | Handler::Other => {
                Self::Data
            }
            Handler::World => Self::World,
            Handler::Language => Self::Language,
        }
    }
}

/// Everything the mod can show has a kind here, so that it can be chosen.
impl From<Kind> for TextKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Language | Kind::Messages => Self::Language,
            Kind::Code => Self::Code,
            Kind::Pages => Self::Books,
            Kind::Quests => Self::Quests,
            Kind::Menus | Kind::Tips => Self::Menus,
            Kind::Scripts => Self::Scripts,
            Kind::Data | Kind::Names | Kind::Other => Self::Data,
            Kind::Pictures => Self::Pictures,
        }
    }
}

/// What the person left out of a job.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scope {
    /// Mods, by declared id as [`normalize_mod_id`] spells it.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub mods: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub kinds: BTreeSet<TextKind>,
    /// What lines are for, whatever file they are in: of a mod's language
    /// file some may go and others stay.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub purposes: BTreeSet<Purpose>,
    /// Scan paths; one ending in `/` is everything below it.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub files: BTreeSet<String>,
    /// What comes out of a map: a resource pack alone leaves out all that
    /// only the map itself can show.
    #[serde(skip_serializing_if = "MapWay::is_overwrite")]
    pub way: MapWay,
}

impl Scope {
    /// Whether it leaves nothing out.
    pub fn is_empty(&self) -> bool {
        self.mods.is_empty()
            && self.kinds.is_empty()
            && self.purposes.is_empty()
            && self.files.is_empty()
            && self.way.changes_map()
    }

    /// Ids spelled as the scan's are, whatever was typed.
    pub fn normalized(mut self) -> Self {
        self.mods = self
            .mods
            .iter()
            .map(|id| normalize_mod_id(id))
            .filter(|id| !id.is_empty())
            .collect();
        self.files.retain(|path| !path.trim().is_empty());
        self
    }

    /// Whether it leaves out all that `other` does, so it sends nothing
    /// `other` would not.
    pub fn within(&self, other: &Scope) -> bool {
        other.mods.is_subset(&self.mods)
            && other.kinds.is_subset(&self.kinds)
            && other.purposes.is_subset(&self.purposes)
            && other.files.iter().all(|path| self.names(path))
            && (other.way.changes_map() || !self.way.changes_map())
    }

    fn names(&self, path: &str) -> bool {
        self.files.contains(path)
            || self
                .files
                .iter()
                .any(|out| out.ends_with('/') && path.starts_with(out.as_str()))
    }

    fn leaves_mod_out(&self, ids: &[String]) -> bool {
        !self.mods.is_empty()
            && ids
                .iter()
                .any(|id| self.mods.contains(&normalize_mod_id(id)))
    }
}

/// What the last scan found in the parts a job leaves out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeftOut {
    /// The archives of the mods left out, as `mods/<file>.jar!/`.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub jars: BTreeSet<String>,
    pub files: usize,
    /// Every source line in them.
    pub entries: usize,
    /// The lines a run would translate.
    pub lines: usize,
}

impl LeftOut {
    pub fn is_empty(&self) -> bool {
        *self == LeftOut::default()
    }
}

/// What a job leaves out of one file. The text in the code of a mod stands in
/// its language file, and can be wanted without the names there, or they
/// without it; and a line may go by what its key says it is for.
#[derive(Debug, Clone, Copy)]
pub struct Out<'s> {
    code: bool,
    others: bool,
    by_key: Option<(File<'s>, &'s BTreeSet<Purpose>)>,
}

impl Out<'_> {
    const NOTHING: Out<'static> = Out {
        code: false,
        others: false,
        by_key: None,
    };

    pub fn has(self, key: &str) -> bool {
        match code_text::is_key(key) {
            true => self.code,
            false => {
                let by_key =
                    |(file, out): (File<'_>, &BTreeSet<_>)| out.contains(&file.purpose(key));
                self.others || self.by_key.is_some_and(by_key)
            }
        }
    }

    /// Whether that is all of `file`.
    pub fn has_all_of(self, file: &LaneFile) -> bool {
        let mut keys = file.source.keys();
        match self.others && self.code {
            true => true,
            false => !self.is_nothing() && !file.source.is_empty() && keys.all(|key| self.has(key)),
        }
    }

    fn is_nothing(self) -> bool {
        !self.code && !self.others && self.by_key.is_none()
    }
}

impl JobOptions {
    /// What comes out of the job's map.
    pub fn map_way(&self) -> MapWay {
        self.scope
            .as_ref()
            .map_or(MapWay::Overwrite, |scope| scope.way)
    }

    /// Whether the job leaves the scan path `path` out, its mods as the last
    /// scan found them. Of a file with lines [`Self::out_of`] knows more.
    pub fn leaves_out(&self, path: &str) -> bool {
        self.out_of(path).others
    }

    /// What the job leaves out of the file at `path`.
    pub fn out_of<'s>(&'s self, path: &'s str) -> Out<'s> {
        let Some(scope) = &self.scope else {
            return Out::NOTHING;
        };
        // Of a language file there may be lines to take.
        let hidden = || world::needs_copy(path, "", None, self.map_pack.is_some());
        let is_out = scope.names(path)
            || (!scope.way.changes_map() && hidden())
            || jar_root(path).is_some_and(|root| self.left_out.jars.contains(root));
        let is_kind_out = |kind| is_out || scope.kinds.contains(&kind);
        let out = Out {
            code: is_kind_out(TextKind::Code) || scope.purposes.contains(&Purpose::Code),
            others: is_kind_out(TextKind::of(path)),
            by_key: None,
        };
        if out.others || scope.purposes.is_empty() {
            return out;
        }
        let Some(file) = File::by_path(path) else {
            return out;
        };
        match file.sole_purpose() {
            Some(purpose) => Out {
                others: scope.purposes.contains(&purpose),
                ..out
            },
            None => Out {
                by_key: Some((file, &scope.purposes)),
                ..out
            },
        }
    }

    /// `files` with nothing but what is for the job.
    pub fn take_out(&self, files: &mut Vec<LaneFile>) {
        files.retain_mut(|file| {
            let out = self.out_of(&file.path);
            if out.has_all_of(file) {
                return false;
            }
            if !out.is_nothing() {
                file.source.retain(|key, _| !out.has(key));
            }
            true
        });
    }
}

fn jar_root(path: &str) -> Option<&str> {
    let (_, member) = archive::split_member(path)?;
    Some(&path[..path.len() - member.len()])
}

/// A scan's lane input, parted by a job's scope.
#[derive(Debug, Default)]
pub struct Parted {
    pub files: Vec<LaneFile>,
    /// Files that cannot be read or installed.
    pub unsupported: Vec<String>,
    /// What the job leaves out of both. A file it takes only some lines of is
    /// here with all of them.
    pub left: Vec<LaneFile>,
    pub left_unsupported: Vec<String>,
}

/// Part `files` and `unsupported`, a scan's whole lane input, by the scope
/// in `options`, and note there what is left out. `mods` are the scan's.
pub fn part(
    mods: &[ModJar],
    target_locale: &str,
    options: &mut JobOptions,
    files: Vec<LaneFile>,
    unsupported: Vec<String>,
) -> Parted {
    options.left_out = LeftOut::default();
    let Some(scope) = options.scope.as_ref().filter(|scope| !scope.is_empty()) else {
        return Parted {
            files,
            unsupported,
            ..Parted::default()
        };
    };
    options.left_out.jars = mods
        .iter()
        .filter(|jar| scope.leaves_mod_out(&jar.ids))
        .map(|jar| archive::member_path(&jar.path, ""))
        .collect();
    let way = scope.way;
    let (mut left, mut files): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|file| options.out_of(&file.path).has_all_of(file));
    let (left_unsupported, unsupported): (Vec<_>, Vec<_>) = unsupported
        .into_iter()
        .partition(|path| options.leaves_out(path));
    let mut counted: Vec<FileWork> = left
        .iter()
        .map(|file| FileWork::of(file, target_locale))
        .collect();
    let chosen = options.map_pack.is_some();
    files.retain_mut(|file| {
        let out = options.out_of(&file.path);
        let covered = if !way.changes_map() {
            needs_copy(file, chosen)
        } else if out.is_nothing() {
            None
        } else {
            lines_of(file, |key, _| out.has(key))
        };
        let Some(covered) = covered else {
            return true;
        };
        counted.push(FileWork::of(&covered, target_locale));
        let whole = file.clone();
        file.source
            .retain(|key, _| !covered.source.contains_key(key));
        left.push(whole);
        !file.source.is_empty()
    });
    options.left_out.files = left.len() + left_unsupported.len();
    for work in counted {
        options.left_out.entries += work.entries;
        options.left_out.lines += work.lines;
    }
    Parted {
        files,
        unsupported,
        left,
        left_unsupported,
    }
}

/// The lines of `file` that only the map itself shows, when there are any.
/// `chosen`: the map's resource pack is one a person chose.
fn needs_copy(file: &LaneFile, chosen: bool) -> Option<LaneFile> {
    lines_of(file, |key, text| {
        let own = file.existing.get(key).map(String::as_str);
        world::needs_copy(&file.path, text, own, chosen)
    })
}

/// The lines of `file` that are in the code of its mod, when there are any.
fn code_of(file: &LaneFile) -> Option<LaneFile> {
    lines_of(file, |key, _| code_text::is_key(key))
}

fn lines_of(file: &LaneFile, wanted: impl Fn(&str, &str) -> bool) -> Option<LaneFile> {
    let source = file.source.iter().filter(|(key, text)| wanted(key, text));
    let source: Entries = source
        .map(|(key, text)| (key.clone(), text.clone()))
        .collect();
    (!source.is_empty()).then(|| LaneFile {
        path: file.path.clone(),
        handler: file.handler.clone(),
        namespace: file.namespace.clone(),
        source,
        existing: file.existing.clone(),
    })
}

/// What translating a map one way comes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WayWork {
    pub way: MapWay,
    /// Lines a run translates.
    pub lines: usize,
    /// Pictures that may have words in them. Which of them do shows once a
    /// model looked at them.
    pub pictures: usize,
    /// What stays in the source language because of the way, the most first.
    pub stays: Vec<Stay>,
    /// Texts that stay whichever way it goes: [`MapInfo::left`].
    pub kept: usize,
    /// It translates next to nothing of what the map says.
    pub hardly: bool,
    /// Why nobody can choose it: the code of the error that says so.
    pub blocked: Option<&'static str>,
}

/// Lines or pictures that stay in the source language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stay {
    /// [`world::list_of`]
    pub list: String,
    pub why: Why,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It stands in the map itself, which a resource pack doesn't change.
    InMap,
    /// The world's own resource pack has it, and that is above any other.
    Covered,
}

impl WayWork {
    /// The error that says why nobody can choose it.
    pub fn refusal(&self) -> Option<&'static str> {
        let code = self.blocked?;
        let errors = [NO_MAP, NOTHING_IN_A_PACK, DISK_SHORT];
        errors.into_iter().find(|error| error.starts_with(code))
    }
}

/// Whether a map with these `ways` can go this `way`; the error says why not.
pub fn check_way(ways: &[WayWork], way: MapWay) -> Result<(), String> {
    let mut chosen = ways.iter().filter(|work| work.way == way);
    match chosen.find_map(WayWork::refusal) {
        Some(why) => Err(why.to_owned()),
        None => Ok(()),
    }
}

/// A way that translates less than one in so many lines and pictures hardly
/// does anything.
const HARDLY: usize = 10;

const PACK_EMPTY: &str = "pack-empty";
const NOTHING_IN_A_PACK: &str =
    "pack-empty: A resource pack alone can change nothing this map says.";
const MAP_MISSING: &str = "map-missing";
const NO_MAP: &str = "map-missing: There is no map here to change, only its resource pack.";
/// [`WayWork::blocked`] by a disk with too little room for what is written.
pub const NO_ROOM: &str = "disk-short";
pub const DISK_SHORT: &str = "disk-short: The disk has too little room for this.";

/// The ways to translate `map` with the lane input `files` and pictures whose
/// rows go into `pictures`, in the order of [`MapWay::ALL`].
pub fn ways<'f>(
    map: &MapInfo,
    files: impl IntoIterator<Item = &'f LaneFile>,
    pictures: impl IntoIterator<Item = &'f str>,
    target_locale: &str,
) -> [WayWork; 3] {
    let chosen = map.pack.as_ref().is_some_and(|pack| pack.chosen);
    let mut stays: BTreeMap<(&str, Why), usize> = BTreeMap::new();
    let mut stay = |path: &'f str, count: usize| {
        let (list, why) = match (world::is_rows(path), is_picture(path)) {
            (true, _) => (world::list_of(path), Why::InMap),
            (false, true) => (PICTURES, Why::Covered),
            (false, false) => (world::list_of(path), Why::Covered),
        };
        if count > 0 {
            *stays.entry((list, why)).or_default() += count;
        }
        count
    };
    let (mut lines, mut in_pack) = (0, 0);
    for file in files {
        let all = FileWork::of(file, target_locale).lines;
        let covered = needs_copy(file, chosen);
        let covered = covered.map_or(0, |file| FileWork::of(&file, target_locale).lines);
        lines += all;
        in_pack += all - stay(&file.path, covered);
    }
    let (mut drawn, mut drawn_in_pack) = (0, 0);
    for file in pictures {
        let covered = usize::from(world::needs_copy(file, "", None, chosen));
        drawn += 1;
        drawn_in_pack += 1 - stay(file, covered);
    }
    let stays = stays.into_iter().map(|((list, why), count)| Stay {
        list: list.to_owned(),
        why,
        count,
    });
    let mut stays: Vec<Stay> = stays.collect();
    stays.sort_by_key(|stay| Reverse(stay.count));
    let (all, some) = (lines + drawn, in_pack + drawn_in_pack);
    MapWay::ALL.map(|way| {
        let whole = way.changes_map();
        WayWork {
            way,
            lines: if whole { lines } else { in_pack },
            pictures: if whole { drawn } else { drawn_in_pack },
            stays: if whole { Vec::new() } else { stays.clone() },
            kept: map.left.len(),
            hardly: !whole && some * HARDLY < all,
            blocked: match (map.alone && whole, way.adds_pack() && some == 0) {
                (true, _) => Some(MAP_MISSING),
                (false, true) => Some(PACK_EMPTY),
                (false, false) => None,
            },
        }
    })
}

/// The list of pictures, wherever they are.
const PICTURES: &str = "pictures";

/// The way a map is translated when nobody says: a resource pack where that
/// is enough for all of it.
pub fn usual_way([overwrite, pack, _]: &[WayWork; 3]) -> MapWay {
    match overwrite.blocked.is_some() || (pack.blocked.is_none() && pack.stays.is_empty()) {
        true => MapWay::Pack,
        false => MapWay::Overwrite,
    }
}

/// How much of a file is work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FileWork {
    #[serde(skip)]
    pub entries: usize,
    /// Lines a run translates.
    pub lines: usize,
    /// Their keys and texts, in bytes.
    #[serde(skip)]
    pub bytes: usize,
    /// Lines in the target language already.
    pub existing: usize,
}

impl FileWork {
    pub fn of(file: &LaneFile, target_locale: &str) -> Self {
        Self::visit(file, target_locale, |_| {})
    }

    /// `reused` hears the index of each line in the target language already.
    fn visit(file: &LaneFile, target_locale: &str, mut reused: impl FnMut(usize)) -> Self {
        Self::visit_all(file, target_locale, |index, _, action| {
            if let EntryAction::Reuse(_) = action {
                reused(index);
            }
        })
    }

    /// `each` hears the index of every line, its key and what is done with it.
    fn visit_all(
        file: &LaneFile,
        target_locale: &str,
        mut each: impl FnMut(usize, &str, &EntryAction<'_>),
    ) -> Self {
        let mut work = FileWork {
            entries: file.source.len(),
            ..FileWork::default()
        };
        for (index, (key, text)) in file.source.iter().enumerate() {
            let existing = file.existing.get(key).map(String::as_str);
            let action = classify_entry(target_locale, key, text, existing);
            each(index, key, &action);
            match action {
                EntryAction::Reuse(_) => work.existing += 1,
                EntryAction::Translate => {
                    work.lines += 1;
                    work.bytes += key.len() + text.len();
                }
                EntryAction::Literal(_) => {}
            }
        }
        work
    }
}

impl std::ops::Sub for FileWork {
    type Output = Self;

    fn sub(self, part: Self) -> Self {
        Self {
            entries: self.entries - part.entries,
            lines: self.lines - part.lines,
            bytes: self.bytes - part.bytes,
            existing: self.existing - part.existing,
        }
    }
}

/// Where a line already in the target language comes from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "from", content = "name", rename_all = "snake_case")]
pub enum Origin {
    /// The target file beside the source: the mod's or the pack's own.
    Shipped,
    /// A selected resource pack.
    Pack(String),
    /// A folder the game always loads, such as `kubejs`.
    Folder(String),
    /// The source file itself, translated in place.
    InPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Existing {
    #[serde(flatten)]
    pub origin: Origin,
    pub lines: usize,
}

/// One mod jar, one of the pack's own folders and archives, or one list of a
/// map's rows, with the text found in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unit {
    /// What a scope leaves the mod out by; empty for the pack's own places,
    /// which it leaves out by `root`.
    pub ids: Vec<String>,
    /// What the scan paths in it start with: `mods/<file>.jar!/`, `config/`,
    /// `level.dat!/signs/`. A list that is not parted is a whole path.
    pub root: String,
    /// The name the mod declares.
    pub name: Option<String>,
    pub files: Vec<UnitFile>,
    /// Where its lines in the target language come from, the most first.
    pub existing: Vec<Existing>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitFile {
    /// Below the unit's `root`.
    pub path: String,
    pub kind: TextKind,
    #[serde(flatten)]
    pub work: FileWork,
    /// The lines a run translates by what they are for.
    #[serde(skip)]
    pub purposes: Vec<(Purpose, usize)>,
}

/// The folder or archive a scan path belongs to, as the start of the path: a
/// [`Unit`]'s `root`.
pub fn root(path: &str) -> &str {
    if let Some(list) = path.strip_prefix(world::ROWS_ROOT) {
        let below = list.find('/').map_or(0, |at| list.len() - at - 1);
        return &path[..path.len() - below];
    }
    if let Some(root) = jar_root(path) {
        return root;
    }
    // Each unpacked pack is a place of its own; so is the rest of `config`.
    let pack = PACK_ROOTS.iter().find_map(|(packs, _)| {
        let (at, _) = path
            .match_indices(packs)
            .find(|(at, _)| *at == 0 || path.as_bytes()[at - 1] == b'/')?;
        let below = at + packs.len();
        let name = path.get(below..)?.strip_prefix('/')?.find('/')?;
        Some(below + 1 + name)
    });
    match pack.or_else(|| path.find('/')) {
        Some(at) => &path[..=at],
        None => "",
    }
}

fn origin(source: &str, target: Option<&str>) -> Origin {
    let Some(target) = target else {
        return Origin::InPlace;
    };
    let place = root(target);
    if place == root(source) {
        return Origin::Shipped;
    }
    let place = place.trim_end_matches('/').trim_end_matches('!');
    if place.contains('/') {
        Origin::Pack(handlers::file_name(place).to_owned())
    } else {
        Origin::Folder(place.to_owned())
    }
}

/// The scan's text by the mod or place it is in, in scan order. `files` is
/// the scan's whole lane input; a file with nothing to translate or reuse is
/// not listed. `None` when stopped.
pub fn units(scan: &ScanResult, files: &[LaneFile], stop: &impl Fn() -> bool) -> Option<Vec<Unit>> {
    let pairs: HashMap<&str, _> = scan
        .all_translation_pairs()
        .map(|pair| (pair.source_path.as_str(), pair))
        .collect();
    let jars: HashMap<String, _> = scan
        .mods
        .iter()
        .map(|jar| (archive::member_path(&jar.path, ""), jar))
        .collect();
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut units: Vec<Unit> = Vec::new();
    let mut origins: Vec<HashMap<Origin, usize>> = Vec::new();
    for file in files {
        if stop() {
            return None;
        }
        let mut reused = Vec::new();
        let of = File::by_path(&file.path);
        let mut purposes: Vec<(Purpose, usize)> = Vec::new();
        let work = FileWork::visit_all(
            file,
            &scan.target_locale,
            |line, key, action| match action {
                EntryAction::Reuse(_) => reused.push(line),
                EntryAction::Translate => {
                    let purpose = of.map_or(Purpose::Menus, |of| of.purpose(key));
                    match purposes.iter_mut().find(|(known, _)| *known == purpose) {
                        Some((_, lines)) => *lines += 1,
                        None => purposes.push((purpose, 1)),
                    }
                }
                EntryAction::Literal(_) => {}
            },
        );
        if work.lines + work.existing == 0 {
            continue;
        }
        let root = root(&file.path);
        let index = *at.entry(root).or_insert_with(|| {
            let jar = jars.get(root);
            units.push(Unit {
                ids: jar.map_or_else(Vec::new, |jar| {
                    jar.ids.iter().map(|id| normalize_mod_id(id)).collect()
                }),
                root: root.to_owned(),
                name: jar.and_then(|jar| jar.name.clone()),
                files: Vec::new(),
                existing: Vec::new(),
            });
            origins.push(HashMap::new());
            units.len() - 1
        });
        if !reused.is_empty()
            && let Some(pair) = pairs.get(file.path.as_str())
        {
            let mut reused = reused.into_iter().peekable();
            for (line, target) in scan.target_paths(pair).enumerate() {
                if reused.next_if_eq(&line).is_some() {
                    *origins[index]
                        .entry(origin(&file.path, target))
                        .or_default() += 1;
                }
            }
        }
        let (of_code, of_rest): (Vec<_>, Vec<_>) = purposes
            .into_iter()
            .partition(|(purpose, _)| *purpose == Purpose::Code);
        let code = code_of(file).map(|code| FileWork::of(&code, &scan.target_locale));
        let code = code.unwrap_or_default();
        let rest = work - code;
        let kinds = [
            (TextKind::of(&file.path), rest, of_rest),
            (TextKind::Code, code, of_code),
        ];
        for (kind, work, purposes) in kinds {
            if work.lines + work.existing > 0 {
                units[index].files.push(UnitFile {
                    path: file.path[root.len()..].to_owned(),
                    kind,
                    work,
                    purposes,
                });
            }
        }
    }
    for (unit, found) in units.iter_mut().zip(origins) {
        unit.existing = found
            .into_iter()
            .map(|(origin, lines)| Existing { origin, lines })
            .collect();
        unit.existing
            .sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.origin.cmp(&b.origin)));
    }
    Some(units)
}

/// `units` less the lines of `files` an earlier translation has, which `kept`
/// tells by their file, key and text.
pub fn units_without<'f>(
    units: &[Unit],
    files: impl IntoIterator<Item = &'f LaneFile>,
    target_locale: &str,
    kept: impl Fn(&LaneFile, &str, &str) -> bool,
) -> Vec<Unit> {
    let mut units = units.to_vec();
    let at: HashMap<String, usize> = units
        .iter()
        .enumerate()
        .map(|(ix, unit)| (unit.root.clone(), ix))
        .collect();
    for file in files {
        let root = root(&file.path);
        let Some(unit) = at.get(root).map(|ix| &mut units[*ix]) else {
            continue;
        };
        let of = File::by_path(&file.path);
        FileWork::visit_all(file, target_locale, |line, key, action| {
            let text = file.source.get_index(line).map(|(_, text)| text.as_str());
            if *action != EntryAction::Translate || !kept(file, key, text.unwrap_or_default()) {
                return;
            }
            let purpose = of.map_or(Purpose::Menus, |of| of.purpose(key));
            let is_code = purpose == Purpose::Code;
            let mut parts = unit.files.iter_mut();
            let part = parts.find(|part| {
                (part.kind == TextKind::Code) == is_code && part.path == file.path[root.len()..]
            });
            if let Some(part) = part {
                part.work.lines -= 1;
                let mut purposes = part.purposes.iter_mut();
                if let Some((_, lines)) = purposes.find(|(known, _)| *known == purpose) {
                    *lines -= 1;
                }
            }
        });
    }
    units
}
