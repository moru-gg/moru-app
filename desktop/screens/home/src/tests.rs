//! What a person does on the first screen, with the keyboard and an input method.

use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement, Render,
    ScrollDelta, ScrollEvent, SharedString, Styled, TestAppContext, VisualTestContext, WeakEntity,
    Window, div, point, px, size,
};
use moru_frame::{
    Bar, Desk, Language, Place, Router, Shell, Side, Tab,
    stage::{Art, Mark, Scene},
};
use moru_ui::{Between, Tone, standing};

use crate::{
    Home,
    data::{Act, By, CardSize, Face, Library, Offer, Pack, Source, State},
    group::Group,
    sample::Sample,
    status::Deed,
};

type Acts = Rc<RefCell<Vec<Act>>>;

/// The design's packs, and a note of what was asked for.
struct Noted(Rc<RefCell<Arc<Library>>>, Acts);

impl Source for Noted {
    fn library(&self) -> Arc<Library> {
        self.0.borrow().clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        // The window says that by itself as soon as it is there.
        if act != Act::LookAgain {
            self.1.borrow_mut().push(act);
        }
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
        _: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let desk = self.0.clone();
        cx.new(|cx| Home::new(desk, shell, window, cx)).into()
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

struct Seat {
    shell: Entity<Shell>,
    home: Entity<Home>,
    library: Rc<RefCell<Arc<Library>>>,
    acts: Acts,
    cx: VisualTestContext,
}

/// The first screen with so many packs, in a window of 1280 by 800: six of them in a line.
fn sit(count: usize, cx: &mut TestAppContext) -> Seat {
    sit_on(Side::Translate, Sample::of(count).library(), cx)
}

fn sit_on(side: Side, library: Arc<Library>, cx: &mut TestAppContext) -> Seat {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let acts = Acts::default();
    let library = Rc::new(RefCell::new(library));
    let noted = Noted(library.clone(), acts.clone());
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let desk = cx.new(|_| Desk::new(Box::new(noted) as _));
        let router = Rc::new(Only(desk));
        Stand(Shell::new(
            router,
            Bar::default(),
            side,
            Place::Home,
            window,
            cx,
        ))
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked_with_frame();
    let shell = stand.read_with(&cx, |stand, _| stand.0.clone());
    let screen = shell.read_with(&cx, |shell, _| shell.screen());
    let home = screen.downcast::<Home>().unwrap();
    Seat {
        shell,
        home,
        library,
        acts,
        cx,
    }
}

impl Seat {
    /// Where things are and who has the keyboard is known once there is a frame.
    fn settle(&mut self) {
        self.cx.run_until_parked_with_frame();
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            self.settle();
        }
    }

    fn write(&mut self, letters: &str) {
        for letter in letters.chars() {
            self.cx.simulate_input(letter.encode_utf8(&mut [0; 4]));
            self.settle();
        }
    }

    /// The packs are other ones now.
    fn change(&mut self, library: Library) {
        *self.library.borrow_mut() = Arc::new(library);
        let desk = self.home.read_with(&self.cx, |home, _| home.desk.clone());
        desk.update(&mut self.cx, |_, cx| cx.notify());
        self.settle();
    }

    /// Where in the program one is.
    fn at(&self) -> Place {
        self.shell
            .read_with(&self.cx, |shell, _| shell.place().clone())
    }

    /// What those shown are known by, and nothing for an empty place.
    fn shown(&self) -> Vec<SharedString> {
        self.home.read_with(&self.cx, |home, cx| {
            let library = home.library(cx);
            let name = |ix: &Option<usize>| ix.map(|ix| library.packs[ix].key().clone());
            home.found
                .iter()
                .map(|ix| name(ix).unwrap_or_default())
                .collect()
        })
    }

    /// Which one of those shown the keys are at.
    fn place(&self) -> Option<usize> {
        self.home
            .read_with(&self.cx, |home, cx| home.place(&home.library(cx)))
    }

    fn found(&self) -> usize {
        self.home.read_with(&self.cx, |home, _| home.found.len())
    }

    fn leads(&self) -> Option<SharedString> {
        self.home.read_with(&self.cx, |home, cx| {
            let library = home.library(cx);
            home.leading(&library).map(|pack| pack.key().clone())
        })
    }

    fn does(&mut self, key: &'static str, deed: Deed) {
        self.home.update_in(&mut self.cx, |home, window, cx| {
            home.does(&key.into(), deed, window, cx)
        });
        self.settle();
    }

    fn show(&mut self, group: Group) {
        self.home.update_in(&mut self.cx, |home, window, cx| {
            home.show(group, window, cx)
        });
        self.settle();
    }

    /// Changes one of the packs as they are now.
    fn with(&mut self, key: &str, change: impl FnOnce(&mut Pack)) {
        let mut library = (**self.library.borrow()).clone();
        let mut packs = library.packs.iter_mut();
        change(packs.find(|pack| pack.key() == key).unwrap());
        self.change(library);
    }

    fn show_downloads(&mut self, show: bool) {
        self.shell.update_in(&mut self.cx, |shell, window, cx| {
            shell.show_downloads(show, window, cx)
        });
        self.settle();
    }

    /// Two fingers or a wheel, with Ctrl held down, over this point.
    fn turn_wheel(&mut self, lines: f32, x: f32, y: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(x), px(y)),
            delta: ScrollDelta::Lines(point(0., lines)),
            modifiers: Modifiers::control(),
            ..ScrollEvent::default()
        });
        self.settle();
    }

    /// So many clicks of the wheel over the packs, and what the next pictures show of it.
    fn glide(&mut self, clicks: f32, pictures: usize) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(640.), px(600.)),
            delta: ScrollDelta::Lines(point(0., -3. * clicks)),
            ..ScrollEvent::default()
        });
        self.pictures(pictures);
    }

    fn pictures(&mut self, count: usize) {
        for _ in 0..count {
            self.cx.advance_clock(Duration::from_millis(10));
            self.settle();
        }
    }

    /// How many stand beside each other, and how far down in the window this one of them is.
    fn stands(&self, key: &str) -> (usize, f32) {
        self.home.read_with(&self.cx, |home, cx| {
            let place = home.place_of(key, &home.library(cx)).unwrap();
            let laid = home.laid.unwrap();
            (laid.columns, laid.top_of(place) - home.scrolled())
        })
    }

    fn scrolled(&self) -> f32 {
        self.home.read_with(&self.cx, |home, _| home.scrolled())
    }

    fn scroll_to(&mut self, at: f32) {
        self.home.update(&mut self.cx, |home, cx| {
            home.scroll_to(at);
            cx.notify();
        });
        self.settle();
    }

    fn face(&self, key: &str) -> Face {
        self.home
            .read_with(&self.cx, |home, _| home.faces[key].clone())
    }

    fn words(&self) -> String {
        self.home
            .read_with(&self.cx, |home, cx| home.search.read(cx).words().to_owned())
    }
}

#[gpui::test]
fn arrows_go_through_all_packs_and_around(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    assert_eq!(seat.place(), Some(0));
    seat.press("right right");
    assert_eq!(seat.place(), Some(2));
    seat.press("left left left");
    assert_eq!(seat.place(), Some(29));
    seat.press("right");
    assert_eq!(seat.place(), Some(0));
    seat.press("end");
    assert_eq!(seat.place(), Some(29));
    seat.press("home");
    assert_eq!(seat.place(), Some(0));
}

#[gpui::test]
fn the_arrows_go_up_and_down_too(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    seat.press("down right down");
    assert_eq!(seat.place(), Some(13));
    seat.press("up");
    assert_eq!(seat.place(), Some(7));
    // There is nothing above the first line.
    seat.press("up up up");
    assert_eq!(seat.place(), Some(0));
}

/// Somebody has an eye on a card while a game ends, a pack is deleted and another one comes.
#[gpui::test]
fn nothing_moves_while_somebody_looks(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    let before = seat.shown();
    let leads = seat.leads();
    seat.with("zombie-invade-100-days", |pack| {
        (pack.worked, pack.played) = (Some(0), Some(0));
        pack.state = State::Running("00:01".into());
    });
    assert_eq!(
        (seat.shown(), seat.leads()),
        (before.clone(), leads.clone())
    );
    let mut library = (**seat.library.borrow()).clone();
    library
        .packs
        .retain(|pack| pack.key() != "craft-to-exile-2");
    library.packs.insert(
        0,
        Pack {
            id: "new-1".into(),
            name: "New".into(),
            worked: Some(0),
            ..Pack::default()
        },
    );
    seat.change(library);
    let mut expected = before;
    expected[2] = SharedString::default();
    expected.push("new-1".into());
    assert_eq!((seat.shown(), seat.leads()), (expected, leads));
    // The keys pass by what isn't there any more.
    seat.press("right right");
    assert_eq!(seat.place(), Some(3));
    // Somebody who comes back finds them in order again.
    seat.home.update(&mut seat.cx, |home, cx| {
        home.come_again(moru_frame::Again::Back, cx)
    });
    seat.settle();
    assert_eq!(seat.shown()[..2], ["zombie-invade-100-days", "new-1"]);
    assert_eq!(seat.leads(), Some("zombie-invade-100-days".into()));
}

#[gpui::test]
fn those_of_other_launchers_come_into_the_order_as_long_as_nobody_has_begun(
    cx: &mut TestAppContext,
) {
    let mut library = (*Sample::of(2).library()).clone();
    library.looking = true;
    let mut seat = sit_on(Side::Translate, Arc::new(library.clone()), cx);
    library.packs = Sample::of(3).library().packs.clone();
    library.packs[2].worked = Some(1);
    seat.change(library.clone());
    assert_eq!(seat.shown()[0], "craft-to-exile-2");
    library.looking = false;
    library.packs[1].worked = Some(0);
    seat.change(library.clone());
    assert_eq!(seat.shown()[0], "prominence-2-fabric");
    // From here on all of them were there.
    library.packs[0].worked = Some(0);
    library.packs[1].worked = Some(9);
    seat.change(library);
    assert_eq!(seat.shown()[0], "prominence-2-fabric");
}

#[gpui::test]
fn the_other_side_has_the_same_packs_at_the_same_places(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    seat.press("down down down");
    let before = (seat.shown(), seat.place());
    let shell = seat.shell.clone();
    shell.update_in(&mut seat.cx, |shell, window, cx| {
        shell.turn(Side::Play, window, cx)
    });
    seat.settle();
    assert_eq!((seat.shown(), seat.place()), before);
    let screen = shell.read_with(&seat.cx, |shell, _| shell.screen());
    assert_eq!(screen.entity_id(), seat.home.entity_id());
}

#[gpui::test]
fn enter_with_ctrl_does_what_the_side_is_for(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    seat.press("right ctrl-enter");
    let prominence = SharedString::from("prominence-2-fabric");
    assert_eq!(seat.at(), Place::Translate(prominence.clone()));
    let mut seat = sit_on(Side::Play, Sample::of(6).library(), cx);
    seat.press("right ctrl-enter");
    assert_eq!(seat.acts.take(), [Act::Play(prominence.clone())]);
    // It runs, and no key ends a game: the same one leads to it.
    seat.with(&prominence, |pack| {
        pack.state = State::Running("00:01".into())
    });
    seat.press("ctrl-enter");
    assert_eq!(seat.acts.take(), []);
    assert_eq!(seat.at(), Place::Pack(prominence, Tab::Worlds));
}

#[gpui::test]
fn what_is_free_is_shown_before_an_ai_is_asked(cx: &mut TestAppContext) {
    for (offer, place) in [
        (None, Place::Translate("cobbleverse".into())),
        (
            Some(Offer::default()),
            Place::Pack("cobbleverse".into(), Tab::Translation),
        ),
    ] {
        let mut seat = sit(6, cx);
        seat.with("cobbleverse", |pack| pack.offer = offer);
        seat.does("cobbleverse", Deed::Translate);
        assert_eq!(seat.at(), place);
    }
}

#[gpui::test]
fn the_free_translation_goes_in_with_one_press(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    seat.does("cobbleverse", Deed::PutFree);
    assert_eq!(seat.acts.take(), [Act::PutFree("cobbleverse".into())]);
    assert_eq!(seat.at(), Place::Home);
}

#[gpui::test]
fn one_that_could_not_be_taken_in_is_tried_again(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    seat.with("cobbleverse", |pack| {
        pack.theirs.as_mut().unwrap().is_here = false
    });
    seat.press("enter");
    assert_eq!(seat.acts.take(), [Act::Link("cobbleverse".into())]);
    assert_eq!(seat.at(), Place::Home);
}

#[gpui::test]
fn enter_opens_the_pack_and_the_way_back_leads_to_it(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    seat.press("down down down enter");
    let Place::Pack(id, Tab::Translation) = seat.at() else {
        panic!("{:?}", seat.at());
    };
    assert!(seat.acts.borrow().is_empty());
    let shell = seat.shell.clone();
    shell.update_in(&mut seat.cx, |shell, window, cx| shell.back(window, cx));
    seat.settle();
    let screen = shell.read_with(&seat.cx, |shell, _| shell.screen());
    assert_eq!(screen.entity_id(), seat.home.entity_id());
    seat.home
        .read_with(&seat.cx, |home, _| assert_eq!(home.chosen, id));
}

#[gpui::test]
fn letters_typed_anywhere_find_a_pack(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    seat.press("right right");
    seat.write("cobble");
    assert_eq!((seat.words().as_str(), seat.found()), ("cobble", 3));
    assert_eq!(seat.place(), Some(0));
    // What stands above them is one of those that were found.
    assert_eq!(seat.leads(), Some("cobbleverse".into()));
    // In the search the arrows are its own. Enter hands them back, and the packs that were found stay.
    seat.press("left enter right");
    assert_eq!((seat.words().as_str(), seat.place()), ("cobble", Some(1)));
    seat.press("escape");
    assert_eq!((seat.words().as_str(), seat.found()), ("", 30));
    assert_eq!(seat.leads(), Some("prominence-2-fabric".into()));
    // What was found stays chosen.
    assert_ne!(seat.place(), Some(0));
}

/// By a key, and by an input method, which sends none.
#[gpui::test]
fn what_is_found_begins_at_its_top_while_the_wheel_still_turns(cx: &mut TestAppContext) {
    let mut seat = sit(200, cx);
    let field = seat.home.read_with(&seat.cx, |home, _| home.search.clone());
    for pictures in [0, 1, 4, 9] {
        for by_key in [true, false] {
            seat.glide(5., pictures);
            assert!(seat.scrolled() > 0.);
            if by_key {
                seat.write("c");
            } else {
                field.update_in(&mut seat.cx, |field, window, cx| {
                    use gpui::EntityInputHandler as _;
                    field.replace_text_in_range(None, "c", window, cx)
                });
            }
            seat.pictures(20);
            assert!((40..200).contains(&seat.found()), "{}", seat.found());
            assert_eq!(seat.scrolled(), 0., "after {pictures} pictures");
            seat.press("escape");
        }
    }
}

/// Also when it was in sight already, and the wheel would only now have carried it off.
#[gpui::test]
fn a_card_the_keys_go_to_stays_in_sight(cx: &mut TestAppContext) {
    let mut seat = sit(200, cx);
    seat.press("down");
    for pictures in [0, 1, 4, 9] {
        seat.glide(5., pictures);
        seat.press("right");
        seat.pictures(20);
        let key = seat.shown()[seat.place().unwrap()].clone();
        let (_, top) = seat.stands(&key);
        assert!(
            (0. ..600.).contains(&top),
            "{top} after {pictures} pictures"
        );
    }
}

#[gpui::test]
fn a_slash_or_a_space_are_no_words(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    seat.write("/");
    assert_eq!((seat.words().as_str(), seat.found()), ("", 6));
    seat.write("atm");
    assert_eq!((seat.words().as_str(), seat.found()), ("atm", 0));
    seat.press("escape");
    seat.write(" ");
    assert_eq!((seat.words().as_str(), seat.found()), ("", 6));
}

/// 「프로」 begun at the packs: the first letter already goes to the search, and none is lost on the way there.
#[gpui::test]
fn a_syllable_begun_at_the_packs_goes_on_in_the_search(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    seat.with("prominence-2-fabric", |pack| {
        pack.local_name.ko = "프로미넌스 II".into()
    });
    let field = seat.home.read_with(&seat.cx, |home, _| home.search.clone());
    let steps = [
        ("ㅍ", false),
        ("프", false),
        ("프", true),
        ("ㄹ", false),
        ("로", false),
        ("로", true),
    ];
    for (syllable, is_done) in steps {
        field.update_in(&mut seat.cx, |field, window, cx| {
            use gpui::EntityInputHandler as _;
            match is_done {
                false => field.replace_and_mark_text_in_range(None, syllable, None, window, cx),
                true => field.replace_text_in_range(None, syllable, window, cx),
            }
        });
        seat.settle();
    }
    assert_eq!(seat.words(), "프로");
    let focused = seat.cx.update(|window, cx| {
        use gpui::Focusable as _;
        field.focus_handle(cx).is_focused(window)
    });
    assert!(focused, "the search has no keyboard");
    assert_eq!(seat.found(), 1);
}

/// What leaves a group while somebody looks at it leaves its place empty, as everywhere.
#[gpui::test]
fn a_group_shows_only_its_packs(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    for id in ["cobbleverse", "prominence-2-fabric", "aged"] {
        seat.with(id, |pack| pack.group = Some("친구들이랑".into()));
    }
    seat.show(Group::Named("친구들이랑".into()));
    assert_eq!(seat.shown(), ["cobbleverse", "prominence-2-fabric", "aged"]);
    seat.with("prominence-2-fabric", |pack| pack.group = None);
    assert_eq!(seat.shown(), ["cobbleverse", "", "aged"]);
    seat.show(Group::Ours);
    assert_eq!(seat.found(), 3);
    seat.show(Group::All);
    assert_eq!(seat.found(), 30);
}

#[gpui::test]
fn an_order_is_for_the_side_it_was_chosen_on(cx: &mut TestAppContext) {
    let mut seat = sit(6, cx);
    seat.home
        .update(&mut seat.cx, |home, cx| home.order_by(By::Name, cx));
    seat.settle();
    assert_eq!(seat.acts.take(), [Act::Order(Side::Translate, By::Name)]);
    assert_eq!(seat.shown()[..2], ["all-the-mods-10", "cobbleverse"]);
}

#[gpui::test]
fn the_menu_of_a_card_opens_by_key_and_gives_the_keys_back(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    let is_open = |seat: &Seat| seat.home.read_with(&seat.cx, |home, _| home.menu.is_some());
    seat.press("right shift-f10");
    assert!(is_open(&seat));
    seat.press("escape");
    assert!(!is_open(&seat));
    // And it was the menu that this one shut, nothing else.
    assert_eq!(seat.at(), Place::Home);
    seat.press("right");
    assert_eq!(seat.place(), Some(2));
}

/// The packs make way for the downloads, and somebody who has looked at one of them still does, before and after.
#[gpui::test]
fn the_packs_stand_in_what_the_downloads_leave(cx: &mut TestAppContext) {
    let mut seat = sit(200, cx);
    seat.show_downloads(true);
    let width = |seat: &Seat| {
        seat.home
            .read_with(&seat.cx, |home, _| home.laid.unwrap().whole)
    };
    assert_eq!((width(&seat), seat.scrolled()), (740., 0.));
    seat.show_downloads(false);
    assert_eq!((width(&seat), seat.scrolled()), (1216., 0.));

    seat.scroll_to(1500.);
    let at = seat.scrolled();
    let looked_at = seat.home.read_with(&seat.cx, |home, cx| {
        let laid = home.laid.unwrap();
        let line = ((at - laid.top_of(0)) / (laid.top_of(laid.columns) - laid.top_of(0))).ceil();
        let place = line as usize * laid.columns;
        home.library(cx).packs[home.found[place].unwrap()]
            .key()
            .clone()
    });
    let (columns, below) = seat.stands(&looked_at);
    assert_eq!(columns, 6);
    seat.show_downloads(true);
    let (columns, now) = seat.stands(&looked_at);
    assert_eq!(columns, 4);
    assert!((now - below).abs() < 1., "{below} and then {now}");
    seat.show_downloads(false);
    assert!((seat.scrolled() - at).abs() < 1.);
}

#[gpui::test]
fn escape_shuts_the_downloads_and_the_packs_can_be_opened_beside_them(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    let is_open = |seat: &Seat| {
        seat.shell
            .read_with(&seat.cx, |shell, _| shell.shows_downloads())
    };
    seat.show_downloads(true);
    seat.press("right escape");
    assert_eq!((seat.place(), is_open(&seat)), (Some(1), false));
    seat.show_downloads(true);
    seat.press("enter");
    assert!(matches!(seat.at(), Place::Pack(..)));
    assert!(!is_open(&seat));
}

#[gpui::test]
fn ctrl_and_the_wheel_make_cards_larger_and_smaller(cx: &mut TestAppContext) {
    let mut seat = sit(200, cx);
    let columns = |seat: &Seat| {
        seat.home
            .read_with(&seat.cx, |home, _| home.laid.unwrap().columns)
    };
    seat.scroll_to(900.);
    seat.cx
        .simulate_mouse_move(point(px(700.), px(500.)), None, Modifiers::none());
    seat.settle();
    let over = seat.home.read_with(&seat.cx, |home, _| home.over.clone());
    let over = over.expect("the pointer is at a card");
    let (_, below) = seat.stands(&over);
    seat.turn_wheel(3., 700., 500.);
    assert_eq!(seat.acts.take(), [Act::Size(CardSize::Large)]);
    let (count, now) = seat.stands(&over);
    assert_eq!(count, 5);
    assert!((now - below).abs() < 1., "{below} and then {now}");
    // There is none larger, and it scrolls by none of this.
    seat.turn_wheel(3., 700., 500.);
    assert_eq!((seat.acts.take(), columns(&seat)), (vec![], 5));
    seat.turn_wheel(-3., 700., 500.);
    seat.turn_wheel(-3., 700., 500.);
    let sizes = [CardSize::Normal, CardSize::Small].map(Act::Size);
    assert_eq!((seat.acts.take(), columns(&seat)), (sizes.into(), 8));
}

/// What comes while somebody looks is seen the next time, but for a card on which there was nothing.
#[gpui::test]
fn no_card_turns_into_another_while_somebody_looks(cx: &mut TestAppContext) {
    let art = |path: &'static str| Art {
        path: path.into(),
        focus: (50., 50.),
    };
    let mut library = (*Sample::of(2).library()).clone();
    for pack in &mut library.packs {
        (pack.icon, pack.cover, pack.menu, pack.screenshot) = (None, None, None, None);
    }
    library.packs[0].menu = Some(art("menu"));
    let [first, second] = [0, 1].map(|ix| library.packs[ix].key().clone());
    let mut seat = sit_on(Side::Translate, Arc::new(library), cx);
    let menu = Face::Scene(Scene::Picture(art("menu")));
    let icon = Face::Icon("icon".into());
    assert_eq!(
        (seat.face(&first), seat.face(&second)),
        (menu.clone(), Face::Name)
    );
    for key in [&first, &second] {
        seat.with(key, |pack| {
            pack.icon = Some(Mark {
                path: "icon".into(),
                clear: false,
            })
        });
    }
    assert_eq!(
        (seat.face(&first), seat.face(&second)),
        (menu, icon.clone())
    );
    seat.home.update(&mut seat.cx, |home, cx| {
        home.come_again(moru_frame::Again::Back, cx)
    });
    seat.settle();
    assert_eq!(
        (seat.face(&first), seat.face(&second)),
        (icon.clone(), icon)
    );
}

/// Every place the keyboard can go to on the first screen shows that it is there, and none of them is a dead end.
#[gpui::test]
fn tab_goes_around_the_whole_window(cx: &mut TestAppContext) {
    let mut seat = sit(30, cx);
    let mut places = Vec::new();
    for _ in 0..60 {
        seat.press("tab");
        let place = seat.cx.update(|window, cx| window.focused(cx)).unwrap();
        if places.first() == Some(&place) {
            break;
        }
        places.push(place);
    }
    assert!((12..40).contains(&places.len()), "{} places", places.len());
    // From wherever it is the arrows still choose, but in the search, where it came to first.
    seat.press("tab right");
    assert_eq!(seat.place(), Some(1));
}

#[gpui::test]
fn nothing_moves_while_more_becomes_known_of_the_packs(cx: &mut TestAppContext) {
    // What is found out about each on its own, and how it is before that.
    type Part = (&'static str, fn(&mut Pack));
    let parts: [Part; 4] = [
        ("their pictures", |pack| {
            (pack.cover, pack.icon) = (None, None);
        }),
        ("the pictures from their games", |pack| {
            (pack.menu, pack.screenshot) = (None, None);
        }),
        ("how much of them can be read", |pack| pack.spoken = None),
        ("which have a translation", |pack| pack.offer = None),
    ];
    let whole = Sample::of(30).library();
    let without = |parts: &[Part]| {
        let mut library = (*whole).clone();
        for (_, hide) in parts {
            library.packs.iter_mut().for_each(hide);
        }
        library
    };
    let look = |seat: &mut Seat| {
        standing();
        seat.cx.update(|window, cx| window.draw(cx).clear(cx));
        standing()
    };
    for side in [Side::Play, Side::Translate] {
        let mut seat = sit_on(side, Arc::new(without(&parts)), cx);
        let mut seen = look(&mut seat);
        for (ix, (what, _)) in parts.iter().enumerate() {
            seat.change(without(&parts[ix + 1..]));
            let now = look(&mut seat);
            let moved = Between::of(&seen, &now).moved;
            assert!(moved.is_empty(), "{side:?}: {what} pushes away {moved:#?}");
            seen = now;
        }
    }
}
