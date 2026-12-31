//! Why something did not work. The app says it in the person's language: it
//! looks up [`Error::code`] and fills in the fields. The `Display` text, the
//! code and some English, is for logs and bug reports.

use std::path::PathBuf;
use std::time::Duration;
use std::{fmt, io};

use moru_core::cause;

use crate::game::Trouble;
use crate::javas::Unfit;
use crate::sites::Site;

#[derive(Debug)]
pub enum Error {
    Cancelled,
    /// Nobody answered: no network, or the site is down.
    Offline {
        host: String,
    },
    /// Only the site with this file did not, however often it was asked.
    NoAnswer {
        file: String,
        host: String,
    },
    /// The site answered, and not with what was asked for.
    Refused {
        url: String,
        status: u16,
    },
    /// The site wants a longer pause than anyone waits for.
    Busy {
        host: String,
        retry_after: Duration,
    },
    /// What came is not the promised file, however often it was asked for.
    WrongFile {
        url: String,
    },
    /// An answer or a file this cannot make sense of.
    Unreadable {
        what: String,
        why: String,
    },
    /// There is no such version, or not for this game or this computer.
    NoVersion {
        what: String,
    },
    /// So many files of a pack its site doesn't list any more. `names` are what
    /// their projects are called, as far as it says.
    Gone {
        files: usize,
        names: Vec<String>,
    },
    /// The site only answers who has a key, and there is none.
    NoAccess {
        site: Site,
    },
    /// The site doesn't take the key moru has. It isn't asked again as long as
    /// moru runs.
    KeyRefused {
        site: Site,
    },
    /// The site has had too many questions, and still says so after the pauses
    /// it asked for.
    TooOften {
        site: Site,
    },
    /// Files that nobody has given us: the person has to get them from their
    /// own site.
    Blocked {
        files: usize,
    },
    /// The Java somebody chose for a pack cannot run its game.
    UnfitJava {
        has: u32,
        needs: u32,
        why: Unfit,
    },
    /// Java does not start with the arguments it was given, and what it says
    /// about them.
    JavaRefused {
        said: String,
    },
    /// Somebody gave a pack more than the computer has.
    TooMuchMemory {
        wants_mb: u32,
        has_mb: u32,
    },
    /// The person's own command, before the game or after it, ended badly.
    Errand {
        is_before: bool,
        /// None when it was ended or never began.
        code: Option<i32>,
        /// The last it said.
        said: String,
    },
    /// The pack is still on its way.
    Coming,
    /// The pack's folder is another launcher's, which has to change it, or it
    /// has to be copied first.
    Elsewhere,
    /// A program that puts a loader together did not get through.
    Installer {
        step: String,
        /// The last it said.
        output: String,
    },
    /// A game runs in this folder, and two in one break its worlds.
    Running {
        folder: PathBuf,
    },
    /// Another program has to be closed first: it would write over ours.
    Open {
        program: String,
    },
    DiskFull {
        folder: PathBuf,
        /// `None` when it ran full in the middle of something.
        need: Option<u64>,
        free: u64,
    },
    File {
        path: PathBuf,
        error: io::Error,
    },
}

impl Error {
    /// The name the app words it by.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Offline { .. } => "offline",
            Self::NoAnswer { .. } => "no-answer",
            Self::Refused { .. } => "refused",
            Self::Busy { .. } => "busy",
            Self::WrongFile { .. } => "wrong-file",
            Self::Unreadable { .. } => "unreadable",
            Self::NoVersion { .. } => "no-version",
            Self::Gone { .. } => "gone",
            Self::NoAccess { .. } => "no-access",
            Self::KeyRefused { .. } => "key-refused",
            Self::TooOften { .. } => "too-often",
            Self::Blocked { .. } => "blocked",
            Self::UnfitJava { .. } => "unfit-java",
            Self::JavaRefused { .. } => "java-refused",
            Self::TooMuchMemory { .. } => "too-much-memory",
            Self::Errand { .. } => "errand",
            Self::Coming => "coming",
            Self::Elsewhere => "elsewhere",
            Self::Installer { .. } => "installer",
            Self::Running { .. } => "running",
            Self::Open { .. } => "open",
            Self::DiskFull { .. } => "disk-full",
            Self::File { .. } => "file",
        }
    }

    /// What is wrong with the pack or its settings, for an error that did not
    /// let a game start. None for what may be over the next time.
    pub fn trouble(&self) -> Option<Trouble> {
        match self {
            Self::UnfitJava { needs, .. } => Some(Trouble::WrongJava {
                needs: Some(*needs),
            }),
            Self::TooMuchMemory { wants_mb, .. } => {
                Some(Trouble::TooMuchMemory { had_mb: *wants_mb })
            }
            Self::JavaRefused { said } => Some(Trouble::Refused { said: said.clone() }),
            Self::Errand {
                is_before: true,
                said,
                ..
            } => Some(Trouble::Command { said: said.clone() }),
            _ => None,
        }
    }

    /// Whether a site has said that there is no such thing.
    pub(crate) fn is_missing(&self) -> bool {
        matches!(self, Self::Refused { status: 404, .. })
    }

    /// Whether a site has said no to one file, or has something else under its
    /// name. One that is only down hasn't.
    pub(crate) fn is_no(&self) -> bool {
        match self {
            Self::Refused { status, .. } => (400..500).contains(status),
            Self::WrongFile { .. } | Self::Blocked { .. } => true,
            _ => false,
        }
    }

    pub(crate) fn file(path: impl Into<PathBuf>, error: io::Error) -> Self {
        let path = path.into();
        if matches!(
            error.kind(),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
        ) {
            return Self::DiskFull {
                folder: path.parent().map_or_else(PathBuf::new, PathBuf::from),
                need: None,
                free: 0,
            };
        }
        Self::File { path, error }
    }

    pub(crate) fn unreadable(what: impl Into<String>, why: impl fmt::Display) -> Self {
        Self::Unreadable {
            what: what.into(),
            why: why.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.code())?;
        match self {
            Self::Cancelled => f.write_str("stopped"),
            Self::Offline { host } => write!(f, "{host} did not answer"),
            Self::NoAnswer { file, host } => {
                write!(f, "{file}: {host} did not answer, and others did")
            }
            Self::Refused { url, status } => write!(f, "HTTP {status} for {url}"),
            Self::Busy { host, retry_after } => {
                write!(f, "{host} asks to wait {} s", retry_after.as_secs())
            }
            Self::WrongFile { url } => write!(f, "{url} is not the promised file"),
            Self::Unreadable { what, why } => write!(f, "{what}: {why}"),
            Self::NoVersion { what } => write!(f, "there is no {what}"),
            Self::Gone { files, names } => {
                write!(f, "{files} files are gone, of {}", names.join(", "))
            }
            Self::NoAccess { site } => write!(f, "no key for {site:?}"),
            Self::KeyRefused { site } => write!(f, "{site:?} doesn't take the key"),
            Self::TooOften { site } => write!(f, "{site:?} was asked too often"),
            Self::Blocked { files } => write!(f, "{files} files have to be got by hand"),
            Self::UnfitJava { has, needs, why } => {
                write!(
                    f,
                    "Java {has} was chosen, and the game needs {needs}: {why:?}"
                )
            }
            Self::JavaRefused { said } => write!(f, "Java does not start: {said}"),
            Self::TooMuchMemory { wants_mb, has_mb } => {
                write!(f, "{wants_mb} MB wanted, the computer has {has_mb}")
            }
            Self::Errand {
                is_before,
                code,
                said,
            } => {
                let when = if *is_before { "before" } else { "after" };
                write!(f, "the command {when} the game ended with ")?;
                match code {
                    Some(code) => write!(f, "{code}: {said}"),
                    None => write!(f, "nothing: {said}"),
                }
            }
            Self::Coming => f.write_str("it is not all here yet"),
            Self::Elsewhere => f.write_str("its folder is another launcher's"),
            Self::Installer { step, output } => write!(f, "{step} failed: {output}"),
            Self::Running { folder } => write!(f, "a game runs in {}", folder.display()),
            Self::Open { program } => write!(f, "{program} is open"),
            Self::DiskFull { folder, need, free } => {
                write!(f, "{}: {free} bytes free", folder.display())?;
                need.map_or(Ok(()), |need| write!(f, ", {need} needed"))
            }
            Self::File { path, error } => {
                write!(f, "{}: {}", path.display(), cause::cause(error))
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { error, .. } => Some(error),
            _ => None,
        }
    }
}
