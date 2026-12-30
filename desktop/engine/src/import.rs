//! Bringing in what is there already: packs of other launchers, and files from anywhere.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Context, Entity, SharedString};
use moru_frame::{Desk, NoCurseForge};
use moru_import::data::{Act, Found, Pack as Row, Refusal, Shelf, Source, Way};
use moru_launcher::{CancellationToken, Error, Launcher, Pack, Site, Theirs, Version};

use crate::{
    Ask, Changed, Engine, Job, Shows, connect,
    dressing::shown_there,
    elsewhere::take_in,
    look::{self, Picture},
    pictures::Getter,
    words,
};

/// What was given here.
#[derive(Default)]
pub(crate) struct Importing {
    given: Vec<Given>,
    /// How many files are being looked into.
    looks: usize,
    /// Why something that was given isn't there.
    refused: Option<(Refusal, String)>,
}

struct Given {
    /// What it turned out to be, 「Prism Launcher ZIP」.
    kind: &'static str,
    row: Row,
    thing: Thing,
}

/// Something that can become a pack here.
enum Thing {
    Theirs(Arc<Theirs>),
    /// Out of a file.
    Pack(Arc<Pack>),
}

pub fn import(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Elsewhere, Changed::Import, Changed::Network];
    connect::<dyn Source, _>(engine, cx, of, found, |shows, ask| {
        Box::new(Import { shows, ask })
    })
}

struct Import {
    shows: Shows<Found>,
    ask: Ask,
}

impl Source for Import {
    fn found(&self) -> Arc<Found> {
        self.shows.now()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Begin(paths) => {
                engine.importing.given.clear();
                engine.look_into(paths, cx);
            }
            Act::Look(paths) => engine.look_into(paths, cx),
            Act::Import { packs, way } => engine.bring_in(&packs, way, cx),
        });
        None
    }
}

/// What a file or a folder has in it.
async fn open(launcher: &Launcher, path: &Path) -> Result<Vec<Given>, Error> {
    if path.is_dir() {
        let found = launcher.elsewhere(&[path.to_owned()]).await?;
        let mut packs = found.packs;
        packs.retain(|theirs| theirs.place.home.starts_with(path) || theirs.place.game == path);
        if packs.is_empty() {
            return Err(Error::Unreadable {
                what: path.display().to_string(),
                why: "no pack of any launcher".to_owned(),
            });
        }
        let given = packs.into_iter().map(|theirs| Given {
            kind: theirs.place.launcher.name(),
            row: Row {
                is_given: true,
                ..row(&theirs)
            },
            thing: Thing::Theirs(Arc::new(theirs)),
        });
        return Ok(given.collect());
    }
    let pack = open_file(launcher, path).await?;
    let is_modrinth = path.extension().is_some_and(|name| name == "mrpack");
    let (minecraft, loader) = runs_on(&pack.version);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(vec![Given {
        kind: match pack.source.site {
            _ if is_modrinth => "Modrinth .mrpack",
            Site::CurseForge => "CurseForge ZIP",
            _ => "Prism Launcher ZIP",
        },
        row: Row {
            id: path.to_string_lossy().into_owned().into(),
            name: name.into_owned().into(),
            minecraft,
            loader,
            is_given: true,
            is_archive: true,
        },
        thing: Thing::Pack(Arc::new(pack)),
    }])
}

/// The pack in a file of another launcher, or of a site.
pub(crate) async fn open_file(launcher: &Launcher, path: &Path) -> Result<Pack, Error> {
    let cancel = CancellationToken::new();
    let mut pack = launcher.open_file(path, &cancel).await?;
    launcher.recognize(&mut pack, &cancel).await;
    Ok(pack)
}

/// Why nothing came of the file at `path`. Of all there is in one, only the numbers of CurseForge's have to be asked for.
fn refusal(error: &Error, path: PathBuf) -> Refusal {
    match words::no_curseforge(error) {
        Some(NoCurseForge::Closed) => Refusal::CurseForgeArchive,
        Some(why) => Refusal::NoAnswer(why, path),
        None if matches!(error, Error::Unreadable { .. }) => Refusal::NotAPack,
        None => Refusal::Broken,
    }
}

fn row(theirs: &Theirs) -> Row {
    let (minecraft, loader) = runs_on(&theirs.version);
    Row {
        id: theirs.place.home.to_string_lossy().into_owned().into(),
        name: theirs.name.clone().into(),
        minecraft,
        loader,
        ..Row::default()
    }
}

/// The version of the game, and the name of its loader if it has one.
fn runs_on(version: &Version) -> (SharedString, SharedString) {
    let loader = version.loader.as_ref();
    (
        version.game.clone().into(),
        loader.map_or("", |loader| loader.kind.name()).into(),
    )
}

/// Copies a pack into moru's own folder, with its worlds.
fn copy(theirs: Arc<Theirs>, pictures: Getter) -> Job {
    Job::new("", theirs.name.clone(), async move |worker| {
        let launcher = &worker.launcher;
        let copy = launcher.copy(&theirs, worker.tell(), &worker.cancel);
        let instance = copy.await?;
        // Nobody could be asked for it later: the copy is in no other launcher.
        match shown_there(&theirs, &pictures).await {
            Ok(Some(icon)) => look::give(launcher, &instance.id, &Picture::Icon, &icon),
            Ok(None) => {}
            Err(error) => log::info!("{} comes without its picture: {error}", instance.id),
        }
        worker.made(&instance.id);
        Ok(())
    })
    .download()
    .here()
}

impl Engine {
    /// Finds out what these are.
    pub(crate) fn look_into(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let importing = &mut self.importing;
        importing.refused = None;
        importing.looks += paths.len();
        cx.emit(Changed::Import);
        for path in paths {
            let launcher = self.launcher.clone();
            let look = async move || (open(&launcher, &path).await, path);
            self.work(look, cx, |engine, (opened, path), cx| {
                let importing = &mut engine.importing;
                importing.looks -= 1;
                match opened {
                    Ok(all) => {
                        let is_new =
                            |there: &Given| all.iter().all(|new| new.row.id != there.row.id);
                        importing.given.retain(is_new);
                        importing.given.extend(all);
                    }
                    Err(error) => {
                        importing.refused = Some((refusal(&error, path), error.to_string()));
                        engine.met(&error, cx);
                    }
                }
                cx.emit(Changed::Import);
            });
        }
    }

    /// These packs of other launchers, and of what was given. All that has to be copied or unpacked comes one after the
    /// other, among what is on its way.
    fn bring_in(&mut self, packs: &[SharedString], way: Way, cx: &mut Context<Self>) {
        let is_chosen = |row: &Row| packs.contains(&row.id);
        let given = std::mem::take(&mut self.importing.given);
        let given = given.into_iter().filter(|given| is_chosen(&given.row));
        let theirs = self.elsewhere();
        let theirs = theirs.iter().filter(|theirs| is_chosen(&row(theirs)));
        let theirs = theirs.cloned().map(Thing::Theirs);
        let all: Vec<_> = theirs.chain(given.map(|given| given.thing)).collect();
        let mut in_place = Vec::new();
        for thing in all {
            let job = match thing {
                Thing::Theirs(theirs) if way == Way::InPlace => {
                    in_place.push(theirs);
                    continue;
                }
                Thing::Theirs(theirs) => copy(theirs, self.pictures.getter()),
                Thing::Pack(pack) => self.unpack(pack.source.name.clone(), pack, cx),
            };
            let job = job.made(|engine, id, cx| engine.find_out_about(vec![id.to_owned()], cx));
            self.begin(job, cx);
        }
        if !in_place.is_empty() {
            self.use_in_place(in_place, cx);
        }
        cx.emit(Changed::Import);
    }

    /// Most of them are among the packs already: those of launchers that are found by themselves.
    fn use_in_place(&mut self, theirs: Vec<Arc<Theirs>>, cx: &mut Context<Self>) {
        let count = theirs.len();
        let places = self.packs().iter();
        let places = places.filter_map(|pack| pack.record.place.as_ref());
        let here: HashSet<&Path> = places.map(|place| &*place.home).collect();
        let is_new = |theirs: &Arc<Theirs>| !here.contains(&*theirs.place.home);
        let new: Vec<_> = theirs.into_iter().filter(is_new).collect();
        let launcher = self.launcher.clone();
        let link = async move || {
            let mut linked = Vec::with_capacity(new.len());
            for theirs in &new {
                linked.push(take_in(&launcher, theirs).await?);
            }
            Ok::<_, Error>(linked)
        };
        self.work(link, cx, move |engine, linked, cx| match linked {
            Ok(linked) => engine.add_packs(linked, cx, move |engine, cx| {
                engine.say(words::brought_in(count, cx), cx);
            }),
            Err(error) => engine.say(words::error(&error, cx), cx),
        });
    }
}

fn found(engine: &Engine, _: &App) -> Found {
    let mut shelves: Vec<Shelf> = Vec::new();
    let mut put =
        |name: &'static str, row: Row| match shelves.iter_mut().find(|shelf| shelf.name == name) {
            Some(shelf) => shelf.packs.push(row),
            None => shelves.push(Shelf {
                name: name.into(),
                packs: vec![row],
            }),
        };
    let Importing {
        given,
        looks,
        refused,
    } = &engine.importing;
    for given in given {
        put(given.kind, given.row.clone());
    }
    let is_given = |row: &Row| given.iter().any(|given| given.row.id == row.id);
    for theirs in engine.elsewhere() {
        let row = row(theirs);
        // A folder of a launcher that was looked through anyway.
        if !is_given(&row) {
            put(theirs.place.launcher.name(), row);
        }
    }
    Found {
        shelves,
        is_looking: *looks > 0,
        refused: refused.as_ref().map(|(why, details)| {
            let why = match why {
                Refusal::NoAnswer(why, file) => {
                    Refusal::NoAnswer(engine.by_now(*why), file.clone())
                }
                why => why.clone(),
            };
            (why, details.clone().into())
        }),
    }
}
