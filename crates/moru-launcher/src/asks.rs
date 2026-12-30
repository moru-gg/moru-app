//! What a pack asks its player to get himself. Some are published where a mod
//! they cannot do without may not be, and say so on their title screen, with
//! a button for each file. Without those files some never get as far as that
//! screen, so it is read before the first start.

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

use crate::catalog::Kind;
use crate::content::{Content, Put};
use crate::download::worker;
use crate::error::Error;
use crate::instance::Instance;
use crate::jar::ModInfo;
use crate::menu::{blocks, layouts, value};
use crate::{CancellationToken, Launcher, downloads_folder};

/// How often the folder with downloads is looked at.
const LOOK: Duration = Duration::from_millis(500);

/// What a pack says that it needs, and does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asks {
    /// In the words of its maker, with Markdown; empty when there are only
    /// buttons.
    pub says: String,
    pub files: Vec<Asked>,
}

/// A mod to get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// As the pack calls it: `FTB Library 2001.2.12`.
    pub name: String,
    /// Where it sends its player.
    pub page: String,
    /// What the mod calls itself, where the pack looks for that.
    pub(crate) id: Option<String>,
}

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*\[[^=]*\[action_type:openlink\]\s*=\s*(https://\S+)")
        .expect("the pattern compiles")
});
static LOADED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*\[[^=]*is_mod_loaded\][^=]*=\s*(\S+)").expect("the pattern compiles")
});
/// A page with one file, and not that of a pack or its maker.
static FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://(?:www\.|legacy\.)?(?:curseforge\.com/.*(?:mods|mc-mods)/.*(?:files|download)/\d+|modrinth\.com/mod/[^/]+/version/)")
        .expect("the pattern compiles")
});

fn read(layout: &str) -> Asks {
    let mut asks = Asks::default();
    let mut says = Vec::new();
    let mut ids: Vec<&str> = LOADED
        .captures_iter(layout)
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect();
    // The one that says the most first.
    ids.sort_by_key(|id| std::cmp::Reverse(id.len()));
    for block in blocks(layout) {
        if value(block, "source_mode") == Some("direct") {
            let text = value(block, "source").unwrap_or_default();
            says.push(text.replace("%n%", "\n").trim().to_owned());
        }
        let link = LINK.captures(block).map(|found| found[1].to_owned());
        let Some(page) = link.filter(|link| FILE.is_match(link)) else {
            continue;
        };
        if let Some(name) = value(block, "label") {
            let own = plain(name);
            let is_like = |id: &str| {
                let id = plain(id);
                !own.is_empty() && !id.is_empty() && (id.contains(&own) || own.contains(&id))
            };
            // The mod a button waits for is at times that of the button it
            // was copied from; the layout as a whole names them all.
            let waits_for = LOADED.captures(block).map(|found| found[1].to_owned());
            let named = waits_for.clone().filter(|id| is_like(id));
            let named = named.or_else(|| {
                let like = ids.iter().find(|id| is_like(id));
                like.map(|id| (*id).to_owned())
            });
            asks.files.push(Asked {
                name: name.to_owned(),
                page,
                id: named.or(waits_for),
            });
        }
    }
    says.retain(|text| !text.is_empty());
    asks.says = says.join("\n\n");
    asks
}

/// Letters and digits up to where a version begins.
fn plain(name: &str) -> String {
    let is_version = |word: &&str| word.starts_with(|first: char| first.is_ascii_digit());
    let words = name.split_whitespace().take_while(|word| !is_version(word));
    let letters = words
        .flat_map(str::chars)
        .filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

impl Asked {
    fn is(&self, name: &str, ids: &[String]) -> bool {
        let (own, other) = (plain(&self.name), plain(name));
        !own.is_empty() && own == other
            || self
                .id
                .as_ref()
                .is_some_and(|id| ids.iter().any(|other| other == id))
    }

    fn is_there(&self, mods: &[Content]) -> bool {
        let mut on = mods.iter().filter(|one| one.is_on);
        on.any(|one| self.is(&one.name, &one.ids))
    }
}

impl Launcher {
    /// What a pack needs that it cannot bring along and that is not there.
    /// None for one that asks for nothing.
    pub async fn asks(&self, instance: &Instance) -> Result<Option<Asks>, Error> {
        let game = self.game_folder(instance);
        let layouts = worker(move || {
            let all = layouts(&game).into_iter().map(|layout| read(&layout));
            all.filter(|asks| !asks.files.is_empty())
                .collect::<Vec<_>>()
        })
        .await;
        if layouts.is_empty() {
            return Ok(None);
        }
        let mods = self.contents(instance, Kind::Mod).await?;
        let mut all = Asks::default();
        for asks in layouts {
            let missing = asks.files.into_iter().filter(|file| !file.is_there(&mods));
            let before = all.files.len();
            for file in missing {
                // One layout for each language, or for each screen.
                if !all.files.iter().any(|known| known.name == file.name) {
                    all.files.push(file);
                }
            }
            if all.files.len() > before && all.says.is_empty() {
                all.says = asks.says;
            }
        }
        Ok((!all.files.is_empty()).then_some(all))
    }

    /// Waits while the person gets what a pack asked for, and puts each file
    /// into the pack as it turns up among his downloads.
    pub async fn wait_for_asked(
        &self,
        instance: &Instance,
        asks: &Asks,
        folder: Option<&Path>,
        came: &(dyn Fn(&Asked) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Vec<Put>, Error> {
        let folder = folder.map(Path::to_owned).or_else(downloads_folder);
        let folder = folder.ok_or_else(|| Error::unreadable("Downloads", "nobody knows where"))?;
        let (mut left, mut puts) = (asks.files.clone(), Vec::new());
        let mut seen = HashSet::new();
        while !left.is_empty() {
            let (from, version) = (folder.clone(), instance.version());
            let (known, found) = worker(move || {
                let entries = std::fs::read_dir(&from).into_iter().flatten().flatten();
                let mut found = Vec::new();
                for path in entries.map(|entry| entry.path()) {
                    let is_jar = path.extension().is_some_and(|kind| kind == "jar");
                    let Ok(about) = path.metadata() else {
                        continue;
                    };
                    // One that is still being written cannot be read, and is
                    // another one the next time.
                    let key = (path.clone(), about.len(), about.modified().ok());
                    if is_jar && seen.insert(key) {
                        let info = ModInfo::read(&path, &version);
                        found.extend(info.map(|info| (path, info)));
                    }
                }
                (seen, found)
            })
            .await;
            seen = known;
            for (path, info) in found {
                let ids: Vec<String> = std::iter::once(info.id).chain(info.also).collect();
                let Some(place) = left.iter().position(|one| one.is(&info.name, &ids)) else {
                    continue;
                };
                puts.extend(self.add_files(instance, Kind::Mod, &[path], None).await?);
                came(&left.remove(place));
            }
            if left.is_empty() {
                break;
            }
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(Error::Cancelled),
                () = tokio::time::sleep(LOOK) => {}
            }
        }
        Ok(puts)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::Config;
    use crate::fake::zipped;
    use crate::files;
    use crate::setup::Version;

    const LAYOUT: &str = "type = fancymenu_layout

layout-meta {
  identifier = title_screen
  [loading_requirement:fancymenu_loading_requirement_is_mod_loaded][requirement_mode:if_not][req_id:7] = library_x_compat
}

element {
  label = Library 2001.2.12
  [executable_action_instance:1-2][action_type:openlink] = https://www.curseforge.com/api/v1/mods/438/files/72/download
  [loading_requirement:fancymenu_loading_requirement_is_mod_loaded][requirement_mode:if_not][req_id:8] = the_library
}

element {
  label = Quest Book 4.1
  [executable_action_instance:1-3][action_type:openlink] = https://www.curseforge.com/minecraft/mc-mods/quest-book/files/73
}

element {
  label = Library X 2.1
  [executable_action_instance:1-5][action_type:openlink] = https://www.curseforge.com/api/v1/mods/440/files/74/download
  [loading_requirement:fancymenu_loading_requirement_is_mod_loaded][requirement_mode:if_not][req_id:9] = the_library
}

element {
  label = Our page
  [executable_action_instance:1-4][action_type:openlink] = https://www.curseforge.com/minecraft/modpacks/ours
}

element {
  source = ### Two are missing!%n%You have to get them.
  source_mode = direct
}

element {
  source = [source:local]/config/picture.png
}
";

    #[tokio::test]
    async fn a_pack_says_what_to_get_until_it_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(Config::new(folder.path().join("moru"), "test")).unwrap();
        let instance = Instance::new("Pack", &Version::vanilla("1.20.1")).unwrap();
        launcher.save(&instance).await.unwrap();
        assert_eq!(launcher.asks(&instance).await.unwrap(), None);
        let layout = launcher
            .game_folder(&instance)
            .join("config/fancymenu/customization")
            .join("title.txt");
        files::write(&layout, LAYOUT.as_bytes()).unwrap();
        let asks = launcher.asks(&instance).await.unwrap().unwrap();
        assert_eq!(asks.says, "### Two are missing!\nYou have to get them.");
        let names: Vec<_> = asks.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(
            names,
            ["Library 2001.2.12", "Quest Book 4.1", "Library X 2.1"]
        );

        let downloads = folder.path().join("downloads");
        let jar = |id: &str, name: &str| {
            let about = format!(r#"{{"id": "{id}", "name": "{name}", "version": "9"}}"#);
            zipped(&[("fabric.mod.json", about.as_bytes())])
        };
        files::write(&downloads.join("other.jar"), &jar("other", "Something")).unwrap();
        files::write(&downloads.join("a (1).jar"), &jar("the_library", "Lib")).unwrap();
        let came = Mutex::new(Vec::new());
        let hear = |file: &Asked| {
            came.lock().unwrap().push(file.name.clone());
            // The button for the second one waits for the first.
            let next = [
                jar("questbook", "Quest Book"),
                jar("library_x_compat", "LibX"),
            ];
            files::write(&downloads.join("quests.jar"), &next[0]).unwrap();
            files::write(&downloads.join("x.jar"), &next[1]).unwrap();
        };
        let cancel = CancellationToken::new();
        let wait = launcher.wait_for_asked(&instance, &asks, Some(&downloads), &hear, &cancel);
        let wait = tokio::time::timeout(Duration::from_secs(10), wait).await;
        assert_eq!(wait.unwrap().unwrap().len(), 3);
        let came = came.into_inner().unwrap();
        assert_eq!(came[0], names[0]);
        assert!(names.iter().all(|name| came.iter().any(|one| one == name)));
        let mods = files::all_in(&launcher.game_folder(&instance).join("mods"));
        assert_eq!(mods, ["a (1).jar", "quests.jar", "x.jar"]);
        assert_eq!(launcher.asks(&instance).await.unwrap(), None);
    }
}
