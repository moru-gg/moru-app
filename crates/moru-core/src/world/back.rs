//! A world that was played in after its translation went into it has both in
//! its files. Its texts are turned back here into those the translation was
//! made from, so the next one starts from them, and one can be taken out
//! without what was played going with it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::applied::{Originals, region_of};
use super::copy::{self, Changes, PackFiles};
use super::plan::{self, Faces, LaneRows};
use super::save::disk::{self, Access, Folder, MapSource};
use super::save::{Save, unread};
use super::{all_rows, sentence};
use crate::translated::FileOutput;

/// What a map's translations said, by the list a text is in.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Said(BTreeMap<String, Vec<Line>>);

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Line {
    key: String,
    source: String,
    text: String,
    /// All the lines of the sign it was on, as they were there: a translation
    /// is broken anew and has no white space around them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    face: Option<String>,
}

/// A text as it is found again, however its pieces and lines were put
/// together.
fn words(text: &str) -> String {
    let visible = sentence::visible(text);
    visible
        .chars()
        .filter(|char| !char.is_whitespace())
        .collect()
}

impl Said {
    /// Files that keep an earlier translation still say what that did.
    pub fn add(&mut self, files: &[FileOutput], faces: &Faces) {
        fn translation<'f>(
            file: &'f FileOutput,
            (key, source): (&String, &String),
        ) -> Option<&'f String> {
            file.full.get(key).filter(|text| *text != source)
        }
        let files = files.iter().filter(|file| plan::is_rows(&file.source_path));
        let said = files.clone().flat_map(|file| {
            let rows = file.source.iter();
            rows.filter_map(|row| translation(file, row))
        });
        let said: HashSet<String> = said.map(|text| words(text)).collect();
        for file in files {
            let lines = self.0.entry(file.source_path.clone()).or_default();
            let known: HashSet<Line> = lines.iter().cloned().collect();
            let new = file.source.iter().filter_map(|(key, source)| {
                // One that was in the other language before stays in it.
                let text = translation(file, (key, source))
                    .or_else(|| said.contains(&words(source)).then_some(source))?;
                let face = faces.get(&(file.source_path.as_str(), key.as_str()));
                let line = Line {
                    key: key.clone(),
                    source: source.clone(),
                    text: text.clone(),
                    face: face.cloned(),
                };
                (!known.contains(&line)).then_some(line)
            });
            lines.extend(new);
        }
    }

    /// The texts of a map in the language it was in.
    fn back(&self, lanes: &[LaneRows]) -> Vec<FileOutput> {
        // A text of several places is in the list of the first one. Once that
        // place is gone, or isn't translated, it is in the next one's.
        let mut anywhere: HashMap<String, Vec<&Line>> = HashMap::new();
        for line in self.0.values().flatten() {
            anywhere.entry(words(&line.text)).or_default().push(line);
        }
        let back = |lane: &LaneRows| {
            let mut said: HashMap<String, Vec<&Line>> = HashMap::new();
            for line in self.0.get(&lane.path).into_iter().flatten() {
                said.entry(words(&line.text)).or_default().push(line);
            }
            let rows = lane.rows.iter().filter_map(|(key, text)| {
                let words = words(text);
                // Two texts can have one translation: the place tells them
                // apart, or else the white space in it. What a player took
                // along has no place.
                let here = said.get(&words);
                let own = here.and_then(|lines| lines.iter().rfind(|line| line.key == *key));
                let line = own.or_else(|| {
                    let lines = here.or_else(|| anywhere.get(&words))?;
                    let others = || lines.iter().rev().filter(|line| line.source != line.text);
                    let seen = sentence::visible(text);
                    let same = others().find(|line| sentence::visible(&line.text) == seen);
                    same.or_else(|| others().next())
                })?;
                let face = line.face.clone().filter(|_| here.is_some());
                Some((key.clone(), face.unwrap_or_else(|| line.source_of(text))))
            });
            FileOutput {
                source_path: lane.path.clone(),
                full: rows.collect(),
                ..FileOutput::default()
            }
        };
        lanes.iter().map(back).collect()
    }
}

impl Line {
    /// The source of `now`, the translation as it is found in the map.
    fn source_of(&self, now: &str) -> String {
        sentence::remarked(&self.source, &self.text, now)
    }
}

/// Find out what the files are without the translation that somebody changed
/// after `store`'s job put it into the map, for whoever reads the map as the
/// job does.
pub(super) fn bring_back(store: &Originals) -> Result<(), String> {
    let Some(played) = store.played()? else {
        return Ok(());
    };
    let said = store.said()?;
    let is_open = disk::is_open(&played.root) != Some(false);
    let save = Save::open_for(MapSource::from(&played.root), Access::Look)?;
    let is_open = is_open || save.folder().is_some_and(Folder::is_played);
    let mut scanned = all_rows(&save)?;
    scanned.touched.retain(|touched| {
        let path = &save.files[touched.document.file].path;
        played.changed.contains(path) || played.is_new(path)
    });
    let changes = Changes {
        files: &said.back(&scanned.plan.lanes),
        tiles: &[],
        packs: &PackFiles::new(),
        kept_fonts: &BTreeSet::new(),
        locales: ("", ""),
    };
    let mut back = copy::in_memory(&save, &scanned, changes)?;
    let mut reader = save.reader();
    let mut files = BTreeMap::new();
    for (index, file) in save.files.iter().enumerate() {
        let bytes = match back.remove(&file.path) {
            Some(bytes) => bytes,
            None if played.changed.contains(&file.path) => {
                reader.read(index).map_err(unread(&file.path))?
            }
            None => continue,
        };
        files.insert(file.path.clone(), bytes);
    }
    // A chunk that needs a file of its own only without the translation:
    // there is no place for that, so its region stays as it is.
    for region in back.keys().filter_map(|path| region_of(path)) {
        files.retain(|path, _| *path != region && region_of(path).as_ref() != Some(&region));
    }
    save.verify()?;
    store.rebase(&files, is_open)
}
