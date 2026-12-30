//! Playing through the official launcher: moru gets the pack ready and puts
//! it among that launcher's own, where the person presses Play once more.
//! It needs no account with us, and it is the only way for whom Xbox does
//! not let into other launchers.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

use crate::defaults::{Ways, Window};
use crate::download::worker;
use crate::error::Error;
use crate::files::{self, inside};
use crate::instance::Instance;
use crate::java::Java;
use crate::loader::{Kept, MADE};
use crate::process::is_open;
use crate::progress::Tell;
use crate::store::{Store, place};
use crate::time::{now, written};
use crate::{CancellationToken, Launcher};

/// The one from the Microsoft Store has a list of its own.
const PROFILES: [&str; 2] = [
    "launcher_profiles.json",
    "launcher_profiles_microsoft_store.json",
];

/// It writes its list anew when it closes, without what others added in the
/// meantime.
const PROGRAMS: &[&str] = if cfg!(target_os = "macos") {
    &["launcher"]
} else {
    &["minecraftlauncher.exe", "minecraft.exe", "minecraft-launc"]
};

/// The official launcher on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Official {
    /// Its `.minecraft`.
    pub folder: PathBuf,
}

impl Official {
    /// None where it has never been opened.
    pub fn find() -> Option<Self> {
        let home = std::env::home_dir()?;
        let folder = if cfg!(windows) {
            let data = std::env::var_os("APPDATA").map(PathBuf::from);
            data.unwrap_or_else(|| home.join(r"AppData\Roaming"))
                .join(".minecraft")
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support/minecraft")
        } else {
            home.join(".minecraft")
        };
        Self::at(folder)
    }

    pub fn at(folder: impl Into<PathBuf>) -> Option<Self> {
        let folder = folder.into();
        let has_list = PROFILES.iter().any(|name| folder.join(name).is_file());
        has_list.then_some(Self { folder })
    }

    /// Opens it, and says whether there was a program to open.
    pub fn open(&self) -> bool {
        candidates().into_iter().any(|mut command| {
            let command = command
                .env_remove("LD_LIBRARY_PATH")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            match command.spawn() {
                Ok(mut child) => {
                    std::thread::spawn(move || child.wait());
                    true
                }
                Err(_) => false,
            }
        })
    }
}

#[cfg(windows)]
fn candidates() -> Vec<Command> {
    let mut all = Vec::new();
    let programs = [
        (
            "ProgramFiles(x86)",
            r"Minecraft Launcher\MinecraftLauncher.exe",
        ),
        ("ProgramFiles", r"Minecraft Launcher\MinecraftLauncher.exe"),
        (
            "SystemDrive",
            r"\XboxGames\Minecraft Launcher\Content\Minecraft.exe",
        ),
    ];
    for (variable, path) in programs {
        let Some(folder) = std::env::var_os(variable) else {
            continue;
        };
        let mut program = folder;
        if !path.starts_with('\\') {
            program.push(r"\");
        }
        program.push(path);
        if Path::new(&program).is_file() {
            all.push(Command::new(program));
        }
    }
    // The one from the Store has no program one could start by its path.
    let mut store = Command::new("explorer.exe");
    store.arg(r"shell:AppsFolder\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft");
    all.push(store);
    all
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<Command> {
    let mut open = Command::new("/usr/bin/open");
    open.args(["-a", "Minecraft"]);
    vec![open]
}

#[cfg(not(any(windows, target_os = "macos")))]
fn candidates() -> Vec<Command> {
    vec![Command::new("minecraft-launcher")]
}

impl Official {
    /// Whether it runs and has packs of moru's: nothing about those can be
    /// changed before it is closed.
    pub async fn is_open_with_packs(&self) -> bool {
        let folder = self.folder.clone();
        worker(move || !handed(&folder).is_empty() && is_open(PROGRAMS)).await
    }
}

impl Launcher {
    /// Puts a pack among the official launcher's, ready to play there. That
    /// launcher has to be closed for it, unless the pack is there already as
    /// it should be. Says why Mangchi is not in it, though the person wants
    /// that.
    pub async fn hand_over(
        &self,
        id: &str,
        official: &Official,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Option<Error>, Error> {
        let mut instance = self.instance(id).await?;
        let version = instance.version();
        let java = self.own_java(&instance, cancel).await?;
        // The loader is put together here: what its installer makes is what
        // the official launcher cannot get.
        if version.loader.is_some() {
            let languages: Vec<String> = instance.language.iter().cloned().collect();
            self.install(&version, &languages, tell, cancel).await?;
        }
        // The game starts without it as well.
        let missed = self.bring_mangchi(&mut instance).await.err();
        let (store, folder) = (self.0.store.clone(), official.folder.clone());
        let (game, version) = (self.game_folder(&instance), version.id());
        let mut ways = self.ways(&instance);
        let most = self.memory(&instance).await.mb;
        ways.memory_mb = Some(most);
        ways.least_memory_mb = ways.least_memory_mb.map(|least| least.min(most));
        worker(move || {
            fs::create_dir_all(&game).map_err(|error| Error::file(&game, error))?;
            let profile = profile(&instance, &ways, java.as_ref(), &version, &game);
            let key = format!("moru-{}", instance.id);
            let lists = PROFILES.map(|name| folder.join(name));
            let lists: Vec<PathBuf> = lists.into_iter().filter(|list| list.is_file()).collect();
            let has_version = instance.loader.is_none() || has_version(&store, &version, &folder);
            if has_version && lists.iter().all(|list| has(list, &key, &profile)) {
                return Ok(());
            }
            if is_open(PROGRAMS) {
                return Err(Error::Open {
                    program: "Minecraft Launcher".to_owned(),
                });
            }
            if !has_version {
                copy_version(&store, &version, &folder)?;
            }
            lists.iter().try_for_each(|list| add(list, &key, &profile))
        })
        .await?;
        Ok(missed)
    }

    /// Tells the official launcher where its packs of moru's are now. Without
    /// that it would make new folders in the old place. Names those that
    /// Mangchi is not in, and why.
    pub async fn hand_over_again(
        &self,
        official: &Official,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<(String, Error)>, Error> {
        let folder = official.folder.clone();
        let mut without = Vec::new();
        for id in worker(move || handed(&folder)).await {
            if let Ok(pack) = self.instance(&id).await {
                let missed = self.hand_over(&id, official, tell, cancel).await?;
                without.extend(missed.map(|why| (pack.name, why)));
            }
        }
        Ok(without)
    }

    /// Takes a pack from the official launcher's list again.
    pub async fn take_back(&self, id: &str, official: &Official) -> Result<(), Error> {
        let (key, folder) = (format!("moru-{id}"), official.folder.clone());
        worker(move || {
            for list in PROFILES.map(|name| folder.join(name)) {
                if !list.is_file() {
                    continue;
                }
                let mut profiles: Value = files::read_json(&list)?;
                let all = profiles["profiles"].as_object_mut();
                if all.is_some_and(|all| all.shift_remove(&key).is_some()) {
                    files::write_json(&list, &profiles)?;
                }
            }
            Ok(())
        })
        .await
    }
}

/// The packs of moru's that are in the official launcher's list, by their ids.
fn handed(folder: &Path) -> BTreeSet<String> {
    let lists = PROFILES.map(|name| files::read_json::<Value>(&folder.join(name)));
    let mut ids = BTreeSet::new();
    for list in lists.into_iter().flatten() {
        let all = list["profiles"].as_object().into_iter().flatten();
        ids.extend(all.filter_map(|(key, _)| Some(key.strip_prefix("moru-")?.to_owned())));
    }
    ids
}

/// A version file as the official launcher is to have it.
fn plain_version(store: &Store, id: &str) -> Result<Value, Error> {
    let mut file: Value = files::read_json(&store.version_file(id))?;
    if let Some(file) = file.as_object_mut() {
        file.shift_remove(MADE);
    }
    Ok(file)
}

fn version_file(folder: &Path, id: &str) -> PathBuf {
    folder.join("versions").join(id).join(format!("{id}.json"))
}

fn has_version(store: &Store, id: &str, folder: &Path) -> bool {
    let is_made = |made: &crate::loader::Made| {
        let there = inside(&folder.join("libraries"), &made.path);
        let there =
            there.and_then(|path| path.metadata().map_err(|error| Error::file(path, error)));
        there.is_ok_and(|found| found.len() == made.size)
    };
    let kept = Kept::read(&store.version_file(id));
    let theirs = files::read_json::<Value>(&version_file(folder, id));
    kept.is_ok_and(|kept| kept.made.iter().all(is_made))
        && theirs.is_ok_and(|theirs| plain_version(store, id).is_ok_and(|own| own == theirs))
}

/// The version file, and the libraries that have no address.
fn copy_version(store: &Store, id: &str, to: &Path) -> Result<(), Error> {
    let path = store.version_file(id);
    for made in Kept::read(&path)?.made {
        let to = inside(&to.join("libraries"), &made.path)?;
        if to.metadata().is_ok_and(|found| found.len() == made.size) {
            continue;
        }
        place(&store.libraries().join(&made.path), &to)?;
    }
    files::write_json(&version_file(to, id), &plain_version(store, id)?)
}

/// It has no place for a full screen, commands and variables.
fn profile(
    instance: &Instance,
    ways: &Ways,
    java: Option<&Java>,
    version: &str,
    game: &Path,
) -> Value {
    let limits = [("-Xmx", ways.memory_mb), ("-Xms", ways.least_memory_mb)];
    let mut arguments: Vec<_> = limits
        .into_iter()
        .filter_map(|(name, mb)| Some(format!("{name}{}M", mb?)))
        .collect();
    arguments.extend(["-Dfabric.noGui=true", "-Dloader.noGui=true"].map(str::to_owned));
    arguments.extend(ways.java_args.iter().cloned());
    let mut profile = json!({
        "name": instance.name,
        "type": "custom",
        "created": written(instance.created),
        "lastUsed": written(now()),
        "lastVersionId": version,
        "gameDir": game,
        "javaArgs": arguments.join(" "),
        "icon": "Crafting_Table",
    });
    if let Some(java) = java {
        profile[JAVA] = json!(crate::platform::started_as(&java.program));
    }
    if let Window::Size { width, height } = ways.window {
        profile[SIZE] = json!({"width": width, "height": height});
    }
    profile
}

/// What the person changed there stays, such as the picture.
const THEIRS: [&str; 2] = ["icon", "created"];
/// The time it was played last, which is no reason to write.
const LAST: &str = "lastUsed";
/// Without them the launcher takes the Java it has itself, and opens the
/// window as the game does.
const JAVA: &str = "javaDir";
const SIZE: &str = "resolution";

/// Whether a list has a pack as it should be.
fn has(list: &Path, key: &str, profile: &Value) -> bool {
    let profiles: Value = files::read_json(list).unwrap_or_default();
    let entry = &profiles["profiles"][key];
    let mut all = profile.as_object().into_iter().flatten();
    [JAVA, SIZE].iter().all(|name| entry[name] == profile[name])
        && all.all(|(name, value)| {
            let is_free = name == LAST || THEIRS.contains(&name.as_str());
            entry
                .get(name)
                .is_some_and(|there| is_free || there == value)
        })
}

fn add(list: &Path, key: &str, profile: &Value) -> Result<(), Error> {
    let mut profiles: Value = files::read_json(list)?;
    let unreadable = || Error::unreadable(list.display().to_string(), "not a list of profiles");
    let all = profiles
        .as_object_mut()
        .ok_or_else(unreadable)?
        .entry("profiles")
        .or_insert_with(|| Value::Object(Map::new()));
    let all = all.as_object_mut().ok_or_else(unreadable)?;
    let mut entry = all.get(key).cloned().unwrap_or_else(|| json!({}));
    if let (Some(entry), Some(profile)) = (entry.as_object_mut(), profile.as_object()) {
        entry.shift_remove(JAVA);
        entry.shift_remove(SIZE);
        for (name, value) in profile {
            let is_theirs = THEIRS.contains(&name.as_str()) && entry.contains_key(name);
            if !is_theirs {
                entry.insert(name.clone(), value.clone());
            }
        }
    }
    all.insert(key.to_owned(), entry);
    files::write_json(list, &profiles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::game::{JAVA, open, put_json, world_with};
    use crate::sites::Sites;
    use crate::{Config, LoaderKind, LoaderVersion, Mangchi, Version};

    #[tokio::test]
    async fn a_pack_goes_there_without_mangchi_too_and_it_is_said_why() {
        let world = open(world_with(JAVA, |shelf, _| {
            let loader = json!({"id": "fabric-loader-0.20.1-1.21.1", "inheritsFrom": "1.21.1", "mainClass": "Knot", "libraries": []});
            put_json(shelf, "/fabric/loader/1.21.1/0.20.1/profile/json", &loader);
        }))
        .await;
        let folder = world.folder.path();
        let jar = folder.join("mangchi-1.jar");
        fs::write(&jar, "the mod").unwrap();
        let config = Config {
            mangchi: Some(Mangchi {
                jar,
                files: None,
                fonts: None,
            }),
            ..Config::new(world.launcher.root(), "test")
        };
        let platform = world.launcher.0.platform.clone();
        let launcher = Launcher::with(config, platform, Sites::at(&world.site.origin)).unwrap();
        let version = Version {
            game: "1.21.1".to_owned(),
            loader: Some(LoaderVersion {
                kind: LoaderKind::Fabric,
                version: "0.20.1".to_owned(),
            }),
        };
        let mut pack = Instance::new("Pack", &version).unwrap();
        pack.wants_mangchi = Some(true);
        launcher.save(&pack).await.unwrap();
        let theirs = folder.join(".minecraft");
        let list = theirs.join(PROFILES[0]);
        files::write_json(&list, &json!({"profiles": {}})).unwrap();
        let official = Official::at(&theirs).unwrap();
        let cancel = CancellationToken::new();
        let hand_over = async || {
            let handed = launcher.hand_over(&pack.id, &official, &|_| {}, &cancel);
            handed.await.unwrap()
        };
        // Nothing can be written where a file is in the way.
        let mods = launcher.game_folder(&pack).join("mods");
        files::write(&mods, b"").unwrap();
        assert!(matches!(hand_over().await, Some(Error::File { .. })));
        assert_eq!(handed(&theirs), [pack.id.clone()].into());
        fs::remove_file(&mods).unwrap();
        assert!(hand_over().await.is_none());
        assert!(mods.join("mangchi-1.jar").is_file());
    }

    #[test]
    fn a_profile_is_added_beside_the_others_and_found_again() {
        let folder = tempfile::tempdir().unwrap();
        let list = folder.path().join(PROFILES[1]);
        assert_eq!(Official::at(folder.path()), None);
        let theirs = json!({"profiles": {"a": {"name": "", "type": "latest-release"}}, "settings": {"locale": "ko-kr"}, "version": 3});
        files::write_json(&list, &theirs).unwrap();
        assert!(Official::at(folder.path()).is_some());
        let first = json!({"name": "Pack", "icon": "Crafting_Table", "javaDir": "/own/java"});
        add(&list, "moru-x", &first).unwrap();
        assert!(has(&list, "moru-x", &first));
        let mut changed: Value = files::read_json(&list).unwrap();
        changed["profiles"]["moru-x"]["icon"] = json!("Diamond");
        files::write_json(&list, &changed).unwrap();
        // Another picture is no reason to write, another Java is.
        assert!(has(&list, "moru-x", &first));
        assert!(!has(
            &list,
            "moru-x",
            &json!({"name": "Pack", "icon": "Diamond"})
        ));
        let second = json!({"name": "Pack 2", "icon": "Crafting_Table"});
        add(&list, "moru-x", &second).unwrap();
        let found: Value = files::read_json(&list).unwrap();
        assert_eq!(
            found["profiles"]["moru-x"],
            json!({"name": "Pack 2", "icon": "Diamond"})
        );
        assert_eq!(found["profiles"]["a"], theirs["profiles"]["a"]);
        assert_eq!(found["settings"], theirs["settings"]);
    }
}
