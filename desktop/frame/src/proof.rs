//! Keys for trying the program on a computer: it makes itself busy, closes its window, ends and comes back, and says in a
//! corner what that did to it. Not in the program people get.
//!
//! - F1 shows the corner.
//! - F8 makes it busy: every frame takes long, and tasks come faster than they are done. `MORU_BUSY=1` begins so.
//! - F7 takes keys in the order GPUI does, with which Korean loses letters on Windows while it is busy.
//! - F9 closes the window for five seconds; the program goes on.
//! - F6 ends the program and leaves a small one, which starts it again after five seconds.

use std::{
    cell::Cell,
    collections::VecDeque,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Context, Global, IntoElement, KeyBinding, ParentElement, QuitMode,
    Styled, Subscription, Task, TaskExt as _, Window, actions, div, px,
};
use moru_ui::{Colors, Field, FieldEvent, Type, text};

use crate::measure::{self, Memory};

actions!(
    proof,
    [ShowCorner, TurnBusy, TurnOrder, CloseWindow, EndProgram]
);

/// What the main thread does for every frame, and in between for each of [`JOBS`] that never end: about what an engine
/// does that reports from four translations at once.
const FRAME: Duration = Duration::from_millis(18);
const JOB: Duration = Duration::from_millis(3);
const JOBS: usize = 4;

const GONE: Duration = Duration::from_secs(5);
/// Until what the window held has been given back.
const SETTLED: Duration = Duration::from_secs(4);

const KEEP: &str = "--keep";
const AGAIN: &str = "--again";

/// What a proof opens.
type Opens = dyn Fn(&mut App);

#[derive(Default)]
struct Proof {
    shown: bool,
    busy: Rc<Cell<bool>>,
    out_of_order: bool,
    open: Option<Rc<Opens>>,
    frames: VecDeque<Instant>,
    /// What was typed last.
    words: String,
    started: Option<(Duration, Option<Memory>)>,
    reopening: Option<Instant>,
    /// What was left while the window was closed, and how long it took to come back.
    closed: Option<(Option<Memory>, Duration)>,
    held_while_closed: Option<Memory>,
    /// The same for the small program.
    ended: Option<u64>,
    tick: Option<Task<()>>,
    _fields: Option<Subscription>,
}

impl Global for Proof {}

/// Whether this is the small program: it waits, starts the real one and is done.
pub fn keep() -> bool {
    if std::env::args().nth(1).as_deref() != Some(KEEP) {
        return false;
    }
    std::thread::sleep(SETTLED);
    let held = measure::memory().map_or(0, |memory| memory.main);
    std::thread::sleep(GONE - SETTLED);
    again(&[AGAIN, &held.to_string()]);
    true
}

fn again(arguments: &[&str]) {
    let program =
        std::env::current_exe().and_then(|program| Command::new(program).args(arguments).spawn());
    if let Err(error) = program {
        log::error!("the program can't be started again: {error}");
    }
}

pub(crate) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("f1", ShowCorner, None),
        KeyBinding::new("f6", EndProgram, None),
        KeyBinding::new("f7", TurnOrder, None),
        KeyBinding::new("f8", TurnBusy, None),
        KeyBinding::new("f9", CloseWindow, None),
    ]);
    let fields = cx.observe_new::<Field>(|_, _, cx| {
        cx.subscribe(
            &cx.entity(),
            |field: &mut Field, _, event: &FieldEvent, cx| {
                let state = if field.is_composing() {
                    "composing"
                } else {
                    "typed"
                };
                match event {
                    FieldEvent::Changed => log::info!("{state} {:?}", field.words()),
                    FieldEvent::Submitted => log::info!("entered {:?}", field.words()),
                }
                cx.global_mut::<Proof>().words = field.words().to_owned();
            },
        )
        .detach();
    });
    let mut arguments = std::env::args().skip(1);
    let ended = (arguments.next().as_deref() == Some(AGAIN))
        .then(|| arguments.next()?.parse().ok())
        .flatten();
    cx.set_global(Proof {
        shown: ended.is_some(),
        ended,
        _fields: Some(fields),
        ..Proof::default()
    });
    cx.on_action(|_: &ShowCorner, cx| {
        let proof = cx.global_mut::<Proof>();
        proof.shown = !proof.shown;
        cx.refresh_windows();
    });
    cx.on_action(|_: &TurnBusy, cx| turn_busy(cx));
    cx.on_action(|_: &TurnOrder, cx| {
        let proof = cx.global_mut::<Proof>();
        (proof.out_of_order, proof.shown) = (!proof.out_of_order, true);
        moru_ui::take_keys_out_of_order(proof.out_of_order);
        cx.refresh_windows();
    });
    // The window is still busy with the key.
    cx.on_action(|_: &CloseWindow, cx| cx.defer(close));
    cx.on_action(|_: &EndProgram, cx| {
        again(&[KEEP]);
        cx.quit();
    });
    if std::env::var_os("MORU_BUSY").is_some() {
        turn_busy(cx);
    }
}

/// Opens the program's window, and remembers how for when it was closed.
pub fn open(cx: &mut App, open: impl Fn(&mut App) + 'static) {
    let open = Rc::new(open);
    cx.global_mut::<Proof>().open = Some(open.clone());
    cx.set_quit_mode(QuitMode::LastWindowClosed);
    open(cx);
}

fn close(cx: &mut App) {
    cx.set_quit_mode(QuitMode::Explicit);
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
    cx.spawn(async |cx| {
        cx.background_executor().timer(SETTLED).await;
        let held = measure::memory();
        log::info!("without a window: {}", held.unwrap_or_default());
        cx.background_executor().timer(GONE - SETTLED).await;
        cx.update(|cx| {
            let proof = cx.global_mut::<Proof>();
            (proof.held_while_closed, proof.reopening, proof.shown) =
                (held, Some(Instant::now()), true);
            if let Some(open) = proof.open.clone() {
                open(cx);
            }
            cx.set_quit_mode(QuitMode::LastWindowClosed);
        });
    })
    .detach();
}

/// Called when a window has shown its first frame.
pub(crate) fn opened(age: Option<Duration>, memory: Option<Memory>, cx: &mut App) {
    let proof = cx.global_mut::<Proof>();
    match proof.reopening.take() {
        Some(since) => proof.closed = Some((proof.held_while_closed, since.elapsed())),
        None => proof.started = age.map(|age| (age, memory)),
    }
}

fn spin(span: Duration) {
    let began = Instant::now();
    while began.elapsed() < span {
        std::hint::spin_loop();
    }
}

/// Called with every frame of the window.
pub(crate) fn frame(window: &Window, cx: &mut App) {
    let now = Instant::now();
    let proof = cx.global_mut::<Proof>();
    proof.frames.push_back(now);
    while proof
        .frames
        .front()
        .is_some_and(|frame| now - *frame > Duration::from_secs(2))
    {
        proof.frames.pop_front();
    }
    if proof.busy.get() {
        spin(FRAME);
        window.request_animation_frame();
    }
}

fn turn_busy(cx: &mut App) {
    let proof = cx.global_mut::<Proof>();
    proof.shown = true;
    let busy = proof.busy.clone();
    busy.set(!busy.get());
    log::info!("busy {}", busy.get());
    if busy.get() {
        for _ in 0..JOBS {
            let busy = busy.clone();
            cx.spawn(async move |cx| {
                while busy.get() {
                    spin(JOB);
                    cx.background_spawn(async {}).await;
                }
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
        }
    }
    cx.refresh_windows();
}

/// What has been found out so far, in the lower left corner.
pub(crate) fn corner<View: 'static>(
    cx: &mut Context<View>,
) -> Option<impl IntoElement + use<View>> {
    if !cx.global::<Proof>().shown {
        return None;
    }
    let memory = measure::memory().unwrap_or_default();
    let tick = cx.spawn(async |view, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(500))
            .await;
        view.update(cx, |_, cx| cx.notify()).ok();
    });
    let proof = cx.global_mut::<Proof>();
    proof.tick = Some(tick);

    let megabytes = |bytes: u64| (bytes as f64 / f64::from(1 << 20) * 10.).round() / 10.;
    let of = |memory: Memory| match memory.graphics {
        0 => format!("{} MB", megabytes(memory.main)),
        graphics => format!(
            "{} MB · 그래픽 {} MB",
            megabytes(memory.main),
            megabytes(graphics)
        ),
    };
    let seconds = |time: Duration| format!("{:.2}초", time.as_secs_f32());
    let mut lines = Vec::new();
    if let Some((age, first)) = proof.started {
        lines.push(format!(
            "켜지기까지 {} · 그때 메모리 {}",
            seconds(age),
            of(first.unwrap_or_default())
        ));
    }
    lines.push(format!("지금 메모리 {}", of(memory)));
    let longest = proof
        .frames
        .iter()
        .zip(proof.frames.iter().skip(1))
        .map(|(one, next)| *next - *one)
        .max()
        .unwrap_or_default();
    lines.push(match proof.busy.get() {
        true => format!(
            "F8 바쁨 · 1초에 {}장 · 가장 긴 장면 {} ms",
            proof.frames.len() / 2,
            longest.as_millis()
        ),
        false => "F8 바쁘지 않음".into(),
    });
    lines.push(
        if proof.out_of_order {
            "F7 글쇠 차례: GPUI대로"
        } else {
            "F7 글쇠 차례: 지킴"
        }
        .into(),
    );
    if !proof.words.is_empty() {
        let whole = proof.words.matches("안녕").count();
        let rest: String = proof.words.replace("안녕", "").split_whitespace().collect();
        lines.push(match rest.is_empty() {
            true => format!("「안녕」 {whole}번, 다른 글자 없음"),
            false => format!("「안녕」 {whole}번, 다른 글자 「{rest}」"),
        });
    }
    if let Some((held, time)) = proof.closed {
        lines.push(format!(
            "F9 창만 닫았을 때 메모리 {} · 다시 열기 {}",
            of(held.unwrap_or_default()),
            seconds(time)
        ));
    }
    if let (Some(held), Some((age, _))) = (proof.ended, proof.started) {
        lines.push(format!(
            "F6 프로그램을 끝냈을 때 남은 것 {} MB · 다시 켜기 {}",
            megabytes(held),
            seconds(age)
        ));
    }
    let p = cx.colors();
    let lines = lines
        .into_iter()
        .map(|line| text(line).style(Type::NOTE).tabular().color(p.fg_2));
    Some(
        div()
            .absolute()
            .left(px(12.))
            .bottom(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(p.bg_deep)
            .border_1()
            .border_color(p.line_strong)
            .children(lines),
    )
}
