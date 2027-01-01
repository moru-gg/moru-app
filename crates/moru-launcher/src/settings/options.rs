//! What is the person's and not the pack's: `options.txt` with the keys and
//! the language, and the list of servers. A pack only adds to them.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::Error;
use crate::files;
use crate::nbt::{self, Tag};
use crate::version::compare;

pub(crate) const FILE: &str = "options.txt";
/// Lists of resource packs, the one that wins last.
const PACKS: [&str; 2] = ["resourcePacks", "incompatibleResourcePacks"];
const LANGUAGE: &str = "lang";
/// Before 1.13 a pack goes by its name alone.
pub(crate) const FOLDER: &str = "file/";

/// Lines in their order, by what is before the first colon.
struct Lines<'t>(Vec<(&'t str, &'t str)>);

impl<'t> Lines<'t> {
    fn read(text: &'t str) -> Self {
        Self(
            text.lines()
                .filter_map(|line| line.split_once(':'))
                .collect(),
        )
    }

    fn get(&self, key: &str) -> Option<&'t str> {
        // The game takes the last one of several.
        let mut all = self.0.iter().rev();
        all.find(|(known, _)| *known == key)
            .map(|(_, value)| *value)
    }

    fn list(&self, key: &str) -> Vec<String> {
        let value = self.get(key).unwrap_or_default();
        serde_json::from_str(value).unwrap_or_default()
    }
}

/// The resource packs that are on, the one that wins last.
pub(crate) fn packs(text: &str) -> Vec<String> {
    Lines::read(text).list(PACKS[0])
}

/// Whether the game in `folder` certainly takes a pack on its lists for one of
/// its own version, `game`.
fn surely_fits(folder: &Path, game: &str, name: &str) -> bool {
    let name = name.strip_prefix(FOLDER).unwrap_or(name);
    moru_core::mcmeta::surely_fits(&folder.join("resourcepacks").join(name), game)
}

/// `text` with these resource packs on, for the game in `folder`.
pub(crate) fn with_packs(text: &str, packs: &[String], folder: &Path, game: &str) -> String {
    let lines = Lines::read(text);
    let (was, odd) = (lines.list(PACKS[0]), lines.list(PACKS[1]));
    // The game takes one for another version off its list again unless it is
    // on the second one too. One for its own that is there it crosses out, and
    // goes without it that time.
    let odd: Vec<&String> = packs
        .iter()
        .filter(|name| {
            odd.contains(name) || !was.contains(name) && !surely_fits(folder, game, name)
        })
        .collect();
    let text = with_line(text, PACKS[0], ':', &serde_json::json!(packs).to_string());
    with_line(&text, PACKS[1], ':', &serde_json::json!(odd).to_string())
}

const SHADER: &str = "shaderPack";
const SHADERS_ON: &str = "enableShaders";
/// OptiFine's word for none.
const NO_SHADER: &str = "OFF";

/// The shader that is on, by the name of its file, in a file of Iris' or
/// OptiFine's.
pub(crate) fn shader(text: &str) -> Option<String> {
    let get = |key: &str| {
        let mut lines = text.lines().filter_map(|line| line.split_once('='));
        lines
            .find(|(known, _)| *known == key)
            .map(|(_, value)| value.trim())
    };
    let name = get(SHADER)
        .filter(|name| !name.is_empty() && *name != NO_SHADER && *name != "(internal)")?;
    (get(SHADERS_ON) != Some("false")).then(|| name.to_owned())
}

/// `text` with this shader on, or none.
pub(crate) fn with_shader(text: &str, name: Option<&str>, is_optifine: bool) -> String {
    if is_optifine {
        return with_line(text, SHADER, '=', name.unwrap_or(NO_SHADER));
    }
    let text = match name {
        Some(name) => with_line(text, SHADER, '=', name),
        None => text.to_owned(),
    };
    let is_on = if name.is_some() { "true" } else { "false" };
    with_line(&text, SHADERS_ON, '=', is_on)
}

/// `text` with one line set, in its place or at the end.
fn with_line(text: &str, key: &str, between: char, value: &str) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 3);
    let mut is_set = false;
    for line in text.lines() {
        if line
            .split_once(between)
            .is_some_and(|(known, _)| known == key)
        {
            out.push_str(key);
            out.push(between);
            out.push_str(value);
            is_set = true;
        } else {
            out.push_str(line);
        }
        out.push_str(end);
    }
    if !is_set {
        out.push_str(key);
        out.push(between);
        out.push_str(value);
        out.push_str(end);
    }
    out
}

/// The person's options with what the new version of a pack adds: settings
/// nobody had, and resource packs it switches on. `renamed` has the files of
/// resource packs that are called something else now, or are gone.
pub(crate) fn add_new(
    base: &str,
    mine: &str,
    new: &str,
    renamed: &BTreeMap<String, Option<String>>,
) -> String {
    let (was, is, will) = (Lines::read(base), Lines::read(mine), Lines::read(new));
    let mut changed: BTreeMap<&str, String> = BTreeMap::new();
    for key in PACKS {
        let mut list = is.list(key);
        list = list
            .into_iter()
            .filter_map(|name| {
                let bare = name.strip_prefix(FOLDER).unwrap_or(&name);
                match renamed.get(bare) {
                    Some(Some(new)) if bare.len() < name.len() => Some(format!("{FOLDER}{new}")),
                    Some(new) => new.clone(),
                    None => Some(name),
                }
            })
            .collect();
        let (had, wanted) = (was.list(key), will.list(key));
        for (place, name) in wanted.iter().enumerate() {
            if had.contains(name) || list.contains(name) {
                continue;
            }
            // Over the one it is over in the pack.
            let below = wanted[..place].iter().rev();
            let mut below = below.filter_map(|below| list.iter().position(|name| name == below));
            let at = below.next().map_or(list.len(), |at| at + 1);
            list.insert(at, name.clone());
        }
        if is.get(key).is_some() && list != is.list(key) {
            changed.insert(key, serde_json::json!(list).to_string());
        }
    }
    let end = if mine.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(mine.len() + 256);
    for line in mine.lines() {
        let key = line.split_once(':').map_or(line, |(key, _)| key);
        match changed.get(key) {
            Some(value) => out.extend([key, ":", value]),
            None => out.push_str(line),
        }
        out.push_str(end);
    }
    for (key, value) in &will.0 {
        if is.get(key).is_none() && was.get(key).is_none() {
            out.extend([key, ":", value, end]);
        }
    }
    out
}

/// The language the game is in, as `ko_kr` whatever the version.
pub(crate) fn language(text: &str) -> Option<String> {
    let language = Lines::read(text).get(LANGUAGE)?;
    Some(language.trim().to_ascii_lowercase())
}

/// `text` with the game in `language`, which is `ko_kr` whatever the version.
pub(crate) fn in_language(text: &str, language: &str, game: &str) -> String {
    let language = match language.split_once('_') {
        Some((language, region)) if compare(game, "1.11").is_lt() => {
            format!("{language}_{}", region.to_ascii_uppercase())
        }
        _ => language.to_owned(),
    };
    with_line(text, LANGUAGE, ':', &language)
}

/// Where packs keep what their game is to begin with. The mods that put it in
/// place do so only as long as there is no file yet.
const DEFAULTS: [&str; 4] = [
    "config/yosbr/options.txt",
    "config/defaultoptions/options.txt",
    "configureddefaults/options.txt",
    "config/defaultsettings/options.txt",
];
/// The question whether one would like the game read out, before the title.
const WELCOME: &str = "onboardAccessibility";
const VERSION: &str = "version";

/// What a game that was never started is to know from the first moment on.
pub(crate) struct First<'f> {
    pub game: &'f str,
    /// The number the game gives to what it saves in this version.
    pub data: Option<u64>,
    pub language: Option<&'f str>,
    /// Whoever has played before has been welcomed already.
    pub has_played: bool,
}

impl First<'_> {
    pub(crate) fn write(&self, folder: &Path) -> Result<(), Error> {
        // The game can say all of it itself.
        if self.language.is_none() && !self.has_played {
            return Ok(());
        }
        self.lay(folder)
    }

    /// The same for who has something to add to it.
    pub(crate) fn lay(&self, folder: &Path) -> Result<(), Error> {
        let path = folder.join(FILE);
        if path.exists() {
            return Ok(());
        }
        let theirs = DEFAULTS.iter().map(|name| folder.join(name));
        let theirs = theirs.into_iter().find_map(|path| std::fs::read(path).ok());
        let theirs = String::from_utf8_lossy(theirs.as_deref().unwrap_or_default()).into_owned();
        files::write(&path, self.over(&theirs).as_bytes())
    }

    fn over(&self, theirs: &str) -> String {
        let mut text = theirs.to_owned();
        // Without it the game takes the file for one of its first versions.
        if Lines::read(&text).get(VERSION).is_none()
            && let Some(data) = self.data
        {
            text = format!("{VERSION}:{data}\n{text}");
        }
        if let Some(language) = self.language {
            text = in_language(&text, language, self.game);
        }
        if self.has_played && compare(self.game, "1.19.4").is_ge() {
            text = with_line(&text, WELCOME, ':', "false");
        }
        text
    }
}

/// The person's list of servers with those the new version of a pack adds,
/// and none when there is nothing to add.
pub(crate) fn add_servers(base: &[u8], mine: &[u8], new: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    const LIST: &str = "servers";
    let read = |bytes: &[u8]| {
        if bytes.is_empty() {
            Ok(nbt::Compound::default())
        } else {
            nbt::read(bytes, "servers.dat")
        }
    };
    let (was, mut is, will) = (read(base)?, read(mine)?, read(new)?);
    let address = |server: &Tag| Some(server.compound()?.text("ip")?.to_ascii_lowercase());
    let known: Vec<String> = [&was, &is]
        .iter()
        .flat_map(|all| all.list(LIST).iter().filter_map(address))
        .collect();
    let added: Vec<Tag> = will
        .list(LIST)
        .iter()
        .filter(|server| address(server).is_some_and(|address| !known.contains(&address)))
        .cloned()
        .collect();
    if added.is_empty() {
        return Ok(None);
    }
    is.compounds_mut(LIST).extend(added);
    Ok(Some(nbt::write(&is)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_and_new_ones_and_packs_come() {
        let base = "version:3465\nkey_key.jump:key.keyboard.space\nfov:0.0\n\
                    resourcePacks:[\"vanilla\",\"file/A-1.zip\",\"file/Old.zip\"]\n";
        let mine = "version:3465\nkey_key.jump:key.keyboard.j\n\
                    resourcePacks:[\"vanilla\",\"file/Mine.zip\",\"file/A-1.zip\",\"file/Old.zip\"]\nlang:ko_kr\n";
        let new = "version:3465\nkey_key.jump:key.keyboard.x\nfov:1.0\nkey_key.map:key.keyboard.m\n\
                   resourcePacks:[\"vanilla\",\"file/B.zip\",\"file/A-2.zip\"]\nlang:en_us\n";
        let renamed = BTreeMap::from([
            ("A-1.zip".to_owned(), Some("A-2.zip".to_owned())),
            ("Old.zip".to_owned(), None),
        ]);
        assert_eq!(
            add_new(base, mine, new, &renamed),
            "version:3465\nkey_key.jump:key.keyboard.j\n\
             resourcePacks:[\"vanilla\",\"file/B.zip\",\"file/Mine.zip\",\"file/A-2.zip\"]\nlang:ko_kr\n\
             key_key.map:key.keyboard.m\n"
        );
    }

    #[test]
    fn the_language_is_set_as_the_version_writes_it() {
        assert_eq!(
            in_language("fov:0.0\nlang:en_us\n", "ko_kr", "1.21.1"),
            "fov:0.0\nlang:ko_kr\n"
        );
        assert_eq!(in_language("", "ko_kr", "1.7.10"), "lang:ko_KR\n");
        assert_eq!(
            in_language("a:b\r\n", "ko_kr", "26.4.1"),
            "a:b\r\nlang:ko_kr\r\n"
        );
    }

    #[test]
    fn a_pack_that_is_switched_on_stays_on_whatever_version_it_is_for() {
        let folder = tempfile::tempdir().unwrap();
        let with_packs = |text: &str, on: &[String]| with_packs(text, on, folder.path(), "1.20.1");
        let text = "fov:0.0\nresourcePacks:[\"vanilla\",\"file/A.zip\"]\nincompatibleResourcePacks:[\"file/A.zip\"]\n";
        let mut on = packs(text);
        on.push("file/B.zip".to_owned());
        let changed = with_packs(text, &on);
        assert_eq!(
            changed,
            "fov:0.0\nresourcePacks:[\"vanilla\",\"file/A.zip\",\"file/B.zip\"]\n\
             incompatibleResourcePacks:[\"file/A.zip\",\"file/B.zip\"]\n"
        );
        on.retain(|name| name == "vanilla");
        assert_eq!(
            with_packs(&changed, &on),
            "fov:0.0\nresourcePacks:[\"vanilla\"]\nincompatibleResourcePacks:[]\n"
        );
    }

    /// The game crosses out one for its own version, and goes without it that time.
    #[test]
    fn only_a_pack_for_another_version_is_on_the_second_list() {
        let folder = tempfile::tempdir().unwrap();
        for (name, format) in [("Fits", 15), ("Other", 34)] {
            let pack = folder.path().join("resourcepacks").join(name);
            std::fs::create_dir_all(&pack).unwrap();
            let metadata = moru_core::mcmeta::pack_metadata(format, "");
            std::fs::write(pack.join("pack.mcmeta"), metadata).unwrap();
        }
        let on = ["vanilla", "file/Fits", "file/Other"].map(str::to_owned);
        let text = with_packs(
            "resourcePacks:[\"vanilla\"]\n",
            &on,
            folder.path(),
            "1.20.1",
        );
        let expected = "resourcePacks:[\"vanilla\",\"file/Fits\",\"file/Other\"]\n\
                       incompatibleResourcePacks:[\"file/Other\"]\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_shader_is_chosen_in_the_words_of_whoever_draws_it() {
        let iris = with_shader("maxShadowRenderDistance=32\n", Some("S.zip"), false);
        assert_eq!(
            iris,
            "maxShadowRenderDistance=32\nshaderPack=S.zip\nenableShaders=true\n"
        );
        assert_eq!(shader(&iris).as_deref(), Some("S.zip"));
        let off = with_shader(&iris, None, false);
        assert_eq!(shader(&off), None);
        assert!(off.contains("shaderPack=S.zip"));
        let optifine = with_shader("shaderPack=S.zip\n", None, true);
        assert_eq!(
            (optifine.as_str(), shader(&optifine)),
            ("shaderPack=OFF\n", None)
        );
    }

    #[test]
    fn a_first_start_begins_with_what_the_pack_wants() {
        let folder = tempfile::tempdir().unwrap();
        let first = First {
            game: "1.20.1",
            data: Some(3465),
            language: Some("ko_kr"),
            has_played: true,
        };
        first.write(folder.path()).unwrap();
        let read = || std::fs::read_to_string(folder.path().join(FILE)).unwrap();
        assert_eq!(
            read(),
            "version:3465\nlang:ko_kr\nonboardAccessibility:false\n"
        );
        // From then on it is the person's.
        let other = First {
            language: Some("en_us"),
            ..first
        };
        other.write(folder.path()).unwrap();
        assert!(read().contains("ko_kr"));

        std::fs::remove_file(folder.path().join(FILE)).unwrap();
        let theirs = b"version:3465\nlang:en_us\nkey_key.map:key.keyboard.j\n";
        files::write(&folder.path().join(DEFAULTS[0]), theirs).unwrap();
        let first = First {
            language: Some("ko_kr"),
            has_played: false,
            ..other
        };
        first.write(folder.path()).unwrap();
        assert_eq!(
            read(),
            "version:3465\nlang:ko_kr\nkey_key.map:key.keyboard.j\n"
        );
        // Nothing to say is no reason to write a file.
        std::fs::remove_file(folder.path().join(FILE)).unwrap();
        let nothing = First {
            language: None,
            ..first
        };
        nothing.write(folder.path()).unwrap();
        assert!(!folder.path().join(FILE).exists());
        // Whoever has something to add to it finds one all the same.
        nothing.lay(folder.path()).unwrap();
        assert_eq!(read().as_bytes(), theirs);
    }

    #[test]
    fn a_server_comes_once() {
        let list = |addresses: &[&str]| {
            let mut all = nbt::Compound::default();
            let servers = all.compounds_mut("servers");
            for address in addresses {
                let server = nbt::Compound::default().with("ip", Tag::Text((*address).into()));
                servers.push(Tag::Compound(server));
            }
            nbt::write(&all)
        };
        let added = add_servers(
            &list(&["gone"]),
            &list(&["mine", "Both"]),
            &list(&["gone", "both", "new"]),
        );
        assert_eq!(added.unwrap().unwrap(), list(&["mine", "Both", "new"]));
        assert_eq!(
            add_servers(b"", &list(&["a"]), &list(&["a"])).unwrap(),
            None
        );
        assert_eq!(
            add_servers(b"", b"", &list(&["a"])).unwrap(),
            Some(list(&["a"]))
        );
    }
}
