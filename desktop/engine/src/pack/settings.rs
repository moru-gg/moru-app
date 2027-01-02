//! How a pack is started, and what is done with it as a whole.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{Context, SharedString};
use moru_frame::{
    Both, Wanted,
    starting::{Way, Ways},
};
use moru_launcher::{
    Error, Instance, Launcher, LoaderKind, LoaderVersion, MangchiBuild, Removed, Shortcut,
    WithMangchi, left_behind, runs_with,
};
use moru_pack::data::{self, Choices, Kind, Leaves, Loader, State};

use super::{places::Handling, words};
use crate::{
    Changed, Engine,
    jobs::Worker,
    look::{self, Look, Picture},
    settings::{
        JavaShown, NoGood, arguments_of, called, frame_of, kept_variables, line_of,
        shown_variables, window_of,
    },
    shared,
};

/// How long nobody has moved the slider for its value to be meant.
const MEANT: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct Settings {
    mangchi: Option<WithMangchi>,
    /// The one that lies in the pack.
    build: Option<MangchiBuild>,
    /// Counts how often something was changed that is changed step by step.
    turn: u32,
}

/// Before the first release every Mangchi has the same version, and only the commit tells them apart.
fn version_of(build: &MangchiBuild) -> SharedString {
    match cfg!(feature = "preview") {
        true => build.to_string().into(),
        false => build.version.clone().into(),
    }
}

/// Gives a copy the pictures of what it is a copy of.
pub(super) fn dress_as(launcher: &Launcher, id: &str, look: &Look) {
    let pictures = [(Picture::Icon, &look.icon), (Picture::Cover, &look.cover)];
    for (picture, file) in pictures {
        if let Some(file) = file {
            look::give(launcher, id, &picture, file.as_ref().as_ref());
        }
    }
}

/// What there is set for a pack.
pub(super) fn shown(engine: &Engine, pack: &crate::Pack) -> data::Settings {
    let (record, now) = (&pack.record, engine.in_force(pack));
    let memory = *now.memory.now();
    let java = |java: JavaShown| data::Java {
        trouble: java
            .trouble
            .map(|trouble| engine.why_not(pack, &java, trouble)),
        name: java.name,
        program: java.program,
    };
    data::Settings {
        memory: data::Memory {
            set: memory.mb.filter(|_| !memory.is_auto),
            is_own: now.memory.is_own(),
            needs: engine.enough_for(pack.id()),
            computer: engine.computer().map(|computer| data::Computer {
                has_mb: computer.memory_mb,
                spare_mb: computer.spare_mb,
            }),
        },
        java: now.java.map(java),
        ways: Ways {
            window: now.window.map(frame_of),
            java_args: now.java_args.map(|all| line_of(&all).into()),
            before: now.before.map(Into::into),
            after: now.after.map(Into::into),
            variables: now.variables.map(|all| shown_variables(&all)),
            // Nobody tries them before the game itself does.
            args_trouble: None,
            is_official: engine.who_plays(record.account.as_deref()).is_none(),
            is_of_pack: true,
        },
        group: record.group.clone().map(Into::into),
        account: record.account.clone().map(Into::into),
    }
}

impl Settings {
    /// Whether anybody knows yet if Mangchi is in the pack.
    pub fn state(&self) -> State {
        match self.mangchi {
            Some(_) => State::Here,
            None => State::Looking,
        }
    }

    /// None where it can't be in there.
    pub fn mangchi(&self) -> Option<data::Mangchi> {
        let is_on = match self.mangchi? {
            WithMangchi::Unsupported => return None,
            WithMangchi::Theirs => None,
            WithMangchi::Wanted { .. } => Some(true),
            WithMangchi::Unasked | WithMangchi::Unwanted => Some(false),
        };
        Some(data::Mangchi {
            is_on,
            version: self.build.as_ref().map(version_of),
        })
    }
}

impl Engine {
    /// Why the pack doesn't start with a Java that was chosen for it.
    fn why_not(&self, pack: &crate::Pack, java: &JavaShown, trouble: NoGood) -> Both {
        let NoGood::Unfit(why) = trouble else {
            return words::JAVA_IS_GONE.into();
        };
        let has = java.program.as_deref();
        let has = has.and_then(|program| self.java_at(program));
        let games = self.games();
        let needs = games.and_then(|games| Some(games.get(&pack.record.game)?.java()));
        crate::words::unfit(why, has.map_or(0, |java| java.major), needs)
    }

    /// The groups there are packs in.
    pub(crate) fn groups(&self) -> Vec<SharedString> {
        let mut groups: Vec<SharedString> = Vec::new();
        for group in self
            .packs()
            .iter()
            .filter_map(|pack| pack.record.group.as_ref())
        {
            if !groups.iter().any(|there| there == group) {
                groups.push(group.clone().into());
            }
        }
        groups
    }

    /// What a pack can be set to.
    pub(super) fn choices(&self, pack: &crate::Pack) -> Choices {
        let about = self.about_game(&pack.record.game);
        let loaders = about.into_iter().flat_map(|about| &about.loaders);
        let loaders = loaders
            .filter(|loader| !loader.versions.is_empty())
            .map(|loader| Loader {
                name: loader.kind.name().into(),
                leaves: self.leaves(pack, loader.kind),
                versions: loader
                    .versions
                    .iter()
                    .map(|version| version.clone().into())
                    .collect(),
                recommended: loader.recommended.clone().map(Into::into),
            });
        let mut loaders: Vec<Loader> = loaders.collect();
        // As long as nobody says which there are, there is the one it has.
        if let Some(own) = &pack.record.loader
            && !loaders.iter().any(|loader| loader.name == own.kind.name())
        {
            loaders.push(Loader {
                name: own.kind.name().into(),
                versions: vec![own.version.clone().into()],
                recommended: None,
                leaves: Leaves::default(),
            });
        }
        let accounts = self.players().into_iter();
        Choices {
            loaders,
            groups: self.groups(),
            javas: self
                .javas()
                .map(|java| (java.program.clone(), called(java)))
                .collect(),
            accounts: accounts
                .map(|account| (account.uuid.into(), account.name.into()))
                .collect(),
        }
    }

    pub(super) fn read_settings(&mut self, id: &str, cx: &mut Context<Self>) {
        let game = self.pack(id).map(|pack| pack.record.game.clone());
        self.look_into_ways(vec![id.to_owned()], cx);
        if let Some(game) = game {
            self.look_for_loaders(&game, cx);
        }
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let stands = launcher.with_mangchi(&record).await;
                (stands, launcher.mangchi_in(&record).await)
            },
            cx,
            |engine, id, (stands, build), _| {
                if let Some(page) = engine.page_mut(id) {
                    (page.settings.mangchi, page.settings.build) = (Some(stands), build);
                }
            },
        );
    }

    /// Changes a pack's record: at once for whoever looks, and right after on the disk.
    fn change_record(
        &mut self,
        id: &str,
        change: impl Fn(&mut Instance) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(pack) = self.pack_mut(id) {
            change(&mut pack.record);
            cx.emit(Changed::Packs);
        }
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                // Something else may have been written into it since it was read.
                let mut record = launcher.instance(&record.id).await?;
                change(&mut record);
                launcher.save(&record).await
            },
            cx,
            |engine, id, saved: Result<(), Error>, cx| {
                if let Err(error) = saved {
                    engine.say(crate::words::error(&error, cx), cx);
                    engine.look_at(id, cx);
                }
            },
        );
    }

    /// Changes a pack's record at once for whoever looks. It is kept once nobody has changed it any further for a moment: a
    /// slider and a field say so with every step.
    fn change_and_keep(
        &mut self,
        id: &str,
        change: impl Fn(&mut Instance) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(pack) = self.pack_mut(id) {
            change(&mut pack.record);
        }
        let Some(page) = self.page_mut(id) else {
            // It was said at once, and not with a slider.
            return self.change_record(id, change, cx);
        };
        page.settings.turn += 1;
        let turn = page.settings.turn;
        cx.emit(Changed::Packs);
        let id = id.to_owned();
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(MEANT).await;
            let keep = |engine: &mut Self, cx: &mut Context<Self>| {
                let page = engine.page(&id);
                if page.is_some_and(|page| page.settings.turn == turn) {
                    engine.change_record(&id, change, cx);
                }
            };
            engine.update(cx, keep).ok();
        })
        .detach();
    }

    /// None: as all packs do.
    pub(crate) fn set_memory(&mut self, id: &str, mb: Option<u32>, cx: &mut Context<Self>) {
        self.give_memory(id, mb, false, cx);
    }

    pub(super) fn want_memory(&mut self, id: &str, wanted: Wanted, cx: &mut Context<Self>) {
        match wanted {
            Wanted::Gigabytes(gigabytes) => self.give_memory(id, Some(gigabytes * 1024), false, cx),
            Wanted::ByMods => self.give_memory(id, None, true, cx),
            Wanted::Usual => self.give_memory(id, None, false, cx),
        }
    }

    /// Without either it gets what all packs do.
    fn give_memory(&mut self, id: &str, mb: Option<u32>, by_mods: bool, cx: &mut Context<Self>) {
        let change = move |record: &mut Instance| {
            (record.memory_mb, record.memory_by_mods) = (mb, by_mods);
            // The least that all have may be more than this.
            record.least_memory_mb = None;
        };
        self.change_and_keep(id, change, cx);
    }

    /// Has the pack started like this from now on.
    pub(super) fn start_like(&mut self, id: &str, way: Way, cx: &mut Context<Self>) {
        match way {
            Way::Window(frame) => {
                let window = frame.map(window_of);
                self.change_record(id, move |record| record.window = window, cx)
            }
            Way::JavaArgs(line) => {
                let all = line.map(|line| arguments_of(&line));
                self.change_and_keep(id, move |record| record.own_java_args = all.clone(), cx)
            }
            Way::Before(line) => {
                let line = line.map(String::from);
                self.change_and_keep(id, move |record| record.before = line.clone(), cx)
            }
            Way::After(line) => {
                let line = line.map(String::from);
                self.change_and_keep(id, move |record| record.after = line.clone(), cx)
            }
            Way::Variables(all) => {
                let all = all.map(|all| kept_variables(&all));
                self.change_and_keep(id, move |record| record.variables = all.clone(), cx)
            }
        }
    }

    /// None: whoever plays all packs.
    pub(super) fn set_account(
        &mut self,
        id: &str,
        account: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let account = account.map(String::from);
        self.change_record(id, move |record| record.account.clone_from(&account), cx);
    }

    pub(super) fn set_java(&mut self, id: &str, java: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(java) = java else {
            return self.change_record(id, |record| record.java = None, cx);
        };
        self.ask_about(
            id,
            async move |launcher: Launcher, _: Instance| launcher.java_at(&java).await,
            cx,
            |engine, id, java, cx| match java {
                Ok(java) => {
                    let program = java.program;
                    engine.change_record(id, move |record| record.java = Some(program.clone()), cx);
                    engine.look_for_javas(true, cx);
                }
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }

    /// Has moru's own mod put into the pack, or taken out of it.
    pub(super) fn show_in_game(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            page.settings.mangchi = Some(match on {
                true => WithMangchi::Wanted { is_there: false },
                false => WithMangchi::Unwanted,
            });
            cx.emit(Changed::Page);
        }
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                launcher.answer_mangchi(&[record.id], on).await
            },
            cx,
            |engine, id, answered: Result<(), Error>, cx| {
                if let Err(error) = answered {
                    engine.say(crate::words::error(&error, cx), cx);
                }
                // It is one of its mods, and noted in its record.
                engine.settle(vec![id.to_owned()], cx);
            },
        );
    }

    pub(crate) fn set_group(&mut self, id: &str, group: SharedString, cx: &mut Context<Self>) {
        let group = (!group.is_empty()).then(|| group.to_string());
        self.change_record(id, move |record| record.group.clone_from(&group), cx);
    }

    /// What of the mods that run now wouldn't run on this loader.
    fn leaves(&self, pack: &crate::Pack, kind: LoaderKind) -> Leaves {
        let had = pack.record.loader.as_ref().map(|loader| loader.kind);
        let Some(had) = had.filter(|had| *had != kind) else {
            return Leaves::default();
        };
        let game = &pack.record.game;
        let page = self.page(pack.id());
        let mods = page.map(|page| &page.contents[Kind::Mods as usize]);
        let Some(mods) = mods.filter(|mods| mods.state == State::Here) else {
            // Until they have been read it goes by what the loaders say of each other.
            return match runs_with(kind, game).contains(&had) {
                true => Leaves::default(),
                false => Leaves {
                    mods: 1,
                    of: 1,
                    things: true,
                },
            };
        };
        let of = mods.all.iter().filter(|content| content.is_on).count();
        let mut leaves = Leaves {
            of: u32::try_from(of).unwrap_or(u32::MAX),
            ..Leaves::default()
        };
        for content in left_behind(&mods.all, game, had, kind) {
            leaves.mods += 1;
            leaves.things |= content.has_things;
        }
        leaves
    }

    /// Has the pack run on this loader. Where worlds would miss mods that don't run on it, they are backed up first.
    pub(super) fn change_loader(
        &mut self,
        id: &str,
        name: &str,
        version: SharedString,
        cx: &mut Context<Self>,
    ) {
        let (Some(kind), Some(pack)) = (LoaderKind::parse(name), self.pack(id)) else {
            return;
        };
        let version = version.to_string();
        let (loader, had) = (LoaderVersion { kind, version }, pack.record.loader.clone());
        if had.as_ref().is_some_and(|had| had.kind == kind) {
            return self.have_loader(id, Some(loader), cx);
        }
        let is_safe = !self.leaves(pack, kind).things;
        let keep = pack
            .places
            .to_keep((words::STOPPED_LOADER_STAYS, words::NO_ROOM_LOADER_STAYS));
        let handling = Handling {
            bytes: if is_safe { 0 } else { keep.bytes },
            ..keep
        };
        let are_kept = Arc::new(AtomicBool::new(false));
        let (of, kept) = (id.to_owned(), are_kept.clone());
        let work = async move |worker: Worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            let change = worker
                .launcher
                .change_loader(&of, loader.clone(), tell, cancel);
            kept.store(change.await?, Ordering::Relaxed);
            Ok(())
        };
        let after = move |engine: &mut Self, id: &str, is_done: bool, cx: &mut Context<Self>| {
            if is_done {
                let words = words::has_loader(kind.name(), are_kept.load(Ordering::Relaxed));
                let (id, had) = (id.to_owned(), had.clone());
                let back = move |engine: &mut Self, cx: &mut Context<Self>| {
                    engine.have_loader(&id, had.clone(), cx)
                };
                engine.say_with_undo(words.say(cx), back, cx);
            }
            engine.look_at(id, cx);
        };
        self.handle_worlds(id, handling, work, after, cx);
    }

    fn have_loader(&mut self, id: &str, loader: Option<LoaderVersion>, cx: &mut Context<Self>) {
        self.change_record(id, move |record| record.loader.clone_from(&loader), cx);
        // It may be the wrong one for some of them, and Mangchi doesn't run with each.
        self.are_others(id, Kind::Mods, cx);
    }

    /// The same pack once more, without what was played in it.
    pub(crate) fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let name = format!("{} {}", pack.record.name, words::COPY.say(cx));
        let look = pack.look.clone();
        self.work(
            async move || {
                let copy = launcher.duplicate(&id, &name, false).await?;
                dress_as(&launcher, &copy.id, &look);
                Ok::<_, Error>(copy.id)
            },
            cx,
            |engine, copied, cx| match copied {
                Ok(id) => {
                    engine.look_at(&id, cx);
                    engine.say(words::DUPLICATED.say(cx), cx);
                }
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }

    /// The pack with all its worlds, into the trash.
    pub(crate) fn remove_pack(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_its = |job: &&crate::Job| job.is_download && !job.is_done() && job.pack == id;
        let job = self.jobs().find(is_its).map(|job| job.id);
        if let Some(job) = job {
            // What is on its way has to stop first; with it goes a pack that never was whole.
            return match self.pack(id).is_some_and(crate::Pack::is_new) {
                true => self.give_up(job, cx),
                false => self.say(crate::words::why(&Error::Coming, cx), cx),
            };
        }
        let is_theirs = self
            .pack(id)
            .is_some_and(|pack| pack.record.place.is_some());
        let (launcher, bench, id) = (self.launcher.clone(), self.bench(), id.to_owned());
        self.work(
            async move || {
                // Another launcher's pack stays, and is left as it was found.
                if is_theirs
                    && let Err(error) = shared::take_out(&launcher, bench.as_ref(), &id).await
                {
                    return (id, Err(error));
                }
                let removed = launcher.remove(&id).await;
                (id, removed)
            },
            cx,
            |engine, (id, removed), cx| match removed {
                Ok(removed) => {
                    engine.drop_pack(&id, cx);
                    let said = words::in_the_trash(&removed.name).say(cx);
                    let back = move |engine: &mut Self, cx: &mut Context<Self>| {
                        engine.bring_back(id.clone(), removed.clone(), cx)
                    };
                    engine.say_with_undo(said, back, cx);
                }
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }

    /// Out of the trash again, with its worlds.
    fn bring_back(&mut self, id: String, removed: Removed, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        self.work(
            async move || launcher.bring_back(&removed).await,
            cx,
            |engine, back, cx| match back {
                Ok(()) => engine.add_packs(vec![id], cx, |_, _| {}),
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }

    /// Puts something on the desktop that starts the pack.
    pub(super) fn make_shortcut(&mut self, id: &str, cx: &mut Context<Self>) {
        let icon = self.pack(id).and_then(|pack| pack.look.icon.clone());
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let program = std::env::current_exe().map_err(|error| Error::File {
                    path: PathBuf::from("moru"),
                    error,
                })?;
                let shortcut = Shortcut {
                    program,
                    arguments: vec!["--play".to_owned(), record.id.clone()],
                    picture: icon.and_then(|icon| look::square(icon.as_ref().as_ref())),
                };
                launcher.make_shortcut(&record, shortcut).await
            },
            cx,
            |engine, _, made, cx| match made {
                Ok(_) => engine.say(crate::words::SHORTCUT.say(cx), cx),
                Err(error) => engine.say(crate::words::error(&error, cx), cx),
            },
        );
    }
}
