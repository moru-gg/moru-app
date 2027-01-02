//! Where a link on moru.gg has led: which pack and which translation it means, and getting both once somebody wants them.

use std::{cmp::Ordering, sync::Arc, time::Duration};

use gpui::{App, Context, Entity, SharedString};
use moru_frame::{Answer, Desk, NoCurseForge, Now, stage::Mark};
use moru_launcher::{
    self as launcher, CancellationToken, Channel, Door, Error, Item, Launcher, Link, LoaderKind,
    LoaderVersion, Lots, Project, Query, Release, Site, Theirs, Version, Written,
    has_curseforge_app, version_called, version_order,
};
use moru_open::data::{
    Act, App as TheirApp, File, Found, Inside, Mangchi, Nowhere, Opened, Put, Source, State,
    Translation,
};
use moru_web_client::{CurseForgeVersion, Published, PublishedBy, PublishedPack, WebClient};
use tokio::sync::watch;

use crate::{
    Ask, Changed, Engine, Job, JobId, Pack, Progress, Shows, connect, downloads,
    ground::spawn,
    home::art,
    jobs::megabytes,
    look::{self, Picture},
    play,
    shared::{self, Meant, Note},
    words,
};

const MB: u64 = 1024 * 1024;
/// How often it is looked again whether there is room by now, or the app.
const AGAIN: Duration = Duration::from_secs(3);
/// So many links are remembered.
const MOST: usize = 12;

const GET_APP: &str = "https://www.curseforge.com/download/app";
const GET_MORU: &str = "https://moru.gg/download-app";

pub fn open(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Links,
        Changed::Packs,
        Changed::Work,
        Changed::Pictures,
        Changed::Elsewhere,
    ];
    let ask_again = |engine: Entity<Engine>, changed: &Changed, cx: &mut App| {
        if *changed == Changed::Network && !engine.read(cx).is_offline() {
            engine.update(cx, Engine::follow_missed);
        }
    };
    cx.subscribe(engine, ask_again).detach();
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Screen { shows, ask })
    })
}

/// By the address of the link.
type Shown = Vec<(SharedString, Arc<Opened>)>;

struct Screen {
    shows: Shows<Shown>,
    ask: Ask,
}

impl Source for Screen {
    fn opened(&self, link: &str) -> Arc<Opened> {
        let shown = self.shows.now();
        if let Some((_, opened)) = shown.iter().find(|(address, _)| *address == link) {
            return opened.clone();
        }
        let link = link.to_owned();
        self.ask.of(move |engine, cx| engine.follow_link(&link, cx));
        Arc::default()
    }

    fn act(&mut self, link: &str, act: Act) -> Option<SharedString> {
        let link = link.to_owned();
        self.ask
            .of(move |engine, cx| engine.act_on_link(&link, act, cx));
        None
    }
}

/// The links somebody has opened, the last one first.
#[derive(Default)]
pub(crate) struct Links(Vec<Led>);

struct Led {
    address: SharedString,
    to: To,
    /// Whether the game starts as soon as everything is there.
    plays: bool,
    /// What was said about the mod here.
    mangchi: Answer,
    /// Of whatever is being found out for it.
    cancel: CancellationToken,
}

enum To {
    Looking,
    Offline,
    Nowhere(Nowhere),
    Pack(Box<Known>),
}

/// The pack a link means, and how it is to be had.
struct Known {
    translation: Option<Box<PublishedPack>>,
    about: About,
    /// None where the CurseForge app gets it.
    project: Option<Project>,
    site: Site,
    /// What the site calls it.
    id: String,
    /// The version the translation was made for, and the newest one if that is another.
    choices: Vec<Choice>,
    chosen: usize,
    room: Option<Short>,
    app: AtApp,
    job: Option<JobId>,
    /// What it is called here, once this link has brought it.
    pack: Option<String>,
}

struct About {
    name: SharedString,
    author: SharedString,
    icon: Option<String>,
    cover: Option<String>,
}

/// A version of it that can be had.
struct Choice {
    item: Item,
    name: SharedString,
    way: Way,
    /// Whether the translation was made for this one, as far as that can be told.
    is_meant: Option<bool>,
    look: Look,
}

enum Way {
    /// moru gets it itself.
    Site(Box<Release>),
    /// The CurseForge app does.
    App,
}

enum Look {
    NotYet,
    /// It couldn't be found out. It can be installed all the same.
    Failed,
    Seen(Box<Seen>),
}

#[derive(Clone, Default)]
struct Seen {
    version: Option<Version>,
    /// What it runs on, where the version of the loader isn't known.
    runs_on: SharedString,
    mods: Option<usize>,
    lots: Option<Lots>,
    besides: Option<launcher::Besides>,
    /// Whether the mod runs in it and has this translation.
    can_show: bool,
}

/// More would come than the disk has room for.
struct Short {
    needed: u64,
    free: u64,
    /// What moru could do without.
    cache: Option<u64>,
}

/// How it stands with the CurseForge app.
#[derive(Default)]
struct AtApp {
    is_there: bool,
    /// It was sent for the pack: so many of its files are there.
    at_work: Option<(usize, usize)>,
    cancel: CancellationToken,
}

/// Why nothing came of a link.
enum Missed {
    Gone,
    NoPack,
    Later,
    NoAnswer(&'static str),
    NoCurseForge(NoCurseForge),
    Offline(Error),
}

const MORU: &str = "moru.gg";

/// Somebody doesn't answer. It is his fault only if another one does.
async fn silent(launcher: &Launcher, who: &'static str, cancel: &CancellationToken) -> Missed {
    let query = Query {
        limit: 1,
        ..Query::default()
    };
    match launcher.search(Site::Modrinth, &query, cancel).await {
        Err(error @ Error::Offline { .. }) => Missed::Offline(error),
        _ => Missed::NoAnswer(who),
    }
}

async fn missed(
    launcher: &Launcher,
    site: Site,
    error: Error,
    cancel: &CancellationToken,
) -> Missed {
    log::info!("a link leads nowhere: {error}");
    match (&error, words::no_curseforge(&error)) {
        (Error::Refused { status: 404, .. }, _) => Missed::NoPack,
        (_, Some(why)) if why != NoCurseForge::Silent => Missed::NoCurseForge(why),
        _ => silent(launcher, words::site(site), cancel).await,
    }
}

/// Finds out what a link means.
async fn find(
    launcher: &Launcher,
    web: &WebClient,
    link: &Link,
    cancel: &CancellationToken,
) -> Result<Known, Missed> {
    let Link::Pack {
        site,
        project,
        translation,
    } = link
    else {
        return Err(Missed::Later);
    };
    let translation = async {
        let Some(id) = translation else {
            return Ok(None);
        };
        match web.published(id, cancel).await {
            Ok(Published::Here(pack)) => Ok(Some(pack)),
            Ok(Published::Unknown | Published::Gone) => Err(Missed::Gone),
            Err(error) => {
                log::info!("a translation can't be looked up: {error}");
                Err(silent(launcher, MORU, cancel).await)
            }
        }
    };
    let listed = async {
        let listed = launcher.project(*site, project, cancel).await?;
        let releases = launcher.releases(*site, &listed.id, cancel).await?;
        Ok((listed, releases))
    };
    let listed = async { Ok::<Result<_, Error>, _>(listed.await) };
    let (translation, listed) = tokio::try_join!(translation, listed)?;
    let (project, releases) = match listed {
        Ok(listed) => listed,
        Err(error) => match (translation, words::no_curseforge(&error)) {
            // What moru.gg knows is enough for the app.
            (Some(translation), Some(NoCurseForge::Closed)) => {
                return by_app(launcher, web, project, translation, cancel).await;
            }
            _ => return Err(missed(launcher, *site, error, cancel).await),
        },
    };
    let mut choices = of_site(translation.as_deref(), releases);
    let is_missing = choices.iter().all(|choice| choice.is_meant != Some(true));
    // Not every version goes to every site. CurseForge may have the very one.
    if let Some(pack) = translation.as_deref()
        && is_missing
        && *site != Site::CurseForge
        && let Some(own) = at_curseforge(launcher, web, pack, cancel).await
    {
        choices.insert(0, own);
    }
    if choices.is_empty() {
        return Err(Missed::NoPack);
    }
    let has_app = choices.iter().any(|choice| matches!(choice.way, Way::App));
    let is_there = has_app && has_curseforge_app();
    // What works here at once comes first.
    let chosen = match &choices[0].way {
        Way::App if !is_there => choices.len() - 1,
        _ => 0,
    };
    let cover = translation.as_ref().and_then(|pack| pack.cover.clone());
    Ok(Known {
        about: About {
            name: project.name.clone().into(),
            author: project.author.clone().into(),
            icon: project.icon.clone(),
            cover: cover.or(project.cover.clone()),
        },
        site: *site,
        id: project.id.clone(),
        project: Some(project),
        translation,
        choices,
        chosen,
        room: None,
        app: AtApp {
            is_there,
            ..AtApp::default()
        },
        job: None,
        pack: None,
    })
}

/// A pack that moru can't get: what moru.gg knows of it is enough to send the app for it.
async fn by_app(
    launcher: &Launcher,
    web: &WebClient,
    project: &str,
    translation: Box<PublishedPack>,
    cancel: &CancellationToken,
) -> Result<Known, Missed> {
    let Some(choice) = at_app(launcher, web, &translation, cancel).await else {
        return Err(silent(launcher, MORU, cancel).await);
    };
    let text = |text: Option<String>| text.unwrap_or_default().into();
    Ok(Known {
        about: About {
            name: translation.name.clone().into(),
            author: text(translation.author.clone()),
            icon: translation.icon.clone(),
            cover: translation.cover.clone(),
        },
        project: None,
        site: Site::CurseForge,
        id: project.to_owned(),
        translation: Some(translation),
        choices: vec![choice],
        chosen: 0,
        room: None,
        app: AtApp {
            is_there: has_curseforge_app(),
            ..AtApp::default()
        },
        job: None,
        pack: None,
    })
}

/// The versions a site has that come into question: the one the translation is for, and the newest for the same game.
fn of_site(translation: Option<&PublishedPack>, releases: Vec<Release>) -> Vec<Choice> {
    let is_for = |release: &Release, pack: &PublishedPack| {
        let mut games = release.games.iter();
        games.any(|game| pack.game_versions.contains(game))
    };
    let newest = |fits: &dyn Fn(&Release) -> bool| {
        let mut all = releases.iter().filter(|release| fits(release));
        let finished = all.clone().find(|one| one.channel == Channel::Release);
        finished.or(all.next()).cloned()
    };
    let newest = translation
        .and_then(|pack| newest(&|release| is_for(release, pack)))
        .or_else(|| newest(&|_| true));
    let own = translation
        .and_then(|pack| Release::called(&pack.modpack_version, &releases))
        .cloned();
    let mut all: Vec<Release> = own.into_iter().chain(newest).collect();
    all.dedup_by(|one, other| one.item == other.item);
    let all = all.into_iter();
    all.map(|release| Choice::of(release, translation))
        .collect()
}

impl Choice {
    /// One that moru gets itself.
    fn of(release: Release, translation: Option<&PublishedPack>) -> Self {
        Self {
            item: release.item.clone(),
            name: release.name.clone().into(),
            is_meant: translation.and_then(|pack| {
                let game = release.games.first().map_or("", |game| game);
                is_same(&pack.modpack_version, &release.name, game)
            }),
            way: Way::Site(Box::new(release)),
            look: Look::NotYet,
        }
    }
}

/// Whether two names mean one version. None where that can't be told.
fn is_same(one: &str, other: &str, game: &str) -> Option<bool> {
    version_order(one, other, game).map(|order| order == Ordering::Equal)
}

fn written(version: &CurseForgeVersion) -> Written<'_> {
    Written {
        name: &version.version,
        games: &version.minecraft_versions,
        is_finished: version.release_type == 1,
    }
}

/// The version of CurseForge's that the translation was made for. Where moru can't ask for it, the app gets it.
async fn at_curseforge(
    launcher: &Launcher,
    web: &WebClient,
    translation: &PublishedPack,
    cancel: &CancellationToken,
) -> Option<Choice> {
    let project = translation.curseforge.as_ref()?.project.to_string();
    match launcher.releases(Site::CurseForge, &project, cancel).await {
        Ok(all) => {
            let own = Release::called(&translation.modpack_version, &all)?;
            Some(Choice::of(own.clone(), Some(translation)))
        }
        Err(_) => at_app(launcher, web, translation, cancel).await,
    }
}

/// The version of CurseForge's that the translation was made for, or the newest there is.
async fn at_app(
    launcher: &Launcher,
    web: &WebClient,
    translation: &PublishedPack,
    cancel: &CancellationToken,
) -> Option<Choice> {
    let project = translation.curseforge.as_ref()?.project;
    let all = match web.curseforge_versions(project, cancel).await {
        Ok(all) => all,
        Err(error) => {
            log::info!("nobody says which versions {project} has: {error}");
            return None;
        }
    };
    let own = version_called(&translation.modpack_version, &all, written);
    let finished = || all.iter().find(|version| version.release_type == 1);
    let version = own.or_else(finished).or(all.first())?;
    let game = version.minecraft_versions.first()?;
    let loader = version.loader.as_deref().or(translation.loader.as_deref());
    let loader = loader.and_then(LoaderKind::parse);
    let seen = runs(launcher, translation, game, loader, cancel).await;
    Some(Choice {
        item: Item {
            site: Site::CurseForge,
            project: project.to_string(),
            version: Some(version.file_id.to_string()),
        },
        name: version.version.clone().into(),
        way: Way::App,
        is_meant: is_same(&translation.modpack_version, &version.version, game),
        look: Look::Seen(Box::new(seen)),
    })
}

/// What a pack of the app's needs beside it. Which version of its loader it takes only the app will know, so it is weighed with
/// the one that most would take.
async fn runs(
    launcher: &Launcher,
    translation: &PublishedPack,
    game: &str,
    loader: Option<LoaderKind>,
    cancel: &CancellationToken,
) -> Seen {
    let mut seen = Seen {
        runs_on: match loader {
            Some(loader) => format!("Minecraft {game} · {}", loader.name()).into(),
            None => format!("Minecraft {game}").into(),
        },
        ..Seen::default()
    };
    let Some(kind) = loader else { return seen };
    let all = launcher.loader(kind, game, cancel).await.ok();
    let Some(version) = all.and_then(|all| all.recommended) else {
        return seen;
    };
    let version = Version {
        game: game.to_owned(),
        loader: Some(LoaderVersion { kind, version }),
    };
    let languages = [translation.target_lang.clone()];
    seen.besides = launcher.besides(&version, &languages, cancel).await.ok();
    seen.can_show = can_show(launcher, Some(translation), &version, cancel).await;
    seen.version = Some(version);
    seen
}

/// Whether the mod runs in a pack, and has what was meant for it. While moru.gg hands out nothing for the mod, it hasn't.
async fn can_show(
    launcher: &Launcher,
    translation: Option<&PublishedPack>,
    version: &Version,
    cancel: &CancellationToken,
) -> bool {
    if !launcher.runs_mangchi(version) {
        return false;
    }
    let Some(translation) = translation else {
        return true;
    };
    let language = &translation.target_lang;
    let asked = launcher.can_show(&translation.id, version, language, cancel);
    asked.await.unwrap_or_else(|error| {
        log::info!("the mod has nothing to show: {error}");
        false
    })
}

/// What a version would bring.
async fn look_into(
    launcher: &Launcher,
    translation: Option<&PublishedPack>,
    languages: &[String],
    item: &Item,
    cancel: &CancellationToken,
) -> Result<Seen, Error> {
    let inside = launcher.look_into(item, cancel).await?;
    let mut seen = Seen {
        mods: Some(inside.mods),
        lots: Some(inside.lots),
        ..Seen::default()
    };
    if let Some(version) = inside.version {
        let loader = version.loader.as_ref();
        let loader = loader.map(|loader| format!(" · {} {}", loader.kind.name(), loader.version));
        let loader = loader.unwrap_or_default();
        seen.runs_on = format!("Minecraft {}{loader}", version.game).into();
        seen.besides = launcher.besides(&version, languages, cancel).await.ok();
        seen.can_show = can_show(launcher, translation, &version, cancel).await;
        seen.version = Some(version);
    }
    Ok(seen)
}

impl Seen {
    /// All that comes, as far as it is known.
    fn whole(&self) -> Lots {
        self.lots.unwrap_or_default() + self.besides.unwrap_or_default().lots
    }

    fn is_all_known(&self) -> bool {
        self.lots.is_some() && self.besides.is_some()
    }
}

impl Known {
    fn choice(&self) -> &Choice {
        &self.choices[self.chosen]
    }

    fn seen(&self) -> Option<&Seen> {
        match &self.choice().look {
            Look::Seen(seen) => Some(seen),
            Look::NotYet | Look::Failed => None,
        }
    }

    /// The pack here that is this one.
    fn here<'e>(&self, engine: &'e Engine) -> Option<&'e Pack> {
        if let Some(id) = &self.pack {
            return engine.pack(id);
        }
        // One of the versions may be from another site than the link.
        let is_it = |site: Site, project: &str| {
            let is_got = |choice: &Choice| {
                let item = matches!(choice.way, Way::Site(_)).then_some(&choice.item);
                item.is_some_and(|item| item.site == site && item.project == project)
            };
            site == self.site && project == self.id || self.choices.iter().any(is_got)
        };
        engine.packs().iter().find(|pack| {
            let source = pack.record.source.as_ref();
            let source = source.and_then(|source| Some((source.site, source.project.as_ref()?)));
            source.is_some_and(|(site, project)| is_it(site, project))
        })
    }

    /// The same among those of the CurseForge app.
    fn theirs<'e>(&self, engine: &'e Engine) -> Option<&'e Arc<Theirs>> {
        let of = &self.choice().item;
        engine.theirs().find(|theirs| {
            let source = theirs.source.as_ref();
            theirs.place.launcher == launcher::Other::CurseForge
                && source.is_some_and(|source| source.project.as_ref() == Some(&of.project))
        })
    }

    /// What is getting it.
    fn job<'e>(&self, engine: &'e Engine, pack: Option<&Pack>) -> Option<&'e Job> {
        let job = self.job.and_then(|job| engine.job(job));
        let job = job.or_else(|| {
            let id = pack?.id();
            engine.jobs().find(|job| job.is_download && job.pack == id)
        });
        job.filter(|job| !job.is_done())
    }

    fn meant(&self, answer: Answer) -> Option<Meant> {
        let pack = self.translation.as_deref()?;
        let can_show = self.seen().is_some_and(|seen| seen.can_show);
        Some(Meant::of(pack, can_show && answer.put))
    }
}

fn shown(engine: &Engine, cx: &App) -> Shown {
    let all = engine.links.0.iter();
    all.map(|led| (led.address.clone(), Arc::new(led.show(engine, cx))))
        .collect()
}

impl Led {
    fn show(&self, engine: &Engine, cx: &App) -> Opened {
        let known = match &self.to {
            To::Looking => return Opened::Looking,
            To::Offline => return Opened::Offline,
            To::Nowhere(why) => return Opened::Nowhere(why.clone()),
            To::Pack(known) => known,
        };
        // Before that every pack seems to be missing.
        if !engine.knows_packs() {
            return Opened::Looking;
        }
        let pack = known.here(engine);
        let is_whole = pack.is_some_and(|pack| !pack.is_new());
        let has_trouble = pack.is_some_and(|pack| pack.phase.went_wrong());
        if let Some(pack) = pack
            && is_whole
            && (has_trouble || known.pack.is_none() && known.job.is_none())
        {
            return Opened::Here(pack.id().to_owned().into());
        }
        let gallery = engine.gallery();
        let picture = |url: &Option<String>| url.as_ref().and_then(|url| gallery.get(url));
        let choice = known.choice();
        let seen = known.seen();
        let note = pack.and_then(|pack| pack.note.as_ref());
        let lots = seen.and_then(|seen| seen.lots);
        let besides = seen.and_then(|seen| seen.besides);
        let state = known.state(engine, pack, cx);
        Opened::Found(Box::new(Found {
            name: known.about.name.clone(),
            author: known.about.author.clone(),
            site: words::site(choice.item.site).into(),
            version: choice.name.clone(),
            icon: picture(&known.about.icon).map(|path| Mark { path, clear: false }),
            cover: picture(&known.about.cover).as_ref().map(art),
            pack: pack
                .filter(|_| is_whole)
                .map(|pack| pack.id().to_owned().into()),
            inside: Inside {
                mods: seen.and_then(|seen| u32::try_from(seen.mods?).ok()),
                pack_mb: lots.map(|lots| megabytes(lots.bytes())),
                runs_on: seen.map(|seen| seen.runs_on.clone()).unwrap_or_default(),
                game_mb: besides.map(|launcher::Besides { lots, .. }| {
                    megabytes(lots.game.bytes + lots.loader.bytes)
                }),
                java: besides.map(|besides| besides.java as u8),
                java_mb: besides.map(|besides| megabytes(besides.lots.java.bytes)),
                whole_mb: seen
                    .map(|seen| megabytes(seen.whole().bytes()))
                    .filter(|whole| *whole > 0),
            },
            versions: match &known.choices[..] {
                [own, newest] => Some([own.name.clone(), newest.name.clone()]),
                _ => None,
            },
            translation: known
                .translation
                .as_deref()
                .map(|translation| self.speaks(known, translation, note, is_whole)),
            mangchi: seen.filter(|seen| seen.can_show).and_then(|seen| {
                let asks = engine.asks_mangchi(seen.version.as_ref()?, cx);
                let decided = note.map(|note| note.meant.by_mod);
                Some(Mangchi {
                    answer: Answer {
                        put: decided.unwrap_or(!asks || self.mangchi.put),
                        always: self.mangchi.always,
                    },
                    asks,
                })
            }),
            plays: self.plays,
            state,
            closing: pack.and_then(|pack| pack.closing),
        }))
    }

    /// The translation, and what of it goes into the pack.
    fn speaks(
        &self,
        known: &Known,
        translation: &PublishedPack,
        note: Option<&Note>,
        is_whole: bool,
    ) -> Translation {
        let choice = known.choice();
        let meant = match note {
            Some(note) => Some(note.meant.clone()),
            None => known.meant(self.mangchi),
        };
        let files = meant.filter(|meant| !meant.by_mod).map(|meant| {
            let game = known.seen().and_then(|seen| seen.version.as_ref());
            let game = game.map_or("", |version| &version.game);
            let replaces = meant.replaces(&choice.name, game);
            let pack = meant.has_resource_pack.then_some(File::ResourcePack);
            let overrides = replaces.then_some(File::Overrides);
            pack.into_iter().chain(overrides).collect()
        });
        let reviews = translation.reviews.filter(|reviews| reviews.count > 0);
        let version = translation.modpack_version.trim();
        Translation {
            by: translation.uploader.clone().map(Into::into),
            is_by_hand: translation.by == PublishedBy::Hand,
            made_for: (choice.is_meant == Some(false) && !version.is_empty())
                .then(|| version.to_owned().into()),
            works: reviews.map(|reviews| {
                let works = reviews.works.min(reviews.count);
                ((works * 100 / reviews.count) as u8, reviews.count)
            }),
            files: files.unwrap_or_default(),
            put: match note {
                Some(note) if note.is_in => Put::Done,
                Some(note) if is_whole && note.trouble.is_some() => Put::Failed,
                _ => Put::NotYet,
            },
        }
    }
}

impl Known {
    fn state(&self, engine: &Engine, pack: Option<&Pack>, cx: &App) -> State {
        if let Some(job) = self.job(engine, pack) {
            return coming(engine, job, cx);
        }
        if let Some(pack) = pack.filter(|pack| !pack.is_new()) {
            return match pack.plays_since() {
                Some(since) => State::Running(play::clock(since)),
                None if pack.phase.is_on() => State::Starting(pack.starting()),
                None => State::Here,
            };
        }
        if matches!(self.choice().way, Way::App) {
            return State::App(match self.app.at_work {
                Some((done, of)) => TheirApp::Getting {
                    done: done as u32,
                    of: of as u32,
                },
                None if self.theirs(engine).is_some() => TheirApp::HasIt,
                None if self.app.is_there => TheirApp::Ready,
                None => TheirApp::Missing,
            });
        }
        match &self.room {
            Some(short) => State::NoRoom {
                needed_mb: megabytes(short.needed),
                free_mb: (short.free / MB) as u32,
                cache_mb: short.cache.map(|cache| (cache / MB) as u32),
            },
            None => State::Before,
        }
    }
}

/// How far a pack on its way is.
fn coming(engine: &Engine, job: &Job, cx: &App) -> State {
    let far = engine.far_of(job);
    match &job.progress {
        Progress::Waiting => State::Waiting,
        Progress::Paused => State::Paused(far),
        Progress::Failed(error) => match &**error {
            Error::WrongFile { url } => State::BadFile {
                file: downloads::file_of(url).to_owned().into(),
                far,
            },
            Error::DiskFull {
                need: Some(need),
                free,
                ..
            } => State::NoRoom {
                needed_mb: megabytes(*need),
                free_mb: (free / MB) as u32,
                cache_mb: None,
            },
            error => State::Failed {
                why: words::why(error, cx),
                far,
            },
        },
        Progress::Active if far.now == Some(Now::ForNetwork) => State::NoNetwork(far),
        Progress::Active | Progress::Done | Progress::Leaving => State::Getting(far),
    }
}

impl Engine {
    fn led_mut(&mut self, address: &str) -> Option<&mut Led> {
        self.links.0.iter_mut().find(|led| led.address == address)
    }

    fn known(&self, address: &str) -> Option<(&Led, &Known)> {
        let led = self.links.0.iter().find(|led| led.address == address)?;
        match &led.to {
            To::Pack(known) => Some((led, known)),
            To::Looking | To::Offline | To::Nowhere(_) => None,
        }
    }

    fn known_mut(&mut self, address: &str) -> Option<&mut Known> {
        match &mut self.led_mut(address)?.to {
            To::Pack(known) => Some(known),
            To::Looking | To::Offline | To::Nowhere(_) => None,
        }
    }

    /// Finds out what a link means, unless that is known. Nothing is fetched for it and no game starts.
    pub fn follow_link(&mut self, address: &str, cx: &mut Context<Self>) {
        // Who comes back to a pack that this link has brought finds its page.
        let known = self.known(address).map(|(_, known)| known);
        let is_whole = known.and_then(|known| known.here(self));
        if is_whole.is_some_and(|pack| !pack.is_new())
            && let Some(known) = self.known_mut(address)
        {
            (known.job, known.pack) = (None, None);
            return cx.emit(Changed::Links);
        }
        match self.led_mut(address).map(|led| &led.to) {
            Some(To::Looking | To::Pack(_)) => return,
            Some(To::Offline | To::Nowhere(_)) => {}
            None => {
                self.links.0.truncate(MOST - 1);
                let led = Led {
                    address: address.to_owned().into(),
                    to: To::Looking,
                    plays: true,
                    mangchi: Answer::default(),
                    cancel: CancellationToken::new(),
                };
                self.links.0.insert(0, led);
            }
        }
        self.look_up(address, cx);
    }

    /// Asks again for those that nobody could be asked for.
    fn follow_missed(&mut self, cx: &mut Context<Self>) {
        let all = self.links.0.iter();
        let missed = all.filter(|led| matches!(led.to, To::Offline));
        let missed: Vec<_> = missed.map(|led| led.address.clone()).collect();
        for address in missed {
            self.look_up(&address, cx);
        }
    }

    fn look_up(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some(led) = self.led_mut(address) else {
            return;
        };
        led.cancel.cancel();
        led.cancel = CancellationToken::new();
        let cancel = led.cancel.clone();
        let link = Link::parse(address);
        led.to = match link {
            Some(_) => To::Looking,
            None => To::Nowhere(Nowhere::Later),
        };
        cx.emit(Changed::Links);
        let Some(link) = link else { return };
        let (launcher, site, address) =
            (self.launcher.clone(), self.site.clone(), address.to_owned());
        let find = async move || {
            let found = find(&launcher, &site, &link, &cancel).await;
            (address, found, cancel)
        };
        self.work(find, cx, |engine, (address, found, cancel), cx| {
            if cancel.is_cancelled() {
                return;
            }
            let to = match found {
                Ok(known) => To::Pack(Box::new(known)),
                Err(Missed::Gone) => To::Nowhere(Nowhere::Gone),
                Err(Missed::NoPack) => To::Nowhere(Nowhere::NoPack),
                Err(Missed::Later) => To::Nowhere(Nowhere::Later),
                Err(Missed::NoAnswer(who)) => {
                    To::Nowhere(Nowhere::NoAnswer(words::no_answer(who, cx)))
                }
                Err(Missed::NoCurseForge(why)) => To::Nowhere(Nowhere::NoCurseForge(why)),
                Err(Missed::Offline(error)) => {
                    engine.met(&error, cx);
                    To::Offline
                }
            };
            let Some(led) = engine.led_mut(&address) else {
                return;
            };
            led.to = to;
            cx.emit(Changed::Links);
            engine.look_into_link(&address, cx);
            engine.wait_for_the_app(&address, cx);
        });
    }

    /// Finds out what each version would bring, the chosen one first.
    fn look_into_link(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some((led, known)) = self.known(address) else {
            return;
        };
        let is_new = |choice: &Choice| matches!(choice.look, Look::NotYet);
        let at = match is_new(known.choice()) {
            true => Some(known.chosen),
            false => known.choices.iter().position(is_new),
        };
        let Some(at) = at else {
            return self.weigh_link(address, cx);
        };
        let (item, translation) = (known.choices[at].item.clone(), known.translation.clone());
        let (launcher, cancel, address) = (
            self.launcher.clone(),
            led.cancel.clone(),
            address.to_owned(),
        );
        let languages = match &translation {
            Some(translation) => vec![translation.target_lang.clone()],
            None => Self::game_languages(cx),
        };
        let look = async move || {
            let translation = translation.as_deref();
            let seen = look_into(&launcher, translation, &languages, &item, &cancel).await;
            (address, item, seen)
        };
        self.work(look, cx, |engine, (address, item, seen), cx| {
            if let Err(error) = &seen {
                engine.met(error, cx);
                log::info!("a version can't be looked into: {error}");
            }
            let Some(known) = engine.known_mut(&address) else {
                return;
            };
            let choice = known.choices.iter_mut().find(|choice| choice.item == item);
            let Some(choice) = choice else { return };
            choice.look = match seen {
                Ok(seen) => Look::Seen(Box::new(seen)),
                Err(_) => Look::Failed,
            };
            cx.emit(Changed::Links);
            engine.look_into_link(&address, cx);
            engine.weigh_link(&address, cx);
        });
    }

    /// Looks whether there is room for what would come, and as long as there isn't, again and again.
    fn weigh_link(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some((_, known)) = self.known(address) else {
            return;
        };
        let is_wanted = known.job.is_none() && known.pack.is_none();
        let bytes = |seen: &Seen| seen.whole().bytes();
        let Some(needed) = known.seen().map(bytes).filter(|_| is_wanted) else {
            return;
        };
        let (launcher, address) = (self.launcher.clone(), address.to_owned());
        let weigh = async move || {
            let free = launcher.too_small_for(needed).await;
            let cache = match free {
                Some(_) => launcher.to_free().await.ok(),
                None => None,
            };
            let short = free.map(|free| Short {
                needed,
                free,
                cache: cache.map(|swept| swept.bytes).filter(|bytes| *bytes >= MB),
            });
            (address, short)
        };
        self.work(weigh, cx, move |engine, (address, short), cx| {
            let Some(known) = engine.known_mut(&address) else {
                return;
            };
            // Another version was chosen meanwhile, and is being weighed itself.
            if known.seen().map(bytes) != Some(needed) {
                return;
            }
            let is_short = short.is_some();
            if is_short || known.room.is_some() {
                known.room = short;
                cx.emit(Changed::Links);
            }
            if is_short {
                Self::later(address, cx, Self::weigh_link);
            }
        });
    }

    /// While the app is missing, somebody may be installing it.
    fn wait_for_the_app(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some((_, known)) = self.known(address) else {
            return;
        };
        let needs_it = known
            .choices
            .iter()
            .any(|choice| matches!(choice.way, Way::App));
        if known.app.is_there || !needs_it {
            return;
        }
        let address = address.to_owned();
        let look = async move || (address, has_curseforge_app());
        self.work(look, cx, |engine, (address, is_there), cx| {
            if !is_there {
                return Self::later(address, cx, Self::wait_for_the_app);
            }
            if let Some(known) = engine.known_mut(&address) {
                known.app.is_there = true;
                cx.emit(Changed::Links);
            }
        });
    }

    fn later(
        address: String,
        cx: &mut Context<Self>,
        then: fn(&mut Self, &str, &mut Context<Self>),
    ) {
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(AGAIN).await;
            engine
                .update(cx, |engine, cx| then(engine, &address, cx))
                .ok();
        })
        .detach();
    }

    fn act_on_link_job(
        &mut self,
        address: &str,
        act: fn(&mut Self, JobId, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let job = self.known(address).and_then(|(_, known)| {
            let job = known.job(self, known.here(self))?;
            Some(job.id)
        });
        if let Some(job) = job {
            act(self, job, cx);
        }
    }

    pub(crate) fn act_on_link(&mut self, address: &str, act: Act, cx: &mut Context<Self>) {
        let pack = self
            .known(address)
            .and_then(|(_, known)| known.here(self))
            .map(|pack| pack.id().to_owned());
        match act {
            Act::Look => self.follow_link(address, cx),
            Act::GetMoru => match self.newest() {
                Some(_) => self.renew(cx),
                None => cx.open_url(GET_MORU),
            },
            Act::Choose(version) => {
                if let Some(known) = self.known_mut(address)
                    && let Some(at) = known.choices.iter().position(|one| one.name == version)
                {
                    known.chosen = at;
                    known.room = None;
                    cx.emit(Changed::Links);
                    self.look_into_link(address, cx);
                }
            }
            Act::PlayAfter(plays) => {
                if let Some(led) = self.led_mut(address) {
                    led.plays = plays;
                    cx.emit(Changed::Links);
                }
            }
            Act::Mangchi(answer) => {
                if let Some(led) = self.led_mut(address) {
                    led.mangchi = answer;
                    cx.emit(Changed::Links);
                }
                if let Some(pack) = pack {
                    self.change_way(&pack, answer, cx);
                }
            }
            Act::Install => self.install_link(address, cx),
            Act::Pause => self.act_on_link_job(address, Self::pause, cx),
            Act::Resume => self.act_on_link_job(address, Self::resume, cx),
            Act::Cancel => {
                if let Some(known) = self.known_mut(address)
                    && known.app.at_work.take().is_some()
                {
                    known.app.cancel.cancel();
                    return cx.emit(Changed::Links);
                }
                self.act_on_link_job(address, Self::give_up, cx);
                if let Some(known) = self.known_mut(address) {
                    (known.job, known.pack) = (None, None);
                }
                cx.emit(Changed::Links);
            }
            Act::FreeUp => {
                let address = address.to_owned();
                self.make_room_then(cx, move |engine, cx| engine.weigh_link(&address, cx));
            }
            Act::PutTranslation => {
                if let Some(pack) = pack {
                    self.put_translation(&pack, cx);
                }
            }
            Act::GetApp => cx.open_url(GET_APP),
            Act::OpenApp => self.send_the_app(address, cx),
            Act::Link => {
                let known = self.known(address).map(|(_, known)| known);
                if let Some(theirs) = known.and_then(|known| known.theirs(self)).cloned() {
                    self.link_theirs(address, theirs, cx);
                }
            }
            Act::Play => {
                if let Some(pack) = pack {
                    self.play(&pack, Door::Title, cx);
                }
            }
            Act::Stop => {
                if let Some(pack) = pack {
                    self.stop(&pack, cx);
                }
            }
            Act::ForceStop => {
                if let Some(pack) = pack {
                    self.stop_by_force(&pack);
                }
            }
            Act::OpenLog => {
                if let Some(pack) = pack {
                    self.open_log(&pack, cx);
                }
            }
        }
    }

    fn install_link(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some((led, known)) = self.known(address) else {
            return;
        };
        let (Some(project), Way::Site(release)) = (&known.project, &known.choice().way) else {
            return;
        };
        if known.job.is_some() {
            return;
        }
        let version = known.seen().and_then(|seen| seen.version.as_ref());
        let asks = version.is_some_and(|version| self.asks_mangchi(version, cx));
        let can_show = known.seen().is_some_and(|seen| seen.can_show);
        let answer = (asks && can_show).then_some(led.mangchi);
        let meant = known.meant(answer.unwrap_or_default());
        let seen = known.seen().filter(|seen| seen.is_all_known());
        let lots = seen.map(Seen::whole);
        let (mut project, release) = (project.clone(), release.clone());
        project.cover.clone_from(&known.about.cover);
        let job = self.install_meant(project, &release, lots, answer, meant, cx);
        if let Some(known) = self.known_mut(address) {
            known.job = Some(job);
        }
        cx.emit(Changed::Links);
    }

    /// A pack is whole now. One that a link has brought is played, where that is wanted.
    pub(crate) fn has_come(&mut self, id: &str, cx: &mut Context<Self>) {
        let job = self.jobs().find(|job| job.pack == id).map(|job| job.id);
        let mut plays = false;
        for led in &mut self.links.0 {
            if let To::Pack(known) = &mut led.to
                && known.job.is_some()
                && known.job == job
            {
                (known.job, known.pack) = (None, Some(id.to_owned()));
                plays |= led.plays;
            }
        }
        cx.emit(Changed::Links);
        self.offer_mangchi(id, cx);
        if plays {
            self.play(id, Door::Title, cx);
        }
    }

    /// Has the CurseForge app get the pack, and waits until it is through.
    fn send_the_app(&mut self, address: &str, cx: &mut Context<Self>) {
        let also = self.settings.now().folders;
        let launcher = self.launcher.clone();
        let Some(known) = self.known_mut(address) else {
            return;
        };
        let item = known.choice().item.clone();
        let Some(link) = item.app_link().filter(|_| known.app.at_work.is_none()) else {
            return;
        };
        let cancel = CancellationToken::new();
        known.app.cancel = cancel.clone();
        known.app.at_work = Some((0, 0));
        cx.open_url(&link);
        cx.emit(Changed::Links);
        let (told, mut heard) = watch::channel((0, 0));
        let work = spawn(async move || {
            let tell = |done, of| {
                told.send_replace((done, of));
            };
            launcher.wait_for_app(&item, &also, &tell, &cancel).await
        });
        let address = address.to_owned();
        cx.spawn(async move |engine, cx| {
            while heard.changed().await.is_ok() {
                let now = *heard.borrow_and_update();
                let update = engine.update(cx, |engine, cx| {
                    if let Some(known) = engine.known_mut(&address)
                        && let Some(at_work) = &mut known.app.at_work
                        && *at_work != now
                    {
                        *at_work = now;
                        cx.emit(Changed::Links);
                    }
                });
                if update.is_err() {
                    return;
                }
            }
            let Ok(done) = work.await else { return };
            engine
                .update(cx, |engine, cx| match done {
                    Ok(theirs) => engine.link_theirs(&address, Arc::new(theirs), cx),
                    Err(Error::Cancelled) => {}
                    Err(error) => {
                        engine.say(words::error(&error, cx), cx);
                        if let Some(known) = engine.known_mut(&address) {
                            known.app.at_work = None;
                        }
                        cx.emit(Changed::Links);
                    }
                })
                .ok();
        })
        .detach();
    }

    /// Takes in the app's pack where it is, and puts in the translation that was meant.
    fn link_theirs(&mut self, address: &str, theirs: Arc<Theirs>, cx: &mut Context<Self>) {
        let Some((led, known)) = self.known(address) else {
            return;
        };
        let version = known.seen().and_then(|seen| seen.version.as_ref());
        let asks = version.is_some_and(|version| self.asks_mangchi(version, cx));
        let can_show = known.seen().is_some_and(|seen| seen.can_show);
        let answer = (asks && can_show).then_some(led.mangchi);
        let meant = known.meant(answer.unwrap_or_default());
        let language = meant.as_ref().map(|meant| meant.language.clone());
        let (launcher, site, address) =
            (self.launcher.clone(), self.site.clone(), address.to_owned());
        let link = async move || {
            let cancel = CancellationToken::new();
            let mut instance = launcher.link(&theirs).await?;
            if language.is_some() && instance.language != language {
                instance.language = language;
                launcher.save(&instance).await?;
            }
            if let Some(icon) = &theirs.icon {
                look::give(&launcher, &instance.id, &Picture::Icon, icon);
            }
            if let Some(answer) = answer {
                let ids = [instance.id.clone()];
                launcher.answer_mangchi(&ids, answer.put).await?;
                launcher.ready_mangchi(&instance.id, &cancel).await?;
            }
            if let Some(meant) = meant {
                shared::write(&launcher, &instance.id, &Note::wanted(meant))?;
                shared::put_in(&launcher, &site, &instance.id, &cancel).await?;
            }
            Ok::<_, Error>((address, instance.id))
        };
        self.work(link, cx, |engine, linked, cx| {
            let (address, id) = match linked {
                Ok(linked) => linked,
                Err(error) => return engine.say(words::error(&error, cx), cx),
            };
            engine.look_at_then(&id, cx, move |engine, id, cx| {
                let Some(known) = engine.known_mut(&address) else {
                    return;
                };
                known.app.at_work = None;
                known.pack = Some(id.to_owned());
                let (icon, cover) = (known.about.icon.clone(), known.about.cover.clone());
                let plays = engine.led_mut(&address).is_some_and(|led| led.plays);
                engine.dress(id, icon, cover, cx);
                cx.emit(Changed::Links);
                if plays {
                    engine.play(id, Door::Title, cx);
                }
            });
        });
    }

    /// Puts in what was meant for a pack and isn't in it, once more.
    pub(crate) fn put_translation(&mut self, id: &str, cx: &mut Context<Self>) {
        let (launcher, site, id) = (self.launcher.clone(), self.site.clone(), id.to_owned());
        let put = async move || {
            let cancel = CancellationToken::new();
            let put = shared::put_in(&launcher, &site, &id, &cancel).await;
            (id, put)
        };
        self.work(put, cx, |engine, (id, put), cx| {
            if let Err(error) = put {
                engine.say(words::error(&error, cx), cx);
            }
            engine.look_at(&id, cx);
        });
    }

    /// Changes over from the mod to a translation's files, or the other way. One that is still on its way only gets another note.
    fn change_way(&mut self, id: &str, answer: Answer, cx: &mut Context<Self>) {
        let is_new = self.pack(id).is_some_and(Pack::is_new);
        let (launcher, site, id) = (self.launcher.clone(), self.site.clone(), id.to_owned());
        let bench = self.bench();
        let change = async move || {
            let cancel = CancellationToken::new();
            let changed = async {
                let Some(note) = shared::read(&launcher, &id) else {
                    return Ok(());
                };
                if !note.meant.by_mod {
                    shared::take_out(&launcher, bench.as_ref(), &id).await?;
                }
                launcher
                    .answer_mangchi(std::slice::from_ref(&id), answer.put)
                    .await?;
                let meant = Meant {
                    by_mod: answer.put,
                    ..note.meant
                };
                shared::write(&launcher, &id, &Note::wanted(meant))?;
                match is_new {
                    true => Ok(()),
                    false => shared::put_in(&launcher, &site, &id, &cancel).await,
                }
            };
            let changed = changed.await;
            (id, changed)
        };
        self.work(change, cx, |engine, (id, changed), cx| {
            if let Err(error) = changed {
                engine.say(words::error(&error, cx), cx);
            }
            engine.look_at(&id, cx);
        });
    }
}
