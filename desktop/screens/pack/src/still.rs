//! A page stands still: once somebody has come to it, nothing that is there goes elsewhere while the rest of it becomes known,
//! whatever comes first and however long it takes.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Pixels, Render,
    SharedString, Size, Styled, TestAppContext, VisualTestContext, WeakEntity, Window, div, px,
    size,
};
use moru_frame::{Bar, Desk, Far, Language, Place, Router, Shell, Side, Tab};
use moru_rate::{Rates, sample::Sample as Lines};
use moru_ui::{Between, Stands, Tone, standing};

use crate::{
    PATIENCE, PackScreen, VersionsScreen,
    data::{
        Act, Can, Choices, Dropped, Gift, Given, Kind, Mangchi, Offers, Pack, Plan, Planned,
        Reading, Source, State, Version, Versions,
    },
    sample::{PROMINENCE, Sample},
};

/// Something that is found out about a pack, and how it is before.
type Part = (&'static str, fn(&mut Pack));

/// What there is on this computer.
const HERE: [Part; 5] = [
    ("the mods", |pack| unread(pack, Kind::Mods)),
    ("the rest of its files", |pack| {
        for kind in [Kind::Shaders, Kind::ResourcePacks, Kind::DataPacks] {
            unread(pack, kind);
        }
    }),
    ("the worlds", |pack| {
        pack.reading.worlds = State::Looking;
        (pack.worlds, pack.servers, pack.recent) = Default::default();
    }),
    ("the screenshots", |pack| {
        pack.reading.screenshots = State::Looking;
        pack.screenshots.clear();
    }),
    ("the settings", |pack| {
        pack.reading.settings = State::Looking;
        pack.mangchi = None;
    }),
];

/// What takes longer, or what only somebody else can say.
const LATER: [Part; 5] = [
    ("the pictures of the mods", |pack| {
        each(pack, |content| content.icon = None)
    }),
    ("how much of each is translated", |pack| {
        each(pack, |content| content.speech = None)
    }),
    ("what is newer", |pack| {
        pack.reading.newer = State::Looking;
        each(pack, |content| content.update = None);
    }),
    ("the answers of the servers", |pack| {
        for server in &mut pack.servers {
            (server.players, server.is_asked) = (None, true);
        }
    }),
    ("the versions of the pack", |pack| pack.newer = None),
];

fn unread(pack: &mut Pack, kind: Kind) {
    pack.content_mut(kind).clear();
    pack.reading.contents[kind as usize] = State::Looking;
}

fn each(pack: &mut Pack, change: fn(&mut crate::data::Content)) {
    pack.content_mut(Kind::Mods).iter_mut().for_each(change);
}

/// A pack that has everything a page can show.
fn pack() -> Pack {
    let mut pack = (*Sample::default().pack(PROMINENCE)).clone();
    pack.gift = Some(Gift::Offered(Given {
        by: None,
        version: pack.version.clone(),
        fits: true,
        lines: Some(9),
        works: None,
        by_mod: false,
    }));
    pack.mangchi = Some(Mangchi {
        is_on: Some(true),
        version: Some("1.0.0".into()),
    });
    pack.reading = Reading::default();
    pack
}

/// As it is as long as nobody knows these.
fn without<'a>(parts: impl IntoIterator<Item = &'a Part>) -> Pack {
    let mut pack = pack();
    for (_, hide) in parts {
        hide(&mut pack);
    }
    pack
}

/// What anybody knows by now.
struct Facts {
    pack: Arc<Pack>,
    versions: Arc<Versions>,
    plan: Planned,
}

type Known = Rc<RefCell<Facts>>;

struct Knows(Known);

impl Source for Knows {
    fn pack(&self, _: &str) -> Arc<Pack> {
        self.0.borrow().pack.clone()
    }

    fn offers(&self, _: &str, _: Kind) -> Arc<Offers> {
        Arc::default()
    }

    fn choices(&self, _: &str) -> Arc<Choices> {
        Arc::default()
    }

    fn can(&self) -> Can {
        Can {
            translate: true,
            translate_mod: true,
            ..Can::default()
        }
    }

    fn versions(&self, _: &str) -> Arc<Versions> {
        self.0.borrow().versions.clone()
    }

    fn plan(&self, _: &str, _: &str) -> Planned {
        self.0.borrow().plan.clone()
    }

    fn act(&mut self, _: &str, _: Act) -> Option<SharedString> {
        None
    }
}

struct Only(Entity<Desk<dyn Source>>);

impl Router for Only {
    fn has(&self, _: &Place) -> bool {
        true
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let desk = self.0.clone();
        let (id, tab) = match place {
            Place::Pack(id, tab) => (id, tab),
            Place::Versions(id, to) => {
                let (id, to) = (id.clone(), to.clone());
                let screen = cx.new(|cx| VersionsScreen::new(desk, shell, id, to, window, cx));
                return screen.into();
            }
            _ => return cx.new(|_| Empty).into(),
        };
        let lines = cx.new(|_| Desk::new(Box::new(Lines::default()) as _));
        let rates = cx.new(|cx| Rates::new(lines, shell.clone(), id.clone(), window, cx));
        let screen = cx.new(|cx| PackScreen::new(desk, rates, shell, id.clone(), *tab, window, cx));
        screen.into()
    }

    fn downloads(&self, _: WeakEntity<Shell>, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Empty).into()
    }
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Stand(Entity<Shell>);

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

/// Somebody in front of moru.
struct Seat {
    shell: Entity<Shell>,
    desk: Entity<Desk<dyn Source>>,
    known: Known,
    tab: Tab,
    /// What he saw last.
    seen: Vec<Stands>,
    cx: VisualTestContext,
}

/// He has just pressed on the pack.
fn sit(pack: Pack, tab: Tab, room: Size<Pixels>, cx: &mut TestAppContext) -> Seat {
    let facts = Facts {
        pack: Arc::new(pack),
        versions: Arc::default(),
        plan: Planned::default(),
    };
    let mut seat = sit_at(Place::Pack(PROMINENCE.into(), tab), facts, room, cx);
    seat.tab = tab;
    seat
}

fn sit_at(place: Place, facts: Facts, room: Size<Pixels>, cx: &mut TestAppContext) -> Seat {
    // What comes in moves on purpose.
    cx.update(|cx| cx.set_reduce_motion(true));
    let known = Rc::new(RefCell::new(facts));
    let knows = Knows(known.clone());
    let desk: Entity<Desk<dyn Source>> = cx.new(|_| Desk::new(Box::new(knows) as _));
    let router = Rc::new(Only(desk.clone()));
    let (stand, cx) = cx.add_window_view(|window, cx| {
        Stand(Shell::new(
            router,
            Bar::default(),
            Side::Play,
            place,
            window,
            cx,
        ))
    });
    cx.simulate_resize(room);
    let shell = stand.read_with(&cx, |stand, _| stand.0.clone());
    let mut seat = Seat {
        shell,
        desk,
        known,
        tab: Tab::default(),
        seen: Vec::new(),
        cx,
    };
    seat.look();
    seat
}

impl Seat {
    /// What is different from the last time.
    fn look(&mut self) -> Between {
        self.cx.run_until_parked_with_frame();
        standing();
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        let now = standing();
        let between = Between::of(&self.seen, &now);
        self.seen = now;
        between
    }

    fn sees(&self, words: &str) -> bool {
        self.seen.iter().any(|one| one.what.contains(words))
    }

    /// What stands elsewhere now, after this.
    fn moved_by(&mut self, what: &str) -> Vec<String> {
        let (tab, moved) = (self.tab, self.look().moved);
        let moved = moved.iter().filter_map(|(one, now)| {
            let (from, to) = (one.at.origin, now.origin);
            // The version behind a name that is cut for something at the end of its line.
            let gives_way = from.y == to.y && (from.x - to.x).abs() < px(5.);
            let words = &one.what;
            (!gives_way).then(|| format!("{tab:?}: {what} moves {words:?} from {from:?} to {to:?}"))
        });
        moved.collect()
    }

    #[track_caller]
    fn finds_all_in_its_place(&mut self, after: &str) {
        let moved = self.moved_by(after);
        assert!(moved.is_empty(), "{moved:#?}");
    }

    fn learn(&mut self, pack: Pack) {
        self.change(|facts| facts.pack = Arc::new(pack));
    }

    fn change(&mut self, change: impl FnOnce(&mut Facts)) {
        change(&mut self.known.borrow_mut());
        self.desk.update(&mut self.cx, |_, cx| cx.notify());
    }

    fn turn_to(&mut self, tab: Tab) {
        let screen = self.shell.read_with(&self.cx, |shell, _| shell.screen());
        let screen = screen.downcast::<PackScreen>().unwrap();
        screen.update(&mut self.cx, |screen, cx| screen.open_tab(tab, cx));
        self.tab = tab;
    }

    /// Has the parts become known one after the other, beginning with the one at `first`, and says what that has moved.
    fn learn_all(&mut self, parts: &[Part], first: usize) -> Vec<String> {
        let mut moved = Vec::new();
        for so_far in 1..=parts.len() {
            let order = (0..parts.len()).map(|ix| &parts[(first + ix) % parts.len()]);
            let (what, _) = order.clone().nth(so_far - 1).unwrap();
            self.learn(without(order.skip(so_far)));
            moved.extend(self.moved_by(what));
        }
        moved
    }
}

const TABS: [Tab; 4] = [Tab::Worlds, Tab::Mods, Tab::Translation, Tab::Settings];

fn everything() -> Vec<Part> {
    HERE.into_iter().chain(LATER).collect()
}

fn begin(language: Language, cx: &mut TestAppContext) {
    cx.update(|cx| moru_frame::init(Tone::Dark, language, cx).unwrap());
}

fn usual() -> Size<Pixels> {
    size(px(1280.), px(800.))
}

fn small() -> Size<Pixels> {
    size(px(760.), px(520.))
}

/// As narrow as that is to a page. The letters here are wider than real ones, and English has more of them.
fn narrow() -> Size<Pixels> {
    size(px(1000.), px(600.))
}

#[gpui::test]
fn nothing_moves_while_a_page_is_filled(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let parts = everything();
    let mut moved = Vec::new();
    for tab in TABS {
        for first in 0..parts.len() {
            let mut seat = sit(without(&parts), tab, usual(), cx);
            seat.cx.advance_clock(PATIENCE);
            moved.extend(seat.moved_by("the end of the wait"));
            moved.extend(seat.learn_all(&parts, first));
        }
    }
    assert!(moved.is_empty(), "{moved:#?}");
}

#[gpui::test]
fn nor_does_it_in_a_small_window_or_in_english(cx: &mut TestAppContext) {
    let parts = everything();
    let mut moved = Vec::new();
    for (language, room) in [
        (Language::Korean, small()),
        (Language::English, narrow()),
        (Language::English, usual()),
    ] {
        begin(language, cx);
        for tab in TABS {
            for first in [0, HERE.len()] {
                let mut seat = sit(without(&parts), tab, room, cx);
                seat.cx.advance_clock(PATIENCE);
                seat.look();
                moved.extend(seat.learn_all(&parts, first));
            }
        }
    }
    assert!(moved.is_empty(), "{moved:#?}");
}

#[gpui::test]
fn what_is_read_in_a_moment_comes_as_one(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let parts = everything();
    let mut seat = sit(without(&parts), Tab::Mods, usual(), cx);
    let name = pack().content(Kind::Mods)[0].name.clone();
    let find = "이 목록에서 찾기";
    // The band and the tabs are there at once.
    assert!(seat.sees("Prominence") && seat.sees("월드") && !seat.sees("리소스팩"));
    seat.learn(without(&parts[1..]));
    seat.finds_all_in_its_place("the mods alone");
    assert!(!seat.sees(&name) && !seat.sees(find));
    seat.learn(without(&parts[2..]));
    seat.finds_all_in_its_place("the rest of it");
    assert!(seat.sees(&name) && seat.sees("리소스팩"));
    // Another tab of the same pack is there with the press.
    seat.learn(without(&LATER));
    seat.look();
    seat.turn_to(Tab::Worlds);
    seat.look();
    assert!(seat.sees(&pack().worlds[0].name) && seat.sees(&pack().servers[0].name));
}

#[gpui::test]
fn what_takes_longer_isnt_waited_for(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let parts = everything();
    let mut seat = sit(without(&parts), Tab::Worlds, usual(), cx);
    assert!(!seat.sees("월드 가져오기"));
    seat.cx.advance_clock(PATIENCE);
    seat.look();
    assert!(seat.sees("월드 가져오기"));
}

#[gpui::test]
fn whoever_comes_where_all_is_known_finds_it_there_at_once(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let pack = pack();
    for (tab, words) in [
        (Tab::Worlds, &pack.worlds[0].name),
        (Tab::Mods, &pack.content(Kind::Mods)[0].name),
    ] {
        let seat = sit(pack.clone(), tab, usual(), cx);
        assert!(seat.sees(words), "{tab:?} has no {words:?}");
    }
}

#[gpui::test]
fn how_many_mods_there_are_is_said_before_they_are_listed(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let listed = pack().mods.len();
    // Something may have put others there since.
    for (tab, by_name) in [
        (Tab::Worlds, listed),
        (Tab::Worlds, listed + 9),
        (Tab::Mods, listed),
    ] {
        let known = |mut pack: Pack| {
            pack.mod_files = Some(by_name);
            pack
        };
        let mut seat = sit(known(without(&HERE)), tab, usual(), cx);
        let says = |seat: &Seat, count: usize| {
            let mut words = seat.seen.iter().map(|one| &one.what);
            words.any(|words| *words == count.to_string())
        };
        assert!(says(&seat, by_name));
        // Nobody says how many are switched off, or newer, by their names.
        assert!(!seat.sees("꺼 둔 것"));
        seat.learn(known(pack()));
        seat.finds_all_in_its_place("the list of the mods");
        assert!(says(&seat, listed));
    }
}

#[gpui::test]
fn a_page_doesnt_stay_without_its_pack(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    for place in [
        Place::Pack(PROMINENCE.into(), Tab::Translation),
        Place::Versions(PROMINENCE.into(), None),
    ] {
        let mut seat = sit(pack(), Tab::Worlds, usual(), cx);
        let shell = seat.shell.clone();
        shell.update_in(&mut seat.cx, |shell, window, cx| {
            shell.go(Place::Home, window, cx);
            shell.go(place, window, cx);
        });
        seat.look();
        seat.learn(Pack {
            is_gone: true,
            ..pack()
        });
        seat.look();
        let is_at = shell.read_with(&seat.cx, |shell, _| shell.place().clone());
        assert_eq!(is_at, Place::Home);
    }
}

#[gpui::test]
fn a_page_comes_in_from_the_side_and_its_tabs_dont(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let mut seat = sit(pack(), Tab::Worlds, usual(), cx);
    seat.cx.update(|_, cx| cx.set_reduce_motion(false));
    let time = std::time::Duration::from_secs(1);
    let shell = seat.shell.clone();
    let go = |seat: &mut Seat, place: Place| {
        shell.update_in(&mut seat.cx, |shell, window, cx| {
            shell.go(place, window, cx)
        });
    };
    go(&mut seat, Place::Home);
    seat.learn(without(&HERE));
    go(&mut seat, Place::Pack(PROMINENCE.into(), Tab::Worlds));
    seat.look();
    seat.cx.advance_clock(PATIENCE);
    seat.look();
    // It is on its way in, although somebody had to wait for it.
    seat.cx.advance_clock(time);
    assert!(!seat.look().moved.is_empty());
    // On a tab that has to be waited for, what comes is where it stays.
    seat.turn_to(Tab::Mods);
    seat.look();
    seat.learn(without(&LATER));
    seat.look();
    assert!(seat.sees(&pack().content(Kind::Mods)[0].name));
    seat.cx.advance_clock(time);
    seat.finds_all_in_its_place("a moment later");
}

#[gpui::test]
fn a_place_for_a_picture_stays_when_there_is_none(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let bare = |pack: &mut Pack| {
        pack.screenshots.clear();
        pack.reading.screenshots = State::Here;
    };
    let import = |seat: &Seat| {
        let mut all = seat.seen.iter();
        let one = all.find(|one| one.what.contains("가져오기")).unwrap();
        one.at.origin.x
    };
    let mut known = without(&[]);
    bare(&mut known);
    let mut seat = sit(without(&HERE), Tab::Worlds, usual(), cx);
    seat.cx.advance_clock(PATIENCE);
    seat.look();
    seat.learn(known.clone());
    seat.finds_all_in_its_place("that there are no pictures");
    let beside = import(&seat);
    // Where nobody has seen it the worlds have all the room there is, the first time and the next.
    let mut seat = sit(without(&HERE), Tab::Worlds, usual(), cx);
    seat.learn(known.clone());
    seat.look();
    assert!(import(&seat) != beside);
    assert!(import(&sit(known, Tab::Worlds, usual(), cx)) != beside);
}

#[gpui::test]
fn the_button_of_a_version_is_in_sight_and_near(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let large = size(px(2560.), px(1392.));
    let notice = Dropped::Unknown {
        file: "notes.txt".into(),
    };
    for (room, file) in [
        (usual(), None),
        (usual(), Some(&notice)),
        (small(), None),
        (small(), Some(&notice)),
        (large, None),
    ] {
        let facts = Facts {
            versions: Arc::new(Versions {
                file: file.cloned(),
                ..Sample::default().versions.versions(&pack())
            }),
            pack: Arc::new(pack()),
            plan: Planned::default(),
        };
        let place = Place::Versions(PROMINENCE.into(), None);
        let seat = sit_at(place, facts, room, cx);
        let at = |words: &str| {
            let mut all = seat.seen.iter();
            all.find(|one| one.what.contains(words)).unwrap().at
        };
        let (picked, button) = (at("v4.3.0 새 버전"), at("v4.3.0 버전으로 바꾸기"));
        assert!(
            button.bottom() < room.height - px(20.),
            "{room:?} {button:?}"
        );
        assert!(
            button.top() - picked.top() < px(480.),
            "{room:?} {button:?}"
        );
    }
}

/// A pack of moru's own, and one that another launcher keeps.
fn both() -> [Pack; 2] {
    let theirs = Pack {
        launcher: Some("CurseForge".into()),
        ..pack()
    };
    [pack(), theirs]
}

#[gpui::test]
fn the_button_of_a_version_stays_while_its_notes_come(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let mut moved = Vec::new();
    for pack in both() {
        for room in [usual(), small()] {
            let read = Sample::default().versions.versions(&pack);
            let is_theirs = pack.launcher.is_some();
            let less = |change: fn(&mut Version)| {
                let mut versions = read.clone();
                versions.list.iter_mut().for_each(change);
                Arc::new(versions)
            };
            let facts = Facts {
                pack: Arc::new(pack.clone()),
                versions: less(|version| {
                    version.notes.clear();
                    (version.difference, version.size_mb) = (None, None);
                    version.read = State::Looking;
                }),
                plan: Planned::default(),
            };
            let place = Place::Versions(PROMINENCE.into(), None);
            let mut seat = sit_at(place, facts, room, cx);
            assert!(seat.sees(match is_theirs {
                true => "v4.3.0 모드팩 따로 만들기",
                false => "v4.3.0 버전으로 바꾸기",
            }));
            // What the maker writes, and only then what is in it.
            let written = less(|version| version.difference = None);
            seat.change(|facts| facts.versions = written);
            moved.extend(seat.moved_by("what is written about it"));
            seat.change(|facts| facts.versions = Arc::new(read.clone()));
            moved.extend(seat.moved_by("what is in it"));
        }
    }
    assert!(moved.is_empty(), "{moved:#?}");
}

#[gpui::test]
fn what_a_version_changes_stays_while_its_lines_are_counted(cx: &mut TestAppContext) {
    begin(Language::Korean, cx);
    let mut moved = Vec::new();
    let earlier = Pack {
        version: "v4.3.0".into(),
        ..pack()
    };
    let [own, theirs] = both();
    for (pack, to) in [(own, "v4.3.0"), (theirs, "v4.3.0"), (earlier, "v4.2.0")] {
        let versions = Sample::default().versions;
        let counted = Plan {
            // Nobody has asked for that.
            estimate: None,
            ..versions.plan(&pack, to).unwrap()
        };
        let uncounted = |state| Plan {
            translated: None,
            counted: state,
            ..counted.clone()
        };
        let far = Far {
            percent: 24,
            megabytes: Some((12, 49)),
            speed: Some(8.1),
            ..Far::default()
        };
        let facts = Facts {
            versions: Arc::new(versions.versions(&pack)),
            plan: Planned::default(),
            pack: Arc::new(pack),
        };
        let place = Place::Versions(PROMINENCE.into(), Some(to.into()));
        let mut seat = sit_at(place, facts, usual(), cx);
        seat.change(|facts| facts.plan = Planned::Looking(far));
        moved.extend(seat.moved_by("how far its file is"));
        for (what, plan) in [
            ("what it changes", uncounted(State::Looking)),
            ("how much of it is translated", counted.clone()),
            ("that nobody can count it", uncounted(State::Failed)),
        ] {
            seat.change(|facts| facts.plan = Planned::Here(Arc::new(plan)));
            moved.extend(seat.moved_by(what));
        }
    }
    assert!(moved.is_empty(), "{moved:#?}");
}
