//! A pack's versions: which there are, what going to one would change, and going there.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use gpui::{App, Context, SharedString};
use moru_frame::{NoCurseForge, Now};
use moru_launcher::{
    self as launcher, CancellationToken, Coming, Error, Inside, Instance, Kin, LastChange,
    Launcher, Preview, Release, Site, Voices, Worlds,
};
use moru_pack::data::{
    self, Back, Change, Channel, Down, Dropped, Fate, Mine, Note, Other, Plan, Planned,
    PlayedWorld, Running, Setting, Settled, Since, State, Step, Updated, Version, Versions,
    WayBack, Why, World,
};

use super::{
    MB,
    notes::notes,
    places::{Handling, ago},
    settings::dress_as,
    words,
};
use crate::{Changed, Engine, Job, JobId, Progress, Worker, install::bring, rate, shared};

pub(super) struct Releases {
    state: State,
    /// Why it failed, where that is known.
    unanswered: Option<NoCurseForge>,
    /// Somebody has asked, and there is no answer yet.
    is_asking: bool,
    /// The newest first.
    all: Vec<Release>,
    /// What was found out about those somebody has looked at, by the site's ids for them.
    looks: HashMap<String, Look>,
    /// What the pack has in it now.
    here: Option<Inside>,
    /// How it came to the version it has.
    last: Option<LastChange>,
    plans: Vec<(SharedString, Planned)>,
    /// What versions consist of, by their names.
    opened: HashMap<SharedString, Arc<launcher::Pack>>,
    /// The version that is to be planned as soon as it is known which there are.
    wanted: Option<SharedString>,
    /// Ends the planning of a version nobody looks at any more.
    cancel: CancellationToken,
    change: Option<Changing>,
    /// The pack that was just made beside this one, until somebody has been led there.
    beside: Option<SharedString>,
    file: Option<Dropped>,
    /// What was in that file.
    given: Option<Arc<launcher::Pack>>,
}

#[derive(Default)]
struct Look {
    state: State,
    notes: Vec<Note>,
    inside: Option<Inside>,
}

/// A version of a pack that is to be made one of its own.
enum Wanted {
    Opened(Arc<launcher::Pack>),
    Listed(launcher::Item),
}

struct Changing {
    job: JobId,
    plan: Plan,
    /// The worlds become what they were before the last change.
    restores: bool,
    /// When somebody asked for it, in milliseconds since 1970.
    began: u64,
}

impl Default for Releases {
    fn default() -> Self {
        Self {
            state: State::Looking,
            unanswered: None,
            is_asking: false,
            all: Vec::new(),
            looks: HashMap::new(),
            here: None,
            last: None,
            plans: Vec::new(),
            opened: HashMap::new(),
            wanted: None,
            cancel: CancellationToken::new(),
            change: None,
            beside: None,
            file: None,
            given: None,
        }
    }
}

/// Nobody waits for it once the page is gone.
impl Drop for Releases {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn count(many: usize) -> u32 {
    u32::try_from(many).unwrap_or(u32::MAX)
}

fn megabytes(bytes: u64) -> f32 {
    bytes as f32 / MB as f32
}

/// 「NeoForge 21.1.219」, or only its name where nobody says which.
fn loader_of(version: &launcher::Version) -> SharedString {
    match &version.loader {
        Some(loader) => format!("{} {}", loader.kind.name(), loader.version).into(),
        None => SharedString::default(),
    }
}

/// Of several with one name only the one that is most like the pack: one name is all a person has to tell them apart.
fn told_apart(all: Vec<Release>, record: &Instance) -> Vec<Release> {
    let installed = record
        .source
        .as_ref()
        .and_then(|source| source.version.as_ref());
    let loader = record.loader.as_ref().map(|loader| loader.kind);
    let likeness = |release: &Release| {
        (
            installed.is_some() && release.item.version.as_ref() == installed,
            loader.is_some_and(|loader| release.loaders.contains(&loader)),
            release.games.contains(&record.game),
        )
    };
    let mut told: Vec<Release> = Vec::with_capacity(all.len());
    let mut places: HashMap<String, usize> = HashMap::with_capacity(all.len());
    for release in all {
        match places.get(&release.name) {
            Some(at) if likeness(&release) > likeness(&told[*at]) => told[*at] = release,
            Some(_) => {}
            None => {
                places.insert(release.name.clone(), told.len());
                told.push(release);
            }
        }
    }
    told
}

/// Why a site said nothing. Of the others there is no more to say than that.
fn unanswered(site: Site, error: &Error) -> Option<NoCurseForge> {
    let error = (site == Site::CurseForge).then_some(error);
    error.and_then(crate::words::no_curseforge)
}

/// The work that brings a pack to another version, whoever began it.
fn job_of<'e>(engine: &'e Engine, pack: &crate::Pack) -> Option<&'e Job> {
    let is_change = pack.coming.as_ref().is_some_and(|coming| !coming.is_new);
    let mut jobs = engine
        .jobs()
        .filter(|job| job.is_download && !job.is_done());
    jobs.find(|job| is_change && job.pack == pack.id())
}

impl Releases {
    fn find(&self, name: &str) -> Option<&Release> {
        self.all.iter().find(|release| release.name == name)
    }

    /// Where the version the pack has is among them.
    fn at(&self, pack: &crate::Pack) -> Option<usize> {
        let source = pack.record.source.as_ref()?;
        let by_id =
            |release: &Release| source.version.is_some() && release.item.version == source.version;
        let by_name = |release: &Release| release.name == source.version_name;
        let mut all = self.all.iter();
        all.clone()
            .position(by_id)
            .or_else(|| all.position(by_name))
    }

    /// What its site calls the version the pack has. What a pack calls itself in its own file is often another name.
    pub fn now(&self, pack: &crate::Pack) -> Option<SharedString> {
        Some(self.all[self.at(pack)?].name.clone().into())
    }

    /// The newest finished version, if that isn't the one the pack has.
    pub fn newer(&self, pack: &crate::Pack) -> Option<SharedString> {
        let is_finished = |release: &Release| release.channel == launcher::Channel::Release;
        let newest = self.all.iter().position(is_finished)?;
        (newest < self.at(pack)?).then(|| self.all[newest].name.clone().into())
    }

    pub fn plans(&self, engine: &Engine) -> Vec<(SharedString, Planned)> {
        let plans = self.plans.iter().map(|(name, plan)| {
            let plan = match plan {
                Planned::Failed(why) => Planned::Failed(why.map(|why| engine.by_now(why))),
                plan => plan.clone(),
            };
            (name.clone(), plan)
        });
        plans.collect()
    }

    /// The versions nobody could say something about: what is new in them, and what going there would change.
    pub fn missed(&self) -> (Vec<SharedString>, Vec<SharedString>) {
        let is_unread = |release: &&Release| {
            let look = release.item.version.as_ref();
            let look = look.and_then(|version| self.looks.get(version));
            look.is_some_and(|look| look.state == State::Failed)
        };
        let unread = self.all.iter().filter(is_unread);
        let unplanned = self.plans.iter();
        let unplanned = unplanned.filter(|(_, plan)| matches!(plan, Planned::Failed(_)));
        (
            unread.map(|release| release.name.clone().into()).collect(),
            unplanned.map(|(name, _)| name.clone()).collect(),
        )
    }

    fn plan(&self, name: &str) -> Option<&Planned> {
        let plan = self.plans.iter().find(|(to, _)| to == name);
        plan.map(|(_, plan)| plan)
    }

    /// Nobody waits for what going to a version would change.
    pub fn stop_planning(&mut self) {
        self.cancel.cancel();
        self.wanted = None;
        self.plans
            .retain(|(_, plan)| !matches!(plan, Planned::Looking(_)));
    }

    fn change_plan(&mut self, name: &str, change: impl FnOnce(&mut Plan)) {
        let plan = self.plans.iter_mut().find(|(to, _)| to == name);
        if let Some((_, Planned::Here(plan))) = plan {
            change(Arc::make_mut(plan));
        }
    }

    fn set_plan(&mut self, name: &SharedString, plan: Planned) {
        match self.plans.iter_mut().find(|(to, _)| to == name) {
            Some((_, there)) => *there = plan,
            None => self.plans.push((name.clone(), plan)),
        }
    }

    pub fn shown(&self, engine: &Engine, pack: &crate::Pack, cx: &App) -> Versions {
        let at = self.at(pack);
        let list = self.all.iter().enumerate();
        Versions {
            list: list
                .map(|(place, release)| self.version(release, at == Some(place), pack))
                .collect(),
            state: self.state,
            unanswered: self.unanswered.map(|why| engine.by_now(why)),
            from: {
                let source = pack.record.source.as_ref();
                let site = source.map(|source| source.site);
                let site = site.filter(|site| *site != Site::File);
                crate::words::site(site.unwrap_or(Site::Modrinth)).into()
            },
            change: self.changing(engine, pack, cx),
            way_back: self.way_back(pack),
            beside: self.beside.clone(),
            file: self.file.clone().map(|file| match file {
                Dropped::NoAnswer { file, why, from } => Dropped::NoAnswer {
                    file,
                    why: engine.by_now(why),
                    from,
                },
                file => file,
            }),
        }
    }

    fn version(&self, release: &Release, is_here: bool, pack: &crate::Pack) -> Version {
        let look = release
            .item
            .version
            .as_ref()
            .and_then(|id| self.looks.get(id));
        let inside = look.and_then(|look| look.inside.as_ref());
        let runs_on = match is_here {
            true => Some(pack.record.version()),
            false => inside.and_then(|inside| inside.version.clone()),
        };
        let difference = inside.zip(self.here.as_ref()).filter(|_| !is_here);
        Version {
            name: release.name.clone().into(),
            date: words::day(release.published),
            minecraft: match &runs_on {
                Some(version) => version.game.clone().into(),
                None => release.games.first().cloned().unwrap_or_default().into(),
            },
            loader: match (&runs_on, release.loaders.first()) {
                (Some(version), _) => loader_of(version),
                (None, Some(kind)) => kind.name().into(),
                (None, None) => SharedString::default(),
            },
            channel: match release.channel {
                launcher::Channel::Release => Channel::Release,
                launcher::Channel::Beta | launcher::Channel::Alpha => Channel::Beta,
            },
            size_mb: inside.map(|inside| megabytes(inside.bytes)),
            translated: None,
            difference: difference.map(|(inside, here)| {
                let than = inside.than(here);
                data::Difference {
                    added: count(than.added),
                    removed: count(than.removed),
                    updated: count(than.updated),
                }
            }),
            notes: look.map(|look| look.notes.clone()).unwrap_or_default(),
            read: look.map_or(State::Looking, |look| look.state),
        }
    }

    /// They are about going there from the version there was.
    fn forget_plans(&mut self) {
        self.plans.clear();
        self.opened.clear();
    }

    fn changing(&self, engine: &Engine, pack: &crate::Pack, cx: &App) -> Change {
        let changing = self.change.as_ref();
        let own = changing.and_then(|one| Some((one, engine.job(one.job)?)));
        let restored = changing.is_some_and(|changing| changing.restores);
        let (plan, job) = match own {
            Some((changing, job)) => (changing.plan.clone(), job),
            // One that goes on where it was when moru was closed: what it changes was shown then.
            None => match job_of(engine, pack) {
                Some(job) => (self.barely(pack), job),
                None => return Change::None,
            },
        };
        let plan = Box::new(plan);
        match &job.progress {
            Progress::Done => Change::Done {
                plan,
                backup: own.and_then(|(changing, _)| self.backed_up_since(changing.began)),
                restored,
            },
            Progress::Failed(error) => Change::Failed {
                plan,
                why: match &**error {
                    Error::WrongFile { .. } => Why::BadFile,
                    Error::Offline { .. } => Why::Unreachable,
                    Error::DiskFull { .. } => Why::NoRoom,
                    error => Why::Other(crate::words::why(error, cx)),
                },
                kept: {
                    let getting = job.far.course.getting();
                    getting.through + getting.reused
                },
                details: error.to_string().into(),
            },
            _ => Change::Running(plan, running(job)),
        }
    }
}

fn running(job: &Job) -> Running {
    let (far, getting) = (job.far.shown(), job.far.course.getting());
    let (done, of) = match far.now {
        Some(
            Now::Mods(done, of)
            | Now::Game(done, of)
            | Now::Building(done, of)
            | Now::Placing(done, of),
        ) => (done, of),
        _ => (0, 0),
    };
    let largest = getting.now.first().map(|file| file.name.clone());
    Running {
        step: match far.now {
            Some(Now::ForGame | Now::BackUp) => Step::BackUp,
            Some(Now::Placing(..)) => Step::Switch,
            Some(Now::Building(..)) => Step::Verify,
            _ => Step::Fetch,
        },
        done,
        of,
        file: largest.map(SharedString::from).unwrap_or_default(),
        percent: far.percent,
        done_mb: megabytes(getting.have.bytes()),
        total_mb: megabytes(getting.of.bytes()),
        speed: far.speed,
        left: far.left,
        reused: getting.reused,
    }
}

/// What the launcher found out, in the words of the screen. `speed` is what the network gives, in bytes a second.
fn planned(
    names: (SharedString, SharedString),
    down: bool,
    all: Preview,
    speed: Option<f32>,
) -> Plan {
    let named = |all: Vec<launcher::Named>| all.into_iter().map(|one| one.name.into()).collect();
    let mine = all.mine.into_iter().map(|mine| Mine {
        name: mine.name.into(),
        version: (!mine.version.is_empty()).then(|| mine.version.into()),
        fate: match mine.fate {
            launcher::Fate::Stays | launcher::Fate::Newer { .. } => Fate::Kept,
            launcher::Fate::OnAgain => Fate::OnAgain,
            launcher::Fate::InThePack => Fate::Shared,
            launcher::Fate::Updated { .. } => Fate::Fitted,
            launcher::Fate::Off => Fate::TurnedOff,
        },
    });
    let settings = all.settings.into_iter().map(|setting| Setting {
        settled: match setting.beside {
            Some(beside) => Settled::Replaced {
                kept_as: beside
                    .rsplit('/')
                    .next()
                    .unwrap_or(&beside)
                    .to_owned()
                    .into(),
            },
            None if setting.new == 0 => Settled::Kept,
            None => Settled::Merged {
                mine: count(setting.kept),
                new: count(setting.new),
            },
        },
        file: setting.path.into(),
    });
    let world = all.worlds.into_iter().next().filter(|_| down);
    Plan {
        from: names.0,
        to: names.1,
        down,
        mods: (count(all.mods.0), count(all.mods.1)),
        added: named(all.adds),
        removed: named(all.drops),
        updated: all
            .updates
            .into_iter()
            .map(|update| Updated {
                name: update.name.into(),
                from: update.from.into(),
                to: update.to.into(),
            })
            .collect(),
        mine: mine.collect(),
        off: named(all.off),
        settings: settings.collect(),
        translated: None,
        new_lines: 0,
        my_lines: 0,
        counted: State::Here,
        estimate: None,
        minecraft: (all.was.game.into(), all.will.game.clone().into()),
        loader: loader_of(&all.will),
        download_mb: megabytes(all.bytes),
        seconds: speed.map_or(0, |speed| (all.bytes as f32 / speed) as u32),
        played: world.map(|world| PlayedWorld {
            name: world.name.into(),
            last_played: ago(world.last_played),
            backup: world.backed_up.map(words::moment),
        }),
    }
}

impl Releases {
    /// When the last change backed up the worlds, if it is the one that was begun then.
    fn backed_up_since(&self, began: u64) -> Option<SharedString> {
        let last = self.last.as_ref().filter(|last| last.at >= began)?;
        let made = last.worlds.iter().map(|(_, at)| *at).max()?;
        Some(words::moment(made))
    }

    /// To the version there was before the last change, whenever that was. How one goes there depends on the worlds that were
    /// opened since, so there is none before these are known.
    fn way_back(&self, pack: &crate::Pack) -> Option<WayBack> {
        let last = self.last.as_ref()?;
        let before = last.from.as_ref()?;
        let is_it =
            |release: &&Release| before.version.is_some() && release.item.version == before.version;
        let known = self.all.iter().find(is_it);
        let to = known.map_or(&before.version_name, |release| &release.name);
        let to = SharedString::from(to.clone());
        let places = &pack.places;
        let worlds = places.are_known().then(|| places.opened_since(last.at))?;
        let made = |world: &World| {
            let mut kept = last.worlds.iter();
            kept.find(|(name, _)| *name == *world.id).map(|(_, at)| *at)
        };
        // One that came with this version has no backup from before it.
        let backups: Option<Vec<u64>> = worlds.iter().map(made).collect();
        let backup = backups.and_then(|all| all.first().copied());
        let since = (!worlds.is_empty()).then(|| Since {
            backup: backup.map(words::moment),
            has_files: known.is_some() || self.opened.contains_key(&to),
            worlds,
        });
        Some(WayBack { to, since })
    }

    /// Only from where to where.
    fn barely(&self, pack: &crate::Pack) -> Plan {
        let record = &pack.record;
        let written = record.source.as_ref().map(|source| &source.version_name);
        let coming = pack.coming.as_ref();
        let to = coming.map(|coming| {
            let known = self.all.iter().find(|release| {
                coming.to.version.is_some() && release.item.version == coming.to.version
            });
            known.map_or(&coming.to.version_name, |release| &release.name)
        });
        let will = coming.map_or_else(|| record.version(), |coming| coming.version.clone());
        Plan {
            from: self
                .now(pack)
                .or_else(|| written.map(|name| name.clone().into()))
                .unwrap_or_default(),
            to: to.cloned().unwrap_or_default().into(),
            down: false,
            mods: (0, 0),
            added: Vec::new(),
            removed: Vec::new(),
            updated: Vec::new(),
            mine: Vec::new(),
            off: Vec::new(),
            settings: Vec::new(),
            translated: None,
            new_lines: 0,
            my_lines: 0,
            counted: State::Here,
            estimate: None,
            minecraft: (record.game.clone().into(), will.game.clone().into()),
            loader: loader_of(&will),
            download_mb: 0.,
            seconds: 0,
            played: None,
        }
    }
}

impl Engine {
    /// Asks which versions there are of a pack.
    pub(super) fn find_versions(&mut self, id: &str, cx: &mut Context<Self>) {
        let source = self.pack(id).and_then(|pack| pack.record.source.clone());
        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        if releases.is_asking {
            return;
        }
        let known = source.and_then(|source| Some((source.site, source.project?)));
        let Some((site, project)) = known.filter(|(site, _)| *site != Site::File) else {
            // Nobody else has made it, or nobody knows who.
            releases.state = State::Here;
            return cx.emit(Changed::Page);
        };
        releases.is_asking = true;
        if releases.all.is_empty() {
            releases.state = State::Looking;
        }
        cx.emit(Changed::Page);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                let all = launcher.releases(site, &project, &cancel).await?;
                Ok::<_, Error>(told_apart(all, &record))
            },
            cx,
            move |engine, id, all, cx| {
                if let Err(error) = &all {
                    engine.met(error, cx);
                }
                let Some(releases) = engine.page_mut(id).map(|page| &mut page.releases) else {
                    return;
                };
                releases.is_asking = false;
                match all {
                    Ok(all) => {
                        releases.all = all;
                        releases.state = State::Here;
                    }
                    Err(error) => {
                        log::info!("nobody says which versions {id} has: {error}");
                        if releases.all.is_empty() {
                            releases.state = State::Failed;
                            releases.unanswered = unanswered(site, &error);
                        }
                    }
                }
                if let Some(wanted) = releases.wanted.take() {
                    engine.plan_version(id, wanted, cx);
                }
            },
        );
    }

    /// Reads what the pack has in it now, to tell what is different in other versions, and how it came to this one.
    pub(super) fn look_inside(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                tokio::join!(launcher.inside(&record), launcher.last_change(&record.id))
            },
            cx,
            |engine, id, (inside, last), _| {
                if let Some(page) = engine.page_mut(id) {
                    page.releases.here = inside.ok();
                    page.releases.last = last.ok().flatten();
                }
            },
        );
    }

    /// Finds out what its maker writes about a version, and what is in it.
    pub(super) fn look_into_version(
        &mut self,
        id: &str,
        name: SharedString,
        cx: &mut Context<Self>,
    ) {
        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        let item = releases.find(&name).map(|release| release.item.clone());
        let Some((item, version)) = item.and_then(|item| Some((item.clone(), item.version?)))
        else {
            return;
        };
        let is_known = releases.looks.get(&version);
        if is_known.is_some_and(|look| look.state != State::Failed) {
            return;
        }
        let looking = Look {
            state: State::Looking,
            ..Look::default()
        };
        releases.looks.insert(version.clone(), looking);
        self.ask_about(
            id,
            async move |launcher: Launcher, _: Instance| {
                let cancel = CancellationToken::new();
                tokio::join!(
                    launcher.changes(&item, &cancel),
                    launcher.look_into(&item, &cancel),
                )
            },
            cx,
            move |engine, id, (changes, inside), cx| {
                if let Err(error) = &changes {
                    engine.met(error, cx);
                }
                let Some(releases) = engine.page_mut(id).map(|page| &mut page.releases) else {
                    return;
                };
                let look = releases.looks.entry(version).or_default();
                look.state = match &changes {
                    Ok(_) => State::Here,
                    Err(_) => State::Failed,
                };
                look.notes = changes.map(|text| notes(&text)).unwrap_or_default();
                look.inside = inside.ok();
            },
        );
    }

    /// Finds out what going to a version would change.
    pub(super) fn plan_version(&mut self, id: &str, to: SharedString, cx: &mut Context<Self>) {
        let speed = self.jobs().find_map(|job| job.far.speed());
        let Some(pack) = self.pack(id) else { return };
        let written = pack.record.source.as_ref();
        let written = written.map(|source| SharedString::from(source.version_name.clone()));
        let Some(releases) = self.page(id).map(|page| &page.releases) else {
            return;
        };
        let from = releases.now(pack).or(written).unwrap_or_default();
        let here = releases.at(pack);
        let there = releases.all.iter().position(|release| release.name == to);
        let down = there.zip(here).is_some_and(|(there, here)| there > here);
        let item = releases.find(&to).map(|release| release.item.clone());
        let site = item.as_ref().map_or(Site::File, |item| item.site);
        let opened = releases.opened.get(&to).cloned();

        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        if !matches!(releases.plan(&to), Some(Planned::Here(_))) {
            releases.set_plan(&to, Planned::default());
        }
        if opened.is_none() && item.is_none() {
            match releases.state {
                State::Looking => releases.wanted = Some(to),
                State::Here => releases.set_plan(&to, Planned::Failed(None)),
                State::Failed => releases.set_plan(&to, Planned::Failed(releases.unanswered)),
            }
            return cx.emit(Changed::Page);
        }
        releases.cancel.cancel();
        releases.cancel = CancellationToken::new();
        let (cancel, asked) = (releases.cancel.clone(), releases.cancel.clone());
        cx.emit(Changed::Page);
        let hears = {
            let (id, to, asked) = (id.to_owned(), to.clone(), asked.clone());
            move |engine: &mut Self, far, cx: &mut Context<Self>| {
                let releases = engine.page_mut(&id).map(|page| &mut page.releases);
                if let Some(releases) = releases.filter(|_| !asked.is_cancelled())
                    && matches!(releases.plan(&to), Some(Planned::Looking(_)))
                {
                    releases.set_plan(&to, Planned::Looking(far));
                    cx.emit(Changed::Page);
                }
            }
        };
        let teller = self.hear_from(hears, cx);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let tell = |stage| teller.tell(stage);
                let pack = match (opened, item) {
                    (Some(pack), _) => pack,
                    (None, Some(item)) => {
                        // Of a pack that another launcher put there, the file of its own version comes as well.
                        let first = if record.place.is_some() { 50. } else { 90. };
                        teller.share(0., first);
                        let opened = launcher.open_release(&item, &tell, &cancel).await?;
                        teller.share(first, 100.);
                        Arc::new(opened)
                    }
                    (None, None) => return Err(Error::Cancelled),
                };
                let preview = launcher.preview(&record.id, &pack, &tell, &cancel);
                let preview = preview.await?;
                Ok((pack, preview))
            },
            cx,
            move |engine, id, found, cx| {
                if let Err(error) = &found {
                    engine.met(error, cx);
                }
                let releases = engine.page_mut(id).map(|page| &mut page.releases);
                let Some(releases) = releases.filter(|_| !asked.is_cancelled()) else {
                    return;
                };
                match found {
                    Ok((pack, preview)) => {
                        let mut plan = planned((from, to.clone()), down, preview, speed);
                        // What was counted the last time stays until it has been counted anew.
                        if let Some(Planned::Here(last)) = releases.plan(&to) {
                            plan.translated = last.translated;
                            (plan.new_lines, plan.my_lines) = (last.new_lines, last.my_lines);
                        }
                        releases.set_plan(&to, Planned::Here(Arc::new(plan)));
                        releases.opened.insert(to.clone(), pack);
                        engine.hear_voices(id, to, cx);
                    }
                    Err(error) => {
                        log::info!("nobody says what {to} would change in {id}: {error}");
                        releases.set_plan(&to, Planned::Failed(unanswered(site, &error)));
                    }
                }
            },
        );
    }

    /// Counts how the pack would speak in the version that is looked at.
    fn hear_voices(&mut self, id: &str, to: SharedString, cx: &mut Context<Self>) {
        let Some(languages) = self.languages(cx) else {
            return;
        };
        let Some(releases) = self.page(id).map(|page| &page.releases) else {
            return;
        };
        let Some(pack) = releases.opened.get(&to).cloned() else {
            return;
        };
        let cancel = releases.cancel.clone();
        if let Some(page) = self.page_mut(id) {
            let looks = |plan: &mut Plan| plan.counted = State::Looking;
            page.releases.change_plan(&to, looks);
        }
        let (bench, skips) = (self.bench(), self.translating.skips());
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let sources = rate::sources(&launcher, &record, bench.as_ref(), skips);
                launcher
                    .voices(&record.id, &pack, &languages, &sources, &cancel)
                    .await
            },
            cx,
            move |engine, id, voices, _| {
                // Nobody looks at it any more, or it is being counted anew.
                if matches!(voices, Err(Error::Cancelled)) {
                    return;
                }
                if let Some(page) = engine.page_mut(id) {
                    let hears = |plan: &mut Plan| hear(plan, voices.ok().as_ref());
                    page.releases.change_plan(&to, hears);
                }
            },
        );
    }

    pub(super) fn change_version(
        &mut self,
        id: &str,
        to: &SharedString,
        down: Option<Down>,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.page(id) else { return };
        let releases = &page.releases;
        let (Some(Planned::Here(plan)), Some(pack)) = (releases.plan(to), releases.opened.get(to))
        else {
            return;
        };
        let (plan, pack) = (Plan::clone(plan), pack.clone());
        if down == Some(Down::Copy) {
            return self.go_beside(id, &plan.to, Wanted::Opened(pack), cx);
        }
        let worlds = match down {
            Some(Down::Restore) => Worlds::AsBefore,
            _ => Worlds::AsTheyAre,
        };
        let places = self.places(id);
        let has_worlds = places.is_some_and(|places| places.last_world().is_some());
        let restores = has_worlds && worlds == Worlds::AsBefore;
        let bench = self.bench();
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                // It comes back when the other version is there, as far as it fits that one.
                shared::take_out(&launcher, bench.as_ref(), &record.id).await?;
                launcher.begin_change(&record.id, &pack, worlds).await?;
                launcher.coming(&record.id).await
            },
            cx,
            move |engine, id, coming: Result<Option<Coming>, Error>, cx| match coming {
                Ok(Some(coming)) => {
                    let job = engine.go_on(id, &coming, cx);
                    if let Some(page) = engine.page_mut(id) {
                        page.releases.file = None;
                        page.releases.change = Some(Changing {
                            job,
                            plan,
                            restores,
                            began: crate::play::now(),
                        });
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    engine.say(crate::words::error(&error, cx), cx);
                    engine.put_translation(id, cx);
                }
            },
        );
    }

    /// A version gets a pack of its own, with everything this one has but its worlds. It is among the downloads from the
    /// moment somebody asks for it.
    fn go_beside(
        &mut self,
        id: &str,
        version: &SharedString,
        wanted: Wanted,
        cx: &mut Context<Self>,
    ) {
        let Some(here) = self.pack(id) else { return };
        let name = format!("{} {version}", here.record.name);
        let (look, of, from) = (here.look.clone(), id.to_owned(), id.to_owned());
        let label = name.clone();
        let begin = async move |worker: &Worker| {
            let launcher = &worker.launcher;
            // Most of it are the files that come after this.
            worker.share(0, 0., 10.);
            let pack = match &wanted {
                Wanted::Opened(pack) => pack.clone(),
                Wanted::Listed(item) => {
                    let open = launcher.open_release(item, worker.tell(), &worker.cancel);
                    Arc::new(open.await?)
                }
            };
            let beside = launcher.begin_beside(&of, &name, &pack, worker.tell(), &worker.cancel);
            let beside = beside.await?;
            // Nothing that was translated here is for this one.
            shared::take_out(launcher, None, &beside.id).await?;
            dress_as(launcher, &beside.id, &look);
            worker.share(0, 10., 100.);
            Ok(beside)
        };
        let lead = move |engine: &mut Self, id: &str, cx: &mut Context<Self>| {
            if let Some(page) = engine.page_mut(&from) {
                page.releases.beside = Some(id.to_owned().into());
                cx.emit(Changed::Page);
            }
        };
        let job = bring(label, version.to_string(), self.site.clone(), begin);
        self.begin(job.like(id.to_owned()).download().made(lead), cx);
    }

    /// Gives up a change that is under way or didn't work, and forgets one that is done.
    pub(super) fn end_change(&mut self, id: &str, cx: &mut Context<Self>) {
        self.put_change_away(id, cx);
        if let Some(page) = self.page_mut(id) {
            page.releases.beside = None;
        }
        if let Some(job) = self.job_of_change(id) {
            if let Some(page) = self.page_mut(id) {
                page.releases.change = None;
            }
            self.give_up(job, cx);
            cx.emit(Changed::Page);
        }
    }

    /// Forgets the last change if it is done: what is asked from now on is about the version there is then.
    pub(super) fn put_change_away(&mut self, id: &str, cx: &mut Context<Self>) {
        let change = self.page(id).and_then(|page| page.releases.change.as_ref());
        let Some(job) = change.map(|changing| changing.job) else {
            return;
        };
        if self.job(job).is_none_or(Job::is_done) {
            if let Some(page) = self.page_mut(id) {
                page.releases.change = None;
                page.releases.forget_plans();
            }
            self.forget(job, cx);
            cx.emit(Changed::Page);
        }
    }

    /// What brings a pack to another version right now, or has failed to.
    fn job_of_change(&self, id: &str) -> Option<JobId> {
        let own = self.page(id)?.releases.change.as_ref();
        let own = own.and_then(|changing| self.job(changing.job));
        own.or_else(|| job_of(self, self.pack(id)?))
            .map(|job| job.id)
    }

    pub(super) fn retry_change(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.job_of_change(id) {
            self.resume(job, cx);
        }
    }

    /// Back to how everything was before the last change. What was played since is backed up first.
    pub(super) fn take_back_change(&mut self, id: &str, back: Back, cx: &mut Context<Self>) {
        self.put_change_away(id, cx);
        let (Some(pack), Some(page)) = (self.pack(id), self.page(id)) else {
            return;
        };
        let Some(WayBack { to, since }) = page.releases.way_back(pack) else {
            return;
        };
        if back == Back::Beside {
            let opened = page.releases.opened.get(&to).cloned().map(Wanted::Opened);
            let listed = page.releases.find(&to);
            let listed = listed.map(|release| Wanted::Listed(release.item.clone()));
            if let Some(wanted) = opened.or(listed) {
                self.go_beside(id, &to, wanted, cx);
            }
            return;
        }
        let keep = pack
            .places
            .to_keep((words::STOPPED_VERSION_STAYS, words::NO_ROOM_VERSION_STAYS));
        let (worlds, handling) = match (back, since) {
            (Back::Worlds, Some(since)) => {
                let back = Handling {
                    back_to: since.backup,
                    ..keep
                };
                (Worlds::AsBefore, back)
            }
            _ => (Worlds::AsTheyAre, keep),
        };
        let id_of_pack = id.to_owned();
        let off = Arc::new(Mutex::new(0));
        let went_off = off.clone();
        let bench = self.bench();
        let work = async move |worker: crate::jobs::Worker| {
            let (launcher, id) = (&worker.launcher, &id_of_pack);
            // It comes back when the other version is there, as far as it fits that one.
            shared::take_out(launcher, bench.as_ref(), id).await?;
            let undo = launcher.undo_change(id, worlds, worker.tell(), &worker.cancel);
            let off = undo.await?;
            *went_off.lock().expect("nobody panics with it") = off.len();
            Ok(())
        };
        let after = move |engine: &mut Self, id: &str, is_done: bool, cx: &mut Context<Self>| {
            if is_done {
                let off = *off.lock().expect("nobody panics with it");
                engine.say(words::back_to(&to, off).say(cx), cx);
                if let Some(page) = engine.page_mut(id) {
                    page.releases.forget_plans();
                }
            }
            engine.put_translation(id, cx);
        };
        self.handle_worlds(id, handling, work, after, cx);
    }

    /// Finds out whether a file is a version of this pack, another pack, or none at all.
    pub(super) fn look_at_file(&mut self, id: &str, file: PathBuf, cx: &mut Context<Self>) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let name = SharedString::from(name.into_owned());
        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        releases.file = Some(Dropped::Looking { file: name.clone() });
        cx.emit(Changed::Page);
        let from = file.clone();
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                let mut pack = launcher.open_file(&file, &cancel).await?;
                let kin = launcher.kin(&record, &mut pack, &cancel).await?;
                Ok::<_, Error>((kin, Arc::new(pack)))
            },
            cx,
            move |engine, id, opened, cx| match opened {
                Ok((Kin::Same, _)) => {
                    engine.forget_file(id, cx);
                    engine.say(words::SAME_VERSION.say(cx), cx);
                }
                Ok((Kin::Version, pack)) => engine.take_version(id, name, pack, cx),
                Ok((Kin::Other, pack)) => engine.take_other(id, name, pack, cx),
                Err(error) => {
                    log::info!("{name} is no pack: {error}");
                    engine.met(&error, cx);
                    // Of what is in a file only the numbers of CurseForge's have to be asked for.
                    let file = match crate::words::no_curseforge(&error) {
                        Some(why) => Dropped::NoAnswer {
                            file: name,
                            why,
                            from,
                        },
                        None => Dropped::Unknown { file: name },
                    };
                    if let Some(page) = engine.page_mut(id) {
                        page.releases.file = Some(file);
                    }
                }
            },
        );
    }

    /// A file with another version of the pack: shows right away what going there would change.
    fn take_version(
        &mut self,
        id: &str,
        file: SharedString,
        pack: Arc<launcher::Pack>,
        cx: &mut Context<Self>,
    ) {
        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        let known = releases.all.iter().find(|release| {
            release.item.version.is_some() && release.item.version == pack.source.version
        });
        let version = known.map_or(&pack.source.version_name, |release| &release.name);
        let version = SharedString::from(version.clone());
        releases.opened.insert(version.clone(), pack);
        releases.file = Some(Dropped::Version {
            file,
            version: version.clone(),
        });
        self.plan_version(id, version, cx);
    }

    /// A file with another pack.
    fn take_other(
        &mut self,
        id: &str,
        file: SharedString,
        pack: Arc<launcher::Pack>,
        cx: &mut Context<Self>,
    ) {
        self.look_for_games(cx);
        let game = self.games().and_then(|games| games.get(&pack.version.game));
        let java = game.map_or(0, |game| game.java() as u8);
        let Some(releases) = self.page_mut(id).map(|page| &mut page.releases) else {
            return;
        };
        releases.file = Some(Dropped::Other(Box::new(Other {
            file,
            name: pack.source.name.clone().into(),
            icon: None,
            version: pack.source.version_name.clone().into(),
            loader: loader_of(&pack.version),
            minecraft: pack.version.game.clone().into(),
            mods: count(pack.mods()),
            translated: None,
            size_mb: megabytes(pack.bytes()).ceil() as u32,
            java,
        })));
        releases.given = Some(pack);
        cx.emit(Changed::Page);
    }

    pub(super) fn forget_file(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            (page.releases.file, page.releases.given) = (None, None);
            cx.emit(Changed::Page);
        }
    }

    /// Makes a pack of its own of the file.
    pub(super) fn install_file(&mut self, id: &str, cx: &mut Context<Self>) {
        let page = self.page_mut(id);
        let Some(pack) = page.and_then(|page| page.releases.given.take()) else {
            return;
        };
        self.forget_file(id, cx);
        let name = pack.source.name.clone();
        let job = self.unpack(name.clone(), pack, cx);
        let job = job.made(|engine, _, cx| engine.find_pictures(cx));
        self.begin(job, cx);
        self.say(words::new_pack(&name).say(cx), cx);
    }
}

fn hear(plan: &mut Plan, voices: Option<&Voices>) {
    let shares = voices.and_then(|voices| {
        let (now, then) = (voices.now.all(), voices.then.all());
        Some((now.percent()?, then.percent()?))
    });
    if let Some((voices, shares)) = voices.zip(shares) {
        plan.translated = Some(shares);
        plan.new_lines = count(voices.new_lines);
        plan.my_lines = count(voices.then.all().here);
    }
    plan.counted = match shares {
        Some(_) => State::Here,
        None => State::Failed,
    };
}
