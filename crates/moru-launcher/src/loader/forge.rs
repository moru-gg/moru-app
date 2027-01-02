//! Forge and NeoForge, without the windows of their installers.
//!
//! An installer is a jar with a list in it. Until 1.12.2 the list is a
//! version file, and the loader lies beside it. Later ones name programs as
//! well, which make the loader's copy of the game out of Mojang's.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::SystemTime;

use futures_util::{StreamExt, TryStreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use zip::ZipArchive;

#[cfg(all(test, unix))]
use super::Kept;
use super::{Loader, LoaderKind, LoaderVersion, Made, Plan, newest};
use crate::download::{Checksum, DOUBTS, Fetch, is_right, unless_cancelled, worker};
use crate::error::Error;
use crate::files::{self, inside};
use crate::games::FRESH;
use crate::java::Java;
use crate::progress::{Lot, Stage, Together};
use crate::slow::watched;
use crate::store::Store;
use crate::version::{Library, Maven, Remote, VersionFile, compare};
use crate::{CancellationToken, Launcher};

const FORGE: &str = "net/minecraftforge/forge";
/// Where Forge's old lists send for libraries. It is gone.
const OLD_MAVEN: &str = "http://files.minecraftforge.net/maven/";
/// Questions about libraries at the same time.
const AT_ONCE: usize = 16;
/// How much of what a program said goes into an error.
const LAST_WORDS: usize = 2000;

/// `install_profile.json`, of either kind.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    install: Option<OldInstall>,
    version_info: Option<Value>,
    json: Option<String>,
    path: Option<String>,
    #[serde(default)]
    data: BTreeMap<String, Sides>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldInstall {
    /// The loader's name as a library, and its file in the installer.
    path: String,
    file_path: String,
}

#[derive(Deserialize)]
struct Sides {
    client: String,
}

#[derive(Deserialize)]
struct Processor {
    /// Everyone's when it is missing.
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: BTreeMap<String, String>,
}

/// Programs to run, one after the other: each works on what the one before
/// left.
pub(super) struct Steps {
    /// For what they need out of the installer.
    folder: PathBuf,
    steps: Vec<Step>,
}

struct Step {
    jar: PathBuf,
    class_path: Vec<PathBuf>,
    args: Vec<String>,
    /// What it promises to leave, with the checksums.
    promised: Vec<(PathBuf, Checksum)>,
}

impl Launcher {
    async fn forge_list(&self, cancel: &CancellationToken) -> Result<Vec<String>, Error> {
        let url = format!("{}/{FORGE}/maven-metadata.xml", self.0.sites.forge);
        let kept = self.0.store.lists().join("forge.xml");
        let list = self
            .0
            .downloads
            .document(&url, &kept, FRESH, cancel)
            .await?;
        let list = String::from_utf8_lossy(&list.bytes);
        let versions = list.split("<version>").skip(1);
        let versions =
            versions.filter_map(|rest| Some(rest.split_once("</version>")?.0.to_owned()));
        Ok(versions.collect())
    }

    pub(super) async fn forge_versions(
        &self,
        game: &str,
        cancel: &CancellationToken,
    ) -> Result<Loader, Error> {
        #[derive(Default, Deserialize)]
        struct Promotions {
            promos: HashMap<String, String>,
        }
        // What is older has no installer.
        if compare(game, "1.5.2").is_lt() {
            return Ok(Loader::new(LoaderKind::Forge, Vec::new(), None));
        }
        let advised = async {
            let url = &self.0.sites.forge_promotions;
            let list = self.list::<Promotions>(url, "forge.json", FRESH, cancel);
            // Without it the newest one is recommended.
            let promos = list.await.unwrap_or_default().promos;
            let of = |which| promos.get(&format!("{game}-{which}")).cloned();
            of("recommended").or_else(|| of("latest"))
        };
        let (all, advised) = futures_util::future::join(self.forge_list(cancel), advised).await;
        let versions = all?
            .iter()
            .filter_map(|name| {
                let build = name.strip_prefix(game)?.strip_prefix('-')?;
                // `10.13.4.1614-1.7.10`: some old ones have a branch behind it.
                Some(build.split('-').next().unwrap_or(build).to_owned())
            })
            .collect();
        Ok(Loader::new(LoaderKind::Forge, versions, advised))
    }

    async fn neoforge_list(
        &self,
        artifact: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<String>, Error> {
        #[derive(Deserialize)]
        struct Listed {
            versions: Vec<String>,
        }
        let site = &self.0.sites.neoforge;
        let url = format!("{site}/api/maven/versions/releases/net/neoforged/{artifact}");
        let name = format!("neoforge-{artifact}.json");
        let listed: Listed = self.list(&url, &name, FRESH, cancel).await?;
        Ok(listed.versions)
    }

    pub(super) async fn neoforge_versions(
        &self,
        game: &str,
        cancel: &CancellationToken,
    ) -> Result<Loader, Error> {
        let versions = if game == "1.20.1" {
            let all = self.neoforge_list("forge", cancel).await?;
            let builds = all.iter().filter_map(|name| name.strip_prefix("1.20.1-"));
            builds.map(str::to_owned).collect()
        } else if let Some(start) = neoforge_start(game) {
            let all = self.neoforge_list("neoforge", cancel).await?;
            all.into_iter()
                .filter(|name| name.starts_with(&start))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Loader::new(LoaderKind::NeoForge, versions, None))
    }

    /// The installer's name in its repository, and the repository.
    async fn installer(
        &self,
        game: &str,
        loader: &LoaderVersion,
        cancel: &CancellationToken,
    ) -> Result<(String, String), Error> {
        let build = &loader.version;
        if loader.kind == LoaderKind::NeoForge {
            let site = format!("{}/releases", self.0.sites.neoforge);
            let name = if game == "1.20.1" {
                format!("net.neoforged:forge:1.20.1-{build}:installer")
            } else {
                format!("net.neoforged:neoforge:{build}:installer")
            };
            return Ok((name, site));
        }
        let short = format!("{game}-{build}");
        let all = self.forge_list(cancel).await?;
        let is_it = |name: &&str| {
            name.strip_prefix(&short)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        };
        let full = newest(all.iter().map(String::as_str).filter(is_it)).unwrap_or(&short);
        let name = format!("net.minecraftforge:forge:{full}:installer");
        Ok((name, self.0.sites.forge.clone()))
    }

    pub(super) async fn forge_plan(
        &self,
        game_id: &str,
        loader: &LoaderVersion,
        game: &VersionFile,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Plan, Error> {
        let what = format!("{} {} for {game_id}", loader.kind.name(), loader.version);
        let installer = self.installer(game_id, loader, cancel);
        let (name, site) =
            watched(|| format!("the list with {what} is asked for"), installer).await?;
        let maven = Maven::parse(&name)
            .ok_or_else(|| Error::unreadable(&name, "not the name of an installer"))?;
        let jar = inside(&self.0.store.libraries(), &maven.path())?;
        if !jar.is_file() {
            let come = async {
                let url = format!("{site}/{}", maven.path());
                let mut doubts = DOUBTS.iter();
                let sha1 = loop {
                    let sha1 = self.checksum_beside(&url, cancel).await;
                    let is_missing = sha1.as_ref().is_err_and(Error::is_missing);
                    let Some(pause) = doubts.next().filter(|_| is_missing) else {
                        break sha1;
                    };
                    let pause = async {
                        tokio::time::sleep(*pause).await;
                        Ok(())
                    };
                    unless_cancelled(cancel, pause).await?;
                };
                let sha1 = sha1.map_err(|error| match error {
                    Error::Refused { status: 404, .. } => Error::NoVersion { what: what.clone() },
                    error => error,
                })?;
                let checksum = Checksum::parse(&sha1);
                let checksum = checksum.ok_or_else(|| Error::unreadable(&url, "a bad checksum"))?;
                let fetch = Fetch::new(url, &jar, checksum).listed();
                let heard = together.batch_of_unknown(Lot::Loader);
                self.0.downloads.get(vec![fetch], &heard, cancel).await
            };
            watched(|| format!("the installer of {what} comes"), come).await?;
        }
        let id = loader.id(game_id)?;
        let (store, mappings) = (
            self.0.store.clone(),
            game.downloads.get("client_mappings").cloned(),
        );
        let (minecraft, name) = (game_id.to_owned(), id.clone());
        let read = worker(move || Installer::open(jar)?.read(&minecraft, &name, mappings, &store));
        let mut plan = read.await?;
        // The old lists leave the addresses to whoever reads them.
        let libraries = plan.file["libraries"].as_array_mut().map(std::mem::take);
        let libraries: Vec<Value> = futures_util::stream::iter(libraries.unwrap_or_default())
            .map(|library| async {
                if library["downloads"].is_object() {
                    Ok(library)
                } else {
                    self.with_address(self.modern(library), cancel).await
                }
            })
            .buffered(AT_ONCE)
            .try_collect()
            .await?;
        plan.file["libraries"] = json!(libraries);
        Ok(plan)
    }

    /// An entry of an old list, in words `with_address` knows.
    fn modern(&self, mut library: Value) -> Value {
        if let Some(sha1) = library.pointer("/checksums/0").cloned() {
            library["sha1"] = sha1;
        }
        let url = library["url"]
            .as_str()
            .map(|url| match url.strip_prefix(OLD_MAVEN) {
                Some(_) => self.0.sites.forge.clone(),
                None => url.replacen("http://", "https://", 1),
            });
        if let Some(url) = url {
            library["url"] = json!(url);
        }
        library
    }
}

/// How the versions of NeoForge for a game begin: `21.1.` for 1.21.1,
/// `26.4.0.` for 26.4 and `26.4.1.` for 26.4.1.
fn neoforge_start(game: &str) -> Option<String> {
    let is_release = game.split('.').all(|part| part.parse::<u32>().is_ok());
    if !is_release {
        return None;
    }
    Some(match (game.strip_prefix("1."), game.matches('.').count()) {
        (Some(rest), 1) => format!("{rest}.0."),
        (Some(rest), _) => format!("{rest}."),
        (None, 1) => format!("{game}.0."),
        (None, _) => format!("{game}."),
    })
}

struct Installer {
    path: PathBuf,
    zip: ZipArchive<BufReader<File>>,
}

impl Installer {
    fn open(path: PathBuf) -> Result<Self, Error> {
        let file = File::open(&path).map_err(|error| Error::file(&path, error))?;
        let zip = ZipArchive::new(BufReader::new(file))
            .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
        Ok(Self { path, zip })
    }

    fn unreadable(&self, why: impl std::fmt::Display) -> Error {
        Error::unreadable(self.path.display().to_string(), why)
    }

    fn find(&mut self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let mut bytes = Vec::new();
        let read = match self.zip.by_name(name.trim_start_matches('/')) {
            Ok(mut member) => member
                .read_to_end(&mut bytes)
                .map_err(zip::result::ZipError::from),
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(error) => Err(error),
        };
        read.map_err(|error| self.unreadable(error))?;
        Ok(Some(bytes))
    }

    fn member(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        self.find(name)?
            .ok_or_else(|| self.unreadable(format!("it has no {name}")))
    }

    fn read(
        mut self,
        game: &str,
        id: &str,
        mappings: Option<Remote>,
        store: &Store,
    ) -> Result<Plan, Error> {
        let mut profile: Profile = files::json(&self.member("install_profile.json")?, id)?;
        match (profile.version_info.take(), profile.install.take()) {
            (Some(file), Some(install)) => self.read_old(id, file, &install, store),
            _ if profile.json.is_some() => self.read_new(game, id, profile, mappings, store),
            _ => Err(self.unreadable("an installer of an unknown kind")),
        }
    }

    fn read_old(
        &mut self,
        id: &str,
        mut file: Value,
        install: &OldInstall,
        store: &Store,
    ) -> Result<Plan, Error> {
        let own = Maven::parse(&install.path)
            .ok_or_else(|| self.unreadable("it does not say what the loader is called"))?;
        let bytes = self.member(&install.file_path)?;
        let made = json!({
            "path": own.path(),
            "sha1": Checksum::sha1_of(&bytes).to_string(),
            "size": bytes.len(),
            "url": "",
        });
        files::write(&inside(&store.libraries(), &own.path())?, &bytes)?;
        let libraries = file["libraries"].as_array_mut();
        let libraries = libraries.ok_or_else(|| self.unreadable("it lists no libraries"))?;
        libraries.retain(|library| library["clientreq"] != false);
        for library in libraries {
            if library["name"] == install.path {
                library["downloads"] = json!({"artifact": made});
            }
        }
        Ok(Plan {
            id: id.to_owned(),
            file,
            files: Vec::new(),
            steps: None,
            own: vec![own.path()],
        })
    }

    fn read_new(
        mut self,
        game: &str,
        id: &str,
        profile: Profile,
        mappings: Option<Remote>,
        store: &Store,
    ) -> Result<Plan, Error> {
        let name = profile.json.as_deref().unwrap_or("version.json");
        let file: Value = files::json(&self.member(name)?, id)?;
        let version = VersionFile::deserialize(&file).map_err(|error| self.unreadable(error))?;
        let (mut wanted, mut own) = (Vec::new(), Vec::new());
        // Whoever has the version file can get these. The rest he has to have
        // from the installer, also what it only names in its own list: some
        // of that the loader looks for by itself when the game starts.
        let addressed: HashSet<&str> = version
            .libraries
            .iter()
            .filter_map(|library| library.downloads.as_ref()?.artifact.as_ref())
            .filter(|remote| !remote.url.is_empty())
            .filter_map(|remote| remote.path.as_deref())
            .collect();
        let listed = profile.libraries.iter().map(|library| (library, true));
        let listed = listed.chain(version.libraries.iter().map(|library| (library, false)));
        let listed = listed.filter_map(|(library, is_ours)| {
            Some((library.downloads.as_ref()?.artifact.clone()?, is_ours))
        });
        let itself = profile.path.as_deref().and_then(Maven::parse);
        let itself = itself.map(|itself| Remote {
            path: Some(itself.path()),
            ..Remote::default()
        });
        for (remote, is_ours) in listed.chain(itself.map(|itself| (itself, true))) {
            let Some(path) = &remote.path else {
                return Err(self.unreadable("a library without a place"));
            };
            let to = inside(&store.libraries(), path)?;
            let checksum = remote.sha1.as_deref().and_then(Checksum::parse);
            let checksums: Vec<_> = checksum.into_iter().collect();
            if checksums.is_empty() || !is_right(&to, remote.size, &checksums) {
                // What the installer brings along need not come once more.
                if let Some(bytes) = self.find(&format!("maven/{path}"))? {
                    files::write(&to, &bytes)?;
                } else if is_ours && !remote.url.is_empty() {
                    let mut fetch = Fetch::new(
                        &remote.url,
                        &to,
                        checksum.ok_or_else(|| self.unreadable("a library without a checksum"))?,
                    );
                    (fetch.size, fetch.is_listed) = (remote.size, true);
                    wanted.push(fetch);
                } else {
                    // One of the programs makes it.
                    continue;
                }
            }
            if !addressed.contains(path.as_str()) {
                own.push(path.clone());
            }
        }
        let processors: Vec<_> = profile
            .processors
            .into_iter()
            .filter(|step| {
                let sides = step.sides.as_ref();
                sides.is_none_or(|sides| sides.iter().any(|side| side == "client"))
            })
            .collect();
        let steps = if processors.is_empty() {
            None
        } else {
            let folder = store.root().join("building").join(id);
            let data = self.data(profile.data, game, &folder, store)?;
            let mut steps = Vec::with_capacity(processors.len());
            for processor in &processors {
                let step = self.step(processor, &data, store)?;
                match step.mappings(mappings.as_ref()) {
                    Some(fetch) => wanted.push(fetch),
                    None => steps.push(step),
                }
            }
            Some(Steps { folder, steps })
        };
        Ok(Plan {
            id: id.to_owned(),
            file,
            files: wanted,
            steps,
            own,
        })
    }

    /// What the names in the programs' arguments stand for.
    fn data(
        &mut self,
        data: BTreeMap<String, Sides>,
        game: &str,
        folder: &Path,
        store: &Store,
    ) -> Result<HashMap<String, String>, Error> {
        let mut all = HashMap::with_capacity(data.len() + 6);
        for (key, value) in data {
            let value = value.client;
            let is_within = |open, close| {
                value
                    .strip_prefix(open)
                    .and_then(|value: &str| value.strip_suffix(close))
            };
            let value = if let Some(name) = is_within('[', ']') {
                shown(&library(name, store)?)
            } else if let Some(text) = is_within('\'', '\'') {
                text.to_owned()
            } else {
                let to = inside(folder, value.trim_start_matches('/'))?;
                files::write(&to, &self.member(&value)?)?;
                shown(&to)
            };
            all.insert(key, value);
        }
        let own = [
            ("SIDE", "client".to_owned()),
            ("MINECRAFT_JAR", shown(&store.version_jar(game))),
            ("MINECRAFT_VERSION", game.to_owned()),
            ("ROOT", shown(store.root())),
            ("INSTALLER", shown(&self.path)),
            ("LIBRARY_DIR", shown(&store.libraries())),
        ];
        all.extend(own.map(|(key, value)| (key.to_owned(), value)));
        Ok(all)
    }

    fn step(
        &self,
        processor: &Processor,
        data: &HashMap<String, String>,
        store: &Store,
    ) -> Result<Step, Error> {
        let fill = |text: &str| -> Result<String, Error> {
            match text
                .strip_prefix('[')
                .and_then(|name| name.strip_suffix(']'))
            {
                Some(name) => library(name, store).map(|path| shown(&path)),
                None => fill(text, data).map_err(|why| self.unreadable(why)),
            }
        };
        let jar = library(&processor.jar, store)?;
        let mut class_path = vec![jar.clone()];
        for name in &processor.classpath {
            class_path.push(library(name, store)?);
        }
        let args = processor
            .args
            .iter()
            .map(|arg| fill(arg))
            .collect::<Result<_, _>>()?;
        let promised = processor.outputs.iter().map(|(path, sha1)| {
            let sha1 = fill(sha1)?;
            let checksum = Checksum::parse(&sha1)
                .ok_or_else(|| self.unreadable(format!("{sha1} is not a checksum")))?;
            Ok((PathBuf::from(fill(path)?), checksum))
        });
        let promised = promised.collect::<Result<_, Error>>()?;
        Ok(Step {
            jar,
            class_path,
            args,
            promised,
        })
    }
}

fn library(name: &str, store: &Store) -> Result<PathBuf, Error> {
    let maven =
        Maven::parse(name).ok_or_else(|| Error::unreadable(name, "not the name of a library"))?;
    inside(&store.libraries(), &maven.path())
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Puts `data` in the place of `{KEY}`. `'text'` stays as it is, and so does
/// what follows a backslash.
fn fill(text: &str, data: &HashMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars();
    while let Some(letter) = rest.next() {
        let end = match letter {
            '\\' => {
                out.extend(rest.next());
                continue;
            }
            '{' => '}',
            '\'' => '\'',
            _ => {
                out.push(letter);
                continue;
            }
        };
        let (inner, after) = rest
            .as_str()
            .split_once(end)
            .ok_or_else(|| format!("{text} has no end"))?;
        rest = after.chars();
        if letter == '\'' {
            out.push_str(inner);
        } else {
            out.push_str(
                data.get(inner)
                    .ok_or_else(|| format!("nothing is called {inner}"))?,
            );
        }
    }
    Ok(out)
}

impl Step {
    /// The value of an argument.
    fn argument(&self, name: &str) -> Option<&str> {
        let at = self.args.iter().position(|arg| arg == name)?;
        self.args.get(at + 1).map(String::as_str)
    }

    /// One of the programs only downloads Mojang's names for the code. That
    /// is what we are good at, and it leaves one program less to wait for.
    fn mappings(&self, listed: Option<&Remote>) -> Option<Fetch> {
        let listed = listed?;
        if self.argument("--task")? != "DOWNLOAD_MOJMAPS"
            || self.args.iter().any(|arg| arg == "--sanitize")
        {
            return None;
        }
        let checksum = Checksum::parse(listed.sha1.as_deref()?)?;
        let path = self.argument("--output")?;
        let fetch = Fetch::new(&listed.url, path, checksum);
        Some(fetch.size(listed.size).listed())
    }

    /// Files in the store that it may write.
    fn files(&self, store: &Store) -> Vec<PathBuf> {
        let libraries = store.libraries();
        let paths = self.args.iter().map(PathBuf::from);
        paths
            .filter(|path| path.starts_with(&libraries) && !path.is_dir())
            .collect()
    }

    /// The same for the same work, wherever the store is.
    fn signature(&self, store: &Store) -> String {
        let root = shown(store.root());
        let mut all = shown(&self.jar);
        for arg in &self.args {
            all.push('\n');
            all.push_str(arg);
        }
        Checksum::sha1_of(all.replace(&root, "").as_bytes()).to_string()
    }

    fn name(&self) -> String {
        let name = self.jar.file_stem().unwrap_or_default().to_string_lossy();
        match self.argument("--task") {
            Some(task) => format!("{name} {task}"),
            None => name.into_owned(),
        }
    }

    async fn run(
        &self,
        java: &Java,
        folder: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let jar = self.jar.clone();
        let main = worker(move || main_class(&jar)).await?;
        let class_path = std::env::join_paths(&self.class_path)
            .map_err(|error| Error::unreadable(self.name(), error))?;
        let mut command = tokio::process::Command::new(java.console());
        command
            .current_dir(folder)
            .arg("-cp")
            .arg(class_path)
            .arg(main)
            .args(self.args.iter().map(OsString::from))
            .env_remove("JAVA_TOOL_OPTIONS")
            .env_remove("_JAVA_OPTIONS")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(crate::platform::NO_WINDOW);
        let output = unless_cancelled(cancel, async {
            command
                .output()
                .await
                .map_err(|error| Error::file(java.console(), error))
        })
        .await?;
        if output.status.success() {
            return Ok(());
        }
        let mut said = String::from_utf8_lossy(&output.stdout).into_owned();
        said.push_str(&String::from_utf8_lossy(&output.stderr));
        Err(Error::Installer {
            step: self.name(),
            output: last(said.trim(), LAST_WORDS).to_owned(),
        })
    }
}

/// The last `most` bytes of `text`, or a little less.
fn last(text: &str, most: usize) -> &str {
    let mut start = text.len().saturating_sub(most);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn main_class(jar: &Path) -> Result<String, Error> {
    let manifest = Installer::open(jar.to_owned())?.member("META-INF/MANIFEST.MF")?;
    let manifest = String::from_utf8_lossy(&manifest);
    let mut lines = manifest.lines();
    let main = lines.find_map(|line| line.strip_prefix("Main-Class:"));
    main.map(|main| main.trim().to_owned())
        .ok_or_else(|| Error::unreadable(shown(jar), "it has no main class"))
}

/// When a file was last written, and how long it is.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let found = path.metadata().ok()?;
    Some((found.modified().ok()?, found.len()))
}

impl Steps {
    pub(super) fn count(&self) -> u32 {
        self.steps.len() as u32
    }

    pub(super) async fn run(
        self,
        launcher: &Launcher,
        java: &Java,
        together: &Together<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<Made>, Error> {
        let store = &launcher.0.store;
        // They write where the next pack with this loader looks.
        let _alone = launcher.0.building.lock().await;
        let _alone_here = lock(store).await?;
        let of = self.count();
        let mut all: Vec<Made> = Vec::new();
        for (done, step) in self.steps.iter().enumerate() {
            let done = done as u32;
            together.tell(Stage::Building { done, of });
            let record = store
                .root()
                .join("built")
                .join(step.signature(store) + ".json");
            let made = match self.built(&record, step, store).await {
                Some(made) => made,
                None => self.build(record, step, store, java, cancel).await?,
            };
            all.retain(|earlier| made.iter().all(|made| made.path != earlier.path));
            all.extend(made);
        }
        together.tell(Stage::Building { done: of, of });
        let folder = self.folder;
        worker(move || {
            let _ = fs::remove_dir_all(folder);
        })
        .await;
        Ok(all)
    }

    /// What a step left when it ran before, if that is all still there: most
    /// of them do the same for every version of a loader.
    async fn built(&self, record: &Path, step: &Step, store: &Store) -> Option<Vec<Made>> {
        let (record, store, promised) = (record.to_owned(), store.clone(), step.promised.clone());
        worker(move || {
            let made: Vec<Made> = files::read_json(&record).ok()?;
            let is_right_still = |made: &Made| {
                let checksum = Checksum::parse(&made.sha1);
                checksum.is_some_and(|checksum| {
                    is_right(
                        &store.libraries().join(&made.path),
                        Some(made.size),
                        &[checksum],
                    )
                })
            };
            let is_kept =
                |(path, checksum): &(PathBuf, Checksum)| is_right(path, None, &[*checksum]);
            (made.iter().all(is_right_still) && promised.iter().all(is_kept)).then_some(made)
        })
        .await
    }

    async fn build(
        &self,
        record: PathBuf,
        step: &Step,
        store: &Store,
        java: &Java,
        cancel: &CancellationToken,
    ) -> Result<Vec<Made>, Error> {
        let files = step.files(store);
        let before: Vec<Stamp> = files.iter().map(|path| stamp(path)).collect();
        for path in &files {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
            }
        }
        step.run(java, &self.folder, cancel).await?;
        let (libraries, promised, name) = (store.libraries(), step.promised.clone(), step.name());
        worker(move || {
            for (path, checksum) in &promised {
                if !is_right(path, None, &[*checksum]) {
                    let output = format!("it left something else at {}", path.display());
                    return Err(Error::Installer { step: name, output });
                }
            }
            let mut made = Vec::new();
            for (path, before) in files.iter().zip(before) {
                if stamp(path) == before {
                    continue;
                }
                let below = path.strip_prefix(&libraries).unwrap_or(path);
                made.push(Made::at(&libraries, shown(below).replace('\\', "/"))?);
            }
            files::write_json(&record, &made)?;
            Ok(made)
        })
        .await
    }
}

/// Keeps other processes away from what the steps write.
async fn lock(store: &Store) -> Result<File, Error> {
    let path = store.root().join("building.lock");
    worker(move || {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| Error::file(&path, error))?;
        // Some network drives know no locks.
        let _ = file.lock();
        Ok(file)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::fake::{
        game::{open, sha1, world_with},
        zipped,
    };

    /// The lists of real installers. Whoever has only the version file, like
    /// the official launcher, has to be given the rest.
    #[cfg(unix)]
    #[tokio::test]
    async fn whatever_a_version_file_has_no_address_for_is_noted() {
        // Leaves something wherever it is told to.
        const MAKES: &str = "#!/bin/sh\nshift 3\nfor one; do case \"$one\" in */libraries/*)\n\
                             [ -e \"$one\" ] || echo made > \"$one\";; esac; done\nexit 0\n";
        let installers = [
            include_str!("fixtures/forge-1.12.2.json"),
            include_str!("fixtures/forge-1.16.5.json"),
            include_str!("fixtures/forge-1.20.1.json"),
            include_str!("fixtures/forge-1.21.1.json"),
            include_str!("fixtures/neoforge-1.21.1.json"),
        ];
        let world = open(world_with(MAKES, |_, _| {})).await;
        let (launcher, cancel) = (&world.launcher, CancellationToken::new());
        let java = launcher.get_java(21, &|_| {}, &cancel).await.unwrap();
        let store = launcher.store();
        let program = zipped(&[("META-INF/MANIFEST.MF", b"Main-Class: a.Main\n")]);
        for lists in installers {
            let mut lists: Value = serde_json::from_str(lists).unwrap();
            for list in ["install_profile.json", "version.json"] {
                for library in lists[list]["libraries"].as_array_mut().unwrap() {
                    library["downloads"]["artifact"]["sha1"] = json!(sha1(&program));
                }
            }
            // The path of each library, and whether it has an address.
            let of = |list: &str| -> Vec<(String, bool)> {
                let all = lists[list]["libraries"].as_array().unwrap().iter();
                let artifacts = all.map(|library| &library["downloads"]["artifact"]);
                let text = |value: &Value| value.as_str().unwrap().to_owned();
                artifacts
                    .map(|artifact| (text(&artifact["path"]), !text(&artifact["url"]).is_empty()))
                    .collect()
            };
            let (ours, theirs) = (of("install_profile.json"), of("version.json"));
            let brought: Vec<String> = serde_json::from_value(lists["maven"].clone()).unwrap();

            let [profile, version] =
                ["install_profile.json", "version.json"].map(|list| lists[list].to_string());
            let inside: Vec<_> = brought.iter().map(|path| format!("maven/{path}")).collect();
            let mut members: Vec<(&str, &[u8])> = vec![
                ("install_profile.json", profile.as_bytes()),
                ("version.json", version.as_bytes()),
                ("data/client.lzma", b"what is different"),
            ];
            members.extend(inside.iter().map(|path| (path.as_str(), &program[..])));
            let jar = world.folder.path().join("installer.jar");
            files::write(&jar, &zipped(&members)).unwrap();

            let id = lists["version.json"]["id"].as_str().unwrap();
            let game = lists["install_profile.json"]["minecraft"].as_str().unwrap();
            let installer = Installer::open(jar).unwrap();
            let plan = installer.read(game, id, None, store).unwrap();
            for file in &plan.files {
                files::write(&file.path, &program).unwrap();
            }
            let together = Together::new(&|_| {});
            let finish = plan.finish(launcher, &java, &together, &cancel);
            finish.await.unwrap();

            let kept = Kept::read(&store.version_file(id)).unwrap();
            let is_noted = |path: &String| kept.made.iter().any(|made| made.path == *path);
            let is_addressed = |path: &String| theirs.contains(&(path.clone(), true));
            let named = ours.iter().chain(&theirs).map(|(path, _)| path);
            let missed: Vec<_> = named
                .chain(&brought)
                .filter(|path| !is_addressed(path) && !is_noted(path))
                .collect();
            assert_eq!(missed, [""; 0], "{id}");
        }
    }

    #[test]
    fn neoforge_counts_after_the_game() {
        assert_eq!(neoforge_start("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_start("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_start("26.4").as_deref(), Some("26.4.0."));
        assert_eq!(neoforge_start("26.4.1").as_deref(), Some("26.4.1."));
        assert_eq!(neoforge_start("26w14a"), None);
    }

    #[test]
    fn names_in_arguments_are_filled_in() {
        let data = HashMap::from([
            ("ROOT".to_owned(), r"C:\Users\a {b}\store".to_owned()),
            ("SIDE".to_owned(), "client".to_owned()),
        ]);
        let filled = |text| fill(text, &data);
        assert_eq!(
            filled("{ROOT}/libraries/{SIDE}").unwrap(),
            r"C:\Users\a {b}\store/libraries/client"
        );
        assert_eq!(filled("'{SIDE}' \\{").unwrap(), "{SIDE} {");
        assert!(filled("{MISSING}").is_err());
        assert!(filled("{SIDE").is_err());
    }
}
