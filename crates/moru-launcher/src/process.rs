//! Other programs on this computer, and the computer itself.

use std::ffi::OsString;
use std::path::Path;

use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

const MB: u64 = 1024 * 1024;

/// Asks the windows of another program to close, as the X in their corner
/// does, and says how many there were.
pub type AsksWindows = fn(pid: u32) -> usize;

/// A program that runs or ran. The system gives out a number again, so it is
/// known by when it began as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// In seconds since 1970.
    pub born: u64,
}

fn look(at: ProcessesToUpdate<'_>, what: ProcessRefreshKind) -> Option<System> {
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(at, true, what);
    Some(system)
}

/// The memory of the computer, in MB.
pub(crate) fn computer_mb() -> u64 {
    let system = System::new().map(|mut system| {
        system.refresh_memory();
        system.total_memory() / MB
    });
    system.unwrap_or(8 * 1024)
}

impl Process {
    /// None when it has ended already.
    pub fn of(pid: u32) -> Option<Self> {
        let id = Pid::from_u32(pid);
        let system = look(
            ProcessesToUpdate::Some(&[id]),
            ProcessRefreshKind::nothing(),
        )?;
        let born = system.process(id)?.start_time();
        Some(Self { pid, born })
    }

    fn seen<T>(
        self,
        what: ProcessRefreshKind,
        ask: impl FnOnce(&sysinfo::Process) -> T,
    ) -> Option<T> {
        let id = Pid::from_u32(self.pid);
        let system = look(ProcessesToUpdate::Some(&[id]), what)?;
        let process = system.process(id)?;
        // Some systems count from their own start and are a second off.
        let is_it = process.start_time().abs_diff(self.born) <= 1;
        (is_it && process.status() != ProcessStatus::Zombie).then(|| ask(process))
    }

    pub(crate) fn is_alive(self) -> bool {
        self.seen(ProcessRefreshKind::nothing(), |_| ()).is_some()
    }

    pub(crate) fn memory_mb(self) -> Option<u64> {
        let what = ProcessRefreshKind::nothing().with_memory();
        self.seen(what, |process| process.memory() / MB)
    }

    pub fn kill(self) {
        self.seen(ProcessRefreshKind::nothing(), |process| process.kill());
    }

    /// Java ends in good order when it is told to: the world is saved. Says
    /// whether it was told.
    #[cfg(not(windows))]
    pub(crate) fn ask_to_close(self, _: Option<AsksWindows>) -> bool {
        let told = self.seen(ProcessRefreshKind::nothing(), |process| {
            process.kill_with(sysinfo::Signal::Term)
        });
        told.flatten().unwrap_or_default()
    }

    /// Closes its window, as the button in the corner does. Says whether there
    /// was one.
    #[cfg(windows)]
    pub(crate) fn ask_to_close(self, windows: Option<AsksWindows>) -> bool {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        if !self.is_alive() {
            return false;
        }
        if let Some(ask) = windows {
            return ask(self.pid) > 0;
        }
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        std::process::Command::new(Path::new(&system).join(r"System32\taskkill.exe"))
            .args(["/PID", &self.pid.to_string()])
            .creation_flags(crate::platform::NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
}

fn is_java(process: &sysinfo::Process) -> bool {
    let name = process.name().to_string_lossy().to_ascii_lowercase();
    process.thread_kind().is_none() && name.starts_with("java")
}

/// A game somebody has started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Found {
    pub process: Process,
    /// The most memory Java may take for it.
    pub memory_mb: u32,
}

/// The game that runs in the folder `game`, whoever started it.
pub(crate) fn runs_in(game: &Path) -> Option<Found> {
    run_in(&[game]).pop()?
}

/// The game that runs in each of these folders, whoever started it.
pub(crate) fn run_in(games: &[impl AsRef<Path>]) -> Vec<Option<Found>> {
    let mut found = vec![None; games.len()];
    // What a program was started with takes long to ask for, so only Java is asked.
    let Some(mut system) = look(ProcessesToUpdate::All, ProcessRefreshKind::nothing()) else {
        return found;
    };
    let all = system
        .processes()
        .values()
        .filter(|process| is_java(process));
    let javas: Vec<Pid> = all.map(|process| process.pid()).collect();
    if javas.is_empty() {
        return found;
    }
    let what = ProcessRefreshKind::nothing()
        .with_cwd(UpdateKind::Always)
        .with_cmd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&javas), true, what);
    let whole = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let games: Vec<_> = games.iter().map(|game| whole(game.as_ref())).collect();
    for process in javas.iter().filter_map(|pid| system.process(*pid)) {
        let command = process.cmd();
        let mut words = command.iter();
        let told = words
            .find(|word| *word == "--gameDir")
            .and_then(|_| words.next());
        let told = told.map(|told| whole(Path::new(told)));
        let here = process.cwd().map(whole);
        let at = games
            .iter()
            .position(|game| told.as_ref() == Some(game) || here.as_ref() == Some(game));
        if let Some(at) = at {
            let process = Process {
                pid: process.pid().as_u32(),
                born: process.start_time(),
            };
            // Java that isn't told takes a quarter of the computer's.
            let memory_mb = given_mb(command).unwrap_or_else(|| (computer_mb() / 4) as u32);
            found[at] = Some(Found { process, memory_mb });
        }
    }
    found
}

/// The most memory a command lets Java take, in MB. The last word on it counts.
fn given_mb(command: &[OsString]) -> Option<u32> {
    let mut words = command.iter().rev();
    let limit = words.find_map(|word| word.to_str()?.strip_prefix("-Xmx"))?;
    let number = limit.trim_end_matches(|last: char| last.is_ascii_alphabetic());
    let unit = match &limit[number.len()..] {
        "k" | "K" => 1 << 10,
        "m" | "M" => 1 << 20,
        "g" | "G" => 1 << 30,
        "t" | "T" => 1 << 40,
        _ => 1,
    };
    let bytes = number.parse::<u64>().ok()?.checked_mul(unit)?;
    u32::try_from(bytes / MB).ok()
}

/// Whether a program with one of these names runs. They are in small letters,
/// and Linux keeps only the first fifteen.
pub(crate) fn is_open(names: &[&str]) -> bool {
    let Some(system) = look(ProcessesToUpdate::All, ProcessRefreshKind::nothing()) else {
        return false;
    };
    system.processes().values().any(|process| {
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        names.contains(&name.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_known_by_its_number_and_its_start() {
        let me = Process::of(std::process::id()).unwrap();
        assert!(me.is_alive());
        assert!(me.memory_mb().is_some());
        let another = Process {
            born: me.born - 60,
            ..me
        };
        assert!(!another.is_alive());
        assert!(computer_mb() > 256);
    }

    #[test]
    fn a_command_says_how_much_memory_a_game_was_given() {
        let given = |command: &str| {
            let words: Vec<OsString> = command.split(' ').map(OsString::from).collect();
            given_mb(&words)
        };
        assert_eq!(given("java -Xmx10240M -Xms1G net.Main"), Some(10240));
        assert_eq!(given("java -Xmx2G -Dkey=1 -Xmx6g net.Main"), Some(6144));
        assert_eq!(given("java -Xmx4294967296 net.Main"), Some(4096));
        assert_eq!(given("java -Xms2G net.Main"), None);
    }
}
