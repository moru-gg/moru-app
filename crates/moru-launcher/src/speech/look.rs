//! Finding everything there is to read in a pack. For a version that is not
//! here yet a folder is laid out as it would be, out of links to what is, and
//! with jars that have nothing but the words of those that are not.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use futures_util::{StreamExt, stream};
use moru_core::archive::{Archive, split_member};
use moru_core::entry::{EntryAction, classify_entry, in_target_language, why_literal};
use moru_core::handlers::{Handler, handler_for};
use moru_core::jar::code_text::TextUse;
use moru_core::lines;
use moru_core::lock::{self, Lock, SourceFile};
use moru_core::mangchi;
use moru_core::output::{self, OutputConfig};
use moru_core::parsers::Entries;
use moru_core::purpose::File;
use moru_core::quality::is_answer;
use moru_core::rows;
use moru_core::scanner::{
    self, ControlledScanError, LanguageFilePair, ScanOptions, ScanResult, Scanner, TranslationFile,
};
use rayon::prelude::*;
use regex::Regex;

use super::{By, Languages, Purpose, Stayed, Stays, Whose, at_work, by, whose};
use crate::base::Stock;
use crate::change::Lay;
use crate::error::Error;
use crate::files;
use crate::instance::Instance;
use crate::pack::{OFF, Pack, Piece, is_mod};
use crate::piecemeal::Piecemeal;
use crate::{CancellationToken, Launcher};

/// How many jars are looked into at once from afar.
const AT_ONCE: usize = 12;
/// A jar as small as this is downloaded: that is no more than its list.
const SMALL: u64 = 96 * 1024;

/// What to look for, and what there is to know before.
#[derive(Clone)]
pub(super) struct How {
    pub languages: Languages,
    /// The version of the game.
    pub game: String,
    /// The name of the Mangchi that moru put there.
    pub ours: Option<String>,
    pub placed: Arc<BTreeMap<String, By>>,
    pub locks: Vec<(PathBuf, By)>,
    /// Mods that stay as they are, by [`scanner::normalize_mod_id`].
    pub skips: HashSet<String>,
    /// There is a Mangchi for the version of the pack, so what only it can
    /// show is translated, too.
    pub runs: bool,
    /// It is in the pack.
    pub shows: bool,
    pub pictures: bool,
    /// Where what was read of each archive is kept.
    pub scans: Option<PathBuf>,
}

/// Where a modpack has the books it wrote itself.
const OWN_BOOKS: &str = "patchouli_books/";

/// What the game shows of a line now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Now {
    /// These words in the person's language. None of a page that somebody has
    /// translated as a whole.
    There(Option<String>, By),
    /// Somebody has these words for it, and nothing has to be translated. They
    /// are in a file that the game can't read.
    Ready(String),
    Open,
    Stays(Stays),
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub key: String,
    pub source: String,
    pub purpose: Purpose,
    pub now: Now,
}

/// The lines of one file.
#[derive(Clone, Debug)]
pub(super) struct Table {
    pub whose: Whose,
    pub kind: Handler,
    pub namespace: String,
    /// Where it is, as a scan calls it.
    pub source: String,
    pub rows: Vec<Row>,
    /// Those that are one sentence.
    pub together: Vec<Vec<usize>>,
}

impl Table {
    /// Its file, below the mod or the pack.
    pub(super) fn path(&self) -> &str {
        split_member(&self.source).map_or(&self.source, |(_, path)| path)
    }

    /// The name under which a translation has it. A modpack's own books lie in
    /// the game folder, and the game asks the mod that reads them for the pages.
    pub(super) fn holder(&self) -> &str {
        if self.path().starts_with(OWN_BOOKS) {
            "patchouli"
        } else {
            &self.namespace
        }
    }

    /// What it has in common with itself in other languages, if it is the page
    /// of a book.
    pub(super) fn page(&self) -> Option<String> {
        let (name, path) = (self.holder(), self.path());
        let below = match path.starts_with(OWN_BOOKS) {
            true => path,
            false => path.split_once(&format!("/{name}/"))?.1,
        };
        rows::page(&format!("assets/{name}/{below}"))
    }

    /// The hash of everything it says.
    pub(super) fn sums(&self) -> impl Iterator<Item = u64> {
        let hash = |text: &str| moru_core::lock::hash(text.as_bytes());
        let together = self.together.iter().map(move |rows| {
            let rows = rows.iter().map(|at| self.rows[*at].source.as_str());
            hash(&lines::joined(rows))
        });
        together.chain(self.rows.iter().map(move |row| hash(&row.source)))
    }
}

/// What a pack is recognised by.
#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    /// What the mods call themselves, and whose words they have.
    pub namespaces: BTreeSet<String>,
    /// The numbers of its quests.
    pub quests: HashSet<String>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Seen {
    pub tables: Vec<Table>,
    /// What the mods call themselves, by their files.
    pub mods: BTreeMap<String, String>,
    /// Texts in code that nobody sees who only plays.
    pub unseen: Vec<(Stays, Stayed)>,
    pub pictures: usize,
    pub names: Names,
    pub shows: bool,
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bid: ?"([0-9A-F]{16})""#).expect("the pattern compiles"));

pub(super) fn look(folder: &Path, how: &How, cancel: &CancellationToken) -> Result<Seen, Error> {
    let mut seen = Seen {
        shows: how.shows,
        ..Seen::default()
    };
    if !folder.is_dir() {
        return Ok(seen);
    }
    let languages = &how.languages;
    let scanner = Scanner::new(&languages.from, &languages.to, &[])
        .with_pictures(how.pictures)
        .by_age();
    let options = ScanOptions {
        cache_dir: how.scans.clone(),
    };
    let stop = || cancel.is_cancelled();
    let found = scanner.scan_controlled(folder, &options, &stop, &|_| {});
    let (found, _) = found.map_err(|error| match error {
        ControlledScanError::Interrupted => Error::Cancelled,
        error => Error::unreadable(folder.display().to_string(), error),
    })?;
    let installable = output::installable(&found, Some(&how.game), &stop);
    let installable = installable.ok_or(Error::Cancelled)?;
    let mut places: HashMap<&str, Place> = HashMap::new();
    let refused = installable.refused.iter();
    places.extend(refused.map(|path| (path.as_str(), Place::Nowhere)));
    // What only the mod can show is among the refused, too.
    for (pairs, place) in [
        (&installable.only_mod, Place::Mod),
        (&installable.pairs, Place::Pack),
    ] {
        places.extend(pairs.iter().map(|pair| (pair.source_path.as_str(), place)));
    }
    let is_skipped = |id: &String| how.skips.contains(&scanner::normalize_mod_id(id));
    let skipped = found.mods.iter();
    let skipped = skipped.filter(|jar| jar.ids.iter().any(is_skipped));
    let mut left_out: HashSet<String> = skipped.map(|jar| jar.path.clone()).collect();
    left_out.extend(how.ours.as_ref().map(|name| format!("mods/{name}")));
    let is_left_out = |path: &str| {
        let archive = split_member(path).map_or(path, |(archive, _)| archive);
        left_out.contains(archive)
    };
    let made = Made::read(folder, how);
    let pairs: Vec<_> = found.all_translation_pairs().collect();
    let tables = pairs
        .par_iter()
        .filter(|pair| !is_left_out(&pair.source_path))
        .filter_map(|pair| {
            // The game reads nothing that is not there at all.
            let place = *places.get(pair.source_path.as_str())?;
            read(&found, pair, how, place, &made, cancel)
        });
    seen.tables = tables.collect();
    let pages = found.translated_pages();
    let pages = pages.filter(|(page, _)| {
        let path = &page.input_path;
        !is_left_out(path) && !found.is_off(path)
    });
    let pages = pages.filter_map(|(page, theirs)| whole_page(page, &theirs.input_path, how));
    seen.tables.extend(pages);
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    for of in found.code.iter().filter(|of| !is_left_out(&of.jar)) {
        let jar = split_member(&of.jar).map_or(of.jar.as_str(), |(jar, _)| jar);
        for text in &of.texts {
            let why = match text.used {
                TextUse::Shown => continue,
                TextUse::Long => Stays::Long,
                TextUse::Debug => Stays::Debug,
                TextUse::Setting => Stays::Setting,
            };
            let stayed = Stayed {
                whose: Whose::Mod(jar.to_owned()),
                key: text.class.clone(),
                source: text.text.clone(),
            };
            seen.unseen.push((why, stayed));
        }
    }
    // The same one in two places is read once.
    let pictures = found.textures.iter().map(|picture| &picture.id);
    seen.pictures = pictures.collect::<HashSet<_>>().len();
    let namespaces = &mut seen.names.namespaces;
    namespaces.extend(found.mods.iter().flat_map(|jar| jar.ids.iter().cloned()));
    namespaces.extend(seen.tables.iter().map(|table| table.namespace.clone()));
    let named = found.mods.into_iter();
    seen.mods = named
        .filter_map(|jar| Some((jar.path, jar.name?)))
        .collect();
    seen.names.quests = quests(folder);
    Ok(seen)
}

/// Where the translation of a file goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Into a resource pack, or into the pack's own files.
    Pack,
    /// Only Mangchi can show it.
    Mod,
    Nowhere,
}

/// What moru has made of the lines whose translations are in the game as files.
/// There an answer may look as if nobody had given one: the name of a mod is
/// the same in both languages.
struct Made {
    locks: Vec<(Lock, By)>,
    naming: OutputConfig,
}

/// The same of one file.
#[derive(Default)]
struct Answers<'l> {
    /// All of them, and their lines by themselves.
    said: HashSet<&'l str>,
    /// By key, for a file whose translation is in the worlds. There may be none
    /// yet, and nobody has to translate it again for the next one.
    in_worlds: HashMap<String, (String, By)>,
}

impl Made {
    fn read(folder: &Path, how: &How) -> Self {
        // A resource pack that moru made has its part of the lock with it.
        let packs = how.placed.iter().filter(|(path, _)| path.ends_with(".zip"));
        let of_packs = packs.filter_map(|(path, by)| {
            let mut pack = Archive::open(&folder.join(path)).ok()?;
            let lock = pack.read(lock::FILE_NAME).ok()??;
            let lock = Lock::parse(std::str::from_utf8(&lock).ok()?).ok()?;
            Some((lock, *by))
        });
        let beside = how.locks.iter();
        let beside = beside.filter_map(|(path, by)| Some((Lock::read(path).ok()?, *by)));
        let Languages { from, to } = &how.languages;
        let locks = of_packs.chain(beside);
        let locks = locks.filter(|(lock, _)| lock.source == *from && lock.target == *to);
        let mut naming = OutputConfig::new("", "");
        (naming.source_locale, naming.target_locale) = (from.clone(), to.clone());
        Self {
            locks: locks.collect(),
            naming,
        }
    }

    /// Of the file with these lines.
    fn of(&self, source: &str, namespace: &str, rows: &Entries) -> Answers<'_> {
        let mut answers = Answers::default();
        if self.locks.is_empty() {
            return answers;
        }
        let Some(id) = output::file_id(&self.naming, source, namespace) else {
            return answers;
        };
        let into = &self.naming.target_locale;
        for (lock, by) in &self.locks {
            let Some(file) = lock.files().get(&id) else {
                continue;
            };
            for entry in file.entries().values() {
                let said = entry.translation();
                let is_same = entry.source_hash() == lock::hash(said.as_bytes());
                if is_answer(into, if is_same { said } else { "" }, said) {
                    answers.said.extend(said.split('\n').chain([said]));
                }
            }
            if !output::goes_into_worlds(source) {
                continue;
            }
            let plan = lock.plan_file(&id, &SourceFile::without_bytes(rows.clone()));
            let kept = plan.into_iter().flat_map(|plan| plan.reuse);
            let kept = kept.filter(|(key, said)| is_answer(into, &rows[key], said));
            let kept = kept.map(|(key, said)| (key, (said, *by)));
            answers.in_worlds.extend(kept);
        }
        answers
    }
}

/// A page of a guide that somebody has translated. What he left as it was in
/// there he meant to.
fn whole_page(page: &TranslationFile, theirs: &str, how: &How) -> Option<Table> {
    let source = page.input_path.as_str();
    let (archive, path) = split_member(source).unwrap_or(("", source));
    let mut below = path.split('/').skip_while(|part| *part != "assets");
    let by = by(theirs, &how.placed);
    let rows = page.entries.as_ref()?.iter().map(|(key, text)| Row {
        key: key.clone(),
        source: text.clone(),
        purpose: Purpose::Books,
        now: match why_literal(key, text) {
            Some(why) => Now::Stays(why.into()),
            None => Now::There(None, by),
        },
    });
    Some(Table {
        whose: whose(archive, path),
        kind: page.handler,
        namespace: below.nth(1).unwrap_or_default().to_owned(),
        rows: rows.collect(),
        source: source.to_owned(),
        together: Vec::new(),
    })
}

fn read(
    found: &ScanResult,
    pair: &LanguageFilePair,
    how: &How,
    place: Place,
    made: &Made,
    cancel: &CancellationToken,
) -> Option<Table> {
    let Languages { from, to } = &how.languages;
    let source = pair.source_path.as_str();
    let (archive, path) = split_member(source).unwrap_or(("", source));
    let (rows, mut there) = found
        .lane_entries(pair, &|| cancel.is_cancelled())
        .ok()
        .flatten()?;
    if rows.is_empty() {
        return None;
    }
    let kind = found.source_file(pair).handler;
    let of = File::at(source, kind, &pair.namespace);
    let texts = rows.iter().map(|(key, text)| (key.as_str(), text.as_str()));
    let together = lines::texts(source, texts);
    let mut theirs = found.target_paths(pair);
    // What nobody sees without Mangchi: the lines of a file that the game refuses.
    let mut refused = Vec::new();
    if !how.shows && found.passed_over.contains(&pair.namespace) {
        let files = found.translation_files.iter();
        let files = files.filter(|file| file.parse_error.is_some() && file.entries.is_some());
        refused.extend(files.map(|file| file.input_path.as_str()));
    }
    let answers = made.of(source, &pair.namespace, &rows);
    let rows = rows.into_iter().map(|(key, source_text)| {
        let their = theirs.next().flatten();
        let words = there.swap_remove(&key);
        let purpose = of.purpose(&key);
        let action = classify_entry(to, &key, &source_text, words.as_deref());
        let is_there = matches!(action, EntryAction::Reuse(_));
        let is_alone = || place == Place::Mod || mangchi::without(source, &key).is_none();
        let has_place = || match place {
            Place::Pack => true,
            Place::Mod => how.runs && mangchi::knows(source, &key, &source_text),
            Place::Nowhere => false,
        };
        let now = if matches!(action, EntryAction::Literal(_)) {
            Now::Stays(why_literal(&key, &source_text).map_or(Stays::Wordless, Stays::from))
        } else if !has_place() {
            Now::Stays(Stays::NoPlace)
        } else if !how.shows && (is_there || !how.runs) && is_alone() {
            Now::Stays(Stays::NeedsMangchi)
        } else {
            match words {
                Some(words) if is_there || answers.said.contains(words.as_str()) => match their {
                    Some(their) if refused.contains(&their) => Now::Ready(words),
                    Some(their) => Now::There(Some(words), by(their, &how.placed)),
                    None => Now::There(Some(words), By::Own),
                },
                // Somebody translated the file itself.
                None if in_target_language(from, to, &source_text)
                    || answers.said.contains(source_text.as_str()) =>
                {
                    Now::There(Some(source_text.clone()), by(source, &how.placed))
                }
                _ => match answers.in_worlds.get(&key) {
                    Some((said, by)) => Now::There(Some(said.clone()), *by),
                    None => Now::Open,
                },
            }
        };
        Row {
            key,
            source: source_text,
            purpose,
            now,
        }
    });
    Some(Table {
        whose: whose(archive, path),
        kind,
        namespace: pair.namespace.clone(),
        rows: rows.collect(),
        source: source.to_owned(),
        together,
    })
}

/// Only what a pack is recognised by.
pub(super) fn names(folder: &Path) -> Names {
    let mods = files::all_in(&folder.join("mods")).into_iter();
    let mods: Vec<String> = mods
        .filter(|name| is_mod(&format!("mods/{name}")))
        .collect();
    let names = mods.into_par_iter().filter_map(|name| {
        let mut jar = Archive::open(&folder.join("mods").join(name)).ok()?;
        let mut names = scanner::asset_namespaces(&jar.names());
        names.extend(scanner::declared_mod_ids(&mut jar));
        Some(names.into_iter().collect::<Vec<_>>())
    });
    Names {
        namespaces: names.flatten().collect(),
        quests: quests(folder),
    }
}

/// The numbers of all quests and chapters.
fn quests(folder: &Path) -> HashSet<String> {
    let quests = folder.join("config/ftbquests");
    let numbers = files::all_in(&quests).into_par_iter().filter_map(|name| {
        let text = name
            .ends_with(".snbt")
            .then(|| fs::read(quests.join(name)))?
            .ok()?;
        let text = String::from_utf8_lossy(&text).into_owned();
        let numbers = NUMBER.captures_iter(&text).map(|found| found[1].to_owned());
        Some(numbers.collect::<Vec<_>>())
    });
    numbers.flatten().collect()
}

/// A folder that goes away again.
struct Passing(PathBuf);

impl Drop for Passing {
    fn drop(&mut self) {
        let _ = files::remove(&self.0);
    }
}

/// Whether a jar's member has words, or says who the mod is.
fn has_words(name: &str, languages: &Languages) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    if matches!(name, "fabric.mod.json" | "quilt.mod.json" | "mcmod.info")
        || name.starts_with("META-INF/") && name.ends_with("mods.toml")
    {
        return true;
    }
    if handler_for(name).is_none() {
        return false;
    }
    // Words in a hundred languages nobody asked for.
    let is_table = name.contains("/lang/");
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    !is_table
        || stem.eq_ignore_ascii_case(&languages.from)
        || stem.eq_ignore_ascii_case(&languages.to)
}

impl Launcher {
    /// What there would be to read in a pack if it became `pack`.
    pub(super) async fn look_ahead(
        &self,
        instance: &Instance,
        pack: &Pack,
        how: &How,
        cancel: &CancellationToken,
    ) -> Result<Seen, Error> {
        let (takes, lays) = self.lays_of(instance, pack, cancel).await?;
        // Only the words of those that are not here.
        let missing: Vec<(String, Piece)> = lays
            .iter()
            .filter_map(|(name, lay)| match lay {
                Lay::Piece(piece) if is_mod(name) && !name.ends_with(OFF) => {
                    let is_here =
                        piece.member.is_some() || self.store().file(&piece.sha1).is_file();
                    (!is_here).then(|| (name.clone(), piece.clone()))
                }
                _ => None,
            })
            .collect();
        let asked = missing.iter().map(|(name, piece)| async move {
            let jar = self.words_of(piece, &how.languages, cancel).await;
            (name.clone(), jar)
        });
        let mut words = Vec::with_capacity(missing.len());
        let mut answers = stream::iter(asked).buffer_unordered(AT_ONCE);
        while let Some((name, jar)) = answers.next().await {
            match jar {
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                // Without its words the others still count.
                jar => words.extend(jar.ok().flatten().map(|jar| (name, jar))),
            }
        }
        drop(answers);

        let game = self.game_folder(instance);
        let ahead = files::part(&self.home(&instance.id)?.join("ahead"));
        let (store, archive) = (self.store().clone(), pack.archive.clone());
        let (how, stop) = (how.clone(), cancel.clone());
        at_work(move || {
            let ahead = Passing(ahead);
            let folder = &ahead.0;
            fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
            let stay: Vec<String> = files::all_in(&game)
                .into_iter()
                .filter(|name| {
                    scanner::reads(name) && !takes.contains(name) && !lays.contains_key(name)
                })
                .collect();
            stay.par_iter()
                .try_for_each(|name| lend(&game.join(name), &folder.join(name)))?;
            let stock = Stock::open(&store, archive.as_deref());
            lays.par_iter()
                .filter(|(name, _)| scanner::reads(name))
                .try_for_each_with(stock, |stock, (name, lay)| {
                    let to = files::inside(folder, name)?;
                    match lay {
                        Lay::Piece(piece) if piece.member.is_some() => stock.lay(piece, &to),
                        Lay::Piece(piece) => {
                            let kept = store.file(&piece.sha1);
                            if kept.is_file() {
                                lend(&kept, &to)
                            } else {
                                Ok(())
                            }
                        }
                        Lay::Bytes(bytes) => files::write(&to, bytes),
                        Lay::Copy(from) => lend(&game.join(from), &to),
                    }
                })?;
            for (name, jar) in &words {
                files::write(&folder.join(name), jar)?;
            }
            look(folder, &how, &stop)
        })
        .await
    }

    /// A jar with nothing but the words of the one at the first address.
    async fn words_of(
        &self,
        piece: &Piece,
        languages: &Languages,
        cancel: &CancellationToken,
    ) -> Result<Option<Vec<u8>>, Error> {
        let Some(url) = piece.urls.first() else {
            return Ok(None);
        };
        if piece.size <= SMALL {
            let most = piece.size as usize;
            return self.0.downloads.part(url, 0, most, cancel).await;
        }
        let Some(jar) = Piecemeal::open(&self.0.downloads, url, piece.size, cancel).await? else {
            return Ok(None);
        };
        let wanted = jar
            .entries
            .iter()
            .filter(|entry| has_words(&entry.name, languages));
        let found = jar.read(wanted, cancel).await?;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let failed = |error: std::io::Error| Error::unreadable(url, error);
        for (name, bytes) in found {
            zip.start_file(name, options)
                .map_err(std::io::Error::from)
                .and_then(|()| zip.write_all(&bytes))
                .map_err(failed)?;
        }
        let out = zip.finish().map_err(|error| failed(error.into()))?;
        Ok(Some(out.into_inner()))
    }
}

/// The same file under another name, for a while. Nobody writes to it there.
fn lend(from: &Path, to: &Path) -> Result<(), Error> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    files::copy_with_time(from, to)
}
