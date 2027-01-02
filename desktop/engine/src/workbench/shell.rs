//! What the translator wants from a window: that somebody picks a folder, that a page opens. It asks on a thread of its own
//! and waits there; the answer comes from the window's.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

use gpui::{Context, PathPromptOptions, PromptLevel};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use translator::{FolderPurpose, SharedFiles, Shell, Shown, ToolPickKind, WhoPut};
use url::Url;

use super::say;
use crate::{Engine, show_folder, showing::ByMod};

const CLOSED: &str = "The window is closed.";

type Picked = Result<Option<PathBuf>, String>;

pub(super) enum Asked {
    File(mpsc::Sender<Picked>),
    Folder(mpsc::Sender<Picked>),
    NewFile(mpsc::Sender<Picked>),
    /// A question with a yes and a no: its title, and what it is about.
    Whether(String, String, mpsc::Sender<bool>),
    Page(String),
    Show(PathBuf),
    /// Something about a job, for who looks elsewhere.
    Tell(String),
}

pub(super) struct Window {
    asks: UnboundedSender<Asked>,
    by_mod: ByMod,
}

impl Window {
    pub(super) fn new(by_mod: ByMod) -> (Self, UnboundedReceiver<Asked>) {
        let (asks, asked) = unbounded_channel();
        (Self { asks, by_mod }, asked)
    }

    fn ask(&self, asked: Asked) -> Result<(), String> {
        self.asks.send(asked).map_err(|_| CLOSED.to_owned())
    }

    fn pick(&self, ask: impl FnOnce(mpsc::Sender<Picked>) -> Asked) -> Picked {
        let (answer, picked) = mpsc::channel();
        self.ask(ask(answer))?;
        picked.recv().map_err(|_| CLOSED.to_owned())?
    }
}

impl Shell for Window {
    fn pick_folder(&self, _: FolderPurpose, _: &str) -> Picked {
        self.pick(Asked::Folder)
    }

    fn pick_tool_path(&self, kind: ToolPickKind, _: &str) -> Picked {
        match kind {
            ToolPickKind::File | ToolPickKind::Zip => self.pick(Asked::File),
            ToolPickKind::Folder | ToolPickKind::OutputFolder => self.pick(Asked::Folder),
            ToolPickKind::SaveFile => self.pick(Asked::NewFile),
        }
    }

    fn confirm(&self, title: &str, message: &str) -> Result<bool, String> {
        let (answer, said) = mpsc::channel();
        self.ask(Asked::Whether(title.to_owned(), message.to_owned(), answer))?;
        // A question that is gone without an answer was not said yes to.
        Ok(said.recv().unwrap_or(false))
    }

    fn open_browser(&self, url: &Url) -> Result<(), String> {
        self.ask(Asked::Page(url.to_string()))
    }

    fn open_directory(&self, path: &Path) -> Result<(), String> {
        self.ask(Asked::Show(path.to_owned()))
    }

    fn notify(&self, title: &str, body: &str, _: &str) {
        // Nobody hears it only while the program is being closed.
        self.ask(Asked::Tell(format!("{title} · {body}"))).ok();
    }

    fn lay_options(&self, game: &Path) -> Result<(), String> {
        self.by_mod.lay_options(game)
    }

    fn shared_files(&self, game: &Path) -> Option<SharedFiles> {
        self.by_mod.shared_files(game)
    }

    fn who_put(&self, game: &Path) -> WhoPut {
        self.by_mod.who_put(game)
    }

    fn runs(&self, game: &Path) -> Option<(String, String)> {
        self.by_mod.runs(game)
    }

    fn fits(&self, game: &Path, pack: &Path) -> Option<bool> {
        self.by_mod.fits(game, pack)
    }

    fn shown(&self, game: &Path, source: &str, target: &str) -> Option<Vec<Shown>> {
        self.by_mod.shown(game, source, target)
    }

    fn shows(&self, game: &Path) -> bool {
        self.by_mod.shows(game)
    }

    fn show(&self, game: &Path, file: &Path, language: Option<&str>) -> Result<bool, String> {
        self.by_mod.show(game, file, language)
    }

    fn hide(&self, file: &Path) -> Result<(), String> {
        self.by_mod.hide(file)
    }

    fn language_back(&self, game: &Path, before: Option<&str>, after: &str) -> Result<(), String> {
        self.by_mod.language_back(game, before, after)
    }
}

/// `None` when there is no window any more to ask in.
pub(super) fn answer(engine: &mut Engine, asked: Asked, cx: &mut Context<Engine>) -> Option<()> {
    match asked {
        Asked::File(answer) => pick(true, answer, cx),
        Asked::Folder(answer) => pick(false, answer, cx),
        Asked::NewFile(answer) => {
            let folder = std::env::home_dir().unwrap_or_default();
            let picked = cx.prompt_for_new_path(&folder, Some("moru.log"));
            cx.spawn(async move |_, _| {
                // One that never answers goes with the program.
                if let Ok(picked) = picked.await {
                    let picked = picked.map_err(|error| format!("{error:#}"));
                    answer.send(picked).ok();
                }
            })
            .detach();
        }
        Asked::Whether(title, message, answer) => {
            let window = cx.active_window().or_else(|| cx.windows().first().copied());
            let answers = [say::YES.say(cx), say::NO.say(cx)];
            let asked = window?.update(cx, |_, window, cx| {
                let answers = answers.each_ref().map(|words| words.as_ref());
                window.prompt(PromptLevel::Info, &title, Some(&message), &answers, cx)
            });
            let asked = asked.ok()?;
            cx.spawn(async move |_, _| {
                if let Ok(chosen) = asked.await {
                    answer.send(chosen == 0).ok();
                }
            })
            .detach();
        }
        Asked::Page(url) => {
            cx.open_url(&url);
            engine.opened(url)
        }
        Asked::Show(folder) => show_folder(&moru_launcher::plain(&folder), cx),
        Asked::Tell(words) => engine.say(words, cx),
    }
    Some(())
}

/// Has somebody pick one file or one folder, and goes on with it.
pub(super) fn pick_one(
    files: bool,
    cx: &mut Context<Engine>,
    then: impl FnOnce(&mut Engine, PathBuf, &mut Context<Engine>) + 'static,
) {
    let (answer, answered) = mpsc::channel();
    pick(files, answer, cx);
    cx.spawn(async move |engine, cx| {
        let wait = cx
            .background_executor()
            .spawn(async move { answered.recv() });
        let Ok(Ok(Some(picked))) = wait.await else {
            return;
        };
        engine
            .update(cx, |engine, cx| then(engine, picked, cx))
            .ok();
    })
    .detach();
}

fn pick(files: bool, answer: mpsc::Sender<Picked>, cx: &mut Context<Engine>) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files,
        directories: !files,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |_, _| {
        if let Ok(picked) = picked.await {
            let first = |paths: Vec<PathBuf>| paths.into_iter().next();
            let picked = picked.map(|paths| paths.and_then(first));
            answer
                .send(picked.map_err(|error| format!("{error:#}")))
                .ok();
        }
    })
    .detach();
}
