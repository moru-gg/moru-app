//! Coming onto a computer that has moru 2.
//!
//! The installer first has the new program try itself ([`tried`]) and only then puts it in the other one's place. That one
//! stays beside it until a window of this one stands ([`settle`]); if that never happens, it comes back ([`step_back`]).

use std::{
    fs, io,
    path::{Path, PathBuf},
    process, thread,
    time::Duration,
};

use gpui::{
    App, AppContext as _, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, px, size,
};
use moru_frame::{Art, Language};
use moru_ui::{Assets, Colors, Tone, text};

/// As long as the slowest computer takes, with a virus scanner that sees the program for the first time.
const PATIENCE: Duration = Duration::from_secs(80);

/// Where the installer keeps the program that was here.
const BEFORE: &str = "before";
/// In there, once this one has been started.
const BEGUN: &str = "begun";
const FELL: &str = "moru2.fell.exe";
/// What else moru 2 and an installer that was cut short leave beside the program.
const LEFT: [&str; 4] = ["next", "golden", "tutorial", FELL];

/// Why the program doesn't run here. Nobody sees what it says to an installer, so that one writes the number into the log.
/// Windows' own is 1 when a program can't even be started.
#[derive(Clone, Copy)]
enum Falls {
    /// What moru 2 has written can't be read.
    Data = 2,
    /// Nothing can be drawn.
    Window = 3,
    /// No window came in time.
    Late = 4,
    /// It closed by itself.
    Closed = 5,
}

/// Ends with 0 when what moru 2 has written can be read and a window can be drawn, and says what is in this program. Nothing
/// is changed for that.
pub fn tried() -> ! {
    thread::spawn(|| {
        thread::sleep(PATIENCE);
        give_up(Falls::Late, "no window came");
    });
    if let Err(why) = moru_engine::can_read_what_is_here() {
        give_up(Falls::Data, &why);
    }
    gpui_platform::application()
        .with_assets(Assets(Art::new()))
        .run(|cx: &mut App| {
            if let Err(error) = moru_frame::init(Tone::Dark, Language::Korean, cx) {
                give_up(Falls::Window, &error.to_string());
            }
            // Windows draws nothing in a hidden window. This one is there, but there is nothing to see of it.
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(120.), px(40.)), cx)),
                window_background: WindowBackgroundAppearance::Transparent,
                kind: WindowKind::PopUp,
                focus: false,
                ..WindowOptions::default()
            };
            let opening = cx.open_window(options, |_, cx| cx.new(|_| Trial));
            cx.spawn(async move |_| {
                if let Err(error) = opening.await {
                    give_up(Falls::Window, &error.to_string());
                }
            })
            .detach();
        });
    give_up(Falls::Closed, "it closed by itself")
}

fn give_up(falls: Falls, why: &str) -> ! {
    eprintln!("moru {} doesn't run here: {why}", moru_engine::this_moru());
    process::exit(falls as i32)
}

struct Trial;

impl Render for Trial {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        once_seen(window, |_| {
            let mangchi = match moru_engine::mangchi_inside() {
                Some(version) => format!("with Mangchi {version}"),
                None => "without Mangchi".to_owned(),
            };
            let curseforge = match moru_engine::has_curseforge_key() {
                true => ", with a key for CurseForge",
                false => "",
            };
            let moru = moru_engine::this_moru();
            println!("moru {moru} runs here, {mangchi}{curseforge}");
            process::exit(0)
        });
        let ground = div().size_full().bg(cx.colors().bg);
        ground.opacity(0.01).child(text("moru"))
    }
}

/// The folder an installer has put the program in, and the program there. None while it is being made, and for a preview:
/// that one stands beside moru 2 and takes over nothing.
pub fn installed() -> Option<(PathBuf, PathBuf)> {
    if cfg!(feature = "preview") {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?.to_owned();
    let is_app = cfg!(target_os = "macos") && folder.ends_with("Contents/MacOS");
    let is_installed = is_app || folder.join("uninstall.exe").is_file();
    is_installed.then_some((folder, program))
}

/// Puts the version before this one back when this one was started already and never got as far as its window. Whoever calls
/// this is the only one that runs.
pub fn step_back(folder: &Path, program: &Path) -> io::Result<bool> {
    let before = folder.join(BEFORE);
    let old = before.join(program.file_name().unwrap_or_default());
    if !old.is_file() {
        return Ok(false);
    }
    let begun = before.join(BEGUN);
    if !begun.exists() {
        fs::write(begun, "")?;
        return Ok(false);
    }
    // Nobody can write over a program that runs, but it can get another name.
    let fell = folder.join(FELL);
    fs::rename(program, &fell)?;
    if let Err(error) = fs::rename(&old, program) {
        fs::rename(&fell, program)?;
        return Err(error);
    }
    fs::remove_dir_all(before)?;
    Ok(true)
}

/// Once the window's first picture is on the screen. What a frame calls comes before its picture, so it is the second one.
pub fn once_seen(window: &Window, then: impl FnOnce(&mut App) + 'static) {
    window.on_next_frame(|window, _| window.on_next_frame(|_, cx| then(cx)));
}

/// A window stands: moru 2 isn't needed any more.
pub fn settle() {
    thread::spawn(|| {
        let Some((folder, _)) = installed() else {
            return;
        };
        clear(&folder);
        for place in moru_engine::shortcut_folders() {
            rename_shortcut(&place);
        }
        for folder in moru_engine::left_by_its_window() {
            fs::remove_dir_all(folder).ok();
        }
    });
}

fn clear(folder: &Path) {
    for name in LEFT.into_iter().chain([BEFORE]) {
        let path = folder.join(name);
        let gone = match path.is_dir() {
            true => fs::remove_dir_all(&path),
            false => fs::remove_file(&path),
        };
        if let Err(error) = gone
            && error.kind() != io::ErrorKind::NotFound
        {
            log::warn!("{}: {error}", path.display());
        }
    }
}

/// `moru 2` is called `moru` now. Nothing new is made for somebody who has thrown his away, and moru 1, whose shortcut has
/// that name as well, keeps it.
fn rename_shortcut(place: &Path) {
    let (old, new) = (place.join("moru 2.lnk"), place.join("moru.lnk"));
    if !old.is_file() {
        return;
    }
    let done = match fs::read(&new) {
        Err(_) => fs::rename(&old, &new),
        Ok(there) if leads_here(&there) => fs::remove_file(&old),
        Ok(_) => Ok(()),
    };
    if let Err(error) = done {
        log::warn!("{}: {error}", old.display());
    }
}

/// A shortcut has the path of its program in it, in one of two ways of writing.
fn leads_here(shortcut: &[u8]) -> bool {
    let name = b"moru2.exe";
    let wide: Vec<u8> = name.iter().flat_map(|letter| [*letter, 0]).collect();
    let has = |wanted: &[u8]| {
        let mut parts = shortcut.windows(wanted.len());
        parts.any(|part| part.eq_ignore_ascii_case(wanted))
    };
    has(name) || has(&wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn names(folder: &Path) -> Vec<String> {
        let all = fs::read_dir(folder).unwrap().flatten();
        let mut all: Vec<_> = all
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_program_that_never_shows_its_window_gives_way_to_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let program = folder.join("moru2.exe");
        write(program.clone(), "3");
        assert!(!step_back(folder, &program).unwrap());
        write(folder.join("before/moru2.exe"), "2");
        // The first start, which falls, and the second.
        assert!(!step_back(folder, &program).unwrap());
        assert_eq!(fs::read_to_string(&program).unwrap(), "3");
        assert!(step_back(folder, &program).unwrap());
        assert_eq!(fs::read_to_string(&program).unwrap(), "2");
        assert_eq!(names(folder), ["moru2.exe", FELL]);
    }

    #[test]
    fn once_its_window_stands_nothing_of_the_old_one_is_left() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        for name in [
            "moru2.exe",
            "uninstall.exe",
            "before/moru2.exe",
            "next/moru2.exe",
            "golden/scan.json",
            "tutorial/manifest.json",
        ] {
            write(folder.join(name), "");
        }
        clear(folder);
        assert_eq!(names(folder), ["moru2.exe", "uninstall.exe"]);
        assert!(!step_back(folder, &folder.join("moru2.exe")).unwrap());
    }

    #[test]
    fn a_shortcut_is_renamed_and_never_doubled() {
        let wide =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let ours = wide(r"C:\Users\u\AppData\Local\moru 2\Moru2.exe");
        let first = wide(r"C:\Users\u\AppData\Local\Programs\moru\moru.exe");
        for (there, left) in [
            (None, &["moru.lnk"][..]),
            (Some(&ours), &["moru.lnk"]),
            (Some(&first), &["moru 2.lnk", "moru.lnk"]),
        ] {
            let place = tempfile::tempdir().unwrap();
            fs::write(place.path().join("moru 2.lnk"), &ours).unwrap();
            if let Some(there) = there {
                fs::write(place.path().join("moru.lnk"), there).unwrap();
            }
            rename_shortcut(place.path());
            assert_eq!(names(place.path()), left);
        }
        let empty = tempfile::tempdir().unwrap();
        rename_shortcut(empty.path());
        assert!(names(empty.path()).is_empty());
    }
}
