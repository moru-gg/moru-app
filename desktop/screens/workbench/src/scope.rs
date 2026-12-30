//! What a translation leaves out: by mod, by what its text is for, by file. Every change names only what it is about, so the
//! rest of the pack, and what an update adds, stays in.

use std::collections::HashSet;

use gpui::{App, SharedString};
use moru_frame::words::language;

use crate::{
    data::{Purpose, Scope, ScopeFile, Unit},
    names,
};

/// In the order they are always named in.
pub const PURPOSES: [Purpose; 7] = [
    Purpose::Things,
    Purpose::Menus,
    Purpose::Books,
    Purpose::Quests,
    Purpose::Scripts,
    Purpose::Code,
    Purpose::Pictures,
];

/// A mod or a place, and what the choice makes of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitRow {
    pub unit: usize,
    pub lines: usize,
    /// All of it is left out.
    pub out: bool,
    /// Only what its text is for keeps it out, so putting it back would change nothing.
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindRow {
    pub purpose: Purpose,
    pub lines: usize,
    pub out: bool,
}

/// What a scope names, ready to be asked about thousands of files.
struct Named<'a> {
    mods: HashSet<&'a str>,
    files: HashSet<&'a str>,
    folders: Vec<&'a str>,
}

impl<'a> Named<'a> {
    fn new(scope: &'a Scope) -> Self {
        let (folders, files): (Vec<&str>, Vec<&str>) = scope
            .files
            .iter()
            .map(|entry| entry.as_ref())
            .partition(|entry| entry.ends_with('/'));
        Self {
            mods: scope.mods.iter().map(|id| id.as_ref()).collect(),
            files: files.into_iter().collect(),
            folders,
        }
    }

    fn has_unit(&self, unit: &Unit) -> bool {
        unit.ids.iter().any(|id| self.mods.contains(id.as_ref()))
    }

    fn has_file(&self, unit: &Unit, file: &ScopeFile) -> bool {
        if self.files.is_empty() && self.folders.is_empty() {
            return false;
        }
        let path = path_of(unit, file);
        self.files.contains(path.as_str())
            || self.folders.iter().any(|folder| path.starts_with(folder))
    }
}

fn path_of(unit: &Unit, file: &ScopeFile) -> String {
    format!("{}{}", unit.root, file.path)
}

/// The mods and places of a pack, the ones with the most to translate first.
pub fn unit_rows(units: &[Unit], scope: &Scope) -> Vec<UnitRow> {
    let named = Named::new(scope);
    let mut rows: Vec<_> = units
        .iter()
        .enumerate()
        .map(|(ix, unit)| {
            let whole = named.has_unit(unit);
            let (mut out, mut held) = (true, !whole);
            for file in &unit.files {
                let by_name = whole || named.has_file(unit, file);
                out &= by_name || scope.purposes.contains(&file.purpose);
                held &= !by_name;
            }
            UnitRow {
                unit: ix,
                lines: unit.files.iter().map(|file| file.lines).sum(),
                out,
                held: held && out,
            }
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.lines));
    rows
}

/// What the text of a pack is for.
pub fn kind_rows(units: &[Unit], pictures: usize, scope: &Scope) -> Vec<KindRow> {
    let mut lines = [0; PURPOSES.len()];
    for file in units.iter().flat_map(|unit| &unit.files) {
        if let Some(at) = PURPOSES.iter().position(|known| *known == file.purpose) {
            lines[at] += file.lines;
        }
    }
    let rows = PURPOSES
        .into_iter()
        .zip(lines)
        .map(|(purpose, lines)| KindRow {
            purpose,
            // They are counted for the whole pack, and no file of a mod stands for them.
            lines: match purpose {
                Purpose::Pictures => pictures,
                _ => lines,
            },
            out: scope.purposes.contains(&purpose),
        });
    rows.filter(|row| row.lines > 0).collect()
}

/// How many lines are still in.
pub fn lines_in(units: &[Unit], scope: &Scope) -> usize {
    let named = Named::new(scope);
    let in_unit = |unit: &Unit| -> usize {
        let files = unit.files.iter();
        files
            .filter(|file| !scope.purposes.contains(&file.purpose) && !named.has_file(unit, file))
            .map(|file| file.lines)
            .sum()
    };
    let units = units.iter().filter(|unit| !named.has_unit(unit));
    units.map(in_unit).sum()
}

/// What a mod or a place is called: the name it gives itself, else its id, a map's list, or its folder.
pub fn unit_name(unit: &Unit, cx: &App) -> SharedString {
    if let Some(name) = unit.name.as_ref().or(unit.ids.first()) {
        return name.clone();
    }
    let root = unit.root.trim_end_matches('/');
    names::map_list(root, language(cx)).unwrap_or_else(|| {
        let root = root.trim_end_matches('!');
        root.rsplit('/').next().unwrap_or(root).to_owned().into()
    })
}

/// Leaves whole mods or places out, or puts them back; what is left out by what it is for stays out.
pub fn with_units(units: &[Unit], scope: &Scope, which: &[usize], out: bool) -> Scope {
    let mut scope = scope.clone();
    let which = || which.iter().map(|ix| &units[*ix]);
    let paths_of = |unit: &Unit| -> Vec<String> {
        let files = unit.files.iter();
        files.map(|file| path_of(unit, file)).collect()
    };
    let paths: HashSet<String> = which().flat_map(paths_of).collect();
    if out {
        scope.files.retain(|file| !paths.contains(file.as_ref()));
        for unit in which() {
            match unit.ids.first() {
                Some(id) => scope.mods.push(id.clone()),
                None if !unit.root.is_empty() => scope.files.push(unit.root.clone()),
                // Files beside the pack's folders have no path in common.
                None => scope
                    .files
                    .extend(paths_of(unit).into_iter().map(Into::into)),
            }
        }
    } else {
        let ids: HashSet<&SharedString> = which().flat_map(|unit| &unit.ids).collect();
        scope.mods.retain(|id| !ids.contains(id));
        // A whole folder that is named gives way to the rest of what it holds.
        let mut folders = Vec::new();
        scope.files.retain(|entry| {
            if !entry.ends_with('/') {
                return !paths.contains(entry.as_ref());
            }
            let gives_way = paths.iter().any(|path| path.starts_with(entry.as_ref()));
            if gives_way {
                folders.push(entry.clone());
            }
            !gives_way
        });
        if !folders.is_empty() {
            let is_left = |path: &String| {
                let mut folders = folders.iter();
                folders.any(|folder| path.starts_with(folder.as_ref())) && !paths.contains(path)
            };
            let rest = units.iter().flat_map(paths_of).filter(is_left);
            scope.files.extend(rest.map(SharedString::from));
        }
    }
    for names in [&mut scope.mods, &mut scope.files] {
        names.sort();
        names.dedup();
    }
    scope
}

pub fn with_purposes(scope: &Scope, which: &[Purpose], out: bool) -> Scope {
    let mut scope = scope.clone();
    scope.purposes = PURPOSES
        .into_iter()
        .filter(|known| match which.contains(known) {
            true => out,
            false => scope.purposes.contains(known),
        })
        .collect();
    scope
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(ids: &[&str], root: &str, files: &[(&str, Purpose, usize)]) -> Unit {
        Unit {
            ids: ids.iter().map(|id| id.to_string().into()).collect(),
            root: root.to_owned().into(),
            name: None,
            files: files
                .iter()
                .map(|(path, purpose, lines)| ScopeFile {
                    path: path.to_string().into(),
                    purpose: *purpose,
                    lines: *lines,
                })
                .collect(),
        }
    }

    fn units() -> Vec<Unit> {
        vec![
            unit(
                &["create"],
                "mods/create.jar!/",
                &[
                    ("en_us.json", Purpose::Things, 100),
                    ("book.json", Purpose::Books, 20),
                ],
            ),
            unit(
                &[],
                "config/ftbquests/",
                &[
                    ("a.snbt", Purpose::Quests, 300),
                    ("b.snbt", Purpose::Quests, 5),
                ],
            ),
        ]
    }

    #[test]
    fn a_folder_that_was_left_out_gives_way_to_what_stays_out() {
        let units = units();
        let whole = Scope {
            files: vec!["config/".into()],
            ..Scope::default()
        };
        assert!(unit_rows(&units, &whole)[0].out);
        let back = with_units(&units, &whole, &[1], false);
        assert_eq!(back, Scope::default());

        let quests = with_units(&units, &Scope::default(), &[1], true);
        assert_eq!(quests.files, ["config/ftbquests/"]);
        assert_eq!(with_units(&units, &quests, &[1], false), Scope::default());
    }

    #[test]
    fn a_kind_keeps_a_mod_out_that_nobody_named() {
        let units = units();
        let scope = with_purposes(&Scope::default(), &[Purpose::Quests], true);
        let rows = unit_rows(&units, &scope);
        assert_eq!((rows[0].unit, rows[0].out, rows[0].held), (1, true, true));
        assert_eq!((rows[1].out, rows[1].held), (false, false));
        assert_eq!(
            with_purposes(&scope, &[Purpose::Quests], false),
            Scope::default()
        );
        let kinds = kind_rows(&units, 0, &scope);
        assert_eq!(
            kinds
                .iter()
                .map(|row| (row.purpose, row.lines, row.out))
                .collect::<Vec<_>>(),
            [
                (Purpose::Things, 100, false),
                (Purpose::Books, 20, false),
                (Purpose::Quests, 305, true),
            ]
        );
    }

    #[test]
    fn pictures_are_no_lines_of_another_kind() {
        let units = [unit(
            &["buttons"],
            "mods/buttons.jar!/",
            &[("en_us.json", Purpose::Code, 40)],
        )];
        let kinds = kind_rows(&units, 7, &Scope::default());
        let count = |purpose| {
            kinds
                .iter()
                .find(|row| row.purpose == purpose)
                .unwrap()
                .lines
        };
        assert_eq!((count(Purpose::Code), count(Purpose::Pictures)), (40, 7));
    }

    #[test]
    fn what_is_out_for_two_reasons_is_taken_away_once() {
        let units = units();
        assert_eq!(lines_in(&units, &Scope::default()), 425);
        let books = with_purposes(&Scope::default(), &[Purpose::Books], true);
        assert_eq!(lines_in(&units, &books), 405);
        assert_eq!(
            lines_in(&units, &with_units(&units, &books, &[0], true)),
            305
        );
        let nothing = with_units(&units, &books, &[0, 1], true);
        assert_eq!(lines_in(&units, &nothing), 0);
        assert_eq!(with_units(&units, &nothing, &[0, 1], false), books);
    }
}
