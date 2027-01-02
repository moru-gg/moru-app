//! The translations people have shared on moru.gg, and getting one into a pack. The mod shows it where it can; else its files go
//! into the pack, and what they replaced is kept. Nobody needs the mod for a translation.

use std::{
    cmp::{Ordering, Reverse},
    collections::BTreeMap,
    fs, io,
    path::Path,
};

use moru_launcher::{
    CancellationToken, Choice, Error, Instance, Languages, Launcher, Lines, SHARED, Site, Sources,
    surely_fits, version_order,
};
use moru_web_client::{
    CompatibleQuery, CompatibleTranslation, PackArchive, PublishedPack, WebClient, WebError,
};
use serde::{Deserialize, Serialize};
use translator::{Archives, NotPut, SharedFiles, Workbench, number_elsewhere};

/// Beside the pack's record.
const NOTE: &str = "note.json";
const FILES: &str = "files";
/// What most packs are written in.
const FROM: &str = "en_us";

/// A translation that moru.gg has for a pack.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Offer {
    /// What moru.gg calls it.
    pub id: String,
    /// The version of the pack it was made for, as whoever shared it wrote it.
    pub version: String,
    /// Whether that is the one that is here. None when nobody can tell.
    pub fits: Option<bool>,
    pub downloads: u64,
    pub lines: Option<u64>,
    /// Whether moru.gg says line by line what is in it.
    pub has_lock: bool,
}

/// What has to be known of a translation to get it into a pack.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Meant {
    /// What moru.gg calls it.
    pub id: String,
    #[serde(default)]
    pub by: Option<String>,
    /// The version of the pack it was made for.
    #[serde(default)]
    pub version: String,
    /// As the game writes it.
    pub language: String,
    /// Whether the mod is to show it.
    #[serde(default)]
    pub by_mod: bool,
    #[serde(default)]
    pub has_resource_pack: bool,
    #[serde(default)]
    pub has_overrides: bool,
}

/// What was meant for a pack, and whether it is in there. An installation that is ended in the middle and goes on another day
/// still knows it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Note {
    #[serde(flatten)]
    pub meant: Meant,
    #[serde(default)]
    pub is_in: bool,
    /// Why it isn't, in the words of a log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle: Option<Obstacle>,
    /// What could be read in the person's language before it came.
    #[serde(default)]
    pub before: Option<Lines>,
    /// The mod shows it, and brought its game into the language it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned: Option<Turned>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Turned {
    /// The language it was in, as the game writes it.
    pub before: Option<String>,
}

impl Note {
    /// It is to be put in as soon as the pack is whole.
    pub fn wanted(meant: Meant) -> Self {
        Self {
            meant,
            is_in: false,
            trouble: None,
            obstacle: None,
            before: None,
            turned: None,
        }
    }
}

/// What kept one out of its pack, where the person can do something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Obstacle {
    /// The game was open.
    Game,
    /// moru.gg didn't answer.
    Network,
    /// There was no room left.
    Disk,
}

/// Why one isn't in its pack, in the words of a log.
struct Kept {
    why: String,
    obstacle: Option<Obstacle>,
}

impl Kept {
    fn new(why: impl ToString, obstacle: Option<Obstacle>) -> Self {
        Self {
            why: why.to_string(),
            obstacle,
        }
    }

    fn is_full(kind: io::ErrorKind) -> bool {
        matches!(
            kind,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
        )
    }
}

impl From<Error> for Kept {
    fn from(error: Error) -> Self {
        let obstacle = match error {
            Error::Running { .. } => Some(Obstacle::Game),
            Error::Offline { .. } | Error::NoAnswer { .. } => Some(Obstacle::Network),
            Error::DiskFull { .. } => Some(Obstacle::Disk),
            _ => None,
        };
        Self::new(error, obstacle)
    }
}

impl From<WebError> for Kept {
    fn from(error: WebError) -> Self {
        let obstacle = match error {
            WebError::Network(_) | WebError::Timeout(_) => Some(Obstacle::Network),
            WebError::Io { kind, .. } if Self::is_full(kind) => Some(Obstacle::Disk),
            _ => None,
        };
        Self::new(error, obstacle)
    }
}

impl From<io::Error> for Kept {
    fn from(error: io::Error) -> Self {
        let obstacle = Self::is_full(error.kind()).then_some(Obstacle::Disk);
        Self::new(error, obstacle)
    }
}

impl Offer {
    fn of(found: CompatibleTranslation, here: &str, game: &str) -> Self {
        let order = version_order(&found.modpack_version, here, game);
        Self {
            fits: order.map(|order| order == Ordering::Equal),
            id: found.pack_id,
            version: found.modpack_version.trim().to_owned(),
            downloads: found.download_count.unwrap_or_default(),
            lines: found.total_entries.filter(|lines| *lines > 0),
            has_lock: found.has_lock == Some(true),
        }
    }

    /// Everything of it that there is.
    pub fn meant(&self, language: &str) -> Meant {
        Meant {
            id: self.id.clone(),
            by: None,
            version: self.version.clone(),
            language: language.to_owned(),
            by_mod: false,
            has_resource_pack: true,
            has_overrides: true,
        }
    }
}

impl Meant {
    pub fn of(pack: &PublishedPack, by_mod: bool) -> Self {
        let has = |kind: &str| pack.files.iter().any(|file| file.kind == kind);
        Self {
            id: pack.id.clone(),
            by: pack.uploader.clone(),
            version: pack.modpack_version.clone(),
            language: pack.target_lang.clone(),
            by_mod,
            has_resource_pack: has("resource_pack"),
            has_overrides: has("overrides"),
        }
    }

    /// Whether its overrides are for this version of the pack too. They replace what the pack itself has, so those for another
    /// version stay out; a resource pack only adds words. What nobody has said counts as this one.
    pub fn replaces(&self, version: &str, game: &str) -> bool {
        let order = version_order(&self.version, version, game);
        self.has_overrides && order.is_none_or(|order| order == Ordering::Equal)
    }
}

/// The version of a pack that is here, as its maker calls it.
fn here(instance: &Instance) -> &str {
    let source = instance.source.as_ref();
    source.map_or("", |source| &source.version_name)
}

/// What moru.gg is asked about a pack without anybody having said so: by its number, or by the name that Modrinth has for it.
/// None for any other. What somebody calls a pack of his own is his business, and leaves this computer only when he says so.
pub fn question(instance: &Instance, language: &str) -> Option<CompatibleQuery> {
    let source = instance.source.as_ref()?;
    let project = source.project.as_deref()?;
    let number = match source.site {
        Site::CurseForge => Some(project.parse().ok()?),
        Site::Modrinth => number_elsewhere("modrinth", project),
        Site::Ftb => number_elsewhere("ftb", project),
        Site::File => None,
    };
    let is_named = number.is_none() && source.site == Site::Modrinth;
    let name = is_named.then(|| source.name.clone());
    (number.is_some() || is_named).then(|| asking(language, number, name))
}

/// The same by the name the pack has here, once somebody has said so.
pub fn by_name(instance: &Instance, language: &str) -> CompatibleQuery {
    asking(language, None, Some(instance.name.clone()))
}

fn asking(language: &str, number: Option<u32>, name: Option<String>) -> CompatibleQuery {
    CompatibleQuery {
        target_lang: language.to_owned(),
        modpack_name: name,
        curseforge_id: number,
        modpack_version: None,
        mc_version: None,
    }
}

/// The best first: those for the version that is here, then those for the last one before it, then for later ones; among
/// equals the one that most have taken.
fn order(offers: &mut [Offer], here: &str, game: &str) {
    offers.sort_by(|one, other| {
        let place = |offer: &Offer| match version_order(&offer.version, here, game) {
            Some(Ordering::Equal) => 0,
            Some(Ordering::Less) => 1,
            Some(Ordering::Greater) => 2,
            None => 3,
        };
        let nearest = || {
            let order = version_order(&one.version, &other.version, game);
            let order = order.unwrap_or(Ordering::Equal);
            if place(one) == 1 {
                order.reverse()
            } else {
                order
            }
        };
        place(one)
            .cmp(&place(other))
            .then_with(nearest)
            .then_with(|| Reverse(one.downloads).cmp(&Reverse(other.downloads)))
    });
}

/// The translations moru.gg has for a pack, the best first.
pub async fn offers(
    site: &WebClient,
    question: &CompatibleQuery,
    instance: &Instance,
    cancel: &CancellationToken,
) -> Result<Vec<Offer>, WebError> {
    let (here, game) = (here(instance), &instance.game);
    // One without a file has nothing to put in.
    let has_files = |found: &CompatibleTranslation| found.files != Some(0);
    let found = site.compatible(question, cancel).await?;
    let found = found.into_iter().filter(has_files);
    let mut offers: Vec<Offer> = found.map(|found| Offer::of(found, here, game)).collect();
    order(&mut offers, here, game);
    Ok(offers)
}

fn unwritten(path: &Path, error: impl Into<io::Error>) -> Error {
    Error::File {
        path: path.to_owned(),
        error: error.into(),
    }
}

/// The note of a pack, if anything was ever meant for it.
pub fn read(launcher: &Launcher, id: &str) -> Option<Note> {
    let note = launcher.home(id).ok()?.join(SHARED).join(NOTE);
    serde_json::from_slice(&fs::read(note).ok()?).ok()
}

pub fn write(launcher: &Launcher, id: &str, note: &Note) -> Result<(), Error> {
    let folder = launcher.home(id)?.join(SHARED);
    let path = folder.join(NOTE);
    let bytes = serde_json::to_vec(note).expect("a note is plain data");
    let written = fs::create_dir_all(&folder).and_then(|()| fs::write(&path, bytes));
    written.map_err(|error| unwritten(&path, error))
}

pub fn files_of(launcher: &Launcher, instance: &Instance) -> Result<SharedFiles, Error> {
    let store = launcher.home(&instance.id)?.join(SHARED).join(FILES);
    Ok(SharedFiles::new(launcher.game_folder(instance), store))
}

/// The files of a translation from moru.gg that are in a pack, by their paths in its game folder.
pub fn files_in(launcher: &Launcher, instance: &Instance) -> Vec<String> {
    files_of(launcher, instance).map_or_else(|_| Vec::new(), |files| files.files())
}

/// Whether there are worlds that were made after it went in, and have to get it one by one.
pub fn misses_a_world(launcher: &Launcher, instance: &Instance) -> bool {
    files_of(launcher, instance).is_ok_and(|files| files.misses_a_world())
}

/// Takes it out of a pack again. What was meant stays known, so that it can come back with another version. What somebody has
/// translated himself may lie over its files, which `bench` knows.
pub async fn take_out(
    launcher: &Launcher,
    bench: Option<&Workbench>,
    id: &str,
) -> Result<(), Error> {
    let Some(note) = read(launcher, id).filter(|note| note.is_in) else {
        return Ok(());
    };
    let instance = launcher.instance(id).await?;
    if note.meant.by_mod {
        hide(launcher, &instance, &note, &CancellationToken::new()).await?;
    }
    let files = files_of(launcher, &instance)?;
    let went = files.files();
    match files.take_out(bench) {
        Ok(_) => {
            keep_on(launcher, &instance, &went, false).await;
            write(
                launcher,
                id,
                &Note {
                    is_in: false,
                    turned: None,
                    ..note
                },
            )
        }
        Err(NotPut::Running) => Err(Error::Running {
            folder: launcher.game_folder(&instance),
        }),
        Err(NotPut::Failed(why)) => {
            let folder = launcher.game_folder(&instance);
            Err(unwritten(&folder, io::Error::other(why)))
        }
    }
}

/// See [`Launcher::keep_on`].
pub async fn keep_on(launcher: &Launcher, instance: &Instance, files: &[String], are_in: bool) {
    if let Err(error) = launcher.keep_on(instance, files, are_in).await {
        let id = &instance.id;
        log::warn!("{id}: its first start may switch the translation off: {error}");
    }
}

/// The same for good: the pack is as it was, and nothing is meant for it any more.
pub async fn undo(launcher: &Launcher, bench: Option<&Workbench>, id: &str) -> Result<(), Error> {
    take_out(launcher, bench, id).await?;
    let folder = launcher.home(id)?.join(SHARED);
    match fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(unwritten(&folder, error)),
        _ => Ok(()),
    }
}

/// The mod is in the pack now, or isn't any more: what was put in from moru.gg goes in the other way. One the mod has nothing of
/// stays in its files, and nobody loses a line. Whether it went.
pub async fn settle(
    launcher: &Launcher,
    site: &WebClient,
    bench: Option<&Workbench>,
    id: &str,
    is_there: bool,
    language: Option<&str>,
    cancel: &CancellationToken,
) -> Result<bool, Error> {
    let instance = launcher.instance(id).await?;
    let note = read(launcher, id);
    if note
        .as_ref()
        .is_some_and(|note| note.is_in && !note.meant.by_mod)
    {
        let files = files_of(launcher, &instance)?;
        if let Err(error) = files.unmark(|pack| surely_fits(&instance, pack)) {
            log::warn!("{id}: the game may go without its translation once: {error:?}");
        }
        keep_on(launcher, &instance, &files.files(), true).await;
    }
    if is_there {
        let Some(note) = note.filter(|note| note.is_in && !note.meant.by_mod) else {
            return Ok(false);
        };
        let Some(choice) = choice(launcher, &instance, &note.meant, cancel).await? else {
            return Ok(false);
        };
        take_out(launcher, bench, id).await?;
        let shown = show(launcher, &instance, &choice, &note.meant.language, cancel).await;
        let is_in = shown.is_ok();
        let meant = Meant {
            by_mod: is_in,
            ..note.meant
        };
        write(
            launcher,
            id,
            &Note {
                is_in,
                meant,
                turned: shown.ok().flatten(),
                ..note
            },
        )?;
        // Back where it was, rather than nowhere.
        if !is_in {
            put_in(launcher, site, id, cancel).await?;
        }
        return Ok(is_in);
    }
    let meant = match note {
        Some(note) if note.is_in && note.meant.by_mod => {
            hide(launcher, &instance, &note, cancel).await?;
            note.meant
        }
        Some(_) => return Ok(false),
        // Somebody chose it among those the mod has.
        None => {
            let (Some(chosen), Some(language)) = (&instance.choice, language) else {
                return Ok(false);
            };
            let meant = Meant {
                id: chosen.clone(),
                by: None,
                version: String::new(),
                language: language.to_owned(),
                by_mod: true,
                has_resource_pack: true,
                has_overrides: true,
            };
            let version = choice(launcher, &instance, &meant, cancel).await?;
            let version = version.map(|choice| choice.version).unwrap_or_default();
            launcher.choose(&instance, None, None, cancel).await?;
            Meant { version, ..meant }
        }
    };
    let meant = Meant {
        by_mod: false,
        has_resource_pack: true,
        has_overrides: true,
        ..meant
    };
    write(launcher, id, &Note::wanted(meant))?;
    put_in(launcher, site, id, cancel).await.map(|()| true)
}

/// Has the mod show this one, and says what that did to the game.
async fn show(
    launcher: &Launcher,
    instance: &Instance,
    choice: &Choice,
    language: &str,
    cancel: &CancellationToken,
) -> Result<Option<Turned>, Error> {
    let before = launcher.speaks(instance).await.now;
    let shown = launcher.choose(instance, Some(choice), Some(language), cancel);
    let is_turned = shown.await?.language != instance.language;
    Ok(is_turned.then_some(Turned { before }))
}

/// And no more.
async fn hide(
    launcher: &Launcher,
    instance: &Instance,
    note: &Note,
    cancel: &CancellationToken,
) -> Result<(), Error> {
    launcher.choose(instance, None, None, cancel).await?;
    let Some(turned) = &note.turned else {
        return Ok(());
    };
    let (before, after) = (turned.before.as_deref(), &*note.meant.language);
    // Somebody may have chosen another one in the game since.
    let now = launcher.speaks(instance).await.now;
    if now.is_some() && ![before, Some(after)].contains(&now.as_deref()) {
        return Ok(());
    }
    launcher.language_back(&instance.id, before, after).await
}

/// What the mod has of a translation, if anything.
async fn choice(
    launcher: &Launcher,
    instance: &Instance,
    meant: &Meant,
    cancel: &CancellationToken,
) -> Result<Option<Choice>, Error> {
    let languages = Languages {
        from: FROM.to_owned(),
        to: meant.language.clone(),
    };
    let all = launcher.translations(instance, &languages, cancel).await?;
    Ok(all.into_iter().find(|choice| choice.id == meant.id))
}

/// What can be read of a pack in the person's language.
async fn lines(
    launcher: &Launcher,
    instance: &Instance,
    meant: &Meant,
    cancel: &CancellationToken,
) -> Option<Lines> {
    let languages = Languages {
        from: FROM.to_owned(),
        to: meant.language.clone(),
    };
    let sources = Sources::default();
    let speech = launcher
        .speech(instance, &languages, &sources, cancel)
        .await;
    speech.ok().map(|speech| speech.all())
}

/// Puts in what was meant for a pack and isn't there yet. That it couldn't be done is noted and is no reason to hold back the
/// pack: it can be played, and it can be tried again.
pub async fn put_in(
    launcher: &Launcher,
    site: &WebClient,
    id: &str,
    cancel: &CancellationToken,
) -> Result<(), Error> {
    let Some(note) = read(launcher, id).filter(|note| !note.is_in) else {
        return Ok(());
    };
    let instance = launcher.instance(id).await?;
    let before = lines(launcher, &instance, &note.meant, cancel).await;
    let put = match note.meant.by_mod {
        true => by_mod(launcher, &instance, &note.meant, cancel).await,
        false => {
            let put = by_files(launcher, site, &instance, &note.meant, cancel);
            put.await.map(|()| None)
        }
    };
    let (kept, turned) = match put {
        Ok(turned) => (None, turned),
        Err(_) if cancel.is_cancelled() => return Err(Error::Cancelled),
        Err(kept) => {
            log::warn!("{id}: its translation isn't in it: {}", kept.why);
            (Some(kept), None)
        }
    };
    let note = Note {
        is_in: kept.is_none(),
        obstacle: kept.as_ref().and_then(|kept| kept.obstacle),
        trouble: kept.map(|kept| kept.why),
        before,
        turned,
        meant: note.meant,
    };
    write(launcher, id, &note)
}

async fn by_mod(
    launcher: &Launcher,
    instance: &Instance,
    meant: &Meant,
    cancel: &CancellationToken,
) -> Result<Option<Turned>, Kept> {
    // The mod shows the best there is by itself; that is a translation too.
    let found = choice(launcher, instance, meant, cancel).await?;
    let found = found.ok_or_else(|| Kept::new("moru.gg has it for another pack", None))?;
    Ok(show(launcher, instance, &found, &meant.language, cancel).await?)
}

/// What the game shows in its list of resource packs. Old ones trip over anything but plain letters.
fn file_name(instance: &Instance, meant: &Meant) -> String {
    let plain = |letter: char| match letter {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '.' => letter,
        _ => ' ',
    };
    let name: String = instance.name.chars().map(plain).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(60).collect();
    let name = name.trim_matches([' ', '.']);
    match name.is_empty() {
        true => format!("moru {}.zip", meant.language),
        false => format!("{name} {}.zip", meant.language),
    }
}

async fn by_files(
    launcher: &Launcher,
    site: &WebClient,
    instance: &Instance,
    meant: &Meant,
    cancel: &CancellationToken,
) -> Result<(), Kept> {
    let folder = launcher.home(&instance.id)?.join(SHARED);
    fs::create_dir_all(&folder)?;
    let folder = tempfile::tempdir_in(&folder)?;
    let get = async |wanted: bool, kind: PackArchive, name: &str| -> Result<_, Kept> {
        if !wanted {
            return Ok(None);
        }
        let path = folder.path().join(name);
        let mut file = tokio::fs::File::create(&path).await?;
        let size = site
            .pack_archive(&meant.id, kind, &mut file, cancel)
            .await?;
        Ok(size.map(|_| path))
    };
    let name = file_name(instance, meant);
    let resource_pack = get(meant.has_resource_pack, PackArchive::ResourcePack, &name).await?;
    let replaces = meant.replaces(here(instance), &instance.game);
    let overrides = get(replaces, PackArchive::Overrides, "overrides.zip").await?;
    if resource_pack.is_none() && overrides.is_none() {
        let why = "moru.gg has no files of it for this version";
        return Err(Kept::new(why, None));
    }
    // Where the game has never run, its options are ours to begin with.
    launcher.lay_options(instance).await?;
    let archives = Archives {
        resource_pack: resource_pack.as_deref(),
        overrides: overrides.as_deref(),
        fits: resource_pack
            .as_deref()
            .is_some_and(|pack| surely_fits(instance, pack)),
        language: Some(&meant.language),
    };
    let files = files_of(launcher, instance)?;
    match files.put(&archives, &instance.game) {
        Ok(put) => {
            let (id, count) = (&instance.id, put.files);
            log::info!("{id}: {count} files of its translation are in");
            let mut left_out = BTreeMap::<_, usize>::new();
            for file in put.left_out {
                *left_out.entry(file).or_default() += 1;
            }
            for (file, count) in left_out {
                log::info!("{id}: left out {count} of {file}");
            }
            keep_on(launcher, instance, &files.files(), true).await;
            Ok(())
        }
        Err(NotPut::Running) => Err(Kept::new("the game runs", Some(Obstacle::Game))),
        Err(NotPut::Failed(why)) => Err(Kept::new(why, None)),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    use moru_core::archive::{NewMember, write_zip};
    use moru_launcher::{Config, LoaderKind, LoaderVersion, Mangchi, Source, Version, WithMangchi};
    use serde_json::json;
    use translator::Came;

    use super::*;
    use crate::showing::ByMod;

    fn offer(version: &str, downloads: u64) -> Offer {
        Offer {
            id: format!("{version} {downloads}"),
            version: version.to_owned(),
            fits: None,
            downloads,
            lines: None,
            has_lock: false,
        }
    }

    fn pack(site: Site, project: Option<&str>) -> Instance {
        let mut pack = Instance::new("My pack", &Version::vanilla("1.20.1")).unwrap();
        pack.source = Some(Source {
            site,
            project: project.map(str::to_owned),
            version: None,
            name: "Prominence II: Hasturian Era".to_owned(),
            version_name: "v4.2.0".to_owned(),
        });
        pack
    }

    #[test]
    fn the_best_is_for_the_version_that_is_here() {
        let mut offers = [
            offer("4.3.0", 900),
            offer("1.20.1", 800),
            offer("3.9.0", 700),
            offer("V4.2.0", 5),
            offer("4.1.12", 10),
            offer("4.2.0hf", 60),
            offer("4.4.0", 100),
        ];
        order(&mut offers, "v4.2.0", "1.20.1");
        let versions: Vec<&str> = offers.iter().map(|offer| &*offer.version).collect();
        let right = [
            "4.2.0hf", "V4.2.0", "4.1.12", "3.9.0", "4.3.0", "4.4.0", "1.20.1",
        ];
        assert_eq!(versions, right);
    }

    #[test]
    fn a_pack_is_asked_for_by_its_number_wherever_it_is_from() {
        let number =
            |pack: &Instance| question(pack, "ko_kr").and_then(|asked| asked.curseforge_id);
        assert_eq!(
            number(&pack(Site::Modrinth, Some("EGs3lC8D"))),
            Some(466_901)
        );
        assert_eq!(
            number(&pack(Site::CurseForge, Some("936875"))),
            Some(936_875)
        );
        assert_eq!(number(&pack(Site::Ftb, Some("130"))), Some(1_373_378));
        // Another site can have the same number for something else.
        let unknown = question(&pack(Site::Modrinth, Some("130")), "ko_kr").unwrap();
        assert_eq!(unknown.curseforge_id, None);
        let name = unknown.modpack_name.unwrap();
        assert_eq!(name, "Prominence II: Hasturian Era");
    }

    #[test]
    fn nothing_is_asked_about_a_pack_of_ones_own() {
        let mut own = pack(Site::File, None);
        assert!(question(&own, "ko_kr").is_none());
        // Its file may have a number in it that no site has given.
        for (site, id) in [(Site::File, "7"), (Site::Ftb, "7"), (Site::CurseForge, "x")] {
            assert!(question(&pack(site, Some(id)), "ko_kr").is_none());
        }
        assert!(question(&pack(Site::Modrinth, None), "ko_kr").is_none());
        own.source = None;
        assert!(question(&own, "ko_kr").is_none());
    }

    #[test]
    fn overrides_only_go_where_they_were_made_for() {
        let meant = offer("4.2.0", 1).meant("ko_kr");
        assert!(meant.replaces("v4.2.0", "1.20.1"));
        assert!(!meant.replaces("v4.3.0", "1.20.1"));
        // Nobody has written down which it was.
        assert!(
            offer("unknown", 1)
                .meant("ko_kr")
                .replaces("v4.3.0", "1.20.1")
        );
        assert_eq!(
            file_name(&pack(Site::Modrinth, None), &meant),
            "My pack ko_kr.zip"
        );
    }

    const ONE: &str = "11111111-1111-4111-8111-111111111111";
    /// What the mod reads of it, and the name that has on the site.
    const WORDS: &str = r#"{"format":1,"mods":{},"shown":{}}"#;
    const SHA256: &str = "d0af534d691de3ebf531a3d783fbe9afd894e713d2597fe3803fcb456dce6733";
    const QUEST: &str = "config/ftbquests/quests/chapters/one.snbt";
    const ENGLISH: &str = "{\n\ttitle: \"Punch a tree\"\n}\n";
    const KOREAN: &str = "{\n\ttitle: \"나무를 쳐요\"\n}\n";

    fn zip(members: &[(&str, &str)]) -> Vec<u8> {
        let members = members.iter().map(|(name, data)| NewMember {
            name,
            data: data.as_bytes(),
            deflate: true,
        });
        write_zip(&members.collect::<Vec<_>>()).unwrap()
    }

    /// moru.gg on this computer, with one translation of a pack that has the mod `a`; `for_mod` says whether the mod has it too.
    fn moru_gg(for_mod: bool, language: &'static str) -> String {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", socket.local_addr().unwrap());
        let choices = json!({"format": 1, "modpacks": [
            {"files": [[0, SHA256, WORDS.len(), 1]], "marks": [], "mods": ["a"]},
        ], "packs": [
            {"id": ONE, "name": "Pack", "version": "1.0", "uploader": null, "by": "model", "date": "2026-12-01"},
        ]});
        let meta = r#"{"pack": {"pack_format": 15, "description": "x"}}"#;
        let words = format!("assets/a/lang/{language}.json");
        let pack = zip(&[("pack.mcmeta", meta), (&*words, r#"{"a.one": "하나"}"#)]);
        let overrides = zip(&[(QUEST, KOREAN)]);
        let at = origin.clone();
        let list = format!("/words/1.20.1/fabric/{language}/choices.json.gz");
        thread::spawn(move || {
            for stream in socket.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                let mut lines = BufReader::new(stream.try_clone().unwrap());
                lines.read_line(&mut line).unwrap();
                let mut header = String::new();
                while lines.read_line(&mut header).unwrap() > 2 {
                    header.clear();
                }
                let path = line.split(' ').nth(1).unwrap_or_default();
                let found = |body: &[u8]| (200, String::new(), body.to_vec());
                let (status, more, body) = match path {
                    _ if path == list && for_mod => found(choices.to_string().as_bytes()),
                    "/files/resource_pack" => found(&pack),
                    "/files/overrides" => found(&overrides),
                    _ if path == format!("/words/files/{SHA256}.json.gz") => {
                        found(WORDS.as_bytes())
                    }
                    _ => match path.split_once("/download?kind=") {
                        Some((_, kind)) => {
                            (302, format!("location: {at}/files/{kind}\r\n"), Vec::new())
                        }
                        None => (404, String::new(), Vec::new()),
                    },
                };
                let head = format!(
                    "HTTP/1.1 {status} x\r\n{more}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        origin
    }

    /// A pack with that translation in its files, in a launcher that has the mod.
    struct World {
        _root: tempfile::TempDir,
        launcher: Launcher,
        site: WebClient,
        id: String,
        language: &'static str,
    }

    impl World {
        async fn new(for_mod: bool) -> Self {
            Self::of(for_mod, "ko_kr").await
        }

        async fn of(for_mod: bool, language: &'static str) -> Self {
            let root = tempfile::tempdir().unwrap();
            let origin = moru_gg(for_mod, language);
            let jar = root.path().join("mangchi-1.jar");
            fs::write(&jar, "the mod").unwrap();
            let launcher = Launcher::new(Config {
                mangchi: Some(Mangchi {
                    jar,
                    files: None,
                    fonts: None,
                }),
                words: Some(format!("{origin}/words")),
                ..Config::new(root.path().join("moru"), "test")
            });
            let version = Version {
                game: "1.20.1".to_owned(),
                loader: Some(LoaderVersion {
                    kind: LoaderKind::Fabric,
                    version: "0.16.9".to_owned(),
                }),
            };
            let (launcher, pack) = (launcher.unwrap(), Instance::new("Pack", &version).unwrap());
            launcher.save(&pack).await.unwrap();
            let game = launcher.game_folder(&pack);
            fs::create_dir_all(game.join(QUEST).parent().unwrap()).unwrap();
            fs::create_dir_all(game.join("mods")).unwrap();
            fs::write(game.join(QUEST), ENGLISH).unwrap();
            fs::write(game.join("options.txt"), "lang:en_us\n").unwrap();
            let a = zip(&[
                (
                    "fabric.mod.json",
                    r#"{"schemaVersion": 1, "id": "a", "version": "1"}"#,
                ),
                ("assets/a/lang/en_us.json", r#"{"a.one": "One"}"#),
            ]);
            fs::write(game.join("mods/a.jar"), a).unwrap();
            let site = WebClient::new(&origin, "3.0.0-dev", None).unwrap();
            let world = Self {
                _root: root,
                launcher,
                site,
                id: pack.id,
                language,
            };
            let meant = Offer {
                id: ONE.to_owned(),
                version: "1.0".to_owned(),
                ..offer("1.0", 1)
            };
            write(
                &world.launcher,
                &world.id,
                &Note::wanted(meant.meant(language)),
            )
            .unwrap();
            let never = CancellationToken::new();
            put_in(&world.launcher, &world.site, &world.id, &never)
                .await
                .unwrap();
            world
        }

        async fn pack(&self) -> Instance {
            self.launcher.instance(&self.id).await.unwrap()
        }

        /// The mod comes or goes, and what is in there with it.
        async fn put_mod(&self, there: bool) {
            let ids = [self.id.clone()];
            self.launcher.answer_mangchi(&ids, there).await.unwrap();
            let never = CancellationToken::new();
            let settled = settle(
                &self.launcher,
                &self.site,
                None,
                &self.id,
                there,
                Some(self.language),
                &never,
            );
            settled.await.unwrap();
        }

        /// `(the mod is told of it, the game's own files have it)`: never both.
        async fn ways(&self) -> (bool, bool) {
            let pack = self.pack().await;
            let quest = self.launcher.game_folder(&pack).join(QUEST);
            let ways = (
                pack.choice.is_some(),
                fs::read_to_string(quest).unwrap() == KOREAN,
            );
            assert_eq!(pack.translations.is_empty(), pack.choice.is_none());
            assert_ne!(ways, (true, true));
            ways
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_was_put_in_goes_the_other_way_whenever_the_mod_comes_or_goes() {
        let world = World::new(true).await;
        assert_eq!(world.ways().await, (false, true));
        for _ in 0..2 {
            world.put_mod(true).await;
            assert_eq!(world.ways().await, (true, false));
            let game = world.launcher.game_folder(&world.pack().await);
            assert_eq!(fs::read_to_string(game.join(QUEST)).unwrap(), ENGLISH);
            assert_eq!(
                fs::read_to_string(game.join("options.txt")).unwrap(),
                "lang:en_us\n"
            );
            assert!(read(&world.launcher, &world.id).unwrap().meant.by_mod);
            world.put_mod(false).await;
            assert_eq!(world.ways().await, (false, true));
            assert!(!read(&world.launcher, &world.id).unwrap().meant.by_mod);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_translator_hears_which_files_are_of_a_translation_from_there() {
        let world = World::new(false).await;
        let game = world.launcher.game_folder(&world.pack().await);
        let by_mod = ByMod::new(world.launcher.clone());
        // It asks where it may wait.
        let told = tokio::task::spawn_blocking(move || {
            let who = by_mod.who_put(&game);
            [QUEST, "resourcepacks/Pack ko_kr.zip", "options.txt"].map(who)
        });
        let from_site = Some(Came::FromSite);
        assert_eq!(told.await.unwrap(), [from_site, from_site, None]);
    }

    /// Default Options switches off what isn't in its own list, the first time the game starts.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_translation_is_in_the_list_of_the_first_start_too() {
        let world = World::new(false).await;
        let game = world.launcher.game_folder(&world.pack().await);
        let list = game.join("config/defaultoptions-common.toml");
        let theirs = "defaultResourcePacks = [\"vanilla\", \"file/A.zip\"]\n";
        let with_ours = theirs.replace("]", ", \"file/Pack ko_kr.zip\"]");
        fs::write(&list, theirs).unwrap();
        let there = || fs::read_to_string(&list).unwrap();
        let never = CancellationToken::new();
        let settled = async || {
            let settled = settle(
                &world.launcher,
                &world.site,
                None,
                &world.id,
                false,
                None,
                &never,
            );
            settled.await.unwrap();
        };
        // One that an earlier moru has put in.
        settled().await;
        assert_eq!(there(), with_ours);
        take_out(&world.launcher, None, &world.id).await.unwrap();
        assert_eq!(there(), theirs);
        let put = put_in(&world.launcher, &world.site, &world.id, &never);
        put.await.unwrap();
        assert_eq!(there(), with_ours);
        // It has started.
        let journal = r#"{"journal": [{"id": "resource-packs"}]}"#;
        fs::write(game.join("defaultoptions.journal.json"), journal).unwrap();
        settled().await;
        assert_eq!(there(), theirs);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn whoever_takes_a_translation_is_still_asked_about_the_mod() {
        let world = World::new(true).await;
        assert_eq!(world.ways().await, (false, true));
        let stands = world.launcher.with_mangchi(&world.pack().await).await;
        assert_eq!(stands, WithMangchi::Unasked);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_game_goes_into_the_language_of_a_translation_either_way() {
        let world = World::of(true, "ja_jp").await;
        let game = world.launcher.game_folder(&world.pack().await);
        let options = || fs::read_to_string(game.join("options.txt")).unwrap();
        let starts_in = async |language: &str| {
            let speaks = world.launcher.speaks(&world.pack().await).await;
            speaks.starts_in(language)
        };
        for _ in 0..2 {
            // As files it also needs its resource pack switched on.
            assert!(options().starts_with("lang:ja_jp\n"));
            world.put_mod(true).await;
            // The mod is told, and the options are the person's again.
            assert_eq!(options(), "lang:en_us\n");
            assert!(starts_in("ja_jp").await);
            world.put_mod(false).await;
        }
        world.put_mod(true).await;
        undo(&world.launcher, None, &world.id).await.unwrap();
        assert!(starts_in("en_us").await);
        assert_eq!(world.pack().await.language, None);

        // A pack keeps the one somebody has chosen for it.
        let mut pack = world.pack().await;
        pack.language = Some("de_de".to_owned());
        world.launcher.save(&pack).await.unwrap();
        let mut meant = offer("1.0", 1).meant("ja_jp");
        (meant.id, meant.by_mod) = (ONE.to_owned(), true);
        write(&world.launcher, &world.id, &Note::wanted(meant)).unwrap();
        let never = CancellationToken::new();
        let put = put_in(&world.launcher, &world.site, &world.id, &never);
        put.await.unwrap();
        assert!(read(&world.launcher, &world.id).unwrap().is_in);
        assert!(starts_in("de_de").await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_the_mod_does_not_have_stays_in_the_files() {
        let world = World::new(false).await;
        world.put_mod(true).await;
        assert_eq!(world.ways().await, (false, true));
        assert!(read(&world.launcher, &world.id).unwrap().is_in);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_somebody_changed_stays_his_when_the_mod_comes() {
        let world = World::new(true).await;
        let quest = world.launcher.game_folder(&world.pack().await).join(QUEST);
        let his = KOREAN.replace("쳐요", "베어요");
        fs::write(&quest, &his).unwrap();
        world.put_mod(true).await;
        assert_eq!(fs::read_to_string(&quest).unwrap(), his);
        assert_eq!(world.ways().await, (true, false));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn one_chosen_among_those_the_mod_has_comes_as_files_without_it() {
        let world = World::new(true).await;
        undo(&world.launcher, None, &world.id).await.unwrap();
        world.put_mod(true).await;
        assert_eq!(world.ways().await, (false, false));
        let never = CancellationToken::new();
        let meant = offer("1.0", 1).meant("ko_kr");
        let meant = Meant {
            id: ONE.to_owned(),
            ..meant
        };
        let pack = world.pack().await;
        let chosen = choice(&world.launcher, &pack, &meant, &never)
            .await
            .unwrap();
        world
            .launcher
            .choose(&pack, chosen.as_ref(), None, &never)
            .await
            .unwrap();
        assert_eq!(world.ways().await, (true, false));
        world.put_mod(false).await;
        assert_eq!(world.ways().await, (false, true));
    }
}
