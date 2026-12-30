//! Names and messages that a modpack writes into the files of a mod, each at a
//! known place.

use super::value::{Kind, Parse, Value};

/// What a modpack writes into the file of a mod.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Names {
    /// The way to each kind of text from the top of the file, by the names of
    /// the fields. `*` is every one there.
    places: &'static [&'static [&'static str]],
    /// What the texts are, in English for a model.
    pub about: &'static str,
    /// Players set something in the same file.
    pub has_settings: bool,
}

/// What a bounty gives or asks for, where the modpack has a name for it, and
/// the name of a decree.
pub(super) static BOUNTIFUL: Names = Names {
    places: &[&["content", "*", "name"], &["name"]],
    about: "What a bounty board gives and asks for",
    has_settings: false,
};

/// The configs of mods, by how their names begin and end.
static CONFIGS: [(&str, &str, Names); 4] = [
    // KeyFlow: the keys in its wheel
    (
        "config/keyflow/pack-profile",
        ".json",
        Names {
            places: &[&["displayNameOverrides", "*"]],
            about: "Names of keys, in the wheel a player picks one from",
            has_settings: false,
        },
    ),
    // First Join Message
    (
        "config/firstjoinmessage",
        ".json5",
        Names {
            places: &[&["firstJoinMessage"], &["serverBroadcastMessage"]],
            about: "What the chat says when somebody joins the world for the first time",
            has_settings: false,
        },
    ),
    // ChatPlus: the tabs over the chat, beside where its window is and how big
    (
        "config/chatplus/chatplus-v",
        ".json",
        Names {
            places: &[&["chatWindows", "*", "tabSettings", "tabs", "*", "name"]],
            about: "Names of the tabs over the chat",
            has_settings: true,
        },
    ),
    // REI: groups in the list of items, beside the ones a player has put away
    (
        "config/roughlyenoughitems/collapsible",
        ".json5",
        Names {
            places: &[&["customGroups", "*", "name"]],
            about: "Names of groups of items, in the list of all items",
            has_settings: true,
        },
    ),
];

pub(super) fn in_config(path: &str) -> Option<&'static Names> {
    let path = path.strip_prefix('/').unwrap_or(path);
    CONFIGS
        .iter()
        .find(|(begin, end, _)| {
            path.strip_prefix(begin)
                .and_then(|rest| rest.strip_suffix(end))
                .is_some_and(|version| !version.contains('/'))
        })
        .map(|(.., names)| names)
}

/// The texts of a file with their keys, in its order.
pub(super) fn find<'a>(root: Value<'a>, names: &Names) -> Parse<Vec<(String, Value<'a>)>> {
    let mut found = Vec::new();
    for way in names.places {
        follow(root, way, "", &mut found)?;
    }
    found.sort_unstable_by_key(|(_, value)| value.start);
    Ok(found)
}

fn follow<'a>(
    value: Value<'a>,
    way: &[&str],
    key: &str,
    found: &mut Vec<(String, Value<'a>)>,
) -> Parse<()> {
    let Some((&step, rest)) = way.split_first() else {
        if value.kind == Kind::String {
            found.push((key.to_owned(), value));
        }
        return Ok(());
    };
    let dot = if key.is_empty() { "" } else { "." };
    if step == "*" && value.kind == Kind::List {
        let mut index = 0;
        return value.items(|item| {
            index += 1;
            follow(item, rest, &format!("{key}{dot}{}", index - 1), found)
        });
    }
    value.members(|name, member| {
        if step == "*" || name == step {
            follow(member, rest, &format!("{key}{dot}{name}"), found)?;
        }
        Ok(())
    })
}
