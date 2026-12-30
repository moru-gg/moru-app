//! Three states of a game folder held against each other: as the pack laid
//! it, as it is, and as the other version would lay it. What comes out is a
//! list of what goes and what comes, and nothing is touched here.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use rayon::prelude::*;

use super::{Fate, Knowledge, Mine, Named, Opened, Preview, Setting, Update};
use crate::base::{Base, Now, State, Stock, whereabouts};
use crate::error::Error;
use crate::files;
use crate::instance::{Instance, is_played};
use crate::jar::ModInfo;
use crate::pack::{Item, OFF, Pack, Piece, Pieces, is_mod, sha1_of, stem};
use crate::settings::{self, options};
use crate::setup::Version;
use crate::version::compare;
use crate::worlds::{SAVES, SERVERS};

/// Beside a file of the person's that had to make room.
const MINE: &str = ".mine";
/// Files the person chooses one of, by its name in some setting.
const CHOSEN: [&str; 2] = ["resourcepacks/", "shaderpacks/"];
/// Settings with the name of a shader in them.
const NAMES_SHADER: [&str; 3] = [
    "config/iris.properties",
    "config/oculus.properties",
    "optionsshaders.txt",
];

pub(super) struct Maker<'m> {
    pub game: &'m Path,
    pub instance: &'m Instance,
    pub base: &'m Base,
    pub pack: &'m Pack,
    /// The files of the version there is, and of the one that comes.
    pub old: Stock<'m>,
    pub new: Stock<'m>,
    pub knowledge: &'m Knowledge,
    /// When the version there is came, in milliseconds since 1970.
    pub since: u64,
    /// When each world was copied before that.
    pub backups: HashMap<String, u64>,
}

/// What is to be done to the folder.
pub(super) struct Plan {
    pub takes: BTreeSet<String>,
    pub lays: BTreeMap<String, Lay>,
    /// Folders that come as a whole.
    pub folders: Vec<String>,
    pub base: Base,
    pub preview: Preview,
}

pub(crate) enum Lay {
    Piece(Piece),
    Bytes(Vec<u8>),
    /// A file that is in the folder already, by its name there.
    Copy(String),
}

/// Who a mod is, whatever its file is called.
#[derive(Clone, Debug, Default)]
struct Who {
    /// What it calls itself.
    id: String,
    /// What a site calls it.
    item: Option<Item>,
    name: String,
    version: String,
    info: Option<ModInfo>,
}

/// A mod's file: as a pack has it, or as it is in the folder.
struct File {
    /// Without the mark of a switched-off one.
    name: String,
    who: Who,
    is_on: bool,
}

impl Who {
    fn is(&self, other: &Self) -> bool {
        let same_project = match (&self.item, &other.item) {
            (Some(one), Some(other)) => one.site == other.site && one.project == other.project,
            _ => false,
        };
        same_project || !self.id.is_empty() && self.id == other.id
    }

    fn named(&self) -> Named {
        Named {
            name: self.name.clone(),
            version: self.version.clone(),
        }
    }

    fn is_newer_than(&self, other: &Self) -> bool {
        // A version nobody knows is no reason to keep it.
        !self.version.is_empty()
            && !other.version.is_empty()
            && compare(&self.version, &other.version).is_gt()
    }
}

/// Which of `all` is the same mod: one by the same name, or one that calls
/// itself the same, before one of the same project, which may have several.
fn place_of<'f>(one: &File, all: impl Iterator<Item = &'f File> + Clone) -> Option<usize> {
    let by_id = |other: &File| !one.who.id.is_empty() && other.who.id == one.who.id;
    all.clone()
        .position(|other| other.name == one.name)
        .or_else(|| all.clone().position(by_id))
        .or_else(|| all.clone().position(|other| other.who.is(&one.who)))
}

fn on_again(name: String, on_disk: String, plan: &mut Plan) {
    plan.takes.insert(on_disk.clone());
    plan.lays.insert(name, Lay::Copy(on_disk));
}

/// `sodium-fabric-0.6.jar` for lack of anything better.
fn file_name(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let file = file.strip_suffix(OFF).unwrap_or(file);
    file.rsplit_once('.')
        .map_or(file, |(name, _)| name)
        .to_owned()
}

/// Mods in the folder that the pack did not bring, by their names without the
/// mark of a switched-off one, and by what they are called on the disk.
pub(super) fn my_mods(game: &Path, base: &Base, ours: Option<&str>) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for on_disk in files::all_in(&game.join("mods")) {
        let on_disk = format!("mods/{on_disk}");
        let name = on_disk.strip_suffix(OFF).unwrap_or(&on_disk).to_owned();
        let is_ours = ours.is_some_and(|ours| name == format!("mods/{ours}"));
        if !is_mod(&name) || is_ours {
            continue;
        }
        // The pack's own is his too, once he put another file in its place.
        let is_the_packs = base.pieces.contains_key(&name)
            && base.state(game, &name).now == Now::AsItWas
            && whereabouts(game, &name).is_some_and(|(path, _)| path == game.join(&on_disk));
        if !is_the_packs {
            all.push((name, on_disk));
        }
    }
    all
}

impl Maker<'_> {
    pub(super) fn make(mut self) -> Result<Plan, Error> {
        let mut plan = Plan {
            takes: BTreeSet::new(),
            lays: BTreeMap::new(),
            folders: Vec::new(),
            base: self
                .base
                .of_version(self.pack.archive.clone(), self.pack.pieces.clone()),
            preview: Preview {
                from: self.instance.source.clone(),
                to: self.pack.source.clone(),
                was: self.instance.version(),
                will: self.pack.version.clone(),
                adds: Vec::new(),
                drops: Vec::new(),
                updates: Vec::new(),
                mods: (0, 0),
                mine: Vec::new(),
                off: Vec::new(),
                settings: Vec::new(),
                others: 0,
                files: 0,
                bytes: 0,
                worlds: self.worlds(),
            },
        };
        let ours = self.instance.mangchi.as_ref();
        let ours = ours.map(|name| format!("mods/{name}"));
        let states = self.states();
        self.mods(&states, &mut plan);
        self.others(&states, &mut plan)?;
        // What comes under a name goes from under it first, on or off.
        for name in plan.lays.keys() {
            let plain = name.strip_suffix(OFF).unwrap_or(name);
            for name in [plain.to_owned(), format!("{plain}{OFF}")] {
                if self.game.join(&name).is_file() {
                    plan.takes.insert(name);
                }
            }
        }
        let (lays, takes) = (&plan.lays, &plan.takes);
        plan.base.held_back.retain(|name, _| {
            let off = format!("{name}{OFF}");
            lays.contains_key(&off) || !takes.contains(&off) && self.game.join(off).is_file()
        });
        let is_one = |name: &&String| is_mod(name) && Some(*name) != ours.as_ref();
        let there = files::all_in(&self.game.join("mods")).into_iter();
        let there = there.map(|name| format!("mods/{name}"));
        let there = there.filter(|name| is_one(&name)).count();
        let go = plan.takes.iter().filter(is_one).count();
        let come = plan.lays.keys().filter(is_one).count();
        plan.preview.mods = (there, there - go + come);
        let preview = &mut plan.preview;
        preview.adds.sort_by_key(|one| one.name.to_lowercase());
        preview.drops.sort_by_key(|one| one.name.to_lowercase());
        preview.updates.sort_by_key(|one| one.name.to_lowercase());
        preview.mine.sort_by_key(|one| one.name.to_lowercase());
        preview.off.sort_by_key(|one| one.name.to_lowercase());
        Ok(plan)
    }

    /// Those the game was in since the version there is came. How new the files
    /// are does not say that: a world may have been brought here since.
    fn worlds(&self) -> Vec<Opened> {
        let all = crate::worlds::names(self.game).into_iter().map(|folder| {
            let (name, last_played) = crate::worlds::about(&self.game.join(SAVES).join(&folder));
            Opened {
                name: name.unwrap_or_else(|| folder.clone()),
                last_played,
                backed_up: self.backups.get(&folder).copied(),
                folder,
            }
        });
        // Some that packs bring do not say when they were played.
        let is_as_it_came = |world: &Opened| {
            let level = format!("{SAVES}/{}/level.dat", world.folder);
            self.base.state(self.game, &level).now == Now::AsItWas
        };
        all.filter(|world| world.last_played > self.since && !is_as_it_came(world))
            .collect()
    }

    fn states(&self) -> HashMap<String, State> {
        let names: Vec<&String> = self.base.pieces.keys().collect();
        names
            .into_par_iter()
            .map(|name| (name.clone(), self.base.state(self.game, name)))
            .collect()
    }

    fn is_same(&self, name: &str) -> bool {
        let (old, new) = (self.base.pieces.get(name), self.pack.pieces.get(name));
        old.map(|piece| &piece.sha1) == new.map(|piece| &piece.sha1)
    }

    /// Who the mod is that a pack has as `piece`, to the coming version's
    /// loader.
    fn who(&self, stock: &mut Stock<'_>, name: &str, piece: &Piece) -> Who {
        let known = self.knowledge.files.get(&piece.sha1);
        let info = stock.info(piece, &self.pack.version);
        let item = piece
            .item
            .clone()
            .or_else(|| known.map(|known| known.item.clone()));
        self.called(name, item, known.map(|known| known.version.as_str()), info)
    }

    fn called(
        &self,
        file: &str,
        item: Option<Item>,
        version: Option<&str>,
        info: Option<ModInfo>,
    ) -> Who {
        let info = info.filter(|info| !info.id.is_empty());
        let title = item
            .as_ref()
            .and_then(|item| self.knowledge.names.get(&item.project));
        let own = info.as_ref().filter(|info| !info.name.is_empty());
        let own_version = info.as_ref().map(|info| info.version.clone());
        Who {
            id: info
                .as_ref()
                .map(|info| info.id.clone())
                .unwrap_or_default(),
            name: own
                .map(|info| info.name.clone())
                .or(title.cloned())
                .unwrap_or_else(|| file_name(file)),
            version: own_version
                .filter(|version| !version.is_empty())
                .or(version.map(str::to_owned))
                .unwrap_or_default(),
            item,
            info,
        }
    }

    fn mine(&self) -> Vec<(File, String)> {
        let ours = self.instance.mangchi.as_deref();
        my_mods(self.game, self.base, ours)
            .into_par_iter()
            .map(|(name, on_disk)| {
                let path = self.game.join(&on_disk);
                let known = sha1_of(&path)
                    .ok()
                    .and_then(|sha1| self.knowledge.files.get(&sha1));
                let item = self
                    .base
                    .added
                    .get(&name)
                    .and_then(|piece| piece.item.clone())
                    .or_else(|| known.map(|known| known.item.clone()));
                let version = known.map(|known| known.version.as_str());
                let info = ModInfo::read(&path, &self.pack.version);
                let who = self.called(&name, item, version, info);
                let is_on = on_disk == name;
                (File { name, who, is_on }, on_disk)
            })
            .collect()
    }

    /// The mods of a version. Those that are the same in both and in their
    /// place are not looked into unless `all` are wanted.
    fn mods_of(
        &self,
        pieces: &Pieces,
        stock: &Stock<'_>,
        states: &HashMap<String, State>,
        all: bool,
    ) -> Vec<File> {
        let is_settled = |name: &String| {
            let state = states.get(name);
            self.is_same(name)
                && state.is_some_and(|state| state.now == Now::AsItWas && state.is_on)
        };
        let mods: Vec<_> = pieces
            .iter()
            .filter(|(name, _)| is_mod(name) && (all || !is_settled(name)))
            .collect();
        mods.into_par_iter()
            .map_with(stock.clone(), |stock, (name, piece)| File {
                name: name.clone(),
                who: self.who(stock, name, piece),
                is_on: !piece.is_off,
            })
            .collect()
    }

    fn mods(&mut self, states: &HashMap<String, State>, plan: &mut Plan) {
        let mut mine = self.mine();
        // What he added may be what the pack has had all along, and what he
        // deleted he may have put there in another version.
        let all = !mine.is_empty();
        let mut old = self.mods_of(&self.base.pieces, &self.old, states, all);
        let new = self.mods_of(&self.pack.pieces, &self.new, states, all);
        for new in new {
            let old = place_of(&new, old.iter()).map(|place| old.swap_remove(place));
            let files = || mine.iter().map(|(own, _)| own);
            // He may have one that only calls itself as the old one does.
            let own = place_of(&new, files())
                .or_else(|| old.as_ref().and_then(|old| place_of(old, files())));
            let own = own.map(|place| mine.swap_remove(place));
            self.one_mod(states, old, new, own, plan);
        }
        // What the other version no longer has.
        for old in old {
            let state = states[&old.name];
            let own = mine.iter().position(|(own, _)| own.who.is(&old.who));
            if let Some((_, on_disk)) = own.map(|place| mine.swap_remove(place)) {
                plan.takes.insert(on_disk);
            } else if state.now == Now::Gone {
                continue;
            }
            self.take(&old.name, plan);
            plan.preview.drops.push(old.who.named());
        }
        let on: Vec<Who> = mine
            .iter()
            .filter(|(own, _)| own.is_on)
            .map(|(own, _)| own.who.clone())
            .collect();
        for (own, on_disk) in mine {
            // He may have put another one in the place of one moru switched off.
            let is_replaced = !own.is_on && on.iter().any(|other| other.is(&own.who));
            self.own_mod(own, on_disk, is_replaced, plan);
        }
    }

    /// The version a mod of his was on in when moru switched it off.
    fn held_back(&self, own: &File) -> Option<&Version> {
        // Unless another file has its name by now.
        let is_off = !own.is_on && !self.game.join(&own.name).is_file();
        self.base.held_back.get(&own.name).filter(|_| is_off)
    }

    fn take(&self, name: &str, plan: &mut Plan) {
        for name in [name.to_owned(), format!("{name}{OFF}")] {
            if self.game.join(&name).is_file() {
                plan.takes.insert(name);
            }
        }
    }

    /// A mod the other version has. `old` is the same one in the version
    /// there is, and `own` what the person put there himself.
    fn one_mod(
        &self,
        states: &HashMap<String, State>,
        old: Option<File>,
        new: File,
        own: Option<(File, String)>,
        plan: &mut Plan,
    ) {
        let state = old.as_ref().map(|old| states[&old.name]);
        let is_untouched = own.is_none()
            && old.as_ref().is_some_and(|old| old.name == new.name)
            && self.is_same(&new.name);
        if let (Some(state), true) = (state, is_untouched) {
            if !state.is_on && !self.base.pieces[&new.name].is_off {
                plan.preview.off.push(new.who.named());
            }
            return;
        }
        // As he had it; one the pack leaves to him he may have switched on.
        let had_none = own.is_none();
        let mut is_on = match (&old, state) {
            (Some(old), Some(state)) if state.now != Now::Gone => {
                if old.is_on || state.is_on {
                    state.is_on
                } else {
                    new.is_on
                }
            }
            _ => new.is_on,
        };
        if let Some((own, on_disk)) = own {
            let version = new.who.version.clone();
            let held_back = self.held_back(&own);
            let runs = held_back.is_none() || self.runs_then(&own.who, &on_disk, held_back);
            let is_wanted = own.is_on || held_back.is_some();
            if own.who.is_newer_than(&new.who) && runs {
                // His stays, and the pack's comes switched off or not at all.
                if let Some(old) = &old {
                    self.take(&old.name, plan);
                    plan.takes.remove(&on_disk);
                }
                let fate = if held_back.is_some() {
                    on_again(own.name, on_disk, plan);
                    Fate::OnAgain
                } else {
                    Fate::Newer { than: version }
                };
                plan.preview.mine.push(Mine {
                    name: own.who.name,
                    version: own.who.version,
                    fate,
                });
                return;
            }
            is_on = is_wanted;
            plan.takes.insert(on_disk);
            plan.base.added.remove(&own.name);
            plan.preview.mine.push(Mine {
                name: own.who.name,
                version: own.who.version,
                fate: Fate::InThePack,
            });
        } else if state.is_some_and(|state| state.now == Now::Gone) {
            // Deleted by him.
            plan.preview.off.push(new.who.named());
            return;
        }
        match &old {
            Some(old) => {
                self.take(&old.name, plan);
                if !is_on && old.is_on {
                    plan.preview.off.push(new.who.named());
                }
                let (was, will) = (&self.base.pieces[&old.name], &self.pack.pieces[&new.name]);
                if was.sha1 != will.sha1 {
                    plan.preview.updates.push(Update {
                        name: new.who.name.clone(),
                        from: old.who.version.clone(),
                        to: new.who.version.clone(),
                    });
                }
            }
            None if had_none => plan.preview.adds.push(new.who.named()),
            None => {}
        }
        let piece = self.pack.pieces[&new.name].clone();
        let name = if is_on {
            new.name
        } else {
            format!("{}{OFF}", new.name)
        };
        plan.lays.insert(name, Lay::Piece(piece));
    }

    /// A mod of the person's that the pack has nothing to do with.
    fn own_mod(&self, own: File, on_disk: String, is_replaced: bool, plan: &mut Plan) {
        let held_back = self.held_back(&own).filter(|_| !is_replaced);
        let File { name, who, is_on } = own;
        let mut fate = Fate::Stays;
        let version = who.version.clone();
        if !is_on && held_back.is_none() {
            // He doesn't want it.
        } else if self.runs_then(&who, &on_disk, held_back) {
            if !is_on {
                on_again(name, on_disk, plan);
                fate = Fate::OnAgain;
            }
        } else {
            let release = sha1_of(&self.game.join(&on_disk))
                .ok()
                .and_then(|sha1| self.knowledge.others.get(&sha1)?.clone());
            let coming =
                release.and_then(|release| Some((release.name, release.item, release.file?)));
            if let Some((version, item, file)) = coming {
                plan.takes.insert(on_disk);
                plan.base.added.remove(&name);
                let piece = Piece {
                    sha1: file.sha1,
                    sha512: file.sha512,
                    size: file.size,
                    urls: file.url.into_iter().collect(),
                    item: Some(item),
                    ..Piece::default()
                };
                let name = format!("mods/{}", file.name);
                plan.base.added.insert(name.clone(), piece.clone());
                plan.lays.insert(name, Lay::Piece(piece));
                fate = Fate::Updated { to: version };
            } else if is_on {
                plan.takes.insert(on_disk.clone());
                plan.lays.insert(format!("{name}{OFF}"), Lay::Copy(on_disk));
                plan.base.held_back.insert(name, self.instance.version());
                fate = Fate::Off;
            }
        }
        plan.preview.mine.push(Mine {
            name: who.name,
            version,
            fate,
        });
    }

    /// Whether a mod of his runs in the other version of the game. It does in
    /// the one it is on in, or was before it was `held_back`.
    fn runs_then(&self, who: &Who, on_disk: &str, held_back: Option<&Version>) -> bool {
        let will = &self.pack.version;
        let is_alike = held_back.map_or_else(
            || self.instance.version().is_like(will),
            |ran_in| ran_in.is_like(will),
        );
        if is_alike {
            return true;
        }
        let kind = will.loader.as_ref().map(|loader| loader.kind);
        let known = sha1_of(&self.game.join(on_disk))
            .ok()
            .and_then(|sha1| self.knowledge.files.get(&sha1));
        if let Some(known) = known {
            return known.runs_in(&will.game, kind);
        }
        // Nobody knows it but itself.
        let Some(info) = &who.info else {
            return false;
        };
        let loaders =
            kind.map_or_else(Vec::new, |kind| crate::catalog::runs_with(kind, &will.game));
        info.loaders.iter().any(|kind| loaders.contains(kind))
            && info.fits_game(&will.game).unwrap_or(false)
    }

    fn others(&mut self, states: &HashMap<String, State>, plan: &mut Plan) -> Result<(), Error> {
        let renamed = self.renamed();
        for (name, piece) in &self.pack.pieces {
            if is_mod(name) {
                continue;
            }
            let state = states.get(name);
            if name == options::FILE || name == SERVERS {
                self.persons_own(name, piece, &renamed, plan)?;
            } else if is_played(name) {
                // A world that comes with the pack: only for who has none.
                let whole = name.strip_prefix(&format!("{SAVES}/"));
                let whole = whole.and_then(|rest| rest.split_once('/'));
                let there = whole.map_or(name.clone(), |(world, _)| format!("{SAVES}/{world}"));
                if !self.game.join(there).exists() {
                    self.come(name, piece, plan);
                }
            } else if self.is_same(name) {
                // Whatever he did with it is still right.
            } else {
                match state.map(|state| state.now) {
                    None => self.over_unknown(name, piece, plan)?,
                    Some(Now::AsItWas) => {
                        let is_on = states[name].is_on || self.base.pieces[name].is_off;
                        self.come_as(name, piece, is_on, plan);
                    }
                    Some(Now::Gone) => {
                        // He threw a picture pack away, but a setting is made
                        // anew by its mod.
                        if !CHOSEN.iter().any(|folder| name.starts_with(folder)) {
                            self.come(name, piece, plan);
                        }
                    }
                    Some(Now::Changed) => self.over_changed(name, piece, plan)?,
                }
            }
        }
        for (name, piece) in &self.base.pieces {
            if is_mod(name)
                || self.pack.pieces.contains_key(name)
                || is_played(name)
                || name == options::FILE
            {
                continue;
            }
            match states[name].now {
                Now::Gone => {}
                Now::AsItWas => self.go(name, plan),
                Now::Changed => {
                    let mine = files::read(&self.on_disk(name))?;
                    let was = self.old.read(piece);
                    if was.is_some_and(|was| settings::is_untouched(name, &was, &mine)) {
                        self.go(name, plan);
                    }
                }
            }
        }
        for name in NAMES_SHADER {
            self.rename_chosen(name, &renamed, plan)?;
        }
        Ok(())
    }

    fn on_disk(&self, name: &str) -> std::path::PathBuf {
        whereabouts(self.game, name).map_or_else(|| self.game.join(name), |(path, _)| path)
    }

    fn go(&self, name: &str, plan: &mut Plan) {
        plan.preview.others += 1;
        self.take(name, plan);
    }

    fn come(&self, name: &str, piece: &Piece, plan: &mut Plan) {
        self.come_as(name, piece, !piece.is_off, plan);
    }

    fn come_as(&self, name: &str, piece: &Piece, is_on: bool, plan: &mut Plan) {
        plan.preview.others += 1;
        let name = if is_on {
            name.to_owned()
        } else {
            format!("{name}{OFF}")
        };
        plan.lays.insert(name, Lay::Piece(piece.clone()));
    }

    /// The new version has a file where there is one the old version did not
    /// have: a mod wrote it, or the person.
    fn over_unknown(&mut self, name: &str, piece: &Piece, plan: &mut Plan) -> Result<(), Error> {
        let path = self.game.join(name);
        if !path.is_file() {
            self.come(name, piece, plan);
            return Ok(());
        }
        let mine = files::read(&path)?;
        let Some(new) = self.new.read(piece) else {
            // Not here yet: what comes of it is seen when it is.
            self.come(name, piece, plan);
            return Ok(());
        };
        if mine == new {
            return Ok(());
        }
        let (bytes, different) = settings::overlay(name, &mine, &new).unwrap_or((new, 1));
        plan.preview.others += 1;
        plan.lays.insert(name.to_owned(), Lay::Bytes(bytes));
        if different > 0 {
            self.keep_beside(name, plan);
        }
        Ok(())
    }

    fn keep_beside(&self, name: &str, plan: &mut Plan) {
        let beside = format!("{name}{MINE}");
        plan.lays.insert(beside.clone(), Lay::Copy(name.to_owned()));
        plan.preview.settings.push(Setting {
            path: name.to_owned(),
            kept: 0,
            new: 0,
            beside: Some(beside),
        });
    }

    /// The person changed it, and the new version changes it too.
    fn over_changed(&mut self, name: &str, piece: &Piece, plan: &mut Plan) -> Result<(), Error> {
        let on_disk = self.on_disk(name);
        let mine = files::read(&on_disk)?;
        let Some(new) = self.new.read(piece) else {
            self.come(name, piece, plan);
            return Ok(());
        };
        if mine == new {
            return Ok(());
        }
        let was = self.old.read(&self.base.pieces[name]);
        let merged = was.and_then(|was| settings::merge(name, &was, &mine, &new));
        let Some(merged) = merged else {
            self.come(name, piece, plan);
            // One that is switched off is beside already.
            if on_disk == self.game.join(name) {
                self.keep_beside(name, plan);
            }
            return Ok(());
        };
        if merged.mine > 0 {
            plan.preview.settings.push(Setting {
                path: name.to_owned(),
                kept: merged.mine,
                new: merged.theirs,
                beside: None,
            });
        }
        if merged.theirs > 0 {
            plan.preview.others += 1;
            plan.lays.insert(name.to_owned(), Lay::Bytes(merged.bytes));
        }
        Ok(())
    }

    /// Keys, language and servers: the pack only adds to them.
    fn persons_own(
        &mut self,
        name: &str,
        piece: &Piece,
        renamed: &BTreeMap<String, Option<String>>,
        plan: &mut Plan,
    ) -> Result<(), Error> {
        let path = self.game.join(name);
        let new = self.new.read(piece);
        if !path.is_file() {
            let is_options = name == options::FILE;
            match (new, &self.instance.language) {
                (Some(new), Some(language)) if is_options => {
                    let text = String::from_utf8_lossy(&new);
                    let text = options::in_language(&text, language, &self.pack.version.game);
                    plan.lays
                        .insert(name.to_owned(), Lay::Bytes(text.into_bytes()));
                }
                _ => self.come(name, piece, plan),
            }
            return Ok(());
        }
        let Some(new) = new else {
            return Ok(());
        };
        let mine = files::read(&path)?;
        let was = self.base.pieces.get(name);
        let was = was
            .and_then(|piece| self.old.read(piece))
            .unwrap_or_default();
        let changed = if name == SERVERS {
            // One that cannot be read stays as it is.
            options::add_servers(&was, &mine, &new).unwrap_or(None)
        } else {
            let [was, mine, new] = [&was, &mine, &new].map(|bytes| String::from_utf8_lossy(bytes));
            let text = options::add_new(&was, &mine, &new, renamed);
            (text != mine).then(|| text.into_bytes())
        };
        if let Some(bytes) = changed {
            plan.lays.insert(name.to_owned(), Lay::Bytes(bytes));
        }
        Ok(())
    }

    /// Resource packs and shaders that are called something else in the other
    /// version, or are gone, without their folders.
    fn renamed(&self) -> BTreeMap<String, Option<String>> {
        let of = |pieces: &Pieces, folder: &str| -> Vec<(String, Option<Item>)> {
            let all = pieces.iter().filter_map(|(name, piece)| {
                let name = name.strip_prefix(folder)?;
                (!name.contains('/')).then(|| (name.to_owned(), piece.item.clone()))
            });
            all.collect()
        };
        let mut renamed = BTreeMap::new();
        for folder in CHOSEN {
            let new = of(&self.pack.pieces, folder);
            for (name, item) in of(&self.base.pieces, folder) {
                if new.iter().any(|(new, _)| *new == name) {
                    continue;
                }
                let project = item.map(|item| (item.site, item.project));
                let same = new.iter().find(|(other, item)| {
                    let other_project = item.as_ref().map(|item| (item.site, item.project.clone()));
                    project.is_some() && project == other_project || stem(other) == stem(&name)
                });
                renamed.insert(name, same.map(|(new, _)| new.clone()));
            }
        }
        renamed
    }

    /// The shader he chose may be called something else now.
    fn rename_chosen(
        &self,
        name: &str,
        renamed: &BTreeMap<String, Option<String>>,
        plan: &mut Plan,
    ) -> Result<(), Error> {
        let path = self.game.join(name);
        let text = match plan.lays.get(name) {
            Some(Lay::Bytes(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
            Some(_) => return Ok(()),
            None if path.is_file() => {
                let bytes = fs::read(&path).map_err(|error| Error::file(&path, error))?;
                String::from_utf8_lossy(&bytes).into_owned()
            }
            None => return Ok(()),
        };
        let mut changed = text.clone();
        for (old, new) in renamed {
            if let Some(new) = new {
                changed =
                    changed.replace(&format!("shaderPack={old}"), &format!("shaderPack={new}"));
            }
        }
        if changed != text {
            plan.lays
                .insert(name.to_owned(), Lay::Bytes(changed.into_bytes()));
        }
        Ok(())
    }
}
