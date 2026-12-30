//! Files and folders a person gives: picked in the window the system has for that, or dropped on ours.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Context, ExternalPaths, Global, InteractiveElement, IntoElement,
    ParentElement, PathPromptOptions, SharedString, Styled, WeakEntity, Window, div, px,
};
use moru_ui::{Colors, Type, text};

use crate::{Place, Shell, Side, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    File,
    Folder,
    /// Only some systems have a window for both, see `App::can_select_mixed_files_and_dirs`.
    Either,
}

const NO_WINDOW: Word = Word(
    "파일이나 폴더를 고르는 창을 열지 못했어요",
    "We couldn’t open the file dialog",
);

impl Pick {
    /// Does something with what a person picks, if they pick anything. Says so when there is no such window.
    pub fn then<Screen: 'static>(
        self,
        shell: &WeakEntity<Shell>,
        cx: &mut Context<Screen>,
        act: impl FnOnce(&mut Screen, PathBuf, &mut Context<Screen>) + 'static,
    ) {
        let picked = cx.prompt_for_paths(self.options(false));
        let first = |paths: Vec<PathBuf>| paths.into_iter().next();
        when_picked(picked, first, shell, cx, act);
    }

    /// The same with as many as a person likes.
    pub fn all_then<Screen: 'static>(
        self,
        shell: &WeakEntity<Shell>,
        cx: &mut Context<Screen>,
        act: impl FnOnce(&mut Screen, Vec<PathBuf>, &mut Context<Screen>) + 'static,
    ) {
        let picked = cx.prompt_for_paths(self.options(true));
        when_picked(picked, Some, shell, cx, act);
    }

    fn options(self, multiple: bool) -> PathPromptOptions {
        PathPromptOptions {
            files: self != Self::Folder,
            directories: self != Self::File,
            multiple,
            prompt: None,
        }
    }
}

/// Asks where a new file is to be put, beginning with this folder and this name.
pub fn save_as<Screen: 'static>(
    folder: &Path,
    name: &str,
    shell: &WeakEntity<Shell>,
    cx: &mut Context<Screen>,
    act: impl FnOnce(&mut Screen, PathBuf, &mut Context<Screen>) + 'static,
) {
    let picked = cx.prompt_for_new_path(folder, Some(name));
    when_picked(picked, Some, shell, cx, act);
}

/// `Ended` is what a window gives that never answers, because the program ends.
fn when_picked<Screen: 'static, Picked: 'static, Taken: 'static, Ended: 'static>(
    picked: impl Future<Output = Result<gpui::Result<Option<Picked>>, Ended>> + 'static,
    take: impl FnOnce(Picked) -> Option<Taken> + 'static,
    shell: &WeakEntity<Shell>,
    cx: &mut Context<Screen>,
    act: impl FnOnce(&mut Screen, Taken, &mut Context<Screen>) + 'static,
) {
    let shell = shell.clone();
    cx.spawn(async move |screen, cx| {
        let Ok(picked) = picked.await else { return };
        match picked {
            Ok(picked) => {
                if let Some(taken) = picked.and_then(take) {
                    screen.update(cx, |screen, cx| act(screen, taken, cx)).ok();
                }
            }
            Err(error) => {
                log::warn!("no window to pick a file or a folder: {error:#}");
                shell
                    .update(cx, |shell, cx| shell.say(NO_WINDOW.say(cx), cx))
                    .ok();
            }
        }
    })
    .detach();
}

/// Lies over a screen as soon as files are dragged there, and says what comes of dropping them.
pub fn drop_area(
    title: SharedString,
    kinds: SharedString,
    take: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let p = cx.colors();
    div()
        .id("drop")
        .absolute()
        .inset_0()
        .invisible()
        .drag_over::<ExternalPaths>(|area, _, _, _| area.visible())
        .on_drop(take)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .bg(p.bg_deep.alpha(0.87))
        .child(
            div()
                .absolute()
                .inset(px(18.))
                .rounded(px(10.))
                .border_2()
                .border_dashed()
                .border_color(p.sage),
        )
        .child(
            text(title)
                .style(Type {
                    tracking: -0.025,
                    ..Type::of(28., 700, 36.)
                })
                .color(p.fg),
        )
        .child(text(kinds).style(Type::of(15., 400, 22.)).color(p.fg_2))
        .into_any_element()
}

/// What was dropped on a screen that has no use for it itself.
#[derive(Default)]
struct Handed(Vec<PathBuf>);

impl Global for Handed {}

impl Shell {
    /// Lets somebody pick what is to be brought in, as if it had been dropped here.
    pub fn pick_to_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let what = match cx.can_select_mixed_files_and_dirs() {
            true => Pick::Either,
            false => Pick::File,
        };
        self.import_picked(what, window, cx);
    }

    /// The same for folders alone.
    pub fn pick_folder_to_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.import_picked(Pick::Folder, window, cx);
    }

    fn import_picked(&mut self, what: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(what.options(true));
        cx.spawn_in(window, async move |shell, cx| {
            let Ok(picked) = picked.await else { return };
            shell
                .update_in(cx, |shell, window, cx| match picked {
                    Ok(Some(paths)) => shell.import(paths, window, cx),
                    Ok(None) => {}
                    Err(error) => {
                        log::warn!("no window to pick files: {error:#}");
                        shell.say(NO_WINDOW.say(cx), cx)
                    }
                })
                .ok();
        })
        .detach();
    }

    /// Whether something on its way has waited for one of these, and takes it. A screen asks before it does anything else with
    /// files that are dropped on it.
    pub fn takes(&self, files: &[PathBuf], cx: &mut App) -> bool {
        self.router().takes(files, cx)
    }

    /// Opens the screen that brings packs in, with these files, unless a download has waited for them. Whoever translates
    /// comes to where the one he gave is translated.
    pub fn import(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.takes(&files, cx) {
            return;
        }
        if let ([file], Side::Translate) = (&files[..], self.side())
            && has_text(file)
        {
            let place = file.to_string_lossy().into_owned();
            return self.go(Place::Translate(place.into()), window, cx);
        }
        cx.set_global(Handed(files));
        self.go(Place::Import, window, cx);
    }
}

/// Whether this can be translated as it is: the file of a pack or of a map, or the folder of a world.
fn has_text(path: &Path) -> bool {
    let name = path.extension().unwrap_or_default();
    let is_file = ["mrpack", "zip", "mcworld"]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known));
    (is_file && path.is_file()) || path.join("level.dat").is_file()
}

/// The files this screen was opened with. Only the first time it is asked.
pub fn handed(cx: &mut App) -> Vec<PathBuf> {
    std::mem::take(&mut cx.default_global::<Handed>().0)
}
