//! Opening the translator beside everything else, and listening to it.

use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::Context;
use moru_frame::is_korean;
use moru_launcher::Launcher;
use moru_translate::job::JOB_FILE;
use moru_web_client::Site;
use serde_json::{Map, Value, json};
use tokio::sync::mpsc::unbounded_channel;
use translator::{ASKS_TO_SHARE, Environment, Settings, WorkspaceState};
use url::Url;

use super::{
    Bench, Told,
    heard::{Heard, Kept},
    shell,
};
use crate::{
    Changed, Engine, Ground,
    ground::{SITE, threads},
    showing::ByMod,
};

/// How far the jobs were when the program was closed, beside what the translator keeps.
const FAR: &str = "progress.json";
const HEARD_AT_ONCE: usize = 256;

/// An address on this computer to translate at instead of with a person's own AI, to try it without anybody's account.
const MODEL: &str = "MORU_MODEL";

/// Whether it is being written how far the jobs are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Keeping {
    #[default]
    Not,
    Once,
    /// And once more after that.
    Again,
}

/// Everything that is known when it opens.
struct Opened {
    bench: Bench,
    state: WorkspaceState,
    far: HashMap<String, Kept>,
}

impl Engine {
    /// Opens what translates. Jobs that were cut short go on from there by themselves.
    pub(crate) fn wake_translator(&mut self, cx: &mut Context<Self>) {
        self.translating.source = "en_us".to_owned();
        let by_mod = ByMod::new(self.launcher.clone());
        let (window, mut asked) = shell::Window::new(by_mod);
        cx.spawn(async move |engine, cx| {
            while let Some(asked) = asked.recv().await {
                let answer = |engine: &mut Self, cx: &mut Context<Self>| {
                    shell::answer(engine, asked, cx);
                };
                if engine.update(cx, answer).is_err() {
                    break;
                }
            }
        })
        .detach();
        let (launcher, is_korean) = (self.launcher.clone(), is_korean(cx));
        let open = async move || open(&launcher, window, is_korean).await;
        self.work(open, cx, |engine, opened, cx| match opened {
            Ok(opened) => engine.begin_translating(opened, cx),
            Err(error) => {
                log::error!("nothing can be translated: {error}");
                engine.translating.trouble = Some(error);
                engine.show_translating(cx);
                cx.emit(Changed::Accounts);
                engine.count_next(cx);
                engine.offer_one(cx);
            }
        });
        cx.subscribe_self(|engine: &mut Self, changed: &Changed, cx| {
            match changed {
                Changed::Packs => {
                    engine.find_folders(cx);
                    engine.look_around(cx);
                }
                // Where a translation is shared stands under whose name, and where one waits whether it is for the network.
                Changed::Accounts | Changed::Network => engine.show_translating(cx),
                _ => {}
            }
        })
        .detach();
    }

    fn begin_translating(&mut self, opened: Opened, cx: &mut Context<Self>) {
        let Opened { bench, state, far } = opened;
        let translating = &mut self.translating;
        let heard = far.iter();
        translating.heard = heard
            .map(|(id, kept)| (id.clone(), Heard::from_before(*kept)))
            .collect();
        translating.kept = far;
        translating.site = state.web_origin;
        translating.account = state.account;
        translating.settings = state.settings;
        translating.jobs = state.jobs;
        translating.bench = Some(bench.clone());
        let mut jobs = translating.jobs.iter();
        let is_cut_off = jobs.any(|job| job.now.waits_for_network());
        if translating.jobs.iter().any(super::working::is_lasting) {
            self.show_lasting(cx);
        }
        if is_cut_off {
            self.miss_network(cx);
        }
        self.hear_jobs(bench, cx);
        self.settle_all(cx);
        self.find_ais(cx);
        self.show_translating(cx);
        cx.emit(Changed::Settings);
        self.count_next(cx);
        self.offer_one(cx);
        // Somebody was here before it.
        let waiting = self.translating.pages.first();
        if let Some(page) = waiting.map(|page| page.id.clone()) {
            self.come(&page, cx);
        }
        if self.translating.glossary.is_waited_for {
            self.read_terms(cx);
        }
    }

    fn hear_jobs(&mut self, bench: Bench, cx: &mut Context<Self>) {
        let (tell, mut told) = unbounded_channel();
        threads().spawn(async move {
            let watch = bench.watch_jobs(move |event| {
                if let Some(told) = Told::of(event) {
                    tell.send(told).ok();
                }
            });
            // It listens before the first of them moves.
            let (watched, ()) = tokio::join!(watch, bench.clone().keep_going());
            if let Err(error) = watched {
                log::error!("nobody hears of the translations: {error}");
            }
        });
        cx.spawn(async move |engine, cx| {
            let mut all = Vec::new();
            while told.recv_many(&mut all, HEARD_AT_ONCE).await > 0 {
                let hear = |engine: &mut Self, cx: &mut Context<Self>| {
                    for told in all.drain(..) {
                        engine.told(told, cx);
                    }
                };
                if engine.update(cx, hear).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Finds out how the translator writes the folders of the packs, by which it knows them.
    fn find_folders(&mut self, cx: &mut Context<Self>) {
        let known = &self.translating.folders;
        let unknown: Vec<_> = self
            .packs()
            .iter()
            .filter(|pack| !known.values().any(|id| id == pack.id()))
            .map(|pack| {
                let folder = self.launcher.game_folder(&pack.record);
                (pack.record.id.clone(), folder)
            })
            .collect();
        if unknown.is_empty() {
            return;
        }
        let find = async move || {
            let found = unknown.into_iter().filter_map(|(id, folder)| {
                let folder = folder.canonicalize().ok()?;
                Some((folder.to_str()?.to_owned(), id))
            });
            found.collect::<Vec<_>>()
        };
        self.work(find, cx, |engine, found, cx| {
            if !found.is_empty() {
                engine.translating.folders.extend(found);
                engine.show_translating(cx);
            }
        });
    }

    /// Remembers how far a job is, once a percent, and what it took once it is through.
    pub(super) fn keep_far(&mut self, id: &str, cx: &mut Context<Self>) {
        let translating = &mut self.translating;
        let Some(far) = translating.heard.get(id).and_then(Heard::keep) else {
            return;
        };
        let before = translating.kept.insert(id.to_owned(), far);
        if before.is_some_and(|before| before.stands() == far.stands()) {
            return;
        }
        // One write at a time. What has become known meanwhile is written with the next one.
        if std::mem::replace(&mut self.translating.keeps_far, Keeping::Again) != Keeping::Not {
            return;
        }
        self.write_far(cx);
    }

    fn write_far(&mut self, cx: &mut Context<Self>) {
        self.translating.keeps_far = Keeping::Once;
        let data = data_folder(self.launcher.first_root(), self.launcher.root());
        let file = data.join(FAR);
        let text = serde_json::to_vec(&self.translating.kept).expect("numbers and names");
        let write = async move || {
            let new = file.with_extension("new");
            fs::write(&new, text).and_then(|()| fs::rename(&new, &file))
        };
        self.work(write, cx, |engine, written, cx| {
            let keeping = std::mem::take(&mut engine.translating.keeps_far);
            if keeping == Keeping::Again {
                engine.write_far(cx);
            }
            // Nothing is lost but a number, until the job goes on.
            if let Err(error) = written {
                log::warn!("how far the jobs are can't be kept: {error}");
            }
        });
    }
}

async fn open(
    launcher: &Launcher,
    window: shell::Window,
    is_korean: bool,
) -> Result<Opened, String> {
    let root = launcher.root();
    let data = data_folder(launcher.first_root(), root);
    let far = fs::read(data.join(FAR)).ok();
    let far = far.and_then(|text| serde_json::from_slice(&text).ok());
    let model = env::var(MODEL).ok();
    let model = model.map(|address| Url::parse(&address)).transpose();
    let model = model.map_err(|error| format!("{MODEL}: {error}"))?;
    let environment = environment(root, &data, model, &SITE)?;
    let bench = Bench::new(data.clone(), environment, Arc::new(window))?;
    let patch = to_change(&bench.settings(), is_korean);
    bench.patch_settings(patch).await?;
    bench.follow_packs(launcher.packs()).await?;
    Ok(Opened {
        state: bench.workspace_state().await?,
        far: far.unwrap_or_default(),
        bench,
    })
}

/// What this program wants to be otherwise than it is kept.
fn to_change(kept: &Settings, is_korean: bool) -> Map<String, Value> {
    let mut patch = Map::new();
    // What the translator says itself is in the language of the program.
    if (kept.ui_locale == "ko") != is_korean {
        let locale = if is_korean { "ko" } else { "en" };
        patch.insert("ui_locale".into(), locale.into());
    }
    // moru 2 shared unless one had turned it off.
    if !kept.seen.contains(ASKS_TO_SHARE) {
        let mut seen = kept.seen.clone();
        seen.insert(ASKS_TO_SHARE.into());
        patch.insert("seen".into(), json!(seen));
        patch.insert("auto_upload".into(), false.into());
    }
    patch
}

/// Where the program before this one has its translations and settings, so that they are here at once, wherever the packs
/// went since. What was told of another folder than the usual one has its translations beside the packs.
pub(crate) fn data_folder(first: &Path, root: &Path) -> PathBuf {
    let is_usual = Launcher::default_root().is_some_and(|usual| usual == first);
    let usual = is_usual.then(app_folder).flatten();
    usual.unwrap_or_else(|| root.join("translations"))
}

/// The same before anything is open.
fn data_here() -> PathBuf {
    let first = Ground::root();
    data_folder(&first, &Launcher::moved_from(&first))
}

/// Whether what the program before this one has written can be read. Nothing is changed.
pub fn can_read_what_is_here() -> Result<(), String> {
    translator::can_read(&data_here())
}

/// What somebody has chosen in the program before this one.
#[derive(Debug, Default, PartialEq)]
pub struct Chosen {
    /// `ko`, `en`, `ja` or `zh-CN`.
    pub language: Option<String>,
    /// `dark`, `light` or `system`.
    pub look: Option<String>,
}

pub fn chosen_before() -> Chosen {
    chosen_in(&data_here())
}

fn chosen_in(data: &Path) -> Chosen {
    let read = fs::read(data.join("workbench.json"));
    let kept = read.map(|text| serde_json::from_slice(&text));
    let Ok(Ok::<Value, _>(kept)) = kept else {
        return Chosen::default();
    };
    let text = |of: &str, name: &str| kept[of][name].as_str().map(str::to_owned);
    Chosen {
        language: text("settings", "ui_locale"),
        look: text("later", "theme"),
    }
}

/// Whether somebody has translated anything here, be it with the program before this one.
pub(crate) fn has_translated(launcher: &Launcher) -> bool {
    has_jobs(&data_folder(launcher.first_root(), launcher.root()))
}

fn has_jobs(data: &Path) -> bool {
    // That program had an example to begin with.
    const EXAMPLES: [&str; 2] = ["example", "toolbox-mock"];
    let is_own = |job: &Path| {
        let is_example = EXAMPLES.iter().any(|mark| job.join(mark).exists());
        job.join(JOB_FILE).is_file() && !is_example
    };
    let jobs = fs::read_dir(data.join("jobs")).into_iter().flatten();
    jobs.flatten().any(|job| is_own(&job.path()))
}

/// What the program before this one, whose window was a browser's, has left of that.
pub fn left_by_its_window() -> Vec<PathBuf> {
    if cfg!(windows) {
        let folder = app_folder().map(|data| data.join("EBWebView"));
        folder.into_iter().collect()
    } else if cfg!(target_os = "macos") {
        let library = env::home_dir().map(|home| home.join("Library/WebKit"));
        let folder = library.map(|library| library.join(translator::APP_ID));
        folder.into_iter().collect()
    } else {
        Vec::new()
    }
}

fn app_folder() -> Option<PathBuf> {
    let set = |name: &str| {
        let set = env::var_os(name).map(PathBuf::from);
        set.filter(|folder| folder.is_absolute())
    };
    let home = || env::home_dir().filter(|home| home.is_absolute());
    let data = if cfg!(windows) {
        set("LOCALAPPDATA").or_else(|| Some(home()?.join("AppData").join("Local")))
    } else if cfg!(target_os = "macos") {
        Some(home()?.join("Library/Application Support"))
    } else {
        set("XDG_DATA_HOME").or_else(|| Some(home()?.join(".local/share")))
    };
    Some(data?.join(translator::APP_ID))
}

fn environment(
    root: &Path,
    data: &Path,
    model: Option<Url>,
    site: &Site,
) -> Result<Environment, String> {
    Ok(match model {
        // Then it reads nothing but what is below this.
        Some(model) => Environment::Portable {
            fixture: root.canonicalize().map_err(|error| error.to_string())?,
            model_origin: Some(model),
            web_origin: (!site.is_moru()).then(|| site.origin().clone()),
        },
        None => Environment::Native {
            example: data.join("tutorial"),
            site: site.clone(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_shared_before_somebody_says_so() {
        let mut kept = Settings::default();
        assert!(kept.auto_upload);
        assert_eq!(to_change(&kept, true)["auto_upload"], false);
        // From then on it is what he has said.
        kept.seen.insert(ASKS_TO_SHARE.into());
        assert!(to_change(&kept, true).is_empty());
        assert_eq!(to_change(&kept, false)["ui_locale"], "en");
    }

    #[test]
    fn whatever_stands_in_for_moru_does_so_for_translations_too() {
        let folder = tempfile::tempdir().unwrap();
        let other = Site::at("http://127.0.0.1:5195").unwrap();
        let shares_at = |model: bool, site: &Site| {
            let model = model.then(|| Url::parse("http://127.0.0.1:5290").unwrap());
            match environment(folder.path(), folder.path(), model, site).unwrap() {
                Environment::Native { site, .. } => Some(site.address().to_owned()),
                Environment::Portable { web_origin, .. } => web_origin.map(String::from),
            }
        };
        // With a person's own AI and nothing else said, too.
        assert_eq!(shares_at(false, &other).as_deref(), Some(other.address()));
        let at = shares_at(true, &other).unwrap();
        assert_eq!(at.trim_end_matches('/'), other.address());
        // A stand-in for the AI alone shares nowhere.
        assert_eq!(shares_at(true, &Site::default()), None);
    }

    #[test]
    fn only_what_somebody_has_translated_himself_counts() {
        let data = tempfile::tempdir().unwrap();
        assert!(!has_jobs(data.path()));
        let job = |name: &str, files: &[&str]| {
            let folder = data.path().join("jobs").join(name);
            fs::create_dir_all(&folder).unwrap();
            for file in files {
                fs::write(folder.join(file), "{}").unwrap();
            }
        };
        job("example", &[JOB_FILE, "example"]);
        job("broken", &["scan.json"]);
        assert!(!has_jobs(data.path()));
        job("prominence", &[JOB_FILE]);
        assert!(has_jobs(data.path()));
    }

    #[test]
    fn what_was_chosen_in_moru_2_is_known() {
        let data = tempfile::tempdir().unwrap();
        assert_eq!(chosen_in(data.path()), Chosen::default());
        let text = r#"{ "settings": { "ui_locale": "ja" }, "later": { "theme": "light" } }"#;
        fs::write(data.path().join("workbench.json"), text).unwrap();
        let chosen = chosen_in(data.path());
        assert_eq!(chosen.language.as_deref(), Some("ja"));
        assert_eq!(chosen.look.as_deref(), Some("light"));
        // 2.0 had no other look, and has written nothing about it.
        fs::write(data.path().join("workbench.json"), r#"{ "settings": {} }"#).unwrap();
        assert_eq!(chosen_in(data.path()), Chosen::default());
    }
}
