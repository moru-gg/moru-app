//! Commands of the person's own, before a game and after it. They find where
//! they are by the names that Prism Launcher and MultiMC use, so that what was
//! written for those runs here too.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

use crate::CancellationToken;
use crate::defaults::Ways;
use crate::error::Error;
use crate::instance::Instance;
use crate::java::Java;

/// How much of what a command said last is kept for a bug report.
const LAST: u64 = 2000;

/// One of them, as it is to run.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Errand {
    line: String,
    is_before: bool,
    /// The game folder, in which it runs.
    folder: PathBuf,
    /// Takes what it says.
    said: PathBuf,
    variables: BTreeMap<String, String>,
}

/// One that runs. It goes on when this is dropped, and when moru ends.
#[derive(Debug)]
pub struct Begun {
    child: Child,
    is_before: bool,
    said: PathBuf,
}

/// What the commands of one start know of it.
pub(crate) struct Around<'a> {
    pub instance: &'a Instance,
    pub ways: &'a Ways,
    pub java: &'a Java,
    pub home: &'a Path,
    pub game: &'a Path,
}

impl Around<'_> {
    pub(crate) fn before(&self) -> Option<Errand> {
        self.errand(&self.ways.before, true)
    }

    pub(crate) fn after(&self) -> Option<Errand> {
        self.errand(&self.ways.after, false)
    }

    fn errand(&self, line: &str, is_before: bool) -> Option<Errand> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let shown = |path: &Path| path.to_string_lossy().into_owned();
        let known = [
            ("INST_NAME", self.instance.name.clone()),
            ("INST_ID", self.instance.id.clone()),
            ("INST_DIR", shown(self.home)),
            ("INST_MC_DIR", shown(self.game)),
            ("INST_JAVA", shown(&self.java.console())),
            ("INST_JAVA_ARGS", self.ways.java_args.join(" ")),
        ];
        let mut variables: BTreeMap<_, _> = known
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        variables.extend(self.ways.variables.clone());
        Some(Errand {
            line: line.to_owned(),
            is_before,
            folder: self.game.to_owned(),
            said: self
                .home
                .join(if is_before { "before.txt" } else { "after.txt" }),
            variables,
        })
    }
}

impl Errand {
    pub fn begin(&self) -> Result<Begun, Error> {
        let failed = |path: &Path, error| Error::file(path, error);
        fs::create_dir_all(&self.folder).map_err(|error| failed(&self.folder, error))?;
        // Into a file: whoever starts something that stays would otherwise
        // keep moru listening for as long as that is there.
        let out = File::create(&self.said).map_err(|error| failed(&self.said, error))?;
        let err = out.try_clone().map_err(|error| failed(&self.said, error))?;
        let mut command = shell(&self.line, &self.variables);
        command
            .current_dir(&self.folder)
            .envs(&self.variables)
            .env_remove("LD_LIBRARY_PATH")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        let child = command.spawn().map_err(|error| Error::Errand {
            is_before: self.is_before,
            code: None,
            said: error.to_string(),
        })?;
        Ok(Begun {
            child,
            is_before: self.is_before,
            said: self.said.clone(),
        })
    }
}

impl Begun {
    /// Until it is through. `cancel` ends it, with all it has started.
    pub async fn end(mut self, cancel: &CancellationToken) -> Result<(), Error> {
        let status = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                if let Some(pid) = self.child.id() {
                    end_all(pid);
                }
                let _ = self.child.kill().await;
                return Err(Error::Cancelled);
            }
            status = self.child.wait() => status,
        };
        let status = status.map_err(|error| Error::file(&self.said, error))?;
        if status.success() {
            return Ok(());
        }
        Err(Error::Errand {
            is_before: self.is_before,
            code: status.code(),
            said: last(&self.said).unwrap_or_default(),
        })
    }
}

/// The last lines of a file, without the empty ones.
fn last(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(LAST)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

#[cfg(not(windows))]
fn shell(line: &str, _: &BTreeMap<String, String>) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", line]).process_group(0);
    command
}

#[cfg(not(windows))]
fn end_all(pid: u32) {
    use rustix::process::{Pid, Signal, kill_process_group};
    let group = i32::try_from(pid).ok().and_then(Pid::from_raw);
    if let Some(group) = group {
        let _ = kill_process_group(group, Signal::TERM);
    }
}

#[cfg(windows)]
fn system(program: &str) -> PathBuf {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&system).join("System32").join(program)
}

#[cfg(windows)]
fn shell(line: &str, variables: &BTreeMap<String, String>) -> Command {
    let mut command = Command::new(system("cmd.exe"));
    let line = named(line, variables);
    command.raw_arg(format!(r#"/d /s /c "{line}""#));
    command.creation_flags(crate::platform::NO_WINDOW);
    command
}

#[cfg(windows)]
fn end_all(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(system("taskkill.exe"))
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(crate::platform::NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// `$INST_DIR` with what it stands for, as the others write it on Windows
/// too, where `cmd` only knows `%INST_DIR%`.
#[cfg(any(windows, test))]
fn named(line: &str, variables: &BTreeMap<String, String>) -> String {
    let mut line = line.to_owned();
    // The longest first: one name may begin with another.
    let mut all: Vec<_> = variables.iter().collect();
    all.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    for (name, value) in all {
        line = line
            .replace(&format!("${{{name}}}"), value)
            .replace(&format!("${name}"), value);
    }
    line
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::time::Duration;

    use super::*;
    #[cfg(unix)]
    use crate::process::Process;

    #[test]
    fn names_are_filled_in_where_the_shell_does_not_know_them() {
        let variables = [
            ("INST_JAVA", r"C:\moru\java.exe"),
            ("INST_JAVA_ARGS", "-Da=1"),
        ];
        let variables = variables.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(
            named(
                r#""$INST_JAVA" ${INST_JAVA_ARGS} -jar $OTHER.jar"#,
                &variables.into()
            ),
            r#""C:\moru\java.exe" -Da=1 -jar $OTHER.jar"#
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_says_why_it_failed_and_does_not_wait_for_what_it_left() {
        let folder = tempfile::tempdir().unwrap();
        let errand = |line: &str| Errand {
            line: line.to_owned(),
            is_before: true,
            folder: folder.path().join("game"),
            said: folder.path().join("before.txt"),
            variables: BTreeMap::from([("INST_NAME".to_owned(), "My Pack".to_owned())]),
        };
        let run = async |line: &str| {
            let cancel = CancellationToken::new();
            let end = errand(line).begin().unwrap().end(&cancel);
            tokio::time::timeout(Duration::from_secs(5), end)
                .await
                .expect("nobody waits for what goes on")
        };
        run("echo \"$INST_NAME\" > name.txt; sleep 8 &")
            .await
            .unwrap();
        let name = fs::read_to_string(folder.path().join("game/name.txt")).unwrap();
        assert_eq!(name, "My Pack\n");
        let error = run("echo one; echo; echo two >&2; exit 3")
            .await
            .unwrap_err();
        let Error::Errand { code, said, .. } = error else {
            panic!("{error}");
        };
        assert_eq!((code, said.as_str()), (Some(3), "one\ntwo"));

        let begun = errand("sleep 60 & echo $!; wait").begin().unwrap();
        let program = loop {
            let said = fs::read_to_string(&begun.said).unwrap();
            if let Some(pid) = said.strip_suffix('\n') {
                break Process::of(pid.parse().unwrap()).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(begun.end(&cancel).await.unwrap_err().code(), "cancelled");
        let gone = async {
            while program.is_alive() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), gone)
            .await
            .expect("what it has started ends with it");
    }
}
