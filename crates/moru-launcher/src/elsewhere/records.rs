//! What each launcher writes down of a pack, in the pack's own folder.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::partly::{self, Keep};
use super::{Other, Theirs, loader_of_id, source, whole};
use crate::base::whereabouts;
use crate::error::Error;
use crate::files;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::pack::{Item, Piece, Pieces, loader_of, mrpack, prism};
use crate::setup::Version;
use crate::sites::Site;
use crate::time;

const CURSEFORGE: &str = "minecraftinstance.json";
const RECORD: &str = "instance.json";

/// Files of theirs that lie in the game folder itself.
const THEIRS: [&str; 6] = [
    CURSEFORGE,
    RECORD,
    "instance.json.bak",
    ".curseclient",
    "profileImage/",
    ".ftbapp/",
];

pub(crate) fn is_theirs(name: &str) -> bool {
    THEIRS.iter().any(|start| name.starts_with(start))
}

/// The pack in `folder`; none when no launcher keeps one there. `known` is
/// what was read of it the last time.
pub(super) fn read(folder: &Path, known: Option<&Theirs>) -> Option<Result<Theirs, Error>> {
    // The CurseForge app writes down all that its site knows of every mod:
    // many megabytes for a large pack.
    let written = fs::metadata(folder.join(CURSEFORGE)).ok();
    if let Some(written) = written.filter(fs::Metadata::is_file) {
        let written = written.modified().ok().map(|at| (at, written.len()));
        if let Some(known) = known.filter(|known| written.is_some() && known.written == written) {
            return Some(Ok(known.clone()));
        }
        return Some(read_curseforge(folder).map(|theirs| Theirs { written, ..theirs }));
    }
    if folder.join(prism::PARTS).is_file() {
        return Some(prism(folder));
    }
    if !folder.join(RECORD).is_file() {
        return None;
    }
    let record = match files::read_json::<Value>(&folder.join(RECORD)) {
        Ok(record) => record,
        Err(error) => return Some(Err(error)),
    };
    let read = if record.get("game_configuration").is_some() {
        if record["modpack"].is_object() && folder.join(".setup").is_dir() {
            // Begun, and nothing of the pack is sure to be there yet.
            return None;
        }
        gdlauncher
    } else if record.get("mcVersion").is_some() {
        if record["installComplete"].as_bool() == Some(false) {
            // The app is still at it, or broke off. It has no loader yet.
            return None;
        }
        ftb
    } else if record["launcher"].is_object() {
        atlauncher
    } else {
        // moru's own, or anybody's.
        return None;
    };
    let nothing = || Error::unreadable(folder.display().to_string(), "no version of the game");
    Some(read(folder, &record).ok_or_else(nothing))
}

fn read_curseforge(folder: &Path) -> Result<Theirs, Error> {
    let path = folder.join(CURSEFORGE);
    let record = partly::read(&path, CURSEFORGES)?;
    curseforge(folder, &record)
        .ok_or_else(|| Error::unreadable(path.display().to_string(), "no version of the game"))
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// An id, which some write as a number and some as a word.
fn id(value: &Value) -> Option<String> {
    let number = value.as_u64().filter(|number| *number > 0);
    number
        .map(|number| number.to_string())
        .or_else(|| text(value))
}

fn mb(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?).ok().filter(|mb| *mb >= 512)
}

/// Without those that say how much memory there is: that is told on its own.
fn java_args(text: &str) -> Vec<String> {
    let args = text.split_whitespace();
    args.filter(|arg| !arg.starts_with("-Xmx") && !arg.starts_with("-Xms"))
        .map(str::to_owned)
        .collect()
}

/// All that [`curseforge`] looks at. Of a large pack the rest is many times as
/// much memory as the file is long.
pub(super) const CURSEFORGES: Keep = Keep::Only(&[
    ("allocatedMemory", Keep::All),
    (
        "baseModLoader",
        Keep::Only(&[("minecraftVersion", Keep::All), ("name", Keep::All)]),
    ),
    ("fileID", Keep::All),
    ("gameVersion", Keep::All),
    (
        "installedAddons",
        Keep::Only(&[
            ("addonID", Keep::All),
            ("fileNameOnDisk", Keep::All),
            (
                "installedFile",
                Keep::Only(&[
                    ("downloadUrl", Keep::All),
                    ("fileLength", Keep::All),
                    ("fileName", Keep::All),
                    ("fileNameOnDisk", Keep::All),
                    ("hashes", Keep::All),
                    ("id", Keep::All),
                ]),
            ),
            ("webSiteURL", Keep::All),
        ]),
    ),
    (
        "installedModpack",
        Keep::Only(&[
            ("addonID", Keep::All),
            (
                "installedFile",
                Keep::Only(&[("displayName", Keep::All), ("id", Keep::All)]),
            ),
            ("name", Keep::All),
            ("thumbnailUrl", Keep::All),
        ]),
    ),
    ("isMemoryOverride", Keep::All),
    ("javaArgsOverride", Keep::All),
    ("lastPlayed", Keep::All),
    (
        "manifest",
        Keep::Only(&[
            ("files", Keep::Only(&[("fileID", Keep::All)])),
            ("image", Keep::All),
            ("name", Keep::All),
            ("version", Keep::All),
        ]),
    ),
    ("name", Keep::All),
    ("profileImagePath", Keep::All),
    ("projectID", Keep::All),
    ("timePlayed", Keep::All),
]);

pub(super) fn curseforge(folder: &Path, record: &Value) -> Option<Theirs> {
    let loader = &record["baseModLoader"];
    let game = text(&record["gameVersion"]).or_else(|| text(&loader["minecraftVersion"]))?;
    let version = Version {
        loader: text(&loader["name"]).and_then(|name| loader_of(&name, &game)),
        game,
    };
    let name = text(&record["name"]).unwrap_or_default();
    let mut pack = Theirs::new(Other::CurseForge, folder, folder.to_owned(), name, version);
    if record["isMemoryOverride"].as_bool() == Some(true) {
        pack.memory_mb = mb(&record["allocatedMemory"]);
    }
    if let Some(args) = text(&record["javaArgsOverride"]) {
        pack.java_args = java_args(&args);
    }
    // Never is written as the year 1.
    pack.last_played = record["lastPlayed"].as_str().and_then(time::read);
    pack.played = record["timePlayed"].as_u64().unwrap_or(0) * 60;
    let installed = &record["installedModpack"];
    let file = &installed["installedFile"];
    let project = id(&installed["addonID"]).or_else(|| id(&record["projectID"]));
    let version = id(&file["id"]).or_else(|| id(&record["fileID"]));
    if let (Some(project), Some(version)) = (project, version) {
        let called = text(&record["manifest"]["version"]);
        let called = called.or_else(|| text(&file["displayName"]));
        let name = text(&installed["name"]).or_else(|| text(&record["manifest"]["name"]));
        let name = name.unwrap_or_else(|| pack.name.clone());
        pack.source = Some(source(
            Site::CurseForge,
            project,
            version,
            &name,
            &called.unwrap_or_default(),
        ));
    }
    let chosen = text(&record["profileImagePath"]);
    let chosen = chosen.as_deref().and_then(whole);
    let picture = || first_picture(&folder.join("profileImage"));
    pack.icon = chosen.or_else(|| picture().filter(|path| path.is_file()));
    // Only who gave the pack another picture has one in those places.
    let small = text(&installed["thumbnailUrl"]);
    let large = small.as_deref().and_then(large_picture);
    let large = large.or_else(|| text(&record["manifest"]["image"]));
    pack.pictures = large.into_iter().chain(small).collect();
    pack.pieces = curseforge_pieces(folder, record);
    Some(pack)
}

/// The picture as its maker gave it, by the address CurseForge has for a small
/// one: `…/avatars/thumbnails/286/772/256/256/63.png` is that of
/// `…/avatars/286/772/63.png`. One that moves there is only in small.
pub(super) fn large_picture(small: &str) -> Option<String> {
    let (site, rest) = small.split_once("/avatars/thumbnails/")?;
    let mut parts = rest.split('/');
    let [one, two, _, _, name] = [(); 5].map(|()| parts.next().unwrap_or_default());
    let is_whole = !name.is_empty() && parts.next().is_none();
    let is_there = is_whole && !name.contains("_animated");
    is_there.then(|| format!("{site}/avatars/{one}/{two}/{name}"))
}

/// The files of the pack among everything the app has installed: the pack's
/// own list names them.
fn curseforge_pieces(folder: &Path, record: &Value) -> Pieces {
    let listed = record["manifest"]["files"].as_array();
    let listed: Option<Vec<_>> = listed.map(|all| {
        let numbers = all.iter().map(|file| file["fileID"].as_u64());
        numbers.collect()
    });
    let addons = record["installedAddons"].as_array().into_iter().flatten();
    let pieces = addons.filter_map(|addon| {
        let file = &addon["installedFile"];
        let number = file["id"].as_u64();
        if listed.as_ref().is_some_and(|all| !all.contains(&number)) {
            return None;
        }
        let name = [
            &addon["fileNameOnDisk"],
            &file["fileNameOnDisk"],
            &file["fileName"],
        ];
        let name = name.into_iter().find_map(text)?;
        let name = name.strip_suffix(crate::pack::OFF).unwrap_or(&name);
        let folders = ["mods", "resourcepacks", "shaderpacks"];
        let path = folders.into_iter().find_map(|kind| {
            let path = format!("{kind}/{name}");
            crate::base::whereabouts(folder, &path).map(|_| path)
        });
        let piece = Piece {
            sha1: curseforge_sha1(file).unwrap_or_default(),
            size: file["fileLength"].as_u64().unwrap_or(0),
            urls: text(&file["downloadUrl"]).into_iter().collect(),
            item: Some(Item {
                site: Site::CurseForge,
                project: id(&addon["addonID"])?,
                version: number.map(|number| number.to_string()),
            }),
            page: page(&addon["webSiteURL"], file),
            ..Piece::default()
        };
        Some((path.unwrap_or_else(|| format!("mods/{name}")), piece))
    });
    pieces.collect()
}

/// The page to get a file of CurseForge's from, after that of its project.
fn page(project: &Value, file: &Value) -> Option<String> {
    let project = text(project)?;
    let is_its = project.starts_with("https://www.curseforge.com/");
    let file = id(&file["id"]).filter(|_| is_its)?;
    Some(format!("{project}/download/{file}"))
}

/// Its other checksum is an MD5.
fn curseforge_sha1(file: &Value) -> Option<String> {
    let mut hashes = file["hashes"].as_array()?.iter();
    hashes.find_map(|hash| {
        let kind = hash["type"].as_u64().or(hash["algo"].as_u64())?;
        (kind == 1).then(|| Some(text(&hash["value"])?.to_lowercase()))?
    })
}

fn java(value: &Value) -> Option<PathBuf> {
    whole(&text(value)?)
}

fn first_picture(folder: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(folder).ok()?.flatten();
    let mut all: Vec<_> = entries.map(|entry| entry.path()).collect();
    all.sort();
    all.into_iter().find(|path| {
        let kind = path.extension().and_then(|kind| kind.to_str());
        kind.is_some_and(|kind| matches!(kind, "png" | "jpg" | "jpeg" | "webp" | "gif"))
    })
}

fn prism(folder: &Path) -> Result<Theirs, Error> {
    let parts: prism::Parts = files::read_json(&folder.join(prism::PARTS))?;
    let shown = folder.display().to_string();
    let version = parts
        .version()
        .ok_or_else(|| Error::unreadable(shown, "no version of the game"))?;
    let bytes = fs::read(folder.join(prism::SETTINGS)).unwrap_or_default();
    let settings = prism::settings(&String::from_utf8_lossy(&bytes));
    let of = |key: &str| settings.get(key).filter(|value| !value.is_empty());
    let is = |key: &str| settings.get(key).is_some_and(|value| value == "true");
    let packs = folder.parent();
    let root = packs.and_then(Path::parent);
    let is_multimc = root.is_some_and(|root| root.join("multimc.cfg").is_file());
    let launcher = if is_multimc {
        Other::MultiMc
    } else {
        Other::Prism
    };
    let game = prism::GAMES.map(|name| folder.join(name));
    let game = game.iter().find(|game| game.is_dir()).unwrap_or(&game[0]);
    let name = of("name").cloned().unwrap_or_default();
    let mut pack = Theirs::new(launcher, folder, game.clone(), name, version);
    pack.memory_mb = prism::memory(&settings);
    pack.java_args = prism::java_args(&settings);
    if is("OverrideJavaLocation") {
        pack.java = of("JavaPath").and_then(|java| whole(java));
    }
    let number = |key: &str| of(key).and_then(|value| value.parse::<u64>().ok());
    pack.played = number("totalTimePlayed").unwrap_or(0);
    pack.last_played = number("lastLaunchTime").filter(|at| *at > 0);
    if is("ManagedPack")
        && let (Some(project), Some(version)) = (of("ManagedPackID"), of("ManagedPackVersionID"))
    {
        let site = match of("ManagedPackType").map(String::as_str) {
            Some("modrinth") => Some(Site::Modrinth),
            Some("flame") => Some(Site::CurseForge),
            _ => None,
        };
        let name = of("ManagedPackName").unwrap_or(&pack.name).clone();
        let called = of("ManagedPackVersionName").cloned().unwrap_or_default();
        pack.source =
            site.map(|site| source(site, project.clone(), version.clone(), &name, &called));
    }
    pack.group = packs.and_then(|packs| group(packs, folder));
    pack.icon = of("iconKey").and_then(|key| {
        let icons = root?.join("icons");
        let kinds = ["png", "jpg", "jpeg", "webp", "gif", "svg"];
        let names = kinds.iter().map(|kind| format!("{key}.{kind}"));
        let mut all = names.filter_map(|name| files::inside(&icons, &name).ok());
        all.find(|path| path.is_file())
    });
    pack.pieces = prism_pieces(folder, &pack.place.game);
    Ok(pack)
}

/// The name of the group a pack is shown in.
fn group(packs: &Path, folder: &Path) -> Option<String> {
    let all: Value = files::read_json(&packs.join("instgroups.json")).ok()?;
    let name = folder.file_name()?.to_str()?;
    let mut groups = all["groups"].as_object()?.iter();
    let (group, _) = groups.find(|(_, group)| {
        let members = group["instances"].as_array().into_iter().flatten();
        members
            .into_iter()
            .any(|member| member.as_str() == Some(name))
    })?;
    Some(group.clone())
}

/// What a pack listed, which Prism keeps, and what each mod is at its site.
fn prism_pieces(folder: &Path, game: &Path) -> Pieces {
    let list = files::read_json::<Value>(&folder.join("flame/manifest.json"));
    if let Ok(list) = list {
        return flame_pieces(&list, game);
    }
    let index = files::read_json::<mrpack::Index>(&folder.join("mrpack").join(mrpack::INDEX));
    let listed = index.map(|index| index.files).unwrap_or_default();
    let items = prism::items(&game.join("mods/.index"));
    let pieces = listed.into_iter().map(|file| {
        let name = file.path.rsplit('/').next().unwrap_or(&file.path);
        let piece = Piece {
            item: file
                .downloads
                .iter()
                .find_map(|url| mrpack::item(url))
                .or_else(|| items.get(name).cloned()),
            sha1: file.hashes.sha1.to_lowercase(),
            sha512: file.hashes.sha512,
            size: file.file_size,
            urls: file.downloads,
            ..Piece::default()
        };
        (file.path, piece)
    });
    pieces.collect()
}

/// The list of a pack of CurseForge's has only numbers. Prism has written down
/// beside the files which has which.
fn flame_pieces(list: &Value, game: &Path) -> Pieces {
    let listed = list["files"].as_array().into_iter().flatten();
    let listed: HashSet<String> = listed.filter_map(|file| id(&file["fileID"])).collect();
    let mut pieces = Pieces::new();
    for folder in ["mods", "resourcepacks", "shaderpacks"] {
        for note in prism::notes(&game.join(folder).join(".index")) {
            let is_listed = note.item.site == Site::CurseForge
                && note
                    .item
                    .version
                    .as_ref()
                    .is_some_and(|file| listed.contains(file));
            let path = format!("{folder}/{}", note.name);
            // Only the file itself says how long it is.
            let size = whereabouts(game, &path).and_then(|(file, _)| file.metadata().ok());
            if let (true, Some(sha1), Some(size)) = (is_listed, note.sha1, size) {
                let piece = Piece {
                    sha1,
                    size: size.len(),
                    item: Some(note.item),
                    ..Piece::default()
                };
                pieces.insert(path, piece);
            }
        }
    }
    pieces
}

fn ftb(folder: &Path, record: &Value) -> Option<Theirs> {
    // The pack's own list has the loader by its name and version.
    let manifest = files::read_json::<Value>(&folder.join(".ftbapp/version.json"));
    let manifest = manifest.unwrap_or_default();
    let targets: HashMap<String, (String, String)> = manifest["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|target| {
            let named = (text(&target["name"])?, text(&target["version"])?);
            Some((text(&target["type"])?, named))
        })
        .collect();
    let game = text(&record["mcVersion"])?;
    let own = targets.get("modloader").and_then(|(name, version)| {
        Some(LoaderVersion {
            kind: LoaderKind::parse(name)?,
            version: version.clone(),
        })
    });
    let loader = text(&record["modLoader"]).and_then(|id| loader_of_id(&id, &game));
    let version = Version {
        loader: loader.or(own),
        game,
    };
    let name = text(&record["name"]).unwrap_or_default();
    let mut pack = Theirs::new(Other::Ftb, folder, folder.to_owned(), name, version);
    pack.memory_mb = mb(&record["memory"]);
    pack.java_args = java_args(record["jvmArgs"].as_str().unwrap_or_default());
    if record["embeddedJre"].as_bool() == Some(false) {
        pack.java = java(&record["jrePath"]);
    }
    pack.played = record["totalPlayTime"].as_u64().unwrap_or(0) / 1000;
    pack.last_played = record["lastPlayed"]
        .as_u64()
        .filter(|at| *at > 0)
        .map(|at| at * 1000);
    if record["isImport"].as_bool() != Some(true)
        && let (Some(project), Some(version)) = (id(&record["id"]), id(&record["versionId"]))
    {
        // It has CurseForge's packs too.
        let site = if record["packType"].as_u64() == Some(1) {
            Site::CurseForge
        } else {
            Site::Ftb
        };
        let called = text(&record["version"]).unwrap_or_default();
        pack.source = Some(source(site, project, version, &pack.name, &called));
    }
    let files = manifest["files"].as_array().into_iter().flatten();
    let pieces = files.filter_map(|file| {
        let folder = file["path"].as_str()?.trim_start_matches("./");
        let folder = folder.trim_matches('/');
        let name = text(&file["name"])?;
        let path = match folder {
            "" | "." => name,
            folder => format!("{folder}/{name}"),
        };
        let number = &file["curseforge"];
        let piece = Piece {
            sha1: text(&file["sha1"])?.to_lowercase(),
            size: file["size"].as_u64()?,
            urls: std::iter::once(&file["url"])
                .chain(file["mirrors"].as_array().into_iter().flatten())
                .filter_map(text)
                .collect(),
            item: id(&number["project"]).map(|project| Item {
                site: Site::CurseForge,
                project,
                version: id(&number["file"]),
            }),
            ..Piece::default()
        };
        Some((path, piece))
    });
    pack.pieces = pieces.collect();
    Some(pack)
}

fn atlauncher(folder: &Path, record: &Value) -> Option<Theirs> {
    let about = &record["launcher"];
    let game = text(&record["id"])?;
    let loader = &about["loaderVersion"];
    let version = Version {
        loader: text(&loader["type"]).and_then(|kind| {
            let kind = kind.to_lowercase().replace("legacy", "").trim().to_owned();
            let version = text(&loader["rawVersion"]).or_else(|| text(&loader["version"]))?;
            Some(LoaderVersion {
                kind: LoaderKind::parse(&kind)?,
                version: crate::pack::loader_number(&version, &game),
            })
        }),
        game,
    };
    let name = text(&about["name"]).unwrap_or_default();
    let mut pack = Theirs::new(Other::AtLauncher, folder, folder.to_owned(), name, version);
    pack.memory_mb = mb(&about["maximumMemory"]);
    pack.java_args = java_args(about["javaArguments"].as_str().unwrap_or_default());
    pack.java = java(&about["javaPath"]);
    pack.last_played = about["lastPlayed"].as_str().and_then(time::read);
    let called = text(&about["version"]).unwrap_or_default();
    let sites = [
        (Site::Modrinth, "modrinthProject", "modrinthVersion"),
        (Site::CurseForge, "curseForgeProject", "curseForgeFile"),
        (Site::Ftb, "ftbPackManifest", "ftbPackVersionManifest"),
    ];
    pack.source = sites.into_iter().find_map(|(site, project, version)| {
        let (project, version) = (id(&about[project]["id"])?, id(&about[version]["id"])?);
        Some(source(site, project, version, &pack.name, &called))
    });
    let picture = folder.join("instance.png");
    pack.icon = picture.is_file().then_some(picture);
    pack.pieces = atlauncher_pieces(folder, about);
    Some(pack)
}

/// The mods it has put in, without those the person did.
fn atlauncher_pieces(folder: &Path, about: &Value) -> Pieces {
    let mods = about["mods"].as_array().into_iter().flatten();
    let pieces = mods.filter_map(|one| {
        if one["userAdded"].as_bool() == Some(true) {
            return None;
        }
        let name = text(&one["file"])?;
        let folders = ["mods", "resourcepacks", "shaderpacks"];
        let path = folders.into_iter().find_map(|kind| {
            let path = format!("{kind}/{name}");
            crate::base::whereabouts(folder, &path).map(|_| path)
        })?;
        let (theirs, file) = (&one["modrinthVersion"], &one["curseForgeFile"]);
        let mut files = theirs["files"].as_array().into_iter().flatten();
        let piece = if let Some(own) = files.find(|own| own["filename"] == one["file"]) {
            Piece {
                sha1: text(&own["hashes"]["sha1"])?,
                size: own["size"].as_u64()?,
                urls: text(&own["url"]).into_iter().collect(),
                item: Some(Item {
                    site: Site::Modrinth,
                    project: id(&theirs["project_id"])?,
                    version: id(&theirs["id"]),
                }),
                ..Piece::default()
            }
        } else {
            Piece {
                sha1: curseforge_sha1(file)?,
                size: file["fileLength"].as_u64()?,
                urls: text(&file["downloadUrl"]).into_iter().collect(),
                item: Some(Item {
                    site: Site::CurseForge,
                    project: id(&one["curseForgeProjectId"])?,
                    version: id(&file["id"]),
                }),
                page: page(&one["curseForgeProject"]["links"]["websiteUrl"], file),
                ..Piece::default()
            }
        };
        Some((path, piece))
    });
    pieces.collect()
}

fn gdlauncher(folder: &Path, record: &Value) -> Option<Theirs> {
    let about = &record["game_configuration"];
    let game = text(&about["version"]["release"])?;
    let loader = &about["version"]["modloaders"][0];
    let version = Version {
        loader: text(&loader["type"]).and_then(|kind| {
            Some(LoaderVersion {
                kind: LoaderKind::parse(&kind)?,
                version: crate::pack::loader_number(&text(&loader["version"])?, &game),
            })
        }),
        game,
    };
    let name = text(&record["name"]).unwrap_or_default();
    let inner = folder.join("instance");
    let mut pack = Theirs::new(Other::GdLauncher, folder, inner, name, version);
    pack.memory_mb = mb(&about["memory"]["max_mb"]);
    pack.java_args = java_args(about["extra_java_args"].as_str().unwrap_or_default());
    pack.java = java(&about["java_override"]["Path"]);
    pack.played = record["seconds_played"].as_u64().unwrap_or(0);
    pack.last_played = record["last_played"].as_str().and_then(time::read);
    let managed = &record["modpack"];
    let site = match managed["platform"].as_str() {
        Some("Modrinth") => Some((Site::Modrinth, "version_id")),
        Some("Curseforge") => Some((Site::CurseForge, "file_id")),
        _ => None,
    };
    pack.source = site.and_then(|(site, version)| {
        let (project, version) = (id(&managed["project_id"])?, id(&managed[version])?);
        Some(source(site, project, version, &pack.name, ""))
    });
    let picture = text(&record["icon"]).and_then(|name| files::inside(folder, &name).ok());
    pack.icon = picture.filter(|path| path.is_file());
    Some(pack)
}
