//! What a row is where its key is little more than a number: a sign in a
//! building, a step that a script explains, a joke on the title screen.

use moru_core::handlers::Handler;
use moru_core::lines::numbered;
use moru_core::mangchi::Kind;
use moru_core::scene::{DataText, SceneKind, component_of, data_text};

use super::{file_name, spoken};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum What<'k> {
    Data(DataText),
    /// A script shows it, where the first part of its key says.
    Script(&'k str),
    /// It is on a screen that a modpack made.
    Menu,
    Tip,
    /// One of the yellow lines on the title screen.
    Splash,
}

/// What follows the key of an item: where its texts are, and which it is.
const OF_AN_ITEM: [&str; 16] = [
    "functions",
    "components",
    "tag",
    "display",
    "written_book_content",
    "writable_book_content",
    "name",
    "Name",
    "item_name",
    "custom_name",
    "CustomName",
    "lore",
    "Lore",
    "title",
    "pages",
    "text",
];

/// The name of a criterion of an advancement.
pub(super) const LEFT_TO_DO: &str = "one thing to do for it";

impl<'k> What<'k> {
    /// `None` where the words of the key say it.
    pub fn of(handler: Option<Handler>, path: &str, key: &'k str) -> Option<Self> {
        Some(match handler? {
            Handler::Datapack => What::Data(data_text(path, key)?),
            Handler::KubeJsDisplayName => What::Script(key.split('.').next()?),
            Handler::Menu if Kind::of_file(path) != Some(Kind::Tips) => What::Menu,
            Handler::Menu if path.ends_with(".txt") => What::Splash,
            Handler::Menu => What::Tip,
            _ => return None,
        })
    }

    pub fn kind(self) -> SceneKind {
        match self {
            What::Data(DataText::Said | DataText::Sign | DataText::Floating) => SceneKind::World,
            What::Data(DataText::Advancement) => SceneKind::Advancement,
            What::Data(DataText::Item) => SceneKind::Tooltip,
            What::Data(DataText::Book) => SceneKind::Book,
            What::Data(DataText::Mob | DataText::Chest) => SceneKind::Names,
            What::Script(
                "display_name"
                | "display_name_component"
                | "item_name"
                | "builder_name"
                | "machine_name",
            ) => SceneKind::Names,
            _ => SceneKind::Interface,
        }
    }

    /// The part of the key that the rows about one thing have in common.
    pub fn stem(self, key: &str) -> &str {
        match self {
            What::Script(_) | What::Menu => first(key, 1),
            What::Data(DataText::Sign) => first(key, 2),
            What::Data(
                DataText::Item
                | DataText::Book
                | DataText::Floating
                | DataText::Mob
                | DataText::Chest,
            ) => {
                let is_own = |part: &&str| !OF_AN_ITEM.contains(part);
                first(key, key.split('.').take_while(is_own).count())
            }
            What::Data(DataText::Dialog) => in_window(key).0,
            _ => "",
        }
    }

    /// Where a row stands among those about the same thing: a title or a name
    /// first, the back of a sign last. Of a window a player sees the button
    /// that opens it, then what it says, then its own buttons.
    pub fn rank(self, key: &str) -> u8 {
        match self {
            What::Data(DataText::Dialog) => match first(in_window(key).1, 1) {
                "external_title" => 0,
                "title" => 1,
                "body" => 2,
                "inputs" => 3,
                _ => 4,
            },
            What::Data(DataText::Advancement) if first(key, 1) == "criteria" => 2,
            _ => match self.note(key).as_str() {
                "title" | "name" => 0,
                note if note.starts_with("back") => 2,
                _ => 1,
            },
        }
    }

    /// What is particular to a row, in a word or two.
    pub fn note(self, key: &str) -> String {
        let line = component_of(key).map_or(key, |(line, _)| line);
        let last = line.rsplit('.').next().unwrap_or(line);
        let note = match self {
            What::Data(DataText::Advancement) if first(key, 1) == "criteria" => LEFT_TO_DO,
            What::Data(DataText::Advancement | DataText::Book) if last == "title" => "title",
            What::Data(DataText::Book) => {
                let page = last.parse::<usize>();
                return page.map_or_else(|_| String::new(), |page| format!("page {}", page + 1));
            }
            What::Data(DataText::Item) if last.to_lowercase().ends_with("name") => "name",
            What::Data(DataText::Sign) if line.contains(".back.") => "back of the sign",
            What::Data(DataText::Given(_)) => given(line),
            What::Data(DataText::Dialog) => match last {
                "title" => "title of the window",
                "external_title" => "button that opens the window",
                "label" if line.contains("inputs.") => "what to fill in",
                "label" => "button",
                "tooltip" => "tooltip",
                "display" => "one to choose",
                _ => "",
            },
            What::Menu => match key.split('.').nth(1).map(|field| numbered(field).0) {
                Some("label") => "button",
                Some("hoverlabel") => "button, under the mouse",
                Some("description") => "tooltip",
                Some("custom_menu_title") => "title of the screen",
                _ => "",
            },
            What::Tip if key.starts_with("title") => "title",
            _ => "",
        };
        note.to_owned()
    }

    /// What a scene of such rows is, in English for a model. `place` is whose
    /// they are, `path` their file, `title` what the first of them says if it
    /// is a title.
    pub fn about(self, place: &str, path: &str, title: Option<&str>) -> String {
        match self {
            What::Data(DataText::Given(about)) => about.to_owned(),
            What::Data(DataText::Advancement) => {
                format!("Advancements of {place}: a title, then what to do for it")
            }
            What::Data(text) => {
                let holder = holder(place, path);
                match text {
                    DataText::Said => format!("What {holder} say in the chat or on the screen"),
                    DataText::Dialog if path.ends_with(".mcfunction") => {
                        format!("What stands in a window {holder} open, and on its buttons")
                    }
                    DataText::Dialog => format!("What stands in {holder}, and on its buttons"),
                    DataText::Sign => format!(
                        "Signs of {holder}. A sign has 4 lines of about 15 Latin, 11 Korean or 10 \
                         full-width characters"
                    ),
                    DataText::Floating => format!("Texts in the air, of {holder}"),
                    DataText::Mob => format!("Names over the mobs of {holder}"),
                    DataText::Chest => format!("Names of the chests of {holder}"),
                    DataText::Book => match title {
                        Some(title) => format!("The book \"{title}\" of {holder}"),
                        None => format!("A book of {holder}"),
                    },
                    _ => format!("Items of {holder}, each with the lines under its name"),
                }
            }
            What::Script(field) => {
                let what = match field {
                    "tooltip" | "builder_tooltip" => "Lines under the names of items",
                    "viewer_info" => "What the recipe viewer explains of items",
                    "ponder" => {
                        "Ponder scenes, which show step by step how something is built: a title, \
                         then what each step says"
                    }
                    "chat" => "What the chat says",
                    "announcement" => "What everybody on the server is told",
                    "status" => "What stands over the hotbar for a moment",
                    "notification" => "Notes in a corner of the screen",
                    "menu_label" | "menu_title" => "The title or the labels of a screen",
                    "hud_text" => "What the screen says while somebody plays",
                    "machine_name" => "Names of machines",
                    _ => "Names of items and blocks",
                };
                format!("{what}, from the script {path}")
            }
            What::Menu => format!("The screen \"{}\", which the modpack made", screen(path)),
            What::Tip => "Tips to read while the game loads, each by itself".to_owned(),
            What::Splash => "The yellow lines on the title screen, of which the game shows one at \
                             a time: jokes, greetings and shouts, each by itself"
                .to_owned(),
        }
    }
}

/// Which of the windows that a function opens a row is in, and where in it.
fn in_window(key: &str) -> (&str, &str) {
    let of_line = key.starts_with("line.").then(|| key.split_once(".dialog."));
    of_line.flatten().unwrap_or(("", key))
}

/// The first `count` segments of `key`.
fn first(key: &str, count: usize) -> &str {
    match count.checked_sub(1) {
        Some(last) => {
            let end = key.match_indices('.').nth(last);
            end.map_or(key, |(end, _)| &key[..end])
        }
        None => "",
    }
}

/// What a name in the file of a mod is of: `key.jade.config` of
/// `displayNameOverrides.key.jade.config`, nothing for the third of a list.
fn given(line: &str) -> &str {
    let line = line.strip_suffix(".name").unwrap_or(line);
    let own = line.split_once('.').map_or(line, |(_, own)| own);
    let last = own.rsplit('.').next().unwrap_or(own);
    if last.parse::<u64>().is_ok() { "" } else { own }
}

/// Where the texts of a data pack's file are met.
fn holder(place: &str, path: &str) -> String {
    let below = path
        .rsplit_once("/data/")
        .map(|(_, below)| below)
        .or_else(|| path.strip_prefix("data/"));
    // `mill/structure/village/tavern.nbt`
    let mut parts = below.unwrap_or(path).splitn(3, '/').skip(1);
    let (kind, name) = (parts.next(), parts.next().unwrap_or(path));
    let name = spoken(name.rsplit_once('.').map_or(name, |(name, _)| name));
    match kind {
        Some("structure" | "structures") => format!("the building \"{name}\" of {place}"),
        Some("function" | "functions") => format!("the commands \"{name}\" of {place}"),
        Some("dialog") => format!("the window \"{name}\" of {place}"),
        _ => format!("the loot of {place}"),
    }
}

/// `skill tree` of `com.example.gui.skill_tree_layout.txt`.
fn screen(path: &str) -> String {
    let name = file_name(path);
    // A layout is often called what its screen is in the code.
    let class = name.rsplit('.').next().unwrap_or(name);
    let is_class = name.matches('.').count() > 1 && class.starts_with(char::is_alphabetic);
    let name = if is_class { class } else { name };
    spoken(name.strip_suffix("_layout").unwrap_or(name))
}
