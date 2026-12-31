//! Writes down what the window's thread is busy with, and walks through the screens by itself, to find out what makes them stutter. Not in the
//! program people get.
//!
//! What it writes is for whoever has the trouble to send (`clock`). `MORU_WALK` names a file with what is done, a line for each:
//!
//! - `wait <milliseconds>`
//! - `settle <milliseconds>`: until all packs are counted, so long at most
//! - `size <width> <height>`
//! - `press <x> <y>`
//! - `on <words>`: presses on them, as somebody does it, wherever they stand
//! - `wheel <x> <y> <lines> <times>`: turns the wheel once every 16 ms
//! - `clicks <x> <y> <lines> <times> <a second>`: as somebody does it
//! - `still on|off`: 「움직임 줄이기」
//! - `go home|browse|jobs|terms|settings|files|create`, `go pack <number> worlds|mods|translation|settings`, `go versions <number>`, `back`
//! - `drawer open|close`
//! - `site modrinth|curseforge`: which one is looked through where packs are found
//! - `away`: the window is made small; `here`: it is back
//! - `end`: the window is closed, as somebody would do it

mod changes;
pub mod clock;
mod computer;

use std::time::{Duration, Instant};

use gpui::{
    App, AsyncApp, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, ScrollDelta, ScrollEvent, Window, WindowHandle, point, profiler, px, size,
};
use moru_frame::{Place, Section, Shell, Site, Tab};

use crate::front::Front;

pub fn begin(front: Entity<Front>, cx: &mut App) {
    profiler::set_trace_enabled(true);
    gpui::timed::begin();
    changes::watch();
    clock::begin(front.clone(), cx);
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

/// The button is down for as long as somebody takes to press it.
async fn press(at: gpui::Point<gpui::Pixels>, cx: &mut AsyncApp) {
    let modifiers = Modifiers::default();
    let moves = MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers,
    };
    send(cx, vec![PlatformInput::MouseMove(moves)]);
    wait(250., cx).await;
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
    wait(80., cx).await;
    send(cx, vec![PlatformInput::MouseUp(up)]);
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
        ["press", ..] => press(at, cx).await,
        ["on", words @ ..] => match changes::find(&words.join(" ")) {
            Some(at) => press(at, cx).await,
            None => log::warn!("walk: nothing says {words:?}"),
        },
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
        ["clicks", ..] => {
            send(cx, vec![moves]);
            for _ in 0..number(words, 4) as usize {
                let wheel = ScrollEvent {
                    position: at,
                    delta: ScrollDelta::Lines(point(0., number(words, 3))),
                    modifiers,
                    ..ScrollEvent::default()
                };
                send(cx, vec![PlatformInput::Scroll(wheel)]);
                wait(1000. / number(words, 5).max(1.), cx).await;
            }
        }
        ["still", how] => cx.update(|cx| cx.set_reduce_motion(*how == "on")),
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
        ["away"] => with(cx, |_, window, _| window.minimize_window()),
        ["here"] => with(cx, |_, window, _| window.activate_window()),
        ["end"] => {
            wait(300., cx).await;
            with(cx, |_, window, _| window.remove_window());
        }
        other => log::warn!("walk: what is {other:?}?"),
    }
}
