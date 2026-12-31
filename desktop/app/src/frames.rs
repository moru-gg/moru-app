//! Writes down what the window's thread is busy with, and walks through the screens by itself, to find out what makes them stutter. Not in the
//! program people get.
//!
//! `MORU_FRAMES` names the file it writes: a line of JSON for each thing that took half a millisecond or more, in milliseconds since the start.
//! `MORU_WALK` names one with what is done, a line for each:
//!
//! - `mark <name>`: what comes from here on is counted under this name
//! - `wait <milliseconds>`
//! - `settle <milliseconds>`: until all packs are counted, so long at most
//! - `size <width> <height>`
//! - `press <x> <y>`
//! - `wheel <x> <y> <lines> <times>`: turns the wheel once every 16 ms
//! - `go home|browse|jobs|terms|settings|files|create`, `go pack <number> worlds|mods|translation|settings`, `go versions <number>`, `back`
//! - `drawer open|close`
//! - `site modrinth|curseforge`: which one is looked through where packs are found
//! - `end`

use std::{
    fs::File,
    io::Write as _,
    sync::Mutex,
    time::{Duration, Instant},
};

use gpui::{
    App, AsyncApp, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, ScrollEvent, Window, WindowHandle, point,
    profiler::{
        self,
        journal::{ForegroundEvent, ForegroundJournalEntry},
    },
    px, size,
};
use moru_frame::{Place, Section, Shell, Site, Tab};
use serde_json::{Value, json};

use crate::front::Front;

/// What took less isn't written down one by one.
const LEAST: Duration = Duration::from_micros(500);

static MARKS: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

pub fn begin(front: Entity<Front>, cx: &mut App) {
    let Some(file) = std::env::var_os("MORU_FRAMES") else {
        return;
    };
    profiler::set_trace_enabled(true);
    gpui::timed::begin();
    let mut seen = cx.foreground_journal().collector();
    let began = Instant::now();
    MARKS.lock().unwrap().push((began, "start".to_owned()));
    let mut out = File::create(file).expect("MORU_FRAMES can be written");
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(40));
            let mut lines = String::new();
            let ms = |at: Instant| {
                (at.saturating_duration_since(began).as_secs_f64() * 1e5).round() / 1e2
            };
            let long = |span: Duration| (span.as_secs_f64() * 1e5).round() / 1e2;
            let mut write = |line: Value| lines.push_str(&format!("{line}\n"));
            for (at, name) in std::mem::take(&mut *MARKS.lock().unwrap()) {
                write(json!({ "k": "mark", "t": ms(at), "name": name }));
            }
            for (at, made, of, took) in std::mem::take(&mut *moru_engine::MADE.lock().unwrap()) {
                write(json!({ "k": "made", "t": ms(at), "d": long(took), "what": made, "of": of }));
            }
            // What each did by its own time on the processor: a computer that is busy with something else doesn't make it longer.
            let mut small = std::collections::BTreeMap::<&str, (Duration, usize)>::new();
            for one in std::mem::take(&mut *gpui::timed::TIMED.lock().unwrap()) {
                let place = one.place.map(|place| {
                    let file = place.file().replace('\\', "/");
                    let file = file.rsplit('/').take(3).collect::<Vec<_>>();
                    format!(
                        "{}:{}",
                        file.into_iter().rev().collect::<Vec<_>>().join("/"),
                        place.line()
                    )
                });
                if one.what == "draw" || one.took >= LEAST {
                    write(
                        json!({ "k": "own", "what": one.what, "t": ms(one.at), "d": long(one.took), "at": place }),
                    );
                } else {
                    let of = small.entry(one.what).or_default();
                    (of.0, of.1) = (of.0 + one.took, of.1 + 1);
                }
            }
            for (what, (took, count)) in small {
                write(
                    json!({ "k": "owns", "what": what, "t": ms(Instant::now()), "d": long(took), "n": count }),
                );
            }
            let drained = seen.collect_unseen();
            if drained.lost > 0 {
                write(json!({ "k": "lost", "n": drained.lost }));
            }
            for entry in drained.entries {
                let ForegroundJournalEntry::Event(event) = entry else {
                    continue;
                };
                let (t, d) = (ms(event.start_time()), event.duration());
                if d < LEAST
                    && !matches!(
                        event,
                        ForegroundEvent::SmallPolls(_)
                            | ForegroundEvent::Input(_)
                            | ForegroundEvent::Draw(_)
                    )
                {
                    continue;
                }
                let d = long(d);
                write(match event {
                    ForegroundEvent::TaskPoll(task) => {
                        let file = task.location.file().replace('\\', "/");
                        let file = file.rsplit('/').take(3).collect::<Vec<_>>();
                        let file = file.into_iter().rev().collect::<Vec<_>>().join("/");
                        json!({ "k": "task", "t": t, "d": d, "at": format!("{file}:{}", task.location.line()) })
                    }
                    ForegroundEvent::Action(action) => {
                        json!({ "k": "action", "t": t, "d": d, "name": action.name })
                    }
                    ForegroundEvent::Input(input) => {
                        json!({ "k": "input", "t": t, "d": d, "name": input.kind, "changes": input.caused_invalidation })
                    }
                    ForegroundEvent::Draw(draw) => json!({
                        "k": "draw", "t": t, "d": d, "layout": long(draw.phases.request_layout), "prepaint": long(draw.phases.prepaint),
                        "paint": long(draw.phases.paint), "of": draw.invalidations, "dirty": draw.dirty_at.map(ms),
                    }),
                    ForegroundEvent::View(view) => {
                        json!({ "k": "view", "t": t, "d": d, "own": long(view.self_duration), "name": view.name, "phase": format!("{:?}", view.phase) })
                    }
                    ForegroundEvent::Present(_) => json!({ "k": "present", "t": t, "d": d }),
                    ForegroundEvent::SmallPolls(small) => {
                        json!({ "k": "small", "t": t, "d": long(small.summary.total), "n": small.summary.count })
                    }
                });
            }
            out.write_all(lines.as_bytes()).ok();
        }
    });
    let Some(walk) = std::env::var_os("MORU_WALK") else {
        return;
    };
    let walk = std::fs::read_to_string(walk).expect("MORU_WALK can be read");
    cx.spawn(async move |cx| {
        for line in walk
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let words: Vec<&str> = line.split_whitespace().collect();
            step(&words, &front, cx).await;
        }
    })
    .detach();
}

fn number(words: &[&str], ix: usize) -> f32 {
    words
        .get(ix)
        .and_then(|word| word.parse().ok())
        .unwrap_or_default()
}

async fn wait(ms: f32, cx: &AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(ms as u64))
        .await;
}

fn with(cx: &mut AsyncApp, act: impl FnOnce(&mut Shell, &mut Window, &mut gpui::Context<Shell>)) {
    cx.update(|cx| {
        let shell: Option<WindowHandle<Shell>> = cx
            .windows()
            .into_iter()
            .find_map(|window| window.downcast());
        if let Some(shell) = shell {
            shell.update(cx, act).ok();
        }
    });
}

fn send(cx: &mut AsyncApp, events: Vec<PlatformInput>) {
    cx.update(|cx| {
        if let Some(window) = cx.windows().into_iter().next() {
            window
                .update(cx, |_, window, cx| {
                    for event in events {
                        window.dispatch_event(event, cx);
                    }
                })
                .ok();
        }
    });
}

async fn step(words: &[&str], front: &Entity<Front>, cx: &mut AsyncApp) {
    let at = point(px(number(words, 1)), px(number(words, 2)));
    let modifiers = Modifiers::default();
    let moves = PlatformInput::MouseMove(MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers,
    });
    let pack = |cx: &mut AsyncApp, ix: usize| cx.update(|cx| front.read(cx).nth_pack(ix, cx));
    match words {
        ["mark", name @ ..] => {
            // What was still to be drawn belongs to what was before.
            MARKS.lock().unwrap().push((Instant::now(), name.join(" ")));
        }
        ["wait", ms] => wait(ms.parse().unwrap_or(0.), cx).await,
        ["settle", most] => {
            let until = Instant::now() + Duration::from_millis(most.parse().unwrap_or(0));
            while Instant::now() < until && !cx.update(|cx| front.read(cx).is_settled(cx)) {
                wait(100., cx).await;
            }
        }
        ["size", ..] => cx.update(|cx| {
            if let Some(window) = cx.windows().into_iter().next() {
                window
                    .update(cx, |_, window, _| window.resize(size(at.x, at.y)))
                    .ok();
            }
        }),
        ["press", ..] => {
            send(cx, vec![moves]);
            wait(30., cx).await;
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: 1,
            };
            send(cx, vec![PlatformInput::MouseDown(down)]);
            wait(20., cx).await;
            send(cx, vec![PlatformInput::MouseUp(up)]);
        }
        ["wheel", ..] => {
            send(cx, vec![moves]);
            for _ in 0..number(words, 4) as usize {
                let wheel = ScrollEvent {
                    position: at,
                    delta: ScrollDelta::Lines(point(0., number(words, 3))),
                    modifiers,
                    ..ScrollEvent::default()
                };
                send(cx, vec![PlatformInput::Scroll(wheel)]);
                wait(16., cx).await;
            }
        }
        ["go", "pack", ix, tab] => {
            let tab = match *tab {
                "mods" => Tab::Mods,
                "translation" => Tab::Translation,
                "settings" => Tab::Settings,
                _ => Tab::Worlds,
            };
            if let Some(id) = pack(cx, ix.parse().unwrap_or(0)) {
                with(cx, |shell, window, cx| {
                    shell.go(Place::Pack(id.into(), tab), window, cx)
                });
            }
        }
        ["go", "versions", ix] => {
            if let Some(id) = pack(cx, ix.parse().unwrap_or(0)) {
                with(cx, |shell, window, cx| {
                    shell.go(Place::Versions(id.into(), None), window, cx)
                });
            }
        }
        ["go", place] => {
            let place = match *place {
                "browse" => Place::Browse,
                "jobs" => Place::Jobs,
                "terms" => Place::Terms,
                "create" => Place::Create,
                "settings" => Place::Settings(Section::Game),
                "files" => Place::Settings(Section::Files),
                _ => Place::Home,
            };
            with(cx, |shell, window, cx| shell.go(place, window, cx));
        }
        ["site", site] => {
            let site = if *site == "curseforge" {
                Site::CurseForge
            } else {
                Site::Modrinth
            };
            with(cx, |shell, _, cx| {
                if let Ok(browse) = shell.screen().downcast::<moru_browse::Browse>() {
                    browse.update(cx, |browse, cx| browse.look_on(site, cx));
                }
            });
        }
        ["back"] => with(cx, |shell, window, cx| shell.back(window, cx)),
        ["drawer", how] => {
            let open = *how == "open";
            with(cx, |shell, window, cx| {
                shell.show_downloads(open, window, cx)
            });
        }
        ["end"] => {
            wait(300., cx).await;
            std::process::exit(0);
        }
        other => log::warn!("walk: what is {other:?}?"),
    }
}
