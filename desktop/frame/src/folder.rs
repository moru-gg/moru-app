//! The folders of a pack that people look for, and the menu that opens them.

use gpui::{App, SharedString};
use moru_ui::{Icon, Item};

use crate::words::Word;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Folder {
    /// The one that all the others are in.
    #[default]
    Game,
    Mods,
    Config,
    Saves,
    ResourcePacks,
    Screenshots,
    Logs,
}

impl Folder {
    pub const ALL: [Self; 7] = [
        Self::Game,
        Self::Mods,
        Self::Config,
        Self::Saves,
        Self::ResourcePacks,
        Self::Screenshots,
        Self::Logs,
    ];

    /// What the game calls it. Nothing for its own.
    pub fn name(self) -> &'static str {
        match self {
            Self::Game => "",
            Self::Mods => "mods",
            Self::Config => "config",
            Self::Saves => "saves",
            Self::ResourcePacks => "resourcepacks",
            Self::Screenshots => "screenshots",
            Self::Logs => "logs",
        }
    }

    pub fn say(self, cx: &App) -> SharedString {
        match self {
            Self::Game => Word("게임 폴더", "Game folder"),
            Self::Mods => Word("모드", "Mods"),
            Self::Config => Word("모드 설정", "Mod settings"),
            Self::Saves => Word("월드", "Worlds"),
            Self::ResourcePacks => Word("리소스팩", "Resource packs"),
            Self::Screenshots => Word("스크린샷", "Screenshots"),
            Self::Logs => Word("게임 기록", "Game logs"),
        }
        .say(cx)
    }

    /// The lines of a menu, which tell `open` the one that was taken.
    pub fn menu(open: impl Fn(Self, &mut App) + Clone + 'static, cx: &App) -> Vec<Item> {
        let mut items = vec![Self::Game.line(open.clone(), cx), Item::line()];
        items.extend(Self::inside(open, cx));
        items
    }

    /// The same without the game's own.
    pub fn inside(open: impl Fn(Self, &mut App) + Clone + 'static, cx: &App) -> Vec<Item> {
        let [_, inside @ ..] = Self::ALL;
        let line = |folder: Self| folder.line(open.clone(), cx).value(folder.name());
        inside.map(line).into()
    }

    fn line(self, open: impl Fn(Self, &mut App) + 'static, cx: &App) -> Item {
        Item::new(self.say(cx), move |_, cx| open(self, cx)).icon(Icon::Folder)
    }
}
