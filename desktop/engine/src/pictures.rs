//! Pictures from the network, kept on the disk for as long as they are looked at now and then.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use gpui::{Context, SharedString};
use moru_launcher::{CancellationToken, Error, Launcher, download::Downloads};
use tokio::sync::oneshot;

use crate::{
    Ask, Changed, Engine,
    ground::{AGENT, threads},
};

/// Many sites answer one computer only so many questions at once.
const AT_ONCE: usize = 8;
/// A picture at an address is hardly ever another one later.
const FRESH: Duration = Duration::from_secs(30 * 24 * 3600);
/// How long one that didn't come is left alone.
const AGAIN: Duration = Duration::from_secs(30);
/// Those that come within so long are shown together: each time everything on the screen is made and drawn anew.
const TOGETHER: Duration = Duration::from_millis(100);
/// Files of longer names are what breaks on Windows.
const LONGEST: usize = 120;

pub(crate) struct Pictures {
    getter: Getter,
    gallery: Gallery,
    /// Some have come that are shown in a moment.
    are_new: bool,
}

/// Gets pictures for who isn't on the window's thread.
#[derive(Clone)]
pub(crate) struct Getter {
    folder: PathBuf,
    downloads: Downloads,
    turns: Arc<Turns>,
}

/// Lets [`AT_ONCE`] come at a time. Whoever came last is next: what somebody has scrolled past can wait.
#[derive(Default)]
struct Turns(Mutex<Line>);

#[derive(Default)]
struct Line {
    taken: usize,
    waiting: Vec<oneshot::Sender<Turn>>,
}

/// Leave to get one, until it is dropped.
struct Turn(Arc<Turns>);

/// Looks up pictures of the network where they are drawn, so that nobody waits for those nobody sees.
#[derive(Clone)]
pub struct Gallery {
    known: Rc<RefCell<HashMap<String, Known>>>,
    folder: PathBuf,
    /// The names of those that were there from the last time, once somebody has looked.
    kept: Arc<OnceLock<HashSet<String>>>,
    ask: Ask,
}

/// How it stands with a picture that somebody has asked for.
enum Known {
    Coming,
    Here(SharedString),
    /// It didn't come. Whoever is drawn sixty times a second doesn't ask again each time.
    Missing(Instant),
}

impl Gallery {
    /// The file with a picture from the network. None as long as it isn't here; [`Changed::Pictures`] says when it is.
    pub fn get(&self, url: &str) -> Option<SharedString> {
        let mut known = self.known.borrow_mut();
        match known.get(url) {
            Some(Known::Here(file)) => return Some(file.clone()),
            Some(Known::Coming) => return None,
            Some(Known::Missing(since)) if since.elapsed() < AGAIN => return None,
            Some(Known::Missing(_)) | None => {}
        }
        let name = name(url);
        if self.kept.get().is_some_and(|kept| kept.contains(&name)) {
            // Nobody has to wait for one of these, not even for a moment.
            let file = self.folder.join(name).to_string_lossy().into_owned();
            let file = SharedString::from(file);
            known.insert(url.to_owned(), Known::Here(file.clone()));
            return Some(file);
        }
        known.insert(url.to_owned(), Known::Coming);
        let url = url.to_owned();
        self.ask.of(move |engine, cx| engine.get_picture(url, cx));
        None
    }

    /// How many there are here: another number means that there is something new to see.
    pub fn count(&self) -> usize {
        let known = self.known.borrow();
        let here = known
            .values()
            .filter(|known| matches!(known, Known::Here(_)));
        here.count()
    }
}

impl Pictures {
    pub fn new(launcher: &Launcher, ask: Ask) -> Self {
        let folder = launcher.root().join("pictures");
        let kept = Arc::new(OnceLock::new());
        let (old, there) = (folder.clone(), kept.clone());
        threads().spawn_blocking(move || {
            let mut fresh = HashSet::new();
            for file in fs::read_dir(old).into_iter().flatten().flatten() {
                let Ok(about) = file.metadata() else { continue };
                let age = about.modified().map(|at| at.elapsed().unwrap_or_default());
                match age {
                    Ok(age) if age > 2 * FRESH => drop(fs::remove_file(file.path())),
                    Ok(age) if age < FRESH && about.len() > 0 => {
                        fresh.extend(file.file_name().into_string());
                    }
                    _ => {}
                }
            }
            there.set(fresh).ok();
        });
        Self {
            getter: Getter {
                folder: folder.clone(),
                downloads: Downloads::new(AGENT).expect("the launcher has made one just like it"),
                turns: Arc::default(),
            },
            gallery: Gallery {
                known: Rc::default(),
                folder,
                kept,
                ask,
            },
            are_new: false,
        }
    }

    /// Those that didn't come are asked for again as soon as they are drawn.
    pub fn forget_missing(&self) {
        let mut known = self.gallery.known.borrow_mut();
        known.retain(|_, known| !matches!(known, Known::Missing(_)));
    }

    pub fn getter(&self) -> Getter {
        self.getter.clone()
    }

    /// See [`Getter::get`].
    pub fn get(&self, url: String) -> impl Future<Output = Result<PathBuf, Error>> + Send + use<> {
        let getter = self.getter();
        async move { getter.get(&url).await }
    }
}

impl Getter {
    /// Has the picture of `url` in a file.
    pub async fn get(&self, url: &str) -> Result<PathBuf, Error> {
        let file = self.folder.join(name(url));
        let _turn = self.turns.turn().await;
        let cancel = CancellationToken::new();
        let get = self.downloads.document(url, &file, FRESH, &cancel);
        get.await?;
        Ok(file)
    }
}

impl Turns {
    async fn turn(self: &Arc<Self>) -> Turn {
        let comes = {
            let mut line = self.line();
            if line.taken < AT_ONCE {
                line.taken += 1;
                return Turn(self.clone());
            }
            let (next, comes) = oneshot::channel();
            line.waiting.push(next);
            comes
        };
        comes.await.expect("nobody who waits is forgotten")
    }

    fn line(&self) -> MutexGuard<'_, Line> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let next = {
            let mut line = self.0.line();
            let next = line.waiting.pop();
            line.taken -= usize::from(next.is_none());
            next
        };
        if let Some(next) = next {
            // One that has given up drops it, and so passes it on.
            drop(next.send(Turn(self.0.clone())));
        }
    }
}

/// What tells an address from others is at its end.
fn name(url: &str) -> String {
    let url = url.split_once("://").map_or(url, |(_, rest)| rest);
    let plain = |letter: char| {
        if letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.') {
            letter
        } else {
            '_'
        }
    };
    let name: String = url.chars().map(plain).collect();
    name[name.len().saturating_sub(LONGEST)..].to_owned()
}

impl Engine {
    /// For a screen that has more pictures than it shows at once.
    pub fn gallery(&self) -> Gallery {
        self.pictures.gallery.clone()
    }

    /// See [`Gallery::get`].
    pub fn picture(&self, url: &str) -> Option<SharedString> {
        self.pictures.gallery.get(url)
    }

    fn get_picture(&mut self, url: String, cx: &mut Context<Self>) {
        // Whoever scrolls asks for hundreds, and nearly all of them only wait for their turn: that takes no thread.
        let get = threads().spawn(self.pictures.get(url.clone()));
        Self::after(get, cx, move |engine, file, cx| {
            let known = match file {
                Ok(file) => {
                    engine.show_pictures(cx);
                    Known::Here(file.to_string_lossy().into_owned().into())
                }
                Err(error) => {
                    log::info!("a picture doesn't come: {error}");
                    Known::Missing(Instant::now())
                }
            };
            let mut all = engine.pictures.gallery.known.borrow_mut();
            all.insert(url, known);
        });
    }

    /// Says in a moment that there are new ones.
    fn show_pictures(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.pictures.are_new, true) {
            return;
        }
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(TOGETHER).await;
            let show = |engine: &mut Self, cx: &mut Context<Self>| {
                engine.pictures.are_new = false;
                cx.emit(Changed::Pictures);
            };
            engine.update(cx, show).ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_from_the_last_time_is_there_at_once() {
        let (ask, _asked) = Ask::new();
        let here = "https://cdn.modrinth.com/data/AANobbMI/icon.png";
        let gallery = Gallery {
            known: Rc::default(),
            folder: "pictures".into(),
            kept: Arc::new(OnceLock::from(HashSet::from([name(here)]))),
            ask,
        };
        let file = PathBuf::from("pictures").join(name(here));
        assert_eq!(gallery.get(here).unwrap(), *file.to_string_lossy());
        assert_eq!(gallery.count(), 1);
        assert_eq!(gallery.get("https://cdn.modrinth.com/data/other.png"), None);
    }

    #[test]
    fn a_picture_has_the_name_of_its_address() {
        assert_eq!(
            name("https://cdn.modrinth.com/data/AANobbMI/icon.png?v=1"),
            "cdn.modrinth.com_data_AANobbMI_icon.png_v_1"
        );
        assert!(name(&format!("https://a/../{}", "한글/".repeat(90))).len() <= LONGEST);
    }
}
