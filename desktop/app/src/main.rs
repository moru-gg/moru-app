// The program has no console of its own on Windows; while it is being made, it does.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alone;
mod arrival;
mod folder;
#[cfg(feature = "frames")]
mod frames;
mod freed;
mod front;
mod log_file;
#[cfg(target_os = "linux")]
mod mapped;
mod place;
mod screens;
mod start;
mod tell;
mod wish;

use gpui::{App, AppContext as _, Entity, Global};
use moru_engine::Ground;
use moru_frame::{Art, Bar, Language, Place};
use moru_ui::{Assets, Tone, on_tone};

use crate::{
    alone::{Alone, Knock},
    front::Front,
    screens::Screens,
    start::Step,
    wish::Wish,
};

/// What the program is called to the system. moru 2 has the same id: a window belongs to the icon that was pinned for that
/// one.
const ID: &str = if cfg!(feature = "preview") {
    "gg.moru.preview"
} else {
    moru_engine::APP_ID
};
/// What its windows are called.
const NAME: &str = if cfg!(feature = "preview") {
    "moru 3 preview"
} else if cfg!(feature = "frames") {
    "moru-clock"
} else {
    "moru"
};

fn main() {
    #[cfg(feature = "proof")]
    if moru_frame::proof::keep() {
        return;
    }
    let arguments = || std::env::args_os().skip(1);
    if arguments()
        .next()
        .is_some_and(|first| first == moru_engine::TRY)
    {
        arrival::tried();
    }
    freed::let_large_go();
    log_file::init();
    if arguments().eq([moru_engine::SIGN_OUT]) {
        std::process::exit(i32::from(!moru_engine::sign_out_all()));
    }
    start::watch();
    // The design's data instead of what is on this computer, for pictures and to try how something feels.
    let is_sample = cfg!(feature = "sample") && std::env::var_os("MORU_SAMPLE").is_some();
    let root = (!is_sample).then(Ground::root);
    #[cfg(feature = "frames")]
    let root = root.map(frames::clock::root);
    let wish = Wish::of(arguments());
    let alone = root.as_deref().map(|root| Alone::at(root, &wish));
    if let Some(None) = alone {
        #[cfg(feature = "frames")]
        tell::another_runs();
        return;
    }
    let alone = alone.flatten();
    if let Some((folder, program)) = arrival::installed() {
        match arrival::step_back(&folder, &program) {
            Ok(true) => {
                log::error!("no window came the last time: the version before this one is back");
                drop(alone);
                let started = std::process::Command::new(program).spawn();
                return started.map_or_else(|error| log::error!("{error}"), drop);
            }
            Ok(false) => {}
            Err(error) => log::error!("{}: {error}", folder.display()),
        }
    }
    let ground = root.map(Ground::at);
    let kept = ground.as_ref().map(|ground| ground.settings().clone());
    start::at(Step::System);
    let art = Art::new();
    #[cfg(feature = "sample")]
    let art = art.with(include_bytes!(concat!(env!("OUT_DIR"), "/art.pack")));
    let program = gpui_platform::application().with_assets(Assets(art));
    // A Mac hands a link to the program that runs, or to the one it has just started for it. And there it goes on when its
    // window is closed, until somebody wants to see it again.
    if let Some(alone) = &alone {
        let (door, see) = (alone.door(), alone.door());
        program.on_open_urls(move |links| links.into_iter().map(Wish::Open).for_each(&door));
        program.on_reopen(move |_| see(Wish::See));
    }
    program.run(move |cx: &mut App| {
        start::at(Step::Fonts);
        cx.set_app_identity(ID, NAME);
        // The design's data is Korean.
        let (mut tone, mut language) = (Tone::Dark, Language::Korean);
        if let Some(kept) = &kept {
            let before = moru_engine::chosen_before();
            language = speaks(kept.now().language.or(before.language));
            if kept.is_new() && shines(before.look, cx) {
                kept.change(|settings| settings.is_light = true);
            }
            if kept.now().is_light {
                tone = Tone::Light;
            }
        }
        moru_frame::init(tone, language, cx).expect("the program's own fonts can be read");
        if let Some(kept) = kept.clone() {
            let keep = move |tone: Tone, _: &mut App| {
                kept.change(|settings| settings.is_light = tone == Tone::Light);
            };
            on_tone(cx, keep).detach();
        }
        start::at(Step::Window);
        let (screens, bar) = match &ground {
            Some(ground) => (Screens::opening(ground.folder(), cx), Bar::default()),
            #[cfg(feature = "sample")]
            None => (Screens::sample(cx), Bar::sample()),
            #[cfg(not(feature = "sample"))]
            None => unreachable!("only the design's data has no folder"),
        };
        let front = cx.new(|cx| Front::new(screens, bar, kept, cx));
        // On a disk that is awake it is open by now, and the window comes with everything in it. Nothing waits for one that
        // isn't.
        let opens_later = match ground.map(Ground::ready) {
            Some(Ok(opened)) => {
                front.update(cx, |front, cx| front.packs_are_here(opened, cx));
                None
            }
            Some(Err(ground)) => Some(ground),
            None => {
                start::has_packs();
                None
            }
        };
        if let Some(mut alone) = alone {
            let front = front.clone();
            cx.spawn(async move |cx| {
                while let Some(knock) = alone.knocked().await {
                    front.update(cx, |front, cx| match knock {
                        Knock::Wish(wish, seen) => front.hear(wish, || seen.tell(), cx),
                        Knock::End => front.end(cx),
                    });
                }
            })
            .detach();
        }
        let place = match wish {
            Wish::See => front.read(cx).way_to(Place::Home),
            // Whoever wants to play a pack isn't asked what he is here for.
            Wish::Play(pack) => {
                front.update(cx, |front, cx| front.play(pack, cx));
                Place::Home
            }
            Wish::Open(link) => front.read(cx).way_to(Place::Open(link.into())),
        };
        cx.set_global(Shown(front.clone()));
        #[cfg(feature = "frames")]
        frames::begin(front.clone(), cx);
        let opens = front.clone();
        let open = move |cx: &mut App| opens.update(cx, |front, cx| front.open(place.clone(), cx));
        #[cfg(feature = "proof")]
        moru_frame::proof::open(cx, open);
        #[cfg(not(feature = "proof"))]
        open(cx);
        if let Some(ground) = opens_later {
            cx.spawn(async move |cx| {
                let opened = ground.open().await;
                front.update(cx, |front, cx| front.packs_are_here(opened, cx));
            })
            .detach();
        }
    });
}

/// The window's keeper is there as long as the program.
struct Shown(#[expect(dead_code)] Entity<Front>);

impl Global for Shown {}

/// Whether moru 2 was light: some had it look like the rest of the system.
fn shines(look: Option<String>, cx: &App) -> bool {
    use gpui::WindowAppearance::{Light, VibrantLight};
    match look.as_deref() {
        Some("system") => matches!(cx.window_appearance(), Light | VibrantLight),
        look => look == Some("light"),
    }
}

/// What was chosen in moru 2, or what the system speaks, as far as the program does.
fn speaks(chosen: Option<String>) -> Language {
    let spoken = chosen.or_else(sys_locale::get_locale);
    if spoken.is_some_and(|spoken| spoken.starts_with("ko")) {
        Language::Korean
    } else {
        Language::English
    }
}
