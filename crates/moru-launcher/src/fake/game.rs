//! A whole site on this computer, with a game of a few bytes.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::{Reply, Site, UnderWay};
use crate::download::Checksum;
use crate::platform::{Arch, Os, Platform};
use crate::sites::Sites;
use crate::{Config, Launcher};

/// What the site has, by its path. Lists name addresses, so it is filled
/// when the address is known.
pub(crate) type Shelf = BTreeMap<String, Vec<u8>>;

pub(crate) struct World {
    pub(crate) launcher: Launcher,
    pub(crate) site: Site,
    pub(crate) folder: tempfile::TempDir,
    /// What the site has, now that its address is known.
    pub(crate) shelf: Arc<Mutex<Shelf>>,
    pub(crate) line: Arc<Mutex<Line>>,
}

/// What lies between moru and the site.
#[derive(Default)]
pub(crate) struct Line {
    /// The network is gone after so many bytes more.
    pub(crate) holds: Option<usize>,
    /// How much of everything came through, by its path.
    pub(crate) sent: BTreeMap<String, usize>,
    /// The site thinks for so long before it sends the file at this path.
    pub(crate) thinks: Option<(String, Duration)>,
}

impl World {
    /// moru, opened again.
    pub(crate) fn again(&self) -> Launcher {
        let config = Config::new(self.launcher.root(), "test");
        let platform = self.launcher.0.platform.clone();
        Launcher::with(config, platform, Sites::at(&self.site.origin)).unwrap()
    }
}

pub(crate) fn sha1(bytes: &[u8]) -> String {
    Checksum::sha1_of(bytes).to_string()
}

/// `{url, sha1, size}` of a file it puts on the shelf.
pub(crate) fn put(shelf: &mut Shelf, path: &str, bytes: impl Into<Vec<u8>>) -> Value {
    let bytes = bytes.into();
    let listed = json!({"url": format!("ORIGIN{path}"), "sha1": sha1(&bytes), "size": bytes.len()});
    shelf.insert(path.to_owned(), bytes);
    listed
}

pub(crate) fn put_json(shelf: &mut Shelf, path: &str, value: &Value) -> Value {
    put(shelf, path, value.to_string())
}

/// `java`, which in these tests is a shell script: it does what the loader's
/// programs would.
pub(crate) const JAVA: &str = "#!/bin/sh\n";

pub(crate) fn world_with(java: &str, fill: impl FnOnce(&mut Shelf, &mut Value)) -> Shelf {
    let mut shelf = Shelf::new();
    let java = put(&mut shelf, "/java/bin", java);
    let manifest = json!({"files": {
        "bin": {"type": "directory"},
        "bin/java": {"type": "file", "executable": true, "downloads": {"raw": java}},
        "lib/link": {"type": "link", "target": "../bin/java"},
    }});
    let manifest = put_json(&mut shelf, "/java/manifest", &manifest);
    let build = json!([{"manifest": manifest, "version": {"name": "21.0.1"}}]);
    let list = json!({"linux": {"java-runtime-delta": build}});
    put_json(&mut shelf, "/java.json", &list);

    let sound = put(&mut shelf, "/unused", "a sound");
    let hash = sound["sha1"].as_str().unwrap().to_owned();
    shelf.insert(
        format!("/assets/{}/{hash}", &hash[..2]),
        b"a sound".to_vec(),
    );
    let music = sha1(b"music");
    shelf.insert(
        format!("/assets/{}/{music}", &music[..2]),
        b"music".to_vec(),
    );
    let index = json!({"objects": {
        "minecraft/sounds/a.ogg": {"hash": hash, "size": 7},
        "minecraft/sounds/music/b.ogg": {"hash": music, "size": 5},
    }});
    let mut index = put_json(&mut shelf, "/index", &index);
    index["id"] = json!("17");

    let client = put(&mut shelf, "/client", "the game");
    let mut library = put(&mut shelf, "/libraries/a/b/1/b-1.jar", "a library");
    library["path"] = json!("a/b/1/b-1.jar");
    let mut game = json!({
        "id": "1.21.1", "type": "release", "mainClass": "Main",
        "javaVersion": {"component": "java-runtime-delta", "majorVersion": 21},
        "assetIndex": index,
        "downloads": {"client": client},
        "libraries": [{"name": "a:b:1", "downloads": {"artifact": library}}],
        "arguments": {
            "game": ["--version", "${version_name}"],
            "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
        },
    });
    fill(&mut shelf, &mut game);
    let mut game = put_json(&mut shelf, "/game.json", &game);
    game["id"] = json!("1.21.1");
    game["type"] = json!("release");
    game["releaseTime"] = json!("2024-08-08T12:24:45+00:00");
    let mut next = game.clone();
    next["id"] = json!("1.21.2");
    let latest = json!({"release": "1.21.2", "snapshot": "1.21.2"});
    let list = json!({"latest": latest, "versions": [next, game]});
    put_json(&mut shelf, "/games.json", &list);
    shelf
}

pub(crate) async fn open(shelf: Shelf) -> World {
    // The addresses are in the files, and so in their checksums: the site has
    // to be known first.
    let shelf = Arc::new(Mutex::new(shelf));
    let line = Arc::new(Mutex::new(Line::default()));
    let (served, through) = (shelf.clone(), line.clone());
    let under_way = UnderWay::default();
    let site = Site::new(move |request| {
        let path = request.path.split('?').next().unwrap_or_default();
        let reply = match served.lock().unwrap().get(path) {
            Some(bytes) => Reply::file(request, bytes),
            None => Reply::new(404, ""),
        };
        let mut line = through.lock().unwrap();
        let long = line.thinks.as_ref().filter(|(of, _)| of == path);
        let reply = reply.after(long.map_or(Duration::ZERO, |(_, long)| *long));
        let (much, holds) = (reply.body.len(), line.holds.unwrap_or(usize::MAX));
        let sent = much.min(holds);
        *line.sent.entry(path.to_owned()).or_default() += sent;
        line.holds = line.holds.map(|holds| holds - sent);
        match sent {
            0 if much > 0 => Reply::nothing_after(&under_way),
            sent if sent < much => reply.broken_after(sent).among(&under_way),
            _ if line.holds.is_some() => reply.among(&under_way),
            _ => reply,
        }
    })
    .await;
    place_at(&mut shelf.lock().unwrap(), &site.origin);
    let folder = tempfile::tempdir().unwrap();
    let config = Config::new(folder.path().join("moru"), "test");
    let platform = Platform {
        os: Os::Linux,
        arch: Arch::X64,
        windows: None,
    };
    let launcher = Launcher::with(config, platform, Sites::at(&site.origin)).unwrap();
    World {
        launcher,
        site,
        folder,
        shelf,
        line,
    }
}

/// Puts the real address into every list, from the innermost on, and the
/// checksums that change with it.
fn place_at(shelf: &mut Shelf, origin: &str) {
    loop {
        let mut changed = Vec::new();
        for (path, bytes) in shelf.iter() {
            let Ok(text) = str::from_utf8(bytes) else {
                continue;
            };
            // Only when nothing it lists is still to be changed.
            let waits = text.split("ORIGIN").skip(1).any(|rest| {
                let listed = rest.split('"').next().unwrap_or_default();
                shelf.get(listed).is_some_and(|bytes| {
                    listed != path && String::from_utf8_lossy(bytes).contains("ORIGIN")
                })
            });
            if text.contains("ORIGIN") && !waits {
                changed.push((path.clone(), text.replace("ORIGIN", origin)));
            }
        }
        if changed.is_empty() {
            return;
        }
        for (path, text) in changed {
            let old = shelf.insert(path, text.clone().into_bytes()).unwrap();
            let (old_sum, new_sum) = (sha1(&old), sha1(text.as_bytes()));
            for bytes in shelf.values_mut() {
                if let Ok(other) = str::from_utf8(bytes)
                    && other.contains(&old_sum)
                {
                    // The list gives the size beside the checksum.
                    let old = format!("\"sha1\":\"{old_sum}\",\"size\":{}", old.len());
                    let new = format!("\"sha1\":\"{new_sum}\",\"size\":{}", text.len());
                    *bytes = other
                        .replace(&old, &new)
                        .replace(&old_sum, &new_sum)
                        .into_bytes();
                }
            }
        }
    }
}
