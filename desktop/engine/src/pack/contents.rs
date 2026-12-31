//! What is in a pack: its mods, shaders, resource packs and data packs, what there is to add, and changing them.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};
use moru_frame::{Both, NoCurseForge, Site, words::QUIT_TO_BACK_UP};
use moru_launcher::{
    self as launcher, CancellationToken, Error, Instance, Item, Launcher, Lot, Origin, Project,
    Put, Query, Removed, Sort, Speech as Counted, Step, Tell,
};
use moru_pack::data::{self, Added, Kind, Offer, Offers, Speech, State, Work};
use tokio::time::sleep;

use super::{MB, Page, Part, places::Places, words};
use crate::{
    Changed, Engine, Job, JobId,
    finding::{there, why_nothing},
    showing::Settling,
};

/// How long nobody has typed for the words to be whole.
const TYPED: Duration = Duration::from_millis(250);
/// How many there are to choose from; whoever looks for another one types its name.
const OFFERED: usize = 40;
/// How long the sites' word on what is newest is good for.
const FRESH: Duration = Duration::from_secs(10 * 60);

/// Everything of one kind.
#[derive(Default)]
pub(super) struct Contents {
    pub state: State,
    pub all: Vec<launcher::Content>,
    /// The same as the screen has it.
    pub shown: Arc<Vec<data::Content>>,
    /// The projects the pack itself says its files are from, where Modrinth may say something else later.
    noted: HashSet<String>,
    /// Files with their pictures, by their paths.
    icons: HashMap<String, SharedString>,
    /// Those that came, or were switched on, after the words of the pack were counted last.
    fresh: HashSet<String>,
    /// Counts how often it was read: an answer to an earlier question is an old one.
    turn: u32,
    /// When the sites were asked for what is newer.
    asked: Option<Instant>,
    /// Whether they have ever answered.
    pub knows_newer: bool,
}

/// What somebody looks for to add.
#[derive(Default)]
pub(super) struct Search {
    state: State,
    why: Option<NoCurseForge>,
    words: String,
    found: Vec<Project>,
    cancel: CancellationToken,
    /// Those on their way into the pack.
    coming: HashSet<String>,
}

/// What was done to the mods last.
#[derive(Default)]
pub(super) struct Bench {
    updating: Option<Updating>,
    leaving: Option<Leaving>,
    /// What the last update has put there.
    updated: Vec<Put>,
    failed: Option<Failed>,
    pub added: Option<Added>,
    /// The file of what was added, once it is one mod.
    added_path: Option<String>,
}

struct Updating {
    job: JobId,
    mods: Vec<Named>,
}

/// Mods that go as soon as the worlds are backed up.
struct Leaving {
    job: JobId,
    going: Going,
}

/// Files that are switched off or thrown away.
#[derive(Clone)]
struct Going {
    kind: Kind,
    paths: Vec<String>,
    /// Thrown away, and not only switched off.
    is_removed: bool,
    /// The one a resource pack lies over.
    over: Option<String>,
}

/// Files that went, and what brings them back.
#[derive(Clone)]
struct Gone {
    going: Going,
    removed: Vec<Removed>,
}

impl Going {
    /// The same in a list that was read before.
    fn leave(&self, all: &mut Vec<launcher::Content>) {
        if self.is_removed {
            return all.retain(|content| !self.paths.contains(&content.path));
        }
        for content in all {
            content.is_on &= !self.paths.contains(&content.path);
        }
    }

    async fn go(
        self,
        launcher: &Launcher,
        record: &Instance,
        settling: &Settling,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Gone, Error> {
        let mut removed = Vec::new();
        if self.is_removed {
            let remove = launcher.remove_contents(record, &self.paths, tell, cancel);
            removed = remove.await?;
        } else {
            let kind = kind_of(self.kind);
            let switch = launcher.switch(record, kind, &self.paths, false, tell, cancel);
            switch.await?;
        }
        settling.settle_after(&record.id, &self.paths).await;
        Ok(Gone {
            going: self,
            removed,
        })
    }
}

impl Gone {
    async fn come_back(
        self,
        launcher: &Launcher,
        record: &Instance,
        settling: &Settling,
    ) -> Result<(), Error> {
        let Going {
            kind, paths, over, ..
        } = &self.going;
        for one in &self.removed {
            launcher.bring_back(one).await?;
        }
        match (self.going.is_removed, kind, paths.as_slice()) {
            (true, ..) => {}
            (false, Kind::ResourcePacks, [path]) => {
                launcher.lay_over(record, path, over.as_deref()).await?;
            }
            (false, ..) => {
                let never = CancellationToken::new();
                let switch = launcher.switch(record, kind_of(*kind), paths, true, &|_| {}, &never);
                switch.await?;
            }
        }
        settling.settle_after(&record.id, paths).await;
        Ok(())
    }
}

#[derive(Clone)]
struct Named {
    name: SharedString,
    from: SharedString,
    to: SharedString,
}

struct Failed {
    of: Named,
    details: SharedString,
}

fn kind_of(kind: Kind) -> launcher::Kind {
    match kind {
        Kind::Mods => launcher::Kind::Mod,
        Kind::Shaders => launcher::Kind::Shader,
        Kind::ResourcePacks => launcher::Kind::ResourcePack,
        Kind::DataPacks => launcher::Kind::DataPack,
    }
}

fn both(text: &str) -> Both {
    let text = SharedString::from(text.to_owned());
    Both {
        ko: text.clone(),
        en: text,
    }
}

/// How one of the mods speaks, where that was counted.
fn speech(
    content: &launcher::Content,
    counted: Option<&Counted>,
    fresh: &HashSet<String>,
) -> Option<Speech> {
    let lines = counted?.of_mod(&content.path);
    // One that is off isn't among those that were looked through.
    if lines.is_none() && (!content.is_on || fresh.contains(&content.path)) {
        return None;
    }
    Some(match lines.and_then(|lines| lines.percent()) {
        None => Speech::Wordless,
        Some(_) if lines.is_some_and(|lines| lines.there() == 0) => Speech::Untranslated,
        Some(percent) => Speech::Translated(percent),
    })
}

fn show(
    content: &launcher::Content,
    icon: Option<&SharedString>,
    speech: Option<Speech>,
    places: &Places,
) -> data::Content {
    let pack_version = match &content.origin {
        Origin::Changed { pack } => Some(pack.clone().into()),
        _ => None,
    };
    data::Content {
        id: content.path.clone().into(),
        name: content.name.clone().into(),
        version: content.version.clone().into(),
        author: both(&content.authors.join(", ")),
        size_kb: u32::try_from(content.bytes.div_ceil(1024)).unwrap_or(u32::MAX),
        enabled: content.is_on,
        speech,
        icon: icon.cloned(),
        needed_by: content
            .needed_by
            .iter()
            .map(|name| name.clone().into())
            .collect(),
        update: content
            .update
            .as_ref()
            .map(|release| release.name.clone().into()),
        comes_with: None,
        mine: content.origin == Origin::Mine,
        by_moru: content.origin == Origin::Moru,
        pack_version,
        problem: content.problem.as_ref().map(words::problem),
        note: match content.kind {
            launcher::Kind::Mod => None,
            launcher::Kind::DataPack => Some(applies_in(&content.path, places)),
            _ if content.about.is_empty() => None,
            _ => Some(both(&content.about)),
        },
        has_things: content.has_things,
    }
}

/// The world a data pack belongs to. One that lies in none is there for all of them.
fn applies_in(path: &str, places: &Places) -> Both {
    let folder = path
        .strip_prefix("saves/")
        .and_then(|path| path.split('/').next());
    match folder {
        Some(folder) => both(places.name_of(folder).unwrap_or(folder)),
        None => words::all_worlds(),
    }
}

impl Page {
    /// Whether worlds may lose something when they go.
    fn would_miss(&self, going: &Going, places: &Places) -> bool {
        let mut all = self.contents[going.kind as usize].all.iter();
        let has_things = |content: &launcher::Content| {
            content.has_things && content.is_on && going.paths.contains(&content.path)
        };
        all.any(has_things) && places.may_have_worlds()
    }

    fn names_of(&self, going: &Going) -> Vec<SharedString> {
        let all = self.contents[going.kind as usize].all.iter();
        let asked = all.filter(|content| going.paths.contains(&content.path));
        asked.map(|content| content.name.clone().into()).collect()
    }

    /// Makes anew what the screen has of them, after something about them has become known.
    fn show_contents(&mut self, kind: Kind, places: &Places) {
        let counted = self.speech.as_deref().filter(|_| kind == Kind::Mods);
        let contents = &mut self.contents[kind as usize];
        // Where nobody knows what came with the pack, nobody can say what the person put there.
        let of_pack = |origin: &Origin| matches!(origin, Origin::Pack | Origin::Changed { .. });
        let is_known = contents.all.iter().any(|content| of_pack(&content.origin));
        let shown = contents.all.iter().map(|content| {
            let speech = speech(content, counted, &contents.fresh);
            let icon = contents.icons.get(&content.path);
            let mut shown = show(content, icon, speech, places);
            shown.mine &= is_known;
            shown
        });
        let mut shown: Vec<_> = shown.collect();
        shown.sort_by_key(|content| !content.by_moru);
        contents.shown = Arc::new(shown);
    }

    /// Every mod that is here now has been listened to.
    pub(super) fn has_heard_all(&mut self) {
        self.contents_mut(Kind::Mods).fresh.clear();
    }

    fn contents_mut(&mut self, kind: Kind) -> &mut Contents {
        &mut self.contents[kind as usize]
    }

    /// What somebody looked for to add when no answer came.
    pub(super) fn failed_searches(&self) -> impl Iterator<Item = (Kind, String)> {
        let searches = &self.searches[self.site.unwrap_or_default() as usize];
        let searches = Kind::ALL.into_iter().zip(searches);
        let failed = searches.filter(|(_, search)| search.state == State::Failed);
        failed.map(|(kind, search)| (kind, search.words.clone()))
    }

    fn search_mut(&mut self, site: Site, kind: Kind) -> &mut Search {
        &mut self.searches[site as usize][kind as usize]
    }
}

impl Contents {
    /// Before anybody has looked.
    pub fn unread() -> Self {
        Self {
            state: State::Looking,
            ..Self::default()
        }
    }

    /// Takes what was read just now. What the sites said about files that are still the same stays.
    fn take(&mut self, mut all: Vec<launcher::Content>) -> bool {
        let mut is_known = true;
        let noted = all.iter().filter_map(|content| content.item.as_ref());
        let noted = noted.filter(|item| item.site == launcher::Site::CurseForge);
        self.noted = noted.map(|item| item.project.clone()).collect();
        let before = self.all.iter().map(|before| (before.path.as_str(), before));
        let before: HashMap<&str, &launcher::Content> = before.collect();
        for content in &mut all {
            let same = before.get(content.path.as_str()).filter(|before| {
                (before.bytes, &before.version) == (content.bytes, &content.version)
            });
            match same {
                Some(before) => {
                    content.item = content.item.take().or_else(|| before.item.clone());
                    content.update.clone_from(&before.update);
                }
                None => {
                    is_known = false;
                    if !before.is_empty() {
                        self.fresh.insert(content.path.clone());
                    }
                }
            }
        }
        self.all = all;
        self.state = State::Here;
        is_known
    }

    /// What of a site is there. `by_name`: also what came from elsewhere, as far as it is called the same.
    fn those_of(&self, site: Site, by_name: bool) -> Those<'_> {
        let mut those = Those::default();
        if site == Site::CurseForge {
            those.projects.extend(self.noted.iter().map(String::as_str));
        }
        for content in &self.all {
            match &content.item {
                Some(item) if item.site == there(site) => {
                    those.projects.insert(&item.project);
                }
                _ if by_name => {
                    let names = content.ids.first().into_iter().chain([&content.name]);
                    those.names.extend(names.map(|name| plain(name)));
                }
                _ => {}
            }
        }
        those
    }

    /// Which one lies right under this one, of those that are on.
    fn under(&self, path: &str) -> Option<String> {
        let mut on = self.all.iter().filter(|content| content.is_on);
        on.find(|content| content.path == path)?;
        on.next().map(|content| content.path.clone())
    }
}

/// What a pack has of what a site has.
#[derive(Default)]
struct Those<'a> {
    projects: HashSet<&'a str>,
    names: HashSet<String>,
}

impl Those<'_> {
    fn has(&self, project: &Project) -> bool {
        self.projects.contains(&*project.id) || self.has_name(&project.name, &project.page)
    }

    fn has_name(&self, name: &str, page: &str) -> bool {
        if self.names.is_empty() {
            return false;
        }
        // 「Cloth Config API (Fabric/Forge/NeoForge)」
        let name = match name.rsplit_once(" (") {
            Some((name, more)) if more.ends_with(')') => name,
            _ => name,
        };
        let slug = page.rsplit('/').next().unwrap_or_default();
        let names = [name, slug].map(plain);
        let mut names = names.iter().filter(|name| !name.is_empty());
        names.any(|name| self.names.contains(name))
    }
}

/// 「farmersdelight」, of 「Farmer's Delight」 as well as of `farmers-delight`.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

impl Bench {
    pub fn is_leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// What the last update has replaced is gone for good, so it can't be undone any more.
    pub fn forget_updated(&mut self) {
        self.updated.clear();
    }

    pub fn shown(&self, engine: &Engine) -> Work {
        let leaving = self.leaving.as_ref();
        if let Some((job, paths)) =
            leaving.and_then(|leaving| Some((engine.job(leaving.job)?, &leaving.going.paths)))
        {
            let step = job.far.course.steps().last();
            let (done, of) = step.map_or((0, 0), |step| (step.have.bytes, step.of.bytes));
            // Worlds that are backed up already take no time.
            if of > 0 {
                return Work::BackingUp {
                    mods: paths.iter().map(|path| path.clone().into()).collect(),
                    done_mb: (done / MB) as u32,
                    total_mb: of.div_ceil(MB) as u32,
                };
            }
        }
        let job = self.updating.as_ref();
        let job = job.and_then(|updating| Some((engine.job(updating.job)?, &updating.mods)));
        if let Some((job, mods)) = job {
            let course = &job.far.course;
            let done = match course.step(Step::Place) {
                Some(_) => mods.len(),
                None => {
                    let files = course.step(Step::Get(Lot::Mods));
                    files.map_or(0, |files| files.have.count as usize)
                }
            };
            let done = done.min(mods.len());
            let of = &mods[done.min(mods.len() - 1)];
            return Work::Updating {
                done,
                total: mods.len(),
                name: of.name.clone(),
                from: of.from.clone(),
                to: of.to.clone(),
                percent: job.far.percent,
            };
        }
        if let Some(Failed { of, details }) = &self.failed {
            return Work::Failed {
                name: of.name.clone(),
                version: of.to.clone(),
                details: details.clone(),
            };
        }
        if self.updated.is_empty() {
            return Work::None;
        }
        let main = self.updated.iter().filter(|put| !put.is_needed);
        let said = main.map(|put| match &put.instead {
            Some(old) => format!("{} {} → {}", put.name, old.version, put.version).into(),
            None => format!("{} {}", put.name, put.version).into(),
        });
        Work::Updated(said.collect())
    }

    /// Says of what was just added how much of it speaks the player's language.
    pub fn hear(&mut self, speech: &Counted) {
        let path = self.added_path.as_ref();
        let lines = path.and_then(|path| speech.of_mod(path));
        if let (Some(added), Some(lines)) = (&mut self.added, lines) {
            added.translated = lines.percent().filter(|percent| *percent > 0);
        }
    }
}

/// Puts the pictures of those that have one where the screen can find them.
async fn icons(
    launcher: &Launcher,
    record: &Instance,
    all: Vec<launcher::Content>,
) -> HashMap<String, SharedString> {
    let folder = launcher.root().join("pictures");
    let mut icons = HashMap::with_capacity(all.len());
    for content in all {
        let mut name = DefaultHasher::new();
        (&content.name, &content.version, content.bytes).hash(&mut name);
        let file = folder.join(format!("mod-{:016x}", name.finish()));
        if !file.is_file() {
            let Some(picture) = launcher.picture(record, &content).await else {
                continue;
            };
            let kept =
                std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, picture));
            if kept.is_err() {
                continue;
            }
        }
        icons.insert(content.path, file.to_string_lossy().into_owned().into());
    }
    icons
}

impl Engine {
    /// Makes anew what a page has of one kind, after something about it has become known.
    pub(super) fn show_contents(&mut self, id: &str, kind: Kind) {
        let mut pages = self.pages.all.iter_mut();
        let page = pages.find(|page| page.id == id);
        if let (Some(page), Some(pack)) = (page, self.packs.get(id)) {
            page.show_contents(kind, &pack.places);
        }
    }

    pub(super) fn read_contents(&mut self, id: &str, kind: Kind, cx: &mut Context<Self>) {
        let Some(page) = self.page_mut(id) else {
            return;
        };
        let contents = page.contents_mut(kind);
        contents.turn += 1;
        let turn = contents.turn;
        if contents.state == State::Failed {
            contents.state = State::Looking;
        }
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                launcher.contents(&record, kind_of(kind)).await
            },
            cx,
            move |engine, id, all, cx| {
                let Some(page) = engine.page_mut(id) else {
                    return;
                };
                let contents = page.contents_mut(kind);
                if contents.turn != turn {
                    return;
                }
                let is_known = match all {
                    Ok(all) => contents.take(all),
                    Err(error) => {
                        log::warn!("what is in {id} can't be read: {error}");
                        contents.state = State::Failed;
                        return;
                    }
                };
                let (asked, count) = (contents.asked, contents.all.len());
                if let Some(pack) = engine.pack_mut(id).filter(|_| kind == Kind::Mods) {
                    pack.mods = Some(count);
                }
                engine.show_contents(id, kind);
                if !is_known {
                    engine.get_icons(id, kind, cx);
                }
                if !is_known || asked.is_none_or(|asked| asked.elapsed() > FRESH) {
                    engine.look_for_newer(id, kind, cx);
                }
            },
        );
    }

    fn get_icons(&mut self, id: &str, kind: Kind, cx: &mut Context<Self>) {
        let Some(contents) = self.page(id).map(|page| &page.contents[kind as usize]) else {
            return;
        };
        let all = contents.all.clone();
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| icons(&launcher, &record, all).await,
            cx,
            move |engine, id, icons, _| {
                if let Some(page) = engine.page_mut(id) {
                    page.contents_mut(kind).icons = icons;
                    engine.show_contents(id, kind);
                }
            },
        );
    }

    /// Asks the sites what these are, and whether there is something newer.
    fn look_for_newer(&mut self, id: &str, kind: Kind, cx: &mut Context<Self>) {
        let Some(contents) = self.page_mut(id).map(|page| page.contents_mut(kind)) else {
            return;
        };
        contents.asked = Some(Instant::now());
        let (mut all, turn) = (contents.all.clone(), contents.turn);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                launcher.look_up(&record, &mut all, &cancel).await?;
                Ok::<_, Error>(all)
            },
            cx,
            move |engine, id, all, cx| {
                if let Err(error) = &all {
                    engine.met(error, cx);
                }
                let Some(page) = engine.page_mut(id) else {
                    return;
                };
                let contents = page.contents_mut(kind);
                match all {
                    Ok(all) => {
                        contents.knows_newer = true;
                        let now = std::mem::replace(&mut contents.all, all);
                        if contents.turn != turn {
                            // It was read again meanwhile; what was said about the files is still true.
                            contents.take(now);
                        }
                        engine.show_contents(id, kind);
                    }
                    Err(error) => {
                        log::info!("nobody says what is newer in {id}: {error}");
                        contents.asked = None;
                    }
                }
            },
        );
    }

    /// Does something to what is in a pack. The screen has it at once; what the disk says about it comes after.
    fn change_contents(
        &mut self,
        id: &str,
        kind: Kind,
        now: impl FnOnce(&mut Vec<launcher::Content>),
        change: impl AsyncFnOnce(Launcher, Instance) -> Result<(), Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(page) = self.page_mut(id) {
            now(&mut page.contents_mut(kind).all);
            // What was being read is older than this.
            page.contents_mut(kind).turn += 1;
            self.show_contents(id, kind);
            cx.emit(Changed::Page);
        }
        self.change(id, Part::Contents(kind), change, cx);
    }

    pub(super) fn switch(
        &mut self,
        id: &str,
        kind: Kind,
        paths: &[SharedString],
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<String> = paths.iter().map(ToString::to_string).collect();
        // It would come back by itself with the next start.
        let is_ours = self.page(id).is_some_and(|page| {
            let all = &page.contents[kind as usize].all;
            let ours = |path: &String| {
                all.iter()
                    .any(|content| content.path == *path && content.origin == Origin::Moru)
            };
            paths.len() == 1 && paths.iter().all(ours)
        });
        if is_ours {
            return self.show_in_game(id, on, cx);
        }
        if !on {
            return self.let_go(id, kind, paths, false, cx);
        }
        let (asked, settling) = (paths.clone(), self.settling(cx));
        if let Some(page) = self.page_mut(id) {
            page.contents_mut(kind).fresh.extend(paths.iter().cloned());
        }
        self.change_contents(
            id,
            kind,
            |all| {
                for content in all {
                    if asked.contains(&content.path) {
                        content.is_on = true;
                    } else if kind == Kind::Shaders {
                        // There is only ever one.
                        content.is_on = false;
                    }
                }
            },
            async move |launcher: Launcher, record: Instance| {
                let never = CancellationToken::new();
                let switch = launcher.switch(&record, kind_of(kind), &paths, true, &|_| {}, &never);
                switch.await?;
                settling.settle_after(&record.id, &paths).await;
                Ok(())
            },
            cx,
        );
    }

    pub(super) fn move_pack(&mut self, id: &str, path: &str, up: bool, cx: &mut Context<Self>) {
        let path = path.to_owned();
        let moved = path.clone();
        self.change_contents(
            id,
            Kind::ResourcePacks,
            |all| {
                let Some(at) = all.iter().position(|content| content.path == moved) else {
                    return;
                };
                let other = if up { at.wrapping_sub(1) } else { at + 1 };
                if all.get(other).is_some_and(|other| other.is_on) {
                    all.swap(at, other);
                }
            },
            async move |launcher: Launcher, record: Instance| {
                launcher.move_pack(&record, &path, up).await
            },
            cx,
        );
    }

    pub(super) fn remove_contents(
        &mut self,
        id: &str,
        kind: Kind,
        paths: &[SharedString],
        cx: &mut Context<Self>,
    ) {
        let paths = paths.iter().map(ToString::to_string).collect();
        self.let_go(id, kind, paths, true, cx);
    }

    /// Files are switched off or thrown away. Mods that worlds would miss go only once these are backed up.
    fn let_go(
        &mut self,
        id: &str,
        kind: Kind,
        paths: Vec<String>,
        is_removed: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.page(id) else { return };
        let over = match (kind, paths.as_slice()) {
            (Kind::ResourcePacks, [path]) => page.contents[kind as usize].under(path),
            _ => None,
        };
        let going = Going {
            kind,
            paths,
            is_removed,
            over,
        };
        let names = page.names_of(&going);
        if names.is_empty() {
            return;
        }
        if self.is_with_worlds(id) {
            return self.say(words::AFTER_THE_BACKUP.say(cx), cx);
        }
        let places = self.places(id);
        match places.is_some_and(|places| page.would_miss(&going, places)) {
            true => self.let_go_after_backup(id, going, names, cx),
            false => self.let_go_now(id, going, names, cx),
        }
    }

    fn let_go_now(
        &mut self,
        id: &str,
        going: Going,
        names: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.leave(id, &going, cx);
        let (kind, settling) = (going.kind, self.settling(cx));
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let never = CancellationToken::new();
                let go = going.go(&launcher, &record, &settling, &|_| {}, &never);
                go.await
            },
            cx,
            move |engine, id, gone, cx| {
                match gone {
                    Ok(gone) => engine.say_gone(id, &names, gone, false, cx),
                    Err(error) => engine.say(crate::words::error(&error, cx), cx),
                }
                engine.are_others(id, kind, cx);
            },
        );
    }

    /// That may take a while, and can be stopped.
    fn let_go_after_backup(
        &mut self,
        id: &str,
        going: Going,
        names: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(record) = self.pack(id).map(|pack| pack.record.clone()) else {
            return;
        };
        let (kind, settling, label) = (going.kind, self.settling(cx), names[0].clone());
        let gone = Arc::new(Mutex::new(None));
        let (made, asked) = (gone.clone(), going.clone());
        let job = Job::new(id.to_owned(), label, async move |worker| {
            let (launcher, tell, cancel) = (&worker.launcher, worker.tell(), &worker.cancel);
            let go = asked.clone().go(launcher, &record, &settling, tell, cancel);
            let done = go.await?;
            *made.lock().expect("nobody panics with it") = Some(done);
            Ok(())
        });
        let job = job
            .then(move |engine, id, cx| {
                engine.has_let_go(id, cx);
                let gone = gone.lock().expect("nobody panics with it").take();
                if let Some(gone) = gone {
                    engine.leave(id, &gone.going, cx);
                    let places = engine.places(id);
                    let are_kept = places.is_some_and(|places| places.last_world().is_some());
                    engine.say_gone(id, &names, gone, are_kept, cx);
                }
                engine.are_others(id, kind, cx);
                engine.read_places(id, cx);
            })
            .failed({
                let id = id.to_owned();
                move |engine, error, cx| {
                    engine.has_let_go(&id, cx);
                    let words = match error {
                        Error::Cancelled => words::STOPPED_MODS_STAY.say(cx),
                        Error::DiskFull { .. } => words::NO_ROOM_MODS_STAY.say(cx),
                        Error::Running { .. } => QUIT_TO_BACK_UP.say(cx),
                        error => crate::words::error(error, cx),
                    };
                    engine.say(words, cx);
                    engine.are_others(&id, kind, cx);
                    // Some of the worlds may have got their backup by then.
                    engine.read_places(&id, cx);
                }
            });
        let job = self.begin(job, cx);
        if let Some(page) = self.page_mut(id) {
            page.bench.leaving = Some(Leaving { job, going });
            cx.emit(Changed::Page);
        }
    }

    /// That one is through, however it went.
    fn has_let_go(&mut self, id: &str, cx: &mut Context<Self>) {
        let page = self.page_mut(id);
        if let Some(leaving) = page.and_then(|page| page.bench.leaving.take()) {
            self.forget(leaving.job, cx);
            cx.emit(Changed::Page);
        }
    }

    /// The screen has it at once; what the disk says about it comes after.
    fn leave(&mut self, id: &str, going: &Going, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            let contents = page.contents_mut(going.kind);
            going.leave(&mut contents.all);
            // What was being read is older than this.
            contents.turn += 1;
            self.show_contents(id, going.kind);
            cx.emit(Changed::Page);
        }
    }

    /// Something of this kind may be another now.
    pub(super) fn are_others(&mut self, id: &str, kind: Kind, cx: &mut Context<Self>) {
        self.read_contents(id, kind, cx);
        if kind == Kind::Mods {
            // How much memory a game gets goes by its mods.
            self.read(id, Part::Settings, cx);
        }
        self.count_soon(id, cx);
    }

    /// They are away, and for a moment they can be had back.
    fn say_gone(
        &mut self,
        id: &str,
        names: &[SharedString],
        gone: Gone,
        are_kept: bool,
        cx: &mut Context<Self>,
    ) {
        let going = &gone.going;
        let words = words::have_gone(going.kind, names, going.is_removed, are_kept);
        let id = id.to_owned();
        let back = move |engine: &mut Self, cx: &mut Context<Self>| {
            engine.have_come_back(&id, gone.clone(), cx)
        };
        self.say_with_undo(words.say(cx), back, cx);
    }

    /// What a world has lost in the meantime is in its backup.
    fn have_come_back(&mut self, id: &str, gone: Gone, cx: &mut Context<Self>) {
        let (kind, settling) = (gone.going.kind, self.settling(cx));
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                gone.come_back(&launcher, &record, &settling).await
            },
            cx,
            move |engine, id, back, cx| {
                if let Err(error) = back {
                    engine.say(crate::words::error(&error, cx), cx);
                }
                engine.are_others(id, kind, cx);
            },
        );
    }

    /// Whoever stops the backup keeps the mods.
    pub(super) fn keep_mods(&self, id: &str) {
        let leaving = self.page(id).and_then(|page| page.bench.leaving.as_ref());
        if let Some(job) = leaving.and_then(|leaving| self.job(leaving.job)) {
            job.stop();
        }
    }

    /// The world one plays in, for data packs, which belong to one.
    fn world_for(&self, id: &str, kind: Kind) -> Option<String> {
        let places = self.places(id).filter(|_| kind == Kind::DataPacks)?;
        places.last_world()
    }

    pub(super) fn add_files(
        &mut self,
        id: &str,
        kind: Kind,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let world = self.world_for(id, kind);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let world = world.as_deref();
                let add = launcher.add_files(&record, kind_of(kind), &files, world);
                add.await
            },
            cx,
            move |engine, id, puts, cx| engine.has_added(id, kind, puts, cx),
        );
    }

    pub(super) fn add(
        &mut self,
        id: &str,
        kind: Kind,
        project: SharedString,
        cx: &mut Context<Self>,
    ) {
        let world = self.world_for(id, kind);
        let Some(page) = self.page_mut(id) else {
            return;
        };
        let site = page.site.unwrap_or_default();
        let coming = &mut page.search_mut(site, kind).coming;
        if !coming.insert(project.to_string()) {
            return;
        }
        cx.emit(Changed::Page);
        let item = Item {
            site: there(site),
            project: project.to_string(),
            version: None,
        };
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                let (cancel, kind) = (CancellationToken::new(), kind_of(kind));
                let offer = launcher.offer(&record, kind, &item, &cancel).await?;
                let offer = offer.ok_or(Error::NoVersion { what: item.project })?;
                let world = world.as_deref();
                let add = launcher.add(&record, &offer, world, &|_| {}, &cancel);
                add.await
            },
            cx,
            move |engine, id, puts, cx| {
                if let Some(page) = engine.page_mut(id) {
                    page.search_mut(site, kind).coming.remove(&*project);
                }
                engine.has_added(id, kind, puts, cx);
            },
        );
    }

    fn has_added(
        &mut self,
        id: &str,
        kind: Kind,
        puts: Result<Vec<Put>, Error>,
        cx: &mut Context<Self>,
    ) {
        let puts = match puts {
            Ok(puts) => puts,
            Err(error) => {
                self.met(&error, cx);
                return self.say(crate::words::error(&error, cx), cx);
            }
        };
        let (needed, main): (Vec<_>, Vec<_>) = puts.into_iter().partition(|put| put.is_needed);
        if let (Some(page), Some(first)) = (self.page_mut(id), main.first()) {
            page.bench.added_path = (main.len() == 1).then(|| first.path.clone());
            page.bench.added = Some(Added {
                name: match main.len() {
                    1 => first.name.clone().into(),
                    count => format!("{} +{}", first.name, count - 1).into(),
                },
                with: needed.into_iter().map(|put| put.name.into()).collect(),
                translated: None,
                untranslated: None,
            });
        }
        self.are_others(id, kind, cx);
    }

    pub(super) fn dismiss_added(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            page.bench.added = None;
            cx.emit(Changed::Page);
        }
    }

    /// Where there is something to add to a pack: on the site somebody has chosen, or else on the one the pack is from.
    fn site_of(&self, page: &Page) -> Site {
        page.site.unwrap_or_else(|| {
            let source = self.pack(&page.id);
            let source = source.and_then(|pack| pack.record.source.as_ref());
            let mut sites = Site::ALL.into_iter();
            let own = source.and_then(|source| sites.find(|site| there(*site) == source.site));
            own.filter(|site| self.is_open(*site)).unwrap_or_default()
        })
    }

    /// `chosen`: the site, where somebody has just chosen one.
    pub(super) fn find_offers(
        &mut self,
        id: &str,
        chosen: Option<Site>,
        kind: Kind,
        words: &str,
        cx: &mut Context<Self>,
    ) {
        let own = self.page(id).map(|page| self.site_of(page));
        let (Some(site), Some(page)) = (chosen.or(own), self.page_mut(id)) else {
            return;
        };
        // From now on it stays the one, even if it closes.
        page.site = Some(site);
        if chosen.is_some() {
            cx.emit(Changed::Page);
        }
        let search = page.search_mut(site, kind);
        let words = words.trim().to_owned();
        let is_typing = chosen.is_none() && search.words != words && !words.is_empty();
        if search.words == words && search.state != State::Failed && !search.found.is_empty() {
            return;
        }
        search.cancel.cancel();
        search.cancel = CancellationToken::new();
        search.words.clone_from(&words);
        search.state = State::Looking;
        let (cancel, asked) = (search.cancel.clone(), search.cancel.clone());
        cx.emit(Changed::Page);
        self.ask_about(
            id,
            async move |launcher: Launcher, record: Instance| {
                if is_typing {
                    sleep(TYPED).await;
                }
                let loader = record.loader.as_ref().map(|loader| loader.kind);
                let query = Query {
                    sort: if words.is_empty() {
                        Sort::Downloads
                    } else {
                        Sort::Fit
                    },
                    words,
                    kind: kind_of(kind),
                    game: Some(record.game),
                    loader: loader.filter(|_| kind == Kind::Mods),
                    offset: 0,
                    limit: OFFERED,
                };
                launcher.search(there(site), &query, &cancel).await
            },
            cx,
            move |engine, id, found, cx| {
                if let Err(error) = &found {
                    engine.met(error, cx);
                }
                let page = engine.page_mut(id).filter(|_| !asked.is_cancelled());
                let Some(search) = page.map(|page| page.search_mut(site, kind)) else {
                    return;
                };
                match found {
                    Ok(found) => {
                        search.state = State::Here;
                        search.found = found.projects;
                    }
                    Err(error) => {
                        log::info!("nothing to add to {id}: {error}");
                        search.state = State::Failed;
                        search.why = why_nothing(site, &error);
                        search.found.clear();
                    }
                }
            },
        );
    }

    /// What of a kind there is to add to a pack.
    pub(super) fn offers(&self, page: &Page, kind: Kind) -> Offers {
        let site = self.site_of(page);
        let has_choice = self.has_choice(site);
        let search = &page.searches[site as usize][kind as usize];
        let by_name = has_choice && kind == Kind::Mods && !search.found.is_empty();
        let those = page.contents[kind as usize].those_of(site, by_name);
        let offer = |project: &Project| Offer {
            id: project.id.clone().into(),
            name: project.name.clone().into(),
            author: project.author.clone().into(),
            about: both(&project.about),
            downloads: project.downloads,
            version: SharedString::default(),
            size_kb: 0,
            speech: None,
            icon: project.icon.as_ref().and_then(|url| self.picture(url)),
            needs: Vec::new(),
            installed: those.has(project),
            coming: search.coming.contains(&project.id),
        };
        Offers {
            site,
            has_choice,
            list: search.found.iter().map(offer).collect(),
            state: search.state,
            why: search.why,
        }
    }

    /// Brings one of the mods, or all that nobody else has settled on, to their newest versions.
    pub(super) fn update(&mut self, id: &str, path: Option<&str>, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id) else { return };
        let record = pack.record.clone();
        let is_own = record.source.is_none();
        let Some(page) = self.page_mut(id) else {
            return;
        };
        let mods = page.contents_mut(Kind::Mods);
        let chosen: Vec<launcher::Content> = mods
            .all
            .iter()
            .filter(|content| content.update.is_some())
            .filter(|content| match path {
                Some(path) => content.path == path,
                None => is_own || content.origin == Origin::Mine,
            })
            .cloned()
            .collect();
        if chosen.is_empty() || page.bench.updating.is_some() {
            return;
        }
        let named: Vec<Named> = chosen
            .iter()
            .filter_map(|content| {
                Some(Named {
                    name: content.name.clone().into(),
                    from: content.version.clone().into(),
                    to: content.update.as_ref()?.name.clone().into(),
                })
            })
            .collect();
        page.bench.failed = None;
        page.bench.updated.clear();
        page.bench.added = None;

        let puts = Arc::new(Mutex::new(Vec::new()));
        let (made, first) = (puts.clone(), named[0].clone());
        let label = first.name.clone();
        let job = Job::new(id.to_owned(), label, async move |worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            let update = worker.launcher.update(&record, &chosen, tell, cancel);
            let done = update.await?;
            *made.lock().expect("nobody panics with it") = done;
            Ok(())
        });
        let job = job
            .then(move |engine, id, cx| {
                let done = std::mem::take(&mut *puts.lock().expect("nobody panics with it"));
                if let Some(page) = engine.page_mut(id) {
                    page.bench.updated = done;
                    if let Some(updating) = page.bench.updating.take() {
                        engine.forget(updating.job, cx);
                    }
                }
                engine.are_others(id, Kind::Mods, cx);
            })
            // By then they may be in already.
            .given_up(|engine, id, cx| engine.are_others(id, Kind::Mods, cx))
            .failed({
                let id = id.to_owned();
                move |engine, error, cx| {
                    if let Some(page) = engine.page_mut(&id) {
                        page.bench.updating = None;
                        page.bench.failed = Some(Failed {
                            of: first.clone(),
                            details: error.to_string().into(),
                        });
                        cx.emit(Changed::Page);
                    }
                }
            });
        let job = self.begin(job, cx);
        if let Some(page) = self.page_mut(id) {
            page.bench.updating = Some(Updating { job, mods: named });
            cx.emit(Changed::Page);
        }
    }

    /// Ends an update, or puts away what is said of the last one.
    pub(super) fn cancel_update(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(page) = self.page_mut(id) else {
            return;
        };
        page.bench.failed = None;
        page.bench.updated.clear();
        if let Some(updating) = page.bench.updating.take() {
            self.give_up(updating.job, cx);
        }
        cx.emit(Changed::Page);
        self.read_contents(id, Kind::Mods, cx);
    }

    pub(super) fn undo_update(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(page) = self.page_mut(id) else {
            return;
        };
        let puts = std::mem::take(&mut page.bench.updated);
        cx.emit(Changed::Page);
        self.change(
            id,
            Part::Contents(Kind::Mods),
            async move |launcher: Launcher, record: Instance| {
                launcher.take_out(&record, &puts).await
            },
            cx,
        );
    }

    pub(super) fn back_to_pack(&mut self, id: &str, path: &str, cx: &mut Context<Self>) {
        let mods = self
            .page(id)
            .map(|page| &page.contents[Kind::Mods as usize]);
        let content = mods.and_then(|mods| mods.all.iter().find(|content| content.path == path));
        let Some(content) = content.cloned() else {
            return;
        };
        self.change(
            id,
            Part::Contents(Kind::Mods),
            async move |launcher: Launcher, record: Instance| {
                let cancel = CancellationToken::new();
                let back = launcher.back_to_pack(&record, &content, &|_| {}, &cancel);
                back.await.map(|_| ())
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_from_elsewhere_is_known_by_its_name() {
        let names = ["farmersdelight", "clothconfigv15", "clothconfig", "sodium"];
        let those = Those {
            names: names.map(str::to_owned).into(),
            ..Those::default()
        };
        let has = |name: &str, slug: &str| {
            let page = format!("https://www.curseforge.com/minecraft/mc-mods/{slug}");
            those.has_name(name, &page)
        };
        assert!(has("Farmer's Delight", "farmers-delight-mod"));
        assert!(has(
            "Cloth Config API (Fabric/Forge/NeoForge)",
            "cloth-config"
        ));
        assert!(!has("Sodium Extra", "sodium-extra"));
        // Nothing of these is left to go by.
        assert!(!has("!!", "-"));
    }
}
