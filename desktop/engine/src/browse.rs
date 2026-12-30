//! Modpacks on Modrinth and CurseForge: those that fit what was asked for, and what is in the one somebody looks at.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{App, Context, Entity, SharedString};
use moru_browse::data::{self, Act, Found, Pack, Query, Sort, Source, State};
use moru_frame::{Desk, NoCurseForge, Site};
use moru_launcher::{
    self as launcher, Besides, CancellationToken, Channel, Error, GameKind, Instance, LoaderKind,
    Lots, Project, Release, Version,
};
use tokio::time::sleep;

use crate::{
    Ask, Changed, Engine, Gallery, Shows, connect,
    finding::{there, why_nothing},
    jobs::megabytes,
    shared, words,
};

/// How many are asked for at once.
const PAGE: usize = 40;
/// How long it is left alone once it didn't have more.
const PAUSE: Duration = Duration::from_secs(10);
/// How long nobody has typed for the words to be whole.
const TYPED: Duration = Duration::from_millis(250);

pub fn browse(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Catalog,
        Changed::Games,
        Changed::Network,
        Changed::Packs,
        Changed::Pictures,
    ];
    let gallery = engine.read(cx).gallery();
    let ask_again = |engine: Entity<Engine>, changed: &Changed, cx: &mut App| {
        if *changed == Changed::Network && !engine.read(cx).is_offline() {
            engine.update(cx, Engine::ask_catalog_again);
        }
    };
    cx.subscribe(engine, ask_again).detach();
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Browse {
            shows,
            ask,
            gallery,
        })
    })
}

struct Browse {
    shows: Shows<Shown>,
    ask: Ask,
    gallery: Gallery,
}

#[derive(PartialEq)]
struct Shown {
    has_choice: bool,
    query: Query,
    found: Arc<Found>,
    minecrafts: Arc<[SharedString]>,
    pictures: usize,
}

impl Source for Browse {
    fn has_choice(&self) -> bool {
        self.shows.now().has_choice
    }

    fn query(&self) -> Query {
        self.shows.now().query.clone()
    }

    fn found(&self) -> Arc<Found> {
        self.shows.now().found.clone()
    }

    fn minecrafts(&self) -> Arc<[SharedString]> {
        self.shows.now().minecrafts.clone()
    }

    fn picture(&self, name: &SharedString) -> Option<SharedString> {
        self.gallery.get(name)
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Look(query) => engine.look_for_packs(query, cx),
            Act::More => engine.look_for_more(cx),
            Act::LookInto(id) => engine.look_into_pack(id, false, cx),
            Act::Install(id) => engine.look_into_pack(id, true, cx),
        });
        None
    }
}

/// What there is on each site. Whoever goes back to one finds it as he left it.
#[derive(Default)]
pub(crate) struct Catalogs {
    /// The one that is looked at.
    site: Site,
    all: [Catalog; 2],
}

impl Catalogs {
    fn now(&self) -> &Catalog {
        &self.all[self.site as usize]
    }

    fn at(&mut self, site: Site) -> &mut Catalog {
        &mut self.all[site as usize]
    }
}

/// What was asked for last, and what came of it.
#[derive(Default)]
struct Catalog {
    query: Query,
    state: State,
    why: Option<NoCurseForge>,
    projects: Vec<Project>,
    /// The same ones as the screen shows them, without what changes while one looks at them.
    packs: Vec<Pack>,
    total: usize,
    /// How many of these have come. Not all of them are in the list.
    come: usize,
    is_asking: bool,
    /// Until when it isn't asked for more.
    tired: Option<Instant>,
    /// Whoever asks something else doesn't wait for the answer before.
    cancel: CancellationToken,
    looks: HashMap<SharedString, Look>,
}

/// What somebody found who looked into a pack.
enum Look {
    Looking {
        /// It is to be installed as soon as it is known which version there is.
        installs: bool,
    },
    Failed,
    Seen(Box<Seen>),
}

struct Seen {
    release: Release,
    version: Option<Version>,
    mods: usize,
    /// What it consists of itself, and what it runs on.
    own: Lots,
    besides: Option<Besides>,
    /// Whether people have shared a translation of it, and into which language that was asked.
    translated: Option<(String, bool)>,
}

impl Seen {
    /// All that has to come for it.
    fn whole(&self) -> Option<Lots> {
        Some(self.own + self.besides?.lots)
    }
}

fn shown(engine: &Engine, cx: &App) -> Shown {
    let (site, catalog) = (engine.catalogs.site, engine.catalogs.now());
    let here = engine.packs().iter().filter_map(|pack| {
        let source = pack.record.source.as_ref()?;
        let project = source.project.as_deref()?;
        (source.site == there(site)).then_some((project, pack))
    });
    let here: Vec<_> = here.collect();
    let into = engine.languages(cx).map(|languages| languages.to);
    let into = into.filter(|_| engine.translating.finds_shared());
    let packs = catalog.packs.iter();
    let packs = packs.map(|pack| catalog.offered(pack, &here, into.as_deref()));
    Shown {
        has_choice: engine.has_choice(site),
        query: catalog.query.clone(),
        found: Arc::new(Found {
            packs: packs.collect(),
            total: catalog.total,
            state: match catalog.state {
                // It may be the only one that is silent.
                State::Offline if site == Site::CurseForge && !engine.is_offline() => State::Failed,
                state => state,
            },
            why: catalog.why,
        }),
        minecrafts: engine.releases(),
        pictures: engine.gallery().count(),
    }
}

/// The versions somebody would play; snapshots only where there is nothing else.
fn played(games: &[String]) -> Vec<SharedString> {
    let is_release = |game: &str| {
        game.bytes()
            .all(|byte| byte == b'.' || byte.is_ascii_digit())
    };
    let any = games.iter().any(|game| is_release(game));
    let games = games.iter().filter(|game| !any || is_release(game));
    games.map(|game| game.clone().into()).collect()
}

/// Whether a pack with these loaders has the one that is asked for. CurseForge only promises to go by it where it is asked
/// for a version of the game as well.
fn runs_on(loaders: &[LoaderKind], query: &Query) -> bool {
    let asked = query.loader.as_ref();
    let asked = asked.filter(|_| query.minecraft.is_none() && !loaders.is_empty());
    let asked = asked.and_then(|name| LoaderKind::parse(name));
    asked.is_none_or(|loader| loaders.contains(&loader))
}

/// What the site says about a pack.
fn listed(project: &Project) -> Pack {
    let loaders = project.loaders.iter();
    Pack {
        id: project.id.clone().into(),
        name: project.name.clone().into(),
        author: project.author.clone().into(),
        minecraft: played(&project.games),
        loaders: loaders.map(|kind| kind.name().into()).collect(),
        art: project.cover.clone().map(Into::into),
        icon: project.icon.clone().map(Into::into),
        ..Pack::default()
    }
}

/// The version its maker would have everybody play: the newest finished one, if there is any.
pub(crate) fn best(mut releases: Vec<Release>) -> Option<Release> {
    let is_finished = |release: &Release| release.channel == Channel::Release;
    let at = releases.iter().position(is_finished).unwrap_or_default();
    (at < releases.len()).then(|| releases.swap_remove(at))
}

impl Engine {
    /// The versions of the game that aren't tries for the next one, the newest first.
    fn releases(&self) -> Arc<[SharedString]> {
        let games = self.games().into_iter().flat_map(|games| &games.versions);
        games
            .filter(|game| game.kind == GameKind::Release)
            .map(|game| game.id.clone().into())
            .collect()
    }

    fn look_for_packs(&mut self, query: Query, cx: &mut Context<Self>) {
        self.look_for_games(cx);
        let site = query.site;
        let has_moved = std::mem::replace(&mut self.catalogs.site, site) != site;
        let catalog = self.catalogs.at(site);
        if has_moved && catalog.query == query && catalog.has_answer() {
            return cx.emit(Changed::Catalog);
        }
        catalog.cancel.cancel();
        catalog.cancel = CancellationToken::new();
        let has_typed = catalog.query.words != query.words && !query.words.is_empty();
        catalog.query = query;
        catalog.state = State::Looking;
        catalog.tired = None;
        cx.emit(Changed::Catalog);
        let after = match has_typed && !has_moved {
            true => TYPED,
            false => Duration::ZERO,
        };
        self.ask_for_packs(0, after, cx);
    }

    fn look_for_more(&mut self, cx: &mut Context<Self>) {
        let catalog = self.catalogs.now();
        let is_tired = catalog.tired.is_some_and(|until| until > Instant::now());
        if !catalog.is_asking && !is_tired && catalog.come < catalog.total {
            self.ask_for_packs(catalog.come, Duration::ZERO, cx);
        }
    }

    fn ask_for_packs(&mut self, from: usize, after: Duration, cx: &mut Context<Self>) {
        let site = self.catalogs.site;
        let catalog = self.catalogs.at(site);
        catalog.is_asking = true;
        let query = launcher::Query {
            words: catalog.query.words.trim().to_owned(),
            kind: launcher::Kind::Modpack,
            game: catalog.query.minecraft.as_ref().map(ToString::to_string),
            loader: catalog
                .query
                .loader
                .as_ref()
                .and_then(|name| LoaderKind::parse(name)),
            sort: match catalog.query.sort {
                Sort::Downloads => launcher::Sort::Downloads,
                Sort::Updated => launcher::Sort::Updated,
            },
            offset: from,
            limit: PAGE,
        };
        let (launcher, cancel) = (self.launcher.clone(), catalog.cancel.clone());
        let asked = cancel.clone();
        self.work(
            async move || {
                sleep(after).await;
                launcher.search(there(site), &query, &cancel).await
            },
            cx,
            move |engine, found, cx| {
                if let Err(error) = &found {
                    engine.met(error, cx);
                }
                if !asked.is_cancelled() {
                    engine.catalogs.at(site).take(from, found);
                    cx.emit(Changed::Catalog);
                }
            },
        );
    }

    /// The network is back: asks for what nobody could say.
    fn ask_catalog_again(&mut self, cx: &mut Context<Self>) {
        let site = self.catalogs.site;
        if !self.is_open(site) {
            return;
        }
        let catalog = self.catalogs.at(site);
        catalog.tired = None;
        if matches!(catalog.state, State::Offline | State::Failed) {
            let query = catalog.query.clone();
            self.look_for_packs(query, cx);
        }
        let looks = self.catalogs.now().looks.iter();
        let missed = looks.filter(|(_, look)| matches!(look, Look::Failed));
        let missed: Vec<_> = missed.map(|(id, _)| id.clone()).collect();
        for id in missed {
            self.look_into_pack(id, false, cx);
        }
    }

    /// Finds out what an installation of a pack would bring, and begins one if it `installs`.
    fn look_into_pack(&mut self, id: SharedString, installs: bool, cx: &mut Context<Self>) {
        let site = self.catalogs.site;
        self.look_into_pack_of(site, id, installs, cx);
    }

    fn look_into_pack_of(
        &mut self,
        site: Site,
        id: SharedString,
        installs: bool,
        cx: &mut Context<Self>,
    ) {
        let catalog = self.catalogs.at(site);
        let Some(project) = catalog.projects.iter().find(|project| project.id == *id) else {
            return;
        };
        match catalog.looks.get_mut(&id) {
            Some(Look::Seen(seen)) if installs => {
                let (project, release) = (project.clone(), seen.release.clone());
                let lots = seen.whole();
                self.install(project, &release, lots, cx);
                return;
            }
            Some(Look::Looking { installs: also }) => {
                *also |= installs;
                return cx.emit(Changed::Catalog);
            }
            Some(Look::Failed) | None => {}
            Some(Look::Seen(seen)) => {
                // moru.gg didn't answer before, or wasn't to be asked.
                if seen.translated.is_none() {
                    self.ask_who_translated(site, id, cx);
                }
                return;
            }
        }
        let project = project.clone();
        catalog.looks.insert(id.clone(), Look::Looking { installs });
        cx.emit(Changed::Catalog);
        let (launcher, languages) = (self.launcher.clone(), Self::game_languages(cx));
        let look = async move || {
            let cancel = CancellationToken::new();
            let releases = launcher.releases(project.site, &project.id, &cancel);
            let release = best(releases.await?).ok_or(Error::NoVersion { what: project.name })?;
            let inside = launcher.look_into(&release.item, &cancel).await?;
            let besides = match &inside.version {
                Some(version) => launcher.besides(version, &languages, &cancel).await.ok(),
                None => None,
            };
            Ok::<_, Error>(Seen {
                release,
                version: inside.version,
                mods: inside.mods,
                own: inside.lots,
                besides,
                translated: None,
            })
        };
        self.work(look, cx, move |engine, seen, cx| {
            let looks = &mut engine.catalogs.at(site).looks;
            let installs = matches!(looks.get(&id), Some(Look::Looking { installs: true }));
            match seen {
                Ok(seen) => {
                    looks.insert(id.clone(), Look::Seen(Box::new(seen)));
                    engine.ask_who_translated(site, id.clone(), cx);
                    if installs {
                        engine.look_into_pack_of(site, id, true, cx);
                    }
                }
                Err(error) => {
                    looks.insert(id, Look::Failed);
                    engine.met(&error, cx);
                    if installs {
                        engine.say(words::error(&error, cx), cx);
                    } else {
                        log::info!("a pack can't be looked into: {error}");
                    }
                }
            }
            cx.emit(Changed::Catalog);
        });
    }

    /// Whether people have shared a translation of a pack that somebody looks at. moru.gg answers for one pack at a time, so it
    /// isn't asked about all that are listed.
    fn ask_who_translated(&mut self, site: Site, id: SharedString, cx: &mut Context<Self>) {
        if !self.translating.finds_shared() {
            return;
        }
        let catalog = &self.catalogs.all[site as usize];
        let mut projects = catalog.projects.iter();
        let project = projects.find(|project| project.id == *id);
        let (Some(project), Some(languages)) = (project, self.languages(cx)) else {
            return;
        };
        let Some(record) = catalog.as_if_here(project) else {
            return;
        };
        let Some(question) = shared::question(&record, &languages.to) else {
            return;
        };
        let web = self.site.clone();
        let ask = async move || {
            let cancel = CancellationToken::new();
            let offers = shared::offers(&web, &question, &record, &cancel).await;
            offers.map(|offers| (languages.to, !offers.is_empty()))
        };
        self.work(ask, cx, move |engine, answer, cx| match answer {
            Ok(answer) => {
                let looks = &mut engine.catalogs.at(site).looks;
                if let Some(Look::Seen(seen)) = looks.get_mut(&id) {
                    seen.translated = Some(answer);
                    cx.emit(Changed::Catalog);
                }
            }
            Err(error) => log::info!("nobody says whether {id} is translated: {error}"),
        });
    }
}

impl Catalog {
    /// Whether what was asked for last is there, or on its way.
    fn has_answer(&self) -> bool {
        self.is_asking || (self.state == State::Here && !self.projects.is_empty())
    }

    /// What the record of a pack would say that somebody has looked into.
    fn as_if_here(&self, project: &Project) -> Option<Instance> {
        let Some(Look::Seen(seen)) = self.looks.get(&*project.id) else {
            return None;
        };
        let mut record = Instance::new(&project.name, seen.version.as_ref()?).ok()?;
        record.source = Some(launcher::Source {
            site: project.site,
            project: Some(project.id.clone()),
            version: seen.release.item.version.clone(),
            name: project.name.clone(),
            version_name: seen.release.name.clone(),
        });
        Some(record)
    }

    /// A pack as it stands in the list right now. `here` are those on this computer, by what the site calls them, and
    /// `into` is the language packs are translated into.
    fn offered(&self, pack: &Pack, here: &[(&str, &crate::Pack)], into: Option<&str>) -> Pack {
        let mut pack = pack.clone();
        for (_, here) in here.iter().filter(|(project, _)| **project == *pack.id) {
            match here.is_new() {
                true => pack.coming = true,
                false => pack.installed = Some(here.id().to_owned().into()),
            }
        }
        match self.looks.get(&pack.id) {
            Some(Look::Looking { installs }) => pack.coming |= installs,
            Some(Look::Failed) => pack.is_closed = true,
            Some(Look::Seen(seen)) => {
                pack.version = Some(seen.release.name.clone().into());
                pack.mods = u32::try_from(seen.mods).ok();
                let own = megabytes(seen.own.bytes());
                let whole = seen.whole().map(|lots| megabytes(lots.bytes()));
                (pack.size_mb, pack.whole_mb) = (Some(own), whole);
                // Rounded each for itself, the parts could be more than the whole that is written below them.
                pack.besides = whole.map(|whole| data::Besides {
                    megabytes: whole.saturating_sub(own),
                    with_game: true,
                });
                let answer = seen.translated.as_ref();
                let answer = answer.filter(|(of, _)| Some(&**of) == into);
                pack.is_translated = answer.map(|(_, is_translated)| *is_translated);
            }
            None => {}
        }
        pack
    }

    fn take(&mut self, from: usize, found: Result<launcher::Found, Error>) {
        self.is_asking = false;
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                log::info!("{} doesn't answer: {error}", self.query.site.name());
                if from > 0 {
                    self.tired = Some(Instant::now() + PAUSE);
                } else {
                    self.why = why_nothing(self.query.site, &error);
                    self.state = match error {
                        Error::Offline { .. } => State::Offline,
                        _ => State::Failed,
                    };
                }
                return;
            }
        };
        self.state = State::Here;
        self.total = found.total;
        self.come = from + found.projects.len();
        if from == 0 {
            self.projects.clear();
            self.packs.clear();
        }
        let before = self.projects.len();
        for project in found.projects {
            // The list moves while one goes through it: the last one before may be the first one now.
            let is_new = !self.projects.iter().any(|there| there.id == project.id);
            if is_new && runs_on(&project.loaders, &self.query) {
                self.packs.push(listed(&project));
                self.projects.push(project);
            }
        }
        if before == self.projects.len() {
            self.total = self.come;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_listed_with_versions_one_plays() {
        let games = |all: &[&str]| {
            let all: Vec<String> = all.iter().map(ToString::to_string).collect();
            played(&all)
        };
        assert_eq!(games(&["1.21.1", "24w14a", "1.20.1"]), ["1.21.1", "1.20.1"]);
        assert_eq!(games(&["24w14a"]), ["24w14a"]);
    }

    #[test]
    fn a_failure_leaves_what_is_there_unless_it_is_the_first() {
        let offline = || Err(Error::Offline { host: "x".into() });
        let mut catalog = Catalog {
            total: 90,
            come: 40,
            ..Catalog::default()
        };
        catalog.take(40, offline());
        assert_eq!((catalog.state, catalog.total), (State::Here, 90));
        assert!(catalog.tired.is_some());
        catalog.take(0, offline());
        assert_eq!(catalog.state, State::Offline);
    }

    #[test]
    fn a_pack_of_another_loader_is_left_out() {
        let query = Query {
            loader: Some("Fabric".into()),
            ..Query::default()
        };
        let (forge, fabric) = (LoaderKind::Forge, LoaderKind::Fabric);
        assert!(!runs_on(&[forge], &query));
        assert!(runs_on(&[forge, fabric], &query));
        // An old one, of which nobody says it.
        assert!(runs_on(&[], &query));
        assert!(runs_on(&[forge], &Query::default()));
    }
}
