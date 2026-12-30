//! Where packs and mods are looked for, and the choice between the two beside a title.

use gpui::{App, Div, ParentElement, Styled, Window, div, px};
use moru_ui::chip;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Site {
    #[default]
    Modrinth,
    CurseForge,
}

impl Site {
    pub const ALL: [Self; 2] = [Self::Modrinth, Self::CurseForge];

    /// The same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Modrinth => "Modrinth",
            Self::CurseForge => "CurseForge",
        }
    }
}

/// `choose` gets the one that isn't `on`.
pub fn sites(on: Site, choose: impl Fn(Site, &mut Window, &mut App) + Clone + 'static) -> Div {
    let chips = Site::ALL.map(|site| {
        let choose = choose.clone();
        chip(site.name(), site.name(), site == on).on_click(move |_, window, cx| {
            if site != on {
                choose(site, window, cx);
            }
        })
    });
    div().flex().flex_none().gap(px(6.)).children(chips)
}
