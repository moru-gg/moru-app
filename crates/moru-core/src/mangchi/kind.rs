//! The one list of what Mangchi can show. What it learns gets an entry here,
//! and from then on it is looked for, counted and put into the file.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::make::is_page;
use super::{Unused, pages, text};
use crate::entry::{EntryAction, classify_entry};
use crate::handlers::{Handler, handler_for, is_picture};
use crate::jar::code_text;
use crate::language_folder::is_from_jar;
use crate::output::{FileOutput, Route, below_assets, route_for};
use crate::structured::{datapack, menu, other};

/// What a row of a scan is to somebody who plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A line of a language file the game reads.
    Language,
    /// Text in the code of a mod.
    Code,
    /// A guide book, which has a file for each page.
    Pages,
    Quests,
    /// What a layout of FancyMenu says.
    Menus,
    /// Tips for whoever waits, and the yellow lines on the title.
    Tips,
    /// What scripts show, and the names they give.
    Scripts,
    /// Data packs and the `data` of mods: advancements, loot, functions,
    /// buildings, origins and skills.
    Data,
    /// Names a modpack writes into the files of single mods.
    Names,
    /// Language files only their mod reads, mostly for what a server says.
    Messages,
    /// Text in a file whose format nobody knows.
    Other,
    Pictures,
}

/// How the mod knows a text again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    /// The key it has in a language file.
    Key,
    /// The page it is on.
    Page,
    /// What it says, where something only a modpack writes becomes something
    /// to draw.
    Text,
    /// What it says, wherever it comes from. A word by itself may be
    /// anybody's there, such as the name of a chest.
    Heard,
    Picture,
}

struct Entry {
    kind: Kind,
    by: By,
    /// The first version of the mod that shows it.
    since: &'static str,
    has: fn(&Row<'_>) -> bool,
}

struct Row<'r> {
    path: &'r str,
    key: &'r str,
    /// Who reads the file.
    handler: Option<Handler>,
}

impl Row<'_> {
    fn is_of(&self, handlers: &[Handler]) -> bool {
        self.handler
            .is_some_and(|handler| handlers.contains(&handler))
    }
}

/// The version of the mod that people first got.
const FIRST: &str = "0.1.0";

/// The first entry that has a row is the one that counts.
const LIST: [Entry; 16] = [
    Entry {
        kind: Kind::Pictures,
        by: By::Picture,
        since: FIRST,
        has: |row| is_picture(row.path),
    },
    Entry {
        kind: Kind::Code,
        by: By::Key,
        since: FIRST,
        has: |row| code_text::is_key(row.key),
    },
    Entry {
        kind: Kind::Language,
        by: By::Key,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Language]) && is_of_a_namespace(row.path),
    },
    Entry {
        kind: Kind::Messages,
        by: By::Page,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Language]) && is_of_a_mod(row.path),
    },
    Entry {
        kind: Kind::Messages,
        by: By::Heard,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Language]),
    },
    // Its mod never asks the game for the page, so nothing can stand in for it.
    Entry {
        kind: Kind::Pages,
        by: By::Heard,
        since: FIRST,
        has: |row| is_from_jar(row.key),
    },
    Entry {
        kind: Kind::Pages,
        by: By::Page,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Patchouli, Handler::TConstruct, Handler::Guide]),
    },
    Entry {
        kind: Kind::Quests,
        by: By::Text,
        since: FIRST,
        has: |row| row.is_of(&[Handler::FtbQuests, Handler::BetterQuesting]),
    },
    Entry {
        kind: Kind::Quests,
        by: By::Heard,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Heracles, Handler::TheVaultQuest]),
    },
    Entry {
        kind: Kind::Menus,
        by: By::Text,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Menu]) && menu::pack_relative(row.path).is_none(),
    },
    Entry {
        kind: Kind::Tips,
        by: By::Text,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Menu]) && menu::is_splashes(row.path),
    },
    Entry {
        kind: Kind::Tips,
        by: By::Heard,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Menu]),
    },
    Entry {
        kind: Kind::Scripts,
        by: By::Text,
        since: FIRST,
        has: |row| row.is_of(&[Handler::KubeJsDisplayName]),
    },
    Entry {
        kind: Kind::Names,
        by: By::Text,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Datapack]) && datapack::has_names(row.path),
    },
    Entry {
        kind: Kind::Data,
        by: By::Heard,
        since: FIRST,
        has: |row| row.is_of(&[Handler::Datapack, Handler::Origins, Handler::PuffishSkills]),
    },
    Entry {
        kind: Kind::Other,
        by: By::Heard,
        since: FIRST,
        has: |row| row.handler.is_none(),
    },
];

/// Whether the game itself has the file among its languages, or has the
/// translation of it there. A mod can have some elsewhere.
fn is_of_a_namespace(path: &str) -> bool {
    let Some(below) = below_assets(path) else {
        return route_for(path) == Route::ResourcePack;
    };
    let mut parts = below.split('/').skip(1);
    let [folder, file, more] = std::array::from_fn(|_| parts.next());
    folder.is_some_and(|name| name.eq_ignore_ascii_case("lang")) && file.is_some() && more.is_none()
}

/// Whether a mod has the file among its assets and reads it itself.
fn is_of_a_mod(path: &str) -> bool {
    below_assets(path).is_some_and(|below| pages::is_own_language(&below.to_lowercase()))
}

fn entry(path: &str, key: &str) -> Option<&'static Entry> {
    let handler = handler_for(path);
    if handler == Some(Handler::World) {
        return None;
    }
    let row = Row { path, key, handler };
    LIST.iter().find(|entry| (entry.has)(&row))
}

/// How the mod knows the texts of a file, but for those in code.
pub(super) fn by(path: &str) -> Option<(Kind, By)> {
    entry(path, "").map(|entry| (entry.kind, entry.by))
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Language,
        Kind::Code,
        Kind::Pages,
        Kind::Quests,
        Kind::Menus,
        Kind::Tips,
        Kind::Scripts,
        Kind::Data,
        Kind::Names,
        Kind::Messages,
        Kind::Other,
        Kind::Pictures,
    ];

    /// What the row `key` of the file a scan calls `path` is. `None` for the
    /// rows of a map, which the mod has nothing to do with.
    pub fn of(path: &str, key: &str) -> Option<Kind> {
        entry(path, key).map(|entry| entry.kind)
    }

    /// [`Kind::of`] for a whole file. The texts in the code of a mod are
    /// among the rows of its language file, and only their keys tell.
    pub fn of_file(path: &str) -> Option<Kind> {
        Kind::of(path, "")
    }

    /// The version of the mod that shows it first.
    pub fn since(self) -> &'static str {
        let mut entries = LIST.iter();
        let entry = entries.find(|entry| entry.kind == self);
        entry.expect("every kind has an entry").since
    }
}

/// How a row gets into the game for somebody without the mod: in the resource
/// pack or in the overrides. `None` when only the mod shows it.
pub fn without(path: &str, key: &str) -> Option<Route> {
    // The game never asks for a line that is in the code of a mod, or that the
    // mod reads itself. And nobody writes into what it knows something by.
    let is_code = code_text::is_key(key) || is_from_jar(key) || datapack::is_of_goal(path, key);
    let route = match other::is_written(path, key) {
        true => Route::Override,
        false => route_for(path),
    };
    let is_one = !is_code && matches!(route, Route::ResourcePack | Route::Override);
    is_one.then_some(route)
}

/// Which texts of the file at `path` that only the mod can show it would know
/// again, by key and text, when they go `from` a language into another. A word
/// by itself may be anybody's, unless its place tells where it comes from.
pub fn knows<'p>(path: &'p str, from: &str, to: &str) -> impl Fn(&str, &str) -> bool + use<'p> {
    let has_place = match by(path) {
        Some((_, By::Heard)) => false,
        // The file of a guide book itself is no page, and only says something.
        Some((_, By::Page)) => is_page(path, from, to),
        _ => true,
    };
    move |key, text| has_place || text::is_phrase(text) || datapack::word_place(path, key).is_some()
}

/// How many lines the mod shows and nothing else does. Lines without a word
/// don't count, nor do those the mod does not find either.
pub fn only_here(files: &[FileOutput], unused: &[Unused]) -> BTreeMap<Kind, usize> {
    let unused: HashSet<(&str, &str)> = unused
        .iter()
        .map(|row| (row.source_path.as_str(), row.key.as_str()))
        .collect();
    let mut found = BTreeMap::new();
    for file in files {
        let path = file.source_path.as_str();
        for (key, source) in &file.source {
            if file.fresh.contains_key(key)
                && without(path, key).is_none()
                && !unused.contains(&(path, key.as_str()))
                && classify_entry("", key, source, None) == EntryAction::Translate
                && let Some(kind) = Kind::of(path, key)
            {
                *found.entry(kind).or_default() += 1;
            }
        }
    }
    found
}
