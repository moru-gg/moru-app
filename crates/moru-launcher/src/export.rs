//! Writing a pack into a file that other launchers open: a `.mrpack`, or a
//! ZIP as Prism and MultiMC make them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::base::Base;
use crate::catalog::Known;
use crate::download::worker;
use crate::error::Error;
use crate::files;
use crate::instance::{Instance, is_trace};
use crate::pack::mrpack::{self, Env, Hashes, INDEX, Index, Listed};
use crate::pack::{OFF, prism, sha1_of};
use crate::progress::{Stage, Tell, aloud};
use crate::{CancellationToken, Launcher};

const PIECE: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// A list of addresses with the settings beside it, which every launcher
    /// but the official one opens.
    #[default]
    Modrinth,
    /// All files as they are, for Prism and MultiMC.
    Prism,
}

/// What there is in a pack that could go into a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// How many mods and packs whoever opens it gets from their own sites,
    /// and their size.
    pub listed: usize,
    pub listed_bytes: u64,
    /// Mods and packs that no site has. They could only go into the file
    /// themselves, and who made them may not want that.
    pub homeless: Vec<Part>,
    /// All the rest: `config`, `options.txt`.
    pub parts: Vec<Part>,
}

/// A file, or a folder with all that is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// From the game folder on.
    pub path: String,
    pub files: usize,
    pub bytes: u64,
    /// Whether it is what makes the pack: not what one played, and nothing
    /// that is only on this computer.
    pub is_advised: bool,
}

/// What goes into a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub format: Format,
    pub name: String,
    /// As its maker counts: `1.0`.
    pub version: String,
    pub about: String,
    /// The mod Mangchi and the translations that were chosen for it.
    pub translations: bool,
    /// Paths out of [`Outline::parts`] and [`Outline::homeless`].
    pub parts: Vec<String>,
}

/// Folders with files that have a site of their own.
const FROM_SITES: [&str; 4] = ["mods/", "resourcepacks/", "shaderpacks/", "datapacks/"];

/// What makers put into their packs.
const ADVISED: [&str; 14] = [
    "config",
    "defaultconfigs",
    "kubejs",
    "scripts",
    "resourcepacks",
    "shaderpacks",
    "datapacks",
    "global_packs",
    "openloader",
    "resources",
    "patchouli_books",
    "mods",
    "options.txt",
    "optionsof.txt",
];

/// What nobody may get to see: signed-in accounts, and who was met where.
const SECRET: [&str; 9] = [
    "essential/",
    ".ias/",
    "config/ias",
    "meteor-client/",
    "usercache.json",
    "usernamecache.json",
    "command_history.txt",
    "realms_persistence.json",
    "launcher_",
];

/// What launchers and loaders keep beside a pack for themselves.
const BESIDE: [&str; 5] = [
    ".fabric/",
    ".quilt/",
    ".connector/",
    "mods/.index/",
    "mods/.connector/",
];

/// The files of a pack, sorted out.
struct Sorted {
    /// With an address, by path.
    listed: BTreeMap<String, Listed>,
    homeless: BTreeMap<String, u64>,
    rest: BTreeMap<String, u64>,
}

impl Launcher {
    /// What a pack has that could go into a file.
    pub async fn outline(
        &self,
        instance: &Instance,
        cancel: &CancellationToken,
    ) -> Result<Outline, Error> {
        let sorted = self.sort_out(instance, cancel).await?;
        let mut parts: BTreeMap<&str, Part> = BTreeMap::new();
        for (path, bytes) in &sorted.rest {
            let first = path.split('/').next().unwrap_or(path);
            let part = parts.entry(first).or_insert_with(|| Part {
                path: first.to_owned(),
                files: 0,
                bytes: 0,
                is_advised: ADVISED.contains(&first),
            });
            part.files += 1;
            part.bytes += bytes;
        }
        let homeless = sorted.homeless.into_iter().map(|(path, bytes)| Part {
            path,
            files: 1,
            bytes,
            is_advised: false,
        });
        Ok(Outline {
            listed: sorted.listed.len(),
            listed_bytes: sorted.listed.values().map(|file| file.file_size).sum(),
            homeless: homeless.collect(),
            parts: parts.into_values().collect(),
        })
    }

    /// Writes a pack into the file `to`, whole or not at all.
    pub async fn export(
        &self,
        instance: &Instance,
        wish: &Wish,
        to: &Path,
        tell: Tell<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Error> {
        let sorted = self.sort_out(instance, cancel).await?;
        let runs = self.runs_mangchi(&instance.version());
        let mangchi = self.0.mangchi.as_ref().filter(|_| runs);
        let export = Export {
            game: self.game_folder(instance),
            instance: instance.clone(),
            wish: wish.clone(),
            to: files::absolute(to)?,
            mangchi: mangchi.map(|mangchi| mangchi.jar.clone()),
            cancel: cancel.clone(),
        };
        aloud(tell, move |told| {
            export.write(sorted, &mut |stage| told(stage))
        })
        .await
    }

    async fn sort_out(
        &self,
        instance: &Instance,
        cancel: &CancellationToken,
    ) -> Result<Sorted, Error> {
        let (home, game) = (self.home(&instance.id)?, self.game_folder(instance));
        let ours = instance.mangchi.as_ref().map(|name| format!("mods/{name}"));
        let hosts = self.0.sites.pack_hosts.clone();
        let is_allowed = |url: &String| hosts.iter().any(|host| url.starts_with(host.as_str()));
        let found = worker(move || {
            let base = Base::read(&home)?;
            let mut rest = BTreeMap::new();
            let mut from_sites = Vec::new();
            for on_disk in files::all_in(&game) {
                let is_out = |names: &[&str]| names.iter().any(|name| on_disk.starts_with(name));
                if is_trace(&on_disk)
                    || is_out(&SECRET)
                    || is_out(&BESIDE)
                    || ours.as_deref() == Some(on_disk.strip_suffix(OFF).unwrap_or(&on_disk))
                {
                    continue;
                }
                let bytes = game
                    .join(&on_disk)
                    .metadata()
                    .map_or(0, |found| found.len());
                let plain = on_disk.strip_suffix(OFF).unwrap_or(&on_disk);
                let is_from_site = FROM_SITES.iter().any(|folder| {
                    let name = plain.strip_prefix(folder);
                    name.is_some_and(|name| {
                        !name.contains('/') && (name.ends_with(".jar") || name.ends_with(".zip"))
                    })
                });
                if is_from_site {
                    from_sites.push((on_disk, bytes));
                } else {
                    rest.insert(on_disk, bytes);
                }
            }
            let summed = from_sites.into_par_iter().map(|(on_disk, bytes)| {
                let plain = on_disk.strip_suffix(OFF).unwrap_or(&on_disk);
                let sha1 = match base.as_noted(&game, plain) {
                    Some(sha1) => sha1,
                    None => sha1_of(&game.join(&on_disk))?,
                };
                let piece = base.added.get(plain).or_else(|| base.pieces.get(plain));
                let piece = piece.filter(|piece| piece.sha1 == sha1);
                let urls = piece.map(|piece| piece.urls.clone()).unwrap_or_default();
                let sha512 = piece.and_then(|piece| piece.sha512.clone());
                Ok((on_disk, bytes, sha1, sha512, urls))
            });
            let summed = summed.collect::<Result<Vec<_>, Error>>()?;
            Ok::<_, Error>((summed, rest))
        });
        let (mut summed, rest) = found.await?;
        for (.., urls) in &mut summed {
            urls.retain(is_allowed);
        }
        // Those that came from somewhere else, and may be there all the same.
        let unknown: Vec<String> = summed
            .iter()
            .filter(|(.., sha512, urls)| urls.is_empty() || sha512.is_none())
            .map(|(_, _, sha1, ..)| sha1.clone())
            .collect();
        let known = if unknown.is_empty() {
            HashMap::new()
        } else {
            self.known(&unknown, cancel).await?
        };
        let mut sorted = Sorted {
            listed: BTreeMap::new(),
            homeless: BTreeMap::new(),
            rest,
        };
        for (on_disk, bytes, sha1, sha512, mut urls) in summed {
            let known: Option<&Known> = known.get(&sha1);
            if urls.is_empty() {
                urls.extend(known.and_then(|known| known.url.clone()));
                urls.retain(is_allowed);
            }
            let sha512 = sha512.or_else(|| known?.sha512.clone());
            // The format wants both of them.
            if urls.is_empty() || sha512.is_none() {
                sorted.homeless.insert(on_disk, bytes);
                continue;
            }
            let listed = Listed {
                path: on_disk.clone(),
                hashes: Hashes { sha1, sha512 },
                env: Some(Env {
                    client: "required".to_owned(),
                    server: "required".to_owned(),
                }),
                downloads: urls,
                file_size: bytes,
            };
            sorted.listed.insert(on_disk, listed);
        }
        Ok(sorted)
    }
}

struct Export {
    game: PathBuf,
    instance: Instance,
    wish: Wish,
    to: PathBuf,
    /// The mod's file, when moru has one.
    mangchi: Option<PathBuf>,
    cancel: CancellationToken,
}

impl Export {
    fn write(&self, sorted: Sorted, tell: &mut dyn FnMut(Stage)) -> Result<(), Error> {
        let part = files::part(&self.to);
        let done = self.fill(sorted, &part, tell).and_then(|()| {
            files::rename(&part, &self.to).map_err(|error| Error::file(&self.to, error))
        });
        if done.is_err() {
            let _ = fs::remove_file(&part);
        }
        done
    }

    fn fill(
        &self,
        mut sorted: Sorted,
        part: &Path,
        tell: &mut dyn FnMut(Stage),
    ) -> Result<(), Error> {
        let is_prism = self.wish.format == Format::Prism;
        // The one has them in it, the other only says where they are.
        let index = if is_prism {
            None
        } else {
            Some(self.index(std::mem::take(&mut sorted.listed))?)
        };
        let wished: HashSet<&str> = self.wish.parts.iter().map(String::as_str).collect();
        let is_wished = |path: &str| {
            let first = path.split('/').next().unwrap_or(path);
            wished.contains(first)
        };
        let homeless = sorted
            .homeless
            .keys()
            .filter(|path| wished.contains(path.as_str()));
        let mut all: Vec<&String> = homeless
            .chain(sorted.rest.keys().filter(|path| is_wished(path)))
            .collect();
        all.extend(sorted.listed.keys());
        let size = |path: &&String| {
            let found = sorted
                .homeless
                .get(*path)
                .or_else(|| sorted.rest.get(*path));
            found
                .copied()
                .unwrap_or_else(|| sorted.listed[*path].file_size)
        };
        let of = all.iter().map(size).sum();
        let failed = |error| Error::file(&self.to, error);
        let file = File::create(part).map_err(failed)?;
        let mut zip = ZipWriter::new(BufWriter::with_capacity(PIECE, file));
        let above = if is_prism { ".minecraft" } else { "overrides" };
        if let Some(index) = index {
            self.add(&mut zip, INDEX, &index)?;
        } else {
            self.add(&mut zip, prism::PARTS, &self.parts()?)?;
            self.add(&mut zip, prism::SETTINGS, self.settings().as_bytes())?;
        }
        if self.wish.translations {
            self.add_translations(&mut zip, above)?;
        }
        let mut bytes = 0;
        tell(Stage::Packing { bytes, of });
        for path in all {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let from = self.game.join(path);
            // The game deletes some of its files at any time.
            let Ok(file) = File::open(&from) else {
                continue;
            };
            let found = file.metadata().map_err(|error| Error::file(&from, error))?;
            zip.start_file(format!("{above}/{path}"), options(path, found.len()))
                .map_err(|error| failed(error.into()))?;
            let mut file = BufReader::with_capacity(PIECE, file);
            let mut buffer = vec![0; PIECE];
            loop {
                let read = match file.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(Error::file(from, error)),
                };
                zip.write_all(&buffer[..read]).map_err(failed)?;
                bytes += read as u64;
            }
            tell(Stage::Packing {
                bytes: bytes.min(of),
                of,
            });
        }
        let out = zip.finish().map_err(|error| failed(error.into()))?;
        let file = out
            .into_inner()
            .map_err(|error| failed(error.into_error()))?;
        file.sync_all().map_err(failed)
    }

    fn add(&self, zip: &mut Zipped, name: &str, bytes: &[u8]) -> Result<(), Error> {
        let started = zip.start_file(name, options(name, bytes.len() as u64));
        started
            .map_err(io::Error::from)
            .and_then(|()| zip.write_all(bytes))
            .map_err(|error| Error::file(&self.to, error))
    }

    /// The mod, and what it is to show first. It looks for both in the game
    /// folder, whoever starts the game.
    fn add_translations(&self, zip: &mut Zipped, above: &str) -> Result<(), Error> {
        let theirs = self.instance.mangchi.as_ref();
        let jar = theirs.map(|name| self.game.join("mods").join(name));
        let jar = jar.filter(|jar| jar.is_file()).or(self.mangchi.clone());
        let Some(jar) = jar else {
            return Ok(());
        };
        let name = jar.file_name().unwrap_or_default().to_string_lossy();
        self.add(zip, &format!("{above}/mods/{name}"), &files::read(&jar)?)?;
        let mut first = Vec::new();
        for (count, path) in self.instance.translations.iter().enumerate() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = format!("{}/{count}-{name}", crate::mangchi::GIVEN);
            self.add(zip, &format!("{above}/{name}"), &files::read(path)?)?;
            first.push(name);
        }
        if first.is_empty() {
            return Ok(());
        }
        let told = json!({"format": 1, "first": first}).to_string();
        let name = format!("{above}/{}", crate::mangchi::TOLD);
        self.add(zip, &name, told.as_bytes())
    }

    fn index(&self, listed: BTreeMap<String, Listed>) -> Result<Vec<u8>, Error> {
        let mut dependencies =
            BTreeMap::from([("minecraft".to_owned(), self.instance.game.clone())]);
        if let Some(loader) = &self.instance.loader {
            let name = mrpack::LOADERS
                .iter()
                .find(|(_, kind)| *kind == loader.kind);
            let (name, _) = name.ok_or_else(|| Error::unreadable(INDEX, loader.kind.name()))?;
            dependencies.insert((*name).to_owned(), loader.version.clone());
        }
        let index = Index {
            format_version: 1,
            game: "minecraft".to_owned(),
            version_id: self.wish.version.clone(),
            name: self.wish.name.clone(),
            summary: (!self.wish.about.is_empty()).then(|| self.wish.about.clone()),
            files: listed.into_values().collect(),
            dependencies,
        };
        serde_json::to_vec_pretty(&index).map_err(|error| Error::unreadable(INDEX, error))
    }

    fn parts(&self) -> Result<Vec<u8>, Error> {
        let part = |uid: &str, version: &str| prism::Part {
            uid: uid.to_owned(),
            version: Some(version.to_owned()),
            important: uid == prism::GAME,
        };
        let mut components = vec![part(prism::GAME, &self.instance.game)];
        if let Some(loader) = &self.instance.loader {
            let uid = prism::LOADERS.iter().find(|(_, kind)| *kind == loader.kind);
            components.extend(uid.map(|(uid, _)| part(uid, &loader.version)));
        }
        let parts = prism::Parts {
            components,
            format_version: 1,
        };
        serde_json::to_vec_pretty(&parts).map_err(|error| Error::unreadable(prism::PARTS, error))
    }

    fn settings(&self) -> String {
        let mut out = String::from("[General]\nConfigVersion=1.2\nInstanceType=OneSix\n");
        let mut line = |key: &str, value: &str| {
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("{key}=\"{}\"\n", value.replace('\n', "\\n")));
        };
        line("name", &self.wish.name);
        line("ExportVersion", &self.wish.version);
        line("notes", &self.wish.about);
        if let Some(mb) = self.instance.memory_mb.or(self.instance.advised_memory_mb) {
            line("OverrideMemory", "true");
            line("MaxMemAlloc", &mb.to_string());
        }
        if !self.instance.java_args.is_empty() {
            line("OverrideJavaArgs", "true");
            line("JvmArgs", &self.instance.java_args.join(" "));
        }
        out
    }
}

type Zipped = ZipWriter<BufWriter<File>>;

/// What is packed already is not packed once more.
fn options(name: &str, size: u64) -> SimpleFileOptions {
    let kind = name.rsplit('.').next().unwrap_or_default();
    let is_packed = ["jar", "zip", "png", "ogg", "gz", "jpg", "mca", "mcr"].contains(&kind);
    SimpleFileOptions::default()
        .compression_method(if is_packed {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        })
        .large_file(size > u64::from(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::game::{Shelf, World, open, put, put_json, sha1};
    use crate::fake::zipped;
    use crate::loader::{LoaderKind, LoaderVersion};
    use crate::setup::Version;

    /// A pack with something of everything, one mod of which Modrinth has.
    async fn pack() -> (World, Instance) {
        let listed = zipped(&[("fabric.mod.json", br#"{"id": "a"}"#)]);
        let mut shelf = Shelf::new();
        let file = put(&mut shelf, "/data/P/versions/V/a.jar", listed.clone());
        let known = json!({sha1(&listed): {
            "id": "V", "project_id": "P", "version_number": "1", "version_type": "release",
            "game_versions": ["1.21.1"], "loaders": ["fabric"], "date_published": "2026-01-01T00:00:00Z",
            "files": [{"url": file["url"], "filename": "a.jar",
                "size": listed.len(), "hashes": {"sha1": sha1(&listed), "sha512": "ab".repeat(64)}}],
        }});
        put_json(&mut shelf, "/modrinth/version_files", &known);
        let world = open(shelf).await;
        let version = Version {
            game: "1.21.1".to_owned(),
            loader: Some(LoaderVersion {
                kind: LoaderKind::Fabric,
                version: "0.16.10".to_owned(),
            }),
        };
        let mut instance = Instance::new("Pack", &version).unwrap();
        instance.memory_mb = Some(6144);
        let game = world.launcher.game_folder(&instance);
        for (name, bytes) in [
            ("mods/a.jar.disabled", listed.as_slice()),
            ("mods/own.jar", b"mine"),
            ("mods/mangchi-1.jar", b"the mod"),
            ("config/a.toml", b"a = 1"),
            ("options.txt", b"lang:ko_kr"),
            ("saves/World/level.dat", b"world"),
            ("essential/accounts.json", b"a token"),
            ("logs/latest.log", b"log"),
        ] {
            files::write(&game.join(name), bytes).unwrap();
        }
        let translation = world.folder.path().join("ko.json.gz");
        files::write(&translation, b"lines").unwrap();
        instance.translations = vec![translation];
        instance.mangchi = Some("mangchi-1.jar".to_owned());
        world.launcher.save(&instance).await.unwrap();
        (world, instance)
    }

    fn members(path: &Path) -> Vec<String> {
        let zip = crate::archive::Zip::open(path).unwrap();
        let mut names: Vec<_> = zip
            .members()
            .unwrap()
            .into_iter()
            .map(|member| member.name)
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn a_pack_in_a_file_has_addresses_for_what_is_not_ours() {
        let (world, instance) = pack().await;
        let cancel = CancellationToken::new();
        let outline = world.launcher.outline(&instance, &cancel).await.unwrap();
        assert_eq!(outline.listed, 1);
        assert_eq!(outline.homeless[0].path, "mods/own.jar");
        let parts: Vec<_> = outline
            .parts
            .iter()
            .map(|part| (part.path.as_str(), part.is_advised))
            .collect();
        assert_eq!(
            parts,
            [("config", true), ("options.txt", true), ("saves", false)]
        );

        let wish = Wish {
            name: "The \"Pack\"".to_owned(),
            version: "1.0".to_owned(),
            translations: true,
            parts: vec!["config".to_owned()],
            ..Wish::default()
        };
        let file = world.folder.path().join("pack.mrpack");
        let export = world
            .launcher
            .export(&instance, &wish, &file, &|_| {}, &cancel);
        export.await.unwrap();
        assert_eq!(
            members(&file),
            [
                "modrinth.index.json",
                "overrides/config/a.toml",
                "overrides/mangchi/given/0-ko.json.gz",
                "overrides/mangchi/launcher.json",
                "overrides/mods/mangchi-1.jar"
            ]
        );
        let pack = world.launcher.open_file(&file, &cancel).await.unwrap();
        assert_eq!(pack.version, instance.version());
        assert_eq!(pack.source.name, wish.name);
        let mine = &pack.pieces["mods/a.jar"];
        // It is off here, and will be there.
        assert!(mine.is_off);
        assert_eq!(mine.item.as_ref().unwrap().project, "P");
    }

    #[tokio::test]
    async fn prism_gets_all_files_and_the_memory() {
        let (world, instance) = pack().await;
        let cancel = CancellationToken::new();
        let wish = Wish {
            format: Format::Prism,
            name: "The \"Pack\"".to_owned(),
            version: "1.0".to_owned(),
            parts: vec!["options.txt".to_owned(), "mods/own.jar".to_owned()],
            ..Wish::default()
        };
        let file = world.folder.path().join("pack.zip");
        let export = world
            .launcher
            .export(&instance, &wish, &file, &|_| {}, &cancel);
        export.await.unwrap();
        let pack = world.launcher.open_file(&file, &cancel).await.unwrap();
        assert_eq!(pack.version, instance.version());
        assert_eq!(
            (pack.source.name, pack.source.version_name),
            (wish.name, wish.version)
        );
        assert_eq!(pack.advised_memory_mb, Some(6144));
        let names: Vec<_> = pack.pieces.keys().map(String::as_str).collect();
        assert_eq!(names, ["mods/a.jar", "mods/own.jar", "options.txt"]);
        assert!(pack.pieces["mods/a.jar"].is_off);
    }

    #[tokio::test]
    async fn a_file_is_there_whole_or_not_at_all() {
        let (world, instance) = pack().await;
        let cancel = CancellationToken::new();
        let wish = Wish {
            parts: vec!["config".to_owned()],
            ..Wish::default()
        };
        let folder = world.folder.path().join("out");
        let nowhere = folder.join("missing/pack.mrpack");
        let export = world
            .launcher
            .export(&instance, &wish, &nowhere, &|_| {}, &cancel);
        assert_eq!(export.await.unwrap_err().code(), "file");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("pack.mrpack");
        let stop = |stage| {
            if matches!(stage, Stage::Packing { .. }) {
                cancel.cancel();
            }
        };
        let export = world
            .launcher
            .export(&instance, &wish, &file, &stop, &cancel);
        // It may have been through before anybody said stop.
        match export.await {
            Ok(()) => assert!(file.is_file()),
            Err(error) => {
                assert_eq!(error.code(), "cancelled");
                assert!(files::all_in(&folder).is_empty());
            }
        }
    }
}
