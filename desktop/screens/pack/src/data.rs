//! A pack and all there is to it: its translations, mods, worlds, screenshots and settings.

mod game;
mod settings;
mod translation;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::SharedString;
pub use moru_frame::ByName;
use moru_frame::{
    Both, Closing, Far, Folder, NoCurseForge, Seen, Site, Translating, Wanted, starting,
};
use serde::Deserialize;

pub use self::{game::*, settings::*, translation::*};
pub use crate::versions::data::*;

/// What a pack's page wants to know, and what can be asked for on it.
pub trait Source: 'static {
    fn pack(&self, id: &str) -> Arc<Pack>;
    /// What there is to add to the pack, once [`Act::FindOffers`] has looked for it.
    fn offers(&self, id: &str, kind: Kind) -> Arc<Offers>;
    /// What its settings can be set to.
    fn choices(&self, id: &str) -> Arc<Choices>;
    /// What can be done here at all.
    fn can(&self) -> Can;
    /// The versions it has. They are looked for with [`Act::FindVersions`].
    fn versions(&self, id: &str) -> Arc<Versions>;
    /// What going to this version would change; [`Act::PlanVersion`] finds it out.
    fn plan(&self, id: &str, version: &str) -> Planned;
    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, id: &str, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    #[default]
    Mods,
    Shaders,
    ResourcePacks,
    DataPacks,
}

impl Kind {
    pub const ALL: [Self; 4] = [
        Self::Mods,
        Self::Shaders,
        Self::ResourcePacks,
        Self::DataPacks,
    ];

    /// Whether a file of this name can be one of them.
    pub fn takes(self, file: &Path) -> bool {
        file.extension().is_some_and(|ending| {
            ending.eq_ignore_ascii_case("zip")
                || (self == Self::Mods && ending.eq_ignore_ascii_case("jar"))
        })
    }
}

/// Whether something speaks the player's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speech {
    /// So much of it, in percent.
    Translated(u8),
    Untranslated,
    /// There is nothing to read in it.
    Wordless,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Content {
    pub id: SharedString,
    pub name: SharedString,
    pub version: SharedString,
    pub author: Both,
    pub size_kb: u32,
    pub enabled: bool,
    /// None as long as nobody has read what there is to read in it.
    #[serde(rename = "words")]
    pub speech: Option<Speech>,
    pub icon: Option<SharedString>,
    /// Mods that don't start without this one.
    #[serde(default)]
    pub needed_by: Vec<SharedString>,
    /// A newer version, if there is one.
    #[serde(default)]
    pub update: Option<SharedString>,
    /// The version of the pack that brings this newer version along.
    #[serde(default)]
    pub comes_with: Option<SharedString>,
    /// Added by the person; the pack itself doesn't have it.
    #[serde(default)]
    pub mine: bool,
    /// moru itself put it there, and keeps it up to date.
    #[serde(default)]
    pub by_moru: bool,
    /// The version the pack has, where this one was changed alone.
    #[serde(default)]
    pub pack_version: Option<SharedString>,
    #[serde(default)]
    pub problem: Option<Both>,
    /// Where a data pack applies, what a resource pack changes.
    #[serde(default)]
    pub note: Option<Both>,
    /// It brings blocks or items, and a world that is opened without it loses them.
    #[serde(default)]
    pub has_things: bool,
}

/// Something on a site that fits the pack.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Offer {
    pub id: SharedString,
    pub name: SharedString,
    pub author: SharedString,
    pub about: Both,
    pub downloads: u64,
    pub version: SharedString,
    pub size_kb: u32,
    #[serde(rename = "words")]
    pub speech: Option<Speech>,
    pub icon: Option<SharedString>,
    /// What comes with it because it needs it, as far as that is known beforehand.
    pub needs: Vec<SharedString>,
    pub installed: bool,
    /// It is on its way into the pack.
    #[serde(default)]
    pub coming: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    /// Where they are.
    pub site: Site,
    /// Whether there is another site to look at.
    pub has_choice: bool,
    pub list: Vec<Offer>,
    pub state: State,
    /// Once it has failed, and wasn't Modrinth.
    pub why: Option<NoCurseForge>,
}

/// What is being done to the pack's content.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Work {
    #[default]
    None,
    Updating {
        done: usize,
        total: usize,
        name: SharedString,
        from: SharedString,
        to: SharedString,
        percent: u8,
    },
    /// The worlds, before these mods go.
    BackingUp {
        mods: Vec<SharedString>,
        done_mb: u32,
        total_mb: u32,
    },
    /// Done, and can still be taken back.
    Updated(Vec<SharedString>),
    Failed {
        name: SharedString,
        version: SharedString,
        details: SharedString,
    },
}

/// What was just added, and how it speaks.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub name: SharedString,
    pub with: Vec<SharedString>,
    /// How much of it speaks the player's language, in percent, where that is known.
    pub translated: Option<u8>,
    /// Another one that has no translation yet: its id and name.
    pub untranslated: Option<(SharedString, SharedString)>,
}

/// What can be done at all: not everything is there on every computer, or in every version of moru.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// Choose among the translations on moru.gg: not before it has answered.
    pub choose: bool,
    /// Looks over the game's screens.
    pub check: bool,
    /// Translates with one's own AI: the pack, one of its mods, a map.
    pub translate: bool,
    pub translate_mod: bool,
    pub translate_map: bool,
    pub make_shortcut: bool,
}

/// What of a pack is still being read, or couldn't be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub contents: [State; 4],
    /// Whether there is something newer than its mods.
    pub newer: State,
    pub worlds: State,
    pub screenshots: State,
    pub translations: State,
    /// Whether Mangchi is in it, and which one.
    pub settings: State,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pack {
    pub id: SharedString,
    /// It isn't there any more, only somebody is still on its page.
    #[serde(skip)]
    pub is_gone: bool,
    pub name: SharedString,
    /// Its name in the player's language, where it has one.
    pub local_name: Option<SharedString>,
    /// Who made it.
    #[serde(default)]
    pub author: SharedString,
    pub loader_name: SharedString,
    pub loader_version: SharedString,
    pub minecraft: SharedString,
    pub version: SharedString,
    /// What somebody has read of that when he came, where its site calls it something else.
    #[serde(default)]
    pub version_read: Option<SharedString>,
    /// The version there is by now, if there is a newer one.
    pub newer: Option<SharedString>,
    /// How far its first version is, as long as there is nothing yet that could be played.
    #[serde(skip)]
    pub coming: Option<Far>,
    /// In minutes, wherever that was. None for one that nobody has played yet.
    #[serde(skip)]
    pub played_for: Option<u32>,
    #[serde(skip)]
    pub last_played: Option<Played>,
    pub art: Option<SharedString>,
    pub icon: Option<SharedString>,
    /// The other launcher it belongs to, which alone can throw it away.
    #[serde(default)]
    pub launcher: Option<SharedString>,
    /// Put together by the person: there is nobody else's choice of mods to keep to.
    #[serde(default)]
    pub own: bool,
    #[serde(skip)]
    pub game: Game,
    /// How far it is with closing, once it was asked to.
    #[serde(skip)]
    pub closing: Option<Closing>,
    /// The world or the server the game went straight into.
    #[serde(skip)]
    pub place: Option<SharedString>,
    /// Nobody has signed in here who could play it without the official launcher.
    #[serde(skip)]
    pub offers_sign_in: bool,
    #[serde(skip)]
    pub reading: Reading,

    #[serde(default)]
    pub languages: Languages,
    /// moru's own mod shows its translations in the game: at once, and without another file in the pack.
    #[serde(skip)]
    pub by_mod: bool,
    /// A mod that is translated by itself would take the place of the translation that is in the game.
    #[serde(skip)]
    pub only_whole: bool,
    /// When they are seen there.
    #[serde(skip)]
    pub seen: Seen,
    /// The translation somebody makes of it here, as long as it isn't through.
    #[serde(default)]
    pub translating: Option<Translating>,
    /// The last one got through, and what came of it is worth a look.
    #[serde(skip)]
    pub has_result: bool,
    /// Who could go on with that at once while its own AI does no more for now.
    #[serde(skip)]
    pub other_ai: Option<OtherAi>,
    /// The best translation there is for it on moru.gg, or what came of putting one in. None where there is none, and as long
    /// as nobody knows.
    #[serde(skip)]
    pub gift: Option<Gift>,
    /// None for one that is on a site, which moru.gg knows without its name here.
    #[serde(skip)]
    pub by_name: Option<ByName>,
    /// There are worlds younger than the translation, and it has to go into each of them.
    #[serde(skip)]
    pub has_new_worlds: bool,
    /// How much of it would be Korean with what is offered, where that can be known before it is here.
    pub with_offer: Option<u8>,
    pub translations: Vec<Translation>,
    /// The one that is applied.
    pub chosen: Option<SharedString>,
    /// The original stands beside it in the game. None where that can't be had.
    pub side_by_side: Option<bool>,
    /// How much of it speaks the player's language, in percent, counted in the pack itself.
    #[serde(default)]
    pub translated: Option<u8>,
    /// None as long as nobody has counted.
    #[serde(flatten)]
    pub numbers: Option<Numbers>,
    /// None as long as nobody has counted.
    #[serde(default)]
    pub lines: Option<Counted>,
    /// They are being counted anew, as something may be different by now.
    #[serde(skip)]
    pub counts_again: bool,
    /// Nobody could count them.
    #[serde(skip)]
    pub is_uncounted: bool,
    /// None once there is nothing left to translate, or while nobody knows.
    pub estimate: Option<Estimate>,
    #[serde(skip)]
    pub checking: Option<Checking>,
    /// None where it can't be in there, or the pack brings it along.
    #[serde(skip)]
    pub mangchi: Option<Mangchi>,
    /// Why the last start had to do without it.
    #[serde(skip)]
    pub without_mangchi: Option<SharedString>,

    /// Where one was last, that first.
    pub recent: Vec<Recent>,
    pub worlds: Vec<World>,
    pub servers: Vec<Server>,
    #[serde(skip)]
    pub world_work: WorldWork,
    #[serde(skip)]
    pub backups: Option<Backups>,
    /// The world that was just thrown away and can be had back.
    #[serde(skip)]
    pub removed_world: Option<World>,
    /// The newest first.
    pub screenshots: Vec<Screenshot>,
    /// What can stand behind its name.
    #[serde(default)]
    pub backdrops: Vec<Backdrop>,
    #[serde(skip)]
    pub settings: Settings,

    /// How many mods there are by the names of their files, before anybody has listed them.
    #[serde(skip)]
    pub mod_files: Option<usize>,
    // Hundreds of them, which stay the same while everything else changes.
    #[serde(skip)]
    pub mods: Arc<Vec<Content>>,
    #[serde(skip)]
    pub shaders: Arc<Vec<Content>>,
    #[serde(skip)]
    pub resource_packs: Arc<Vec<Content>>,
    #[serde(skip)]
    pub data_packs: Arc<Vec<Content>>,
    #[serde(skip)]
    pub work: Work,
    #[serde(skip)]
    pub added: Option<Added>,
}

impl Pack {
    /// Whether its game is still there a while after it was asked to close.
    pub fn stays(&self) -> bool {
        self.closing == Some(Closing::Stays)
    }

    /// Whether worlds lose blocks or items when these mods go. As long as nobody has looked for worlds, there may be some.
    pub fn may_harm_worlds<'c>(&self, mods: impl IntoIterator<Item = &'c Content>) -> bool {
        let has_worlds = self.reading.worlds == State::Looking || !self.worlds.is_empty();
        let mut mods = mods.into_iter();
        has_worlds && mods.any(|content| content.has_things && content.enabled)
    }

    /// The mods that don't start without this one, and those that don't start without them.
    pub fn needing(&self, id: &str) -> Vec<&Content> {
        let mods = self.mods.iter().filter(|content| content.id == id);
        let mut names: Vec<&SharedString> = mods.flat_map(|content| &content.needed_by).collect();
        let mut all: Vec<&Content> = Vec::with_capacity(names.len());
        let mut at = 0;
        while let Some(name) = names.get(at).copied() {
            at += 1;
            for content in self.mods.iter().filter(|content| content.name == *name) {
                if content.id != id && all.iter().all(|had| had.id != content.id) {
                    all.push(content);
                    names.extend(&content.needed_by);
                }
            }
        }
        all
    }

    /// The translation that is applied.
    pub fn translation(&self) -> Option<&Translation> {
        self.translations
            .iter()
            .find(|translation| Some(&translation.id) == self.chosen.as_ref())
    }

    /// How much of it speaks the player's language, in percent, as far as anybody knows.
    pub fn percent(&self) -> Option<u8> {
        self.translated.or_else(|| self.translation()?.translated)
    }

    /// Whether whoever made the pack has settled on this, so that the pack may break when it is changed alone.
    pub fn is_fixed(&self, content: &Content) -> bool {
        !self.own && !content.mine && !content.by_moru
    }

    /// There is no mod in it yet, and so nothing to translate.
    pub fn has_nothing(&self) -> bool {
        let has_lines = self.lines.is_some_and(|lines| lines.all > 0);
        self.mods.is_empty() && self.state(Kind::Mods) == State::Here && !has_lines
    }

    pub fn content(&self, kind: Kind) -> &[Content] {
        match kind {
            Kind::Mods => &self.mods,
            Kind::Shaders => &self.shaders,
            Kind::ResourcePacks => &self.resource_packs,
            Kind::DataPacks => &self.data_packs,
        }
    }

    pub fn content_mut(&mut self, kind: Kind) -> &mut Vec<Content> {
        Arc::make_mut(match kind {
            Kind::Mods => &mut self.mods,
            Kind::Shaders => &mut self.shaders,
            Kind::ResourcePacks => &mut self.resource_packs,
            Kind::DataPacks => &mut self.data_packs,
        })
    }

    /// Whether what there is of `kind` was read yet.
    pub fn state(&self, kind: Kind) -> State {
        self.reading.contents[kind as usize]
    }

    /// How many there are of `kind`. None where nobody knows: before it was read, or when it couldn't be.
    pub fn count(&self, kind: Kind) -> Option<usize> {
        let count = self.content(kind).len();
        (count > 0 || self.state(kind) == State::Here).then_some(count)
    }

    /// The same for the number alone, which is known sooner.
    pub fn total(&self, kind: Kind) -> Option<usize> {
        let by_name = self.mod_files.filter(|_| kind == Kind::Mods);
        self.count(kind).or(by_name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Somebody has come to its page: what is in it may have changed since the last time.
    Open,
    Enable(Kind, Vec<SharedString>, bool),
    Remove(Kind, Vec<SharedString>),
    /// Stops backing up the worlds, and the mods stay as they are.
    KeepMods,
    /// One place up or down in the order resource packs apply in.
    Move(SharedString, bool),
    /// Looks for something to add, by these words.
    FindOffers(Kind, SharedString),
    /// The same on this site, and there from now on.
    FindOn(Site, Kind, SharedString),
    Add(Kind, SharedString),
    /// Files from the computer.
    AddFiles(Kind, Vec<PathBuf>),
    /// Has a mod translated that nobody has translated yet.
    TranslateMod(SharedString),
    Update(SharedString),
    /// All that nobody else has settled on.
    UpdateAll,
    /// Back to the version the pack has.
    BackToPack(SharedString),
    CancelUpdate,
    UndoUpdate,
    DismissAdded,

    Play,
    /// Goes straight into a world or onto a server.
    PlayIn(SharedString),
    /// Asks the game to close, or keeps it from starting.
    StopGame,
    /// Ends the game with everything in it that isn't saved. Whoever wants that was asked before.
    ForceStop,
    /// Puts right what made the game end, and starts it again.
    FixAndPlay,
    /// Opens the page where the official launcher is.
    GetLauncher,
    /// Has the official launcher play it this time.
    PlayOfficially,
    /// Signs somebody in with Microsoft, and starts it then.
    SignIn,
    /// Opens this page of a maker of graphics cards.
    OpenPage(SharedString),
    Duplicate,
    OpenFolder(Folder),

    FindVersions,
    /// Finds out what its maker writes about a version, and how large it is.
    LookIntoVersion(SharedString),
    /// Finds out what going to this version would change.
    PlanVersion(SharedString),
    /// Nobody waits for that any more.
    StopPlanning,
    /// Goes there: `down` says how, where one's worlds may not come along.
    ChangeVersion {
        to: SharedString,
        down: Option<Down>,
        /// Has what is new in it translated as well.
        translate: bool,
    },
    CancelChange,
    RetryChange,
    /// Back to how everything was before the last change.
    TakeBackChange(Back),
    /// Puts away how the last change ended.
    EndChange,
    /// Finds out what a file is that was dropped on the pack.
    LookAtFile(PathBuf),
    ForgetFile,
    /// Makes a pack of its own from it.
    InstallFile,

    /// Has this picture behind the pack's name.
    Show(Behind),
    PauseTranslating,
    /// Signs in once more to the AI that translates it.
    SignInAgain,
    /// Lets another AI go on with it.
    GoOnWith(SharedString),
    /// What came of the last translation is at hand when its page opens.
    ShowResult,
    /// The next translation of it is into this language.
    TranslateInto(SharedString),
    /// Counts its lines once more.
    CountAgain,
    /// Lets the translation go on that was paused.
    GoOnTranslating,
    /// Asks moru.gg for one by the name the pack has here.
    FindByName,
    /// Puts the best translation into the pack.
    Apply,
    /// Puts it into the worlds that were made after it.
    PutIntoWorlds,
    /// Takes it out again: everything is as it was before.
    TakeOut,
    /// Applies one of the translations.
    Choose(SharedString),
    SideBySide(bool),
    /// Puts moru's own mod into the pack, or takes it out.
    ShowInGame(bool),
    /// Somebody has read that it couldn't be put in.
    PutAside,
    /// Gets a look over the game's screens ready.
    PrepareCheck,

    ImportWorld(PathBuf),
    /// Has the map's words translated.
    TranslateMap(SharedString),
    BackUp(SharedString),
    /// Then a world that was to go back to another one stays as it is, too.
    StopBackup,
    /// Lists the backups of a world.
    LookAtBackups(SharedString),
    /// Has the world whose backups are listed as it was in this one.
    Restore(SharedString),
    DuplicateWorld(SharedString),
    /// Into the trash.
    RemoveWorld(SharedString),
    UndoRemoveWorld,

    SetMemory(Wanted),
    /// None, here and below: the one that all packs have.
    SetJava(Option<PathBuf>),
    SetAccount(Option<SharedString>),
    Start(starting::Way),
    /// Another loader, or another version of it.
    ChangeLoader(SharedString, SharedString),
    /// Without a name it is in none.
    SetGroup(SharedString),
    MakeShortcut,
    /// The pack with all its worlds, into the trash.
    RemovePack,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_ending() {
        let takes = |kind: Kind| {
            ["Create.jar", "pack.ZIP", "readme.txt", "jar"].map(|file| kind.takes(Path::new(file)))
        };
        assert_eq!(takes(Kind::Mods), [true, true, false, false]);
        assert_eq!(takes(Kind::Shaders), [false, true, false, false]);
    }

    #[test]
    fn worlds_nobody_has_looked_for_may_lose_something() {
        let mut packs = crate::sample::Sample::default();
        let pack = packs.pack_mut(crate::sample::CRAFT);
        let mut content = pack.mods[0].clone();
        content.has_things = true;
        assert!(pack.may_harm_worlds([&content]));
        pack.worlds.clear();
        assert!(!pack.may_harm_worlds([&content]));
        pack.reading.worlds = State::Looking;
        assert!(pack.may_harm_worlds([&content]));
        // Nothing of it is in any world.
        content.has_things = false;
        assert!(!pack.may_harm_worlds([&content]));
        (content.has_things, content.enabled) = (true, false);
        assert!(!pack.may_harm_worlds([&content]));
    }

    #[test]
    fn what_needs_a_mod_goes_with_it() {
        let mut packs = crate::sample::Sample::default();
        let pack = packs.pack_mut(crate::sample::HASTURIAN);
        let mods = pack.content_mut(Kind::Mods);
        mods.truncate(5);
        let names: Vec<_> = mods.iter().map(|content| content.name.clone()).collect();
        // The first is needed by the second, that one by the third, and that one by the first again.
        for (at, by) in [vec![1], vec![2], vec![0], vec![], vec![0]]
            .iter()
            .enumerate()
        {
            mods[at].needed_by = by.iter().map(|by: &usize| names[*by].clone()).collect();
        }
        let ids: Vec<_> = mods.iter().map(|content| content.id.clone()).collect();
        let needing = |at: usize| -> Vec<_> {
            let all = pack.needing(&ids[at]);
            all.iter().map(|content| content.name.clone()).collect()
        };
        assert_eq!(needing(0), names[1..3]);
        assert_eq!(needing(3), [""; 0]);
        assert_eq!(needing(4), names[..3]);
    }
}
