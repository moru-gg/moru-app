//! What the screen wants to know, and what can be asked for on it.

mod advanced;
pub use advanced::{Advanced, Assignment, Billing, Model, Role, Tune, Tuning};

use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui::SharedString;
use moru_frame::{
    Both, Language,
    starting::{Way, Ways},
};

pub trait Source: 'static {
    fn settings(&self) -> Arc<Settings>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub game: Game,
    pub java: Java,
    /// What only somebody who knows about it changes is unfolded.
    pub shows_all: bool,
    /// None as long as what translates isn't there.
    pub translating: Option<Translating>,
    pub advanced: Advanced,
    pub files: Files,
    pub program: Program,
}

/// How modpacks start that have no settings of their own. Memory is in MB everywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// None: as much as the mods of each need.
    pub memory: Option<u32>,
    /// What Java takes right away.
    pub least_memory: Option<u32>,
    /// What the packs here come to while nobody says how much: the least and the most of them.
    pub automatic: Option<(u32, u32)>,
    pub computer: Option<Computer>,
    /// Their window, and what only experts change.
    pub ways: Ways,
    /// moru's own window is closed while a game runs.
    pub closes_moru: bool,
    /// Packs get Mangchi without a question. None where nobody is asked.
    pub puts_mangchi: Option<bool>,
    /// The packs that have settings of their own.
    pub own: Arc<[Own]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Computer {
    pub memory: u32,
    /// So much a game can have and the rest still runs.
    pub spare: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub id: SharedString,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub memory: Option<OwnMemory>,
    pub others: Vec<Also>,
}

/// How much one pack gets, against what all of them do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnMemory {
    /// As much as its mods need.
    ByMods,
    Megabytes(u32),
}

/// What a pack can have of its own beside its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Also {
    Window,
    Java,
    Arguments,
    Before,
    After,
    Variables,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Java {
    /// One for each number a version of the game asks for, the newest first.
    pub uses: Arc<[Use]>,
    /// They are being looked for.
    pub is_looking: bool,
}

/// Which Java runs the versions of the game that ask for this number.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub number: u32,
    /// The first and the last of those versions; empty where there is no end.
    pub versions: (SharedString, SharedString),
    /// The one moru gets.
    pub ours: Ours,
    /// Whether that one is used, and none of the others.
    pub uses_ours: bool,
    /// Those somebody has put on this computer that run them.
    pub others: Vec<Here>,
    /// The chosen one isn't there any more; until it is back, moru's own is used.
    pub is_gone: bool,
}

/// moru's own Java with a number.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Ours {
    /// It comes with the first pack that needs it.
    #[default]
    Not,
    /// Out of 100.
    Coming(u8),
    Here {
        program: SharedString,
        version: SharedString,
        tried: Option<Tried>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    /// Where its program is, by which it is known.
    pub program: SharedString,
    /// `Eclipse Adoptium 21.0.4`
    pub name: SharedString,
    pub is_used: bool,
    /// It is made for 32 bits, and no game gets by with what that leaves it.
    pub is_narrow: bool,
    /// It lies where moru doesn't look, and somebody has pointed it out.
    pub is_pointed_out: bool,
    pub tried: Option<Tried>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tried {
    /// It is being started.
    Now,
    Runs(Duration),
    /// With the raw reason.
    Fails(SharedString),
}

/// What new translations go by.
#[derive(Clone, Debug, PartialEq)]
pub struct Translating {
    /// Into which language, among `languages`.
    pub into: Option<usize>,
    pub languages: Arc<[Both]>,
    /// The model that translates. None as long as no AI is connected.
    pub ai: Option<SharedString>,
    pub care: Care,
    /// None for a language that has only one.
    pub speech: Option<Speech>,
    pub names: Names,
    pub budget: Budget,
    /// It is looked on moru.gg first whether somebody has translated the pack.
    pub looks_first: bool,
    /// A finished one is put into the game.
    pub puts_in: bool,
    /// It goes on by itself once the AI's limit is over.
    pub goes_on: bool,
    /// A finished one is put on moru.gg.
    pub shares: bool,
    /// Under the name of somebody who can take it back.
    pub is_named: bool,
    pub share_mods: bool,
    pub propose_terms: bool,
    pub report_errors: bool,
    pub report_untranslatable: bool,
    /// The ids of mods that new translations leave out.
    pub skips: Arc<[SharedString]>,
}

/// The most one translation may cost, in the money that prices are said in here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// None: what was said before it began.
    pub limit: Option<u32>,
    /// The least and the most it can be set to.
    pub bounds: (u32, u32),
    /// Where it stands at first when somebody wants to set it himself.
    pub first: u32,
}

/// How somebody is spoken to in Korean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speech {
    #[default]
    Automatic,
    Polite,
    Casual,
    /// 하게체, which was offered once and is only shown to whom has it.
    Familiar,
}

/// How a name is written that nobody has translated before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Names {
    #[default]
    Automatic,
    /// What it means.
    Meaning,
    /// How it sounds.
    Sound,
}

/// How carefully it is translated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Care {
    Fast,
    #[default]
    Even,
    Best,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub translations: Option<SharedString>,
    /// Where the packs are.
    pub folder: SharedString,
    /// None as long as nobody has counted.
    pub room: Option<Room>,
    /// Nothing can be written there.
    pub is_locked: bool,
    /// What can go is being deleted.
    pub is_freeing: bool,
    /// The folder is on its way to another place.
    pub moving: Option<Moving>,
    /// Why it is still where it was, after somebody wanted it elsewhere.
    pub not_moved: Option<Both>,
    /// What was thrown away and can be had back. None as long as nobody has looked.
    pub trash: Option<Trash>,
    /// Where the other launchers on this computer have their packs.
    pub launchers: Arc<[Elsewhere]>,
    pub limits: Limits,
}

/// What is in it goes by itself after thirty days.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trash {
    /// Packs, worlds and translations, what went last first.
    pub things: Arc<[Thrown]>,
    /// So many mods and other single files, and what they take. Most of them are what an update has replaced: back beside
    /// the new one it would keep the game from starting.
    pub files: (usize, u64),
    pub is_emptying: bool,
}

/// What would go for good.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    pub packs: usize,
    /// Those in the packs too.
    pub worlds: usize,
    pub translations: usize,
    pub files: usize,
}

impl Trash {
    pub fn count(&self) -> Lost {
        let none = Lost {
            files: self.files.0,
            ..Lost::default()
        };
        self.things
            .iter()
            .fold(none, |all, thing| match &thing.what {
                Thing::Pack { worlds } => Lost {
                    packs: all.packs + 1,
                    worlds: all.worlds + worlds,
                    ..all
                },
                Thing::World { .. } => Lost {
                    worlds: all.worlds + 1,
                    ..all
                },
                Thing::Translation { .. } => Lost {
                    translations: all.translations + 1,
                    ..all
                },
            })
    }

    pub fn bytes(&self) -> u64 {
        self.files.1 + self.things.iter().map(|thing| thing.bytes).sum::<u64>()
    }

    pub fn is_empty(&self) -> bool {
        self.things.is_empty() && self.files.0 == 0
    }
}

/// A pack, a world or a translation that was thrown away.
#[derive(Clone, Debug, PartialEq)]
pub struct Thrown {
    /// By which it is known.
    pub id: SharedString,
    pub name: SharedString,
    pub what: Thing,
    pub bytes: u64,
    /// So many minutes ago.
    pub ago: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    /// With so many worlds in it.
    Pack { worlds: usize },
    /// Of the pack with this name. It has no place to come back to as long as the pack is in here too.
    World {
        pack: SharedString,
        is_pack_here: bool,
    },
    /// Of a pack, with so many lines that somebody has changed himself.
    Translation { by_hand: usize },
}

/// A folder with packs of another launcher.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Elsewhere {
    /// The launcher. Empty for a folder that somebody has pointed out and that has no packs in it.
    pub name: SharedString,
    /// How many of them aren't here.
    pub packs: usize,
    pub folder: SharedString,
    /// What somebody has pointed out for it to be found.
    pub pointed_out: Option<SharedString>,
}

/// How files come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// In MB a second. None: as fast as it goes.
    pub speed: Option<u32>,
    /// How many of them at once. None: as many as the network takes.
    pub at_once: Option<u32>,
}

/// In bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub packs: u64,
    /// The game, the mods and the Javas that packs have in common.
    pub shared: u64,
    /// What can go, as no pack needs it any more.
    pub spare: u64,
    pub free: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moving {
    pub to: SharedString,
    /// Out of 100. None as long as it isn't known.
    pub done: Option<u8>,
}

/// moru itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub version: SharedString,
    pub notifies: Option<bool>,
    /// Where it writes down what goes wrong. Nothing as long as there is no such file.
    pub logs: SharedString,
    /// One that is here and can take this one's place.
    pub newest: Option<SharedString>,
    /// moru.gg has said that there is none newer than this. Not every moru asks, and not every question is answered.
    pub is_newest: bool,
    pub is_renewing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody looks at this part of it: what takes long to find out is found out now.
    Look(moru_frame::Section),

    SetMemory(Option<u32>),
    SetLeastMemory(Option<u32>),
    Start(Way),
    CloseMoru(bool),
    /// Without a question, or not before somebody was asked.
    PutMangchi(bool),
    ShowAll(bool),

    /// The packs that need this number are played with this one, or with the one moru gets.
    UseJava(u32, Option<SharedString>),
    /// One that lies somewhere else.
    PointOutJava(PathBuf),
    ForgetJava(SharedString),
    LookForJavas,
    TryJava(SharedString),
    GetJava(u32),
    StopGettingJava(u32),
    RemoveJava(SharedString),

    TranslateInto(usize),
    TranslateWith(Care),
    Speak(Speech),
    WriteNames(Names),
    SetBudget(Option<u32>),
    LookFirst(bool),
    PutIn(bool),
    GoOn(bool),
    Share(bool),
    ShareMods(bool),
    ProposeTerms(bool),
    ReportErrors(bool),
    ReportUntranslatable(bool),
    LookAdvanced,
    ReconnectModel(SharedString),
    SetRole(Role, Option<SharedString>),
    SetRoleEffort(Role, Option<SharedString>),
    SetFallbacks(Role, Vec<SharedString>),
    ResetRoles,
    Tune(Tune),
    ResetTuning,
    /// New translations leave this mod out, or don't any more.
    Skip(SharedString),
    SkipNoMore(SharedString),

    OpenFolder,
    OpenTranslations,
    /// One of another launcher's.
    OpenThere(SharedString),
    /// Where moru writes down what it does.
    OpenLogs,
    MoveFolder(PathBuf),
    StopMoving,
    FreeUp,
    /// Something out of the trash, to where it was.
    BringBack(SharedString),
    /// For good. Only after somebody was asked.
    EmptyTrash,
    LookIn(PathBuf),
    ForgetFolder(SharedString),
    SetSpeed(Option<u32>),
    SetAtOnce(Option<u32>),

    SetLanguage(Language),
    Notify(bool),
    Renew,
}

impl Act {
    /// Whether it changes something that is kept from now on, and nothing else shows that it has been.
    pub fn is_kept(&self) -> bool {
        match self {
            Self::SetLeastMemory(_)
            | Self::CloseMoru(_)
            | Self::PutMangchi(_)
            | Self::UseJava(..)
            | Self::ForgetJava(_)
            | Self::TranslateInto(_)
            | Self::TranslateWith(_)
            | Self::Speak(_)
            | Self::WriteNames(_)
            | Self::SetBudget(_)
            | Self::LookFirst(_)
            | Self::PutIn(_)
            | Self::GoOn(_)
            | Self::Share(_)
            | Self::SetRole(..)
            | Self::SetRoleEffort(..)
            | Self::SetFallbacks(..)
            | Self::ResetRoles
            | Self::Tune(_)
            | Self::ResetTuning
            | Self::ShareMods(_)
            | Self::ProposeTerms(_)
            | Self::ReportErrors(_)
            | Self::ReportUntranslatable(_)
            | Self::Notify(_)
            | Self::Skip(_)
            | Self::SkipNoMore(_)
            | Self::ForgetFolder(_)
            | Self::SetSpeed(_)
            | Self::SetAtOnce(_) => true,
            // Said by what it is set with, or in the new language by who changes it.
            Self::SetMemory(_)
            | Self::SetLanguage(_)
            | Self::Start(_)
            | Self::Look(_)
            | Self::LookAdvanced
            | Self::ReconnectModel(_)
            | Self::ShowAll(_)
            | Self::PointOutJava(_)
            | Self::LookForJavas
            | Self::TryJava(_)
            | Self::GetJava(_)
            | Self::StopGettingJava(_)
            | Self::RemoveJava(_)
            | Self::OpenFolder
            | Self::OpenTranslations
            | Self::OpenThere(_)
            | Self::OpenLogs
            | Self::MoveFolder(_)
            | Self::StopMoving
            | Self::FreeUp
            | Self::BringBack(_)
            | Self::EmptyTrash
            | Self::LookIn(_)
            | Self::Renew => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_that_went_with_their_pack_are_counted_as_well() {
        let of = |what| Thrown {
            id: "1".into(),
            name: "A".into(),
            what,
            bytes: 1,
            ago: 1,
        };
        let trash = Trash {
            things: [
                of(Thing::Pack { worlds: 3 }),
                of(Thing::World {
                    pack: "B".into(),
                    is_pack_here: true,
                }),
                of(Thing::Pack { worlds: 0 }),
                of(Thing::Translation { by_hand: 12 }),
            ]
            .into(),
            files: (14, 100),
            is_emptying: false,
        };
        let lost = Lost {
            packs: 2,
            worlds: 4,
            translations: 1,
            files: 14,
        };
        assert_eq!((trash.count(), trash.bytes()), (lost, 104));
    }
}
