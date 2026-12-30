//! Where the files a screen names come from: the icons are in the program, everything else is asked for.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

use crate::icon::Icon;

/// The fonts, one file for each weight: DirectWrite and the Linux renderer both set a variable font in one weight only.
pub(crate) fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../fonts/Pretendard-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Pretendard-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Pretendard-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Pretendard-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/JetBrainsMono-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/JetBrainsMono-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Galmuri9.ttf")),
    ]
}

/// Reads the files that aren't part of the design: covers, screenshots, the icons of mods.
pub trait Files: Send + Sync + 'static {
    fn read(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;
}

pub struct Assets<F>(pub F);

impl<F: Files> AssetSource for Assets<F> {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Icon::ALL.iter().find(|icon| icon.path() == path) {
            Some(icon) => Ok(Some(Cow::Borrowed(icon.bytes()))),
            None => self.0.read(path),
        }
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
