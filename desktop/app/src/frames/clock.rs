//! For somebody's own computer: how long he waits after every press, and for every picture of the window how long it took to come, what held it up
//! and what went on meanwhile. It is written to `moru-frames.txt` on the desktop when the window is closed, without the name of a pack, a path or an
//! account.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write as _,
    fs, mem,
    panic::Location,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use gpui::{
    App, Entity, SharedString, Window, WindowHandle,
    profiler::journal::{
        ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry, IntervalBoundary,
    },
};
use moru_frame::{Place, Shell, Side, Site, Tab};
use moru_ui::grouped;

use super::{
    changes,
    computer::{self, Load},
};
use crate::front::Front;

const FILE: &str = "moru-frames.txt";
/// How often is looked what goes on.
const LOOKS: Duration = Duration::from_millis(50);
/// Pictures of the window that are told one by one. Of more only those are that somebody could have seen coming late.
const MOST: usize = 30_000;

// From here on in milliseconds, as everything that is written down.

/// So long after somebody has come back from another window what is read again counts.
const BACK: f64 = 3000.;
/// So long after a press what comes is what it has brought.
const BROUGHT: f64 = 3000.;
/// So soon after a press another page is there because of it.
const LEADS: f64 = 1000.;
/// Whoever does the next thing so soon after the last piece has come doesn't let one see whether it was the last.
const RESTS: f64 = 200.;
/// So long after a turn of the wheel the page may still glide.
const GLIDES: f64 = 400.;
/// Less than this is written down together with what is like it.
const SMALL: f64 = 0.5;

/// What goes on.
#[derive(Clone, Copy, Default)]
struct Now {
    at: f64,
    downloads: usize,
    counts: bool,
    pictures_come: bool,
    load: Load,
}

/// A page somebody has come to.
struct Page {
    at: Instant,
    screen: &'static str,
    /// How often he has come to this very one by then.
    times: usize,
    /// Nobody has said that it is another one: it was seen when somebody looked.
    is_late: bool,
}

/// What the window's thread tells: it never waits for the rest.
#[derive(Default)]
struct Told {
    now: Now,
    card: Option<String>,
    display: Option<String>,
    /// How large the window was, and from when on.
    rooms: Vec<(Instant, String)>,
    pages: Vec<Page>,
    /// Whether it was the front one, and from when on.
    fronts: Vec<(Instant, bool)>,
}

static TOLD: LazyLock<Mutex<Told>> = LazyLock::new(Mutex::default);

/// One picture of the window.
struct Frame {
    /// When something had changed that it shows.
    wanted: Option<f64>,
    begun: f64,
    drawn: f64,
    handed: f64,
    shown: f64,
    /// The one before it belongs to the same movement.
    moves: bool,
    /// The screen's beat.
    beat: Option<f64>,
}

/// What the window's thread has done, or the graphics card.
struct Piece {
    what: &'static str,
    /// The view, or where in the code.
    name: Option<&'static str>,
    place: Option<&'static Location<'static>>,
    at: f64,
    until: f64,
    passed: f64,
    own: f64,
    bytes: usize,
}

/// What a picture has that the one before it hadn't.
struct Differs {
    at: f64,
    /// The words that came and went. They never leave the program.
    words: Vec<SharedString>,
    /// Something that was there stands elsewhere now.
    pushes: bool,
    scrolled: f64,
    /// It is only what the mouse is over that looks different.
    is_hover: bool,
}

struct Clock {
    began: Instant,
    seen: ForegroundJournalCollector,
    frames: Vec<Frame>,
    pieces: Vec<Piece>,
    /// Where in `pieces` the last small ones of a kind are.
    small: HashMap<&'static str, usize>,
    inputs: Vec<(f64, &'static str)>,
    /// When something was done that the window's thread has only heard of later, and how much later.
    waits: Vec<(f64, f64)>,
    /// From when to when a move of the mouse was dealt with that changed something.
    hovers: Vec<(f64, f64)>,
    differs: Vec<Differs>,
    now: Vec<Now>,
    lost: u64,
    is_written: bool,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn millis(span: Duration) -> f64 {
    span.as_secs_f64() * 1e3
}

/// The folder of whichever moru was used last: somebody may have a preview beside the usual one.
pub fn root(usual: PathBuf) -> PathBuf {
    if std::env::var_os("MORU_ROOT").is_some() {
        return usual;
    }
    let used = |root: &PathBuf| fs::metadata(root.join("settings.json"))?.modified();
    let preview = usual.with_file_name("moru-preview");
    match (used(&preview), used(&usual)) {
        (Ok(preview_used), Ok(usual_used)) if preview_used > usual_used => preview,
        (Ok(_), Err(_)) => preview,
        _ => usual,
    }
}

pub fn begin(front: Entity<Front>, cx: &mut App) {
    let clock = Arc::new(Mutex::new(Clock {
        began: Instant::now(),
        seen: cx.foreground_journal().collector(),
        frames: Vec::new(),
        pieces: Vec::new(),
        small: HashMap::new(),
        inputs: Vec::new(),
        waits: Vec::new(),
        hovers: Vec::new(),
        differs: Vec::new(),
        now: Vec::new(),
        lost: 0,
        is_written: false,
    }));
    thread::spawn({
        let clock = clock.clone();
        move || {
            let mut before = computer::Counters::now();
            loop {
                thread::sleep(LOOKS);
                let counters = computer::Counters::now();
                let load = counters.since(&before);
                before = counters;
                let mut clock = lock(&clock);
                let at = clock.ms(Instant::now());
                let told = lock(&TOLD).now;
                clock.now.push(Now { at, load, ..told });
                clock.hear();
            }
        }
    });
    let shells = cx.observe_new(|shell: &mut Shell, window, cx| {
        note(shell, false, cx);
        cx.observe_self(|shell, cx| note(shell, false, cx)).detach();
        if let Some(window) = window {
            let turned = |_: &mut Shell, window: &mut Window, _: &mut gpui::Context<Shell>| {
                let front = (Instant::now(), window.is_window_active());
                lock(&TOLD).fronts.push(front);
            };
            cx.observe_window_activation(window, turned).detach();
        }
    });
    shells.detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOKS).await;
            cx.update(|cx| look(&front, cx));
        }
    })
    .detach();
    let closed = {
        let clock = clock.clone();
        cx.on_window_closed(move |cx, _| {
            if cx.windows().is_empty() {
                write(&clock);
            }
        })
    };
    let quits = cx.on_app_quit(move |_| {
        write(&clock);
        async {}
    });
    closed.detach();
    quits.detach();
}

/// Where somebody is, and how often he has come to each page.
#[derive(Default)]
struct Pages {
    now: String,
    times: HashMap<String, usize>,
}

thread_local!(static PAGES: RefCell<Pages> = RefCell::default());

/// Writes down where somebody is when that is another page than before.
fn note(shell: &Shell, is_late: bool, cx: &App) {
    let screen = screen(shell, cx);
    // The page of one pack isn't that of another. This never leaves the program.
    let page = format!("{screen} {:?}", shell.place());
    PAGES.with_borrow_mut(|pages| {
        if pages.now == page {
            return;
        }
        let times = pages.times.entry(page.clone()).or_default();
        *times += 1;
        lock(&TOLD).pages.push(Page {
            at: Instant::now(),
            screen,
            times: *times,
            is_late,
        });
        pages.now = page;
    });
}

/// What goes on, from the window itself.
fn look(front: &Entity<Front>, cx: &mut App) {
    let shell: Option<WindowHandle<Shell>> = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast());
    let Some(shell) = shell else {
        return;
    };
    let (downloads, counts) = front.read(cx).goes_on(cx);
    let now = Now {
        downloads,
        counts,
        pictures_come: moru_ui::are_pictures_coming(cx),
        ..Now::default()
    };
    shell
        .update(cx, |shell, window, cx| {
            // A page may have turned to another list by itself.
            note(shell, true, cx);
            let room = room(window, cx);
            let mut told = lock(&TOLD);
            told.now = now;
            if told.card.is_none() {
                told.card = card(window);
            }
            if told.rooms.last().is_none_or(|(_, before)| *before != room) {
                told.rooms.push((Instant::now(), room));
                told.display = display(window, cx);
            }
        })
        .ok();
}

fn card(window: &Window) -> Option<String> {
    window.gpu_specs().map(|card| {
        let without = match card.is_software_emulated {
            true => ", 그래픽 카드 없이 프로세서로 그림",
            false => "",
        };
        format!("{} ({}){without}", card.device_name, card.driver_info)
    })
}

fn hertz(beat: Option<Duration>) -> String {
    match beat {
        Some(beat) => format!("{:.0}Hz", 1. / beat.as_secs_f64()),
        None => "주사율 모름".to_owned(),
    }
}

fn pixels(size: gpui::Size<gpui::Pixels>, window: &Window) -> String {
    let scale = window.scale_factor();
    let [wide, high] = [size.width, size.height].map(|points| (f32::from(points) * scale).round());
    format!("{wide}×{high}")
}

fn room(window: &Window, cx: &App) -> String {
    let how = match (window.is_fullscreen(), window.is_maximized()) {
        (true, _) => ", 전체 화면",
        (_, true) => ", 최대화",
        _ => "",
    };
    format!(
        "{} 픽셀, 배율 {:.2}{how}, {}",
        pixels(window.viewport_size(), window),
        window.scale_factor(),
        hertz(window.refresh_interval(cx)),
    )
}

/// The one the window is on. What another one is scaled by nobody says.
fn display(window: &Window, cx: &App) -> Option<String> {
    let display = window.display(cx)?;
    let others = match cx.displays().len() {
        ..=1 => String::new(),
        all => format!(" (모니터 {all}대 가운데 창이 있는 것)"),
    };
    Some(format!(
        "{} 픽셀, {}{others}",
        pixels(display.bounds().size, window),
        hertz(display.refresh_interval()),
    ))
}

fn screen(shell: &Shell, cx: &App) -> &'static str {
    match shell.place() {
        Place::Home => match shell.side() {
            Side::Play => "내 모드팩(플레이)",
            Side::Translate => "내 모드팩(번역)",
        },
        Place::Pack(_, Tab::Worlds) => "모드팩: 월드와 서버",
        Place::Pack(_, Tab::Mods) => "모드팩: 모드",
        Place::Pack(_, Tab::Translation) => "모드팩: 번역",
        Place::Pack(_, Tab::Settings) => "모드팩: 설정",
        Place::Versions(_, None) => "모드팩: 버전",
        Place::Versions(..) => "모드팩: 바꾸기 전에 살펴보기",
        Place::Browse => {
            let browse = shell.screen().downcast::<moru_browse::Browse>();
            match browse.map(|browse| browse.read(cx).site(cx)) {
                Ok(Site::CurseForge) => "둘러보기: CurseForge",
                _ => "둘러보기: Modrinth",
            }
        }
        Place::Settings(_) => "설정",
        Place::Accounts => "설정: 계정과 AI",
        Place::Jobs => "작업",
        Place::Terms => "용어집",
        Place::Translate(_) => "번역하기",
        Place::Review(_) => "검수",
        Place::Create => "만들기",
        Place::Import => "가져오기",
        Place::Export(_) => "내보내기",
        _ => "그 밖",
    }
}

fn write(clock: &Mutex<Clock>) {
    let mut clock = lock(clock);
    if mem::replace(&mut clock.is_written, true) {
        return;
    }
    clock.hear();
    let text = clock.tell();
    let desktop = moru_engine::shortcut_folders().into_iter().next();
    let folders = desktop.into_iter().chain([std::env::temp_dir()]);
    for file in folders.map(|folder| folder.join(FILE)) {
        match fs::write(&file, &text) {
            Ok(()) => return log::info!("{}", file.display()),
            Err(error) => log::error!("{}: {error}", file.display()),
        }
    }
}

impl Piece {
    fn label(&self) -> String {
        if let Some(place) = self.place {
            let place = short(place);
            // GPUI opens a window in a task of its own, with the first picture in it.
            return match place.starts_with("gpui/src/app.rs") {
                true => "창 열기".to_owned(),
                false => place,
            };
        }
        let name = match self.what {
            "handed over" => "그래픽 카드에 넘기기",
            "presented" => "화면에 내보내기",
            "letters laid out" => "글줄 짜기",
            "letters measured" => "글자 크기 재기",
            "letters cut" => "글자 그리기",
            "icons cut" => "아이콘 그리기",
            "pages made" => "그래픽 카드에 자리 만들기",
            "put on pages" => "그래픽 카드에 올리기",
            "task" => "작은 일 여럿",
            what => self.name.unwrap_or(what),
        };
        name.to_owned()
    }
}

/// `gpui/src/window.rs:865`, whoever has built it.
fn short(place: &Location<'_>) -> String {
    let file = place.file().replace('\\', "/");
    let parts: Vec<&str> = file.rsplit('/').take(3).collect();
    let parts: Vec<&str> = parts.into_iter().rev().collect();
    format!("{}:{}", parts.join("/"), place.line())
}

impl Clock {
    fn ms(&self, at: Instant) -> f64 {
        millis(at.saturating_duration_since(self.began))
    }

    /// Takes in what has been written down since the last time.
    fn hear(&mut self) {
        let turns = gpui::timed::per_second();
        let timed = mem::take(&mut *lock(&gpui::timed::TIMED));
        for one in timed {
            // After it the small ones belong to another picture.
            if one.what == "draw" {
                self.small.clear();
            }
            let at = self.ms(one.at);
            let passed = millis(one.passed);
            if one.what == "waited" {
                // No message of the system's stands for what a walk does.
                if std::env::var_os("MORU_WALK").is_none() {
                    self.waits.push((at, passed));
                }
                continue;
            }
            self.add(Piece {
                what: one.what,
                name: None,
                place: one.place,
                at,
                until: at + passed,
                passed,
                own: millis(one.took) / turns,
                bytes: one.bytes,
            });
        }
        for (at, what, _, took) in mem::take(&mut *lock(&moru_engine::MADE)) {
            let (at, passed) = (self.ms(at), millis(took));
            self.add(Piece {
                what: "made",
                name: Some(what),
                place: None,
                at,
                until: at + passed,
                passed,
                own: passed,
                bytes: 0,
            });
        }
        for change in changes::take() {
            self.differs.push(Differs {
                at: self.ms(change.at),
                pushes: !change.pushed.is_empty() && !change.is_another_page(),
                scrolled: f64::from(change.scrolled.abs()),
                words: change.new.into_iter().chain(change.gone).collect(),
                is_hover: false,
            });
        }
        let drained = self.seen.collect_unseen();
        self.lost += drained.lost;
        for entry in drained.entries {
            let event = match entry {
                ForegroundJournalEntry::Event(event) => event,
                ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(new)) => {
                    let present = new.presentation;
                    let (handed, shown) =
                        (self.ms(present.present_start), self.ms(present.present_end));
                    if let Some(frame) = self.frames.last_mut() {
                        (frame.handed, frame.shown) = (handed, shown);
                        frame.moves = present.animation_interval.is_some();
                    }
                    continue;
                }
                _ => continue,
            };
            match event {
                ForegroundEvent::Draw(draw) => {
                    let drawn = self.ms(draw.draw_end);
                    self.frames.push(Frame {
                        wanted: draw.dirty_at.map(|at| self.ms(at)),
                        begun: self.ms(draw.draw_start),
                        drawn,
                        handed: drawn,
                        shown: drawn,
                        moves: false,
                        beat: draw.refresh_interval.map(millis),
                    });
                }
                ForegroundEvent::Input(input) => {
                    let (at, until) = (self.ms(input.start), self.ms(input.end));
                    match input.kind {
                        "mouse_move" if input.caused_invalidation => self.hovers.push((at, until)),
                        "mouse_move" => {}
                        kind => self.inputs.push((at, kind)),
                    }
                    self.add(Piece {
                        what: "input",
                        name: Some(input_name(input.kind)),
                        place: None,
                        at,
                        until,
                        passed: until - at,
                        own: until - at,
                        bytes: 0,
                    });
                }
                ForegroundEvent::View(view) => {
                    let own = millis(view.self_duration);
                    self.add(Piece {
                        what: "view",
                        name: Some(view.name),
                        place: None,
                        at: self.ms(view.start),
                        until: self.ms(view.end),
                        // Without what is in it, which has its own.
                        passed: own,
                        own,
                        bytes: 0,
                    });
                }
                _ => {}
            }
        }
    }

    /// There may be thousands of letters and tasks that take next to nothing each.
    fn add(&mut self, piece: Piece) {
        let is_small = piece.passed < SMALL
            && piece.bytes == 0
            && (piece.what == "task" || is_letters(piece.what));
        if !is_small {
            return self.pieces.push(piece);
        }
        let before = self.small.get(piece.what).copied();
        if let Some(before) = before.map(|ix| &mut self.pieces[ix])
            && piece.at - before.until < 2.
        {
            before.until = piece.until;
            before.passed += piece.passed;
            before.own += piece.own;
            before.place = None;
            return;
        }
        self.small.insert(piece.what, self.pieces.len());
        self.pieces.push(piece);
    }
}

fn is_letters(what: &str) -> bool {
    matches!(
        what,
        "letters laid out"
            | "letters measured"
            | "letters cut"
            | "icons cut"
            | "pages made"
            | "put on pages"
    )
}

fn input_name(kind: &'static str) -> &'static str {
    match kind {
        "mouse_down" => "누르기",
        "mouse_up" => "떼기",
        "mouse_move" => "마우스 움직이기",
        "scroll" => "휠",
        "key_down" => "키 누르기",
        "key_up" => "키 떼기",
        "modifiers_changed" => "Shift, Ctrl, Alt",
        "touch" => "터치",
        "file_drop" => "파일 끌어다 놓기",
        kind => kind,
    }
}

/// The longest of some things, and what it was.
#[derive(Clone, Default)]
struct Longest {
    took: f64,
    what: String,
}

impl Longest {
    fn hear(&mut self, took: f64, what: impl FnOnce() -> String) {
        if took > self.took {
            *self = Self { took, what: what() };
        }
    }

    fn tell(&self) -> String {
        match self.took {
            1.0.. => format!("{} {}", self.what, short_ms(self.took)),
            _ => "-".to_owned(),
        }
    }
}

/// What is known about one picture of the window.
#[derive(Default)]
struct Sum {
    screen: &'static str,
    now: Now,
    is_behind: bool,
    is_back: bool,
    /// From the moment something had changed, or the one before was there, until it was there.
    came: f64,
    /// Since the one before, while something moves.
    gap: Option<f64>,
    /// From its beginning until it was there, and how long the window's thread has worked on it.
    busy: f64,
    own: f64,
    handed: f64,
    presented: f64,
    card: Option<f64>,
    /// New ones on the graphics card: how many, how many bytes, how long it took.
    pictures: (usize, usize, f64),
    letters: f64,
    /// How far the page was scrolled in it.
    way: f64,
    longest: Longest,
    /// What the window's thread did when it should have begun with it, and what a screen shows that was made meanwhile.
    before: Longest,
    made: Longest,
}

/// What a press has brought.
struct Press {
    at: f64,
    /// So long it has waited for the window's thread before.
    waited: f64,
    screen: &'static str,
    is_first: bool,
    /// Until the first picture of the new page, and until nothing more came.
    first: f64,
    whole: f64,
    /// There may have been more to come.
    is_cut: bool,
    pieces: usize,
    pushes: usize,
    slowest: f64,
    gap: f64,
    longest: Longest,
}

/// Two numbers that say how some of them are: the one in the middle and the largest.
fn middle_and_most(of: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    let mut of: Vec<f64> = of.into_iter().collect();
    of.sort_by(f64::total_cmp);
    Some((*of.get(of.len() / 2)?, *of.last()?))
}

fn over(of: &[f64], most: f64) -> usize {
    of.iter().filter(|took| **took > most).count()
}

/// Tenths only where they say something.
fn short_ms(ms: f64) -> String {
    match ms {
        99.95.. => format!("{ms:.0}"),
        _ => format!("{ms:.1}"),
    }
}

fn if_any(ms: f64) -> String {
    match ms {
        0. => "-".to_owned(),
        _ => short_ms(ms),
    }
}

fn both(of: Option<(f64, f64)>) -> String {
    of.map_or("-".to_owned(), |(middle, most)| {
        format!("{} / {}", short_ms(middle), short_ms(most))
    })
}

fn count(number: usize) -> String {
    grouped(number as u64)
}

impl Clock {
    /// The picture that was being made at this moment, or was there.
    fn frame_at(&self, at: f64) -> Option<usize> {
        self.frames
            .partition_point(|frame| frame.begun <= at)
            .checked_sub(1)
    }

    /// The last thing somebody has pressed by then.
    fn pressed_by(&self, at: f64) -> Option<f64> {
        let inputs = &self.inputs[..self.inputs.partition_point(|(input, _)| *input <= at)];
        let presses = ["mouse_down", "mouse_up", "key_down"];
        let press = inputs.iter().rfind(|(_, what)| presses.contains(what))?;
        Some(press.0).filter(|press| at - press < LEADS)
    }

    /// Finds out what has only changed because the mouse went over it, or away from it again.
    fn find_hovers(&mut self) {
        let mut differs = mem::take(&mut self.differs);
        let mut words = HashSet::new();
        for one in &mut differs {
            let frame = self.frame_at(one.at).map(|ix| &self.frames[ix]);
            let wanted = frame.and_then(|frame| frame.wanted);
            one.is_hover = wanted.is_some_and(|wanted| {
                let by = self.hovers.partition_point(|(at, _)| *at <= wanted);
                by > 0 && self.hovers[by - 1].1 >= wanted
            });
            if one.is_hover {
                words.extend(one.words.iter().cloned());
            }
        }
        for one in &mut differs {
            let is_known = !one.words.is_empty() && one.words.iter().all(|it| words.contains(it));
            one.is_hover |= is_known && !one.pushes;
        }
        self.differs = differs;
    }

    fn sums(&self, pages: &[(f64, &Page)], fronts: &[(f64, bool)]) -> Vec<Sum> {
        let (mut first, mut looked) = (0, 0);
        let mut before = f64::NEG_INFINITY;
        let mut sums = Vec::with_capacity(self.frames.len());
        for frame in &self.frames {
            let turns = &fronts[..fronts.partition_point(|(at, _)| *at <= frame.begun)];
            let is_behind = turns.last().is_some_and(|(_, is_in_front)| !is_in_front);
            let back = turns.last().map_or(f64::NEG_INFINITY, |(at, _)| *at);
            // Nobody waits for what comes while the window is behind another one.
            let wanted = frame.wanted.unwrap_or(frame.begun).max(back);
            let since = wanted.max(before).min(frame.begun);
            let page = pages.partition_point(|(at, _)| *at <= frame.begun);
            while looked + 1 < self.now.len() && self.now[looked].at < frame.begun {
                looked += 1;
            }
            let mut sum = Sum {
                // The first picture is drawn before anybody has said where it is.
                screen: pages[..page.max(1).min(pages.len())]
                    .last()
                    .map_or("그 밖", |(_, page)| page.screen),
                now: self.now.get(looked).copied().unwrap_or_default(),
                is_behind,
                // The first time it has only just been opened.
                is_back: !is_behind && turns.len() > 1 && frame.begun - back < BACK,
                came: frame.shown - since,
                gap: (!is_behind && before > back && (frame.moves || wanted <= before))
                    .then_some(frame.shown - before),
                busy: frame.shown - frame.begun,
                ..Sum::default()
            };
            // A piece may have begun long before it: a task that has asked for it.
            while self
                .pieces
                .get(first)
                .is_some_and(|piece| piece.at < since - 500.)
            {
                first += 1;
            }
            let pieces = self.pieces[first..].iter();
            for piece in pieces.take_while(|piece| piece.at <= frame.shown) {
                sum.hear(piece, frame, since);
            }
            before = frame.shown;
            sums.push(sum);
        }
        for differs in &self.differs {
            if let Some(ix) = self.frame_at(differs.at) {
                sums[ix].way = differs.scrolled;
            }
        }
        sums
    }

    fn presses(&self, pages: &[(f64, &Page)], sums: &[Sum]) -> Vec<Press> {
        let mut presses = Vec::new();
        for (from, page) in pages {
            // What comes by itself, as the first page does, nobody waits for.
            let Some(at) = self.pressed_by(*from) else {
                continue;
            };
            let next = self.inputs.iter().find(|(input, what)| {
                *input > *from && matches!(*what, "mouse_down" | "key_down" | "scroll" | "touch")
            });
            let next = next.map_or(f64::INFINITY, |(at, _)| *at);
            let until = next.min(at + BROUGHT);
            let Some(first) = self.frames.iter().position(|frame| frame.begun >= *from) else {
                continue;
            };
            let first = first..self.frame_at(until).map_or(0, |last| last + 1);
            if first.is_empty() {
                continue;
            }
            let differs = self.differs.iter().filter(|one| !one.is_hover);
            let differs = differs.filter(|one| (*from..until).contains(&one.at));
            let last = differs.clone().next_back();
            let whole = last.and_then(|one| self.frame_at(one.at));
            let whole = whole.unwrap_or(first.start).max(first.start);
            let mut longest = Longest::default();
            let slow = first.start..=whole;
            for sum in &sums[slow.clone()] {
                longest.hear(sum.longest.took, || sum.longest.what.clone());
                longest.hear(sum.before.took, || sum.before.what.clone());
            }
            let gaps = sums[slow.clone()].iter().filter_map(|sum| sum.gap);
            let waited = self.waits.iter().rfind(|(heard, _)| *heard <= at);
            let waited = waited.filter(|(heard, _)| at - heard < 5.);
            let waited = waited.map_or(0., |(_, waited)| *waited);
            presses.push(Press {
                at,
                waited,
                screen: page.screen,
                is_first: page.times <= 1,
                first: self.frames[first.start].shown - at + waited,
                whole: self.frames[whole].shown - at + waited,
                is_cut: until < at + BROUGHT && until - self.frames[whole].shown < RESTS,
                pieces: differs.clone().count().max(1),
                // What is on both pages may stand elsewhere on the new one.
                pushes: differs.skip(1).filter(|one| one.pushes).count(),
                slowest: sums[slow].iter().map(|sum| sum.busy).fold(0., f64::max),
                gap: gaps.fold(0., f64::max),
                longest,
            });
        }
        presses
    }

    fn tell(&mut self) -> String {
        self.pieces.sort_by(|a, b| a.at.total_cmp(&b.at));
        self.find_hovers();
        let mut told = mem::take(&mut *lock(&TOLD));
        // One that was seen late was there with the press.
        for page in told.pages.iter_mut().filter(|page| page.is_late) {
            let at = self.ms(page.at);
            if let Some(press) = self.pressed_by(at).filter(|press| at - press < 300.) {
                page.at = self.began + Duration::from_secs_f64(press / 1e3);
            }
        }
        let pages: Vec<_> = told
            .pages
            .iter()
            .map(|page| (self.ms(page.at), page))
            .collect();
        let fronts = told.fronts.iter();
        let fronts: Vec<_> = fronts.map(|(at, is)| (self.ms(*at), *is)).collect();
        let sums = self.sums(&pages, &fronts);
        let presses = self.presses(&pages, &sums);
        let mut text = String::from(
            "moru 화면 시간 기록\n\
             모드팩 이름, 폴더 위치, 계정, 열쇠는 들어 있지 않아요.\n\
             시간은 모두 ms예요. 1초가 1000ms예요. 「가운데」는 작은 것부터 세웠을 때 한가운데 있는 값이에요.\n\
             「한 장」은 창이 새로 그린 그림 하나예요. 바뀌는 것이 없으면 새로 그리지 않아요.\n\n",
        );
        self.tell_computer(&mut text, &told, &sums);
        tell_presses(&mut text, &presses);
        self.tell_screens(&mut text, &sums);
        self.tell_wheel(&mut text, &sums);
        self.tell_frames(&mut text, &sums);
        text
    }

    fn tell_computer(&self, text: &mut String, told: &Told, sums: &[Sum]) {
        let end = self.frames.last().map_or(0., |frame| frame.shown);
        let mut line = |line: String| {
            text.push_str(&line);
            text.push('\n');
        };
        line(format!("moru {}", moru_engine::this_moru()));
        let behind = sums.iter().filter(|sum| sum.is_behind).count();
        let behind = match behind {
            0 => String::new(),
            behind => format!(
                ", 그 가운데 다른 창 뒤에 있을 때 {}장(표에서 뺐어요)",
                count(behind)
            ),
        };
        line(format!(
            "켜 둔 시간 {:.0}초, 새로 그린 것 {}장{behind}",
            end / 1e3,
            count(sums.len())
        ));
        if self.lost > 0 {
            line(format!("놓친 기록 {}개", count(self.lost as usize)));
        }
        line(computer::about());
        let or = |of: &Option<String>| of.clone().unwrap_or("모름".to_owned());
        line(format!("그래픽: {}", or(&told.card)));
        line(format!("모니터: {}", or(&told.display)));
        for (ix, (at, room)) in told.rooms.iter().enumerate() {
            let next = told.rooms.get(ix + 1);
            // While somebody drags its edge it is of another size every time.
            if next.is_none_or(|(next, _)| *next - *at >= Duration::from_secs(1)) {
                line(format!("창: {:.0}초부터 {room}", self.ms(*at) / 1e3));
            }
        }
    }

    fn tell_screens(&self, text: &mut String, sums: &[Sum]) {
        let mut screens = BTreeMap::<&str, Vec<&Sum>>::new();
        for sum in sums.iter().filter(|sum| !sum.is_behind) {
            screens.entry(sum.screen).or_default().push(sum);
        }
        text.push_str(
            "\n3. 화면마다, 한 장을 그리는 데 걸린 시간\n\
             걸림: 그리기 시작해서 화면에 내보낼 때까지. 일함: 그동안 창을 맡은 스레드가 프로세서를 쓴 시간(걸림보다 훨씬 짧으면 무언가를 기다린 거예요).\n\
             화면 | 장 | 걸림 가운데 / 가장 긴 것 | 7 넘음 | 16 넘음 | 33 넘음 | 100 넘음 | 가장 긴 장에서 가장 오래 걸린 일 | 일함 가운데 / 가장 긴 것 | 그래픽 카드 가운데 / 가장 긴 것\n",
        );
        for (screen, all) in &screens {
            let busy: Vec<f64> = all.iter().map(|sum| sum.busy).collect();
            let longest = all.iter().max_by(|a, b| a.busy.total_cmp(&b.busy));
            let _ = writeln!(
                text,
                "{screen} | {} | {} | {} | {} | {} | {} | {} | {} | {}",
                count(all.len()),
                both(middle_and_most(busy.iter().copied())),
                over(&busy, 7.),
                over(&busy, 16.),
                over(&busy, 33.),
                over(&busy, 100.),
                longest.map_or("-".to_owned(), |sum| sum.longest.tell()),
                both(middle_and_most(all.iter().map(|sum| sum.own))),
                both(middle_and_most(all.iter().filter_map(|sum| sum.card))),
            );
        }
        text.push_str(
            "\n4. 화면마다, 바뀐 것이 보일 때까지\n\
             기다림: 그릴 것이 생긴 때(그때 앞 장을 그리고 있었으면 앞 장이 나온 때)부터 화면에 내보낼 때까지. 모니터의 다음 박자를 기다린 시간도 들어 있어요.\n\
             화면 | 장 | 기다림 가운데 / 가장 긴 것 | 7 넘음 | 16 넘음 | 33 넘음 | 100 넘음\n",
        );
        for (screen, all) in &screens {
            let came: Vec<f64> = all.iter().map(|sum| sum.came).collect();
            tell_waits(text, screen, &came);
        }
        let beat = self.frames.iter().rev().find_map(|frame| frame.beat);
        let beat = beat.map_or("모름".to_owned(), |beat| format!("{beat:.1}"));
        let _ = write!(
            text,
            "\n5. 화면마다, 무언가 움직이는 동안 앞 장과의 사이\n\
             모니터의 한 박자: {beat}. 이보다 길면 그만큼 끊겨 보여요.\n\
             화면 | 장 | 사이 가운데 / 가장 긴 것 | 7 넘음 | 16 넘음 | 33 넘음 | 100 넘음\n",
        );
        for (screen, all) in &screens {
            let gaps: Vec<f64> = all.iter().filter_map(|sum| sum.gap).collect();
            if !gaps.is_empty() {
                tell_waits(text, screen, &gaps);
            }
        }
    }

    fn tell_wheel(&self, text: &mut String, sums: &[Sum]) {
        #[derive(Default)]
        struct Rolls {
            clicks: usize,
            ways: Vec<f64>,
            gaps: Vec<f64>,
        }
        let clicks = self.inputs.iter().filter(|(_, what)| *what == "scroll");
        let clicks: Vec<f64> = clicks.map(|(at, _)| *at).collect();
        let mut screens = BTreeMap::<&str, Rolls>::new();
        for click in &clicks {
            if let Some(ix) = self.frame_at(*click) {
                screens.entry(sums[ix].screen).or_default().clicks += 1;
            }
        }
        let mut last = f64::NEG_INFINITY;
        for (sum, frame) in sums.iter().zip(&self.frames) {
            let click = clicks[..clicks.partition_point(|at| *at <= frame.begun)].last();
            if sum.way == 0. || click.is_none_or(|click| frame.begun - click > GLIDES) {
                continue;
            }
            let rolls = screens.entry(sum.screen).or_default();
            rolls.ways.push(sum.way);
            // After a longer rest it is another time.
            let gap = frame.shown - last;
            rolls.gaps.extend((gap < 100.).then_some(gap));
            last = frame.shown;
        }
        text.push_str("\n6. 휠을 굴릴 때\n픽셀은 배율이 1일 때의 크기예요.\n화면 | 굴린 칸 | 페이지가 움직인 장 | 한 장에 움직인 픽셀 가운데 / 가장 큰 것 | 장 사이 가운데 / 가장 긴 것\n");
        if screens.is_empty() {
            text.push_str("굴리지 않았어요\n");
        }
        for (screen, rolls) in screens {
            let _ = writeln!(
                text,
                "{screen} | {} | {} | {} | {}",
                rolls.clicks,
                rolls.ways.len(),
                both(middle_and_most(rolls.ways)),
                both(middle_and_most(rolls.gaps)),
            );
        }
    }

    fn tell_frames(&self, text: &mut String, sums: &[Sum]) {
        const COLUMNS: &str = "때 | 화면 | 기다림 | 사이 | 걸림 | 일함 | 그리기 | 넘기기 | 내보내기 | 카드 | 굴림 | 그때\n";
        text.push_str(
            "\n7. 가장 오래 기다린 40장\n\
             때: 켠 뒤로 몇 초. 기다림, 사이, 걸림, 일함: 위와 같아요. 걸림은 그리기(창이 그림을 만듦), 넘기기(그래픽 카드에 일을 넘김), 내보내기로 나뉘어요.\n\
             카드: 그래픽 카드가 그 장을 그린 시간. 굴림: 그 장에서 페이지가 움직인 픽셀.\n\
             그때: 그 장에서 가장 오래 걸린 일, 새로 올린 그림과 글자, 앞을 막은 일(앞에)과 그때 새로 만든 화면 값, 일하던 프로세서 수(cpu 모루/전체), 디스크(읽기, 쓰기), 받는 것의 수, 그 밖에 하던 일.\n",
        );
        text.push_str(COLUMNS);
        let mut order: Vec<usize> = (0..sums.len()).filter(|ix| !sums[*ix].is_behind).collect();
        let worst = |ix: usize| sums[ix].came.max(sums[ix].gap.unwrap_or_default());
        order.sort_by(|a, b| worst(*b).total_cmp(&worst(*a)));
        for ix in order.into_iter().take(40) {
            tell_frame(text, &self.frames[ix], &sums[ix]);
        }

        text.push_str(
            "\n8. 창이 그림 말고 오래 한 일 (4 넘게)\n때 | 걸림 | 일함 | 코드에서의 자리\n",
        );
        let long = self.pieces.iter();
        let long = long.filter(|piece| matches!(piece.what, "task" | "input"));
        let mut long: Vec<&Piece> = long.filter(|piece| piece.passed > 4.).collect();
        long.sort_by(|a, b| b.passed.total_cmp(&a.passed));
        if long.is_empty() {
            text.push_str("없음\n");
        }
        for piece in long.into_iter().take(60) {
            let mut made = Longest::default();
            let inside = self.pieces.iter().filter(|one| one.what == "made");
            for one in inside.filter(|one| one.at >= piece.at && one.at <= piece.until) {
                made.hear(one.passed, || one.label());
            }
            let _ = writeln!(
                text,
                "{:.3} | {} | {} | {}{}",
                piece.at / 1e3,
                short_ms(piece.passed),
                short_ms(piece.own),
                piece.label(),
                match made.took {
                    1.0.. => format!(", 화면 값 {}", made.tell()),
                    _ => String::new(),
                }
            );
        }

        text.push_str("\n9. 누르거나 굴린 때 (켠 뒤로 몇 초)\n");
        let mut last = ("", f64::NEG_INFINITY);
        for (at, what) in self.inputs.iter().copied() {
            if what != last.0 || at - last.1 > 200. {
                let _ = write!(text, "{:.3} {}, ", at / 1e3, input_name(what));
            }
            last = (what, at);
        }

        text.push_str("\n\n10. 한 장씩, 그린 차례대로");
        let is_told = |ix: usize| {
            let beat = self.frames[ix].beat.unwrap_or(1e3 / 60.);
            sums.len() <= MOST || worst(ix) > beat * 1.5
        };
        if sums.len() > MOST {
            text.push_str(" (장이 많아서 모니터의 박자를 놓친 것만)");
        }
        text.push('\n');
        text.push_str(COLUMNS);
        for ix in (0..sums.len()).filter(|ix| is_told(*ix)).take(MOST) {
            tell_frame(text, &self.frames[ix], &sums[ix]);
        }
    }
}

impl Sum {
    fn hear(&mut self, piece: &Piece, frame: &Frame, since: f64) {
        match piece.what {
            // The one that has this picture in it.
            "draw" => {
                if piece.at <= frame.begun && piece.until >= frame.drawn {
                    self.own += piece.own;
                }
            }
            "task" | "input" => {
                if piece.at < frame.begun && piece.until > since && piece.until <= frame.begun {
                    self.before.hear(piece.passed, || piece.label());
                }
            }
            "made" => {
                if piece.at < frame.begun && piece.until > since {
                    self.made.hear(piece.passed, || piece.label());
                }
            }
            _ if piece.at < frame.begun => {}
            "the card" => self.card = Some(piece.passed),
            "handed over" => {
                self.own += piece.own;
                self.handed += piece.passed;
                self.longest.hear(piece.passed, || piece.label());
            }
            "presented" => {
                self.own += piece.own;
                self.presented += piece.passed;
                self.longest.hear(piece.passed, || piece.label());
            }
            "put on pages" if piece.bytes > 0 => {
                let (count, bytes, took) = &mut self.pictures;
                *count += 1;
                *bytes += piece.bytes;
                *took += piece.passed;
                let size = piece.bytes / 1024;
                self.longest
                    .hear(piece.passed, || format!("그림 {size}KB 올리기"));
            }
            "view" => self.longest.hear(piece.passed, || piece.label()),
            what if is_letters(what) => {
                self.letters += piece.passed;
                self.longest.hear(piece.passed, || piece.label());
            }
            _ => {}
        }
    }
}

fn tell_waits(text: &mut String, screen: &str, of: &[f64]) {
    let _ = writeln!(
        text,
        "{screen} | {} | {} | {} | {} | {} | {}",
        count(of.len()),
        both(middle_and_most(of.iter().copied())),
        over(of, 7.),
        over(of, 16.),
        over(of, 33.),
        over(of, 100.),
    );
}

fn tell_presses(text: &mut String, presses: &[Press]) {
    text.push_str(
        "\n1. 화면마다, 눌러서 바뀐 뒤\n\
         첫 장: 누른 뒤 새 화면이 처음 나올 때까지. 다 나옴: 누른 뒤 글자나 그림이 마지막으로 바뀔 때까지.\n\
         나온 횟수: 몇 번에 나눠 나왔는지. 1이면 한 번에 나온 거예요. 마우스를 올려서 바뀐 것은 빼요. 밀린 횟수: 새 화면이 나온 다음에 보이던 것이 다른 자리로 간 횟수.\n\
         화면 | 처음 / 다시 | 번 | 첫 장 가운데 / 가장 긴 것 | 다 나옴 가운데 / 가장 긴 것 | 나온 횟수 가운데 / 가장 많은 것 | 밀린 횟수 가운데 / 가장 많은 것\n",
    );
    if presses.is_empty() {
        text.push_str("누른 것이 없어요\n");
    }
    let time = |press: &Press| if press.is_first { "처음" } else { "다시" };
    let mut screens = BTreeMap::<(&str, bool), Vec<&Press>>::new();
    for press in presses {
        let screen = screens.entry((press.screen, !press.is_first)).or_default();
        screen.push(press);
    }
    let times = |of: Option<(f64, f64)>| {
        let (middle, most) = of.unwrap_or_default();
        format!("{middle:.0} / {most:.0}")
    };
    for ((screen, _), all) in &screens {
        let of = |what: fn(&Press) -> f64| middle_and_most(all.iter().map(|press| what(press)));
        let _ = writeln!(
            text,
            "{screen} | {} | {} | {} | {} | {} | {}",
            time(all[0]),
            all.len(),
            both(of(|press| press.first)),
            both(of(|press| press.whole)),
            times(of(|press| press.pieces as f64)),
            times(of(|press| press.pushes as f64)),
        );
    }
    text.push_str(
        "\n2. 누를 때마다\n\
         때: 켠 뒤로 몇 초. 누른 뒤 3초까지 보고, 그 전에 다른 것을 누르거나 굴리면 거기까지 봐요. +는 더 나올 것이 있었을 수도 있다는 뜻이에요.\n\
         가장 긴 장, 가장 긴 사이: 다 나올 때까지 그린 장 가운데 걸린 시간과 앞 장과의 사이가 가장 긴 것.\n\
         늦게 받음: 창이 다른 일을 하느라 누름을 늦게 받은 시간. 첫 장과 다 나옴에 들어 있고, 16쯤은 틀릴 수 있어요.\n\
         때 | 화면 | 처음 / 다시 | 첫 장 | 다 나옴 | 나온 횟수 | 밀린 횟수 | 가장 긴 장 | 가장 긴 사이 | 늦게 받음 | 가장 오래 걸린 일\n",
    );
    for press in presses {
        let _ = writeln!(
            text,
            "{:.3} | {} | {} | {} | {}{} | {} | {} | {} | {} | {} | {}",
            press.at / 1e3,
            press.screen,
            time(press),
            short_ms(press.first),
            short_ms(press.whole),
            if press.is_cut { "+" } else { "" },
            press.pieces,
            press.pushes,
            short_ms(press.slowest),
            if_any(press.gap),
            if_any(press.waited),
            press.longest.tell(),
        );
    }
}

/// One picture of the window, with everything that is known about it.
fn tell_frame(text: &mut String, frame: &Frame, sum: &Sum) {
    let or = |of: Option<f64>| of.map_or("-".to_owned(), short_ms);
    let _ = write!(
        text,
        "{:.3} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | ",
        frame.begun / 1e3,
        sum.screen,
        short_ms(sum.came),
        or(sum.gap),
        short_ms(sum.busy),
        short_ms(sum.own),
        short_ms(frame.drawn - frame.begun),
        short_ms(sum.handed),
        short_ms(sum.presented),
        or(sum.card),
        match sum.way {
            0. => "-".to_owned(),
            way => format!("{way:.0}"),
        },
    );
    let mut then = Vec::new();
    if sum.longest.took > 1. {
        then.push(sum.longest.tell());
    }
    let (number, bytes, took) = sum.pictures;
    if number > 0 {
        let (size, took) = (bytes / 1024, short_ms(took));
        then.push(format!("그림 {number}장 {size}KB {took}"));
    }
    if sum.letters > 0.5 {
        then.push(format!("글자 {}", short_ms(sum.letters)));
    }
    if sum.before.took > 1. {
        then.push(format!("앞에 {}", sum.before.tell()));
    }
    if sum.made.took > 1. {
        then.push(format!("화면 값 {}", sum.made.tell()));
    }
    let now = &sum.now;
    then.push(now.load.to_string());
    if now.downloads > 0 {
        then.push(format!("받기 {}", now.downloads));
    }
    let also = [
        (now.counts, "모드팩 세는 중"),
        (now.pictures_come, "그림 오는 중"),
        (sum.is_back, "다른 창에서 돌아온 뒤"),
        (sum.is_behind, "다른 창 뒤"),
    ];
    then.extend(
        also.iter()
            .filter(|(is, _)| *is)
            .map(|(_, what)| (*what).to_owned()),
    );
    text.push_str(&then.join(", "));
    text.push('\n');
}
