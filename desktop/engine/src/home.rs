//! The first screen: the packs of this computer, whichever launcher they are in.

use std::{sync::Arc, time::Duration};

use gpui::{App, Entity, SharedString};
use moru_frame::{
    Both, Desk,
    pack_menu::Memory,
    stage::{Art, Mark},
};
use moru_home::data::{self, Act, Behind, Library, Offer, Pack, Puts, Source, Spoken, State};
use moru_launcher::{Door, Theirs, Version};
use moru_pack::data::Gift;

use crate::{
    Ask, Changed, Engine, Shows, connect, look,
    pack::language_name,
    play::{clock, now},
};

pub fn home(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Packs,
        Changed::Clock,
        Changed::Elsewhere,
        Changed::Work,
        Changed::Projects,
        Changed::Pictures,
        Changed::Translating,
        Changed::Settings,
    ];
    connect::<dyn Source, _>(engine, cx, of, library, |shows, ask| {
        Box::new(Home { shows, ask })
    })
}

struct Home {
    shows: Shows<Library>,
    ask: Ask,
}

impl Source for Home {
    fn library(&self) -> Arc<Library> {
        self.shows.now()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Play(id) => engine.play(&id, Door::Title, cx),
            Act::GoOn(id) => engine.go_on_translating(&id, cx),
            Act::Result(id) => engine.show_result(&id, cx),
            Act::PutFree(id) => engine.apply_shared(&id, None, cx),
            Act::OpenFolder(id, folder) => engine.open_folder(&id, folder, cx),
            Act::Memory(id, gigabytes) => {
                engine.set_memory(&id, gigabytes.map(|size| size * 1024), cx)
            }
            Act::Duplicate(id) => engine.duplicate(&id, cx),
            Act::Group(id, group) => engine.set_group(&id, group.unwrap_or_default(), cx),
            Act::Remove(id) => engine.remove_pack(&id, cx),
            Act::Link(place) => {
                let one = engine.theirs().find(|theirs| home_of(theirs) == place);
                if let Some(one) = one.cloned() {
                    engine.link(one, cx);
                }
            }
            Act::LookAgain => engine.look_elsewhere_again(cx),
            Act::Order(side, by) => {
                engine
                    .settings
                    .change(|settings| settings.packs_order.put(side, by));
                cx.emit(Changed::Packs);
            }
            Act::Size(size) => {
                engine.settings.change(|settings| settings.card_size = size);
                cx.emit(Changed::Packs);
            }
        });
        None
    }
}

fn library(engine: &Engine, cx: &App) -> Library {
    let here = engine.packs().iter().filter(|pack| !engine.is_gone(pack));
    let here = here.map(|pack| mine(engine, pack));
    let theirs = engine.theirs().map(|theirs| found(engine, theirs));
    let (_, into) = engine.usual_languages(cx);
    let settings = engine.settings.now();
    Library {
        packs: here.chain(theirs).collect(),
        orders: settings.packs_order,
        card_size: settings.card_size,
        language: language_name(&into),
        looking: !engine.knows_packs() || !engine.knows_theirs(),
    }
}

fn mine(engine: &Engine, pack: &crate::Pack) -> Pack {
    let (look, record) = (&pack.look, &pack.record);
    let place = record.place.as_ref();
    let there = place.and_then(|place| engine.there(place));
    // Its launcher may have started it since it was brought here.
    let played = pack.played.max(there.and_then(|theirs| theirs.last_played));
    let finished = engine.finished(pack.id());
    let translating = engine.unfinished(pack.id());
    let tally = engine.tally(pack.id());
    let gift = engine.gift(pack, None);
    let puts = match &gift {
        Some(Gift::Working { goes_in: true, .. }) => Some(Puts::In),
        Some(Gift::Working { goes_in: false, .. }) => Some(Puts::Out),
        // As long as nobody has counted again, what is said of it is what was before.
        Some(Gift::In { is_new: true, .. }) if engine.is_counted(pack.id()) => Some(Puts::Done),
        Some(Gift::In { is_new: true, .. }) => Some(Puts::In),
        _ => None,
    };
    let offer = match gift {
        // One press more is all it takes where it didn't work.
        Some(Gift::Offered(given) | Gift::Failed { given, .. })
            if given.fits && translating.is_none() =>
        {
            Some(Offer {
                percent: tally.and_then(|tally| tally.with_offer()),
            })
        }
        _ => None,
    };
    let memory = engine.memory_in_force(pack);
    Pack {
        id: record.id.clone().into(),
        name: record.name.clone().into(),
        local_name: Both {
            ko: look.korean.clone().unwrap_or_default(),
            en: SharedString::default(),
        },
        icon: look.icon.clone().map(|path| Mark {
            path,
            clear: look.is_clear,
        }),
        cover: look.cover.as_ref().map(art),
        menu: pack.menu.as_ref().map(art),
        screenshot: pack.places.last_picture().map(art),
        behind: match &look.behind {
            look::Behind::Auto => Behind::Auto,
            look::Behind::Menu => Behind::Menu,
            look::Behind::Screenshot => Behind::Screenshot,
            look::Behind::Own(path) => Behind::Own(path.clone()),
        },
        state: state(engine, pack),
        runs_on: runs_on(&pack.runs_on()),
        played: played.map(minutes_since),
        // One that was only taken over from another launcher hasn't had anything done with it.
        worked: played
            .max(finished)
            .max(place.is_none().then_some(record.created))
            .map(minutes_since),
        added: record.created,
        spoken: tally.and_then(|tally| {
            Some(Spoken {
                percent: tally.percent()?,
                left: u32::try_from(tally.left()).unwrap_or(u32::MAX),
            })
        }),
        result: finished
            .filter(|finished| played.is_none_or(|played| played < *finished))
            .map(minutes_since),
        translating,
        offer,
        puts,
        group: record.group.clone().map(Into::into),
        theirs: place.map(|place| data::Theirs {
            launcher: place.launcher.name().into(),
            place: place.home.to_string_lossy().into_owned().into(),
            is_here: true,
        }),
        is_own: record.source.is_none() && !pack.is_new(),
        holds: pack.places.holds(),
        memory: Memory {
            gigabytes: memory.now().mb.map(gigabytes),
            is_own: memory.is_own(),
            is_auto: memory.usual.is_auto,
            most: engine
                .computer()
                .map(|computer| gigabytes(computer.memory_mb)),
        },
    }
}

/// To the next whole one: a computer says that it has a little less than was bought.
fn gigabytes(mb: u32) -> u32 {
    (mb + 512) / 1024
}

/// One that another launcher has and that couldn't be taken in, with the pictures of its page if it is from a site.
fn found(engine: &Engine, theirs: &Theirs) -> Pack {
    let source = theirs.source.as_ref();
    let page = source.and_then(|source| engine.project(source.site, source.project.as_ref()?));
    let (icon, cover) = page.map_or((None, None), |page| engine.pictures_of(&page));
    let own = theirs.icon.as_ref();
    let own = own.map(|icon| SharedString::from(icon.to_string_lossy().into_owned()));
    let place = home_of(theirs);
    let played = theirs.last_played.map(minutes_since);
    Pack {
        id: place.clone(),
        name: theirs.name.clone().into(),
        icon: own.or(icon).map(|path| Mark { path, clear: false }),
        cover: cover.as_ref().map(art),
        runs_on: runs_on(&theirs.version),
        played,
        worked: played,
        group: theirs.group.clone().map(Into::into),
        theirs: Some(data::Theirs {
            launcher: theirs.place.launcher.name().into(),
            place,
            is_here: false,
        }),
        ..Pack::default()
    }
}

/// What another launcher's pack is known by.
fn home_of(theirs: &Theirs) -> SharedString {
    theirs.place.home.to_string_lossy().into_owned().into()
}

/// 「1.21.1 · Fabric」
fn runs_on(version: &Version) -> SharedString {
    match &version.loader {
        Some(loader) => format!("{} · {}", version.game, loader.kind.name()).into(),
        None => version.game.clone().into(),
    }
}

fn minutes_since(at: u64) -> u32 {
    let since = Duration::from_millis(now().saturating_sub(at));
    u32::try_from(since.as_secs() / 60).unwrap_or(u32::MAX)
}

pub(crate) fn art(path: &SharedString) -> Art {
    Art {
        path: path.clone(),
        focus: (50., 40.),
    }
}

fn state(engine: &Engine, pack: &crate::Pack) -> State {
    if let Some(since) = pack.plays_since() {
        return State::Running(clock(since));
    }
    if pack.phase.is_on() {
        return State::Starting(pack.starting());
    }
    let mut jobs = engine.jobs();
    let job = jobs.find(|job| {
        let brings = job.is_download || pack.is_new();
        brings && job.pack == pack.id() && !job.is_done()
    });
    if let Some(job) = job {
        return State::Updating {
            is_first: pack.is_new(),
            far: engine.far_of(job),
        };
    }
    match pack.phase.went_wrong() {
        true => State::Trouble,
        false => State::Ready,
    }
}
