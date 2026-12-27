//! The names a quest book's own language files, which it has since Minecraft
//! 1.21, give its texts: `quest.<id>.quest_desc.3`. The books before that have
//! their texts between everything else a quest is made of. Under the same
//! names a line can be found in either kind.

use std::collections::HashMap;

use super::{Format, book_parts, indexed_field, locale_key};
use crate::handlers;

/// The whole book, in a file that says nothing of an id.
const BOOK: &str = "0000000000000001";

/// The lists a quest book's things are in, and what a name calls one of them.
const THINGS: [(&str, &str); 6] = [
    ("quests", "quest"),
    ("tasks", "task"),
    ("rewards", "reward"),
    ("quest_links", "quest_link"),
    ("images", "image"),
    ("chapter_groups", "chapter_group"),
];

/// A title, or a line of a description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BookLine {
    pub(crate) key: String,
    /// Where it stands, as the rows of the file have it:
    /// `quests[2].description[3]`.
    pub(crate) place: String,
    pub(crate) text: String,
}

/// Whose file it is: what a name calls that, and its id when only the path
/// says it.
struct Owner<'p> {
    kind: Option<&'static str>,
    id: Option<&'p str>,
    /// Until 1.12 a quest has a file of its own, and other names for what is
    /// in it.
    is_old: bool,
}

impl<'p> Owner<'p> {
    fn of(path: &'p str) -> Self {
        let parts: Vec<&str> = book_parts(path).collect();
        let stem = |file: &'p str| file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let (kind, id) = match parts[..] {
            ["quests", file] if stem(file) == "data" => (Some("file"), Some(BOOK)),
            ["quests", "chapters", ..] => (Some("chapter"), None),
            ["quests", "reward_tables", ..] => (Some("reward_table"), None),
            ["quests", ..] => (None, None),
            [_, "chapters", chapter, file] if stem(file) == "chapter" => {
                (Some("chapter"), Some(chapter))
            }
            [_, "chapters", _, file] => (Some("quest"), Some(stem(file))),
            [_, "reward_tables", file] => (Some("reward_table"), Some(stem(file))),
            _ => (None, None),
        };
        let is_old = parts.first().is_some_and(|&mode| mode != "quests");
        Owner { kind, id, is_old }
    }

    /// What a name calls the thing at `place`, a way like `quests[2].tasks[0].`
    fn kind_at(&self, place: &str) -> Option<&'static str> {
        let mut kind = self.kind;
        for step in place.split_terminator('.') {
            let list = indexed_field(step)?;
            kind = Some(THINGS.iter().find(|(name, _)| *name == list)?.1);
        }
        kind
    }

    fn field(&self, kind: &str, field: &str) -> Option<&'static str> {
        Some(match (kind, field, self.is_old) {
            (_, "title", _) => "title",
            ("chapter", "subtitle", false) | ("chapter", "description", true) => "chapter_subtitle",
            ("quest", "subtitle", false) | ("quest", "description", true) => "quest_subtitle",
            ("quest", "description", false) | ("quest", "text", true) => "quest_desc",
            _ => return None,
        })
    }
}

/// The titles and descriptions in the file at `path`, in its order, with the
/// lines that have no word in them. What else a book shows has no name.
pub(crate) fn lines(path: &str, bytes: &[u8]) -> Result<Vec<BookLine>, String> {
    let format = Format::from_path(path)?;
    if format == Format::LegacyText {
        return Ok(Vec::new());
    }
    let source = format.source(bytes)?;
    let mut strings = Vec::new();
    format.strings(&source, &mut |place, text, _| {
        strings.push((place.to_owned(), text.into_owned()));
        Ok(())
    })?;
    let mut parts = book_parts(path);
    if (parts.next(), parts.next().map(handlers::file_name)) == (Some("quests"), Some("lang")) {
        let has_id = |place: &str| place.split('.').nth(1).is_some_and(|id| is_id(id, false));
        let named = strings
            .into_iter()
            .filter(|(place, _)| locale_key(place) && has_id(place));
        let line = |(place, text): (String, String)| BookLine {
            key: numbered(&place),
            place,
            text,
        };
        return Ok(named.map(line).collect());
    }
    let owner = Owner::of(path);
    let id = if owner.is_old { "uid" } else { "id" };
    let ids: HashMap<&str, &str> = strings
        .iter()
        .filter_map(|(place, text)| {
            let thing = place.strip_suffix(id)?;
            (thing.is_empty() || thing.ends_with('.')).then_some((thing, text.as_str()))
        })
        .collect();
    let key = |place: &str| {
        let at = place.rfind('.').map_or(0, |dot| dot + 1);
        let (thing, field) = place.split_at(at);
        let name = indexed_field(field).unwrap_or(field);
        let kind = owner.kind_at(thing)?;
        let id = owner.id.filter(|_| thing.is_empty());
        let id = id.or_else(|| ids.get(thing).copied())?;
        let named = owner.field(kind, name)?;
        let number = &field[name.len()..];
        is_id(id, owner.is_old).then(|| numbered(&format!("{kind}.{id}.{named}{number}")))
    };
    let named = strings.iter().filter_map(|(place, text)| {
        Some(BookLine {
            key: key(place)?,
            place: place.clone(),
            text: text.clone(),
        })
    });
    Ok(named.collect())
}

/// As the book itself writes one: `0A1B2C3D4E5F6071`, and `6ac67b94` until
/// 1.12.
fn is_id(id: &str, is_old: bool) -> bool {
    let (length, letters) = if is_old {
        (8, b'a'..=b'f')
    } else {
        (16, b'A'..=b'F')
    };
    let is_digit = |byte: u8| byte.is_ascii_digit() || letters.contains(&byte);
    id.len() == length && id.bytes().all(is_digit)
}

/// `quest_desc[3]` as names have it, `quest_desc.3`.
fn numbered(place: &str) -> String {
    place.replace('[', ".").replace(']', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(path: &str, text: &str) -> Vec<(String, String, String)> {
        let lines = lines(path, text.as_bytes()).unwrap().into_iter();
        lines
            .map(|line| (line.key, line.place, line.text))
            .collect()
    }

    fn row(key: &str, place: &str, text: &str) -> (String, String, String) {
        (key.to_owned(), place.to_owned(), text.to_owned())
    }

    #[test]
    fn a_chapter_has_the_names_a_language_file_would_have() {
        let chapter = r#"{
	id: "0A1B2C3D4E5F6071"
	title: "First steps"
	subtitle: ["All", "begins"]
	images: [{ hover: ["A map"], id: "0A1B2C3D4E5F6079", image: "a:b.png" }]
	quests: [
		{
			dependencies: ["1111111111111111"]
			description: ["Punch a tree.", "", "{image:a:b.png}"]
			icon: { id: "minecraft:oak_log", title: "Not this" }
			id: "0A1B2C3D4E5F6072"
			tasks: [{ id: "0A1B2C3D4E5F6073", title: "Logs", item: { id: "minecraft:oak_log" } }]
			rewards: [{ title: "Nobody knows whose", type: "item" }]
			subtitle: "With an axe"
			title: "Wood"
		}
	]
}"#;
        assert_eq!(
            named("config/ftbquests/quests/chapters/start.snbt", chapter),
            [
                row("chapter.0A1B2C3D4E5F6071.title", "title", "First steps"),
                row(
                    "chapter.0A1B2C3D4E5F6071.chapter_subtitle.0",
                    "subtitle[0]",
                    "All"
                ),
                row(
                    "chapter.0A1B2C3D4E5F6071.chapter_subtitle.1",
                    "subtitle[1]",
                    "begins"
                ),
                row(
                    "quest.0A1B2C3D4E5F6072.quest_desc.0",
                    "quests[0].description[0]",
                    "Punch a tree."
                ),
                row(
                    "quest.0A1B2C3D4E5F6072.quest_desc.1",
                    "quests[0].description[1]",
                    ""
                ),
                row(
                    "quest.0A1B2C3D4E5F6072.quest_desc.2",
                    "quests[0].description[2]",
                    "{image:a:b.png}"
                ),
                row(
                    "task.0A1B2C3D4E5F6073.title",
                    "quests[0].tasks[0].title",
                    "Logs"
                ),
                row(
                    "quest.0A1B2C3D4E5F6072.quest_subtitle",
                    "quests[0].subtitle",
                    "With an axe"
                ),
                row("quest.0A1B2C3D4E5F6072.title", "quests[0].title", "Wood"),
            ]
        );
    }

    #[test]
    fn the_other_files_of_a_book() {
        let title = r#"{ title: "Loot", id: "0A1B2C3D4E5F6071" }"#;
        let first = |path: &str, text: &str| named(path, text).remove(0).0;
        assert_eq!(
            first("config/ftbquests/quests/data.snbt", title),
            "file.0000000000000001.title"
        );
        assert_eq!(
            first("config/ftbquests/quests/reward_tables/loot.snbt", title),
            "reward_table.0A1B2C3D4E5F6071.title"
        );
        let groups = r#"{ chapter_groups: [{ id: "0A1B2C3D4E5F6071", title: "Act 1" }] }"#;
        assert_eq!(
            first("config/ftbquests/quests/chapter_groups.snbt", groups),
            "chapter_group.0A1B2C3D4E5F6071.title"
        );
        let texts = r#"{ quest.0A1B2C3D4E5F6072.quest_desc: ["One", "Two"], quest.0A1B2C3D4E5F6072.icon: "a:b" }"#;
        for path in ["lang/en_us.snbt", "lang/en_us/chapters/start.snbt"] {
            assert_eq!(
                named(&format!("config/ftbquests/quests/{path}"), texts),
                [
                    row(
                        "quest.0A1B2C3D4E5F6072.quest_desc.0",
                        "quest.0A1B2C3D4E5F6072.quest_desc[0]",
                        "One"
                    ),
                    row(
                        "quest.0A1B2C3D4E5F6072.quest_desc.1",
                        "quest.0A1B2C3D4E5F6072.quest_desc[1]",
                        "Two"
                    ),
                ]
            );
        }
    }

    #[test]
    fn until_1_12_a_quest_is_a_file_named_by_its_id() {
        let chapter = "{\n title: \"Wood\",\n description: [\n  \"The first\"\n ]\n}";
        assert_eq!(
            named(
                "config/ftbquests/normal/chapters/00000010/chapter.snbt",
                chapter
            ),
            [
                row("chapter.00000010.title", "title", "Wood"),
                row(
                    "chapter.00000010.chapter_subtitle.0",
                    "description[0]",
                    "The first"
                ),
            ]
        );
        let quest = "{\n title: \"Punch\",\n description: \"One foot\",\n text: [\n  \"Hit it.\"\n ],\n tasks: [{\n  uid: \"000000ff\",\n  title: \"Done\"\n }]\n}";
        let keys: Vec<String> = named(
            "config/ftbquests/normal/chapters/00000010/6ac67b94.snbt",
            quest,
        )
        .into_iter()
        .map(|line| line.0)
        .collect();
        assert_eq!(
            keys,
            [
                "quest.6ac67b94.title",
                "quest.6ac67b94.quest_subtitle",
                "quest.6ac67b94.quest_desc.0",
                "task.000000ff.title"
            ]
        );
    }
}
