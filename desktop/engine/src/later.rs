//! What no start of a game waits for: its music, its records, and the languages nobody chose. It comes when there is nothing
//! else to do, makes way for whatever somebody asks for, and goes on from there. The official launcher gets all of it by
//! itself, so nothing comes for whoever plays there.

use std::{collections::HashSet, time::Duration};

use gpui::Context;
use moru_launcher::Amount;

use crate::{Engine, Job, JobId, Pack, Phase, Worker, words};

/// So long the program is open before that begins: what the first screen needs comes first.
const QUIET: Duration = Duration::from_secs(10);
/// And so long nobody tries again after it came to nothing.
const PAUSE: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(crate) struct Later {
    /// The versions of the game that have everything.
    whole: HashSet<String>,
    /// The work on the next one, and which that is.
    job: Option<(JobId, String)>,
    is_looking: bool,
    /// Whether that was asked for once more meanwhile.
    is_asked: bool,
    /// It has come to nothing just now.
    rests: bool,
    /// How many need the folder with all files for themselves.
    alone: u32,
}

impl Engine {
    /// The packs may be from before anything of this came, or moru was closed in the middle of it.
    pub(crate) fn complete_in_a_while(cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(QUIET).await;
            engine.update(cx, Self::complete_games).ok();
        })
        .detach();
    }

    /// Goes on with it, or begins with the next version of the game that somebody can play: the one played last comes first.
    pub(crate) fn complete_games(&mut self, cx: &mut Context<Self>) {
        if self.later.job.is_some() {
            return self.next(cx);
        }
        self.later.is_asked = self.later.is_looking;
        let games = self.incomplete();
        if self.later.is_looking || self.later.rests || games.is_empty() {
            return;
        }
        self.later.is_looking = true;
        let launcher = self.launcher.clone();
        let look = async move || {
            let mut whole = Vec::new();
            for game in games {
                match launcher.lacks(&game).await {
                    Ok(Some(lacks)) if lacks == Amount::default() => whole.push(game),
                    Ok(Some(lacks)) => {
                        let is_full = launcher.too_small_for(lacks.bytes).await.is_some();
                        return (whole, Some((game, lacks, is_full)));
                    }
                    // Another launcher's, and nobody has started it from here.
                    Ok(None) => {}
                    Err(error) => log::warn!("nobody knows what Minecraft {game} lacks: {error}"),
                }
            }
            (whole, None)
        };
        self.work(look, cx, |engine, (whole, next), cx| {
            engine.later.is_looking = false;
            engine.later.whole.extend(whole);
            match next {
                Some((_, _, true)) => engine.rest(cx),
                Some((game, lacks, false)) => engine.complete(game, lacks, cx),
                None if engine.later.is_asked => engine.complete_games(cx),
                None => {}
            }
        });
    }

    /// The same without waiting any longer after it came to nothing.
    pub(crate) fn complete_games_again(&mut self, cx: &mut Context<Self>) {
        self.later.rests = false;
        self.complete_games(cx);
    }

    /// The versions that may lack something, without those that the person has stopped.
    fn incomplete(&self) -> Vec<String> {
        let mut games = Vec::new();
        let silent = self.settings.now().silent_games;
        for pack in self.packs().iter().filter(|pack| !pack.is_new()) {
            let game = &pack.record.game;
            let is_whole = self.later.whole.contains(game);
            let is_new = !is_whole && !silent.contains(game) && !games.contains(game);
            if is_new && self.starts_here(pack) {
                games.push(game.clone());
            }
        }
        games
    }

    fn complete(&mut self, game: String, lacks: Amount, cx: &mut Context<Self>) {
        let (of, whole, left) = (game.clone(), game.clone(), game.clone());
        let work = async move |worker: Worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            worker.launcher.complete(&of, lacks, tell, cancel).await
        };
        let job = Job::new("", words::music_of(&game, cx), work)
            .download()
            .quiet()
            .then(move |engine, _, cx| {
                engine.later.whole.insert(whole.clone());
                if let Some((job, _)) = engine.later.job.take() {
                    engine.forget(job, cx);
                }
                engine.complete_games(cx);
            })
            .failed(|engine, _, cx| {
                engine.later.job = None;
                engine.rest(cx);
            })
            .given_up(move |engine, _, cx| {
                engine.later.job = None;
                if engine.starts_any(&left) {
                    // Nobody has to say it once more for each of the others.
                    let games = engine.incomplete();
                    engine
                        .settings
                        .change(|settings| settings.silent_games.extend(games));
                } else {
                    engine.complete_games(cx);
                }
            });
        self.later.job = Some((self.begin(job, cx), game));
    }

    /// Tries again by itself and says nothing of it, as nobody waits for it.
    fn rest(&mut self, cx: &mut Context<Self>) {
        self.later.rests = true;
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(PAUSE).await;
            engine.update(cx, Self::complete_games_again).ok();
        })
        .detach();
    }

    /// Whether this job is it, whoever waits for it by now.
    pub(crate) fn is_music(&self, id: JobId) -> bool {
        self.later.job.as_ref().is_some_and(|(job, _)| *job == id)
    }

    /// Whether there is somebody who can start it here.
    fn starts_here(&self, pack: &Pack) -> bool {
        self.who_plays(pack.record.account.as_deref()).is_some()
    }

    /// The same of any pack for this version.
    fn starts_any(&self, game: &str) -> bool {
        let mut packs = self.packs().iter();
        packs.any(|pack| pack.record.game == game && self.starts_here(pack))
    }

    /// Stops it when the last pack has gone that it was for, or the last one who can play here.
    pub(crate) fn leave_unplayed(&mut self, cx: &mut Context<Self>) {
        if let Some((job, game)) = &self.later.job
            && !self.starts_any(game)
        {
            self.give_up(*job, cx);
        }
    }

    /// Whoever starts a game wants all of it, also after it was stopped once or something of it has gone.
    pub(crate) fn wants_whole(&mut self, game: &str) {
        self.later.whole.remove(game);
        self.later.rests = false;
        self.settings
            .change(|settings| settings.silent_games.retain(|silent| silent != game));
    }

    /// Whether it has to stand by, even when there is nothing else to do.
    pub(crate) fn holds_quiet(&self) -> bool {
        self.is_offline()
            || self.moving().is_some()
            || self.later.alone > 0
            || self.packs().iter().any(needs_network)
    }

    /// [`Engine::work`] for what needs the folder with all files for itself.
    pub(crate) fn work_alone<Done: Send + 'static>(
        &mut self,
        work: impl AsyncFnOnce() -> Done + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Done, &mut Context<Self>) + 'static,
    ) {
        self.later.alone += 1;
        self.make_way();
        let gone = self.quiet_is_gone();
        let work = async move || {
            gone.await;
            work().await
        };
        self.work(work, cx, |engine, done, cx| {
            engine.later.alone -= 1;
            then(engine, done, cx);
            engine.next(cx);
        });
    }
}

/// A start gets its own files first, and whoever plays on a server would be thrown out of it. In between the game only loads.
fn needs_network(pack: &Pack) -> bool {
    match pack.phase {
        Phase::Starting(_) => {
            let start = pack.start.as_ref();
            start.is_none_or(|start| start.launched.is_none())
        }
        Phase::Running { .. } => true,
        _ => false,
    }
}
