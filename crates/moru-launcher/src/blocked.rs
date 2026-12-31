//! Files that CurseForge hasn't given us. Modrinth may have the very same;
//! else moru finds them on this computer, lets the CurseForge app get them, or
//! waits while the person gets them from their pages.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

use crate::catalog::Blocked;
use crate::download::{Checksum, Fetch, is_right, worker};
use crate::elsewhere::{Other, Theirs, app_folders};
use crate::error::Error;
use crate::files;
use crate::pack::{Item, sha1_of, sums};
use crate::places::downloads_folder;
use crate::progress::{Amount, Lot, Stage, Together};
use crate::sites::Site;
use crate::store::Store;
use crate::{CancellationToken, Launcher};

/// How often a folder is looked at that somebody else fills.
const LOOK: Duration = Duration::from_millis(500);
/// How often that is what the other launcher says it is before it is
/// believed to be through.
const CALM: u32 = 4;
/// Where launchers keep what sites have files of.
const FOLDERS: [&str; 4] = ["mods", "resourcepacks", "shaderpacks", "datapacks"];

impl Blocked {
    /// Whether `copy` is this file, by what it adds up to. Of one that nobody
    /// says that of, its name on this computer has to do.
    fn is(&self, copy: &Path, sha1: &str, called: &Path) -> bool {
        match self.other.as_deref() {
            None => self.sha1 == sha1,
            Some("") => called.file_name().is_some_and(|name| *name == *self.name),
            Some(other) => {
                let sum = Checksum::parse(other);
                sum.is_some_and(|sum| is_right(copy, None, &[sum]))
            }
        }
    }

    fn amount(&self) -> Amount {
        Amount {
            count: u32::from(self.is_mod),
            bytes: self.bytes,
        }
    }
}

/// What is still to be found, by its size: that much is known of a file
/// without reading it.
struct Wanted(HashMap<u64, Vec<Blocked>>);

impl Wanted {
    fn new(blocked: Vec<Blocked>) -> Self {
        let mut wanted: HashMap<u64, Vec<Blocked>> = HashMap::new();
        for file in blocked {
            wanted.entry(file.bytes).or_default().push(file);
        }
        Self(wanted)
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Those that are in the store by now, by their checksums.
    fn kept(&self, store: &Store) -> Vec<String> {
        let all = self.0.values().flatten();
        let kept = all.filter(|file| store.file(&file.sha1).is_file());
        kept.map(|file| file.sha1.clone()).collect()
    }

    /// Takes the file at `path` into the store if it is one of them. The
    /// person's own stays where it is.
    fn take(&self, path: &Path, store: &Store) -> Option<String> {
        let size = path.metadata().ok().filter(|found| found.is_file())?.len();
        let all = self.0.get(&size)?;
        // Of the copy, since whoever writes the first may not be through.
        let kept = store.file(&all[0].sha1);
        let part = files::part(&kept);
        let sha1 = files::copy(path, &part).and_then(|()| sha1_of(&part));
        let found = sha1.ok().and_then(|sha1| {
            let found = all.iter().find(|file| file.is(&part, &sha1, path))?;
            Some(found.sha1.clone())
        });
        let is_kept = found.as_ref().is_some_and(|sha1| {
            let kept = store.file(sha1);
            kept.parent()
                .is_some_and(|folder| fs::create_dir_all(folder).is_ok())
                && files::rename(&part, &kept).is_ok()
        });
        let _ = fs::remove_file(&part);
        found.filter(|_| is_kept)
    }

    fn cross_out(&mut self, found: &[String]) -> Vec<Blocked> {
        let mut out = Vec::new();
        for all in self.0.values_mut() {
            out.extend(all.extract_if(.., |file| found.contains(&file.sha1)));
        }
        self.0.retain(|_, all| !all.is_empty());
        out
    }
}

/// The files in `folder`, not in what is below it.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

/// A file the person gets himself, and whether it is here by now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByHand {
    pub file: Blocked,
    pub is_here: bool,
}

/// Where files may turn up that the person gets.
struct Places {
    /// What other launchers have already. It is looked through once.
    before: Vec<PathBuf>,
    /// Where a browser puts what it downloads.
    downloads: Option<PathBuf>,
    /// Where the CurseForge app has its packs. Only what it has written into
    /// since then is looked at.
    app: Vec<PathBuf>,
    since: SystemTime,
}

impl Places {
    fn now(&self) -> Vec<PathBuf> {
        let packs = self.app.iter().flat_map(|folder| files_in(folder));
        let folders = packs.flat_map(|pack| FOLDERS.map(|name| pack.join(name)));
        let is_new = |folder: &PathBuf| {
            let written = folder.metadata().and_then(|about| about.modified());
            written.is_ok_and(|written| written >= self.since)
        };
        let new = folders.filter(is_new);
        new.chain(self.downloads.clone()).collect()
    }
}

/// What was looked at and is another file is not read over and over.
type Seen = HashSet<(PathBuf, u64, Option<SystemTime>)>;

/// Takes what is wanted of all that lies in `folders`.
fn look(wanted: &Wanted, folders: &[PathBuf], seen: &mut Seen, store: &Store) -> Vec<String> {
    let files = folders.par_iter().flat_map(|folder| files_in(folder));
    let as_long = files.filter_map(|path| {
        let about = path.metadata().ok()?;
        let is_as_long = about.is_file() && wanted.0.contains_key(&about.len());
        is_as_long.then(|| (path, about.len(), about.modified().ok()))
    });
    let mut new: Vec<_> = as_long.collect();
    new.retain(|file| seen.insert(file.clone()));
    let taken = new.par_iter();
    taken
        .filter_map(|(path, ..)| wanted.take(path, store))
        .collect()
}

impl Launcher {
    /// Gets files that CurseForge hasn't given us from whoever has them, the
    /// person last. They were part of a batch that is over.
    pub(crate) async fn get_elsewhere(
        &self,
        lacking: Vec<Blocked>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let rest = self.get_from_modrinth(lacking, together, cancel).await?;
        self.get_by_hand(rest, together, cancel).await
    }

    /// Those of them that Modrinth has: it says itself that they may be
    /// downloaded from there. The others are told.
    pub(crate) async fn get_from_modrinth(
        &self,
        lacking: Vec<Blocked>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Blocked>, Error> {
        if lacking.is_empty() {
            return Ok(lacking);
        }
        together.lacks(Lot::Mods, amount(lacking.iter()));
        let known = lacking.iter().filter(|file| file.other.is_none());
        let sha1s: Vec<String> = known.map(|file| file.sha1.clone()).collect();
        let known = match self.known(&sha1s, cancel).await {
            Ok(known) => known,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            // Then the person has a little more to do.
            Err(_) => return Ok(lacking),
        };
        let its = lacking.iter().filter_map(|file| {
            let url = known.get(&file.sha1)?.url.clone()?;
            Some((file, url))
        });
        let its: Vec<(&Blocked, String)> = its.collect();
        let fetches = its.iter().map(|(file, url)| {
            Ok(Fetch {
                urls: vec![url.clone()],
                path: self.store().file(&file.sha1),
                size: Some(file.bytes),
                checksums: sums(&file.name, &file.sha1, &None, &file.other)?,
                packed: None,
                executable: false,
                called: Some(file.name.as_str().into()),
                is_counted: file.is_mod,
                is_listed: false,
            })
        });
        let fetches = fetches.collect::<Result<Vec<_>, Error>>()?;
        let all = amount(its.iter().map(|(file, _)| *file));
        let heard = together.batch(Lot::Mods, all);
        let downloads = &self.0.downloads;
        let got = downloads.get_most(fetches, &|_| true, &heard, cancel);
        let (_, refused) = got.await?;
        let is_refused = |file: &Blocked| {
            let path = self.store().file(&file.sha1);
            refused.iter().any(|refused| refused.path == path)
        };
        let its: HashSet<&str> = its.iter().map(|(file, _)| &*file.sha1).collect();
        let back = lacking.iter().filter(|file| is_refused(file));
        together.lacks(Lot::Mods, amount(back));
        let is_here = |file: &Blocked| its.contains(&*file.sha1) && !is_refused(file);
        let rest = lacking.iter().filter(|file| !is_here(file));
        Ok(rest.cloned().collect())
    }

    /// Waits until all files of a pack are here that nobody else gives us.
    /// They are taken from wherever they turn up: other launchers' packs, the
    /// folder a browser puts them into, what the CurseForge app gets
    /// meanwhile, and what the person gives moru ([`Launcher::take_by_hand`]).
    /// Those that nobody here has are told, and told again as each arrives.
    pub(crate) async fn get_by_hand(
        &self,
        blocked: Vec<Blocked>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        if blocked.is_empty() {
            return Ok(());
        }
        let since = SystemTime::now();
        let theirs = self.elsewhere(&[]).await?.packs;
        let games = theirs.iter().map(|pack| &pack.place.game);
        let before = games.flat_map(|game| FOLDERS.map(|name| game.join(name)));
        let places = Places {
            before: before.collect(),
            downloads: downloads_folder(),
            app: app_folders(&[]),
            since,
        };
        self.wait_in(places, blocked, together, cancel).await
    }

    async fn wait_in(
        &self,
        places: Places,
        blocked: Vec<Blocked>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let mut told: Vec<ByHand> = Vec::new();
        let mut state = (Wanted::new(blocked.clone()), Seen::new(), places);
        let mut found;
        loop {
            let store = self.0.store.clone();
            (state, found) = worker(move || {
                let (wanted, mut seen, mut places) = state;
                let mut folders = std::mem::take(&mut places.before);
                folders.extend(places.now());
                let mut found = wanted.kept(&store);
                found.extend(look(&wanted, &folders, &mut seen, &store));
                ((wanted, seen, places), found)
            })
            .await;
            let came = state.0.cross_out(&found);
            for file in &came {
                together.turned_up(Lot::Mods, file.amount());
            }
            let is_first = told.is_empty();
            if is_first {
                let left = blocked.iter().filter(|file| !came.contains(file));
                told.extend(left.map(|file| ByHand {
                    file: file.clone(),
                    is_here: false,
                }));
            }
            for one in &mut told {
                one.is_here |= came.contains(&one.file);
            }
            if !told.is_empty() && (is_first || !came.is_empty()) {
                together.tell(Stage::ByHand(told.as_slice().into()));
            }
            if state.0.is_empty() {
                return Ok(());
            }
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(Error::Cancelled),
                () = tokio::time::sleep(LOOK) => {}
            }
        }
    }

    /// Takes those of `paths` that are among the `wanted` ones, and says how
    /// many that were. The person's own stay where they are.
    pub async fn take_by_hand(
        &self,
        wanted: Vec<Blocked>,
        paths: Vec<PathBuf>,
    ) -> Result<usize, Error> {
        let _hold = self.0.store.hold()?;
        let (wanted, store) = (Wanted::new(wanted), self.0.store.clone());
        let take = move || {
            paths
                .iter()
                .filter_map(|path| wanted.take(path, &store))
                .count()
        };
        Ok(worker(take).await)
    }

    /// Waits until the CurseForge app has installed a pack that it was asked
    /// for with [`Item::app_link`], and tells how many of its files are there.
    /// `also` are folders the person chose for it.
    pub async fn wait_for_app(
        &self,
        of: &Item,
        also: &[PathBuf],
        tell: &(dyn Fn(usize, usize) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Theirs, Error> {
        let (mut last, mut calm) = (None, 0);
        let since = SystemTime::now();
        loop {
            let all = self.elsewhere(also).await?.packs.into_iter();
            let mut all = all.filter(|theirs| is_it(theirs, of));
            let theirs = all.next();
            if theirs.is_none() {
                let folders = app_folders(also);
                let at_work = worker(move || at_work(&folders, since)).await;
                at_work.inspect(|(done, count)| tell(*done, *count));
            }
            if let Some(theirs) = theirs {
                let looked = theirs.clone();
                let (done, count) = worker(move || {
                    let game = &looked.place.game;
                    let is_there = |(name, piece): (&String, &crate::pack::Piece)| {
                        let found = crate::base::whereabouts(game, name);
                        let size = found.and_then(|(path, _)| Some(path.metadata().ok()?.len()));
                        size == Some(piece.size)
                    };
                    let pieces = looked.pieces.iter();
                    (
                        pieces.filter(|piece| is_there(*piece)).count(),
                        looked.pieces.len(),
                    )
                })
                .await;
                tell(done, count);
                // It writes its list while it is still at work.
                let now = Some((done, count, theirs.version.clone()));
                calm = if count > 0 && done == count && last == now {
                    calm + 1
                } else {
                    0
                };
                last = now;
                if calm >= CALM {
                    return Ok(theirs);
                }
            }
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(Error::Cancelled),
                () = tokio::time::sleep(LOOK) => {}
            }
        }
    }
}

fn amount<'b>(files: impl Iterator<Item = &'b Blocked>) -> Amount {
    files.fold(Amount::default(), |all, file| all + file.amount())
}

/// How far the app is with the pack it is at now, which has no name for others
/// yet: its own list comes first and says how many files there will be, and
/// the app's record last.
fn at_work(folders: &[PathBuf], since: SystemTime) -> Option<(usize, usize)> {
    let packs = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok());
    let packs = packs.flatten().flatten().map(|entry| entry.path());
    let new = packs.filter_map(|pack| {
        let list = pack.join("manifest.json");
        let written = list.metadata().ok()?.modified().ok()?;
        let is_new = written >= since && !pack.join("minecraftinstance.json").exists();
        is_new.then_some((written, pack, list))
    });
    let (_, pack, list) = new.max_by_key(|(written, ..)| *written)?;
    let list: serde_json::Value = files::read_json(&list).ok()?;
    let done = FOLDERS.map(|name| files_in(&pack.join(name)).len());
    let count = list["files"].as_array()?.len();
    Some((done.into_iter().sum::<usize>().min(count), count))
}

/// Whether the CurseForge app is on this computer, which is what opens
/// [`Item::app_link`].
pub fn has_curseforge_app() -> bool {
    #[cfg(windows)]
    {
        let command = windows_registry::CLASSES_ROOT
            .open(r"curseforge\shell\open\command")
            .and_then(|key| key.get_string(""));
        // The key can still be there when the app is not.
        command.is_ok_and(|command| program(&command).is_some_and(Path::is_file))
    }
    #[cfg(target_os = "macos")]
    {
        let own = std::env::home_dir().map(|home| home.join("Applications"));
        let mut folders = [Some("/Applications".into()), own].into_iter().flatten();
        folders.any(|folder: PathBuf| folder.join("CurseForge.app").is_dir())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let own = std::env::home_dir().map(|home| home.join(".local/share"));
        let all = ["/usr/share", "/usr/local/share"].map(PathBuf::from);
        all.into_iter().chain(own).any(|folder| {
            let known = fs::read_to_string(folder.join("applications/mimeinfo.cache"));
            known.is_ok_and(|known| known.contains("x-scheme-handler/curseforge="))
        })
    }
}

/// The program in a line as Windows keeps it: `"C:\…\CurseForge.exe" "%1"`,
/// or without the quotes.
#[cfg(any(windows, test))]
fn program(command: &str) -> Option<&Path> {
    let command = command.trim();
    let name = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => {
            let end = command.to_ascii_lowercase().find(".exe")? + ".exe".len();
            &command[..end]
        }
    };
    (!name.is_empty()).then_some(Path::new(name))
}

fn is_it(theirs: &Theirs, of: &Item) -> bool {
    let Some(source) = &theirs.source else {
        return false;
    };
    theirs.place.launcher == Other::CurseForge
        && source.project.as_ref() == Some(&of.project)
        && of.version.is_none() | (source.version == of.version)
}

impl Item {
    /// What the button on CurseForge's page does: opened, it has the app
    /// install a pack. None for what is not from there.
    pub fn app_link(&self) -> Option<String> {
        let number = |text: &str| text.parse::<u32>().ok();
        let project = number(&self.project).filter(|_| self.site == Site::CurseForge)?;
        let file = number(self.version.as_deref()?)?;
        Some(format!(
            "curseforge://install?addonId={project}&fileId={file}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::Config;
    use crate::fake::game::sha1;
    use crate::instance::Source;
    use crate::pack::{Pack, Piece, Pieces};
    use crate::progress::Lots;
    use crate::setup::Version;

    fn launcher(folder: &Path) -> Launcher {
        Launcher::new(Config::new(folder.join("moru"), "test")).unwrap()
    }

    fn pack(files: &[(&str, &[u8])]) -> Pack {
        let pieces = files.iter().map(|(name, bytes)| {
            let piece = Piece {
                sha1: sha1(bytes),
                size: bytes.len() as u64,
                page: Some(format!("https://www.curseforge.com/{name}")),
                ..Piece::default()
            };
            (format!("mods/{name}"), piece)
        });
        Pack {
            source: Source {
                site: Site::CurseForge,
                project: None,
                version: None,
                name: String::new(),
                version_name: String::new(),
            },
            version: Version::vanilla("1.20.1"),
            advised_memory_mb: None,
            java_args: Vec::new(),
            pieces: pieces.collect::<Pieces>(),
            archive: None,
            numbers: Vec::new(),
        }
    }

    #[tokio::test]
    async fn what_somebody_here_has_is_taken_and_the_rest_is_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = launcher(folder.path());
        let names = ["a.jar", "b.jar", "c.jar", "d.jar"];
        let pack = pack(&[
            (names[0], b"one"),
            (names[1], b"two"),
            (names[2], b"three"),
            (names[3], b"fourth"),
        ]);
        let blocked = pack.blocked(&launcher);
        let named: Vec<&str> = blocked.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(named, names);
        // Under any name; one that is only as long is another.
        let theirs = folder.path().join("theirs/mods");
        files::write(&theirs.join("renamed.jar.disabled"), b"one").unwrap();
        files::write(&theirs.join("b.jar"), b"tow").unwrap();
        let app = folder.path().join("Instances");
        let downloads = folder.path().join("downloads");
        let places = Places {
            before: vec![theirs.clone()],
            downloads: Some(downloads.clone()),
            app: vec![app.clone()],
            since: SystemTime::now(),
        };
        let told = Mutex::new(Vec::new());
        let hear = |stage| {
            let Stage::ByHand(files) = stage else { return };
            let here: Vec<bool> = files.iter().map(|one| one.is_here).collect();
            let count = here.iter().filter(|is_here| **is_here).count();
            told.lock().unwrap().push(here);
            match count {
                // Somebody gives it to moru, as he would by dropping it.
                0 => files::write(&launcher.store().file(&sha1(b"two")), b"two").unwrap(),
                // The browser is through with the next one a little later.
                1 => {
                    files::write(&downloads.join("c (1).jar.part"), b"thr").unwrap();
                    files::write(&downloads.join("c (1).jar"), b"three").unwrap();
                }
                _ => files::write(&app.join("New/mods/d.jar"), b"fourth").unwrap(),
            }
        };
        let together = Together::new(&hear);
        let all = Lots {
            mods: crate::Amount {
                count: 4,
                bytes: 17,
            },
            ..Lots::default()
        };
        together.expect(all, all);
        let cancel = CancellationToken::new();
        let wait = launcher.wait_in(places, blocked, &together, &cancel);
        let wait = tokio::time::timeout(Duration::from_secs(10), wait).await;
        wait.unwrap().unwrap();
        assert_eq!(
            *told.lock().unwrap(),
            [
                [false, false, false],
                [true, false, false],
                [true, true, false],
                [true, true, true],
            ]
        );
        assert!(pack.blocked(&launcher).is_empty());
        // Nobody else's file has moved.
        assert_eq!(files::all_in(&theirs).len(), 2);
        assert!(downloads.join("c (1).jar").is_file());
    }

    #[tokio::test]
    async fn the_app_is_through_when_all_its_files_are_there_and_stay() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = launcher(folder.path());
        let of = Item {
            site: Site::CurseForge,
            project: "1155431".to_owned(),
            version: Some("77".to_owned()),
        };
        let link = of.app_link().unwrap();
        assert_eq!(link, "curseforge://install?addonId=1155431&fileId=77");
        let root = folder.path().join("curseforge/minecraft");
        let home = root.join("Instances/Craft");
        let record = json!({
            "name": "Craft", "gameVersion": "1.20.1", "baseModLoader": null,
            "installedModpack": {"addonID": 1_155_431, "installedFile": {"id": 77}},
            "manifest": {"version": "1", "files": [{"projectID": 1, "fileID": 11}]},
            "installedAddons": [{"addonID": 1, "fileNameOnDisk": "a.jar", "installedFile": {"id": 11,
                "fileName": "a.jar", "fileLength": 3, "hashes": [{"type": 1, "value": "AB"}]}}],
        });
        let cancel = CancellationToken::new();
        let told = Mutex::new(Vec::new());
        let hear = |done, of| {
            told.lock().unwrap().push((done, of));
            if of == 2 {
                files::write_json(&home.join("minecraftinstance.json"), &record).unwrap();
            } else {
                files::write(&home.join("mods/a.jar"), b"one").unwrap();
            }
        };
        let also = [root];
        let wait = launcher.wait_for_app(&of, &also, &hear, &cancel);
        let wait = tokio::time::timeout(Duration::from_secs(20), wait);
        let begin = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let list = json!({"files": [{"fileID": 11}, {"fileID": 12}]});
            files::write_json(&home.join("manifest.json"), &list).unwrap();
        };
        let (theirs, ()) = futures_util::future::join(wait, begin).await;
        assert_eq!(theirs.unwrap().unwrap().place.home, home);
        let told = told.into_inner().unwrap();
        // First by the app's list alone, then by its record.
        assert_eq!(told[..3], [(0, 2), (0, 1), (1, 1)]);
        assert_eq!(told.len() as u32, 3 + CALM);
    }

    #[test]
    fn windows_says_which_program_opens_a_link_with_quotes_or_without() {
        let app = r"C:\Program Files\CurseForge\CurseForge.exe";
        for command in [format!(r#""{app}" "%1""#), format!("{app} %1")] {
            assert_eq!(program(&command), Some(Path::new(app)));
        }
        for nothing in ["", r#""""#, "rundll32"] {
            assert_eq!(program(nothing), None);
        }
    }
}
