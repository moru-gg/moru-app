//! Changing many files of a pack at once, or none of them. Everything new is
//! ready beside the game folder before the first file moves, what moves is
//! written down before it does, and what goes away is kept to be had back.
//!
//! Who ends the program in the middle finds the old state the next time.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::base::Base;
use crate::error::Error;
use crate::files::{self, inside};
use crate::instance::{BASE, GAME, RECORD, Source, is_played, is_trace};
use crate::progress::Stage;

/// What is being moved. It is there only while files are.
const JOURNAL: &str = "swap.json";
/// What will be there, laid out as in the game folder.
pub(crate) const NEXT: &str = "next";
/// What was there before the last change.
const BEFORE: &str = "before";
/// The same, while there still is the one of the change before.
const BEFORE_NEXT: &str = "before.next";
const DONE: &str = "change.json";
/// In the folder of what was: files that made room for others, and copies of
/// those that stayed and that a game may write to.
const GONE: &str = "gone";
const STAYED: &str = "stayed";
const LOCK: &str = "lock";

/// A pack's folder while nobody else may change it or start its game.
pub(crate) struct Held(File);

/// Closing the file is not enough: a program that is being started at that
/// moment has it too, and the lock with it.
impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Journal {
    /// Files and folders of the game folder that go away.
    takes: Vec<String>,
    /// Those that come, and where from: a way from the pack's folder on.
    puts: Vec<(String, String)>,
}

/// The last change of a pack, which can be undone.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Change {
    /// In milliseconds since 1970.
    pub at: u64,
    pub from: Option<Source>,
    pub to: Option<Source>,
    /// Copies of worlds that were made just before.
    pub backups: Vec<PathBuf>,
    /// The mods that were there before, by their files without the mark of a
    /// switched-off one.
    #[serde(default)]
    pub mods: Vec<String>,
}

/// The mods in a game folder now, as [`Change`] has them.
pub(crate) fn mods(game: &Path) -> Vec<String> {
    let all = files::all_in(&game.join("mods")).into_iter();
    let all = all.map(|name| crate::pack::switched(format!("mods/{name}")).0);
    all.filter(|name| crate::pack::is_mod(name)).collect()
}

#[derive(Debug, Deserialize, Serialize)]
struct Done {
    #[serde(flatten)]
    change: Change,
    #[serde(flatten)]
    journal: Journal,
}

/// Something to change, with everything new laid out in [`next`].
pub(crate) struct Swap<'s> {
    pub home: &'s Path,
    /// Of what is in the game folder now.
    pub takes: BTreeSet<String>,
    /// Of what is in [`next`].
    pub puts: BTreeSet<String>,
    /// The pack's records as they will be, by their names.
    pub records: Vec<(&'static str, Vec<u8>)>,
    /// None for a pack that is only just coming: there is nothing it could go
    /// back to, and nothing of before is kept.
    pub change: Option<Change>,
}

/// Takes hold of a pack's folder, and first puts right what a change left
/// that was cut off. None while somebody else holds it.
pub(crate) fn hold(home: &Path) -> Result<Option<Held>, Error> {
    let path = home.join(LOCK);
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| Error::file(&path, error))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        // Some network drives know no locks.
        Err(TryLockError::Error(_)) => {}
    }
    recover(home)?;
    Ok(Some(Held(lock)))
}

/// Whether a change was cut off in the middle, or is under way.
pub(crate) fn is_torn(home: &Path) -> bool {
    home.join(JOURNAL).exists()
}

/// An empty folder to lay new files out in.
pub(crate) fn next(home: &Path) -> Result<PathBuf, Error> {
    let next = home.join(NEXT);
    files::remove(&next).map_err(|error| Error::file(&next, error))?;
    fs::create_dir_all(&next).map_err(|error| Error::file(&next, error))?;
    Ok(next)
}

fn recover(home: &Path) -> Result<(), Error> {
    let journal = home.join(JOURNAL);
    let undone = home.join(BEFORE_NEXT);
    if journal.is_file() {
        // One that was not written whole was written before anything moved.
        if let Ok(moves) = files::read_json::<Journal>(&journal) {
            back(home, &moves)?;
        }
        fs::remove_file(&journal).map_err(|error| Error::file(&journal, error))?;
    } else if undone.join(DONE).is_file() {
        return settle(home);
    }
    files::remove(&undone).map_err(|error| Error::file(&undone, error))
}

/// Moves everything back to where it was.
fn back(home: &Path, moves: &Journal) -> Result<(), Error> {
    let (game, before) = (home.join(GAME), home.join(BEFORE_NEXT));
    for (name, from) in moves.puts.iter().rev() {
        let (here, from) = (inside(&game, name)?, inside(home, from)?);
        if !exists(&from) && exists(&here) {
            rename(&here, &from)?;
        }
    }
    for name in moves.takes.iter().rev() {
        let (gone, here) = (before.join(GONE).join(name), inside(&game, name)?);
        if exists(&gone) {
            rename(&gone, &here)?;
        }
    }
    for record in [BASE, RECORD] {
        let old = before.join(record);
        if old.is_file() {
            files::write(&home.join(record), &files::read(&old)?)?;
        }
    }
    Ok(())
}

/// The change is done: what was before it takes the place of what was before
/// the last one.
fn settle(home: &Path) -> Result<(), Error> {
    let (before, new) = (home.join(BEFORE), home.join(BEFORE_NEXT));
    files::remove(&before).map_err(|error| Error::file(&before, error))?;
    rename(&new, &before)?;
    let _ = files::remove(&home.join(NEXT));
    Ok(())
}

impl Swap<'_> {
    /// Does it. `held` says that nobody else is at it.
    pub(crate) fn run(self, _held: &Held, tell: &mut dyn FnMut(Stage)) -> Result<(), Error> {
        let puts = self.puts.iter();
        let puts = puts.map(|name| (name.clone(), format!("{NEXT}/{name}")));
        let moves = Journal {
            takes: self.takes.into_iter().collect(),
            puts: puts.collect(),
        };
        run(self.home, moves, &self.records, self.change, tell)
    }
}

fn run(
    home: &Path,
    moves: Journal,
    records: &[(&'static str, Vec<u8>)],
    mut change: Option<Change>,
    tell: &mut dyn FnMut(Stage),
) -> Result<(), Error> {
    let is_kept = change.is_some();
    for path in change.iter_mut().flat_map(|change| &mut change.backups) {
        if let Ok(rest) = path.strip_prefix(home) {
            *path = rest.to_owned();
        }
    }
    let (game, before) = (home.join(GAME), home.join(BEFORE_NEXT));
    fs::create_dir_all(&before).map_err(|error| Error::file(&before, error))?;
    if is_kept {
        let leaving: BTreeSet<&str> = moves.takes.iter().map(String::as_str).collect();
        let staying = files::all_in(&game).into_par_iter().filter(|name| {
            !leaving.contains(name.as_str())
                && !is_played(name)
                && !is_trace(name)
                && !is_settled(name)
        });
        staying.try_for_each(|name| {
            files::copy_with_time(&game.join(&name), &before.join(STAYED).join(&name))
        })?;
    }
    for record in [BASE, RECORD] {
        let now = home.join(record);
        if now.is_file() {
            files::copy(&now, &before.join(record))?;
        }
    }
    let journal = home.join(JOURNAL);
    write_through(&journal, &moves)?;

    let moved = (|| {
        let of = (moves.takes.len() + moves.puts.len()) as u32;
        let mut done = 0;
        let mut step = || {
            done += 1;
            if done % 64 == 0 || done == of {
                tell(Stage::Placing { done, of });
            }
        };
        for name in &moves.takes {
            let here = inside(&game, name)?;
            if exists(&here) {
                rename(&here, &before.join(GONE).join(name))?;
                prune(&game, &here);
            }
            step();
        }
        for (name, from) in &moves.puts {
            rename(&home.join(from), &inside(&game, name)?)?;
            step();
        }
        for (name, bytes) in records {
            files::write(&home.join(name), bytes)?;
        }
        // From here on it has happened: the note goes from „doing“ to „done“
        // in one step.
        if let Some(change) = change {
            let done = Done {
                change,
                journal: moves.clone(),
            };
            write_through(&before.join(DONE), &done)?;
        }
        fs::remove_file(&journal).map_err(|error| Error::file(&journal, error))
    })();
    if let Err(error) = moved {
        back(home, &moves)?;
        let _ = fs::remove_file(&journal);
        let _ = files::remove(&before);
        return Err(error);
    }
    if is_kept {
        return settle(home);
    }
    // What cannot go now goes when somebody takes hold the next time.
    let _ = files::remove(&before);
    let _ = files::remove(&home.join(NEXT));
    Ok(())
}

/// What was done last, if the pack was there before it.
fn done(home: &Path) -> Result<Done, Error> {
    let before = home.join(BEFORE);
    let path = before.join(DONE);
    let done: Done = files::read_json(&path)?;
    let Done { change, journal } = &done;
    // New packs once noted how they came, too, from their version to the same.
    // Undoing that takes everything away that is the pack's.
    let had_its_mods = || {
        let base = Base::read(&before).unwrap_or_default();
        let mut mods = change.mods.iter();
        mods.any(|name| base.pieces.contains_key(name))
    };
    if change.from == change.to && !journal.puts.is_empty() && !had_its_mods() {
        return Err(Error::file(path, io::ErrorKind::NotFound.into()));
    }
    Ok(done)
}

/// The last change of a pack, if there is one that can be undone.
pub(crate) fn last(home: &Path) -> Option<Change> {
    let mut change = done(home).ok()?.change;
    // They are noted from the pack's folder on.
    let there = |path: &mut PathBuf| *path = home.join(&path);
    change.backups.iter_mut().for_each(there);
    Some(change)
}

/// What the pack had laid before its last change.
pub(crate) fn base_before(home: &Path) -> Result<Base, Error> {
    Base::read(&home.join(BEFORE))
}

/// Undoes the last change: every file that was there is there again as it
/// was. What came since stays.
pub(crate) fn undo(
    home: &Path,
    _held: &Held,
    at: u64,
    backups: Vec<PathBuf>,
    tell: &mut dyn FnMut(Stage),
) -> Result<(), Error> {
    let done = done(home)?;
    let (game, before) = (home.join(GAME), home.join(BEFORE));
    let mut takes: BTreeSet<String> = done
        .journal
        .puts
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let mut puts = Vec::new();
    for name in done.journal.takes {
        if exists(&before.join(GONE).join(&name)) {
            puts.push((name.clone(), format!("{BEFORE}/{GONE}/{name}")));
            takes.insert(name);
        }
    }
    let stayed = files::all_in(&before.join(STAYED));
    let changed: Vec<String> = stayed
        .into_par_iter()
        .filter(|name| !is_same(&before.join(STAYED).join(name), &game.join(name)))
        .collect();
    for name in changed {
        puts.push((name.clone(), format!("{BEFORE}/{STAYED}/{name}")));
        takes.insert(name);
    }
    let mut records = Vec::new();
    for record in [BASE, RECORD] {
        let old = before.join(record);
        if old.is_file() {
            records.push((record, files::read(&old)?));
        }
    }
    let moves = Journal {
        takes: takes.into_iter().collect(),
        puts,
    };
    let change = Change {
        at,
        from: done.change.to,
        to: done.change.from,
        backups,
        mods: mods(&game),
    };
    run(home, moves, &records, Some(change), tell)
}

/// Jars and archives: no game writes into them.
fn is_settled(name: &str) -> bool {
    let name = name.strip_suffix(crate::pack::OFF).unwrap_or(name);
    name.ends_with(".jar") || name.ends_with(".zip")
}

fn is_same(one: &Path, other: &Path) -> bool {
    let (Ok(first), Ok(second)) = (one.metadata(), other.metadata()) else {
        return false;
    };
    if first.len() != second.len() {
        return false;
    }
    first.modified().ok() == second.modified().ok()
        || fs::read(one)
            .ok()
            .is_some_and(|bytes| fs::read(other).is_ok_and(|other| other == bytes))
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Folders that nothing is in any more go too.
fn prune(game: &Path, gone: &Path) {
    let mut above = gone.parent();
    while let Some(folder) = above.filter(|folder| *folder != game) {
        if fs::remove_dir(folder).is_err() {
            return;
        }
        above = folder.parent();
    }
}

fn rename(from: &Path, to: &Path) -> Result<(), Error> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    files::rename(from, to).map_err(|error| Error::file(from, error))
}

/// A note that is on the disk before anything goes by it.
fn write_through(path: &Path, value: &impl Serialize) -> Result<(), Error> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
    let part = files::part(path);
    File::create(&part)
        .and_then(|mut file| {
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .and_then(|()| files::rename(&part, path))
        .map_err(|error| Error::file(path, error))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::pack::{Piece, Pieces};
    use crate::sites::Site;

    struct Pack {
        folder: tempfile::TempDir,
    }

    const CHANGE: Change = Change {
        at: 1,
        from: None,
        to: Some(Source {
            site: Site::File,
            project: None,
            version: None,
            name: String::new(),
            version_name: String::new(),
        }),
        backups: Vec::new(),
        mods: Vec::new(),
    };

    impl Pack {
        fn new() -> Self {
            let pack = Self {
                folder: tempfile::tempdir().unwrap(),
            };
            for (name, text) in [
                ("game/mods/a-1.jar", "a1"),
                ("game/mods/mine.jar", "mine"),
                ("game/config/a.toml", "a = 1"),
                ("game/config/deep/b.toml", "b = 1"),
                ("game/saves/World/level.dat", "world"),
                ("base.json", "{}"),
                ("instance.json", "{\"v\": 1}"),
            ] {
                files::write(&pack.home().join(name), text.as_bytes()).unwrap();
            }
            pack
        }

        fn home(&self) -> &Path {
            self.folder.path()
        }

        fn game(&self) -> BTreeMap<String, String> {
            let game = self.home().join(GAME);
            let read = |name: String| {
                let text = fs::read_to_string(game.join(&name)).unwrap();
                (name, text)
            };
            files::all_in(&game).into_iter().map(read).collect()
        }

        /// To the version where the mod is `a-2.jar` and one setting is gone.
        fn swap(&self) -> Swap<'_> {
            let next = next(self.home()).unwrap();
            files::write(&next.join("mods/a-2.jar"), b"a2").unwrap();
            files::write(&next.join("config/a.toml"), b"a = 2").unwrap();
            let names = |all: &[&str]| all.iter().map(|name| (*name).to_owned()).collect();
            Swap {
                home: self.home(),
                takes: names(&["mods/a-1.jar", "config/a.toml", "config/deep/b.toml"]),
                puts: names(&["mods/a-2.jar", "config/a.toml"]),
                records: vec![(RECORD, b"{\"v\": 2}".to_vec())],
                change: Some(CHANGE),
            }
        }

        fn record(&self) -> String {
            fs::read_to_string(self.home().join(RECORD)).unwrap()
        }
    }

    #[test]
    fn a_change_is_done_and_undone() {
        let pack = Pack::new();
        let first = pack.game();
        let held = hold(pack.home()).unwrap().unwrap();
        assert!(hold(pack.home()).unwrap().is_none());
        pack.swap().run(&held, &mut |_| {}).unwrap();
        let second = pack.game();
        let names: Vec<_> = second.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "config/a.toml",
                "mods/a-2.jar",
                "mods/mine.jar",
                "saves/World/level.dat"
            ]
        );
        assert_eq!(second["config/a.toml"], "a = 2");
        assert!(!pack.home().join("game/config/deep").exists());
        assert_eq!(pack.record(), "{\"v\": 2}");
        assert_eq!(last(pack.home()), Some(CHANGE));

        // The game was started with it: a mod wrote, and the person played.
        let write = |name: &str, text: &str| {
            files::write(&pack.home().join(GAME).join(name), text.as_bytes()).unwrap();
        };
        write("config/a.toml", "a = 3");
        write("saves/World/level.dat", "played");
        write("mods/mine-too.jar", "later");
        undo(pack.home(), &held, 2, Vec::new(), &mut |_| {}).unwrap();
        let mut expected = first.clone();
        expected.insert("saves/World/level.dat".to_owned(), "played".to_owned());
        expected.insert("mods/mine-too.jar".to_owned(), "later".to_owned());
        assert_eq!(pack.game(), expected);
        assert_eq!(pack.record(), "{\"v\": 1}");

        // And forth again.
        undo(pack.home(), &held, 3, Vec::new(), &mut |_| {}).unwrap();
        assert_eq!(pack.game()["config/a.toml"], "a = 3");
        assert!(pack.game().contains_key("mods/a-2.jar"));
        assert_eq!(pack.record(), "{\"v\": 2}");
    }

    /// Ends the program after each single step, by putting the folder into
    /// the state it has then.
    #[test]
    fn a_change_that_was_cut_off_anywhere_never_happened() {
        for cut in 0..=6 {
            let pack = Pack::new();
            let first = pack.game();
            let swap = pack.swap();
            let (home, game) = (pack.home(), pack.home().join(GAME));
            let before = home.join(BEFORE_NEXT);
            fs::create_dir_all(&before).unwrap();
            for record in [BASE, RECORD] {
                fs::copy(home.join(record), before.join(record)).unwrap();
            }
            let moves = Journal {
                takes: swap.takes.iter().cloned().collect(),
                puts: swap
                    .puts
                    .iter()
                    .map(|name| (name.clone(), format!("{NEXT}/{name}")))
                    .collect(),
            };
            write_through(&home.join(JOURNAL), &moves).unwrap();
            let takes = moves.takes.iter().map(|name| {
                let to = before.join(GONE).join(name);
                (game.join(name), to)
            });
            let puts = moves
                .puts
                .iter()
                .map(|(name, from)| (home.join(from), game.join(name)));
            for (from, to) in takes.chain(puts).take(cut) {
                rename(&from, &to).unwrap();
            }
            if cut == 6 {
                files::write(&home.join(RECORD), b"{\"v\": 2}").unwrap();
            }
            let _held = hold(home).unwrap().unwrap();
            assert_eq!(pack.game(), first, "cut after {cut}");
            assert_eq!(pack.record(), "{\"v\": 1}");
            assert!(!home.join(JOURNAL).exists() && !before.exists());
        }
    }

    #[test]
    fn whoever_lets_go_lets_go_at_once() {
        let pack = Pack::new();
        let held = hold(pack.home()).unwrap().unwrap();
        assert!(hold(pack.home()).unwrap().is_none());
        let _of_a_program_that_starts = held.0.try_clone().unwrap();
        drop(held);
        assert!(hold(pack.home()).unwrap().is_some());
    }

    #[test]
    fn a_change_that_was_done_is_only_tidied_up() {
        let pack = Pack::new();
        let held = hold(pack.home()).unwrap().unwrap();
        pack.swap().run(&held, &mut |_| {}).unwrap();
        let second = pack.game();
        drop(held);
        // Cut off between the last note and the last folder.
        fs::rename(pack.home().join(BEFORE), pack.home().join(BEFORE_NEXT)).unwrap();
        let held = hold(pack.home()).unwrap().unwrap();
        assert_eq!(pack.game(), second);
        undo(pack.home(), &held, 2, Vec::new(), &mut |_| {}).unwrap();
        assert!(pack.game().contains_key("mods/a-1.jar"));
    }

    #[test]
    fn nothing_is_kept_of_before_a_pack_was_there() {
        let pack = Pack::new();
        let held = hold(pack.home()).unwrap().unwrap();
        let swap = Swap {
            change: None,
            ..pack.swap()
        };
        swap.run(&held, &mut |_| {}).unwrap();
        assert!(pack.game().contains_key("mods/a-2.jar"));
        assert_eq!(last(pack.home()), None);
        for name in [BEFORE, BEFORE_NEXT, NEXT, JOURNAL] {
            assert!(!pack.home().join(name).exists(), "{name}");
        }
    }

    /// New packs noted that once, and some people have undone it.
    #[test]
    fn how_a_pack_came_is_no_way_back() {
        let pack = Pack::new();
        fs::remove_file(pack.home().join(BASE)).unwrap();
        let held = hold(pack.home()).unwrap().unwrap();
        let its = || BTreeSet::from(["mods/a-2.jar".to_owned()]);
        let to_the_same = || Change {
            from: CHANGE.to,
            mods: mods(&pack.home().join(GAME)),
            ..CHANGE
        };
        let pieces = Pieces::from([("mods/a-2.jar".to_owned(), Piece::default())]);
        let base = Base::new(None, pieces, Pieces::new()).bytes().unwrap();
        let came = Swap {
            takes: BTreeSet::new(),
            puts: its(),
            records: vec![(BASE, base)],
            change: Some(to_the_same()),
            ..pack.swap()
        };
        came.run(&held, &mut |_| {}).unwrap();
        let whole = pack.game();
        assert_eq!(last(pack.home()), None);
        undo(pack.home(), &held, 2, Vec::new(), &mut |_| {}).unwrap_err();
        assert_eq!(pack.game(), whole);

        let went = Swap {
            takes: its(),
            puts: BTreeSet::new(),
            records: Vec::new(),
            change: Some(to_the_same()),
            ..pack.swap()
        };
        went.run(&held, &mut |_| {}).unwrap();
        assert!(!pack.game().contains_key("mods/a-2.jar"));
        // That can be undone, and then all is as it should be.
        assert!(last(pack.home()).is_some());
        undo(pack.home(), &held, 3, Vec::new(), &mut |_| {}).unwrap();
        assert_eq!(pack.game(), whole);
        assert_eq!(last(pack.home()), None);
    }

    #[test]
    fn a_file_that_cannot_come_leaves_everything_as_it_was() {
        let pack = Pack::new();
        let first = pack.game();
        let held = hold(pack.home()).unwrap().unwrap();
        let mut swap = pack.swap();
        swap.puts.insert("mods/never-laid-out.jar".to_owned());
        let error = swap.run(&held, &mut |_| {}).unwrap_err();
        assert_eq!(error.code(), "file");
        assert_eq!(pack.game(), first);
        assert_eq!(pack.record(), "{\"v\": 1}");
        assert_eq!(last(pack.home()), None);
    }
}
