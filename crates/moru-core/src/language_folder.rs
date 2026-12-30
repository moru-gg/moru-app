//! A mod can have texts in a folder for each language, `manual/en_us/…`, and
//! open the one of the player's. A translation is then a file beside them,
//! whatever the mod. That there is such a folder says little by itself, though:
//! some nobody opens any more, and some their mod reads out of its own jar,
//! where no resource pack gets in between. The code of the mod tells.

#[cfg(feature = "code-text")]
use std::collections::HashMap;
#[cfg(feature = "code-text")]
use std::io::{Read, Seek};
use std::ops::Range;

#[cfg(feature = "code-text")]
use crate::archive::Archive;
use crate::handlers::is_locale_part;
#[cfg(feature = "code-text")]
use crate::handlers::{Handler, handler_for};
#[cfg(feature = "code-text")]
use crate::jar::code_text;
#[cfg(feature = "code-text")]
use crate::structured::guide;

/// Where a text is put together at run time, a value in a constant.
#[cfg(feature = "code-text")]
const VALUE: char = '\u{1}';
/// Before the keys of a file that its mod reads out of its own jar.
const FROM_JAR: &str = "jar:";

/// A file for one language in the assets of a mod.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OfLanguage<'p> {
    /// Where `assets` begins in the path.
    pub assets: usize,
    pub namespace: &'p str,
    /// The one with the languages in it: `manual`, `lang/bestiary`.
    pub folder: &'p str,
    /// The language in the path.
    pub locale: Range<usize>,
}

/// `assets/<mod>/manual/en_us/a.txt`, `assets/<mod>/lang/bestiary/en_us_0/a.txt`
/// or `assets/<mod>/text/story_en_us.txt`.
pub(crate) fn of_language(path: &str) -> Option<OfLanguage<'_>> {
    let mut parts = path.split('/').scan(0, |next, part| {
        let start = *next;
        *next += part.len() + 1;
        Some((start, part))
    });
    let (assets, _) = parts.find(|(_, part)| part.eq_ignore_ascii_case("assets"))?;
    let (_, namespace) = parts.next()?;
    let (first, _) = parts.next()?;
    let (start, locale) = parts.find_map(|(start, part)| {
        let is_file = start + part.len() == path.len();
        Some((start, locale_in(part, is_file)?))
    })?;
    Some(OfLanguage {
        assets,
        namespace,
        folder: &path[first..start - 1],
        locale: start + locale.start..start + locale.end,
    })
}

/// The language in `en_us`, `en_us_0` or `story_en_us.txt`.
fn locale_in(part: &str, is_file: bool) -> Option<Range<usize>> {
    let is_locale = |code: &str| is_locale_part(&code.to_ascii_lowercase());
    if is_file {
        let (stem, _) = part.rsplit_once('.')?;
        let (name, code) = stem.split_at_checked(stem.len().checked_sub(5)?)?;
        let is_apart = name.is_empty() || name.ends_with(['_', '-', '.']);
        return (is_apart && is_locale(code)).then_some(name.len()..stem.len());
    }
    let (code, rest) = part.split_at_checked(5)?;
    let is_all = rest.is_empty()
        || rest
            .strip_prefix('_')
            .is_some_and(|number| number.parse::<u16>().is_ok());
    (is_locale(code) && is_all).then_some(0..5)
}

/// The mod and the folder of a file that counts only when code opens it, `None`
/// for one that counts anyway.
#[cfg(feature = "code-text")]
pub(crate) fn unproven(path: &str) -> Option<(&str, &str)> {
    let file = of_language(path)?;
    let is_known = match handler_for(path)? {
        Handler::Guide => !guide::is_by_language(path),
        Handler::TConstruct => file.namespace.eq_ignore_ascii_case("tconstruct"),
        _ => true,
    };
    (!is_known).then_some((file.namespace, file.folder))
}

/// How a mod gets at the files in a folder of its assets. The surer its code
/// says so, the later.
#[cfg(feature = "code-text")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Way {
    /// Through the game too, as far as one word tells: the name of the folder,
    /// which may be that of a tag or a key as well.
    Named,
    /// Out of its own jar.
    Jar,
    /// Through the game, which asks the resource packs first.
    Game,
}

/// Whether `text`, written in the code of the mod, leads into the folder and
/// leaves open what comes next: `mod:manual/`, `/assets/mod/manual/`, or what
/// a compiler makes of `"manual/" + language + "/"`.
#[cfg(feature = "code-text")]
pub(crate) fn way(text: &str, namespace: &str, folder: &str) -> Option<Way> {
    let is_mods = |of: &str| of == namespace || of.chars().eq([VALUE]);
    let from_root = text.strip_prefix('/').unwrap_or(text);
    let (way, path) = if let Some(path) = from_root.strip_prefix("assets/") {
        let (of, path) = path.split_once('/')?;
        is_mods(of).then_some((Way::Jar, path))?
    } else if let Some((of, path)) = text.split_once(':') {
        is_mods(of).then_some((Way::Game, path))?
    } else if text == folder {
        return Some(Way::Named);
    } else {
        (Way::Game, text)
    };
    let mut rest = path.strip_prefix(folder)?.chars();
    let is_open = match rest.next() {
        None => true,
        Some(next) => next == '/' && !rest.next().is_some_and(char::is_alphanumeric),
    };
    is_open.then_some(way)
}

/// The mod and the folder of files that count only when code opens them.
#[cfg(feature = "code-text")]
pub(crate) type Folder = (String, String);

/// How the mod in `zip` gets at the folders that `paths` are in, as far as
/// they need a proof. None for one that its code opens nowhere.
#[cfg(feature = "code-text")]
pub(crate) fn ways<'p, R: Read + Seek>(
    zip: &mut Archive<R>,
    paths: impl Iterator<Item = &'p str>,
) -> HashMap<Folder, Option<Way>> {
    let mut ways: HashMap<Folder, Option<Way>> = paths
        .filter_map(unproven)
        .map(|(namespace, folder)| ((namespace.to_owned(), folder.to_owned()), None))
        .collect();
    if ways.is_empty() {
        return ways;
    }
    code_text::written(zip, &mut |at| {
        if at.jar.is_empty() {
            for ((namespace, folder), found) in &mut ways {
                *found = (*found).max(way(at.text, namespace, folder));
            }
        }
    });
    ways
}

#[cfg(feature = "code-text")]
pub(crate) fn from_jar(key: &str) -> String {
    format!("{FROM_JAR}{key}")
}

/// Whether `key` is that of a text a mod reads out of its own jar. Only the
/// game mod can show a translation of it.
pub fn is_from_jar(key: &str) -> bool {
    key.starts_with(FROM_JAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_a_folder_or_the_end_of_a_name() {
        let found = |path: &'static str| {
            of_language(path).map(|file| (file.namespace, file.folder, &path[file.locale]))
        };
        assert_eq!(
            found("mods/a.jar!/assets/a/manual/en_us/tools/drill.txt"),
            Some(("a", "manual", "en_us"))
        );
        assert_eq!(
            found("assets/a/lang/bestiary/en_US_0/egg.txt"),
            Some(("a", "lang/bestiary", "en_US"))
        );
        assert_eq!(
            found("kubejs/assets/a/text/night_1_en_us.txt"),
            Some(("a", "text", "en_us"))
        );
        for other in [
            // Nothing the code could name.
            "assets/a/en_us/drill.txt",
            "assets/a/manual/drill.txt",
            "assets/a/manual/en_us_old/drill.txt",
            "assets/a/text/children_us.txt",
            "config/a/manual/en_us/drill.txt",
        ] {
            assert_eq!(found(other), None, "{other}");
        }
    }

    #[test]
    fn code_opens_a_folder_when_it_leaves_the_language_open() {
        let manual = |text: &str| way(text, "a", "manual");
        assert_eq!(manual("manual"), Some(Way::Named));
        for text in [
            "manual/",
            "manual/\u{1}/\u{1}.txt",
            "a:manual/",
            "\u{1}:manual/%s/",
        ] {
            assert_eq!(manual(text), Some(Way::Game), "{text}");
        }
        for text in [
            "/assets/a/manual/",
            "assets/a/manual/\u{1}/",
            "/assets/\u{1}/manual/\u{1}",
        ] {
            assert_eq!(manual(text), Some(Way::Jar), "{text}");
        }
        for text in [
            // One language and no other.
            "a:manual/en_us/drill.txt",
            "b:manual/",
            "manuals/",
            "net/a/client/manual/Page",
            "/assets/b/manual/",
        ] {
            assert_eq!(manual(text), None, "{text}");
        }
    }
}
