//! A version of the game with everything it needs, in the store: found out,
//! downloaded, put together, and the next time only looked at.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::assets::{Index, Which};
use crate::download::{Checksum, Fetch, up_front, worker};
use crate::error::Error;
use crate::files::{self, inside};
use crate::games::KEPT;
use crate::java::{self, Java, Wanted};
use crate::loader::{Kept, LoaderKind, LoaderVersion, Plan};
use crate::patch;
use crate::platform::Platform;
use crate::progress::{Amount, Lot, Lots, Stage, Tell, Together};
use crate::sites::Sites;
use crate::slow::watched;
use crate::store::{Hold, Keep, Store, place};
use crate::version::{AssetIndex, JavaVersion, Library, Maven, Remote, VersionFile, compare};
use crate::{CancellationToken, Launcher};

/// Minecraft, alone or with a loader over it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct Version {
    pub game: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader: Option<LoaderVersion>,
}

impl Version {
    /// Whether what runs in one runs in the other: the same game, with the
    /// same loader in whatever build.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        let kind = |version: &Self| version.loader.as_ref().map(|loader| loader.kind);
        self.game == other.game && kind(self) == kind(other)
    }

    pub fn vanilla(game: impl Into<String>) -> Self {
        Self {
            game: game.into(),
            loader: None,
        }
    }

    /// What it is called among the versions, ours and the official launcher's.
    /// The name of the game becomes a part of paths, too, and comes from
    /// wherever the loader's does.
    pub(crate) fn id(&self) -> Result<String, Error> {
        let game = files::single(&self.game)?;
        match &self.loader {
            None => Ok(game.to_owned()),
            Some(loader) => loader.id(game),
        }
    }

    /// The same, out of a pack that says something one can run.
    pub(crate) fn checked(self) -> Result<Self, Error> {
        self.id()?;
        Ok(self)
    }
}

/// What a pack needs that it does not have itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Besides {
    /// Which Java it runs on.
    pub java: u32,
    /// What of Java, the loader and the game still has to come.
    pub lots: Lots,
}

/// What a loader brings with it and is made of, for most versions.
fn about(loader: LoaderKind) -> Amount {
    let mb = match loader {
        LoaderKind::Fabric => 5,
        LoaderKind::Quilt => 7,
        LoaderKind::Forge | LoaderKind::NeoForge => 45,
    };
    Amount {
        count: 0,
        bytes: mb * 1_000_000,
    }
}

/// How thoroughly to look at what is there already.
#[derive(Clone, Copy, Debug)]
pub(crate) struct How<'h> {
    /// Those the person reads: the others' files can come later.
    pub languages: &'h [String],
    /// By checksum, not by size.
    pub whole: bool,
    /// How old the list of versions may be.
    pub fresh: Duration,
    /// The person's own Java, in place of the one moru would get.
    pub own: Option<&'h Java>,
}

/// Whole on this computer, and what it takes to start it.
#[derive(Debug)]
pub(crate) struct Setup {
    pub id: String,
    pub game: VersionFile,
    pub loader: Option<VersionFile>,
    pub java: Java,
    pub need: JavaVersion,
    /// What the version takes this computer for.
    pub platform: Platform,
    pub class_path: Vec<PathBuf>,
    pub natives: PathBuf,
    pub assets: Option<(String, Index)>,
    /// The argument that gives the game its logging.
    pub logging: Option<String>,
    pub _hold: Hold,
}

/// All that a version consists of, and what of it is not here yet.
pub(crate) struct Listed {
    version: Version,
    id: String,
    game: VersionFile,
    over: Over,
    java: Wanted,
    need: JavaVersion,
    platform: Platform,
    assets: Option<(String, Index)>,
    parts: Parts,
    missing: Missing,
    hold: Hold,
}

/// What goes over the game: a loader that is here, or how one gets here.
#[derive(Default)]
struct Over {
    file: Option<VersionFile>,
    plan: Option<Plan>,
    /// What it takes, as long as nobody has looked closer.
    guess: Amount,
}

/// What still has to come, or only has to be looked at again.
#[derive(Default)]
struct Missing {
    java: Batch,
    loader: Batch,
    program: Batch,
    /// Nothing but the start itself waits for these.
    assets: Batch,
}

#[derive(Default)]
struct Batch {
    files: Vec<Fetch>,
    left: Amount,
}

/// The files a version consists of, as far as somebody offers them.
#[derive(Debug, Default)]
struct Parts {
    /// The game's own.
    files: Vec<Fetch>,
    of_loader: Vec<Fetch>,
    class_path: Vec<PathBuf>,
    natives: Vec<Natives>,
    logging: Option<String>,
}

/// An archive of libraries that has to be unpacked.
#[derive(Debug)]
struct Natives {
    jar: PathBuf,
    exclude: Vec<String>,
}

impl Listed {
    pub(crate) fn left(&self) -> Lots {
        let missing = &self.missing;
        Lots {
            loader: missing.loader.left + self.over.guess,
            java: missing.java.left,
            game: missing.program.left + missing.assets.left,
            ..Lots::default()
        }
    }
}

impl Launcher {
    /// Has `version` ready to start. Without `fresh` lists and with
    /// everything there, nobody is asked for anything.
    pub(crate) async fn setup(
        &self,
        version: &Version,
        how: How<'_>,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Setup, Error> {
        let nobody = &Together::new(&|_| {});
        let listed = self.listed(version, how, nobody, cancel).await?;
        let together = &Together::new(tell);
        // Of what is only looked at again nobody knows how much is broken.
        if !how.whole {
            together.expect(listed.left(), listed.left());
        }
        self.gather(listed, together, cancel).await
    }

    /// Finds out what `version` consists of. Everything has to be known
    /// before the first of it comes, or nobody could say how much it is.
    pub(crate) async fn listed(
        &self,
        version: &Version,
        how: How<'_>,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Listed, Error> {
        self.list_all(version, how, Some(together), cancel).await
    }

    /// `together` hears what has to come for that alone. Without it nothing
    /// comes that is of use only for an installation.
    async fn list_all(
        &self,
        version: &Version,
        how: How<'_>,
        together: Option<&Together<'_>>,
        cancel: &CancellationToken,
    ) -> Result<Listed, Error> {
        let inner = &self.0;
        let hold = inner.store.hold()?;
        let id = version.id()?;
        let game = self.game_file(&version.game, how.fresh, cancel);
        let game = watched(|| format!("Mojang is asked about {}", version.game), game).await?;
        let (need, platform) = (game.java(), runs_as(&game, &inner.platform));
        let over = async {
            let Some(loader) = &version.loader else {
                return Ok(Over::default());
            };
            if let Some(kept) = self.kept_loader(&id).await {
                return Ok(Over {
                    file: Some(kept.file),
                    ..Over::default()
                });
            }
            if together.is_none() && loader.kind.has_installer() {
                return Ok(Over {
                    guess: about(loader.kind),
                    ..Over::default()
                });
            }
            let nobody = Together::new(&|_| {});
            let together = together.unwrap_or(&nobody);
            let plan = self.plan(version, loader, &game, together, cancel).await?;
            Ok(Over {
                file: Some(plan.version_file()?),
                plan: Some(plan),
                ..Over::default()
            })
        };
        let java = async {
            match how.own {
                Some(java) => Ok(Wanted::Here(java.clone())),
                None => {
                    let java = self.java(&need, &platform, cancel);
                    watched(|| format!("Java {} is asked for", need.major_version), java).await
                }
            }
        };
        let assets = async {
            let Some(listed) = &game.asset_index else {
                return Ok(None);
            };
            let index = self.asset_index(listed, how.whole, cancel);
            let index = watched(|| format!("the sounds of {id} are asked for"), index).await?;
            Ok(Some((listed.id.clone(), index)))
        };
        let (over, mut java, assets) = futures_util::future::try_join3(over, java, assets).await?;
        let mut parts = parts(
            &version.game,
            &id,
            &game,
            over.file.as_ref(),
            &platform,
            &inner.store,
            &inner.sites,
        )?;
        let mut of_loader = std::mem::take(&mut parts.of_loader);
        if let Some(plan) = &over.plan {
            // Its programs use some of the game's libraries too, and those
            // are on their way at the same time.
            let coming: HashSet<_> = parts.files.iter().map(|file| &file.path).collect();
            let wanted = plan
                .files
                .iter()
                .filter(|file| !coming.contains(&file.path));
            of_loader.extend(wanted.cloned());
        }
        let of_java = match &mut java {
            Wanted::Here(_) => Vec::new(),
            Wanted::Coming(coming) => std::mem::take(&mut coming.files),
        };
        let first = match &assets {
            Some((_, index)) => {
                index.files(Which::First(how.languages), &inner.store, &inner.sites)?
            }
            None => Vec::new(),
        };
        let files = [
            // Those of a Java that has not all of its files are no Java yet.
            (of_java, false),
            (of_loader, how.whole),
            (std::mem::take(&mut parts.files), how.whole),
            (first, how.whole),
        ];
        let [java_files, loader_files, program, first] = worker(move || {
            files.map(|(files, whole)| {
                let files = absent(files, whole);
                let left = if whole {
                    Amount::default()
                } else {
                    left(&files)
                };
                Batch { files, left }
            })
        })
        .await;
        Ok(Listed {
            version: version.clone(),
            id,
            game,
            over,
            java,
            need,
            platform,
            assets,
            parts,
            missing: Missing {
                java: java_files,
                loader: loader_files,
                program,
                assets: first,
            },
            hold,
        })
    }

    /// Gets what is missing, and puts together what has to be.
    pub(crate) async fn gather(
        &self,
        listed: Listed,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Setup, Error> {
        let inner = &self.0;
        let Listed {
            version,
            id,
            game,
            over: Over {
                file: loader, plan, ..
            },
            java,
            need,
            platform,
            assets,
            parts,
            missing,
            hold,
        } = listed;
        let get = |batch: Batch, lot| {
            let heard = together.batch(lot, batch.left);
            async move { inner.downloads.get(batch.files, &heard, cancel).await }
        };
        let of_java = get(missing.java, Lot::Java);
        let of_loader = get(missing.loader, Lot::Loader);
        let program = get(missing.program, Lot::Game);
        let first = get(missing.assets, Lot::Game);
        if let Some(of) = plan.as_ref().and_then(Plan::steps) {
            together.tell(Stage::Building { done: 0, of });
        }
        let program = async {
            futures_util::future::try_join3(of_java, of_loader, program).await?;
            let java = match java {
                Wanted::Here(java) => java,
                Wanted::Coming(coming) => coming.finish(&inner.store).await?,
            };
            if let Some(plan) = plan {
                plan.finish(self, &java, together, cancel).await?;
            }
            Ok(java)
        };
        let (java, _) = futures_util::future::try_join(program, first).await?;

        let natives = inner.store.natives(&id);
        let (store, folder) = (inner.store.clone(), natives.clone());
        let (from, to) = (store.version_jar(&version.game), store.version_jar(&id));
        let archives = parts.natives;
        worker(move || {
            // Forge leaves the game out of its class path by this name.
            if from != to && !is_as_long(&from, &to) {
                place(&from, &to)?;
            }
            for name in ["java", "jna", "lwjgl", "netty"] {
                let folder = folder.join(name);
                fs::create_dir_all(&folder).map_err(|error| Error::file(folder, error))?;
            }
            archives
                .iter()
                .try_for_each(|archive| archive.unpack(&folder))
        })
        .await?;
        Ok(Setup {
            id,
            game,
            loader,
            java,
            need,
            platform,
            class_path: parts.class_path,
            natives,
            assets,
            logging: parts.logging,
            _hold: hold,
        })
    }

    async fn asset_index(
        &self,
        listed: &AssetIndex,
        whole: bool,
        cancel: &CancellationToken,
    ) -> Result<Index, Error> {
        let path = self.0.store.asset_index(&listed.id);
        let checksum = Checksum::parse(&listed.sha1)
            .ok_or_else(|| Error::unreadable(&listed.id, "a bad checksum"))?;
        let list = Fetch::new(&listed.url, &path, checksum);
        let list = list.size(listed.size).listed();
        if whole || !list.is_there() {
            self.0.downloads.get(vec![list], &|_| {}, cancel).await?;
        }
        worker(move || files::read_json(&path)).await
    }

    /// How much is missing of what no start waits for: music, records and the
    /// other languages. None for a version of the game that nothing has been
    /// set up with. Nobody is asked for anything.
    pub async fn lacks(&self, game: &str) -> Result<Option<Amount>, Error> {
        let inner = self.0.clone();
        let game = game.to_owned();
        worker(move || {
            // Whoever only looks at a pack has the lists here, too.
            if !inner.store.version_jar(&game).is_file() {
                return Ok(None);
            }
            Ok(Some(left(&lacking(&game, &inner.store, &inner.sites)?)))
        })
        .await
    }

    /// Gets that. `of` is how much it was when it was begun, which is what it
    /// is counted against however often it goes on.
    pub async fn complete(
        &self,
        game: &str,
        of: Amount,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let inner = &self.0;
        let _hold = inner.store.hold()?;
        let (store, sites, game) = (inner.store.clone(), inner.sites.clone(), game.to_owned());
        let files = worker(move || lacking(&game, &store, &sites)).await?;
        let lots = |game| Lots {
            game,
            ..Lots::default()
        };
        let (left, together) = (left(&files), Together::new(tell));
        together.expect(lots(of), lots(left));
        let heard = together.batch(Lot::Game, left);
        inner.downloads.get(files, &heard, cancel).await.map(|_| ())
    }

    /// What still has to be downloaded for a first start of `version` beside
    /// what a pack has of its own: as much as an installation then gets.
    pub async fn besides(
        &self,
        version: &Version,
        languages: &[String],
        cancel: &CancellationToken,
    ) -> Result<Besides, Error> {
        let how = How {
            languages,
            whole: false,
            fresh: KEPT,
            own: None,
        };
        let listed = self.list_all(version, how, None, cancel).await?;
        Ok(Besides {
            java: listed.need.major_version,
            lots: listed.left(),
        })
    }

    /// Whether `version` can go straight into a world; onto a server every
    /// one can.
    pub async fn opens_worlds(&self, version: &Version) -> bool {
        let path = self.0.store.version_file(&version.game);
        let since = compare(&version.game, "1.20").is_ge();
        worker(move || {
            let file = files::read_json::<VersionFile>(&path);
            file.map_or(since, |file| file.knows("is_quick_play_singleplayer"))
        })
        .await
    }

    /// The loader's file, if everything its installer made is there too.
    async fn kept_loader(&self, id: &str) -> Option<Kept> {
        let store = self.0.store.clone();
        let path = store.version_file(id);
        worker(move || {
            let kept = Kept::read(&path).ok()?;
            let is_whole = kept.made.iter().all(|made| {
                let path = store.libraries().join(&made.path);
                path.metadata().is_ok_and(|found| found.len() == made.size)
            });
            is_whole.then_some(kept)
        })
        .await
    }

    pub(crate) async fn is_installed(&self, version: &Version) -> bool {
        let store = self.0.store.clone();
        let Ok(id) = version.id() else {
            return false;
        };
        let files = [&version.game, &id].map(|id| store.version_file(id));
        worker(move || files.iter().all(|file| file.is_file())).await
    }

    /// Notes everything a start of `version` needs.
    pub(crate) async fn keep(&self, version: &Version, keep: &mut Keep) -> Result<(), Error> {
        if !self.is_installed(version).await {
            return Ok(());
        }
        let (inner, version) = (self.0.clone(), version.clone());
        let mut kept = std::mem::take(keep);
        *keep = worker(move || {
            let (store, id) = (&inner.store, version.id()?);
            let game: VersionFile = files::read_json(&store.version_file(&version.game))?;
            let loader = match &version.loader {
                Some(_) => Some(Kept::read(&store.version_file(&id))?),
                None => None,
            };
            let platform = runs_as(&game, &inner.platform);
            let file = loader.as_ref().map(|kept| &kept.file);
            let parts = parts(
                &version.game,
                &id,
                &game,
                file,
                &platform,
                store,
                &inner.sites,
            )?;
            for id in [&version.game, &id] {
                kept.file(store.version_file(id));
                kept.file(store.version_jar(id));
            }
            kept.folder(store.natives(&id));
            let files = parts.files.into_iter().chain(parts.of_loader);
            for path in files.map(|file| file.path) {
                kept.file(path);
            }
            for path in parts.class_path {
                kept.file(path);
            }
            for made in loader.into_iter().flat_map(|kept| kept.made) {
                kept.file(store.libraries().join(made.path));
            }
            if let Some(listed) = &game.asset_index {
                let path = store.asset_index(&listed.id);
                let index: Index = files::read_json(&path)?;
                for file in index.files(Which::All, store, &inner.sites)? {
                    kept.file(file.path);
                }
                kept.file(path);
                kept.folder(store.assets().join("virtual").join(&listed.id));
            }
            java::keep(store, &game.java(), &platform, &mut kept);
            Ok::<_, Error>(kept)
        })
        .await?;
        Ok(())
    }

    /// Has `version` in the store, for the next start.
    pub async fn install(
        &self,
        version: &Version,
        languages: &[String],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let how = How {
            languages,
            whole: false,
            fresh: crate::games::FRESH,
            own: None,
        };
        self.setup(version, how, tell, cancel).await.map(|_| ())
    }

    /// Checks every file of `version` against its checksum and gets again
    /// what is damaged.
    pub async fn repair(
        &self,
        version: &Version,
        languages: &[String],
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let how = How {
            languages,
            whole: true,
            fresh: KEPT,
            own: None,
        };
        self.setup(version, how, tell, cancel).await.map(|_| ())
    }
}

/// Every file the game's own list names and that is not here, by the lists of
/// the last start.
fn lacking(game: &str, store: &Store, sites: &Sites) -> Result<Vec<Fetch>, Error> {
    let game: VersionFile = files::read_json(&store.version_file(game))?;
    let Some(listed) = &game.asset_index else {
        return Ok(Vec::new());
    };
    let index: Index = files::read_json(&store.asset_index(&listed.id))?;
    Ok(absent(index.files(Which::All, store, sites)?, false))
}

/// Which of `files` have to come. What is in the store was checked when it
/// got its name, so its size is enough unless somebody doubts it.
pub(crate) fn absent(files: Vec<Fetch>, whole: bool) -> Vec<Fetch> {
    if whole {
        return files;
    }
    let files = files.into_par_iter();
    up_front(|| files.filter(|file| !file.is_there()).collect())
}

/// How much of `missing` still has to come: parts of some may be here.
pub(crate) fn left(missing: &[Fetch]) -> Amount {
    let counted = missing.iter().filter(|file| file.is_counted);
    Amount {
        count: counted.count() as u32,
        bytes: up_front(|| missing.par_iter().map(Fetch::left).sum()),
    }
}

fn is_as_long(one: &Path, other: &Path) -> bool {
    let length = |path: &Path| path.metadata().map(|found| found.len()).ok();
    length(one).is_some() && length(one) == length(other)
}

/// Old versions have nothing for ARM processors. Windows runs them all the
/// same, as if on Intel's.
fn runs_as(game: &VersionFile, platform: &Platform) -> Platform {
    use crate::platform::{Arch, Os};
    let has_own = || {
        let mut names = game.libraries.iter().map(|library| &library.name);
        names.any(|name| name.ends_with(":natives-windows-arm64"))
    };
    let mut platform = platform.clone();
    if platform.os == Os::Windows && platform.arch == Arch::Arm64 && !has_own() {
        platform.arch = Arch::X64;
    }
    platform
}

fn parts(
    game_id: &str,
    id: &str,
    game: &VersionFile,
    loader: Option<&VersionFile>,
    platform: &Platform,
    store: &Store,
    sites: &Sites,
) -> Result<Parts, Error> {
    let mut parts = Parts::default();
    let listed = loader.iter().flat_map(|loader| &loader.libraries);
    let listed: Vec<&Library> = listed
        .chain(&game.libraries)
        .filter(|library| library.is_for(platform))
        .collect();
    let listed = patch::swap(listed, platform);
    let of_loader = loader.iter().flat_map(|loader| &loader.libraries);
    let of_loader: HashSet<&str> = of_loader.map(|library| &*library.name).collect();
    // The loader's come first, and the game's version of the same stays away.
    let (mut jars, mut natives) = (HashSet::new(), HashSet::new());
    for library in listed {
        let files = match of_loader.contains(&*library.name) {
            true => &mut parts.of_loader,
            false => &mut parts.files,
        };
        let name = Maven::parse(&library.name)
            .ok_or_else(|| Error::unreadable(&library.name, "not the name of a library"))?;
        let downloads = library.downloads.as_ref();
        if let Some(classifier) = library.natives_for(platform)
            && natives.insert(name.key())
        {
            let name = Maven {
                classifier: Some(&classifier),
                ..name
            };
            let listed = downloads.and_then(|downloads| downloads.classifiers.get(&classifier));
            let remote = listed.ok_or_else(|| {
                Error::unreadable(&library.name, format!("it has no {classifier}"))
            })?;
            let jar = library_path(remote, &name, store)?;
            files.extend(offered(remote, &jar, &name, sites)?);
            let extract = library.extract.clone().unwrap_or_default();
            parts.natives.push(Natives {
                jar,
                exclude: extract.exclude,
            });
        }
        if library.has_jar() && jars.insert(name.key()) {
            let remote = downloads
                .and_then(|downloads| downloads.artifact.as_ref())
                .ok_or_else(|| Error::unreadable(&library.name, "nobody says where it is"))?;
            let jar = library_path(remote, &name, store)?;
            files.extend(offered(remote, &jar, &name, sites)?);
            parts.class_path.push(jar);
        }
    }

    let client = game
        .downloads
        .get("client")
        .ok_or_else(|| Error::unreadable(game_id, "nobody says where the game is"))?;
    let jar = store.version_jar(game_id);
    parts.files.push(fetch(client, &jar)?);
    parts.class_path.push(store.version_jar(id));

    // A loader with logging of its own says so with an empty entry. In the
    // versions whose log can run code (Log4Shell) only Mojang's file helps.
    let is_open = log4j(&parts.class_path).is_some_and(|log4j| compare(log4j, "2.10").is_lt());
    let own = loader.and_then(|loader| loader.logging.as_ref());
    let own = own.filter(|own| !own.is_empty() || !is_open);
    if let Some(logging) = own
        .or(game.logging.as_ref())
        .and_then(|all| all.get("client"))
    {
        let name = logging.file.id.as_deref().unwrap_or("client.xml");
        let path = inside(&store.assets().join("log_configs"), name)?;
        parts.files.push(fetch(&logging.file, &path)?);
        let path = path.to_string_lossy();
        parts.logging = Some(logging.argument.replace("${path}", &path));
    }
    Ok(parts)
}

fn library_path(remote: &Remote, name: &Maven, store: &Store) -> Result<PathBuf, Error> {
    match &remote.path {
        Some(path) => inside(&store.libraries(), path),
        None => inside(&store.libraries(), &name.path()),
    }
}

/// None for what an installer brings along or makes.
fn offered(
    remote: &Remote,
    path: &Path,
    name: &Maven,
    sites: &Sites,
) -> Result<Option<Fetch>, Error> {
    if remote.url.is_empty() {
        return Ok(None);
    }
    let mut file = fetch(remote, path)?;
    if !remote.url.starts_with(&sites.libraries) {
        let name = name.path();
        let others = std::iter::once(&sites.libraries).chain(&sites.mirrors);
        let others = others.map(|site| format!("{site}/{name}"));
        file.urls.extend(others.filter(|url| *url != remote.url));
    }
    Ok(Some(file))
}

fn fetch(remote: &Remote, path: &Path) -> Result<Fetch, Error> {
    let checksum = remote.sha1.as_deref().and_then(Checksum::parse);
    let checksum = checksum.ok_or_else(|| Error::unreadable(&remote.url, "it has no checksum"))?;
    let fetch = Fetch::new(&remote.url, path, checksum);
    Ok(fetch.size(remote.size).listed())
}

impl Natives {
    fn unpack(&self, folder: &Path) -> Result<(), Error> {
        let shown = self.jar.display().to_string();
        let damaged = |error: &dyn std::fmt::Display| Error::unreadable(&shown, error);
        let file = fs::File::open(&self.jar).map_err(|error| Error::file(&self.jar, error))?;
        let mut jar =
            zip::ZipArchive::new(io::BufReader::new(file)).map_err(|error| damaged(&error))?;
        for index in 0..jar.len() {
            let mut member = jar.by_index(index).map_err(|error| damaged(&error))?;
            let name = member.name().map_err(|error| damaged(&error))?.into_owned();
            let excluded = self.exclude.iter().any(|start| name.starts_with(start));
            if excluded || member.is_dir() {
                continue;
            }
            let path = inside(folder, &name)?;
            // A game that is running may have it open.
            if path
                .metadata()
                .is_ok_and(|found| found.len() == member.size())
            {
                continue;
            }
            let mut bytes = Vec::new();
            member
                .read_to_end(&mut bytes)
                .map_err(|error| damaged(&error))?;
            files::write(&path, &bytes)?;
        }
        Ok(())
    }
}

/// The version of the logging library, out of the name of its jar.
pub(crate) fn log4j(class_path: &[PathBuf]) -> Option<&str> {
    class_path.iter().find_map(|path| {
        let name = path.file_name()?.to_str()?;
        name.strip_prefix("log4j-core-")?.strip_suffix(".jar")
    })
}

#[cfg(test)]
mod tests;
