//! The versions of the game, and of what makes it a game with mods, as far as somebody has asked for them.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use futures_util::future::join_all;
use gpui::Context;
use moru_launcher::{Amount, Besides, CancellationToken, Error, Loader, LoaderKind, Version};

use crate::{Changed, Engine};

/// In the order they are offered.
const LOADERS: [LoaderKind; 4] = [
    LoaderKind::Fabric,
    LoaderKind::NeoForge,
    LoaderKind::Forge,
    LoaderKind::Quilt,
];

#[derive(Default)]
pub(crate) struct Games {
    all: Option<Arc<moru_launcher::Games>>,
    /// By the version of the game.
    about: HashMap<String, About>,
    asked: HashSet<String>,
    /// Why something is missing.
    trouble: Option<Arc<Error>>,
}

/// What there is for a version of the game.
#[derive(Clone, Debug)]
pub struct About {
    /// Also those that have no version for it; not those whose own site didn't answer.
    pub loaders: Vec<Loader>,
    /// Which Java it runs on, and what would have to be downloaded.
    pub besides: Option<Besides>,
}

impl About {
    fn is_whole(&self) -> bool {
        self.loaders.len() == LOADERS.len() && self.besides.is_some()
    }
}

impl Engine {
    /// The newest first. None as long as they haven't come.
    pub fn games(&self) -> Option<&Arc<moru_launcher::Games>> {
        self.games.all.as_ref()
    }

    pub fn about_game(&self, game: &str) -> Option<&About> {
        self.games.about.get(game)
    }

    /// Why some of it hasn't come, if that is so.
    pub fn games_trouble(&self) -> Option<&Arc<Error>> {
        self.games.trouble.as_ref()
    }

    /// Asks once, and again after there was trouble.
    pub(crate) fn look_for_games(&mut self, cx: &mut Context<Self>) {
        if self.games.all.is_some() || !self.games.asked.insert(String::new()) {
            return;
        }
        let launcher = self.launcher.clone();
        let look = async move || launcher.games(&CancellationToken::new()).await;
        self.work(look, cx, |engine, games, cx| {
            match games {
                Ok(games) => engine.games.all = Some(Arc::new(games)),
                Err(error) => engine.miss_games(error, cx),
            }
            cx.emit(Changed::Games);
        });
    }

    fn miss_games(&mut self, error: Error, cx: &mut Context<Self>) {
        log::warn!("versions of the game: {error}");
        self.met(&error, cx);
        self.games.trouble = Some(Arc::new(error));
    }

    pub(crate) fn look_for_loaders(&mut self, game: &str, cx: &mut Context<Self>) {
        if !self.games.asked.insert(game.to_owned()) {
            return;
        }
        let (launcher, game) = (self.launcher.clone(), game.to_owned());
        let languages = Self::game_languages(cx);
        let look = async move || {
            let cancel = CancellationToken::new();
            let version = Version::vanilla(&*game);
            let loaders = LOADERS.map(|kind| launcher.loader(kind, &game, &cancel));
            let besides = launcher.besides(&version, &languages, &cancel);
            let (loaders, besides) = tokio::join!(join_all(loaders), besides);
            (game, loaders, besides)
        };
        self.work(look, cx, |engine, (game, all, besides), cx| {
            let mut loaders = Vec::with_capacity(all.len());
            for loader in all {
                match loader {
                    Ok(loader) => loaders.push(loader),
                    Err(error) => engine.miss_games(error, cx),
                }
            }
            let besides = besides.map_err(|error| engine.miss_games(error, cx)).ok();
            engine.games.about.insert(game, About { loaders, besides });
            cx.emit(Changed::Games);
        });
    }

    /// Asks once more for what hasn't come.
    pub(crate) fn retry_games(&mut self, cx: &mut Context<Self>) {
        let Games {
            all,
            about,
            asked,
            trouble,
        } = &mut self.games;
        *trouble = None;
        let missing: Vec<_> = asked
            .extract_if(|game| match game.is_empty() {
                true => all.is_none(),
                false => !about.get(game).is_some_and(About::is_whole),
            })
            .collect();
        for game in missing {
            match game.is_empty() {
                true => self.look_for_games(cx),
                false => self.look_for_loaders(&game, cx),
            }
        }
        cx.emit(Changed::Games);
    }

    /// The Java that was missing for a version is there now.
    pub(crate) fn has_java(&mut self, major: u32, cx: &mut Context<Self>) {
        for about in self.games.about.values_mut() {
            if let Some(besides) = &mut about.besides
                && besides.java == major
            {
                besides.lots.java = Amount::default();
            }
        }
        cx.emit(Changed::Games);
    }
}
