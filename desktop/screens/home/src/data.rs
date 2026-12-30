//! The packs of this computer, whichever launcher they are in.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{
    Both, Far, Folder, Side, Translating,
    pack_menu::{Holds, Memory},
    stage::{Art, Mark, Scene},
};
use serde::{Deserialize, Serialize};

/// What the first screen wants to know, and what can be asked for on it.
pub trait Source: 'static {
    fn library(&self) -> Arc<Library>;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

/// What comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    /// The one something was done with last.
    Work,
    /// The one with the most lines that aren't translated.
    Left,
    Name,
    /// The one played last.
    Played,
    /// The one that came here last.
    Added,
}

impl By {
    /// Those there are to choose from on a side.
    pub fn on(side: Side) -> [Self; 3] {
        match side {
            Side::Translate => [Self::Work, Self::Left, Self::Name],
            Side::Play => [Self::Played, Self::Added, Self::Name],
        }
    }
}

/// What was chosen on each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Orders {
    pub translate: By,
    pub play: By,
}

impl Default for Orders {
    fn default() -> Self {
        Self {
            translate: By::Work,
            play: By::Played,
        }
    }
}

impl Orders {
    pub fn on(self, side: Side) -> By {
        match side {
            Side::Translate => self.translate,
            Side::Play => self.play,
        }
    }

    pub fn put(&mut self, side: Side, by: By) {
        match side {
            Side::Translate => self.translate = by,
            Side::Play => self.play = by,
        }
    }
}

/// How large the cards are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CardSize {
    Small,
    #[default]
    Normal,
    Large,
}

impl CardSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Normal, Self::Large];

    /// The least one is wide, and the most there are beside each other: from there on they grow with the window.
    pub fn limits(self) -> (f32, usize) {
        match self {
            Self::Small => (128., 10),
            Self::Normal => (174., 7),
            Self::Large => (206., 6),
        }
    }

    /// The next one, or the same at the end.
    pub fn next(self, is_larger: bool) -> Self {
        match (self, is_larger) {
            (Self::Small, true) | (Self::Large, false) => Self::Normal,
            (_, true) => Self::Large,
            (_, false) => Self::Small,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    /// In no order: that is the screen's to keep while somebody looks at it.
    pub packs: Vec<Pack>,
    pub orders: Orders,
    pub card_size: CardSize,
    /// What packs are translated into: 「한국어」.
    pub language: Both,
    /// Whether it is still being found out which there are.
    pub looking: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pack {
    pub id: SharedString,
    pub name: SharedString,
    /// Its name in the player's language, if it has one.
    pub local_name: Both,
    pub icon: Option<Mark>,
    /// The picture of the page it was published on.
    pub cover: Option<Art>,
    /// What the pack shows behind its own main menu.
    pub menu: Option<Art>,
    /// The last one taken in it.
    pub screenshot: Option<Art>,
    /// Which of them is to stand for it.
    #[serde(skip)]
    pub behind: Behind,
    pub state: State,
    /// 「1.21.1 · Fabric」
    pub runs_on: SharedString,
    /// So many minutes ago it was played last. None if it never was.
    pub played: Option<u32>,
    /// The same of anything that was done with it: played, translated or brought here.
    pub worked: Option<u32>,
    /// When it came here, in milliseconds since 1970.
    pub added: u64,
    /// None as long as nobody has counted.
    pub spoken: Option<Spoken>,
    /// A translation of it that isn't through yet.
    pub translating: Option<Translating>,
    /// So many minutes ago the last one got through, as long as what came of it is worth a look.
    pub result: Option<u32>,
    /// One that people have shared and that would add something to it.
    pub offer: Option<Offer>,
    /// That one is on its way into the pack or out of it, or has only just gone in.
    pub puts: Option<Puts>,
    /// One of the groups that the person has made.
    pub group: Option<SharedString>,
    /// The launcher it is from, and what it is known by there.
    pub theirs: Option<Theirs>,
    /// Put together by the person, and not brought here from anywhere.
    pub is_own: bool,
    pub memory: Memory,
    pub holds: Holds,
}

/// How much of a pack can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Spoken {
    pub percent: u8,
    /// So many lines more could be.
    pub left: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Offer {
    /// How much of the pack could be read with it. None as long as nobody knows what is in it.
    pub percent: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Puts {
    In,
    Out,
    /// It is in there, and counted.
    Done,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Theirs {
    pub launcher: SharedString,
    pub place: SharedString,
    /// Whether moru could take it into its list. Nothing can be done with it before that.
    #[serde(default)]
    pub is_here: bool,
}

impl Pack {
    /// What it is known by from the moment it was found, also after moru has given it an id.
    pub fn key(&self) -> &SharedString {
        self.theirs
            .as_ref()
            .map_or(&self.id, |theirs| &theirs.place)
    }

    pub fn is_here(&self) -> bool {
        self.theirs.as_ref().is_none_or(|theirs| theirs.is_here)
    }

    /// Nothing of it could be played yet.
    pub fn is_coming(&self) -> bool {
        matches!(self.state, State::Updating { is_first: true, .. })
    }

    /// Whether its files can't be taken away or changed now.
    pub fn is_busy(&self) -> bool {
        !matches!(self.state, State::Ready | State::Trouble)
            || self.translating.is_some()
            || matches!(self.puts, Some(Puts::In | Puts::Out))
    }

    /// All that could be seen of it on a card, the best first. The last one is always there.
    pub fn faces(&self) -> impl Iterator<Item = Face> {
        let picture = |art: Option<Art>| art.map(|art| Face::Scene(Scene::Picture(art)));
        let menu = || picture(self.menu.clone());
        let screenshot = || {
            let art = self.screenshot.clone();
            art.map(|art| Face::Scene(Scene::Screenshot(art)))
        };
        let wanted = match &self.behind {
            Behind::Auto => None,
            Behind::Menu => menu(),
            Behind::Screenshot => screenshot(),
            Behind::Own(path) => picture(Some(Art {
                path: path.clone(),
                focus: (50., 50.),
            })),
        };
        let icon = self.icon.as_ref().map(|icon| Face::Icon(icon.path.clone()));
        // What people know a pack by, from its page or the launcher it is in, comes before what is only pretty.
        let all = [
            wanted,
            picture(self.cover.clone()),
            icon,
            menu(),
            screenshot(),
            Some(Face::Name),
        ];
        all.into_iter().flatten()
    }
}

/// What a card shows of its pack.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// All over it.
    Scene(Scene),
    /// In the middle of its own colours.
    Icon(SharedString),
    /// The letters it is known by.
    Name,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Behind {
    #[default]
    Auto,
    Menu,
    Screenshot,
    /// A picture the person has given it.
    Own(SharedString),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Ready,
    /// How far what it needs is, once anything of that is known.
    Starting(Option<Far>),
    /// For so long.
    Running(SharedString),
    Updating {
        far: Far,
        /// There is nothing to play before it is through.
        #[serde(default)]
        is_first: bool,
    },
    /// Its game ended badly the last time.
    Trouble,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Play(SharedString),
    /// Goes on with a translation that was paused.
    GoOn(SharedString),
    /// Has the last translation at hand for whoever comes to its place.
    Result(SharedString),
    /// Puts the translation in that people have shared.
    PutFree(SharedString),
    OpenFolder(SharedString, Folder),
    /// So many gigabytes for its game, or as many as others get.
    Memory(SharedString, Option<u32>),
    Duplicate(SharedString),
    /// Into the group of this name, or out of the one it is in.
    Group(SharedString, Option<SharedString>),
    /// Into the trash with its worlds.
    Remove(SharedString),
    /// Tries once more to take one into the list that another launcher has, by its place there.
    Link(SharedString),
    /// Somebody is back from another program, where packs may have come or gone.
    LookAgain,
    Order(Side, By),
    Size(CardSize),
}
