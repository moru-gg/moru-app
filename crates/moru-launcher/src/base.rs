//! What a pack put into its game folder, written down when it did. Whatever
//! is different by now, the person did, or the game while it ran.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::archive::Zip;
use crate::error::Error;
use crate::files;
use crate::instance::{BASE, Instance};
use crate::jar::ModInfo;
use crate::launcher::Launcher;
use crate::pack::{OFF, Piece, Pieces, sha1_of};
use crate::setup::Version;
use crate::store::{Store, place};
use crate::time::millis;

const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Base {
    format: u32,
    /// Only what another launcher had on its list: the pack itself has to be
    /// asked before anything goes by it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_partial: bool,
    /// The pack's own file in the store, by its SHA-1.
    pub archive: Option<String>,
    /// By their way from the game folder on.
    pub pieces: Pieces,
    /// What the person put there with moru.
    pub added: Pieces,
    /// Mods moru switched off by itself, by their names, with the version
    /// each was on in. One that the person switches is no longer in here.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub held_back: BTreeMap<String, Version>,
    /// When each was written, in milliseconds since 1970: a file that is as
    /// old and as long as then need not be read to know that it is the same.
    written: BTreeMap<String, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Now {
    AsItWas,
    Changed,
    Gone,
}

/// How a file of the pack is by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub now: Now,
    /// Not switched off.
    pub is_on: bool,
}

impl Base {
    pub(crate) fn new(archive: Option<String>, pieces: Pieces, added: Pieces) -> Self {
        Self {
            format: FORMAT,
            is_partial: false,
            archive,
            pieces,
            added,
            held_back: BTreeMap::new(),
            written: BTreeMap::new(),
        }
    }

    /// The one for another version of the pack, in which what the person did
    /// goes along.
    pub(crate) fn of_version(&self, archive: Option<String>, pieces: Pieces) -> Self {
        Self {
            held_back: self.held_back.clone(),
            ..Self::new(archive, pieces, self.added.clone())
        }
    }

    /// What another launcher says that a pack brought, which is not all of it.
    pub(crate) fn partial(pieces: Pieces) -> Self {
        Self {
            is_partial: true,
            ..Self::new(None, pieces, Pieces::new())
        }
    }

    /// An empty one for a pack that came from nowhere.
    pub(crate) fn read(home: &Path) -> Result<Self, Error> {
        let path = home.join(BASE);
        if path.is_file() {
            files::read_json(&path)
        } else {
            Ok(Self::default())
        }
    }

    pub(crate) fn write(&self, home: &Path) -> Result<(), Error> {
        files::write(&home.join(BASE), &self.bytes()?)
    }

    pub(crate) fn bytes(&self) -> Result<Vec<u8>, Error> {
        serde_json::to_vec(self).map_err(|error| Error::unreadable(BASE, error))
    }

    /// Notes how old its files are, each in the first of these folders that
    /// has it.
    pub(crate) fn note_times(&mut self, folders: &[&Path]) {
        let all: Vec<&String> = self.pieces.keys().chain(self.added.keys()).collect();
        let times = all.into_par_iter().filter_map(|name| {
            let mut found = folders
                .iter()
                .filter_map(|folder| whereabouts(folder, name));
            Some((name.clone(), written(&found.next()?.0)?))
        });
        self.written = times.collect();
    }

    /// What is in `game` of the file the pack calls `name`.
    pub(crate) fn state(&self, game: &Path, name: &str) -> State {
        let piece = self.pieces.get(name).or_else(|| self.added.get(name));
        let Some((path, is_on)) = whereabouts(game, name) else {
            return State {
                now: Now::Gone,
                is_on: false,
            };
        };
        let is_as_long =
            |piece: &&Piece| path.metadata().is_ok_and(|found| found.len() == piece.size);
        let is_it = piece.filter(is_as_long).is_some_and(|piece| {
            let noted = self.written.get(name);
            noted.is_some() && noted == written(&path).as_ref()
                || sha1_of(&path).is_ok_and(|sha1| sha1 == piece.sha1)
        });
        State {
            now: if is_it { Now::AsItWas } else { Now::Changed },
            is_on,
        }
    }

    /// The SHA-1 of a file nobody has written to since it was put there, as
    /// far as that can be told without reading it.
    pub(crate) fn as_noted(&self, game: &Path, name: &str) -> Option<String> {
        let piece = self.added.get(name).or_else(|| self.pieces.get(name))?;
        let (path, _) = whereabouts(game, name)?;
        let is_it = path.metadata().ok()?.len() == piece.size
            && self.written.get(name) == Some(&written(&path)?);
        is_it.then(|| piece.sha1.clone())
    }

    /// What it needs from the store, by SHA-1.
    pub(crate) fn needs(&self) -> impl Iterator<Item = &str> {
        let pieces = self.pieces.values().chain(self.added.values());
        pieces
            .filter(|piece| piece.member.is_none())
            .map(|piece| piece.sha1.as_str())
            .chain(self.archive.as_deref())
    }
}

/// What a pack brought into its game folder, to tell it from what somebody
/// has put there since.
pub struct Brought {
    base: Base,
    game: PathBuf,
}

impl Brought {
    /// Whether the file, or anything in the folder, at `name` is the pack's
    /// and as it was.
    pub fn has(&self, name: &str) -> bool {
        let folder = format!("{name}/");
        let inside = self.base.pieces.range(folder.clone()..).next();
        inside.is_some_and(|(name, _)| name.starts_with(&folder))
            || self.base.pieces.contains_key(name)
                && self.base.state(&self.game, name).now == Now::AsItWas
    }
}

impl Launcher {
    /// `None` where nobody has written down all of what the pack brought: it
    /// is the person's own, or from another launcher.
    pub fn brought(&self, instance: &Instance) -> Option<Brought> {
        let base = Base::read(&self.home(&instance.id).ok()?).ok()?;
        let is_known = !base.is_partial && !base.pieces.is_empty();
        is_known.then(|| Brought {
            base,
            game: self.game_folder(instance),
        })
    }
}

/// Where a file is, switched on or off.
pub(crate) fn whereabouts(game: &Path, name: &str) -> Option<(PathBuf, bool)> {
    let on = game.join(name);
    if on.is_file() {
        return Some((on, true));
    }
    let off = game.join(format!("{name}{OFF}"));
    off.is_file().then_some((off, false))
}

fn written(path: &Path) -> Option<u64> {
    Some(millis(path.metadata().ok()?.modified().ok()?))
}

/// The files of a version of a pack, in the store or in the pack's archive.
/// Clones read on their own.
#[derive(Clone)]
pub(crate) struct Stock<'s> {
    store: &'s Store,
    archive: Option<(Zip, HashMap<String, usize>)>,
}

impl<'s> Stock<'s> {
    /// What of it is not here is not in it.
    pub(crate) fn open(store: &'s Store, archive: Option<&str>) -> Self {
        let archive = archive.and_then(|sha1| {
            let zip = Zip::open(&store.file(sha1)).ok()?;
            let members = zip.members().ok()?.into_iter();
            let members = members.map(|member| (member.name, member.index));
            Some((zip, members.collect()))
        });
        Self { store, archive }
    }

    pub(crate) fn read(&mut self, piece: &Piece) -> Option<Vec<u8>> {
        let Some(member) = &piece.member else {
            return fs::read(self.store.file(&piece.sha1)).ok();
        };
        let (zip, members) = self.archive.as_mut()?;
        let mut bytes = Vec::with_capacity(piece.size as usize);
        zip.copy(*members.get(member)?, &mut bytes).ok()?;
        Some(bytes)
    }

    /// What a mod says of itself, for a pack of this version.
    pub(crate) fn info(&mut self, piece: &Piece, version: &Version) -> Option<ModInfo> {
        if piece.member.is_none() {
            return ModInfo::read(&self.store.file(&piece.sha1), version);
        }
        ModInfo::of(self.read(piece)?, version)
    }

    /// Puts a file at `to`, where there is none.
    pub(crate) fn lay(&mut self, piece: &Piece, to: &Path) -> Result<(), Error> {
        let Some(member) = &piece.member else {
            let kept = self.store.file(&piece.sha1);
            // A game writes into its settings where they are, and the one in
            // the store is another pack's too. Into jars and archives nobody
            // does.
            let is_settled = to
                .extension()
                .is_some_and(|kind| kind == "jar" || kind == "zip" || kind == "disabled");
            return if is_settled {
                place(&kept, to).map(|_| ())
            } else {
                files::copy(&kept, to)
            };
        };
        let gone = || Error::unreadable(member, "it is not in the pack's file any more");
        let (zip, members) = self.archive.as_mut().ok_or_else(gone)?;
        let index = *members.get(member).ok_or_else(gone)?;
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
        }
        let mut out = fs::File::create(to).map_err(|error| Error::file(to, error))?;
        zip.copy(index, &mut out).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_as_it_was_by_its_age_or_by_its_bytes() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path();
        let piece = |text: &str| Piece {
            sha1: crate::download::Checksum::sha1_of(text.as_bytes()).to_string(),
            size: text.len() as u64,
            ..Piece::default()
        };
        let names = ["same", "older", "off", "changed", "gone"];
        let pieces = names.map(|name| (name.to_owned(), piece(name)));
        let mut base = Base::new(None, pieces.into(), Pieces::new());
        for name in &names[..4] {
            let file = if *name == "off" { "off.disabled" } else { name };
            files::write(&game.join(file), name.as_bytes()).unwrap();
        }
        base.note_times(&[&game.join("nowhere"), game]);
        files::write(&game.join("changed"), b"CHANGED").unwrap();
        // The clock of a disk may stand still between two writes.
        let long_ago = std::time::SystemTime::UNIX_EPOCH;
        for name in ["older", "changed"] {
            let file = fs::File::options().write(true).open(game.join(name));
            file.unwrap().set_modified(long_ago).unwrap();
        }
        let states = names.map(|name| {
            let state = base.state(game, name);
            (state.now, state.is_on)
        });
        assert_eq!(
            states,
            [
                (Now::AsItWas, true),
                (Now::AsItWas, true),
                (Now::AsItWas, false),
                (Now::Changed, true),
                (Now::Gone, false)
            ]
        );
        base.write(game).unwrap();
        assert_eq!(Base::read(game).unwrap(), base);
        assert_eq!(Base::read(&game.join("nowhere")).unwrap(), Base::default());
    }

    #[test]
    fn what_a_pack_brought_is_told_from_what_came_since() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path();
        let piece = Piece {
            sha1: crate::download::Checksum::sha1_of(b"own").to_string(),
            size: 3,
            ..Piece::default()
        };
        let names = ["packs/own.zip", "packs/folder/pack.mcmeta", "quests/one"];
        let pieces = names.map(|name| (name.to_owned(), piece.clone()));
        for (name, text) in [
            (names[0], "own"),
            (names[2], "somebody's"),
            ("packs/theirs.zip", "own"),
        ] {
            files::write(&game.join(name), text.as_bytes()).unwrap();
        }
        let brought = Brought {
            base: Base::new(None, pieces.into(), Pieces::new()),
            game: game.to_owned(),
        };
        assert!(brought.has("packs/own.zip") && brought.has("packs/folder"));
        for other in ["packs/theirs.zip", "packs/fold", "quests/one"] {
            assert!(!brought.has(other), "{other}");
        }
    }
}
