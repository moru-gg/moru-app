//! Pictures from the network, kept on the disk for as long as they are looked at now and then.

use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use gpui::{Context, SharedString};
use moru_launcher::{CancellationToken, Error, Launcher, download::Downloads};
use tokio::sync::Semaphore;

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
/// Files of longer names are what breaks on Windows.
const LONGEST: usize = 120;

pub(crate) struct Pictures {
    getter: Getter,
    gallery: Gallery,
}

/// Gets pictures for who isn't on the window's thread.
#[derive(Clone)]
pub(crate) struct Getter {
    folder: PathBuf,
    downloads: Downloads,
    turns: Arc<Semaphore>,
}

/// Looks up pictures of the network where they are drawn, so that nobody waits for those nobody sees.
#[derive(Clone)]
pub struct Gallery {
    known: Rc<RefCell<HashMap<String, Known>>>,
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
        let old = folder.clone();
        threads().spawn_blocking(move || {
            for file in fs::read_dir(old).into_iter().flatten().flatten() {
                let read = file.metadata().and_then(|file| file.modified());
                let age = read.map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
                if age.is_ok_and(|age| age > 2 * FRESH) {
                    fs::remove_file(file.path()).ok();
                }
            }
        });
        Self {
            getter: Getter {
                folder,
                downloads: Downloads::new(AGENT).expect("the launcher has made one just like it"),
                turns: Arc::new(Semaphore::new(AT_ONCE)),
            },
            gallery: Gallery {
                known: Rc::default(),
                ask,
            },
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
        let _turn = self.turns.acquire().await;
        let cancel = CancellationToken::new();
        let get = self.downloads.document(url, &file, FRESH, &cancel);
        get.await?;
        Ok(file)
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
        let get = self.pictures.get(url.clone());
        self.work(
            async || get.await,
            cx,
            move |engine, file, cx| {
                let mut known = engine.pictures.gallery.known.borrow_mut();
                match file {
                    Ok(file) => {
                        let file = file.to_string_lossy().into_owned();
                        known.insert(url, Known::Here(file.into()));
                        cx.emit(Changed::Pictures);
                    }
                    Err(error) => {
                        log::info!("a picture doesn't come: {error}");
                        known.insert(url, Known::Missing(Instant::now()));
                    }
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_the_name_of_its_address() {
        assert_eq!(
            name("https://cdn.modrinth.com/data/AANobbMI/icon.png?v=1"),
            "cdn.modrinth.com_data_AANobbMI_icon.png_v_1"
        );
        assert!(name(&format!("https://a/../{}", "한글/".repeat(90))).len() <= LONGEST);
    }
}
