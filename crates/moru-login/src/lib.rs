//! What signing in to anything takes: a PKCE pair, the page on this computer
//! that a browser comes back to, the waiting for a device code, and the
//! operating system's keychain for what comes of it.

use std::fmt;

pub mod callback;
pub mod device;
pub mod pkce;
pub mod secret;

/// Why the browser or the code brought nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The site only accepts this exact callback port and it is taken.
    PortInUse {
        port: u16,
    },
    Denied(String),
    Timeout(String),
    /// A callback address that is not on this computer.
    Invalid(String),
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse { port } => write!(
                f,
                "port {port} is in use, and the provider only accepts this exact callback port"
            ),
            Self::Denied(reason) => write!(f, "sign-in refused: {reason}"),
            Self::Timeout(what) => write!(f, "timed out: {what}"),
            Self::Invalid(reason) | Self::Io(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
