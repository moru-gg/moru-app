//! What stands around every screen: the window with its bar, where one can be in it, the language, and the way a screen
//! gets to its data.

mod art;
mod by_name;
pub mod closing;
pub mod curseforge;
mod desk;
mod far;
mod folder;
mod mangchi;
pub mod measure;
mod memory;
pub mod news;
#[cfg(feature = "shots")]
pub mod pace;
pub mod pack_menu;
pub mod parts;
mod pick;
#[cfg(feature = "proof")]
pub mod proof;
mod rail;
#[cfg(feature = "sample")]
mod sample;
mod scope;
mod seen;
mod shell;
#[cfg(feature = "shots")]
pub mod shots;
mod sites;
pub mod stage;
pub mod starting;
mod translating;
pub mod words;

use gpui::App;
use moru_ui::Tone;

pub use art::Art;
pub use by_name::{ByName, by_name};
pub use closing::Closing;
pub use curseforge::NoCurseForge;
pub use desk::{Desk, Said, Undo, say};
pub use far::{Far, Now, clock, lasting, size, speed};
pub use folder::Folder;
pub use mangchi::{Answer, AskMangchi, Offer, ask_mangchi, before_start, hammer, offer_mangchi};
pub use memory::{Memory, MemoryPanel, OfPack, Wanted};
pub use pick::{Pick, drop_area, handed, save_as};
pub use rail::{AmongSettings, Section, among_settings};
pub use scope::{say_it_is_kept, scope};
pub use seen::Seen;
pub use shell::{
    Account, Again, Bar, Newest, OnItsWay, Place, Renew, Router, Shell, Side, Tab, downloads_width,
    margin_of_packs,
};
pub use sites::{Site, sites};
pub use translating::{Going, Need, Translating, Wait};
pub use words::{Both, Language, Word, ago, follow, is_korean};

/// Makes everything ready that screens count on. Before the first window.
pub fn init(tone: Tone, language: Language, cx: &mut App) -> gpui::Result<()> {
    moru_ui::init(tone, cx)?;
    words::init(language, cx);
    shell::init(cx);
    #[cfg(feature = "proof")]
    proof::init(cx);
    Ok(())
}

/// Notes for the keys for trying how long it took until there was something to see. When a window is opened.
#[cfg(feature = "proof")]
pub fn note_opening(window: &gpui::Window) {
    window.on_next_frame(|_, cx| proof::opened(measure::age(), measure::memory(), cx));
}
