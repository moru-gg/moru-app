//! A newer moru: moru.gg says that there is one, it is fetched, and takes the
//! place of the one that runs.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

use crate::download::{Fetch, Watch, worker};
use crate::error::Error;
use crate::files;
use crate::platform::{Arch, Os, Platform};
use crate::version::compare;
use crate::{CancellationToken, Launcher};

/// What a moru is started with to say whether it runs on this computer: it
/// ends with 0 when it does. Its installer for Windows does that, too.
pub const TRY: &str = "--check";

const FOLDER: &str = "newer";

/// Where moru hears of newer ones, and what shows that they are by the same
/// people.
#[derive(Clone, Debug)]
pub struct Feed {
    /// Up to where the version goes that asks.
    pub url: String,
    /// The public key as Tauri writes it: minisign's file in Base64.
    pub key: String,
}

/// A version for this computer that is newer than the one that asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub version: String,
    /// What is new in it.
    pub notes: String,
    url: String,
    signature: String,
}

/// One that is here, whole, and by the same people.
#[derive(Clone, Debug)]
pub struct Package {
    pub version: String,
    path: PathBuf,
}

/// What is left to do for the program that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    /// To end. An installer waits for that, and starts the new one.
    End,
    /// To end and have this started, where the new one is now. The system may
    /// take the program that runs for the file that was put away.
    Restart(PathBuf),
}

/// What moru.gg answers, which is how Tauri asks for it.
#[derive(Deserialize)]
struct Said {
    version: String,
    #[serde(default)]
    notes: String,
    platforms: HashMap<String, Build>,
}

#[derive(Deserialize)]
struct Build {
    url: String,
    signature: String,
}

impl Launcher {
    /// The version moru.gg has instead of `current`; none when that is the
    /// newest, or there is no newer one for this computer.
    pub async fn newer(&self, feed: &Feed, current: &str) -> Result<Option<Newer>, Error> {
        let url = format!("{}{current}", feed.url);
        let said = match self.0.downloads.text(&url, &CancellationToken::new()).await {
            Err(Error::Refused { status: 204, .. }) => return Ok(None),
            said => said?,
        };
        let Said {
            version,
            notes,
            mut platforms,
        } = files::json(&said, &feed.url)?;
        let build = platforms.remove(name(&self.0.platform));
        Ok(build
            .filter(|_| compare(&version, current).is_gt())
            .map(|build| Newer {
                version,
                notes,
                url: build.url,
                signature: build.signature,
            }))
    }

    /// Fetches it, or goes on with what has come of it before.
    pub async fn fetch_newer(
        &self,
        feed: &Feed,
        newer: &Newer,
        watch: Watch<'_>,
        cancel: &CancellationToken,
    ) -> Result<Package, Error> {
        let file = newer.url.rsplit('/').next().unwrap_or_default();
        let folder = self.0.first.join(FOLDER);
        let path = folder.join(files::single(file)?);
        let keeps = file.to_owned();
        worker(move || forget_others(&folder, &keeps)).await;
        let fetch = Fetch {
            urls: vec![newer.url.clone()],
            path: path.clone(),
            size: None,
            // The signature is what counts.
            checksums: Vec::new(),
            packed: None,
            executable: false,
            called: None,
            is_counted: true,
            is_listed: false,
        };
        self.0.downloads.get(vec![fetch], watch, cancel).await?;
        let (key, signature) = (feed.key.clone(), newer.signature.clone());
        let (there, version) = (path.clone(), newer.version.clone());
        let is_ours = worker(move || is_signed(&there, &version, &signature, &key)).await?;
        if !is_ours {
            files::remove(&path).map_err(|error| Error::file(&path, error))?;
            let url = newer.url.clone();
            return Err(Error::WrongFile { url });
        }
        Ok(Package {
            version: newer.version.clone(),
            path,
        })
    }

    /// Clears away what was fetched, as after it was installed.
    pub async fn forget_newer(&self) {
        let folder = self.0.first.join(FOLDER);
        worker(move || files::remove(&folder).ok()).await;
    }
}

impl Package {
    /// Has it take the place of `program`, the one that runs. `words` are for
    /// the new one. When it can't, everything is as it was.
    pub async fn take_place(&self, program: &Path, words: &[String]) -> Result<Then, Error> {
        if self.path.extension().is_some_and(|kind| kind == "exe") {
            let mut setup = Command::new(&self.path);
            // It shows how far it is, asks nothing, and starts what it installed.
            setup.args(["/P", "/R", "/UPDATE", "/ARGS"]).args(words);
            let begun = setup.spawn();
            begun.map_err(|error| Error::file(&self.path, error))?;
            return Ok(Then::End);
        }
        #[cfg(unix)]
        return app::replace(program, &self.path).await.map(Then::Restart);
        #[cfg(not(unix))]
        Err(Error::unreadable(program.display().to_string(), "no app"))
    }
}

/// What the feed calls a computer.
fn name(platform: &Platform) -> &'static str {
    match (platform.os, platform.arch) {
        (Os::Windows, Arch::X64) => "windows-x86_64",
        (Os::Windows, Arch::Arm64) => "windows-aarch64",
        (Os::Windows, Arch::X86) => "windows-i686",
        (Os::Mac, Arch::Arm64) => "darwin-aarch64",
        (Os::Mac, _) => "darwin-x86_64",
        (Os::Linux, Arch::Arm64) => "linux-aarch64",
        (Os::Linux, _) => "linux-x86_64",
    }
}

/// Of the versions before it nothing is wanted any more.
fn forget_others(folder: &Path, keeps: &str) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(keeps) {
            let _ = files::remove(&entry.path());
        }
    }
}

/// Whether it was signed with our key, and as this version: nobody can pass
/// off an old one, with whatever was wrong with it, as a new one.
fn is_signed(path: &Path, version: &str, signature: &str, key: &str) -> Result<bool, Error> {
    let text = |wrapped: &str| {
        let bytes = STANDARD.decode(wrapped.trim()).ok()?;
        String::from_utf8(bytes).ok()
    };
    let key = text(key).and_then(|text| PublicKey::decode(&text).ok());
    let key = key.ok_or_else(|| Error::unreadable("the key for updates", "it isn't one"))?;
    let Some(signature) = text(signature).and_then(|text| Signature::decode(&text).ok()) else {
        return Ok(false);
    };
    let Ok(mut check) = key.verify_stream(&signature) else {
        return Ok(false);
    };
    let failed = |error| Error::file(path, error);
    let mut file = fs::File::open(path).map_err(failed)?;
    let mut buffer = vec![0; 128 * 1024];
    loop {
        match file.read(&mut buffer).map_err(failed)? {
            0 => break,
            read => check.update(&buffer[..read]),
        }
    }
    let mut said = signature.trusted_comment().split('\t');
    Ok(check.finalize().is_ok() && said.any(|word| word.strip_prefix("version:") == Some(version)))
}

/// On a Mac a program is a folder.
#[cfg(unix)]
mod app {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    use std::time::Duration;

    use rustix::fs::{CWD, RenameFlags, renameat_with};

    use super::TRY;
    use crate::download::worker;
    use crate::error::Error;
    use crate::files;
    use crate::java::unpack_into;

    /// Longer than a new one gives itself.
    const PATIENCE: Duration = Duration::from_secs(90);

    /// Says what to start afterwards.
    pub(super) async fn replace(program: &Path, package: &Path) -> Result<PathBuf, Error> {
        let app = program.ancestors().nth(3).filter(|app| {
            let is_inside = program.strip_prefix(app).ok();
            let is_inside = is_inside.is_some_and(|inside| inside.starts_with("Contents/MacOS"));
            is_inside && app.extension().is_some_and(|kind| kind == "app")
        });
        let no_app = || Error::unreadable(program.display().to_string(), "no app");
        let app = app.ok_or_else(no_app)?.to_owned();
        // Beside the other one: only within a disk one can take the other's
        // place in one step.
        let next = app.with_file_name(".moru.next");
        let _ = files::remove(&next);
        let done = async {
            let (from, to) = (package.to_owned(), next.clone());
            worker(move || unpack_into(&from, &to)).await?;
            let new = the_app_in(&next)?;
            runs(&new, program).await?;
            let old = app.clone();
            worker(move || exchange(&new, &old)).await
        };
        let done = done.await;
        // The old one by now, or the one that doesn't run.
        let _ = files::remove(&next);
        done.map(|()| match cfg!(target_os = "macos") {
            true => app,
            false => program.to_owned(),
        })
    }

    fn the_app_in(folder: &Path) -> Result<PathBuf, Error> {
        let entries = fs::read_dir(folder).map_err(|error| Error::file(folder, error))?;
        let mut paths = entries.flatten().map(|entry| entry.path());
        let app = paths.find(|path| path.extension().is_some_and(|kind| kind == "app"));
        app.ok_or_else(|| Error::unreadable(folder.display().to_string(), "no app in it"))
    }

    async fn runs(app: &Path, program: &Path) -> Result<(), Error> {
        let name = program.file_name().unwrap_or_default();
        let program = app.join("Contents/MacOS").join(name);
        let mut trial = tokio::process::Command::new(&program);
        trial.arg(TRY).stdin(Stdio::null()).kill_on_drop(true);
        let output = tokio::time::timeout(PATIENCE, trial.output()).await;
        let output = output.unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()));
        let output = output.map_err(|error| Error::file(&program, error))?;
        if output.status.success() {
            return Ok(());
        }
        Err(Error::Installer {
            step: TRY.into(),
            output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }

    fn exchange(new: &Path, old: &Path) -> Result<(), Error> {
        if renameat_with(CWD, new, CWD, old, RenameFlags::EXCHANGE).is_ok() {
            return Ok(());
        }
        // Not every disk can do that.
        let failed = |error| Error::file(old, error);
        let aside = new.with_extension("old");
        fs::rename(old, &aside).map_err(failed)?;
        fs::rename(new, old).map_err(|error| {
            let _ = fs::rename(&aside, old);
            failed(error)
        })
    }
}

#[cfg(test)]
mod tests;
