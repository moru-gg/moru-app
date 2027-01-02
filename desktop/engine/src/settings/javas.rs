//! The Javas on this computer: moru's own and the person's. They are found, tried, got and removed.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};
use moru_launcher::{Error, JAVAS, Java, Runtime, Ways};

use super::words::found_javas;
use crate::{Changed, Engine, Job, JobId, Pack, words};

#[derive(Default)]
pub(crate) struct Javas {
    /// moru's own.
    runtimes: Vec<Runtime>,
    found: Vec<Java>,
    /// Those that were chosen by hand and are where nobody looks. None for one that is gone.
    chosen: HashMap<PathBuf, Option<Java>>,
    /// Those that only a pack names, which may be anybody's: they are started with its game and not before. None for one that
    /// has nothing beside it to say what it is.
    of_packs: BTreeMap<PathBuf, Option<Java>>,
    tried: HashMap<PathBuf, Tried>,
    coming: HashMap<u32, JobId>,
    /// What one of them says against the arguments for all packs.
    against: Option<SharedString>,
    /// Counts how often those were changed.
    turn: u32,
    are_known: bool,
    is_looking: bool,
    /// Somebody wants to hear how many there are.
    is_asked: bool,
}

/// How long nobody has typed anything for it to be meant.
const TYPED: Duration = Duration::from_millis(700);

/// The number of the releases that a Java is for: of those it isn't too old for, the newest.
pub(crate) fn number_for(major: u32) -> Option<u32> {
    let mut numbers = JAVAS.iter().map(|(number, ..)| *number);
    numbers.find(|number| *number <= major)
}

/// What came of starting one.
#[derive(Clone, Debug)]
pub(crate) enum Tried {
    /// It is being started.
    Now,
    Runs(Duration),
    Fails(Arc<Error>),
}

/// 「Eclipse Adoptium 21.0.4」, 「Oracle 8u421」, and 「Java 21.0.13」 where it doesn't say who made it.
pub(crate) fn called(java: &Java) -> SharedString {
    let maker = java.maker.as_deref().unwrap_or("Java");
    format!("{} {}", maker_of(maker), version_of(&java.version)).into()
}

/// 「Oracle」 of `Oracle Corporation`.
pub(crate) fn maker_of(maker: &str) -> &str {
    let ends = [", Inc.", ".com Inc.", " Inc.", " Corporation", " Corp."];
    let short = ends.iter().find_map(|end| maker.strip_suffix(end));
    short.unwrap_or(maker).trim()
}

/// 「8u421」 of `1.8.0_421`, as people know it.
pub(crate) fn version_of(version: &str) -> String {
    match version.strip_prefix("1.8.0_") {
        Some(update) => format!("8u{update}"),
        None => version.to_owned(),
    }
}

impl Engine {
    /// Whether they have been looked for; before that there only seem to be none.
    pub(crate) fn knows_javas(&self) -> bool {
        self.javas.are_known
    }

    pub(crate) fn is_looking_for_javas(&self) -> bool {
        self.javas.is_looking
    }

    /// Those moru has got.
    pub(crate) fn runtimes(&self) -> &[Runtime] {
        &self.javas.runtimes
    }

    /// Those somebody has put on this computer, the newest first, with those he has pointed out and those that packs name.
    pub(crate) fn found_javas(&self) -> impl Iterator<Item = &Java> {
        let Javas {
            found,
            chosen,
            of_packs,
            ..
        } = &self.javas;
        let of_packs = of_packs.iter();
        let of_packs = of_packs.filter(|(program, _)| !chosen.contains_key(*program));
        let named = chosen.values().chain(of_packs.map(|(_, java)| java));
        let named = named.flatten();
        let named = named.filter(|java| found.iter().all(|one| one.program != java.program));
        found.iter().chain(named)
    }

    /// Whether a pack names one that is there and doesn't say what it is.
    pub(crate) fn is_unnamed_java(&self, program: &Path) -> bool {
        let java = self.javas.of_packs.get(program);
        java.is_some_and(Option::is_none)
    }

    /// Where such are, of packs whose version of the game asks for this number.
    pub(crate) fn unnamed_javas(&self, number: u32) -> impl Iterator<Item = &Path> {
        let asks = |pack: &Pack| number_for(self.games()?.get(&pack.record.game)?.java());
        let is_for = move |program: &Path| {
            let mut packs = self.packs().iter();
            let names = |pack: &Pack| pack.record.java.as_deref() == Some(program);
            packs.any(|pack| names(pack) && asks(pack) == Some(number))
        };
        let unnamed = self.javas.of_packs.iter();
        let unnamed = unnamed.filter(|(_, java)| java.is_none());
        let places = unnamed.map(|(program, _)| program.as_path());
        places.filter(move |program| is_for(program))
    }

    /// Every one of them.
    pub(crate) fn javas(&self) -> impl Iterator<Item = &Java> {
        let own = self.javas.runtimes.iter().map(|runtime| &runtime.java);
        own.chain(self.found_javas())
    }

    pub(crate) fn java_at(&self, program: &Path) -> Option<&Java> {
        self.javas().find(|java| java.program == program)
    }

    pub(crate) fn tried_java(&self, program: &Path) -> Option<&Tried> {
        self.javas.tried.get(program)
    }

    /// The job that brings one with this number.
    pub(crate) fn coming_java(&self, major: u32) -> Option<&Job> {
        self.job(*self.javas.coming.get(&major)?)
    }

    /// Whether what this job gets is a Java for all packs.
    pub(crate) fn is_java(&self, id: JobId) -> bool {
        self.javas.coming.values().any(|one| *one == id)
    }

    /// Because somebody has asked for it.
    pub(crate) fn count_javas(&mut self, cx: &mut Context<Self>) {
        self.javas.is_asked = true;
        self.look_for_javas(true, cx);
    }

    /// Once, or `again`: something may have been installed since.
    pub(crate) fn look_for_javas(&mut self, again: bool, cx: &mut Context<Self>) {
        if self.javas.is_looking || self.javas.are_known && !again {
            return;
        }
        self.javas.is_looking = true;
        cx.emit(Changed::Settings);
        let defaults = self.defaults();
        let packs = self.packs().iter();
        let named: Vec<_> = packs.filter_map(|pack| pack.record.java.clone()).collect();
        let pointed_out = self.settings.now().javas.into_iter();
        let chosen = defaults.javas.values().cloned().chain(pointed_out);
        let chosen: Vec<_> = chosen.collect();
        let launcher = self.launcher.clone();
        let look = async move || {
            let (runtimes, found) = tokio::join!(launcher.runtimes(), launcher.javas());
            let is_known = |program: &PathBuf| {
                found.iter().any(|java| java.program == *program)
                    || runtimes.iter().any(|one| one.java.program == *program)
            };
            let (mut also, mut of_packs) = (HashMap::new(), BTreeMap::new());
            for program in chosen {
                if !is_known(&program) && !also.contains_key(&program) {
                    let java = launcher.java_at(&program).await.ok();
                    also.insert(program, java);
                }
            }
            for program in named {
                let is_new = !is_known(&program) && !also.contains_key(&program);
                if is_new && !of_packs.contains_key(&program) && program.is_file() {
                    let java = launcher.java_beside(&program).await;
                    of_packs.insert(program, java);
                }
            }
            (runtimes, found, also, of_packs)
        };
        self.work(
            look,
            cx,
            |engine, (runtimes, found, chosen, of_packs), cx| {
                let javas = &mut engine.javas;
                (javas.runtimes, javas.found) = (runtimes, found);
                (javas.chosen, javas.of_packs) = (chosen, of_packs);
                (javas.are_known, javas.is_looking) = (true, false);
                let is_asked = std::mem::take(&mut javas.is_asked);
                cx.emit(Changed::Settings);
                if is_asked {
                    engine.say(found_javas(engine.javas().count(), cx), cx);
                }
            },
        );
    }

    /// Starts one with what is usual for all packs: it may refuse an argument, or so much memory.
    pub(crate) fn try_java(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        self.javas.tried.insert(program.clone(), Tried::Now);
        cx.emit(Changed::Settings);
        let (launcher, defaults) = (self.launcher.clone(), self.defaults());
        let start = async move || {
            let ways = Ways {
                memory_mb: defaults.memory_mb,
                least_memory_mb: defaults.least_memory_mb,
                java_args: defaults.java_args.clone(),
                ..Ways::default()
            };
            let began = Instant::now();
            let tried = launcher.try_java(&program, ways.memory_mb, &ways).await;
            let tried = match tried {
                Ok(_) => Tried::Runs(began.elapsed()),
                Err(error) => Tried::Fails(Arc::new(error)),
            };
            (program, tried)
        };
        self.work(start, cx, |engine, (program, tried), cx| {
            engine.javas.tried.insert(program, tried);
            cx.emit(Changed::Settings);
        });
    }

    pub(crate) fn args_trouble(&self) -> Option<SharedString> {
        self.javas.against.clone()
    }

    /// Gives every pack these arguments, and has a Java try them once nobody types any more: it says at once what a game
    /// would not start with.
    pub(crate) fn set_java_args(&mut self, all: Vec<String>, cx: &mut Context<Self>) {
        self.change_defaults(|defaults| defaults.java_args = all, cx);
        self.javas.turn += 1;
        let turn = self.javas.turn;
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(TYPED).await;
            let try_them = |engine: &mut Self, cx: &mut Context<Self>| {
                if engine.javas.turn == turn {
                    engine.try_java_args(turn, cx);
                }
            };
            engine.update(cx, try_them).ok();
        })
        .detach();
    }

    fn try_java_args(&mut self, turn: u32, cx: &mut Context<Self>) {
        let ways = Ways {
            java_args: self.defaults().java_args.clone(),
            ..Ways::default()
        };
        // Without any there is nothing to ask, and the start itself will say it.
        let is_of_pack = |java: &Java| self.javas.of_packs.contains_key(&java.program);
        let java = self
            .javas()
            .find(|java| !java.is_32_bit && !is_of_pack(java));
        let Some(java) = java.filter(|_| !ways.java_args.is_empty()) else {
            self.javas.against = None;
            return cx.emit(Changed::Settings);
        };
        let (launcher, program) = (self.launcher.clone(), java.program.clone());
        let ask = async move || launcher.try_java(&program, None, &ways).await;
        self.work(ask, cx, move |engine, tried, cx| {
            if engine.javas.turn == turn {
                engine.javas.against = match tried {
                    Err(Error::JavaRefused { said }) => Some(said.into()),
                    _ => None,
                };
                cx.emit(Changed::Settings);
            }
        });
    }

    /// Takes in one that lies where nobody looks, and uses it for the versions it is for.
    pub(crate) fn point_out_java(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        self.work(
            async move || launcher.java_at(&path).await,
            cx,
            |engine, java, cx| match java {
                Ok(java) => engine.take_in_java(java, cx),
                Err(error) => engine.say(words::error(&error, cx), cx),
            },
        );
    }

    fn take_in_java(&mut self, java: Java, cx: &mut Context<Self>) {
        let program = java.program.clone();
        let number = number_for(java.major).filter(|_| !java.is_32_bit);
        if self.java_at(&program).is_none() {
            self.javas.chosen.insert(program.clone(), Some(java));
            self.settings
                .change(|settings| settings.javas.push(program.clone()));
        }
        match number {
            Some(number) => self.change_defaults(
                |defaults| {
                    defaults.javas.insert(number, program);
                },
                cx,
            ),
            None => cx.emit(Changed::Settings),
        }
    }

    /// Takes one off the list that somebody has pointed out.
    pub(crate) fn forget_java(&mut self, program: &Path, cx: &mut Context<Self>) {
        self.javas.chosen.remove(program);
        self.settings
            .change(|settings| settings.javas.retain(|known| known != program));
        self.change_defaults(
            |defaults| defaults.javas.retain(|_, known| known != program),
            cx,
        );
    }

    /// Whether it is on the list only because somebody has pointed it out.
    pub(crate) fn is_pointed_out(&self, program: &Path) -> bool {
        self.javas.chosen.contains_key(program)
    }

    /// Gets the newest one with this number.
    pub(crate) fn get_java(&mut self, major: u32, cx: &mut Context<Self>) {
        if let Some(job) = self.coming_java(major).filter(|job| !job.is_done()) {
            // One that had to stop goes on where it was.
            return self.resume(job.id, cx);
        }
        let job = Job::new("", format!("Java {major}"), async move |worker| {
            let get = worker
                .launcher
                .get_java(major, worker.tell(), &worker.cancel);
            get.await.map(drop)
        });
        let job = job.download().then(move |engine, _, cx| {
            engine.has_java(major, cx);
            engine.look_for_javas(true, cx);
        });
        let id = self.begin(job, cx);
        self.javas.coming.insert(major, id);
    }

    /// Deletes one of moru's own.
    pub(crate) fn remove_java(&mut self, program: PathBuf, cx: &mut Context<Self>) {
        let launcher = self.launcher.clone();
        let remove = async move || launcher.remove_java(&program).await;
        self.work_alone(remove, cx, |engine, removed, cx| {
            if let Err(error) = removed {
                engine.say(words::error(&error, cx), cx);
            }
            engine.look_for_javas(true, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_java_is_among_those_for_the_nearest_versions() {
        let numbers = [7, 8, 11, 16, 17, 20].map(number_for);
        let wanted = [None, Some(8), Some(8), Some(16), Some(17), Some(17)];
        assert_eq!(numbers, wanted);
        assert_eq!([21, 23, 25, 26].map(number_for), [21, 21, 25, 25].map(Some));
    }

    #[test]
    fn a_java_is_called_as_people_know_it() {
        let java = |maker: Option<&str>, version: &str| {
            called(&Java {
                program: PathBuf::new(),
                major: 0,
                version: version.to_owned(),
                maker: maker.map(str::to_owned),
                is_32_bit: false,
            })
        };
        assert_eq!(
            java(Some("Eclipse Adoptium"), "21.0.4"),
            "Eclipse Adoptium 21.0.4"
        );
        assert_eq!(
            java(Some("Oracle Corporation"), "1.8.0_421"),
            "Oracle 8u421"
        );
        assert_eq!(
            java(Some("Azul Systems, Inc."), "17.0.9"),
            "Azul Systems 17.0.9"
        );
        assert_eq!(java(None, "25.0.5.1"), "Java 25.0.5.1");
    }
}
