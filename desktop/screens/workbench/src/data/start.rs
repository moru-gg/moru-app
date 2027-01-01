//! A pack looked at, and what can be chosen before it begins.

use std::sync::Arc;

use gpui::SharedString;
use moru_accounts::data::Ai;
use moru_frame::{Both, ByName, Seen};
use serde::Deserialize;

use super::{Cost, MapFacts, MapWay, Pack, Problem, Span, Way};

#[derive(Clone, Debug, Deserialize)]
pub struct Check {
    pub pack: Arc<Pack>,
    /// `en_us`
    pub source: SharedString,
    pub target: SharedString,
    pub looked: Looked,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Looked {
    /// The events of `scan_selected`.
    Checking {
        done: usize,
        total: Option<usize>,
    },
    /// `pack_language`: it is in the language it would be translated into, or says none.
    Languages,
    /// The file of a modpack that isn't here yet, and only names so many of its mods.
    File {
        file: SharedString,
        mods: usize,
        /// They are on their way, and how far that is in percent.
        #[serde(default)]
        comes: Option<u8>,
        /// The pack they have become.
        #[serde(default)]
        installed: Option<SharedString>,
        #[serde(default)]
        problem: Option<Problem>,
    },
    /// `shared_map`: moru.gg has a translation that fits this map, whole or in part.
    SharedMap {
        shared: SharedMap,
        taking: bool,
        problem: Option<Problem>,
    },
    Nothing {
        why: Why,
        /// The translation of it that is through, if there is one.
        job: Option<SharedString>,
    },
    Failed {
        problem: Problem,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It was translated here.
    Translated,
    /// It was, but for so many lines.
    Left(usize),
    /// It came like that.
    Existing,
    /// 망치 shows what the pack doesn't have, and it could be translated anew.
    Shown,
    /// Nobody would have anything to read in it.
    Empty,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SharedMap {
    pub name: SharedString,
    pub version: Option<SharedString>,
    pub author: Option<SharedString>,
    pub exact: bool,
    pub lines: usize,
    pub of: usize,
    pub downloads: usize,
    pub way: Option<MapWay>,
}

// --- Before it begins ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Quick,
    Balanced,
    Best,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speech {
    Auto,
    Polite,
    Banmal,
    Hage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TermStyle {
    Auto,
    Translate,
    Transliterate,
}

/// What there is to translate, and what it takes.
#[derive(Clone, Debug, Deserialize)]
pub struct Start {
    pub pack: Arc<Pack>,
    pub source: SharedString,
    pub target: SharedString,
    /// What the pack is translated into otherwise, where somebody has chosen another language for this time.
    #[serde(default)]
    pub instead_of: Option<Instead>,
    /// Lines it would send.
    pub lines: usize,
    /// Lines an earlier translation has already: `previous_translation`.
    pub kept: usize,
    /// That one was for a part of what is wanted now, or for this very version, so the others aren't new.
    #[serde(default)]
    pub kept_part: bool,
    /// There are lines like that, and somebody has them translated all the same.
    #[serde(default)]
    pub anew: bool,
    /// Lines that are in the language already.
    pub existing: usize,
    /// Those of them that only 망치 shows, and that could be translated anew.
    #[serde(default)]
    pub shown: usize,
    /// Lines that are translated where the game can't read them. They are put in along with the others.
    #[serde(default)]
    pub mended: usize,
    /// Pictures that may have words.
    pub pictures: usize,
    /// Where somebody has counted all the pack has.
    #[serde(default)]
    pub all_pictures: Option<usize>,
    /// What nobody could read, which stays as it is in the game.
    #[serde(default)]
    pub lost: Vec<Lost>,
    /// Its mods and places, with what is left in each. Empty while the pack is still being read.
    pub units: Arc<[Unit]>,
    pub scope: Scope,
    /// Lines that are left out by themselves, since the game would never show them.
    #[serde(default)]
    pub unseen: usize,
    /// None while it is worked out what it takes; empty without an AI.
    pub offers: Option<Vec<Offer>>,
    pub chosen: Preset,
    pub slow: bool,
    /// All that could translate it.
    #[serde(default)]
    pub ais: Vec<OneAi>,
    /// What was asked about last on the page where one chooses what is translated.
    #[serde(default)]
    pub draft: Option<Draft>,
    /// Once the limit of a subscription is over it goes on by itself.
    #[serde(default)]
    pub goes_on: bool,
    #[serde(default)]
    pub ends: Ends,
    pub speech: Speech,
    pub terms: TermStyle,
    /// It only gives an earlier translation what that lacks, in the same words.
    #[serde(default)]
    pub is_rest: bool,
    /// A part of it would take the place of the translation that is in the game, so nobody chooses one.
    #[serde(default)]
    pub only_whole: bool,
    pub blocked: Option<Blocked>,
    /// The most the person lets a translation cost, in US dollars.
    pub limit: Option<f64>,
    /// Another translation goes first.
    #[serde(default)]
    pub queues: bool,
    /// This one is under way already.
    #[serde(default)]
    pub runs: bool,
    /// moru.gg has a translation that fits, for nothing.
    #[serde(default)]
    pub free: bool,
    /// Whether somebody wants moru.gg asked about it by its name. None where nobody has to.
    #[serde(skip)]
    pub by_name: Option<ByName>,
    pub problem: Option<Problem>,

    #[serde(default)]
    pub map: Option<MapFacts>,
    /// The ways a map can come out; none for a modpack.
    #[serde(default)]
    pub ways: Vec<Way>,
}

/// What an earlier translation doesn't have yet.
#[derive(Clone, Debug, Deserialize)]
pub struct Fresh {
    pub lines: usize,
    pub cost: Cost,
}

/// The language that gives way this once.
#[derive(Clone, Debug, Deserialize)]
pub struct Instead {
    pub language: SharedString,
    /// The game has a translation into it.
    pub is_in: bool,
}

/// What becomes of the translation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ends {
    /// It goes into the files of the game.
    #[default]
    PutIn,
    /// 망치 shows it, and when that is seen.
    Shown(Seen),
    /// It is only saved.
    Saved,
}

/// Text of a mod or a place that stays as it is.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Lost {
    pub name: SharedString,
    pub purpose: Purpose,
}

/// Why the button does nothing now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocked {
    NoAi,
    RoleAccount,
    Nothing,
    /// The disk is too full for what comes out of a map.
    NoRoom,
    /// It isn't known yet what it takes, or something else was chosen just now.
    Counting,
    Starting,
}

/// What lines are for, as the page of a pack sorts them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Whatever there is in the game, by its name and by what it says of itself.
    Things,
    Menus,
    Books,
    Quests,
    Scripts,
    /// Written in the code of mods. Only 망치 can show it.
    Code,
    Pictures,
}

/// A mod or a place in the pack, with the files that have text.
#[derive(Clone, Debug, Deserialize)]
pub struct Unit {
    pub ids: Vec<SharedString>,
    pub root: SharedString,
    pub name: Option<SharedString>,
    pub files: Vec<ScopeFile>,
}

/// The lines of a file that are for one thing. A language file has some for each.
#[derive(Clone, Debug, Deserialize)]
pub struct ScopeFile {
    pub path: SharedString,
    pub purpose: Purpose,
    pub lines: usize,
}

/// What is left out, and the way a map comes out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Scope {
    pub mods: Vec<SharedString>,
    pub purposes: Vec<Purpose>,
    pub files: Vec<SharedString>,
    pub way: Option<MapWay>,
}

/// A choice that isn't made yet.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Draft {
    pub scope: Scope,
    /// None while it is worked out.
    pub cost: Option<Cost>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Offer {
    pub preset: Preset,
    #[serde(default)]
    pub crew: Vec<CrewMember>,
    #[serde(default)]
    pub custom_roles: bool,
    pub minutes: Option<Span>,
    pub cost: Cost,
    /// The model that translates, by its name.
    pub model: SharedString,
    pub reads: Reads,
    /// In the provider's batches: about half the price, hours instead of minutes.
    pub slow: Option<Slow>,
    /// Its models can't see pictures.
    pub blind: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CrewMember {
    pub key: SharedString,
    pub id: SharedString,
    pub role: Both,
    pub ai: Both,
    pub model: SharedString,
    pub effort: Both,
    pub missing: bool,
}

/// What is read once more after it was translated.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reads {
    /// Only what seems off.
    Odd,
    /// Every line, by the model that settles the names too. None where those are two.
    All(Option<SharedString>),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Slow {
    pub minutes: Option<Span>,
    pub cost: Cost,
}

/// An AI that could translate it, connected or not.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OneAi {
    #[serde(flatten)]
    pub ai: Ai,
    /// What that takes, as far as it is known.
    #[serde(default)]
    pub cost: Option<Cost>,
}
