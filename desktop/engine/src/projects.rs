//! What a site says about a pack or a mod: asked for once, and known from then on.

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use futures_util::future::try_join_all;
use gpui::{Context, SharedString};
use moru_frame::words::is_korean;
use moru_launcher::{CancellationToken, Kind, Project, Query, Site, Sort};

use crate::{Changed, Engine};

/// How many of the most played packs are shown to somebody who has none.
const MANY: usize = 6;

/// Packs of Modrinth that are played the most among those moru.gg has in Korean. It can't be asked for them yet: it knows
/// packs by the name of their page, and most of its own are CurseForge's.
const IN_KOREAN: [&str; MANY] = [
    "Jkb29YJU", // COBBLEVERSE
    "EGs3lC8D", // Prominence II
    "B37WQ89b", // Better MC [NEOFORGE] BMC5
    "MQkboJhx", // Isle of Berk
    "1KVo5zza", // Fabulously Optimized
    "KRCZSt8F", // Cave Horror Project
];

type Key = (Site, String);

#[derive(Default)]
pub(crate) struct Projects {
    /// By their site and its id for them; none for those that were asked for and haven't come.
    known: RefCell<HashMap<Key, Option<Arc<Project>>>>,
    popular: RefCell<Popular>,
}

#[derive(Default)]
enum Popular {
    #[default]
    Unknown,
    Asked,
    Known(Arc<[Arc<Project>]>),
}

impl Engine {
    /// None as long as nobody knows; [`Changed::Projects`] says when somebody does.
    pub fn project(&self, site: Site, id: &str) -> Option<Arc<Project>> {
        let key = (site, id.to_owned());
        let mut known = self.projects.known.borrow_mut();
        if let Some(project) = known.get(&key) {
            return project.clone();
        }
        known.insert(key.clone(), None);
        self.ask.of(move |engine, cx| engine.get_project(key, cx));
        None
    }

    fn get_project(&mut self, key: Key, cx: &mut Context<Self>) {
        let (launcher, asked) = (self.launcher.clone(), key.clone());
        let get = async move || {
            let cancel = CancellationToken::new();
            launcher.project(asked.0, &asked.1, &cancel).await
        };
        self.work(get, cx, move |engine, project, cx| match project {
            Ok(project) => engine.learn(key, Arc::new(project), cx),
            // It stays unknown until the network is back, or the program is opened again.
            Err(error) => {
                log::info!("{}: {error}", key.1);
                engine.met(&error, cx);
            }
        });
    }

    fn learn(&mut self, key: Key, project: Arc<Project>, cx: &mut Context<Self>) {
        self.projects.known.borrow_mut().insert(key, Some(project));
        cx.emit(Changed::Projects);
    }

    /// The packs most people play, in the player's language if there are some. None as long as they are being looked for.
    pub fn popular(&self) -> Option<Arc<[Arc<Project>]>> {
        let mut popular = self.projects.popular.borrow_mut();
        match &*popular {
            Popular::Known(packs) => return Some(packs.clone()),
            Popular::Asked => {}
            Popular::Unknown => {
                *popular = Popular::Asked;
                self.ask.of(Self::get_popular);
            }
        }
        None
    }

    fn get_popular(&mut self, cx: &mut Context<Self>) {
        let (launcher, in_korean) = (self.launcher.clone(), is_korean(cx));
        let get = async move || {
            let cancel = CancellationToken::new();
            if in_korean {
                let packs = IN_KOREAN.map(|id| launcher.project(Site::Modrinth, id, &cancel));
                return try_join_all(packs).await;
            }
            // Some have no wide picture, and their places would stay empty.
            let query = Query {
                kind: Kind::Modpack,
                sort: Sort::Downloads,
                limit: 2 * MANY,
                ..Query::default()
            };
            let found = launcher.search(Site::Modrinth, &query, &cancel).await?;
            let shown = found.projects.into_iter();
            let shown = shown.filter(|project| project.cover.is_some());
            Ok(shown.take(MANY).collect())
        };
        self.work(get, cx, |engine, found, cx| {
            let packs = match found {
                Ok(packs) => packs.into_iter().map(Arc::new).collect(),
                Err(error) => {
                    log::info!("popular packs: {error}");
                    engine.met(&error, cx);
                    Arc::default()
                }
            };
            *engine.projects.popular.borrow_mut() = Popular::Known(packs);
            engine.offer_one(cx);
            cx.emit(Changed::Projects);
        });
    }

    /// What hasn't come is asked for again when somebody wants to know.
    pub(crate) fn forget_missed(&mut self, cx: &mut Context<Self>) {
        self.pictures.forget_missing();
        self.projects
            .known
            .get_mut()
            .retain(|_, known| known.is_some());
        let popular = self.projects.popular.get_mut();
        if matches!(popular, Popular::Known(packs) if packs.is_empty()) {
            *popular = Popular::Unknown;
        }
        self.offer_one(cx);
        cx.emit(Changed::Projects);
    }

    /// The icon and the cover of something on a site, as far as they are here.
    pub fn pictures_of(&self, project: &Project) -> (Option<SharedString>, Option<SharedString>) {
        let file = |url: &Option<String>| self.picture(url.as_ref()?);
        (file(&project.icon), file(&project.cover))
    }
}
