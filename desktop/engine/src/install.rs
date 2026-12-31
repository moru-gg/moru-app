//! Packs that come: from a site, out of a file, or made here.

use std::sync::{Arc, OnceLock};

use gpui::Context;
use moru_frame::{Answer, is_korean};
use moru_launcher::{
    CancellationToken, Coming, Error, Instance, Lots, Pack, Project, Release, Version,
};

use moru_web_client::WebClient;

use crate::{
    Engine, Job, JobId, Worker,
    shared::{self, Meant, Note},
    words,
};

/// Gets what was noted for a pack, and puts in the mod and the translation that were meant for it.
async fn finish(worker: &Worker, site: &WebClient, id: &str) -> Result<(), Error> {
    let go_on = worker.launcher.go_on(id, worker.tell(), &worker.cancel);
    go_on.await?;
    // Not only with the first start: somebody may play it from another launcher.
    let ready = worker.launcher.ready_mangchi(id, &worker.cancel);
    if let Err(error) = ready.await {
        log::warn!("{id}: the mod isn't in it before its first start: {error}");
    }
    match shared::read(&worker.launcher, id).is_some_and(|note| !note.is_in) {
        true => {
            let put_in = shared::put_in(&worker.launcher, site, id, &worker.cancel);
            worker.translating(put_in).await
        }
        false => Ok(()),
    }
}

/// Makes a place for a new pack, and gets what belongs into it. Begun again, it goes on with the pack it has made.
pub(crate) fn bring(
    name: String,
    version: String,
    site: Arc<WebClient>,
    begin: impl AsyncFn(&Worker) -> Result<Instance, Error> + Send + Sync + 'static,
) -> Job {
    let made = OnceLock::<String>::new();
    let job = Job::new("", name, async move |worker| {
        if made.get().is_none() {
            let instance = begin(&worker).await?;
            worker.made(&instance.id);
            made.set(instance.id).ok();
        }
        let id = made.get().expect("it was made just now");
        finish(&worker, &site, id).await
    });
    job.version(version)
        .then(|engine, id, cx| engine.look_at_then(id, cx, Engine::has_come))
        .given_up(|engine, id, cx| engine.give_up_coming(id, cx))
}

impl Engine {
    /// The language games start in, as the game writes it. Nobody has to choose English.
    pub(crate) fn game_language(cx: &Context<Self>) -> Option<&'static str> {
        is_korean(cx).then_some("ko_kr")
    }

    /// The same for what asks how much a game would bring along.
    pub(crate) fn game_languages(cx: &Context<Self>) -> Vec<String> {
        let language = Self::game_language(cx).map(str::to_owned);
        language.into_iter().collect()
    }

    /// Gets a version of a pack from its site. It is among the packs at once. `lots` is how much that takes, where somebody
    /// was told: what he sees from now on is counted against the same number.
    pub fn install(
        &mut self,
        project: Project,
        release: &Release,
        lots: Option<Lots>,
        cx: &mut Context<Self>,
    ) -> JobId {
        self.install_meant(project, release, lots, None, None, cx)
    }

    /// The same with what somebody said about Mangchi, and with a translation he meant for it, which says what language the
    /// game is in.
    pub(crate) fn install_meant(
        &mut self,
        project: Project,
        release: &Release,
        lots: Option<Lots>,
        mangchi: Option<Answer>,
        meant: Option<Meant>,
        cx: &mut Context<Self>,
    ) -> JobId {
        let (name, release) = (project.name.clone(), release.clone());
        let (label, version) = (name.clone(), release.name.clone());
        let language = meant.as_ref().map(|meant| meant.language.clone());
        let language = language.or(Self::game_language(cx).map(str::to_owned));
        let job = bring(label, version, self.site.clone(), async move |worker| {
            let launcher = &worker.launcher;
            let begin = launcher.begin_release(&name, &release, language.as_deref(), lots);
            let instance = begin.await?;
            if let Some(meant) = &meant {
                shared::write(launcher, &instance.id, &Note::wanted(meant.clone()))?;
            }
            Ok(instance)
        });
        // What it is from isn't known before its list is here, and its page is.
        let dress = move |engine: &mut Self, id: &str, cx: &mut Context<Self>| {
            engine.dress(id, project.icon.clone(), project.cover.clone(), cx);
            engine.say_of_mangchi(id, mangchi, cx);
        };
        self.begin(job.download().made(dress), cx)
    }

    /// A new pack out of what is opened already: a file, or a version of another one.
    pub(crate) fn unpack(&self, name: String, pack: Arc<Pack>, cx: &Context<Self>) -> Job {
        let (label, version) = (name.clone(), pack.source.version_name.clone());
        let language = Self::game_language(cx);
        let begin = async move |worker: &Worker| {
            let begin = worker.launcher.begin_new(&name, &pack, language);
            begin.await
        };
        bring(label, version, self.site.clone(), begin).download()
    }

    /// Goes on with what was begun for a pack: its first version, or another one ([`moru_launcher::Launcher::begin_change`]).
    pub fn go_on(&mut self, id: &str, coming: &Coming, cx: &mut Context<Self>) -> JobId {
        let (pack, to) = (id.to_owned(), &coming.to);
        let site = self.site.clone();
        let job = Job::new(id.to_owned(), to.name.clone(), async move |worker| {
            finish(&worker, &site, &pack).await
        });
        let job = job
            .version(to.version_name.clone())
            .download()
            .then(|engine, id, cx| engine.look_at(id, cx))
            .given_up(|engine, id, cx| engine.give_up_coming(id, cx));
        let job = self.begin(job, cx);
        // One that has to wait for its turn says all the same how much of it is here.
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let look = async move || launcher.so_far(&id, &CancellationToken::new()).await;
        self.work(look, cx, move |engine, found, cx| match found {
            Ok(Some(getting)) => engine.has_so_far(job, getting, cx),
            Ok(None) => {}
            Err(error) => log::info!("nobody knows how far a pack is: {error}"),
        });
        job
    }

    /// Leaves a pack as it was; one that was never whole goes away.
    pub(crate) fn give_up_coming(&mut self, id: &str, cx: &mut Context<Self>) {
        if id.is_empty() {
            return;
        }
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let give_up = async move || {
            let coming = launcher.coming(&id).await;
            let left = launcher.give_up(&id).await;
            (id, matches!(coming, Ok(Some(_))), left)
        };
        self.work(give_up, cx, |engine, (id, changes, left), cx| match left {
            Ok(true) => engine.drop_pack(&id, cx),
            // It went out for the version that doesn't come now.
            Ok(false) if changes => engine.put_translation(&id, cx),
            Ok(false) => engine.look_at(&id, cx),
            Err(error) => engine.say(words::error(&error, cx), cx),
        });
    }

    /// Makes a pack with nothing in it but the game and a loader.
    pub fn make(&mut self, name: String, version: Version, cx: &mut Context<Self>) -> JobId {
        let language = Self::game_language(cx).map(str::to_owned);
        let job = bring(
            name.clone(),
            String::new(),
            self.site.clone(),
            async move |worker| {
                let mut instance = Instance::new(&name, &version)?;
                instance.language.clone_from(&language);
                worker.launcher.begin_made(&instance).await?;
                Ok(instance)
            },
        );
        let job = job
            .whole()
            .then(|engine, id, cx| engine.look_at_then(id, cx, Self::has_made));
        self.begin(job, cx)
    }
}
