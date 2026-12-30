//! Making a pack: what there is to choose from, and the one that is being made.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{App, Context, Entity, SharedString};
use moru_create::data::{Act, Choices, Kind, Loader, Plan, Source, Trouble, Work};
use moru_frame::Desk;
use moru_launcher::{Error, GameKind, LoaderKind, LoaderVersion, Version};

use crate::{Ask, Changed, Engine, JobId, Progress, Shows, connect};

/// What most packs are made for. The newest release comes among them.
const USUAL: [&str; 4] = ["1.21.1", "1.20.1", "1.19.2", "1.18.2"];
/// The place of the newest release.
const NEWEST: usize = 2;
/// For so long it is said that something is done; whoever comes to the screen later does it once more.
pub(crate) const SAID: Duration = Duration::from_secs(1);

/// The pack that is being made.
pub(crate) struct Making {
    job: JobId,
    java: u32,
}

#[derive(PartialEq)]
struct Shown {
    choices: Arc<Choices>,
    /// By the version of the game.
    loaders: HashMap<String, Arc<[Loader]>>,
}

pub fn create(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Games, Changed::Packs, Changed::Work];
    connect::<dyn Source, _>(engine, cx, of, show, |shows, ask| {
        Box::new(Create { shows, ask })
    })
}

struct Create {
    shows: Shows<Shown>,
    ask: Ask,
}

impl Source for Create {
    fn choices(&self) -> Arc<Choices> {
        let shown = self.shows.now();
        if shown.choices.minecraft.is_empty() {
            self.ask.of(Engine::look_for_games);
        }
        shown.choices.clone()
    }

    fn loaders(&self, minecraft: &str) -> Option<Arc<[Loader]>> {
        let shown = self.shows.now();
        let loaders = shown.loaders.get(minecraft).cloned();
        if loaders.is_none() {
            let minecraft = minecraft.to_owned();
            self.ask
                .of(move |engine, cx| engine.look_for_loaders(&minecraft, cx));
        }
        loaders
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Make(plan) => engine.make_what_was_planned(plan, cx),
            Act::Retry => match &engine.making {
                Some(making) => engine.resume(making.job, cx),
                None => engine.retry_games(cx),
            },
        });
        None
    }
}

impl Engine {
    fn make_what_was_planned(&mut self, plan: Plan, cx: &mut Context<Self>) {
        let game = self.games().and_then(|games| games.get(&plan.minecraft));
        let java = game.map_or(21, moru_launcher::Game::java);
        let version = Version {
            game: plan.minecraft.into(),
            loader: plan.loader.map(|loader| LoaderVersion {
                kind: match loader.kind {
                    Kind::Fabric => LoaderKind::Fabric,
                    Kind::Forge => LoaderKind::Forge,
                    Kind::NeoForge => LoaderKind::NeoForge,
                    Kind::Quilt => LoaderKind::Quilt,
                },
                version: loader.version.into(),
            }),
        };
        let job = self.make(plan.name.into(), version, cx);
        self.making = Some(Making { job, java });
        cx.emit(Changed::Work);
    }

    /// The pack that was being made is among the packs.
    pub(crate) fn has_made(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(making) = &self.making else { return };
        if self.job(making.job).is_none_or(|job| job.pack != id) {
            return;
        }
        let job = making.job;
        self.has_java(making.java, cx);
        cx.emit(Changed::Work);
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(SAID).await;
            let forget = |engine: &mut Self, cx: &mut Context<Self>| {
                if engine
                    .making
                    .as_ref()
                    .is_some_and(|making| making.job == job)
                {
                    engine.making = None;
                    engine.forget(job, cx);
                }
            };
            engine.update(cx, forget).ok();
        })
        .detach();
    }
}

fn show(engine: &Engine, _: &App) -> Shown {
    let games = engine.games();
    let versions = games.map(|games| &games.versions[..]).unwrap_or_default();
    let loaders = versions
        .iter()
        .filter_map(|game| Some((game.id.clone(), engine.about_game(&game.id)?)))
        .map(|(game, about)| (game, about.loaders.iter().filter_map(loader).collect()))
        .collect();
    Shown {
        choices: Arc::new(Choices {
            minecraft: games.map(|games| minecraft(games)).unwrap_or_default(),
            work: work(engine),
        }),
        loaders,
    }
}

/// The usual ones first, then all others with the newest first. Snapshots are for nobody who asks for a pack here.
fn minecraft(games: &moru_launcher::Games) -> Vec<SharedString> {
    let mut usual = USUAL.to_vec();
    let newest = &*games.latest.release;
    if !usual.contains(&newest) {
        usual.insert(NEWEST, newest);
    }
    let first = usual.iter().filter_map(|id| games.get(id));
    let rest = games.versions.iter().filter(|game| {
        let is_release = game.kind == GameKind::Release;
        is_release && !usual.contains(&&*game.id)
    });
    first
        .chain(rest)
        .map(|game| game.id.clone().into())
        .collect()
}

/// None where it doesn't exist for this version of the game.
fn loader(loader: &moru_launcher::Loader) -> Option<Loader> {
    let advised = loader.recommended.as_ref();
    Some(Loader {
        kind: match loader.kind {
            LoaderKind::Fabric => Kind::Fabric,
            LoaderKind::Forge => Kind::Forge,
            LoaderKind::NeoForge => Kind::NeoForge,
            LoaderKind::Quilt => Kind::Quilt,
        },
        version: advised.or(loader.versions.first())?.clone().into(),
    })
}

fn work(engine: &Engine) -> Work {
    let failed = |error: &Error| Work::Failed {
        why: match error {
            Error::Offline { .. } | Error::Busy { .. } => Trouble::Offline,
            Error::DiskFull { .. } => Trouble::NoRoom,
            _ => Trouble::Broken,
        },
        details: error.to_string().into(),
    };
    let making = engine.making.as_ref();
    let job = making.and_then(|making| engine.job(making.job));
    let Some(job) = job else {
        return engine
            .games_trouble()
            .map_or(Work::None, |error| failed(error));
    };
    match &job.progress {
        // What it needs goes on coming wherever somebody is.
        _ if engine.pack(&job.pack).is_some() => Work::Made(job.pack.clone()),
        Progress::Failed(error) => failed(error),
        _ => Work::Making,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_packs_are_made_for_comes_first_and_the_newest_release_with_it() {
        let game = |id: &str, kind: &str| {
            serde_json::json!({
                "id": id, "type": kind, "releaseTime": "2025-12-20T00:00:00+00:00", "url": "", "sha1": "",
            })
        };
        let games = serde_json::json!({
            "latest": { "release": "26.4.1", "snapshot": "26.5-snapshot-1" },
            "versions": [
                game("26.5-snapshot-1", "snapshot"),
                game("26.4.1", "release"),
                game("1.21.4", "release"),
                game("1.21.1", "release"),
                game("1.20.1", "release"),
            ],
        });
        let shown = minecraft(&serde_json::from_value(games).unwrap());
        assert_eq!(shown, ["1.21.1", "1.20.1", "26.4.1", "1.21.4"]);
    }
}
