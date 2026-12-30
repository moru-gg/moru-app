//! Looking for something on one of the sites.

use moru_frame::{NoCurseForge, Site};
use moru_launcher::{self as launcher, Error};

use crate::{Engine, words};

/// The same site for the launcher.
pub(crate) fn there(site: Site) -> launcher::Site {
    match site {
        Site::Modrinth => launcher::Site::Modrinth,
        Site::CurseForge => launcher::Site::CurseForge,
    }
}

/// Why there is nothing from `site`. Of Modrinth there is only one thing to say, and the screens do.
pub(crate) fn why_nothing(site: Site, error: &Error) -> Option<NoCurseForge> {
    let why = || words::no_curseforge(error).unwrap_or(NoCurseForge::Silent);
    (site == Site::CurseForge).then(why)
}

impl Engine {
    pub(crate) fn is_open(&self, site: Site) -> bool {
        self.launcher.is_open(there(site))
    }

    /// Whether somebody who looks at `on` has another site to go to. CurseForge may have closed since he went there.
    pub(crate) fn has_choice(&self, on: Site) -> bool {
        on == Site::CurseForge || self.is_open(Site::CurseForge)
    }
}
