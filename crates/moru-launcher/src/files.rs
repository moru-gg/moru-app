//! Writing files so that a reader sees the old one or the new one, never half
//! of either, names from outside that stay in their folder, and whole folders.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use moru_core::archive::is_safe_name;
use rayon::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::Error;

/// How long a file that somebody has open is waited for.
const PATIENCE: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(100);

/// What is `\\?\C:\a` to Windows once links are followed is `C:\a` to the
/// game, to Java and to the Explorer.
pub fn plain(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_owned();
    };
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).into(),
    }
}

/// Where `name`, out of a list or an archive, is in `folder`.
pub(crate) fn inside(folder: &Path, name: &str) -> Result<PathBuf, Error> {
    if name.is_empty() || !is_safe_name(name) {
        return Err(Error::unreadable(name, "it leads out of its folder"));
    }
    Ok(folder.join(name))
}

/// That `name` is the name of one file or folder.
pub(crate) fn single(name: &str) -> Result<&str, Error> {
    if name.is_empty() || name == "." || name.contains(['/', '\\']) || !is_safe_name(name) {
        return Err(Error::unreadable(name, "not a name for a file"));
    }
    Ok(name)
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|error| Error::file(path, error))
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
    json(&read(path)?, &path.display().to_string())
}

/// `what` names it in the error.
pub(crate) fn json<T: DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T, Error> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|error| Error::unreadable(what, error))
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<(), Error> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| Error::unreadable(path.display().to_string(), error))?;
    write(path, &bytes)
}

/// A name beside `path` that nobody else writes to.
pub(crate) fn part(path: &Path) -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let mut name = OsString::from(path);
    name.push(format!(".{}-{count}.part", std::process::id()));
    name.into()
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    let part = part(path);
    fs::write(&part, bytes)
        .and_then(|()| rename(&part, path))
        .map_err(|error| {
            let _ = fs::remove_file(&part);
            Error::file(path, error)
        })
}

/// On Windows a file that somebody looks into, such as a virus scanner, can
/// be neither moved nor replaced for that moment.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut left = PATIENCE;
    loop {
        match fs::rename(from, to) {
            Err(error) if is_held(&error) && !left.is_zero() => {
                std::thread::sleep(PAUSE);
                left = left.saturating_sub(PAUSE);
            }
            done => return done,
        }
    }
}

fn is_held(error: &io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    cfg!(windows)
        && (error.kind() == io::ErrorKind::PermissionDenied
            || error.raw_os_error() == Some(SHARING_VIOLATION))
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path).map_err(|error| Error::file(path, error))
}

/// Every file below `folder`, by its way from there with `/` between the
/// names, sorted. What cannot be read is left out.
pub(crate) fn all_in(folder: &Path) -> Vec<String> {
    fn look(folder: &Path, above: &str, links: &mut Vec<PathBuf>, all: &mut Vec<String>) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            let path = entry.path();
            let name = format!("{above}{name}");
            if kind.is_symlink() && path.is_dir() {
                // Somebody keeps this folder elsewhere, or it leads back here.
                let Ok(real) = path.canonicalize() else {
                    continue;
                };
                if links.contains(&real) || folder.starts_with(&real) {
                    continue;
                }
                links.push(real);
                look(&path, &(name + "/"), links, all);
            } else if kind.is_dir() {
                look(&path, &(name + "/"), links, all);
            } else {
                all.push(name);
            }
        }
    }
    let mut all = Vec::new();
    // Where it really is: a link that leads back says that, too.
    if let Ok(folder) = folder.canonicalize() {
        look(&folder, "", &mut Vec::new(), &mut all);
    }
    all.sort_unstable();
    all
}

/// Copies the files of `from` for which `wanted` says so, by their way from
/// there, without a second copy of their bytes where the disk can do that.
pub(crate) fn copy_folder(
    from: &Path,
    to: &Path,
    wanted: &(dyn Fn(&str) -> bool + Sync),
) -> Result<(), Error> {
    copy_folder_with(from, to, wanted, &|_, _| Ok(()))
}

/// The same, where `each` hears after every file how many are there and how
/// many there will be. Nothing more is copied once it fails.
pub(crate) fn copy_folder_with(
    from: &Path,
    to: &Path,
    wanted: &(dyn Fn(&str) -> bool + Sync),
    each: &(dyn Fn(u32, u32) -> Result<(), Error> + Sync),
) -> Result<(), Error> {
    fs::create_dir_all(to).map_err(|error| Error::file(to, error))?;
    let mut all = all_in(from);
    all.retain(|name| wanted(name));
    let (done, of) = (AtomicU32::new(0), all.len() as u32);
    all.par_iter().try_for_each(|name| {
        copy(&from.join(name), &to.join(name))?;
        each(done.fetch_add(1, Ordering::Relaxed) + 1, of)
    })
}

/// A copy that can be written to without changing the first.
pub(crate) fn copy(from: &Path, to: &Path) -> Result<(), Error> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    if clone(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| Error::file(to, error))
}

/// A copy that also says when the first was written.
pub(crate) fn copy_with_time(from: &Path, to: &Path) -> Result<(), Error> {
    copy(from, to)?;
    same_time(from, to)
}

/// Lets `to` say that it was written when `from` was.
pub(crate) fn same_time(from: &Path, to: &Path) -> Result<(), Error> {
    let written = |path: &Path| {
        let written = path.metadata().and_then(|found| found.modified());
        written.map_err(|error| Error::file(path, error))
    };
    let first = written(from)?;
    if written(to)? == first {
        return Ok(());
    }
    let times = fs::FileTimes::new().set_modified(first);
    let file = fs::OpenOptions::new().write(true).open(to);
    // One that may only be read keeps the time of the copy.
    file.and_then(|file| file.set_times(times)).or(Ok(()))
}

/// Two files that share their bytes until one changes, where the disk can.
/// There is none at `to` yet.
#[cfg(unix)]
pub(crate) fn clone(from: &Path, to: &Path) -> io::Result<()> {
    reflink_copy::reflink(from, to)
}

/// Only a Dev Drive can, and there Windows clones by itself when it copies.
#[cfg(not(unix))]
pub(crate) fn clone(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Moves a file or a folder, to another disk as well. There is nothing at
/// `to` yet.
pub(crate) fn move_to(from: &Path, to: &Path) -> Result<(), Error> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    match rename(from, to) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() != io::ErrorKind::CrossesDevices => {
            return Err(Error::file(from, error));
        }
        Err(_) => {}
    }
    let part = part(to);
    let is_folder = from.is_dir();
    let copied = if is_folder {
        copy_folder(from, &part, &|_| true)
    } else {
        copy(from, &part)
    };
    let done = copied.and_then(|()| rename(&part, to).map_err(|error| Error::file(to, error)));
    if let Err(error) = done {
        let _ = remove(&part);
        return Err(error);
    }
    remove(from).map_err(|error| Error::file(from, error))
}

/// A file or a folder with all that is in it.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match path.symlink_metadata() {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_copied_as_far_as_it_is_wanted() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("from");
        for name in ["b.txt", "a/c.txt", "a/b/d.txt"] {
            write(&from.join(name), name.as_bytes()).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&from, from.join("a/back")).unwrap();
        assert_eq!(all_in(&from), ["a/b/d.txt", "a/c.txt", "b.txt"]);
        let to = folder.path().join("to");
        copy_folder(&from, &to, &|name| !name.starts_with("a/b/")).unwrap();
        assert_eq!(all_in(&to), ["a/c.txt", "b.txt"]);
        write(&to.join("b.txt"), b"other").unwrap();
        assert_eq!(read(&from.join("b.txt")).unwrap(), b"b.txt");
        assert_eq!(all_in(&folder.path().join("nowhere")), [""; 0]);
    }
}
