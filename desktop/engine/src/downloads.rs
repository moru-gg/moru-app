//! The drawer with what is on its way.

use std::{path::Path, sync::Arc, time::Instant};

use gpui::{App, Entity, SharedString};
use moru_downloads::data::{
    Act, Again, App as TheApp, ByHand, Download, File, Files, Is, Passage, Source, State, Step,
    Stuck, Wanted, What, Why,
};
use moru_frame::{Desk, Now};
use moru_launcher::{self as launcher, Course, Door, Error, Getting, Lot, Version, download};

use crate::{
    Ask, Changed, Engine, Job, JobId, Pack, Progress, Shows, connect, jobs::megabytes, words,
};

const MB: u64 = 1024 * 1024;

pub fn downloads(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Work,
        Changed::Packs,
        Changed::Games,
        Changed::Network,
    ];
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Downloads { shows, ask })
    })
}

struct Downloads {
    shows: Shows<Shown>,
    ask: Ask,
}

#[derive(PartialEq)]
struct Shown {
    downloads: Arc<[Download]>,
    is_detailed: bool,
}

impl Source for Downloads {
    fn downloads(&self) -> Arc<[Download]> {
        self.shows.now().downloads.clone()
    }

    fn is_detailed(&self) -> bool {
        self.shows.now().is_detailed
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| {
            let one = |id: &str| id.parse::<JobId>().unwrap_or_default();
            let all = |engine: &Engine| -> Vec<JobId> {
                let jobs = engine.jobs().filter(|job| job.is_download);
                jobs.map(|job| job.id).collect()
            };
            match act {
                Act::Pause(id) => engine.pause(one(&id), cx),
                Act::PauseAll => {
                    // The last one first, or each would begin the next one.
                    for id in all(engine).into_iter().rev() {
                        engine.pause(id, cx);
                    }
                }
                Act::Resume(id) | Act::Retry(id) => engine.resume(one(&id), cx),
                Act::ResumeAll => {
                    for id in all(engine) {
                        let job = engine.job(id);
                        if job.is_some_and(|job| matches!(job.progress, Progress::Paused)) {
                            engine.resume(id, cx);
                        }
                    }
                }
                Act::Cancel(id) => {
                    let job = one(&id);
                    match engine.job(job).map(Job::is_done) {
                        Some(true) => engine.forget(job, cx),
                        Some(false) => {
                            engine.give_up(job, cx);
                            engine.say(words::DOWNLOAD_STOPPED.say(cx), cx);
                        }
                        // A pack that is being started.
                        None => engine.stop(&id, cx),
                    }
                }
                Act::ForceStop(id) => engine.stop_by_force(&id),
                Act::First(id) => engine.put_first(one(&id), cx),
                Act::OpenPage(id, file) => engine.open_page_of(&id, &file, cx),
                Act::UseApp(id) => engine.ask_the_app(one(&id), cx),
                Act::Mangchi(id, put) => {
                    let pack = engine.job(one(&id)).map(|job| job.pack.to_string());
                    if let Some(pack) = pack {
                        engine.answer_offer(pack, put, cx);
                    }
                }
                Act::Play(id) => {
                    let pack = engine.job(one(&id)).map(|job| job.pack.clone());
                    if let Some(pack) = pack {
                        engine.play(&pack, Door::Title, cx);
                    }
                }
                Act::Detail(is_detailed) => {
                    engine
                        .settings
                        .change(|settings| settings.details_downloads = is_detailed);
                    cx.emit(Changed::Work);
                }
                Act::ChangeFolder(folder) => engine.move_folder(folder, cx),
                Act::EmptyCache => engine.make_room_then(cx, Engine::resume_with_room),
            }
        });
        None
    }
}

fn shown(engine: &Engine, cx: &App) -> Shown {
    let starts = engine.packs().iter().filter_map(|pack| start(engine, pack));
    // A Java that is here leaves nothing to do.
    let jobs = engine
        .jobs()
        .filter(|job| job.is_download && !(job.is_done() && engine.is_java(job.id)))
        .filter(|job| !stands_by(engine, job));
    let jobs = jobs.map(|job| show(engine, job, cx));
    Shown {
        downloads: starts.chain(jobs).collect(),
        is_detailed: engine.settings.now().details_downloads,
    }
}

/// Whether it can't come at the moment, and nobody waits for it: then there is nothing to say.
fn stands_by(engine: &Engine, job: &Job) -> bool {
    let is_held = || match job.progress {
        Progress::Waiting => engine.holds_quiet(),
        Progress::Active => {
            let now = engine.far_of(job).now;
            matches!(now, Some(Now::ForNetwork | Now::ForServer(_)))
        }
        _ => false,
    };
    job.is_quiet() && is_held()
}

fn show(engine: &Engine, job: &Job, cx: &App) -> Download {
    let now = Instant::now();
    let pack = engine.pack(&job.pack);
    let speeds = job.far.pace.seconds(now);
    Download {
        id: job.id.to_string().into(),
        name: job.name.clone(),
        version: job.version.clone(),
        icon: pack
            .or_else(|| engine.pack(&job.like))
            .and_then(|pack| pack.look.icon.clone()),
        what: match (engine.is_java(job.id), engine.is_music(job.id)) {
            (true, _) => What::Java,
            (_, true) => What::Music,
            _ => What::Pack,
        },
        mangchi: job
            .is_done()
            .then(|| engine.offers_mangchi(&job.pack, cx))
            .flatten(),
        far: engine.far_of(job),
        seconds: job.took(now).as_secs() as u32,
        steps: steps(job, pack, engine, now),
        speeds: speeds.into_iter().map(|bytes| bytes / MB as f32).collect(),
        files: files(job.far.course.getting(), now),
        free_mb: engine.jobs.room.map(megabytes),
        says: None,
        closing: None,
        state: state(engine, job, now, cx),
    }
}

fn state(engine: &Engine, job: &Job, now: Instant, cx: &App) -> State {
    let offline = || State::Offline {
        seconds: job.far.stalled(now).as_secs() as u32,
    };
    match &job.progress {
        Progress::Active | Progress::Leaving => match (job.far.by_hand(), job.far.shown().now) {
            (Some(files), _) => {
                let app = match (job.is_in_app, engine.has_the_app_for(job)) {
                    (true, _) => TheApp::AtWork,
                    (false, true) => TheApp::Ready,
                    (false, false) => TheApp::Missing,
                };
                State::ByHand(by_hand(files, app))
            }
            (None, Some(Now::ForNetwork)) => offline(),
            (None, _) => State::Active,
        },
        Progress::Waiting if engine.far_of(job).now == Some(Now::ForNetwork) => offline(),
        Progress::Waiting => State::Waiting,
        Progress::Paused => State::Paused,
        Progress::Failed(error) => trouble(engine, error, cx),
        Progress::Done => State::Done,
    }
}

fn by_hand(files: &[launcher::ByHand], app: TheApp) -> ByHand {
    let files = files.iter().map(|one| Wanted {
        name: one.file.name.clone().into(),
        bytes: one.file.bytes,
        is_here: one.is_here,
    });
    ByHand {
        files: files.collect(),
        app,
    }
}

/// A pack that is being started, until everything in its game is loaded.
fn start(engine: &Engine, pack: &Pack) -> Option<Download> {
    let start = pack.start.as_ref()?;
    let now = Instant::now();
    let far = start.shown(pack.loaded_in);
    let course = &start.far.course;
    let is_launched = start.launched.is_some();
    // What it needs and has already is worth a word here: that is what a start looks at.
    let needs = [Lot::Java, Lot::Game, Lot::Loader];
    let has_loader = pack.record.loader.is_some();
    let needs = needs
        .into_iter()
        .filter(|lot| *lot != Lot::Loader || has_loader);
    let mut steps: Vec<_> = needs
        .map(|lot| {
            let step = launcher::Step::Get(lot);
            let named = named(step, Some(&pack.record.version()), engine);
            match course.step(step) {
                Some(passage) => show_step(named, passage, now),
                None => Passage {
                    is: if is_launched { Is::Here } else { Is::Ahead },
                    ..ahead(named)
                },
            }
        })
        .collect();
    let has_translation = pack.note.as_ref().is_some_and(|note| note.is_in);
    if has_translation {
        steps.push(Passage {
            is: if is_launched { Is::Here } else { Is::Ahead },
            ..ahead(Step::Translation)
        });
    }
    let source = pack.record.source.as_ref();
    let loading = start.loading.unwrap_or_default();
    steps.push(Passage {
        is: if is_launched { Is::UnderWay } else { Is::Ahead },
        count: loading.ready.map(|ready| (ready, loading.mods)),
        seconds: start.launched.map(|at| at.elapsed().as_secs() as u32),
        ..ahead(Step::Launch)
    });
    let speeds = start.far.pace.seconds(now);
    let is_getting = !is_launched && far.megabytes.is_some();
    Some(Download {
        id: pack.record.id.clone().into(),
        name: pack.record.name.clone().into(),
        version: source.map_or_else(Default::default, |source| {
            source.version_name.clone().into()
        }),
        icon: pack.look.icon.clone(),
        what: What::Pack,
        mangchi: None,
        // One of its files was damaged or gone, and the person gets it.
        state: match start.far.by_hand() {
            Some(files) => State::ByHand(by_hand(files, TheApp::Missing)),
            None => State::Active,
        },
        far,
        seconds: start.began.elapsed().as_secs() as u32,
        steps: steps.into(),
        speeds: match is_getting {
            true => speeds.into_iter().map(|bytes| bytes / MB as f32).collect(),
            false => Arc::default(),
        },
        files: match is_getting {
            true => files(course.getting(), now),
            false => Files::default(),
        },
        free_mb: None,
        says: Some(start.says.iter().cloned().collect()),
        closing: pack.closing,
    })
}

fn ahead(step: Step) -> Passage {
    Passage {
        step,
        is: Is::Ahead,
        count: None,
        megabytes: None,
        built: None,
        seconds: None,
    }
}

/// `version` is what the pack runs on, as far as that is known.
fn named(step: launcher::Step, version: Option<&Version>, engine: &Engine) -> Step {
    match step {
        launcher::Step::Get(Lot::Pack) => Step::Pack,
        launcher::Step::Get(Lot::Mods) => Step::Mods,
        launcher::Step::Get(Lot::Game) => Step::Game,
        launcher::Step::Get(Lot::Java) => {
            let game = |version: &Version| engine.games()?.get(&version.game);
            Step::Java(version.and_then(game).map(launcher::Game::java))
        }
        launcher::Step::Get(Lot::Loader) => {
            let loader = version.and_then(|version| version.loader.as_ref());
            let name = loader.map(|loader| format!("{} {}", loader.kind.name(), loader.version));
            Step::Loader(name.map(Into::into))
        }
        launcher::Step::BackUp => Step::BackUp,
        launcher::Step::Place => Step::Ready,
    }
}

/// What it goes through, with what is still ahead of it.
fn steps(job: &Job, pack: Option<&Pack>, engine: &Engine, now: Instant) -> Arc<[Passage]> {
    let course: &Course = &job.far.course;
    // What it runs on is known once its list is open.
    let version = pack.map(|pack| match &pack.coming {
        Some(coming) => coming.version.clone(),
        None => pack.record.version(),
    });
    let known = course.steps().iter();
    let mut steps: Vec<_> = known
        .map(|passage| {
            let named = named(passage.step, version.as_ref(), engine);
            show_step(named, passage, now)
        })
        .collect();
    // It comes after everything else, and nobody says so before. There is nothing to be done with music.
    if course.step(launcher::Step::Place).is_none() && !engine.is_music(job.id) {
        steps.push(ahead(Step::Ready));
    }
    // One that was meant for it goes in once there is a folder for it.
    let is_meant = pack.is_some_and(|pack| pack.note.as_ref().is_some_and(|note| !note.is_in));
    match job.far.translation {
        Some((began, ended)) => steps.push(Passage {
            is: if ended.is_some() {
                Is::Done
            } else {
                Is::UnderWay
            },
            seconds: Some(ended.unwrap_or(now).duration_since(began).as_secs() as u32),
            ..ahead(Step::Translation)
        }),
        None if is_meant => steps.push(ahead(Step::Translation)),
        None => {}
    }
    steps.into()
}

fn show_step(step: Step, passage: &launcher::Passage, now: Instant) -> Passage {
    let launcher::Passage {
        have, of, built, ..
    } = passage;
    let took = passage.took(now);
    Passage {
        step,
        is: match (passage.is_done, took) {
            (true, None) => Is::Here,
            (true, Some(_)) => Is::Done,
            (false, Some(_)) => Is::UnderWay,
            (false, None) => Is::Ahead,
        },
        count: (of.count > 1).then_some((have.count, of.count)),
        megabytes: (of.bytes > 0).then(|| (megabytes(have.bytes), megabytes(of.bytes))),
        built: *built,
        seconds: took.map(|took| took.as_secs() as u32),
    }
}

fn files(getting: &Getting, now: Instant) -> Files {
    let why = |why: download::Why| match why {
        download::Why::Offline => Why::Offline,
        download::Why::Busy(until) => {
            Why::Busy(until.saturating_duration_since(now).as_secs() as u32 + 1)
        }
        download::Why::Wrong => Why::Wrong,
        download::Why::Refused(status) => Why::Refused(status),
    };
    let name = |name: &Arc<str>| SharedString::from(name.clone());
    let mut files = Files {
        done: getting.through,
        ..Files::default()
    };
    for one in &getting.now {
        if !one.host.is_empty() && files.hosts.iter().all(|host| **host != *one.host) {
            files.hosts.push(name(&one.host));
        }
        match one.stuck {
            Some(stuck) => files.stuck.push(Stuck {
                name: name(&one.name),
                host: name(&one.host),
                why: why(stuck),
            }),
            None => files.now.push(File {
                name: name(&one.name),
                bytes: one.bytes,
                of_bytes: one.of_bytes,
            }),
        }
    }
    let arrived = getting.arrived.iter().map(|one| File {
        name: name(&one.name),
        bytes: one.bytes,
        of_bytes: one.bytes,
    });
    files.arrived = arrived.collect();
    let again = getting.again.iter().rev().map(|one| Again {
        name: name(&one.name),
        why: why(one.why),
        times: one.times,
    });
    files.again = again.collect();
    files
}

fn trouble(engine: &Engine, error: &Error, cx: &App) -> State {
    match error {
        Error::WrongFile { url } => State::BadFile {
            file: file_of(url).to_owned().into(),
        },
        Error::DiskFull {
            folder,
            need: Some(need),
            free,
        } => State::NoRoom {
            needed_mb: megabytes(*need),
            free_mb: megabytes(*free),
            disk: disk_of(folder),
            cache_mb: engine
                .jobs
                .to_free
                .map(megabytes)
                .filter(|cache| *cache > 0),
        },
        // The network is there, so it is only this one.
        Error::Offline { host }
            if !engine.is_offline()
                && let Some(who) = words::name_of(host) =>
        {
            State::Failed {
                why: words::no_server(who, cx),
            }
        }
        error => State::Failed {
            why: words::why(error, cx),
        },
    }
}

/// The name a file has at its address.
pub(crate) fn file_of(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

/// 「C:」, or where there are no letters for them, the whole folder.
fn disk_of(folder: &Path) -> SharedString {
    let disk = folder.components().next().filter(|_| cfg!(windows));
    let disk = disk.map(|disk| disk.as_os_str().to_string_lossy().into_owned());
    disk.unwrap_or_else(|| folder.display().to_string()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_called_what_its_address_ends_with() {
        assert_eq!(
            file_of("https://cdn/x/Create%201.jar?a=/b"),
            "Create%201.jar"
        );
        assert_eq!(file_of("sodium.jar"), "sodium.jar");
    }
}
