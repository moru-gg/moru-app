//! The person's own folders, wherever he has them and whatever they are
//! called in his language.

use std::fs;
use std::path::{Path, PathBuf};

struct Folder {
    /// In the list of folders Windows keeps.
    #[cfg_attr(not(windows), expect(dead_code))]
    windows: &'static str,
    /// In `user-dirs.dirs` on Linux.
    linux: &'static str,
    usual: &'static str,
}

const DOWNLOADS: Folder = Folder {
    windows: "{374DE290-123F-4565-9164-39C4925E467B}",
    linux: "XDG_DOWNLOAD_DIR=",
    usual: "Downloads",
};
const DESKTOP: Folder = Folder {
    windows: "Desktop",
    linux: "XDG_DESKTOP_DIR=",
    usual: "Desktop",
};

/// Where a browser puts what it downloads.
pub fn downloads_folder() -> Option<PathBuf> {
    find(&DOWNLOADS)
}

pub(crate) fn desktop_folder() -> Option<PathBuf> {
    find(&DESKTOP)
}

/// Where a system shows the shortcuts of programs to somebody.
pub fn shortcut_folders() -> Vec<PathBuf> {
    let all = desktop_folder().into_iter();
    #[cfg(windows)]
    let all = all.chain(moved("Programs"));
    all.collect()
}

fn find(which: &Folder) -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(folder) = moved(which.windows) {
        return Some(folder);
    }
    let home = std::env::home_dir().filter(|home| home.is_absolute())?;
    if cfg!(all(unix, not(target_os = "macos"))) {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let config = config.filter(|config| config.is_absolute());
        let config = config.unwrap_or_else(|| home.join(".config"));
        let text = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        if let Some(folder) = named(&text, which.linux, &home) {
            return Some(folder);
        }
    }
    Some(home.join(which.usual))
}

/// Many have theirs on another disk, or in OneDrive.
#[cfg(windows)]
fn moved(name: &str) -> Option<PathBuf> {
    let key = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
        .ok()?;
    let way = key.get_string(name).ok()?;
    let home = std::env::var("USERPROFILE").ok()?;
    let folder = PathBuf::from(way.replace("%USERPROFILE%", &home));
    folder.is_absolute().then_some(folder)
}

/// `XDG_DOWNLOAD_DIR="$HOME/다운로드"`
fn named(text: &str, name: &str, home: &Path) -> Option<PathBuf> {
    let mut lines = text.lines().map(str::trim);
    let value = lines.find_map(|line| line.strip_prefix(name))?;
    let value = value.trim_matches('"');
    let folder = match value.strip_prefix("$HOME/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(value),
    };
    folder.is_absolute().then_some(folder)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_a_name_in_the_language_of_its_owner() {
        let text = "# made by a program\nXDG_DESKTOP_DIR=\"$HOME/바탕화면\"\nXDG_DOWNLOAD_DIR=\"/data/받은 것\"\n";
        let home = Path::new("/home/u");
        let folder = |which: &Folder| named(text, which.linux, home);
        assert_eq!(folder(&DESKTOP), Some("/home/u/바탕화면".into()));
        assert_eq!(folder(&DOWNLOADS), Some("/data/받은 것".into()));
        assert_eq!(named("", DESKTOP.linux, home), None);
    }
}
