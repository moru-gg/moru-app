//! The folder with all packs: how much of the disk it takes, what can go, and its move to another place.

use std::{path::PathBuf, sync::Arc};

use gpui::Context;
use moru_frame::Both;
use moru_launcher::{CancellationToken, Error, Official, Stage, Usage};
use tokio::sync::watch;

use super::words;
use crate::{Changed, Engine, ground::spawn, words as common};

#[derive(Default)]
pub(crate) struct PackFolder {
    usage: Option<Result<Usage, Arc<Error>>>,
    is_counting: bool,
    is_freeing: bool,
    moving: Option<Moving>,
    /// Why it is still where it was, after somebody wanted it elsewhere.
    not_moved: Option<Both>,
}

/// It is on its way to another place. Until then nothing else is begun, as it would be written into the old one.
pub(crate) struct Moving {
    pub to: PathBuf,
    /// In percent. None as long as nothing has been said.
    pub done: Option<f32>,
    cancel: CancellationToken,
}

impl Engine {
    /// None as long as nobody has asked for it, an error when nothing can be written there.
    pub(crate) fn usage(&self) -> Option<&Result<Usage, Arc<Error>>> {
        self.folder.usage.as_ref()
    }

    pub(crate) fn is_freeing(&self) -> bool {
        self.folder.is_freeing
    }

    pub(crate) fn moving(&self) -> Option<&Moving> {
        self.folder.moving.as_ref()
    }

    pub(crate) fn not_moved(&self) -> Option<&Both> {
        self.folder.not_moved.as_ref()
    }

    /// Counts what takes the room. What was counted before stays in sight meanwhile.
    pub(crate) fn count_room(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.folder.is_counting, true) {
            return;
        }
        let launcher = self.launcher.clone();
        self.work(
            async move || launcher.usage().await,
            cx,
            |engine, usage, cx| {
                engine.folder.is_counting = false;
                engine.folder.usage = Some(usage.map_err(Arc::new));
                cx.emit(Changed::Settings);
            },
        );
    }

    /// Deletes what moru could do without.
    pub(crate) fn make_room(&mut self, cx: &mut Context<Self>) {
        self.make_room_then(cx, |_, _| {});
    }

    pub(crate) fn make_room_then(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        if std::mem::replace(&mut self.folder.is_freeing, true) {
            return;
        }
        cx.emit(Changed::Settings);
        let launcher = self.launcher.clone();
        self.work_alone(
            async move || launcher.free_up().await,
            cx,
            |engine, freed, cx| {
                engine.folder.is_freeing = false;
                let words = match freed {
                    Ok(_) => common::UNUSED_CLEARED.say(cx),
                    Err(error) => common::error(&error, cx),
                };
                engine.say(words, cx);
                engine.count_room(cx);
                cx.emit(Changed::Settings);
                then(engine, cx);
            },
        );
    }

    /// Moves everything into another folder, and starts moru again from there. What is under way has to end first.
    pub(crate) fn move_folder(&mut self, to: PathBuf, cx: &mut Context<Self>) {
        if self.folder.moving.is_some() {
            return;
        }
        if let Some(waits) = self.newest_waits() {
            return self.say(words::moves_after(waits, cx), cx);
        }
        let cancel = CancellationToken::new();
        self.folder.moving = Some(Moving {
            to: to.clone(),
            done: None,
            cancel: cancel.clone(),
        });
        self.folder.not_moved = None;
        cx.emit(Changed::Settings);
        self.make_way();
        let gone = self.quiet_is_gone();
        let (told, mut heard) = watch::channel(None);
        let (launcher, bench) = (self.launcher.clone(), self.bench());
        let work = spawn(async move || {
            gone.await;
            // From here on nothing begins in the translator, unless this comes to nothing.
            let gate = bench.map(|bench| bench.begin_restart()).transpose();
            let Ok(gate) = gate else {
                return Err(Error::Coming);
            };
            let official = Official::find();
            // It writes down where its packs are when it is closed, over what moru has put there.
            if let Some(official) = &official
                && official.is_open_with_packs().await
            {
                return Err(Error::Open {
                    program: "Minecraft Launcher".to_owned(),
                });
            }
            let tell = move |stage: Stage| {
                if let Stage::Moving { bytes, of } = stage {
                    told.send_replace(Some(100. * bytes as f32 / of.max(1) as f32));
                }
            };
            let there = launcher.move_to(&to, &tell, &cancel).await?;
            if let Some(official) = &official {
                let never = CancellationToken::new();
                let again = there.hand_over_again(official, &|_| {}, &never);
                match again.await {
                    Ok(without) => {
                        for (name, why) in without {
                            log::warn!("{name}: Mangchi couldn't be put in: {why}");
                        }
                    }
                    Err(error) => log::warn!(
                        "the official launcher looks for its packs in the old place: {error}"
                    ),
                }
            }
            std::mem::forget(gate);
            Ok(())
        });
        cx.spawn(async move |engine, cx| {
            while heard.changed().await.is_ok() {
                let done = *heard.borrow_and_update();
                let hear = |engine: &mut Self, cx: &mut Context<Self>| {
                    if let Some(moving) = &mut engine.folder.moving {
                        moving.done = done;
                        cx.emit(Changed::Settings);
                    }
                };
                engine.update(cx, hear).ok();
            }
            // What has panicked is in the log, and is over all the same.
            let done = work.await.unwrap_or(Err(Error::Cancelled));
            engine
                .update(cx, |engine, cx| engine.has_moved(done, cx))
                .ok();
        })
        .detach();
    }

    fn has_moved(&mut self, done: Result<(), Error>, cx: &mut Context<Self>) {
        match done {
            // Everything here still knows the old place.
            Ok(()) => {
                self.settings.change(|settings| settings.has_moved = true);
                self.settings.write();
                return cx.restart();
            }
            Err(Error::Cancelled) => {}
            Err(error) => {
                log::warn!("the folder is where it was: {error}");
                self.folder.not_moved = Some(words::not_moved(&error));
            }
        }
        self.folder.moving = None;
        self.complete_games(cx);
        cx.emit(Changed::Settings);
    }

    /// Once moru has come up again in the new place.
    pub fn say_it_has_moved(&mut self, cx: &mut Context<Self>) {
        if self.settings.now().has_moved {
            self.settings.change(|settings| settings.has_moved = false);
            let folder = self.launcher.root().to_string_lossy().into_owned();
            self.say(words::has_moved(&folder, cx), cx);
        }
    }

    pub(crate) fn stop_moving(&mut self) {
        if let Some(moving) = &self.folder.moving {
            moving.cancel.cancel();
        }
    }
}
