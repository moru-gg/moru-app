//! What somebody answers the first time, and where that leads him.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, TestAppContext, VisualTestContext, WeakEntity, Window, div, px, size,
};
use moru_accounts::data::{self as accounts, Accounts, Ai, AiKind, Connecting, Stands, Step};
use moru_frame::{
    Bar, Desk, Language, Place, Router, Shell, Side, Tab,
    stage::{Art, Mark},
};
use moru_home::data::{self as home, Library, Pack, Theirs};
use moru_ui::Tone;

use crate::{
    Desks, First, Page,
    data::{Act, Here, Offered, Popular, Source},
    tiles::Tiles,
};

const LINK: &str = "moru://pack/ftb/130";

/// What is known, and what was asked for.
#[derive(Default)]
struct Known {
    here: Arc<Here>,
    library: Arc<Library>,
    accounts: Arc<Accounts>,
    acts: Vec<Act>,
    plays: Vec<home::Act>,
}

#[derive(Clone, Default)]
struct Behind(Rc<RefCell<Known>>);

impl Source for Behind {
    fn here(&self) -> Arc<Here> {
        self.0.borrow().here.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.0.borrow_mut().acts.push(act);
        None
    }
}

impl home::Source for Behind {
    fn library(&self) -> Arc<Library> {
        self.0.borrow().library.clone()
    }

    fn act(&mut self, act: home::Act) -> Option<SharedString> {
        // The window says that by itself as soon as it is there.
        if act != home::Act::LookAgain {
            self.0.borrow_mut().plays.push(act);
        }
        None
    }
}

impl accounts::Source for Behind {
    fn accounts(&self) -> Arc<Accounts> {
        self.0.borrow().accounts.clone()
    }

    fn act(&mut self, act: accounts::Act) -> Option<SharedString> {
        let mut known = self.0.borrow_mut();
        let accounts = Arc::make_mut(&mut known.accounts);
        match act {
            accounts::Act::Connect(id) => {
                accounts.connecting = Some(Connecting {
                    id,
                    step: Step::Browser,
                });
            }
            accounts::Act::CancelConnecting => accounts.connecting = None,
            _ => {}
        }
        None
    }
}

struct Ways(Behind);

/// Any other screen.
struct Elsewhere;

impl Render for Elsewhere {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Router for Ways {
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
        let Place::First(link) = place else {
            return cx.new(|_| Elsewhere).into();
        };
        let desks = Desks {
            first: cx.new(|_| Desk::new(Box::new(self.0.clone()) as _)),
            packs: cx.new(|_| Desk::new(Box::new(self.0.clone()) as _)),
            accounts: cx.new(|_| Desk::new(Box::new(self.0.clone()) as _)),
        };
        cx.new(|cx| First::new(desks, shell, link.clone(), window, cx))
            .into()
    }

    fn downloads(&self, _: WeakEntity<Shell>, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Elsewhere).into()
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
    first: Entity<First>,
    known: Rc<RefCell<Known>>,
    cx: VisualTestContext,
}

/// Somebody starts moru for the first time, by a link or by hand.
fn sit(link: Option<&str>, known: Known, cx: &mut TestAppContext) -> Seat {
    cx.update(|cx| moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap());
    let behind = Behind(Rc::new(RefCell::new(known)));
    let known = behind.0.clone();
    let place = Place::First(link.map(|link| link.to_owned().into()));
    let (stand, cx) = cx.add_window_view(|window, cx| {
        let (router, side) = (Rc::new(Ways(behind)), Side::default());
        Stand(Shell::new(router, Bar::default(), side, place, window, cx))
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked_with_frame();
    let shell = stand.read_with(&*cx, |stand, _| stand.0.clone());
    let screen = shell.read_with(&*cx, |shell, _| shell.screen());
    Seat {
        shell,
        first: screen.downcast::<First>().unwrap(),
        known,
        cx: cx.clone(),
    }
}

impl Seat {
    fn does(&mut self, act: impl FnOnce(&mut First, &mut Window, &mut Context<First>)) {
        self.first.update_in(&mut self.cx, act);
        self.settle();
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.settle();
    }

    /// What there is to do on a page has the keyboard only once the page is there.
    fn settle(&mut self) {
        self.cx.run_until_parked_with_frame();
        self.cx.run_until_parked_with_frame();
    }

    /// Something of what is known is another now.
    fn learns(&mut self, change: impl FnOnce(&mut Known)) {
        change(&mut self.known.borrow_mut());
        self.does(|first, _, cx| {
            first.desks.first.update(cx, |_, cx| cx.notify());
            first.desks.packs.update(cx, |_, cx| cx.notify());
            first.desks.accounts.update(cx, |_, cx| cx.notify());
        });
    }

    fn at(&self) -> (Place, Side) {
        let at = |shell: &Shell, _: &App| (shell.place().clone(), shell.side());
        self.shell.read_with(&self.cx, at)
    }

    fn page(&self) -> Page {
        self.first.read_with(&self.cx, |first, _| first.page)
    }

    /// What is kept for the next time.
    fn answers(&self) -> Vec<Side> {
        let known = self.known.borrow();
        let answers = known.acts.iter().filter_map(|act| match act {
            Act::Answer(side) => Some(*side),
            _ => None,
        });
        answers.collect()
    }
}

/// One that was found in another launcher, played so many minutes ago.
fn pack(id: &'static str, played: u32) -> Pack {
    Pack {
        id: id.into(),
        name: id.into(),
        played: Some(played),
        theirs: Some(Theirs {
            launcher: "CurseForge".into(),
            place: format!("/packs/{id}").into(),
            is_here: true,
        }),
        ..Pack::default()
    }
}

fn with(packs: Vec<Pack>) -> Known {
    Known {
        library: Arc::new(Library {
            packs,
            ..Library::default()
        }),
        ..Known::default()
    }
}

fn chatgpt(stands: Stands, in_use: bool) -> Arc<Accounts> {
    Arc::new(Accounts {
        ais: vec![Ai {
            id: "chatgpt".into(),
            name: "ChatGPT".into(),
            maker: "OpenAI".into(),
            kind: AiKind::Plan,
            model: None,
            stands,
            in_use,
            takes_code: true,
            key_page: None,
        }],
        ..Accounts::default()
    })
}

#[gpui::test]
fn who_came_to_play_begins_with_a_pack(cx: &mut TestAppContext) {
    let known = with(vec![pack("old", 90), pack("new", 3)]);
    let mut seat = sit(None, known, cx);
    // What is in front needs no pointer.
    seat.press("enter");
    assert_eq!(
        (seat.page(), seat.answers()),
        (Page::Packs, vec![Side::Play])
    );
    // Those that are seen are counted before all others.
    let counted = Act::Count(vec!["new".into(), "old".into()]);
    assert!(seat.known.borrow().acts.contains(&counted));
    seat.press("enter");
    let plays = seat.known.borrow().plays.clone();
    assert_eq!(plays, [home::Act::Play("new".into())]);
    assert_eq!(
        seat.at(),
        (Place::Pack("new".into(), Tab::Worlds), Side::Play)
    );
}

#[gpui::test]
fn who_came_to_translate_connects_an_ai_and_goes_on(cx: &mut TestAppContext) {
    let known = Known {
        accounts: chatgpt(Stands::Away, false),
        ..Known::default()
    };
    let mut seat = sit(None, known, cx);
    seat.does(|first, window, cx| first.choose(Side::Translate, window, cx));
    assert_eq!(seat.page(), Page::Ais);
    // The window may be closed now, and the question isn't asked again.
    assert_eq!(seat.answers(), [Side::Translate]);
    seat.learns(|known| known.accounts = chatgpt(Stands::Connected, true));
    assert_eq!(seat.at(), (Place::Home, Side::Translate));
}

#[gpui::test]
fn nobody_connects_what_translates_already(cx: &mut TestAppContext) {
    let known = Known {
        here: Arc::new(Here {
            has_translated: true,
            ..Here::default()
        }),
        accounts: chatgpt(Stands::Connected, true),
        ..Known::default()
    };
    // Somebody with translations of moru 2 most likely wants to go on with them.
    let mut seat = sit(None, known, cx);
    seat.press("enter");
    assert_eq!(seat.answers(), [Side::Translate]);
    assert_eq!(seat.at(), (Place::Home, Side::Translate));
}

#[gpui::test]
fn one_that_wants_him_to_sign_in_again_does_not_translate(cx: &mut TestAppContext) {
    let known = Known {
        accounts: chatgpt(Stands::SignedOut, true),
        ..Known::default()
    };
    let mut seat = sit(None, known, cx);
    seat.does(|first, window, cx| first.choose(Side::Translate, window, cx));
    assert_eq!(seat.page(), Page::Ais);
}

#[gpui::test]
fn who_does_not_want_to_be_asked_is_not_asked_again(cx: &mut TestAppContext) {
    for (has_translated, side) in [(false, Side::Play), (true, Side::Translate)] {
        let known = Known {
            here: Arc::new(Here {
                has_translated,
                ..Here::default()
            }),
            ..Known::default()
        };
        let mut seat = sit(None, known, cx);
        seat.does(|first, window, cx| first.pass(window, cx));
        assert_eq!(seat.answers(), [side]);
        assert_eq!(seat.at(), (Place::Home, side));
    }
}

#[gpui::test]
fn a_link_is_followed_whatever_the_answer_is(cx: &mut TestAppContext) {
    let known = || Known {
        here: Arc::new(Here {
            has_translated: true,
            ..Here::default()
        }),
        accounts: chatgpt(Stands::Connected, true),
        ..with(vec![pack("new", 3)])
    };
    let there = Place::Open(LINK.into());
    // It leads to a pack to play, and nobody has to choose another one.
    let mut seat = sit(Some(LINK), known(), cx);
    seat.press("enter");
    assert_eq!(seat.answers(), [Side::Play]);
    assert_eq!(seat.at().0, there);

    let mut seat = sit(Some(LINK), known(), cx);
    seat.does(|first, window, cx| first.choose(Side::Translate, window, cx));
    assert_eq!(seat.at().0, there);

    let mut seat = sit(Some(LINK), known(), cx);
    seat.does(|first, window, cx| first.pass(window, cx));
    assert_eq!(seat.at().0, there);
}

#[gpui::test]
fn escape_leads_back_one_page_at_a_time(cx: &mut TestAppContext) {
    let known = Known {
        accounts: chatgpt(Stands::Away, false),
        ..Known::default()
    };
    let mut seat = sit(None, known, cx);
    seat.does(|first, window, cx| first.choose(Side::Translate, window, cx));
    seat.learns(|known| {
        Arc::make_mut(&mut known.accounts).connecting = Some(Connecting {
            id: "chatgpt".into(),
            step: Step::Browser,
        });
    });
    // From the browser to the AIs first.
    seat.press("escape");
    assert_eq!(seat.page(), Page::Ais);
    assert_eq!(seat.known.borrow().accounts.connecting, None);
    seat.press("escape");
    assert_eq!(seat.page(), Page::Question);
    // Before that there is nothing.
    seat.press("escape");
    assert_eq!(seat.at().0, Place::First(None));
}

#[gpui::test]
fn who_turns_the_leaves_with_the_keyboard_starts_nothing(cx: &mut TestAppContext) {
    let ids = ["a", "b", "c", "d", "e", "f", "g"];
    let packs = ids.iter().zip(1..).map(|(id, played)| pack(id, played));
    let mut seat = sit(None, with(packs.collect()), cx);
    seat.press("enter");
    // From the first pack to the way to the others: the first of them is no place to be led to.
    seat.press("shift-tab");
    seat.press("enter");
    assert_eq!(seat.first.read_with(&seat.cx, |first, _| first.leaf), 1);
    let counted = Act::Count(vec!["f".into(), "g".into()]);
    assert!(seat.known.borrow().acts.contains(&counted));
    seat.press("enter");
    assert_eq!(*seat.known.borrow().plays, []);
}

#[gpui::test]
fn who_has_no_packs_gets_one_that_many_play(cx: &mut TestAppContext) {
    let mut seat = sit(None, Known::default(), cx);
    seat.press("enter");
    assert!(seat.known.borrow().acts.contains(&Act::Offer));
    seat.learns(|known| {
        known.here = Arc::new(Here {
            offered: Offered::One(Popular {
                name: "COBBLEVERSE".into(),
                is_translated: true,
                ..Popular::default()
            }),
            ..Here::default()
        });
    });
    seat.press("enter");
    assert_eq!(seat.known.borrow().acts.last(), Some(&Act::Get));
    assert_eq!(seat.at(), (Place::Home, Side::Play));
    let shows = |shell: &Shell, _: &App| shell.shows_downloads();
    assert!(seat.shell.read_with(&seat.cx, shows));
}

/// A picture somebody sees is the same as long as he is there, whatever else is found.
#[test]
fn a_picture_that_is_seen_stays() {
    let art = |path: &str| Art {
        path: path.to_owned().into(),
        focus: (50., 50.),
    };
    let covered = |id: &'static str, played| Pack {
        cover: Some(art(id)),
        ..pack(id, played)
    };
    let mut library = Library {
        packs: vec![pack("plain", 1), covered("one", 2), covered("two", 3)],
        looking: true,
        ..Library::default()
    };
    let mut here = Here::default();
    let mut tiles = Tiles::default();
    // Which were played last isn't known before all are found.
    tiles.follow(&library, &here);
    assert_eq!(tiles.all(), [None; 6]);
    library.looking = false;
    tiles.follow(&library, &here);
    let (one, two) = (Some("/packs/one"), Some("/packs/two"));
    assert_eq!(tiles.all(), [one, two, None, None, None, None]);
    // The one without a wide picture has its place, and others that many play come after it.
    here.popular = vec![art("a"), art("b"), art("c"), art("d")];
    tiles.follow(&library, &here);
    let popular = [Some("a"), Some("b"), Some("c")];
    assert_eq!(tiles.all()[2], None);
    assert_eq!(tiles.all()[3..], popular);
    library.packs[0].icon = Some(Mark {
        path: "icon".into(),
        clear: false,
    });
    here.is_dressed = true;
    tiles.follow(&library, &here);
    assert_eq!(tiles.all()[..3], [one, two, Some("/packs/plain")]);
}
