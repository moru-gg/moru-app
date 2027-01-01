//! A pack's page: read when somebody comes to look at it, and kept for as long as he may come back.

mod contents;
mod game;
mod notes;
mod places;
mod settings;
mod versions;
mod voices;
mod words;

use std::{cell::RefCell, path::PathBuf, sync::Arc, time::Duration};

use gpui::{App, Context, Entity, SharedString};
use moru_frame::{Both, Desk, Far, Site, Word};
use moru_launcher::{Error, Instance, Launcher, Lines, Purpose, Speaker, Speech, Whose};
use moru_pack::data::{
    Act, Backdrop, Behind, Can, Choices, Counted, Game, Kind, Language, Languages, Numbers, Offers,
    Pack, Planned, Reading, Source, State, Versions,
};
use moru_workbench::words::LANGUAGES_OF_THE_GAME;

use crate::{
    Ask, Changed, Engine, Phase, Shows, Tally, connect,
    look::{self, Picture},
};
use contents::{Bench, Contents, Search};
pub(crate) use places::Places;
use versions::Releases;
use voices::Voices;

/// How many pages are kept: the one that is looked at, and the last ones before it. Whoever comes back finds one as he left
/// it.
const KEPT: usize = 12;
/// How soon somebody is on a page who was led there because of what it says.
const LED: Duration = Duration::from_secs(2);
const MB: u64 = 1024 * 1024;

pub fn pack(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let follow = |engine: Entity<Engine>, changed: &Changed, cx: &mut App| match changed {
        // Of all that is under way a page only shows what is done to its pack.
        Changed::Work if engine.read(cx).works_on_a_page() => {
            engine.update(cx, |_, cx| cx.emit(Changed::Page));
        }
        // Its game may have been started from anywhere.
        Changed::Packs => engine.update(cx, Engine::watch_games),
        Changed::Network if !engine.read(cx).is_offline() => engine.update(cx, Engine::ask_again),
        _ => {}
    };
    cx.subscribe(engine, follow).detach();
    let of = &[
        Changed::Page,
        Changed::Settings,
        Changed::Packs,
        Changed::Clock,
        Changed::Accounts,
        Changed::Games,
        Changed::Pictures,
        Changed::Translating,
        Changed::Network,
    ];
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Screen { shows, ask })
    })
}

struct Screen {
    shows: Shows<Shown>,
    ask: Ask,
}

/// Every pack by its id: the pages as they are, of the others what is on their cover.
#[derive(PartialEq)]
struct Shown {
    packs: Vec<(SharedString, Arc<Pack>, Option<Sheets>)>,
    /// Whether these are all there are, and not only none yet.
    are_known: bool,
    can: Can,
}

/// What stands beside a page.
#[derive(Clone, PartialEq)]
struct Sheets {
    offers: [Arc<Offers>; 4],
    choices: Arc<Choices>,
    versions: Arc<Versions>,
    plans: Vec<(SharedString, Planned)>,
}

impl Shown {
    fn sheets(&self, id: &str) -> Option<&Sheets> {
        self.packs.iter().find(|(of, ..)| of == id)?.2.as_ref()
    }
}

impl Source for Screen {
    fn pack(&self, id: &str) -> Arc<Pack> {
        let shown = self.shows.now();
        let there = shown.packs.iter().find(|(of, ..)| of == id);
        let none = || {
            Arc::new(Pack {
                is_gone: shown.are_known,
                ..nobody(id)
            })
        };
        there.map_or_else(none, |(_, pack, _)| pack.clone())
    }

    fn offers(&self, id: &str, kind: Kind) -> Arc<Offers> {
        let shown = self.shows.now();
        let sheets = shown.sheets(id);
        sheets.map_or_else(Arc::default, |sheets| sheets.offers[kind as usize].clone())
    }

    fn choices(&self, id: &str) -> Arc<Choices> {
        let shown = self.shows.now();
        let sheets = shown.sheets(id);
        sheets.map_or_else(Arc::default, |sheets| sheets.choices.clone())
    }

    fn can(&self) -> Can {
        self.shows.now().can
    }

    fn versions(&self, id: &str) -> Arc<Versions> {
        let shown = self.shows.now();
        let sheets = shown.sheets(id);
        let unread = || {
            Arc::new(Versions {
                state: State::Looking,
                ..Versions::default()
            })
        };
        sheets.map_or_else(unread, |sheets| sheets.versions.clone())
    }

    fn plan(&self, id: &str, version: &str) -> Planned {
        let shown = self.shows.now();
        let plans = shown.sheets(id).map(|sheets| &sheets.plans);
        let plan = plans.and_then(|plans| plans.iter().find(|(to, _)| to == version));
        plan.map_or_else(Planned::default, |(_, plan)| plan.clone())
    }

    fn act(&mut self, id: &str, act: Act) -> Option<SharedString> {
        let id = id.to_owned();
        self.ask.of(move |engine, cx| engine.act_on(&id, act, cx));
        None
    }
}

/// The pages that are kept, the one looked at last first.
#[derive(Default)]
pub(crate) struct Pages {
    all: Vec<Page>,
}

impl Pages {
    fn look_at(&mut self, id: &str) {
        let at = self.all.iter().position(|page| page.id == id);
        if let Some(at) = at.filter(|at| *at > 0) {
            let page = self.all.remove(at);
            self.all.insert(0, page);
        }
    }
}

pub(crate) struct Page {
    id: String,
    /// What stood beside it the last time that somebody looked.
    sheets: RefCell<Option<Sheets>>,
    contents: [Contents; 4],
    /// Where somebody looks for more, once he has.
    site: Option<Site>,
    /// By the site.
    searches: [[Search; 4]; 2],
    /// What is being done to the mods.
    bench: Bench,
    settings: settings::Settings,
    releases: Releases,
    /// Whether somebody has found its version by the name its site has for it when he came. A pack often says another one.
    was_named: bool,
    voices: Voices,
    game: game::Watch,
    /// How it speaks, once somebody has counted.
    speech: Option<Arc<Speech>>,
    /// Somebody has asked for it to be counted again, or something in it is another by now.
    counts_again: bool,
}

/// What of a page may be different after something was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Contents(Kind),
    Places,
    Screenshots,
    Settings,
}

impl Page {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            sheets: RefCell::default(),
            contents: std::array::from_fn(|_| Contents::unread()),
            site: None,
            searches: Default::default(),
            bench: Bench::default(),
            settings: settings::Settings::default(),
            releases: Releases::default(),
            was_named: false,
            voices: Voices::default(),
            game: game::Watch::default(),
            speech: None,
            counts_again: false,
        }
    }
}

fn shown(engine: &Engine, cx: &App) -> Shown {
    let looked_at = engine.pages.all.first().map(|page| &*page.id);
    let packs = engine.packs().iter().map(|pack| {
        let page = engine.page(pack.id());
        let id = SharedString::from(pack.id().to_owned());
        let sheets = page.and_then(|page| {
            let mut sheets = page.sheets.borrow_mut();
            // It takes a while to make them, and nobody sees those of the others.
            if sheets.is_none() || looked_at == Some(pack.id()) {
                *sheets = Some(Sheets {
                    offers: Kind::ALL.map(|kind| Arc::new(engine.offers(page, kind))),
                    choices: Arc::new(engine.choices(pack)),
                    versions: Arc::new(page.releases.shown(engine, pack, cx)),
                    plans: page.releases.plans(engine),
                });
            }
            sheets.clone()
        });
        (id, Arc::new(show(engine, pack, page, cx)), sheets)
    });
    Shown {
        packs: packs.collect(),
        are_known: engine.knows_packs(),
        can: Can {
            choose: true,
            translate: true,
            translate_mod: true,
            translate_map: true,
            make_shortcut: true,
            ..Can::default()
        },
    }
}

/// The picture that stands behind a pack: the one that was chosen, as long as there is one, or else the best there is.
pub(crate) fn behind(pack: &crate::Pack) -> Option<SharedString> {
    let look = &pack.look;
    let chosen = match &look.behind {
        look::Behind::Auto => None,
        look::Behind::Menu => pack.menu.clone(),
        look::Behind::Screenshot => pack.screenshot(),
        look::Behind::Own(picture) => Some(picture.clone()),
    };
    chosen.or_else(|| best(pack))
}

fn best(pack: &crate::Pack) -> Option<SharedString> {
    let cover = pack.look.cover.as_ref();
    let best = cover.or(pack.menu.as_ref());
    best.or(pack.places.last_picture()).cloned()
}

/// All that could stand there.
fn backdrops(pack: &crate::Pack) -> Vec<Backdrop> {
    let chosen = &pack.look.behind;
    let one = |what: Behind, picture: Option<SharedString>, is_on: bool| {
        picture.map(|picture| Backdrop {
            what,
            picture,
            is_on,
        })
    };
    let own = match chosen {
        look::Behind::Own(picture) => Some(picture.clone()),
        _ => None,
    };
    let path = PathBuf::from(own.as_deref().unwrap_or_default());
    let all = [
        one(Behind::Auto, best(pack), *chosen == look::Behind::Auto),
        one(
            Behind::Menu,
            pack.menu.clone(),
            *chosen == look::Behind::Menu,
        ),
        one(
            Behind::Screenshot,
            pack.screenshot(),
            *chosen == look::Behind::Screenshot,
        ),
        one(Behind::Own(path), own, true),
    ];
    all.into_iter().flatten().collect()
}

/// One that isn't there any more, for as long as its page still is.
fn nobody(id: &str) -> Pack {
    Pack {
        id: id.to_owned().into(),
        is_gone: false,
        name: SharedString::default(),
        local_name: None,
        author: SharedString::default(),
        loader_name: SharedString::default(),
        loader_version: SharedString::default(),
        minecraft: SharedString::default(),
        version: SharedString::default(),
        version_read: None,
        newer: None,
        coming: None,
        art: None,
        icon: None,
        launcher: None,
        own: true,
        game: Game::Off,
        closing: None,
        place: None,
        offers_sign_in: false,
        played_for: None,
        last_played: None,
        reading: Reading {
            contents: [State::Looking; 4],
            newer: State::Looking,
            worlds: State::Looking,
            screenshots: State::Looking,
            translations: State::Looking,
            settings: State::Looking,
        },
        languages: Languages::default(),
        by_mod: false,
        only_whole: false,
        seen: Default::default(),
        translating: None,
        has_result: false,
        other_ai: None,
        gift: None,
        by_name: None,
        has_new_worlds: false,
        with_offer: None,
        translations: Vec::new(),
        chosen: None,
        side_by_side: None,
        translated: None,
        numbers: None,
        lines: None,
        counts_again: false,
        is_uncounted: false,
        estimate: None,
        checking: None,
        mangchi: None,
        without_mangchi: None,
        mod_files: None,
        recent: Vec::new(),
        worlds: Vec::new(),
        servers: Vec::new(),
        world_work: Default::default(),
        backups: None,
        removed_world: None,
        screenshots: Vec::new(),
        backdrops: Vec::new(),
        settings: Default::default(),
        mods: Arc::default(),
        shaders: Arc::default(),
        resource_packs: Arc::default(),
        data_packs: Arc::default(),
        work: Default::default(),
        added: None,
    }
}

/// What packs are translated from and into, and what else they could be.
fn languages(engine: &Engine, cx: &App) -> Languages {
    let (from, to) = engine.usual_languages(cx);
    let others = LANGUAGES_OF_THE_GAME.iter().map(|(id, _)| *id);
    let others = others.filter(|id| *id != from && *id != to);
    Languages {
        others: others
            .map(|id| Language {
                id: id.into(),
                name: language_name(id),
            })
            .collect(),
        from: language_name(&from),
        to: language_name(&to),
    }
}

/// 「한국어」 for `ko_kr`.
pub(crate) fn language_name(id: &str) -> Both {
    let known = LANGUAGES_OF_THE_GAME.iter().find(|(known, _)| *known == id);
    known.map_or_else(
        || Both {
            ko: id.to_owned().into(),
            en: id.to_owned().into(),
        },
        |(_, Word(ko, en))| Both {
            ko: (*ko).into(),
            en: (*en).into(),
        },
    )
}

fn show(engine: &Engine, pack: &crate::Pack, page: Option<&Page>, cx: &App) -> Pack {
    let (record, look) = (&pack.record, &pack.look);
    let runs_on = pack.runs_on();
    let loader = runs_on.loader.as_ref();
    let version = pack.version_name();
    let shown = Pack {
        id: record.id.clone().into(),
        name: record.name.clone().into(),
        local_name: look.korean.clone(),
        loader_name: loader.map_or_else(SharedString::default, |loader| loader.kind.name().into()),
        loader_version: loader.map_or_else(SharedString::default, |loader| {
            loader.version.clone().into()
        }),
        minecraft: runs_on.game.clone().into(),
        version: version.unwrap_or_default().to_owned().into(),
        art: behind(pack),
        icon: look.icon.clone(),
        author: look.maker.clone().unwrap_or_default(),
        launcher: record
            .place
            .as_ref()
            .map(|place| place.launcher.name().into()),
        languages: languages(engine, cx),
        // Before its list is here, nobody knows what one on its way is from.
        own: record.source.is_none() && !pack.is_new(),
        coming: pack.is_new().then(|| engine.coming_of(&record.id)),
        translated: pack.translated,
        ..nobody(&record.id)
    };
    // Of one that isn't whole yet there is nothing to show.
    if pack.is_new() {
        return shown;
    }
    let (places, sums) = (&pack.places, engine.sums(&record.id));
    // This much is known of every pack, and is there the moment somebody comes to it.
    let shown = Pack {
        played_for: played_for(pack.played_for),
        last_played: pack.played.max(places.last_at()).map(places::ago),
        game: game::game(engine, pack, page),
        closing: pack.closing,
        place: pack.place.clone(),
        offers_sign_in: engine.players().is_empty(),
        reading: Reading {
            worlds: places.state,
            screenshots: places.screenshots_state,
            translations: engine.state_of_offers(&record.id, cx),
            ..shown.reading
        },
        by_mod: engine.shows_by_mod(&record.id),
        only_whole: !engine.takes_parts(&record.id),
        seen: engine.when_seen(&record.id, &engine.usual_languages(cx).1, false),
        translating: engine.unfinished(&record.id),
        has_result: engine.finished(&record.id).is_some(),
        other_ai: engine.plan_beside(&record.id),
        has_new_worlds: engine.misses_a_world(&record.id),
        with_offer: engine.tally(&record.id).and_then(Tally::with_offer),
        mod_files: pack.mods,
        gift: engine.gift(pack, sums.map(|sums| sums.all)),
        by_name: engine.asked_by_name(&record.id, cx),
        translations: engine.shown_offers(&record.id),
        chosen: engine.offer_in(pack),
        translated: sums
            .and_then(|sums| sums.all.percent())
            .or(shown.translated),
        numbers: sums.map(|sums| sums.numbers),
        lines: engine.tally(&record.id).map(counted),
        is_uncounted: engine.is_uncountable(&record.id),
        estimate: engine.estimate(pack.id()),
        without_mangchi: pack.without_mangchi.clone(),
        recent: places.recent(),
        worlds: places.worlds(),
        servers: places.servers(),
        world_work: places.work(engine),
        backups: places.backups(&record.game),
        removed_world: places.removed(),
        screenshots: places.screenshots(),
        backdrops: backdrops(pack),
        settings: settings::shown(engine, pack),
        ..shown
    };
    let Some(page) = page else {
        return shown;
    };
    // The mod shows the translations where it is in the pack and has some. Everywhere else their files go in.
    let shown = match page.voices.is_by_mod() {
        true => Pack {
            reading: Reading {
                translations: page.voices.state,
                ..shown.reading
            },
            gift: None,
            // What the mod has is there for everybody, and is looked for without a name.
            by_name: None,
            translations: page.voices.shown(),
            chosen: page.voices.chosen(),
            ..shown
        },
        false => shown,
    };
    let [mods, shaders, resource_packs, data_packs] = &page.contents;
    Pack {
        // It has the name he has read for as long as he stays.
        version_read: (!page.was_named).then(|| shown.version.clone()),
        version: page.releases.now(pack).unwrap_or(shown.version),
        newer: page.releases.newer(pack),
        reading: Reading {
            contents: page.contents.each_ref().map(|contents| contents.state),
            newer: match page.contents[Kind::Mods as usize].knows_newer {
                true => State::Here,
                false => State::Looking,
            },
            settings: page.settings.state(),
            ..shown.reading
        },
        counts_again: engine.counts_again(&record.id),
        mangchi: page.settings.mangchi(),
        mods: mods.shown.clone(),
        shaders: shaders.shown.clone(),
        resource_packs: resource_packs.shown.clone(),
        data_packs: data_packs.shown.clone(),
        work: page.bench.shown(engine),
        added: page.bench.added.clone(),
        ..shown
    }
}

/// In minutes; less than one is one.
fn played_for(played: Duration) -> Option<u32> {
    let minutes = played.as_secs().div_ceil(60);
    (minutes > 0).then(|| u32::try_from(minutes).unwrap_or(u32::MAX))
}

fn counted(tally: Tally) -> Counted {
    let count = |lines: usize| u32::try_from(lines).unwrap_or(u32::MAX);
    Counted {
        done: count(tally.done),
        all: count(tally.all),
    }
}

pub(crate) fn numbers(speech: &Speech) -> Numbers {
    let count = |lines: usize| u32::try_from(lines).unwrap_or(u32::MAX);
    let speakers = speech.speakers.iter();
    let quests = speakers.filter_map(|speaker| speaker.lines.get(&Purpose::Quests));
    let speakers = speech.speakers.iter();
    let mods = speakers.filter(|speaker| matches!(speaker.whose, Whose::Mod(_)));
    let mods: Vec<_> = mods.map(Speaker::all).collect();
    let is_translated = |lines: &&Lines| lines.there() * 2 > lines.all;
    Numbers {
        quest_lines: count(quests.map(|lines| lines.all).sum()),
        lines_left: count(speech.all().left()),
        mods_translated: count(mods.iter().filter(is_translated).count()),
        mods_translatable: count(mods.len()),
    }
}

impl Engine {
    fn page(&self, id: &str) -> Option<&Page> {
        self.pages.all.iter().find(|page| page.id == id)
    }

    fn page_mut(&mut self, id: &str) -> Option<&mut Page> {
        self.pages.all.iter_mut().find(|page| page.id == id)
    }

    /// Whether something is under way for a pack whose page is kept.
    fn works_on_a_page(&self) -> bool {
        self.jobs()
            .any(|job| !job.is_done() && self.page(&job.pack).is_some())
    }

    /// How far the first version of a pack is.
    fn coming_of(&self, id: &str) -> Far {
        let mut jobs = self.jobs();
        let job = jobs.find(|job| job.is_download && job.pack == id);
        job.map(|job| self.far_of(job)).unwrap_or_default()
    }

    fn act_on(&mut self, id: &str, act: Act, cx: &mut Context<Self>) {
        // Another screen may lead right to something on it.
        if self.page(id).is_none() {
            self.open_page(id, cx);
            if act == Act::Open {
                return;
            }
        }
        self.pages.look_at(id);
        let leaves_it = matches!(act, Act::Open | Act::OpenFolder(_) | Act::RemovePack);
        if self.pack(id).is_some_and(crate::Pack::is_new) && !leaves_it {
            return self.say(crate::words::why(&Error::Coming, cx), cx);
        }
        match act {
            Act::Open => self.open_page(id, cx),

            Act::Enable(kind, paths, on) => self.switch(id, kind, &paths, on, cx),
            Act::Remove(kind, paths) => self.remove_contents(id, kind, &paths, cx),
            Act::Move(path, up) => self.move_pack(id, &path, up, cx),
            Act::FindOffers(kind, words) => self.find_offers(id, None, kind, &words, cx),
            Act::FindOn(site, kind, words) => self.find_offers(id, Some(site), kind, &words, cx),
            Act::Add(kind, project) => self.add(id, kind, project, cx),
            Act::AddFiles(kind, files) => self.add_files(id, kind, files, cx),
            Act::Update(path) => self.update(id, Some(&path), cx),
            Act::UpdateAll => self.update(id, None, cx),
            Act::BackToPack(path) => self.back_to_pack(id, &path, cx),
            Act::CancelUpdate => self.cancel_update(id, cx),
            Act::KeepMods => self.keep_mods(id),
            Act::UndoUpdate => self.undo_update(id, cx),
            Act::DismissAdded => self.dismiss_added(id, cx),

            Act::Play => self.enter(id, None, cx),
            Act::PlayIn(place) => self.enter(id, Some(&place), cx),
            Act::StopGame => self.stop(id, cx),
            Act::ForceStop => self.stop_by_force(id),
            Act::FixAndPlay => self.mend(id, cx),
            Act::GetLauncher => Self::open_official_page(cx),
            Act::PlayOfficially => self.play_there(id, cx),
            Act::SignIn => self.sign_in_for(id, cx),
            Act::OpenPage(page) => cx.open_url(&page),
            Act::OpenFolder(folder) => self.open_folder(id, folder, cx),
            Act::Duplicate => self.duplicate(id, cx),
            Act::RemovePack => self.remove_pack(id, cx),

            Act::FindVersions => self.find_versions(id, cx),
            Act::LookIntoVersion(version) => self.look_into_version(id, version, cx),
            Act::PlanVersion(version) => self.plan_version(id, version, cx),
            Act::StopPlanning => {
                if let Some(page) = self.page_mut(id) {
                    page.releases.stop_planning();
                    cx.emit(Changed::Page);
                }
            }
            Act::ChangeVersion { to, down, .. } => self.change_version(id, &to, down, cx),
            Act::CancelChange | Act::EndChange => self.end_change(id, cx),
            Act::RetryChange => self.retry_change(id, cx),
            Act::TakeBackChange(back) => self.take_back_change(id, back, cx),
            Act::LookAtFile(file) => self.look_at_file(id, file, cx),
            Act::ForgetFile => self.forget_file(id, cx),
            Act::InstallFile => self.install_file(id, cx),

            Act::ImportWorld(from) => self.import_world(id, from, cx),
            Act::BackUp(world) => self.back_up(id, &world, cx),
            Act::StopBackup => self.stop_backup(id),
            Act::LookAtBackups(world) => self.look_at_backups(id, &world, cx),
            Act::Restore(backup) => self.restore(id, &backup, cx),
            Act::DuplicateWorld(world) => self.duplicate_world(id, world, cx),
            Act::RemoveWorld(world) => self.remove_world(id, &world, cx),
            Act::UndoRemoveWorld => self.bring_world_back(id, cx),

            Act::SetMemory(wanted) => self.want_memory(id, wanted, cx),
            Act::SetJava(java) => self.set_java(id, java, cx),
            Act::SetAccount(account) => self.set_account(id, account, cx),
            Act::Start(way) => self.start_like(id, way, cx),
            Act::ChangeLoader(name, version) => self.change_loader(id, &name, version, cx),
            Act::SetGroup(group) => self.set_group(id, group, cx),
            Act::MakeShortcut => self.make_shortcut(id, cx),

            Act::Show(Behind::Own(file)) => self.give_picture(id, Picture::Own, file, cx),
            Act::Show(what) => self.change_look(id, cx, move |look| {
                look.behind = match what {
                    Behind::Menu => look::Behind::Menu,
                    Behind::Screenshot => look::Behind::Screenshot,
                    Behind::Auto | Behind::Own(_) => look::Behind::Auto,
                };
            }),
            Act::PauseTranslating => self.pause_translating(id, cx),
            Act::GoOnTranslating => self.go_on_translating(id, cx),
            Act::SignInAgain => self.sign_in_again(id, cx),
            Act::GoOnWith(ai) => self.go_on_with_plan(id, ai, cx),
            Act::ShowResult => self.show_result(id, cx),
            Act::TranslateInto(language) => self.translate_into(id, &language, cx),
            Act::CountAgain => {
                if let Some(page) = self.page_mut(id) {
                    page.counts_again = true;
                }
                self.count_first(id, cx);
            }
            Act::FindByName => self.find_shared_by_name(id, cx),
            Act::Apply => self.apply_shared(id, None, cx),
            Act::PutIntoWorlds => self.put_into_worlds(id, cx),
            Act::TakeOut => self.undo_shared(id, cx),
            Act::Choose(translation) => self.choose_translation(id, &translation, cx),
            Act::ShowInGame(on) => self.show_in_game(id, on, cx),
            Act::PutAside => {
                if let Some(pack) = self.pack_mut(id) {
                    pack.without_mangchi = None;
                    cx.emit(Changed::Packs);
                }
            }
            Act::TranslateMod(path) => self.translate_mod(id, &path, cx),
            Act::TranslateMap(world) => self.translate_map(id, &world, cx),

            // Not offered yet, see `can`.
            Act::SideBySide(_) | Act::PrepareCheck => {}
        }
    }

    /// Somebody looks at a pack: what is known of it is there at once, and read anew.
    fn open_page(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.packs.get(id) else {
            return;
        };
        let pages = &mut self.pages.all;
        let mut page = match pages.iter().position(|page| page.id == id) {
            Some(at) => pages.remove(at),
            None => Page::new(id),
        };
        page.was_named = page.releases.now(pack).is_some();
        pages.insert(0, page);
        pages.truncate(KEPT);
        let signs_in = self.signing.is_for(id);
        if let Some(pack) = self.pack_mut(id) {
            let is_over = match &pack.phase {
                // What was done in the official launcher the last time is done.
                Phase::HandedOver | Phase::NoLauncher => true,
                // Whoever comes back another time may want something else than to play.
                Phase::Nobody { told, .. } => !signs_in && told.elapsed() > LED,
                _ => false,
            };
            if is_over {
                pack.phase = Phase::Off;
                cx.emit(Changed::Packs);
            }
        }
        self.has_seen_shared(id);
        self.refuse(id, None, cx);
        cx.emit(Changed::Page);
        self.put_change_away(id, cx);
        self.read_page(id, cx);
        if let Some(speech) = self.speech_of(id).cloned() {
            self.speaks(id, speech, cx);
        }
        self.count_first(id, cx);
        self.learn_maker(id, cx);
        self.look_for_worlds(id, cx);
        self.listen(id, cx);
        self.read_log(id, cx);
        self.watch_games(cx);
        self.find_versions(id, cx);
    }

    /// The network is back. The page that is looked at asks for what nobody could say; the others do when somebody comes
    /// back to them.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.pages.all.first() else {
            return;
        };
        let id = page.id.clone();
        let searches: Vec<_> = page.failed_searches().collect();
        let (unread, unplanned) = page.releases.missed();
        self.read_page(&id, cx);
        self.count_first(&id, cx);
        self.find_versions(&id, cx);
        for (kind, words) in searches {
            self.find_offers(&id, None, kind, &words, cx);
        }
        for version in unread {
            self.look_into_version(&id, version, cx);
        }
        for version in unplanned {
            self.plan_version(&id, version, cx);
        }
    }

    /// Of a pack that is no longer there.
    pub(crate) fn close_page(&mut self, id: &str) {
        self.pages.all.retain(|page| page.id != id);
    }

    /// What was thrown away on any page can't be had back from there any more.
    pub(crate) fn forget_removed(&mut self) {
        for pack in self.packs.iter_mut() {
            pack.places.forget_removed();
        }
        for page in &mut self.pages.all {
            page.bench.forget_updated();
        }
    }

    /// Reads all of a page again, if it is one that somebody has looked at.
    pub(crate) fn read_page(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.page(id).is_none() {
            return;
        }
        // Of one that is still on its way that would be nothing, which isn't how it will be.
        if !self.pack(id).is_some_and(crate::Pack::is_new) {
            for kind in Kind::ALL {
                self.read(id, Part::Contents(kind), cx);
            }
            for part in [Part::Places, Part::Screenshots, Part::Settings] {
                self.read(id, part, cx);
            }
        }
        self.find_translations(id, cx);
        self.look_inside(id, cx);
    }

    fn read(&mut self, id: &str, part: Part, cx: &mut Context<Self>) {
        match part {
            Part::Contents(kind) => self.read_contents(id, kind, cx),
            Part::Places => self.read_places(id, cx),
            Part::Screenshots => self.read_screenshots(id, cx),
            Part::Settings => self.read_settings(id, cx),
        }
    }

    /// Asks the launcher something about a pack. `then` is only told while its page is there.
    fn ask_about<Answer: Send + 'static>(
        &mut self,
        id: &str,
        ask: impl AsyncFnOnce(Launcher, Instance) -> Answer + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &str, Answer, &mut Context<Self>) + 'static,
    ) {
        let Some(pack) = self.pack(id) else { return };
        let (launcher, record) = (self.launcher.clone(), pack.record.clone());
        let id = id.to_owned();
        self.work(
            async move || ask(launcher, record).await,
            cx,
            move |engine, answer, cx| {
                if engine.page(&id).is_some() {
                    then(engine, &id, answer, cx);
                    cx.emit(Changed::Page);
                }
            },
        );
    }

    /// Changes something in a pack, and reads that part of it again. What doesn't work is said.
    fn change(
        &mut self,
        id: &str,
        part: Part,
        change: impl AsyncFnOnce(Launcher, Instance) -> Result<(), Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.ask_about(id, change, cx, move |engine, id, done, cx| {
            if let Err(error) = done {
                engine.say(crate::words::error(&error, cx), cx);
            }
            match part {
                Part::Contents(kind) => engine.are_others(id, kind, cx),
                part => engine.read(id, part, cx),
            }
        });
    }

    /// Whether a pack is being counted because somebody has asked for it.
    pub(crate) fn counts_again(&self, id: &str) -> bool {
        self.page(id).is_some_and(|page| page.counts_again) && self.is_counting(id)
    }

    /// Shows on a pack's page how each of its mods speaks.
    pub(crate) fn speaks(&mut self, id: &str, speech: Arc<Speech>, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut(id) {
            page.bench.hear(&speech);
            page.has_heard_all();
            page.speech = Some(speech);
            page.counts_again = false;
            self.show_contents(id, Kind::Mods);
            cx.emit(Changed::Page);
        }
    }
}
