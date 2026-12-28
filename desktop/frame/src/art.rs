//! The pictures the screens show.

use std::{borrow::Cow, fs, path::Path};

/// Those that are files on this computer, each named in full.
#[derive(Default)]
pub struct Art {
    #[cfg(feature = "sample")]
    sample: crate::sample::Pictures,
}

impl Art {
    pub fn new() -> Self {
        Self::default()
    }

    /// With those of the design's data that are packed into the program.
    #[cfg(feature = "sample")]
    pub fn with(mut self, pack: &'static [u8]) -> Self {
        self.sample.pack(pack);
        self
    }
}

impl moru_ui::Files for Art {
    fn read(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        #[cfg(feature = "sample")]
        if let Some(content) = self.sample.read(path)? {
            return Ok(Some(content));
        }
        if !Path::new(path).is_absolute() {
            return Ok(None);
        }
        Ok(Some(Cow::Owned(fs::read(path)?)))
    }
}
