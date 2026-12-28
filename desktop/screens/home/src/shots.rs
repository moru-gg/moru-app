//! The states of the first screen.

use gpui::{
    AnyView, App, AppContext as _, Context, ExternalPaths, FileDropEvent, MouseMoveEvent,
    PlatformInput, WeakEntity, Window, point, px,
};
use moru_frame::{
    Bar, Desk, Far, Going, Newest, Now, Place, Shell, Side, Translating,
    pack_menu::{Deed, Holds},
    shots::{OpenDownloads, Shot, shot},
};

use crate::{
    Home,
    data::{By, CardSize, Offer, State},
    group::Group,
    menu::Tool,
    sample::Sample,
};

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Home::new(desk, shell, window, cx)).into()
}

const PROMINENCE: &str = "prominence-2-fabric";
const EXILE: &str = "craft-to-exile-2";
const COBBLEVERSE: &str = "cobbleverse";
const ATM: &str = "all-the-mods-10";
const OPTIMIZED: &str = "fabulously-optimized";
/// The one that is in no other launcher.
const BACKROOMS: &str = "backroomsff";

/// With as many packs.
fn state(name: &'static str, count: usize) -> Shot<Sample> {
    shot(name, Place::Home).data(move |sample| *sample = Sample::of(count))
}

/// The pointer is there, so far from the left and from the top.
fn over(shot: Shot<Sample>, x: f32, y: f32) -> Shot<Sample> {
    over_either(shot, [(x, y); 2])
}

/// The same for something that stands elsewhere in a narrow window, which comes first.
fn over_either(shot: Shot<Sample>, places: [(f32, f32); 2]) -> Shot<Sample> {
    shot.act(move |_, window, cx| {
        let (x, y) = places[usize::from(window.viewport_size().width > px(1000.))];
        let position = point(px(x), px(y));
        window.defer(cx, move |window, cx| {
            let moved = MouseMoveEvent {
                position,
                ..MouseMoveEvent::default()
            };
            window.dispatch_event(PlatformInput::MouseMove(moved), cx);
        });
    })
}

/// Files are held over the window.
fn dragged(shot: Shot<Sample>) -> Shot<Sample> {
    shot.act(|_, window, cx| {
        let mut paths = ExternalPaths::default();
        paths.0.push("Better MC.mrpack".into());
        window.defer(cx, move |window, cx| {
            let position = point(px(640.), px(400.));
            let entered = FileDropEvent::Entered { position, paths };
            window.dispatch_event(PlatformInput::FileDrop(entered), cx);
        });
    })
}

/// Everything that can be under way is.
fn busy(name: &'static str) -> Shot<Sample> {
    let busy = state(name, 30).bar(|bar| {
        *bar = Bar::fetching("받는 중 1개", 1, "9.8MB/s", 6);
        bar.translates = Some(Going::Running);
    });
    busy.data(|sample| {
        let translating = |now, percent, left| {
            Some(Translating {
                percent: Some(percent),
                now,
                left,
                ..Translating::default()
            })
        };
        sample.pack_mut(PROMINENCE).translating = translating(Going::Running, 62, Some(18));
        sample.pack_mut(EXILE).translating = translating(Going::Paused, 20, None);
        let playing = sample.pack_mut(COBBLEVERSE);
        (playing.state, playing.offer) = (State::Running("03:07".into()), None);
        sample.pack_mut(OPTIMIZED).state = State::Trouble;
        sample.pack_mut(ATM).state = State::Updating {
            far: Far {
                percent: 6,
                megabytes: Some((88, 1312)),
                speed: Some(9.8),
                left: Some(180),
                now: Some(Now::Mods(11, 104)),
                since: None,
            },
            is_first: false,
        };
    })
}

/// With the groups somebody has made.
fn grouped(name: &'static str) -> Shot<Sample> {
    state(name, 30).data(|sample| {
        for id in [COBBLEVERSE, PROMINENCE] {
            sample.pack_mut(id).group = Some("친구들이랑".into());
        }
        sample.pack_mut(ATM).group = Some("언젠가".into());
        sample.pack_mut(OPTIMIZED).state = State::Trouble;
    })
}

fn search(shot: Shot<Sample>, words: &'static str) -> Shot<Sample> {
    shot.then(move |home: &mut Home, _, cx| {
        home.search
            .update(cx, |field, cx| field.set_words(words, cx))
    })
}

/// Does something on the screen. It asks the window which side it is on, and that has to be through with this first.
fn does(
    shot: Shot<Sample>,
    act: impl Fn(&mut Home, &mut Window, &mut Context<Home>) + Copy + 'static,
) -> Shot<Sample> {
    shot.then(move |_: &mut Home, window, cx| cx.defer_in(window, act))
}

fn menu(shot: Shot<Sample>, id: &'static str) -> Shot<Sample> {
    does(shot, move |home, window, cx| {
        home.show_more(&id.into(), window, cx)
    })
}

fn newest(is_on: bool) -> Option<Newest> {
    let version = "3.0.1".into();
    Some(Newest { version, is_on })
}

/// With two packs on their way: one is coming, and the other waits for it.
fn fetching(shot: Shot<Sample>) -> Shot<Sample> {
    let shot = shot.bar(|bar| *bar = Bar::fetching("받는 중 2개", 2, "9.4MB/s", 59));
    shot.data(|sample| {
        let updating = |far| State::Updating {
            far,
            is_first: false,
        };
        let far = Far {
            percent: 59,
            megabytes: Some((1115, 1878)),
            speed: Some(9.4),
            left: Some(82),
            now: Some(Now::Mods(270, 458)),
            since: None,
        };
        sample.pack_mut(PROMINENCE).state = updating(far);
        let waits = sample.pack_mut(COBBLEVERSE);
        waits.offer = None;
        waits.state = updating(Far {
            now: Some(Now::Queued),
            ..Far::default()
        });
    })
}

fn sized(shot: Shot<Sample>, size: CardSize) -> Shot<Sample> {
    shot.data(move |sample| sample.library_mut().card_size = size)
}

fn many(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Home).data(|sample| *sample = Sample::many())
}

/// The first of them, with nothing that is only so for one person: when he played them, and how much of them he can read.
fn known(name: &'static str) -> Shot<Sample> {
    many(name).side(Side::Play).data(|sample| {
        let packs = &mut sample.library_mut().packs;
        packs.truncate(14);
        for pack in packs {
            (pack.played, pack.spoken) = (None, None);
            if let Some(offer) = &mut pack.offer {
                offer.percent = None;
            }
        }
    })
}

/// With the downloads beside the packs, which only another crate can draw.
pub fn beside(downloads: OpenDownloads) -> Vec<Shot<Sample>> {
    let states = [
        state("home-fetch", 30),
        sized(state("home-fetch-small", 30), CardSize::Small),
        sized(state("home-fetch-large", 30), CardSize::Large),
        grouped("home-fetch-groups"),
        many("many-fetch"),
    ];
    let play = state("home-fetch-play", 30).side(Side::Play);
    let states = states.into_iter().chain([play]);
    states
        .map(|shot| fetching(shot).downloads(downloads))
        .collect()
}

/// More than anybody has.
pub fn thousand() -> Shot<Sample> {
    state("home-thousand", 1000)
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("home", 30),
        over(state("home-hover", 30), 250., 210.),
        state("home-play", 30).side(Side::Play),
        over(state("home-play-hover", 30).side(Side::Play), 250., 210.),
        busy("home-busy"),
        over(busy("home-busy-hover"), 250., 210.),
        busy("home-busy-play").side(Side::Play),
        state("home-few", 0).data(|sample| {
            let packs = Sample::of(4).library_mut().packs.clone();
            let few = packs.into_iter().filter(|pack| pack.id != EXILE);
            sample.library_mut().packs = few.collect();
        }),
        state("home-own", 4).data(|sample| {
            let pack = &mut sample.library_mut().packs[0];
            (pack.played, pack.spoken, pack.offer) = (None, None, None);
            (pack.theirs, pack.is_own) = (None, true);
        }),
        dragged(state("home-drop", 30)),
        search(state("home-search", 30), "Cobble"),
        search(state("empty-search", 30), "SkyFactory"),
        menu(
            search(state("home-menu", 30), "Backrooms: Found"),
            BACKROOMS,
        ),
        menu(state("home-menu-elsewhere", 30), PROMINENCE),
        does(grouped("home-groups"), |home, window, cx| {
            home.turn(Tool::Groups, window, cx)
        }),
        does(grouped("home-grouped"), |home, window, cx| {
            home.show(Group::Named("친구들이랑".into()), window, cx)
        }),
        over_either(
            menu(grouped("home-menu-group"), PROMINENCE),
            [(420., 405.), (560., 460.)],
        ),
        sized(state("home-small", 30), CardSize::Small),
        sized(state("home-large", 30), CardSize::Large),
        does(state("home-size-menu", 30), |home, window, cx| {
            home.turn(Tool::Sizes, window, cx)
        }),
        many("many"),
        known("many-known"),
        sized(many("many-small"), CardSize::Small),
        sized(many("many-large"), CardSize::Large),
        does(state("home-delete", 30), |home, window, cx| {
            let holds = Holds {
                worlds: 2,
                screenshots: 34,
            };
            let name = "Backrooms: Found Footage";
            home.does_rest(&BACKROOMS.into(), name, holds, Deed::Remove, window, cx)
        }),
        state("home-by-left", 30).data(|sample| sample.library_mut().orders.translate = By::Left),
        state("home-starting", 30).data(|sample| {
            let pack = sample.pack_mut(PROMINENCE);
            pack.state = State::Starting(Some(Far {
                percent: 56,
                now: Some(Now::Loading(None, 458)),
                since: Some((41, Some(72))),
                ..Far::default()
            }));
        }),
        // What is in it isn't known yet, and its name is long.
        state("home-offer", 30).data(|sample| {
            let pack = sample.pack_mut(PROMINENCE);
            pack.name =
                "Prominence™ II: Hasturian Era, with everything that was ever made for it".into();
            pack.offer = Some(Offer { percent: None });
        }),
        does(state("home-end", 30), |home, window, cx| {
            home.step(-1, true, window, cx)
        }),
        state("empty-home", 0),
        state("empty-home-play", 0).side(Side::Play),
        // It says so after a second, and not to somebody who had to wait less.
        state("loading-home", 0)
            .data(|sample| sample.library_mut().looking = true)
            .act(|_, _, _| {})
            .after(1_600),
        state("home-offline", 30).bar(|bar| bar.offline = true),
        state("home-newest", 30).bar(|bar| bar.newest = newest(false)),
        over_either(
            state("home-newest-hint", 30).bar(|bar| bar.newest = newest(false)),
            [(751., 26.), (1130., 26.)],
        ),
        state("home-newest-busy", 30)
            .bar(|bar| {
                *bar = Bar::fetching("받는 중 1개", 1, "9.4MB/s", 59);
                bar.newest = newest(false);
            })
            .data(|sample| {
                sample.pack_mut(PROMINENCE).state = State::Updating {
                    far: Far {
                        percent: 59,
                        megabytes: Some((1108, 1878)),
                        speed: Some(9.4),
                        left: Some(82),
                        now: Some(Now::Mods(270, 458)),
                        since: None,
                    },
                    is_first: false,
                };
            }),
        state("home-newest-updating", 30).bar(|bar| bar.newest = newest(true)),
    ]
}
