//! Newer ones of the mod Default Options have a list of their own of a pack's
//! resource packs. The first time the game starts they switch on these and
//! nothing else, and write down that they did.

use std::path::Path;

use serde_json::Value;
use toml_edit::DocumentMut;

use crate::error::Error;
use crate::files;

const LIST: &str = "config/defaultoptions-common.toml";
const PACKS: &str = "defaultResourcePacks";
const JOURNAL: &str = "defaultoptions.journal.json";
const DONE: &str = "resource-packs";

/// Has the packs of these names in that list, over all others, as long as it
/// is still to come and `are_in`. Takes them out of it otherwise.
pub(crate) fn keep(game: &Path, names: &[String], are_in: bool) -> Result<(), Error> {
    let path = game.join(LIST);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let Ok(mut all) = text.parse::<DocumentMut>() else {
        return Ok(());
    };
    let list = all.get_mut(PACKS).and_then(|list| list.as_array_mut());
    // The mod leaves everything as it is with an empty one.
    let Some(list) = list.filter(|list| !list.is_empty()) else {
        return Ok(());
    };
    let wanted = are_in && !is_done(game);
    let is_there = |name: &str| list.iter().any(|pack| pack.as_str() == Some(name));
    if names.iter().all(|name| is_there(name) == wanted) {
        return Ok(());
    }
    list.retain(|pack| {
        !names
            .iter()
            .any(|name| pack.as_str() == Some(name.as_str()))
    });
    if wanted {
        list.extend(names);
    }
    files::write(&path, all.to_string().as_bytes())
}

fn is_done(game: &Path) -> bool {
    let journal: Value = files::read_json(&game.join(JOURNAL)).unwrap_or_default();
    let mut done = journal["journal"].as_array().into_iter().flatten();
    done.any(|one| one["id"] == DONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_in_the_list_until_the_game_has_started() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path();
        let names = ["file/Ours ko_kr.zip".to_owned()];
        let read = || std::fs::read_to_string(game.join(LIST)).unwrap();
        let theirs = "# Theirs\ndefaultResourcePacks = [ \"vanilla\",\"file/A.zip\" ]\n\n# More\nlockDifficulty = false\n";
        let with_ours = theirs.replace(
            "\"file/A.zip\" ]",
            "\"file/A.zip\" , \"file/Ours ko_kr.zip\"]",
        );
        // Most packs have none.
        keep(game, &names, true).unwrap();
        assert!(!game.join(LIST).exists());

        files::write(&game.join(LIST), theirs.as_bytes()).unwrap();
        for _ in 0..2 {
            keep(game, &names, true).unwrap();
            assert_eq!(read(), with_ours);
        }
        keep(game, &names, false).unwrap();
        assert_eq!(read(), theirs);

        keep(game, &names, true).unwrap();
        files::write(&game.join(JOURNAL), br#"{"journal": [{"id": "other"}]}"#).unwrap();
        keep(game, &names, true).unwrap();
        assert_eq!(read(), with_ours);
        let done = br#"{"journal": [{"id": "other"}, {"id": "resource-packs"}]}"#;
        files::write(&game.join(JOURNAL), done).unwrap();
        keep(game, &names, true).unwrap();
        assert_eq!(read(), theirs);
    }

    #[test]
    fn a_list_that_says_nothing_stays() {
        let folder = tempfile::tempdir().unwrap();
        for text in [
            "defaultResourcePacks = []\n",
            "lockDifficulty = false\n",
            "no list =",
        ] {
            files::write(&folder.path().join(LIST), text.as_bytes()).unwrap();
            keep(folder.path(), &["file/Ours.zip".to_owned()], true).unwrap();
            let now = std::fs::read_to_string(folder.path().join(LIST)).unwrap();
            assert_eq!(now, text);
        }
    }
}
