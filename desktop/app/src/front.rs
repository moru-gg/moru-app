//! The window. It is there before the packs are, makes room for a game, and is there again when the game is over.

use std::{rc::Rc, time::Duration};

use gpui::{
    App, Context, Entity, GraphicalEnvironment, QuitMode, Subscription, TitlebarOptions, Window,
    WindowHandle, WindowOptions, WindowingRequest, px, size,
};
use moru_engine::{Engine, Game, Kept, Opened};
use moru_frame::{Bar, Place, Renew, Shell, measure};

use crate::{arrival, freed, place, screens::Screens, start, tell, wish::Wish};

/// How long after the window all that was there for it is gone as well.
const GONE: Duration = Duration::from_secs(2);
/// When it shows how much moru needs without one.
const CALM: Duration = Duration::from_secs(10);

pub struct Front {
    screens: Rc<Screens>,
    bar: Bar,
    kept: Option<Kept>,
    /// The window is being made.
    is_opening: bool,
    /// Packs that were asked for before any was there.
    plays: Vec<String>,
    /// Whom to tell once there is a window: somebody has started the program again.
    seen: Vec<Box<dyn FnOnce()>>,
    /// The program is ending, and won't show anything any more.
    is_over: bool,
    /// Where the person was when the window was closed for a game.
    leaves: Option<Place>,
    away: Option<Away>,
    watch: Vec<Subscription>,
}

fn window(cx: &App) -> Option<WindowHandle<Shell>> {
    let mut all = cx.windows().into_iter();
    all.find_map(|window| window.downcast::<Shell>())
}

/// Whether whoever closes the window is asked first, as a translation that runs stops with the program. With a game or on a Mac
/// the program goes on without a window.
fn asks_to_close(
    screens: &Screens,
    kept: Option<&Kept>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let engine = screens.engine().filter(|_| !cfg!(target_os = "macos"));
    let runs = engine.is_some_and(|engine| {
        let engine = engine.read(cx);
        engine.translates() && !engine.is_playing()
    });
    let Some(shell) = window.root::<Shell>().flatten().filter(|_| runs) else {
        return false;
    };
    let kept = kept.cloned();
    let close = move |window: &mut Window, cx: &mut App| {
        if let Some(kept) = &kept {
            place::keep(kept, window, cx);
        }
        window.remove_window();
    };
    let question = moru_workbench::before_closing(shell.downgrade(), close, cx);
    // It may be closed from the taskbar, where nobody sees a question in it.
    window.activate_window();
    shell.update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx));
    true
}

/// The next time begins on the side one is on. The first questions have their own answer.
fn keep_side(settings: Kept, shell: &Entity<Shell>, cx: &mut App) {
    // Who has come past them by a shortcut to a pack hasn't said yet which one is his.
    let side = settings.now().side;
    let mut kept = side.unwrap_or(shell.read(cx).side());
    let keep = move |shell: Entity<Shell>, cx: &mut App| {
        let shell = shell.read(cx);
        let side = shell.side();
        if side != kept && !matches!(shell.place(), Place::First(_)) {
            kept = side;
            settings.change(|settings| settings.side = Some(side));
        }
    };
    cx.observe(shell, keep).detach();
}

/// While there is no window.
struct Away {
    display: Option<GraphicalEnvironment>,
    place: Place,
    /// The person has closed it himself, and wants to see it again only after a crash.
    for_good: bool,
}

impl Front {
    pub fn new(screens: Screens, bar: Bar, kept: Option<Kept>, cx: &mut Context<Self>) -> Self {
        let front = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, _| {
            // It is closed from here, too.
            let front = front.clone();
            cx.defer(move |cx| {
                front.update(cx, |front, cx| front.is_closed(cx)).ok();
            });
        });
        Self {
            screens: Rc::new(screens),
            bar,
            kept,
            is_opening: false,
            plays: Vec::new(),
            seen: Vec::new(),
            is_over: false,
            leaves: None,
            away: None,
            watch: vec![closed],
        }
    }

    /// The folder with the packs is open, or can't be. The window may have been there for a while.
    pub fn packs_are_here(&mut self, opened: Opened, cx: &mut Context<Self>) {
        start::has_packs();
        let (launcher, settings) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                log::error!("the folder with the packs can't be opened: {error}");
                return self.screens.stay_away(error.to_string(), cx);
            }
        };
        moru_ui::keep_copies(launcher.root().join("look"), cx);
        let engine = self.screens.come(launcher, settings, cx);
        self.watch.push(cx.subscribe(&engine, Self::follow));
        if let Some(window) = window(cx) {
            let come = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                shell.open_anew(window, cx);
                arrival::once_seen(window, |_| arrival::settle());
            };
            window.update(cx, come).ok();
        }
        for pack in std::mem::take(&mut self.plays) {
            self.play(pack, cx);
        }
    }

    #[cfg(feature = "frames")]
    pub fn nth_pack(&self, ix: usize, cx: &App) -> Option<String> {
        let engine = self.screens.engine()?;
        let packs = engine.read(cx).packs();
        packs.get(ix).map(|pack| pack.id().to_owned())
    }

    /// How many downloads there are, and whether packs are still being counted.
    #[cfg(feature = "frames")]
    pub fn goes_on(&self, cx: &App) -> (usize, bool) {
        let downloads = self.screens.engine().map_or(0, |engine| {
            let engine = engine.read(cx);
            engine.jobs().filter(|job| !job.is_done()).count()
        });
        (downloads, !self.is_settled(cx))
    }

    /// Whether every pack has been counted.
    #[cfg(feature = "frames")]
    pub fn is_settled(&self, cx: &App) -> bool {
        self.screens.engine().is_some_and(|engine| {
            let engine = engine.read(cx);
            engine.knows_packs()
                && engine
                    .packs()
                    .iter()
                    .all(|pack| engine.is_counted(pack.id()))
        })
    }

    /// Where somebody comes to who wants to be there: as long as he has never said what he is here for, he is asked that first.
    pub fn way_to(&self, place: Place) -> Place {
        let kept = self.kept.as_ref();
        if kept.is_none_or(|kept| kept.now().side.is_some()) {
            return place;
        }
        match place {
            Place::Home => Place::First(None),
            Place::Open(link) => Place::First(Some(link)),
            place => place,
        }
    }

    pub fn open(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.is_opening {
            return;
        }
        self.is_opening = true;
        let spot = self.kept.as_ref().and_then(|kept| kept.now().window);
        let (bounds, display_id) = place::bounds(spot, cx);
        let options = WindowOptions {
            window_bounds: Some(bounds),
            display_id,
            window_min_size: Some(size(px(760.), px(520.))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::NAME.into()),
                ..TitlebarOptions::default()
            }),
            app_id: Some("moru".into()),
            ..WindowOptions::default()
        };
        let (screens, bar, kept) = (self.screens.clone(), self.bar.clone(), self.kept.clone());
        let opening = cx.open_window(options, move |window, cx| {
            #[cfg(feature = "proof")]
            moru_frame::note_opening(window);
            // Not when it comes back after a game.
            if !start::is_seen() {
                let screens = screens.clone();
                start::tell(window, move |cx| screens.packs_seen(cx));
            }
            let has_packs = screens.engine().is_some();
            arrival::once_seen(window, move |_| {
                start::has_window();
                if has_packs {
                    arrival::settle();
                }
            });
            window.on_window_should_close(cx, {
                let (screens, kept) = (screens.clone(), kept.clone());
                move |window, cx| {
                    let is_asked = asks_to_close(&screens, kept.as_ref(), window, cx);
                    if let Some(kept) = kept.as_ref().filter(|_| !is_asked) {
                        place::keep(kept, window, cx);
                    }
                    !is_asked
                }
            });
            let side = kept.as_ref().and_then(|kept| kept.now().side);
            let side = side.unwrap_or_default();
            let shell = Shell::new(screens.clone(), bar, side, place, window, cx);
            if let Some(kept) = kept {
                keep_side(kept, &shell, cx);
            }
            let renew = move |_, _: &Renew, cx: &mut App| {
                if let Some(engine) = screens.engine() {
                    engine.update(cx, |engine, cx| engine.renew(cx));
                }
            };
            cx.subscribe(&shell, renew).detach();
            shell
        });
        cx.spawn(async move |front, cx| {
            let opened = opening.await;
            front.update(cx, |front, cx| front.is_open(opened, cx)).ok();
        })
        .detach();
        cx.activate(true);
    }

    fn is_open(&mut self, opened: gpui::Result<WindowHandle<Shell>>, cx: &mut Context<Self>) {
        self.is_opening = false;
        self.tell_who_waits(cx);
        let error = match opened {
            #[cfg(target_os = "linux")]
            Ok(window) => return crate::mapped::see_to(window, cx),
            #[cfg(not(target_os = "linux"))]
            Ok(_) => return,
            Err(_) if self.is_over => return,
            Err(error) => error,
        };
        log::error!("the window can't be opened: {error:#}");
        if self.screens.is_playing(cx) {
            // The game goes on, and whoever asks for moru next has it try again.
            self.away = Some(Away {
                display: None,
                place: Place::Home,
                for_good: false,
            });
        } else {
            // Without a window nobody could end the program, and it would be in the way of the next one.
            tell::no_window(&format!("{error:#}"));
            std::process::exit(1);
        }
    }

    /// Starts a pack that was asked for from outside.
    pub fn play(&mut self, pack: String, cx: &mut Context<Self>) {
        match self.screens.engine() {
            Some(engine) => engine.update(cx, |engine, cx| engine.play_once_known(pack, cx)),
            None => self.plays.push(pack),
        }
    }

    /// Somebody has started the program once more, or has opened a link. `seen` is called once there is a window for it, and
    /// dropped if this program ends before that.
    pub fn hear(&mut self, wish: Wish, seen: impl FnOnce() + 'static, cx: &mut Context<Self>) {
        if self.is_over {
            return;
        }
        self.seen.push(Box::new(seen));
        match wish {
            Wish::See => self.come_forward(None, cx),
            Wish::Play(pack) => {
                self.come_forward(None, cx);
                self.play(pack, cx);
            }
            Wish::Open(link) => {
                if let Some(engine) = self.screens.engine() {
                    engine.update(cx, |engine, cx| engine.follow_link(&link, cx));
                }
                self.come_forward(Some(Place::Open(link.into())), cx);
            }
        }
        self.tell_who_waits(cx);
    }

    /// Another moru takes this one's place.
    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.is_over = true;
        cx.quit();
    }

    fn tell_who_waits(&mut self, cx: &App) {
        if window(cx).is_some() {
            self.seen.drain(..).for_each(|tell| tell());
        }
    }

    /// Shows the window, and in it this place instead of the one that was there.
    fn come_forward(&mut self, place: Option<Place>, cx: &mut Context<Self>) {
        match window(cx) {
            Some(window) => {
                let here = window.read(cx).ok().map(Shell::place);
                let place = match here {
                    // The question comes before whatever somebody wants to see now.
                    Some(Place::First(_)) => place.map(|place| self.way_to(place)),
                    _ => place,
                };
                let come =
                    move |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
                        if let Some(place) = place {
                            shell.go(place, window, cx);
                        }
                        window.activate_window();
                    };
                window.update(cx, come).ok();
                cx.activate(true);
            }
            None => match &mut self.away {
                Some(away) => {
                    if let Some(place) = place {
                        away.place = place;
                    }
                    self.come_back(cx);
                }
                // On a Mac the program goes on without a window.
                None => self.open(self.way_to(place.unwrap_or(Place::Home)), cx),
            },
        }
    }

    fn follow(&mut self, engine: Entity<Engine>, game: &Game, cx: &mut Context<Self>) {
        match *game {
            Game::Began => {
                // Whoever closes the window now wants only the game, and somebody has to look after it.
                cx.set_quit_mode(QuitMode::Explicit);
                if !engine.read(cx).keeps_window() {
                    self.leave(cx);
                }
            }
            Game::Over { crashed } => {
                let is_last = !engine.read(cx).is_playing();
                if is_last {
                    cx.set_quit_mode(QuitMode::Default);
                }
                match &self.away {
                    Some(away) if away.for_good && !crashed => {
                        if is_last {
                            self.is_over = true;
                            cx.quit();
                        }
                    }
                    Some(_) if is_last || crashed => self.come_back(cx),
                    _ => {}
                }
            }
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        for window in cx.windows() {
            let Some(window) = window.downcast::<Shell>() else {
                continue;
            };
            let kept = self.kept.clone();
            let place = window.update(cx, |shell, window, cx| {
                if let Some(kept) = &kept {
                    place::note(kept, window, cx);
                }
                window.remove_window();
                match shell.place() {
                    // After the game there is nothing more to be done for a link.
                    Place::Open(_) => Place::Home,
                    place => place.clone(),
                }
            });
            self.leaves = place.ok();
        }
    }

    fn is_closed(&mut self, cx: &mut Context<Self>) {
        if !cx.windows().is_empty() {
            return;
        }
        let (place, for_good) = match self.leaves.take() {
            Some(place) => (place, false),
            None if self.screens.is_playing(cx) => (Place::Home, true),
            // It was the end of the program, which on a Mac goes on.
            None => return self.is_over = !cfg!(target_os = "macos"),
        };
        self.away = Some(Away {
            display: cx.graphical_environment(),
            place,
            for_good,
        });
        Self::make_room(cx);
    }

    /// The graphics card is all the game's, and so is the memory that moru can do without.
    fn make_room(cx: &mut Context<Self>) {
        let without_display = cx.request_windowing(WindowingRequest::Headless);
        let background = cx.background_executor().clone();
        cx.spawn(async move |front, cx| {
            if let Err(error) = without_display.await {
                log::error!("the display is still held: {error:#}");
            }
            let mut is_away_after = async |wait| {
                background.timer(wait).await;
                let is_away = front.update(cx, |front, _| front.away.is_some());
                is_away.unwrap_or(false)
            };
            if !is_away_after(GONE).await {
                return;
            }
            background.spawn(async { freed::give_back() }).await;
            if is_away_after(CALM).await {
                let memory = measure::memory().unwrap_or_default();
                log::info!("without a window, for a game: {memory}");
            }
        })
        .detach();
    }

    fn come_back(&mut self, cx: &mut Context<Self>) {
        let Some(Away { display, place, .. }) = self.away.take() else {
            return;
        };
        let display = display.unwrap_or_default();
        let ready = cx.request_windowing(WindowingRequest::Windowed(display));
        cx.spawn(async move |front, cx| {
            if let Err(error) = ready.await {
                log::warn!("the display is as it was: {error:#}");
            }
            front.update(cx, |front, cx| front.open(place, cx)).ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs};

    use gpui::{AppContext as _, TestAppContext};
    use moru_engine::Ground;
    use moru_frame::{Language, Side};
    use moru_ui::Tone;

    use super::*;

    /// They may be on a disk that sleeps, or that isn't in.
    #[gpui::test]
    fn the_window_waits_for_no_packs(cx: &mut TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let gone = root.path().join("another disk");
        let note = format!(r#"{{"to":{gone:?},"from":{gone:?},"left":[]}}"#);
        fs::write(root.path().join("moved.json"), note).unwrap();
        let ground = Ground::at(root.path().to_owned());
        assert_eq!(ground.folder(), gone);
        let front = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let screens = Screens::opening(ground.folder(), cx);
            cx.new(|cx| Front::new(screens, Bar::default(), None, cx))
        });
        front.update(cx, |front, cx| front.open(Place::Home, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);

        let threads = tokio::runtime::Builder::new_current_thread();
        let opened = { threads }.build().unwrap().block_on(ground.open());
        assert!(opened.is_err());
        front.update(cx, |front, cx| front.packs_are_here(opened, cx));
        // Whoever starts it once more sees the same window.
        assert!(is_shown(&front, cx));
        assert_eq!(cx.windows().len(), 1);
        // It is closed, and started again before it has ended: nobody may count on this one.
        let last = cx.update(|cx| window(cx)).unwrap();
        let close = |_: &mut Shell, window: &mut Window, _: &mut Context<Shell>| {
            window.remove_window();
        };
        last.update(cx, close).unwrap();
        cx.run_until_parked();
        assert!(cfg!(target_os = "macos") || !is_shown(&front, cx));
    }

    fn new(cx: &mut TestAppContext) -> (tempfile::TempDir, Kept, Entity<Front>) {
        let root = tempfile::tempdir().unwrap();
        let kept = Kept::read(root.path());
        let front = cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let screens = Screens::opening(root.path(), cx);
            cx.new(|cx| Front::new(screens, Bar::default(), Some(kept.clone()), cx))
        });
        (root, kept, front)
    }

    /// Where the person is once the window is at rest.
    fn is_at(cx: &mut TestAppContext) -> Place {
        cx.run_until_parked();
        let window = cx.update(|cx| window(cx)).unwrap();
        window
            .update(cx, |shell, _, _| shell.place().clone())
            .unwrap()
    }

    #[gpui::test]
    fn who_is_new_is_asked_what_he_is_here_for_and_only_once(cx: &mut TestAppContext) {
        let (_root, kept, front) = new(cx);
        let link = Place::Open("moru://pack/ftb/130".into());
        let ways = |cx: &TestAppContext| {
            let ways =
                |front: &Front, _: &App| [Place::Home, link.clone()].map(|to| front.way_to(to));
            front.read_with(cx, ways)
        };
        let asked = [
            Place::First(None),
            Place::First(Some("moru://pack/ftb/130".into())),
        ];
        assert_eq!(ways(cx), asked);
        kept.change(|settings| settings.side = Some(Side::Play));
        assert_eq!(ways(cx), [Place::Home, link.clone()]);
    }

    #[gpui::test]
    fn a_link_waits_until_the_question_is_answered(cx: &mut TestAppContext) {
        let (_root, kept, front) = new(cx);
        front.update(cx, |front, cx| front.open(Place::First(None), cx));
        assert_eq!(is_at(cx), Place::First(None));
        let link = "moru://pack/ftb/130";
        let hear = |cx: &mut TestAppContext| {
            front.update(cx, |front, cx| {
                front.hear(Wish::Open(link.into()), || {}, cx)
            });
        };
        hear(cx);
        assert_eq!(is_at(cx), Place::First(Some(link.into())));
        // On the pages after it nothing has to wait any more.
        kept.change(|settings| settings.side = Some(Side::Play));
        hear(cx);
        assert_eq!(is_at(cx), Place::Open(link.into()));
    }

    #[gpui::test]
    fn a_shortcut_to_a_pack_is_no_answer(cx: &mut TestAppContext) {
        let (_root, kept, front) = new(cx);
        front.update(cx, |front, cx| front.open(Place::Home, cx));
        cx.run_until_parked();
        let shell = cx.update(|cx| window(cx)).unwrap();
        shell.update(cx, |_, _, cx| cx.notify()).unwrap();
        cx.run_until_parked();
        assert_eq!(kept.now().side, None);
        let turn = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            shell.turn(Side::Play, window, cx)
        };
        shell.update(cx, turn).unwrap();
        cx.run_until_parked();
        assert_eq!(kept.now().side, Some(Side::Play));
    }

    /// Whether somebody who starts the program once more is told that there is a window.
    fn is_shown(front: &Entity<Front>, cx: &mut TestAppContext) -> bool {
        let told = Rc::new(Cell::new(false));
        let tell = told.clone();
        front.update(cx, |front, cx| {
            front.hear(Wish::See, move || tell.set(true), cx)
        });
        cx.run_until_parked();
        told.get()
    }
}
