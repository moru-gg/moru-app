//! What files are called where people read of them: by the mod, the book or the place in a map that has the text.

use gpui::{App, SharedString};
use moru_frame::{Language, words::language};

use crate::words;

/// 「표지판 · 오버월드」 for `level.dat!/signs/overworld`, `None` for a real file.
pub fn map_list(path: &str, language: Language) -> Option<SharedString> {
    let mut parts = path.strip_prefix("level.dat!/")?.split('/');
    let list = parts.next().filter(|list| !list.is_empty())?;
    let mut name = words::list(list, language).to_string();
    let mut said = Vec::new();
    // A data pack and its namespace often share a name.
    for part in parts {
        if !said.contains(&part) {
            said.push(part);
            name = format!("{name} · {}", words::dimension(part, language));
        }
    }
    Some(name.into())
}

/// `Jade-1.20.1-forge-11.6.1.jar` → `Jade`
pub fn mod_name(jar: &str) -> &str {
    let stem = without_ending(jar);
    let small = stem.to_ascii_lowercase();
    let version = small.char_indices().find(|(ix, letter)| {
        let rest = &small[ix + letter.len_utf8()..];
        let number = rest.strip_prefix('v').unwrap_or(rest);
        matches!(letter, '-' | '_')
            && (number.starts_with(|digit: char| digit.is_ascii_digit())
                || ["forge", "fabric", "quilt", "neoforge", "mc"]
                    .iter()
                    .any(|loader| rest.starts_with(loader)))
    });
    match version {
        Some((ix, _)) if ix > 0 => &stem[..ix],
        _ => stem,
    }
}

fn without_ending(file: &str) -> &str {
    match file.rsplit_once('.') {
        Some((stem, ending)) if !ending.is_empty() => stem,
        _ => file,
    }
}

/// `en_us`, the name of a language's file, which says nothing of what is in it.
fn is_language(stem: &str) -> bool {
    stem.split_once('_').is_some_and(|(language, country)| {
        let letters = |part: &str| part.bytes().all(|letter| letter.is_ascii_alphabetic());
        (2..=3).contains(&language.len())
            && (2..=4).contains(&country.len())
            && letters(language)
            && letters(country)
    })
}

/// What a player knows a file by: the mod it is in, the folder that has its `lang/`, or the kind of thing it is.
pub fn file_name(path: &str, cx: &App) -> SharedString {
    name_of(path, language(cx))
}

/// The same without the program at hand, for where thousands are named at once.
pub fn name_of(path: &str, language: Language) -> SharedString {
    map_list(path, language).unwrap_or_else(|| known_file(&path.replace('\\', "/")).into())
}

fn known_file(path: &str) -> String {
    let mut archives = path.split("!/").collect::<Vec<_>>();
    let inside = archives.pop().unwrap_or_default();
    let jar = archives.last().and_then(|jar| jar.rsplit('/').next());
    let parts: Vec<&str> = inside.split('/').filter(|part| !part.is_empty()).collect();
    let file = parts.last().copied().unwrap_or(path);
    let stem = without_ending(file);
    let at = |name: &str| parts.iter().position(|part| *part == name);
    let after = |ix: usize| parts.get(ix + 1).copied();
    let book = at("patchouli_books");
    let kind = if book.is_some() {
        Some("Patchouli")
    } else if at("ftbquests").is_some() {
        Some("FTB Quests")
    } else if at("oracle_index").is_some() {
        Some("Oracle Index")
    } else if at("ae2guide").is_some()
        || (at("guides").is_some() && file.to_ascii_lowercase().ends_with(".md"))
    {
        Some("GuideME")
    } else {
        None
    };
    if let Some(jar) = jar.filter(|jar| !jar.is_empty()) {
        return match kind {
            Some(kind) => format!("{} · {kind}", mod_name(jar)),
            None => mod_name(jar).to_owned(),
        };
    }
    if let Some(kind) = kind {
        return match book {
            Some(ix) => match after(ix) {
                Some(book) => format!("{kind} · {book}"),
                None => kind.to_owned(),
            },
            None if is_language(stem) => kind.to_owned(),
            None => format!("{kind} · {stem}"),
        };
    }
    if parts.first() == Some(&"resourcepacks") && parts.len() > 2 {
        return parts[1].to_owned();
    }
    let lang = parts.iter().rposition(|part| *part == "lang");
    if let Some(ix) = lang.filter(|ix| *ix > 0) {
        return parts[ix - 1].to_owned();
    }
    if let Some(space) = at("assets").and_then(after) {
        return space.to_owned();
    }
    if parts.first() == Some(&"kubejs") {
        return format!("KubeJS · {stem}");
    }
    match parts.len() > 1 && is_language(stem) {
        true => parts[parts.len() - 2].to_owned(),
        false => file.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_goes_without_its_version() {
        for (jar, name) in [
            ("Jade-1.20.1-forge-11.6.1.jar", "Jade"),
            ("create.jar", "create"),
            ("alexs_mobs-v2.jar", "alexs_mobs"),
            ("farmers-delight_neoforge.jar", "farmers-delight"),
            ("-1.0.jar", "-1.0"),
            ("램프와 등불.jar", "램프와 등불"),
            ("[机械动力] create-1.20.1-0.5.1.jar", "[机械动力] create"),
        ] {
            assert_eq!(mod_name(jar), name);
        }
    }

    #[test]
    fn a_file_is_known_by_what_has_its_text() {
        for (path, name) in [
            (
                "mods/simplyblades-1.2.jar!/assets/simplyblades/lang/en_us.json",
                "simplyblades",
            ),
            (
                "config/ftbquests/quests/chapters/pale_king.snbt",
                "FTB Quests · pale_king",
            ),
            ("config/ftbquests/quests/lang/en_us.snbt", "FTB Quests"),
            (
                "mods/ars.jar!/data/ars/patchouli_books/notes/en_us/a.json",
                "ars · Patchouli",
            ),
            ("patchouli_books/notes/en_us/a.json", "Patchouli · notes"),
            ("kubejs/assets/kubejs/lang/en_us.json", "kubejs"),
            ("kubejs/server_scripts/names.js", "KubeJS · names"),
            ("resourcepacks/pretty/pack.mcmeta", "pretty"),
            ("config/fancymenu/en_us.json", "fancymenu"),
            ("options.txt", "options.txt"),
        ] {
            assert_eq!(known_file(path), name, "{path}");
        }
    }
}
