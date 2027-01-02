//! The Javas somebody has on his computer, for who would rather play with one
//! of them than with the one moru gets for a version of the game.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use crate::defaults::Ways;
use crate::download::worker;
use crate::error::Error;
use crate::games::KEPT;
use crate::instance::Instance;
use crate::java::Java;
use crate::loader::LoaderKind;
use crate::setup::Version;
use crate::version::compare;
use crate::{CancellationToken, Launcher};

/// What says nothing for so long is no Java.
const PATIENCE: Duration = Duration::from_secs(10);

/// Where installers put it, from the disk's root on. A star is any folder.
const INSTALLED: &[&str] = if cfg!(windows) {
    &[
        "Java/*",
        "Eclipse Adoptium/*",
        "Eclipse Foundation/*",
        "AdoptOpenJDK/*",
        "Microsoft/*",
        "Zulu/*",
        "BellSoft/*",
        "Amazon Corretto/*",
        "Semeru/*",
        "RedHat/*",
    ]
} else if cfg!(target_os = "macos") {
    &[
        "Library/Java/JavaVirtualMachines/*",
        "opt/homebrew/opt/*/libexec/openjdk.jdk",
        "usr/local/opt/*/libexec/openjdk.jdk",
    ]
} else {
    &[
        "usr/lib/jvm/*",
        "usr/lib64/jvm/*",
        "usr/lib32/jvm/*",
        "usr/java/*",
        "opt/*",
        "opt/java/*",
    ]
};

/// What SDKMAN, IntelliJ IDEA, Gradle, mise, asdf and Scoop get, from the
/// person's own folder on.
const GOT: &[&str] = &[
    ".sdkman/candidates/java/*",
    ".jdks/*",
    ".gradle/jdks/*",
    ".local/share/mise/installs/java/*",
    ".asdf/installs/java/*",
    "scoop/apps/*/current",
    "Library/Java/JavaVirtualMachines/*",
];

/// What the official launcher and others have got for their games. In the
/// first the Java has a folder below its name and the system's.
const OTHERS: &[&str] = if cfg!(windows) {
    &[
        "AppData/Roaming/.minecraft/runtime/*/*/*",
        "AppData/Local/Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/runtime/*/*/*",
        "curseforge/minecraft/Install/runtime/*/*/*",
        "AppData/Roaming/PrismLauncher/java/*",
        "AppData/Roaming/ModrinthApp/meta/java_versions/*",
    ]
} else if cfg!(target_os = "macos") {
    &[
        "Library/Application Support/minecraft/runtime/*/*/*/jre.bundle",
        "Documents/curseforge/minecraft/Install/runtime/*/*/*/jre.bundle",
        "Library/Application Support/PrismLauncher/java/*",
        "Library/Application Support/PrismLauncher/java/*/jre.bundle",
        "Library/Application Support/ModrinthApp/meta/java_versions/*",
    ]
} else {
    &[
        ".minecraft/runtime/*/*/*",
        "Documents/curseforge/minecraft/Install/runtime/*/*/*",
        ".local/share/PrismLauncher/java/*",
        ".local/share/ModrinthApp/meta/java_versions/*",
    ]
};

/// Why a Java cannot run a version of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    TooOld,
    TooNew,
    /// It is made for 32 bits, which leaves room for little more than a
    /// gigabyte.
    Narrow,
}

impl Java {
    /// `needs` is what the game asks for. Newer ones run it too, but Forge
    /// before 1.17 reaches into what later Javas have closed: until 1.12.2
    /// from 9 on, after that from 16 on.
    pub fn unfit(&self, needs: u32, version: &Version) -> Option<Unfit> {
        let is_forge = version
            .loader
            .as_ref()
            .is_some_and(|loader| loader.kind == LoaderKind::Forge);
        let last = match needs {
            8 if is_forge && compare(&version.game, "1.13").is_lt() => 8,
            8 if is_forge => 15,
            _ => u32::MAX,
        };
        if self.major < needs {
            Some(Unfit::TooOld)
        } else if self.major > last {
            Some(Unfit::TooNew)
        } else {
            // moru itself only runs where there are 64.
            self.is_32_bit.then_some(Unfit::Narrow)
        }
    }
}

impl Launcher {
    /// Every Java somebody put on this computer, the newest first. moru's own
    /// are not among them.
    pub async fn javas(&self) -> Vec<Java> {
        let programs = worker(programs).await;
        let looks = programs.iter().map(|program| look(program));
        let looks = futures_util::future::join_all(looks).await;
        let mut found: Vec<Java> = looks.into_iter().filter_map(Result::ok).collect();
        found.sort_by(|left, right| compare(&right.version, &left.version));
        found
    }

    /// The Java that somebody chose: its program, or the folder it is in. It
    /// is started, which alone shows that it works on this computer.
    pub async fn java_at(&self, path: &Path) -> Result<Java, Error> {
        let program = if path.is_dir() {
            program_in(path)
        } else {
            // On Windows there are two beside each other, which are the same.
            let name = path.file_stem().and_then(|name| name.to_str());
            let is_java = matches!(name, Some("java" | "javaw"));
            is_java.then(|| path.parent().and_then(program).unwrap_or(path.to_owned()))
        };
        let no_java = || Error::unreadable(path.display().to_string(), "there is no Java");
        ask(&program.ok_or_else(no_java)?, &[]).await
    }

    /// What a Java says of itself in the file beside it. For one that only a
    /// pack names: whoever looks at a pack hasn't asked to start anything.
    pub async fn java_beside(&self, program: &Path) -> Option<Java> {
        noted(program).await
    }

    /// The person's own Java for a pack: the pack's, or else the usual one for
    /// what its game asks for. It may have gone with an update of the system;
    /// then the pack gets the one that goes with the game.
    pub(crate) async fn own_java(
        &self,
        instance: &Instance,
        cancel: &CancellationToken,
    ) -> Result<Option<Java>, Error> {
        let defaults = self.defaults();
        if instance.java.is_none() && defaults.javas.is_empty() {
            return Ok(None);
        }
        let game = self.game_file(&instance.game, KEPT, cancel).await?;
        let needs = game.java().major_version;
        let own = instance.java.as_deref();
        if let Some(program) = own.filter(|program| program.is_file()) {
            let java = look(program).await?;
            return match java.unfit(needs, &instance.version()) {
                Some(why) => Err(Error::UnfitJava {
                    has: java.major,
                    needs,
                    why,
                }),
                None => Ok(Some(java)),
            };
        }
        let usual = defaults.javas.get(&needs);
        let Some(program) = usual.filter(|program| program.is_file()) else {
            return Ok(None);
        };
        // It was chosen for all packs, and may be none for this one.
        let java = look(program).await?;
        let is_fit = java.unfit(needs, &instance.version()).is_none();
        Ok(is_fit.then_some(java))
    }

    /// Has a Java start as it would for a game that gets so much memory, and
    /// say no more than what it is. What it has against the arguments shows
    /// here, and not in a game that never comes.
    pub async fn try_java(
        &self,
        program: &Path,
        memory_mb: Option<u32>,
        ways: &Ways,
    ) -> Result<Java, Error> {
        let least = memory_mb.and_then(|most| Some(ways.least_memory_mb?.min(most)));
        let limits = [("-Xmx", memory_mb), ("-Xms", least)];
        let limits = limits
            .into_iter()
            .filter_map(|(name, mb)| Some(format!("{name}{}M", mb?)));
        let arguments: Vec<_> = limits.chain(ways.java_args.iter().cloned()).collect();
        ask(program, &arguments).await
    }
}

fn programs() -> Vec<PathBuf> {
    let folder = |name: &str| env::var_os(name).map(PathBuf::from);
    let mut homes = Vec::new();
    if cfg!(windows) {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].map(folder);
        let apps = folder("LOCALAPPDATA").map(|folder| folder.join("Programs"));
        for root in roots.into_iter().flatten().chain(apps) {
            homes.extend(INSTALLED.iter().flat_map(|way| follow(&root, way)));
        }
    } else {
        let root = Path::new("/");
        homes.extend(INSTALLED.iter().flat_map(|way| follow(root, way)));
    }
    if let Some(own) = env::home_dir() {
        let ways = GOT.iter().chain(OTHERS);
        homes.extend(ways.flat_map(|way| follow(&own, way)));
    }
    homes.extend(folder("JAVA_HOME"));
    let path = env::var_os("PATH").unwrap_or_default();
    let on_path = env::split_paths(&path)
        // There macOS has one that only asks whether one wants a Java.
        .filter(|folder| !(cfg!(target_os = "macos") && folder == Path::new("/usr/bin")))
        .filter_map(|folder| program(&folder));
    let mut seen = HashSet::new();
    let all = homes.iter().filter_map(|home| program_in(home));
    all.chain(on_path)
        .filter(|program| program.canonicalize().is_ok_and(|real| seen.insert(real)))
        .collect()
}

/// The folders on the way from `root`, in which a star is any.
fn follow(root: &Path, way: &str) -> Vec<PathBuf> {
    way.split('/').fold(vec![root.to_owned()], |all, name| {
        if name != "*" {
            return all.into_iter().map(|folder| folder.join(name)).collect();
        }
        let folders = all
            .into_iter()
            .filter_map(|folder| fs::read_dir(folder).ok());
        let mut found: Vec<_> = folders
            .flat_map(|folder| folder.flatten().map(|entry| entry.path()))
            .collect();
        found.sort_unstable();
        found
    })
}

fn program_in(home: &Path) -> Option<PathBuf> {
    let folders = [
        "bin",
        "jre/bin",
        "Contents/Home/bin",
        "Contents/Home/jre/bin",
    ];
    folders
        .iter()
        .find_map(|folder| program(&home.join(folder)))
}

fn program(folder: &Path) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["javaw.exe", "java.exe"]
    } else {
        &["java"]
    };
    let mut all = names.iter().map(|name| folder.join(name));
    all.find(|path| path.is_file())
}

/// What a Java says of itself in the file beside it, or else when it runs.
pub(crate) async fn look(program: &Path) -> Result<Java, Error> {
    match noted(program).await {
        Some(java) => Ok(java),
        None => ask(program, &[]).await,
    }
}

async fn noted(program: &Path) -> Option<Java> {
    let above = program.ancestors().skip(2).take(2);
    let notes = above.map(|home| home.join("release"));
    for note in notes {
        let said = tokio::fs::read_to_string(&note).await.unwrap_or_default();
        let value = |name: &str| {
            let mut lines = said.lines().filter_map(|line| line.split_once('='));
            let (_, value) = lines.find(|(known, _)| known.trim() == name)?;
            Some(value.trim().trim_matches('"').to_owned())
        };
        let arch = value("OS_ARCH");
        let java = value("JAVA_VERSION").and_then(|version| {
            let is_32_bit = arch.is_some_and(|arch| matches!(&*arch, "i386" | "i586" | "x86"));
            java(program, version, value("IMPLEMENTOR"), is_32_bit)
        });
        if java.is_some() {
            return java;
        }
    }
    None
}

fn java(program: &Path, version: String, maker: Option<String>, is_32_bit: bool) -> Option<Java> {
    // Java 8 calls itself 1.8.
    let number = version.strip_prefix("1.").unwrap_or(&version);
    let end = number.find(|letter: char| !letter.is_ascii_digit());
    Some(Java {
        major: number[..end.unwrap_or(number.len())].parse().ok()?,
        program: program.to_owned(),
        version,
        maker,
        is_32_bit,
    })
}

async fn ask(program: &Path, arguments: &[String]) -> Result<Java, Error> {
    let console = crate::java::console(program);
    let mut command = tokio::process::Command::new(&console);
    command
        .args(arguments)
        .args(["-XshowSettings:properties", "-version"])
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .env_remove("LD_LIBRARY_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(crate::platform::NO_WINDOW);
    let silent = || Error::unreadable(program.display().to_string(), "it does not answer");
    let output = tokio::time::timeout(PATIENCE, command.output()).await;
    let output = output
        .map_err(|_| silent())?
        .map_err(|error| Error::file(program, error))?;
    let mut said = String::from_utf8_lossy(&output.stderr).into_owned();
    said.push_str(&String::from_utf8_lossy(&output.stdout));
    let value = |name: &str| {
        let mut lines = said.lines().filter_map(|line| line.split_once(" = "));
        let (_, value) = lines.find(|(known, _)| known.trim() == name)?;
        Some(value.trim().to_owned())
    };
    let is_32_bit = value("sun.arch.data.model").is_some_and(|bits| bits == "32");
    let java = value("java.version")
        .and_then(|version| java(program, version, value("java.vendor"), is_32_bit));
    match java {
        Some(java) => Ok(java),
        None if !output.status.success() => Err(refusal(&said).unwrap_or_else(silent)),
        None => Err(silent()),
    }
}

/// What a Java that did not start has against how it was started.
fn refusal(said: &str) -> Option<Error> {
    const AROUND: [&str; 4] = [
        "Picked up ",
        "Error occurred during initialization",
        "Error: Could not create the Java Virtual Machine",
        "Error: A fatal exception has occurred",
    ];
    let mut lines = said.lines().map(str::trim);
    let why = lines.find(|line| {
        !line.is_empty()
            && !line.contains("VM warning:")
            && !AROUND.iter().any(|start| line.starts_with(start))
    })?;
    Some(Error::JavaRefused {
        said: why.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;

    #[tokio::test]
    async fn a_java_says_what_it_is_without_being_started() {
        let folder = tempfile::tempdir().unwrap();
        let homes = [
            (
                "jdk-21",
                "JAVA_VERSION=\"21.0.4\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\nOS_ARCH=\"x86_64\"\n",
            ),
            ("jre8", "JAVA_VERSION=\"1.8.0_422\"\nOS_ARCH=\"i586\"\n"),
        ];
        let name = if cfg!(windows) { "javaw.exe" } else { "java" };
        for (home, note) in homes {
            let home = folder.path().join("jvm").join(home);
            files::write(&home.join("release"), note.as_bytes()).unwrap();
            files::write(&home.join("bin").join(name), b"").unwrap();
        }
        let mut found = Vec::new();
        for home in follow(folder.path(), "jvm/*") {
            found.push(look(&program_in(&home).unwrap()).await.unwrap());
        }
        let told: Vec<_> = found
            .iter()
            .map(|java| (java.major, java.maker.as_deref(), java.is_32_bit))
            .collect();
        assert_eq!(
            told,
            [(21, Some("Eclipse Adoptium"), false), (8, None, true)]
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_java_without_a_note_is_started() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(crate::Config::new(folder.path(), "test")).unwrap();
        let program = folder.path().join("own/bin/java");
        let script = "#!/bin/sh\necho \"    java.version = 17.0.12\n    java.vendor = Somebody\n    sun.arch.data.model = 64\" >&2\n";
        files::write(&program, script.as_bytes()).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let java = launcher.java_at(&folder.path().join("own")).await.unwrap();
        assert_eq!((java.major, &java.program), (17, &program));

        files::write(&program, b"#!/bin/sh\necho hello\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let error = launcher.java_at(&program).await.unwrap_err();
        assert_eq!(error.code(), "unreadable");
        // Nothing else is ever started.
        let error = launcher.java_at(Path::new("/bin/ls")).await.unwrap_err();
        assert_eq!(error.code(), "unreadable");
    }
}
