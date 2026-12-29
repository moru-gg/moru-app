//! What a line is for. Mostly its file says that. In a language file only its
//! key does, and every mod calls its keys as it likes; nearly all of them
//! follow the game's own: `item.…`, `block.…`, `gui.…`.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::archive;
use crate::handlers::{Handler, handler_for};
use crate::jar::code_text;
use crate::scanner::namespace_of;

/// How many parts of a key are looked at, besides the name of its mod.
const PARTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Items, blocks, creatures, effects and whatever else there is, by their
    /// names and by what they say of themselves.
    Things,
    Quests,
    Books,
    /// Screens, settings and messages.
    Menus,
    Scripts,
    /// Written in the code of a mod, where its language files don't reach.
    Code,
}

impl Purpose {
    pub const ALL: [Self; 6] = [
        Self::Things,
        Self::Quests,
        Self::Books,
        Self::Menus,
        Self::Scripts,
        Self::Code,
    ];
}

/// What a line stands for in the game, as far as its key tells that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Item,
    Block,
    Creature,
    Effect,
    Advancement,
    /// What something says of itself.
    About,
    Menu,
    Book,
    Quest,
    Script,
    Code,
    Other,
}

impl What {
    pub fn of(purpose: Purpose, key: &str) -> Self {
        match purpose {
            Purpose::Things => Self::thing(key),
            Purpose::Quests => Self::Quest,
            Purpose::Books => Self::Book,
            Purpose::Menus => Self::Menu,
            Purpose::Scripts => Self::Script,
            Purpose::Code => Self::Code,
        }
    }

    fn thing(key: &str) -> Self {
        let mut what = None;
        for part in key.split(['.', '/', ':']) {
            let part = part.to_ascii_lowercase();
            // `item.sword.tooltip2`, `ability.dash_description`
            let word = part.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
            let word = word.rsplit('_').next().unwrap_or(word);
            if matches!(
                word,
                "desc" | "description" | "flavor" | "flavour" | "info" | "lore" | "tooltip"
            ) {
                let of = what.filter(|what| *what == Self::Advancement);
                return of.unwrap_or(Self::About);
            }
            what = what.or(match &*part {
                "item" | "items" => Some(Self::Item),
                "block" | "blocks" | "tile" | "fluid" | "fluids" | "fluid_type" => {
                    Some(Self::Block)
                }
                "bee" | "boss" | "entities" | "entity" | "mob" | "profession" | "species"
                | "villager" => Some(Self::Creature),
                "abilities" | "ability" | "affix" | "attribute" | "attributes" | "effect"
                | "effects" | "enchantment" | "enchantments" | "modifier" | "modifiers"
                | "perk" | "perks" | "potion" | "power" | "powers" | "skill" | "skills"
                | "spell" | "spells" | "trait" | "traits" => Some(Self::Effect),
                // The files of advancements begin like this.
                "advancement" | "advancements" | "display" | "criteria" => Some(Self::Advancement),
                _ => None,
            });
        }
        what.unwrap_or(Self::Other)
    }
}

/// The file a line is in.
#[derive(Debug, Clone, Copy)]
pub struct File<'f> {
    kind: Handler,
    namespace: &'f str,
    /// Below the mod or the pack.
    path: &'f str,
    /// Its mod's, and not the pack's own.
    is_mod: bool,
}

impl<'f> File<'f> {
    /// The one at `path`, as a scan calls it: `mods/a.jar!/assets/a/lang/en_us.json`.
    pub fn at(path: &'f str, kind: Handler, namespace: &'f str) -> Self {
        let (archive, path) = archive::split_member(path).unwrap_or(("", path));
        Self {
            kind,
            namespace,
            path,
            is_mod: archive.starts_with("mods/"),
        }
    }

    /// The same of whom only the path is known. None where no text is read.
    pub fn by_path(path: &'f str) -> Option<Self> {
        let kind = handler_for(path)?;
        let namespace = namespace_of(path, kind).unwrap_or_default();
        Some(Self::at(path, kind, namespace))
    }

    /// What all of its lines are for but those in the code of a mod. None
    /// where the key says it.
    pub fn sole_purpose(self) -> Option<Purpose> {
        (self.kind != Handler::Language).then(|| self.purpose(""))
    }

    /// What its line `key` is for.
    pub fn purpose(self, key: &str) -> Purpose {
        if code_text::is_key(key) {
            return Purpose::Code;
        }
        match self.kind {
            Handler::FtbQuests
            | Handler::TheVaultQuest
            | Handler::BetterQuesting
            | Handler::Heracles => Purpose::Quests,
            Handler::Patchouli | Handler::TConstruct | Handler::Guide => Purpose::Books,
            Handler::KubeJsDisplayName => Purpose::Scripts,
            Handler::Datapack if self.path.contains("/function") => Purpose::Scripts,
            Handler::Datapack if self.path.contains("/dialog/") => Purpose::Menus,
            Handler::Datapack | Handler::Origins | Handler::PuffishSkills => Purpose::Things,
            Handler::Language => self.by_key(key),
            _ => Purpose::Menus,
        }
    }

    fn by_key(self, key: &str) -> Purpose {
        let parts = key
            .split(['.', '/', ':'])
            .take(PARTS)
            .filter(|part| !part.is_empty() && *part != self.namespace);
        for part in parts {
            let part = if part.bytes().any(|byte| byte.is_ascii_uppercase()) {
                Cow::Owned(part.to_ascii_lowercase())
            } else {
                Cow::Borrowed(part)
            };
            match &*part {
                "quest" | "quests" | "questline" | "chapter" | "chapter_group" => {
                    // What the windows of a mod for quests say.
                    let is_window = self.is_mod && self.namespace.contains("quest");
                    return if is_window {
                        Purpose::Menus
                    } else {
                        Purpose::Quests
                    };
                }
                "book" | "books" | "booklet" | "guidebook" | "handbook" | "lexicon" | "page"
                | "pages" | "ponder" => return Purpose::Books,
                part if is_thing(part) => return Purpose::Things,
                part if is_menu(part) => return Purpose::Menus,
                _ => {}
            }
        }
        // `mymod.not_enough_power`: a message, more often than not.
        Purpose::Menus
    }
}

fn is_thing(part: &str) -> bool {
    matches!(
        part,
        "ability"
            | "abilities"
            | "advancement"
            | "advancements"
            | "affix"
            | "aroma"
            | "attribute"
            | "attributes"
            | "augment"
            | "bee"
            | "biome"
            | "biomes"
            | "block"
            | "blocks"
            | "boss"
            | "bucket"
            | "chemical"
            | "class"
            | "classes"
            | "color"
            | "colors"
            | "creative_tab"
            | "creativetab"
            | "curio"
            | "curios"
            | "dimension"
            | "effect"
            | "effects"
            | "element"
            | "enchantment"
            | "enchantments"
            | "entities"
            | "entity"
            | "essence"
            | "filled_map"
            | "fluid"
            | "fluid_type"
            | "fluids"
            | "food"
            | "foods"
            | "gas"
            | "gem"
            | "gems"
            | "glyph"
            | "infuse_type"
            | "instrument"
            | "item"
            | "item_group"
            | "itemgroup"
            | "items"
            | "jukebox_song"
            | "loot"
            | "lore"
            | "material"
            | "materials"
            | "mob"
            | "modifier"
            | "modifiers"
            | "move"
            | "origin"
            | "origins"
            | "painting"
            | "perk"
            | "perks"
            | "pigment"
            | "potion"
            | "power"
            | "powers"
            | "profession"
            | "rarity"
            | "recipe"
            | "recipes"
            | "relic"
            | "ritual"
            | "rune"
            | "runes"
            | "skill"
            | "skills"
            | "slurry"
            | "species"
            | "spell"
            | "spells"
            | "stat"
            | "structure"
            | "structures"
            | "tag"
            | "tags"
            | "tooltip"
            | "tooltips"
            | "trait"
            | "traits"
            | "trim_material"
            | "trim_pattern"
            | "type"
            | "types"
            | "upgrade"
            | "upgrades"
            | "villager"
            | "weapon"
            | "weather"
    )
}

fn is_menu(part: &str) -> bool {
    matches!(
        part,
        "argument"
            | "arguments"
            | "autoconfig"
            | "button"
            | "buttons"
            | "categories"
            | "category"
            | "chat"
            | "cloth_config"
            | "command"
            | "commands"
            | "config"
            | "configs"
            | "configuration"
            | "container"
            | "controls"
            | "death"
            | "dialog"
            | "dialogs"
            | "dialogue"
            | "emi"
            | "filter"
            | "gamerule"
            | "gui"
            | "guis"
            | "help"
            | "hud"
            | "info"
            | "jade"
            | "jei"
            | "key"
            | "keybind"
            | "keybinding"
            | "keybinds"
            | "keys"
            | "label"
            | "loading"
            | "menu"
            | "menus"
            | "message"
            | "messages"
            | "mode"
            | "modes"
            | "modmenu"
            | "msg"
            | "multiplayer"
            | "notification"
            | "npc"
            | "option"
            | "options"
            | "overlay"
            | "rei"
            | "resourcepack"
            | "screen"
            | "screens"
            | "search"
            | "setting"
            | "settings"
            | "sound"
            | "sounds"
            | "status"
            | "subtitle"
            | "subtitles"
            | "text"
            | "title"
            | "toast"
            | "toasts"
            | "tutorial"
            | "ui"
            | "waila"
            | "warning"
            | "widget"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_says_what_its_line_is_for() {
        let of = |path, namespace, key| File::at(path, Handler::Language, namespace).purpose(key);
        let of_mod = "mods/a.jar!/assets/a/lang/en_us.json";
        for (namespace, key, purpose) in [
            ("create", "item.create.wrench.tooltip", Purpose::Things),
            ("create", "create.gui.item_filter.title", Purpose::Menus),
            ("create", "create.ponder.belt.text_1", Purpose::Books),
            ("create", "itemGroup.create.base", Purpose::Things),
            ("block", "block.gui.title", Purpose::Menus),
            ("botania", "botania.page.flowers5", Purpose::Books),
            ("botania", "botaniamisc.stopped", Purpose::Menus),
            ("prominent", "quest.prominent.forge.title", Purpose::Quests),
            ("ftbquests", "ftbquests.quest.optional", Purpose::Menus),
            ("create", "moru.create.0123456789abcdef", Purpose::Code),
        ] {
            assert_eq!(of(of_mod, namespace, key), purpose, "{key}");
        }
        let own = "kubejs/assets/ftbquests/lang/en_us.json";
        let quest = "ftbquests.quest.1A.title";
        assert_eq!(of(own, "ftbquests", quest), Purpose::Quests);
        let by_path = File::by_path(own).unwrap();
        assert_eq!(by_path.purpose(quest), Purpose::Quests);
        assert_eq!(by_path.purpose("block.ftbquests.barrier"), Purpose::Things);
        assert_eq!(by_path.sole_purpose(), None);
        let chapter = File::by_path("config/ftbquests/quests/chapters/one.snbt").unwrap();
        assert_eq!(chapter.sole_purpose(), Some(Purpose::Quests));
    }

    #[test]
    fn a_key_says_what_its_line_stands_for() {
        for (key, what) in [
            ("item.simplyswords.stormscale", What::Item),
            ("item.simplyswords.stormsworditem.tooltip2", What::About),
            ("item.quark.lorekeeper", What::Item),
            ("block.chipped.acacia_barrel", What::Block),
            ("entity.minecraft.villager.farmer", What::Creature),
            ("effect.simplyskills.spellforged", What::Effect),
            ("skill.dash_description", What::About),
            ("advancements.story.root.description", What::Advancement),
            ("display.description.0001", What::Advancement),
            ("itemGroup.create.base", What::Other),
        ] {
            assert_eq!(What::of(Purpose::Things, key), what, "{key}");
        }
        assert_eq!(What::of(Purpose::Menus, "gui.item.title"), What::Menu);
    }
}
