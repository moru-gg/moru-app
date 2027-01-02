//! How a translation comes into a game: the mod shows it, or its files go in, and never both. Whenever the mod comes into a pack
//! or goes from it, what is in there goes in the other way.

use std::{collections::HashSet, env, path::Path, sync::Arc};

use gpui::Context;
use moru_frame::Seen;
use moru_launcher::{CancellationToken, Error, Instance, Languages, Launcher, Speaks, surely_fits};
use moru_web_client::WebClient;
use translator::{Came, SharedFiles, Shown, WhoPut, Workbench};

use crate::{Changed, Engine, ground::threads, shared};

/// Whether the mod shows what the person translated, wherever it is in a pack. `MORU_SHOWS=files` has the files go in there as
/// well, as they do everywhere else.
const BY_THE_MOD: bool = true;

fn by_the_mod() -> bool {
    match env::var("MORU_SHOWS").as_deref() {
        Ok("mod") => true,
        Ok("files") => false,
        _ => BY_THE_MOD,
    }
}

/// The launcher as the translator knows it: by the folder of a game. It is asked on threads that may wait.
pub(crate) struct ByMod {
    launcher: Launcher,
    is_on: bool,
}

impl ByMod {
    pub fn new(launcher: Launcher) -> Self {
        Self {
            launcher,
            is_on: by_the_mod(),
        }
    }

    fn pack_in(&self, game: &Path) -> Option<Instance> {
        let all = threads().block_on(self.launcher.instances()).ok()?.all;
        let game = game.canonicalize().ok()?;
        let is_it = |pack: &Instance| {
            let folder = self.launcher.game_folder(pack).canonicalize();
            folder.is_ok_and(|folder| folder == game)
        };
        all.into_iter().find(is_it)
    }

    /// The version of the game and what it runs under, as the translator calls it.
    pub fn runs(&self, game: &Path) -> Option<(String, String)> {
        let pack = self.pack_in(game)?;
        let loader = pack.loader.map_or("vanilla", |loader| loader.kind.name());
        Some((pack.game, loader.to_ascii_lowercase()))
    }

    pub fn fits(&self, game: &Path, pack: &Path) -> Option<bool> {
        Some(surely_fits(&self.pack_in(game)?, pack))
    }

    /// What a translation from moru.gg has put there is known, and what came along with the pack.
    pub fn who_put(&self, game: &Path) -> WhoPut {
        let Some(pack) = self.pack_in(game) else {
            return Box::new(|_| None);
        };
        let shared: HashSet<_> = shared::files_in(&self.launcher, &pack)
            .into_iter()
            .collect();
        let brought = self.launcher.brought(&pack);
        Box::new(move |name| match shared.contains(name) {
            true => Some(Came::FromSite),
            false => brought.as_ref().map(|brought| match brought.has(name) {
                true => Came::WithPack,
                false => Came::Added,
            }),
        })
    }

    pub fn shared_files(&self, game: &Path) -> Option<SharedFiles> {
        shared::files_of(&self.launcher, &self.pack_in(game)?).ok()
    }

    /// What the mod shows of moru.gg's translations, as it was when the pack was counted the last time. None where that never
    /// was, or for a folder that is no pack of the launcher's.
    pub fn shown(&self, game: &Path, from: &str, to: &str) -> Option<Vec<Shown>> {
        let pack = self.pack_in(game)?;
        let languages = Languages {
            from: from.to_owned(),
            to: to.to_owned(),
        };
        let files = async {
            match self.launcher.shows_words(&pack).await {
                true => self.launcher.shown(&pack.id, &languages).await,
                false => Ok(Vec::new()),
            }
        };
        let files = threads().block_on(files);
        let files = files.inspect_err(|error| {
            log::info!("{}: what the mod shows isn't known: {error}", pack.id);
        });
        let lines = files.ok()?.into_iter().flat_map(|of| {
            let file = of.file;
            of.lines.into_iter().map(move |(key, source, words)| Shown {
                file: file.clone(),
                key,
                source,
                words,
            })
        });
        Some(lines.collect())
    }

    pub fn lay_options(&self, game: &Path) -> Result<(), String> {
        // Somebody else starts a game nobody here knows.
        let Some(pack) = self.pack_in(game) else {
            return Ok(());
        };
        let laid = threads().block_on(self.launcher.lay_options(&pack));
        laid.map_err(|error| error.to_string())
    }

    /// Puts it in first where it is wanted and isn't there yet.
    pub fn shows(&self, game: &Path) -> bool {
        let Some(pack) = self.pack_in(game).filter(|_| self.is_on) else {
            return false;
        };
        let never = CancellationToken::new();
        let ready = threads().block_on(self.launcher.ready_mangchi(&pack.id, &never));
        ready.unwrap_or_else(|error| {
            log::warn!(
                "{}: nobody knows whether the mod is in it: {error}",
                pack.id
            );
            false
        })
    }

    pub fn show(&self, game: &Path, file: &Path, language: Option<&str>) -> Result<bool, String> {
        let pack = self.pack_in(game).ok_or("No pack is in this folder.")?;
        let shown = self.launcher.show_own(&pack.id, file, language);
        threads().block_on(shown).map_err(|error| error.to_string())
    }

    pub fn language_back(
        &self,
        game: &Path,
        before: Option<&str>,
        after: &str,
    ) -> Result<(), String> {
        // One that isn't here any more has no game to go back in.
        let Some(pack) = self.pack_in(game) else {
            return Ok(());
        };
        let back = self.launcher.language_back(&pack.id, before, after);
        threads().block_on(back).map_err(|error| error.to_string())
    }

    pub fn hide(&self, file: &Path) -> Result<(), String> {
        let hide = async {
            for pack in self.launcher.instances().await?.all {
                self.launcher.hide_own(&pack.id, file).await?;
            }
            Ok::<_, Error>(())
        };
        threads().block_on(hide).map_err(|error| error.to_string())
    }
}

/// All it takes to get what was translated for a pack into its game the right way.
#[derive(Clone)]
pub(crate) struct Settling {
    launcher: Launcher,
    site: Arc<WebClient>,
    bench: Option<Workbench>,
    /// What the game is in with a translation.
    language: Option<String>,
    by_the_mod: bool,
}

impl Settling {
    /// Puts the mod into the pack if it is to have it, and has every translation in there go in one way. What can't be done, as
    /// long as a game runs or without a network, stays as it is and is done another time.
    pub async fn settle(&self, id: &str, cancel: &CancellationToken) {
        let launcher = &self.launcher;
        let is_there = match launcher.ready_mangchi(id, cancel).await {
            Ok(is_there) => is_there,
            Err(error) => {
                return log::warn!("{id}: nobody knows whether the mod is in it: {error}");
            }
        };
        if !is_there || self.by_the_mod {
            let (site, bench) = (&self.site, self.bench.as_ref());
            let language = self.language.as_deref();
            let shared = shared::settle(launcher, site, bench, id, is_there, language, cancel);
            if let Err(error) = shared.await {
                log::info!("{id}: its translation from moru.gg stays as it is: {error}");
            }
        }
        let Some(bench) = &self.bench else {
            return;
        };
        let settled = match launcher.instance(id).await {
            Ok(pack) => {
                let folder = launcher.game_folder(&pack);
                let settled = bench.settle(folder.clone()).await;
                if let Some(own) = bench.placed_in(&folder) {
                    shared::keep_on(launcher, &pack, &own.files, true).await;
                }
                settled
            }
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = settled {
            log::warn!("{id}: what was translated for it stays as it is: {error}");
        }
    }

    /// The same when these files of a pack were switched, or are gone, and the mod is one of them.
    pub async fn settle_after(&self, id: &str, paths: &[String]) {
        let is_the_mod = |path: &String| {
            let name = path.rsplit('/').next().unwrap_or(path);
            path.starts_with("mods/") && name.to_ascii_lowercase().starts_with("mangchi")
        };
        if paths.iter().any(is_the_mod) {
            self.settle(id, &CancellationToken::new()).await;
        }
    }

    /// Every pack with a translation, after the program was closed: somebody may have put the mod in or thrown it out by hand.
    async fn settle_all(&self) -> Vec<String> {
        let mut settled = Vec::new();
        let packs = self.launcher.instances().await;
        for pack in packs.map(|packs| packs.all).unwrap_or_default() {
            let folder = self.launcher.game_folder(&pack);
            let has_files = || {
                let bench = self.bench.as_ref();
                bench.is_some_and(|bench| bench.placed_in(&folder).is_some())
            };
            let has_shared = shared::read(&self.launcher, &pack.id).is_some_and(|note| note.is_in);
            let is_shown = pack.choice.is_some() || !pack.translations.is_empty();
            if is_shown || has_shared || has_files() {
                self.settle(&pack.id, &CancellationToken::new()).await;
                settled.push(pack.id);
            }
        }
        settled
    }
}

impl Engine {
    /// Whether the mod shows the translations of this pack, as its page has read it. False as long as nobody has opened that.
    pub(crate) fn shows_by_mod(&self, id: &str) -> bool {
        by_the_mod() && self.has_the_mod(id)
    }

    /// When the game of a pack shows what the mod has in the language `into`. `comes` is for a translation the person still makes.
    pub(crate) fn when_seen(&self, id: &str, into: &str, comes: bool) -> Seen {
        self.pack(id).map_or(Seen::Unknown, |pack| {
            // What the mod wrote down while the game ran the last time says nothing until it is up again.
            match pack.start {
                Some(_) => Seen::Unknown,
                None => seen(&pack.speaks, pack.phase.is_on(), into, comes),
            }
        })
    }

    pub(crate) fn settling(&self, cx: &Context<Self>) -> Settling {
        Settling {
            launcher: self.launcher.clone(),
            site: self.site.clone(),
            bench: self.bench(),
            language: self.languages(cx).map(|languages| languages.to),
            by_the_mod: by_the_mod(),
        }
    }

    /// The mod may have come into these packs, or gone from them.
    pub(crate) fn settle(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let settling = self.settling(cx);
        let settle = async move || {
            for id in &ids {
                settling.settle(id, &CancellationToken::new()).await;
            }
            ids
        };
        self.work(settle, cx, |engine, ids, cx| {
            for id in &ids {
                engine.look_at(id, cx);
                engine.find_translations(id, cx);
            }
            cx.emit(Changed::Packs);
        });
    }

    /// What translates is awake.
    pub(crate) fn settle_all(&mut self, cx: &mut Context<Self>) {
        let settling = self.settling(cx);
        let settle = async move || settling.settle_all().await;
        self.work(settle, cx, |engine, settled, cx| {
            for id in &settled {
                engine.look_at(id, cx);
            }
        });
    }
}

fn seen(speaks: &Speaks, runs: bool, into: &str, comes: bool) -> Seen {
    let is_next = match comes {
        true => speaks.will_start_in(into),
        false => speaks.starts_in(into),
    };
    match (runs, speaks.now.as_deref()) {
        (true, None) => Seen::Unknown,
        (true, Some(now)) if now == into => Seen::AtOnce,
        _ if !is_next => Seen::OnceChosen,
        (true, _) => Seen::AfterRestart,
        (false, _) => Seen::WhenPlayed,
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, slice};

    use moru_launcher::{Config, LoaderKind, LoaderVersion, Mangchi, Other, Place, Version};
    use serde_json::Value;

    use super::*;

    /// A launcher with two packs, and the mod in the first.
    fn two_packs(root: &Path) -> (Launcher, [Instance; 2]) {
        let jar = root.join("mangchi-1.jar");
        fs::write(&jar, "the mod").unwrap();
        let launcher = Launcher::new(Config {
            mangchi: Some(Mangchi {
                jar,
                files: None,
                fonts: None,
            }),
            ..Config::new(root.join("moru"), "test")
        });
        let launcher = launcher.unwrap();
        let version = Version {
            game: "1.20.1".to_owned(),
            loader: Some(LoaderVersion {
                kind: LoaderKind::Fabric,
                version: "0.16.9".to_owned(),
            }),
        };
        let packs = ["One", "Two"].map(|name| {
            let pack = Instance::new(name, &version).unwrap();
            threads().block_on(launcher.save(&pack)).unwrap();
            fs::create_dir_all(launcher.game_folder(&pack).join("mods")).unwrap();
            pack
        });
        let first = slice::from_ref(&packs[0].id);
        threads()
            .block_on(launcher.answer_mangchi(first, true))
            .unwrap();
        (launcher, packs)
    }

    fn told(game: &Path) -> Vec<PathBuf> {
        let told = fs::read(game.join("mangchi/launcher.json")).unwrap();
        let told: Value = serde_json::from_slice(&told).unwrap();
        let first = told["first"].as_array().into_iter().flatten();
        first
            .map(|path| PathBuf::from(path.as_str().unwrap()))
            .collect()
    }

    #[test]
    fn a_game_in_another_language_has_not_changed() {
        let speaks = |now: &str, next: &str| {
            let mut speaks = Speaks::default();
            speaks.now = Some(now.to_owned());
            speaks.next = Some(next.to_owned());
            speaks
        };
        let at = |speaks: &Speaks| [true, false].map(|runs| seen(speaks, runs, "ko_kr", false));
        assert_eq!(
            at(&speaks("ko_kr", "ko_kr")),
            [Seen::AtOnce, Seen::WhenPlayed]
        );
        assert_eq!(
            at(&speaks("en_us", "ko_kr")),
            [Seen::AfterRestart, Seen::WhenPlayed]
        );
        assert_eq!(at(&speaks("en_us", "en_us")), [Seen::OnceChosen; 2]);
        assert_eq!(at(&Speaks::default()), [Seen::Unknown, Seen::WhenPlayed]);
    }

    /// It is asked before a translation goes in, so that the first start already has it.
    #[test]
    fn a_game_that_never_ran_has_options_when_the_translator_asks() {
        let root = tempfile::tempdir().unwrap();
        let (launcher, [pack, _]) = two_packs(root.path());
        let options = launcher.game_folder(&pack).join("options.txt");
        let by_mod = ByMod::new(launcher);
        by_mod.lay_options(options.parent().unwrap()).unwrap();
        assert!(options.exists());
        fs::write(&options, "lang:de_de\n").unwrap();
        by_mod.lay_options(options.parent().unwrap()).unwrap();
        assert_eq!(fs::read_to_string(&options).unwrap(), "lang:de_de\n");
        by_mod.lay_options(root.path()).unwrap();
        assert!(!root.path().join("options.txt").exists());
    }

    #[test]
    fn what_a_pack_runs_is_known_though_its_folder_says_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (launcher, [own, mut linked]) = two_packs(root.path());
        let theirs = root.path().join("profiles/Two");
        fs::create_dir_all(&theirs).unwrap();
        linked.place = Some(Place {
            launcher: Other::Modrinth,
            home: theirs.clone(),
            game: theirs.clone(),
        });
        threads().block_on(launcher.save(&linked)).unwrap();
        let by_mod = ByMod::new(launcher.clone());
        for game in [launcher.game_folder(&own), theirs] {
            let (version, loader) = by_mod.runs(&game).unwrap();
            assert_eq!((&*version, &*loader), ("1.20.1", "fabric"));
        }
        assert!(by_mod.runs(root.path()).is_none());
    }

    #[test]
    fn the_translator_finds_the_mod_by_the_folder_of_the_game() {
        let root = tempfile::tempdir().unwrap();
        let (launcher, packs) = two_packs(root.path());
        let [game, other] = packs.each_ref().map(|pack| launcher.game_folder(pack));
        let by_mod = |is_on| ByMod {
            launcher: launcher.clone(),
            is_on,
        };
        let on = by_mod(true);
        assert!(on.shows(&game));
        assert!(!on.shows(&other));
        assert!(!on.shows(root.path()));
        assert!(!by_mod(false).shows(&game));
        // It is wanted in there, so it comes back when it is needed.
        let jar = game.join("mods/mangchi-1.jar");
        fs::remove_file(&jar).unwrap();
        assert!(on.shows(&game) && jar.exists());

        let file = root.path().join("job/moru.json.gz");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "a translation").unwrap();
        assert!(on.show(&game, &file, Some("ko_kr")).unwrap());
        assert_eq!(told(&game), slice::from_ref(&file));
        // Also with the way switched off: one that was shown can't stay beside its files.
        by_mod(false).hide(&file).unwrap();
        assert!(told(&game).is_empty());
    }
}
