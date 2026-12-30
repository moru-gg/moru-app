//! The computer: in the words version files have for it, and what each system
//! needs when a game is started.

use std::env::consts;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arch {
    X64,
    X86,
    Arm64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
    /// `10.0.26100` on Windows. No list asks for the version of the others.
    pub windows: Option<String>,
}

impl Platform {
    pub fn here() -> Self {
        Self {
            os: match consts::OS {
                "windows" => Os::Windows,
                "macos" => Os::Mac,
                _ => Os::Linux,
            },
            arch: match consts::ARCH {
                "aarch64" => Arch::Arm64,
                "x86" => Arch::X86,
                _ => Arch::X64,
            },
            windows: windows(),
        }
    }

    pub(crate) fn os_name(&self) -> &'static str {
        match self.os {
            Os::Windows => "windows",
            Os::Mac => "osx",
            Os::Linux => "linux",
        }
    }

    pub(crate) fn is_arch(&self, name: &str) -> bool {
        match name {
            // Mojang's own launcher takes it for every Intel processor. It is
            // where the arguments against CVE-2026-114938 are.
            "x86" => self.arch != Arch::Arm64,
            "x86_64" | "amd64" => self.arch == Arch::X64,
            "arm64" | "aarch64" => self.arch == Arch::Arm64,
            _ => false,
        }
    }

    /// What `${arch}` is in the names of old natives.
    pub(crate) fn bits(&self) -> &'static str {
        if self.arch == Arch::X86 { "32" } else { "64" }
    }
}

#[cfg(windows)]
fn windows() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let major = key.get_u32("CurrentMajorVersionNumber").ok()?;
    let minor = key.get_u32("CurrentMinorVersionNumber").ok()?;
    let build = key.get_string("CurrentBuildNumber").ok()?;
    Some(format!("{major}.{minor}.{build}"))
}

#[cfg(not(windows))]
fn windows() -> Option<String> {
    None
}

/// For programs that would open a console on Windows.
#[cfg(windows)]
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

/// Lets a program live on when moru ends.
#[cfg(unix)]
pub(crate) fn on_its_own(command: &mut tokio::process::Command, _: &Path) {
    command.process_group(0);
}

#[cfg(windows)]
pub(crate) fn on_its_own(command: &mut tokio::process::Command, program: &Path) {
    const DETACHED: u32 = 0x0000_0008;
    const OWN_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED | OWN_GROUP);
    // On a laptop with two graphics cards Java gets the slow one. Whoever set
    // this himself knows better.
    let name = program.to_string_lossy();
    let key = r"Software\Microsoft\DirectX\UserGpuPreferences";
    if let Ok(key) = windows_registry::CURRENT_USER.create(key)
        && key.get_string(&*name).is_err()
    {
        let _ = key.set_string(&*name, "GpuPreference=2;");
    }
}

/// `arguments` as Java will understand them. On Windows it reads them in the
/// system's old code page, and a folder whose name does not exist there goes
/// by the short name Windows has for it.
#[cfg(not(windows))]
pub(crate) fn said(_: &[&Path], arguments: Vec<String>) -> Vec<String> {
    arguments
}

#[cfg(windows)]
pub(crate) fn said(folders: &[&Path], mut arguments: Vec<String>) -> Vec<String> {
    let page = code_page();
    for folder in folders {
        let Some(short) = short_for(folder, &page) else {
            continue;
        };
        let name = folder.to_string_lossy();
        for argument in &mut arguments {
            if argument.contains(&*name) {
                *argument = argument.replace(&*name, &short);
            }
        }
    }
    arguments
}

/// `program`, a Java, by a name it understands: the rest of itself it looks
/// for beside the one it was started by.
#[cfg(not(windows))]
pub(crate) fn started_as(program: &Path) -> PathBuf {
    program.to_owned()
}

#[cfg(windows)]
pub(crate) fn started_as(program: &Path) -> PathBuf {
    let folder = program.parent();
    let folder = folder.and_then(|folder| short_for(folder, &code_page()));
    match (folder, program.file_name()) {
        (Some(folder), Some(name)) => Path::new(&folder).join(name),
        _ => program.to_owned(),
    }
}

#[cfg(windows)]
fn code_page() -> String {
    let page = windows_registry::LOCAL_MACHINE
        .open(r"SYSTEM\CurrentControlSet\Control\Nls\CodePage")
        .and_then(|key| key.get_string("ACP"));
    page.unwrap_or_default()
}

/// The short name of a folder, where the code page needs it and has it.
#[cfg(windows)]
fn short_for(folder: &Path, page: &str) -> Option<String> {
    let is_there = |name: &str| is_in_code_page(name, page);
    let needs_it = !is_there(&folder.to_string_lossy());
    needs_it
        .then(|| short_name(folder))
        .flatten()
        .filter(|short| is_there(short))
}

/// Nothing in Rust asks Windows for it without unsafe code, but its command
/// line does.
#[cfg(windows)]
fn short_name(folder: &Path) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let system = std::env::var_os("SystemRoot")?;
    let output = std::process::Command::new(Path::new(&system).join(r"System32\cmd.exe"))
        .raw_arg("/d /u /c for %I in (.) do @echo %~sfI")
        .current_dir(folder)
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    let units: Vec<u16> = output
        .stdout
        .as_chunks()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    let name = String::from_utf16(&units).ok()?.trim().to_owned();
    Path::new(&name).is_absolute().then_some(name)
}

/// Whether Windows can write `text` in the code page with this number.
#[cfg(any(windows, test))]
fn is_in_code_page(text: &str, page: &str) -> bool {
    if text.is_ascii() || page == "65001" {
        return true;
    }
    let label = match page {
        "932" => "shift_jis".to_owned(),
        "936" => "gbk".to_owned(),
        "950" => "big5".to_owned(),
        page => format!("windows-{page}"),
    };
    encoding_rs::Encoding::for_label(label.as_bytes())
        .is_some_and(|encoding| !encoding.encode(text).2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_only_good_where_the_code_page_has_its_letters() {
        let folder = r"C:\Users\홍길동\moru";
        assert!(is_in_code_page(folder, "949"));
        assert!(!is_in_code_page(folder, "1252"));
        assert!(!is_in_code_page(folder, "932"));
        assert!(is_in_code_page(folder, "65001"));
        assert!(is_in_code_page(r"C:\Users\Jürgen", "1252"));
        assert!(!is_in_code_page(r"C:\Users\さくら™", "1252"));
        assert!(is_in_code_page(r"C:\Users\plain", ""));
    }
}
