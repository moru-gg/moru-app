//! A Java for every version of the game, on a computer that has none: in the
//! store, without an installer, and next to whatever else is installed.
//!
//! Mojang's own builds come first, as the game is made with them. Where it
//! has none, Zulu and then Temurin have one.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::download::{Checksum, Fetch, Packed, worker};
use crate::error::Error;
use crate::files::{self, inside};
use crate::platform::{Arch, Os, Platform};
use crate::store::{Keep, Store};
use crate::version::{JavaVersion, compare};
use crate::{CancellationToken, Launcher};

const FRESH: Duration = Duration::from_secs(24 * 60 * 60);

/// Lies beside the folder of a Java that has all its files.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Record {
    pub major: u32,
    arch: String,
    pub version: String,
    /// In its folder.
    program: String,
    /// Somebody got it himself, and no pack has to need it.
    #[serde(default)]
    pub is_asked_for: bool,
}

/// A Java to run the game with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Java {
    pub program: PathBuf,
    pub major: u32,
    pub version: String,
    /// Who made it, where it says so.
    pub maker: Option<String>,
    /// Such a one has room for little more than a gigabyte.
    pub is_32_bit: bool,
}

/// A Java that is here, or what has to come for it.
pub(crate) enum Wanted {
    Here(Java),
    Coming(Box<Coming>),
}

pub(crate) struct Coming {
    folder: PathBuf,
    record: Record,
    pub files: Vec<Fetch>,
    links: Vec<(PathBuf, String)>,
    /// All of it in one file.
    archive: Option<PathBuf>,
}

impl Java {
    pub(crate) fn at(store: &Store, record: &Record) -> Self {
        Self {
            program: record.folder(store).join(&record.program),
            major: record.major,
            version: record.version.clone(),
            maker: None,
            is_32_bit: record.arch == "x86",
        }
    }

    /// The one that says what it does: for programs that are waited for.
    pub(crate) fn console(&self) -> PathBuf {
        console(&self.program)
    }
}

pub(crate) fn console(program: &Path) -> PathBuf {
    if program.ends_with("javaw.exe") {
        program.with_file_name("java.exe")
    } else {
        program.to_owned()
    }
}

impl Record {
    fn name(&self) -> String {
        format!("java-{}-{}", self.version, self.arch)
    }

    pub(crate) fn folder(&self, store: &Store) -> PathBuf {
        store.runtimes().join(self.name())
    }

    pub(crate) fn path(&self, store: &Store) -> PathBuf {
        store.runtimes().join(self.name() + ".json")
    }
}

/// Notes the Java that starts would take for `need`.
pub(crate) fn keep(store: &Store, need: &JavaVersion, platform: &Platform, keep: &mut Keep) {
    if let Some(record) = kept(store, need.major_version, processor(platform)) {
        keep.folder(record.folder(store));
        keep.file(record.path(store));
    }
}

/// Whether a start that needs this one has to get it first.
pub(crate) fn is_here(store: &Store, major: u32, platform: &Platform) -> bool {
    kept(store, major, processor(platform)).is_some()
}

/// The newest one that is whole. Mojang has several names for the same Java,
/// so its number is what counts.
fn kept(store: &Store, major: u32, arch: &str) -> Option<Record> {
    let records = fs::read_dir(store.runtimes()).ok()?.filter_map(|entry| {
        let path = entry.ok()?.path();
        if path.extension()? != "json" {
            return None;
        }
        files::read_json::<Record>(&path).ok()
    });
    records
        .filter(|record| record.major == major && record.arch == arch)
        .filter(|record| Java::at(store, record).program.is_file())
        .max_by(|left, right| compare(&left.version, &right.version))
}

impl Launcher {
    /// The Java for `need`: one that is here, whatever its age, or the files
    /// of the newest.
    pub(crate) async fn java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        cancel: &CancellationToken,
    ) -> Result<Wanted, Error> {
        let (store, major) = (self.0.store.clone(), need.major_version);
        let arch = processor(platform);
        let here = worker(move || {
            let record = kept(&store, major, arch)?;
            Some(Java::at(&store, &record))
        });
        if let Some(java) = here.await {
            return Ok(Wanted::Here(java));
        }
        self.newest_java(need, platform, cancel).await
    }

    /// The same, but not satisfied with an old one.
    pub(crate) async fn newest_java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        cancel: &CancellationToken,
    ) -> Result<Wanted, Error> {
        let mut first = None;
        for maker in [Maker::Mojang, Maker::Zulu, Maker::Temurin] {
            let coming = match maker {
                Maker::Mojang => self.mojang_java(need, platform, cancel).await,
                Maker::Zulu => self.zulu_java(need, platform, cancel).await,
                Maker::Temurin => self.temurin_java(need, platform, cancel).await,
            };
            match coming {
                Ok(Some(coming)) => {
                    let java = Java::at(&self.0.store, &coming.record);
                    let is_whole = coming.record.path(&self.0.store).is_file();
                    return Ok(if is_whole && java.program.is_file() {
                        Wanted::Here(java)
                    } else {
                        Wanted::Coming(Box::new(coming))
                    });
                }
                Ok(None) => {}
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) => {
                    first.get_or_insert(error);
                }
            }
        }
        Err(first.unwrap_or_else(|| Error::NoVersion {
            what: format!("Java {} for this computer", need.major_version),
        }))
    }

    async fn mojang_java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        cancel: &CancellationToken,
    ) -> Result<Option<Coming>, Error> {
        let name = match (platform.os, platform.arch) {
            (Os::Linux, Arch::X64) => "linux",
            (Os::Linux, Arch::X86) => "linux-i386",
            (Os::Mac, Arch::Arm64) => "mac-os-arm64",
            (Os::Mac, _) => "mac-os",
            (Os::Windows, Arch::Arm64) => "windows-arm64",
            (Os::Windows, Arch::X64) => "windows-x64",
            (Os::Windows, Arch::X86) => "windows-x86",
            (Os::Linux, Arch::Arm64) => return Ok(None),
        };
        let all: Value = self
            .list(&self.0.sites.java, "java.json", FRESH, cancel)
            .await?;
        let of = |component: &str| all[name][component].get(0);
        // The one for 1.18 is missing on some, and the one for 1.19 is the
        // same Java 17.
        let build = of(&need.component)
            .or_else(|| of("java-runtime-gamma").filter(|_| need.major_version == 17));
        let Some(build) = build else {
            return Ok(None);
        };
        let unreadable = |what: &str| Error::unreadable(&self.0.sites.java, what);
        let version = build["version"]["name"]
            .as_str()
            .ok_or_else(|| unreadable("a version"))?;
        let record = Record {
            major: need.major_version,
            arch: processor(platform).to_owned(),
            version: plain(version)?,
            program: match platform.os {
                Os::Windows => "bin/javaw.exe",
                Os::Mac => "jre.bundle/Contents/Home/bin/java",
                Os::Linux => "bin/java",
            }
            .to_owned(),
            is_asked_for: false,
        };
        let url = build["manifest"]["url"]
            .as_str()
            .ok_or_else(|| unreadable("a manifest"))?;
        let checksum = build["manifest"]["sha1"].as_str().and_then(Checksum::parse);
        let checksum = checksum.ok_or_else(|| unreadable("a bad checksum"))?;
        // Kept, so that a Java that has come halfway can be counted without
        // the network.
        let kept = self.0.store.lists().join(format!("java-{checksum}.json"));
        let list = Fetch::new(url, &kept, checksum).listed();
        self.0.downloads.get(vec![list], &|_| {}, cancel).await?;
        let manifest: Manifest = worker(move || files::read_json(&kept)).await?;
        let mut coming = Coming {
            folder: record.folder(&self.0.store),
            record,
            files: Vec::with_capacity(manifest.files.len()),
            links: Vec::new(),
            archive: None,
        };
        for (name, entry) in manifest.files {
            let path = inside(&coming.folder, &name)?;
            match entry {
                Entry::File {
                    downloads,
                    executable,
                } => {
                    let bad = || Error::unreadable(url, format!("a bad checksum for {name}"));
                    let raw = Checksum::parse(&downloads.raw.sha1).ok_or_else(bad)?;
                    let packed = downloads.lzma.map(|packed| {
                        Some(Packed {
                            checksum: Checksum::parse(&packed.sha1)?,
                            url: packed.url,
                            size: packed.size,
                        })
                    });
                    let file = Fetch::new(downloads.raw.url, path, raw).listed();
                    let mut file = file.size(downloads.raw.size);
                    file.packed = packed.map(|packed| packed.ok_or_else(bad)).transpose()?;
                    file.executable = executable;
                    coming.files.push(file);
                }
                Entry::Link { target } => coming.links.push((path, target)),
                Entry::Directory => {}
            }
        }
        Ok(Some(coming))
    }

    async fn zulu_java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        cancel: &CancellationToken,
    ) -> Result<Option<Coming>, Error> {
        #[derive(Deserialize)]
        struct Package {
            download_url: String,
            name: String,
            java_version: Vec<u32>,
            package_uuid: String,
        }
        #[derive(Deserialize)]
        struct Details {
            sha256_hash: String,
        }
        let os = system(platform, ["windows", "macos", "linux-glibc"]);
        let arch = processor(platform);
        let packing = if platform.os == Os::Linux {
            "tar.gz"
        } else {
            "zip"
        };
        let site = &self.0.sites.zulu;
        let major = need.major_version;
        let url = format!(
            "{site}/?java_version={major}&os={os}&arch={arch}&java_package_type=jre&latest=true\
             &archive_type={packing}&release_status=ga&javafx_bundled=false&crac_supported=false"
        );
        let found = self.0.downloads.text(&url, cancel).await?;
        let found: Vec<Package> = files::json(&found, site)?;
        let Some(package) = found
            .into_iter()
            .max_by(|left, right| left.java_version.cmp(&right.java_version))
        else {
            return Ok(None);
        };
        let url = format!("{site}/{}", plain(&package.package_uuid)?);
        let details = self.0.downloads.text(&url, cancel).await?;
        let details: Details = files::json(&details, &url)?;
        let version: Vec<_> = package.java_version.iter().map(u32::to_string).collect();
        // The size its details give is a few bytes off at times.
        let size = self.0.downloads.size(&package.download_url, cancel).await;
        self.archive(
            need,
            platform,
            format!("zulu-{}", version.join(".")),
            &package.name,
            package.download_url,
            (&details.sha256_hash, size),
        )
        .map(Some)
    }

    async fn temurin_java(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        cancel: &CancellationToken,
    ) -> Result<Option<Coming>, Error> {
        #[derive(Deserialize)]
        struct Release {
            binary: Binary,
            release_name: String,
        }
        #[derive(Deserialize)]
        struct Binary {
            package: Package,
        }
        #[derive(Deserialize)]
        struct Package {
            link: String,
            name: String,
            checksum: String,
        }
        let os = system(platform, ["windows", "mac", "linux"]);
        let arch = processor(platform);
        let site = &self.0.sites.temurin;
        let url = format!(
            "{site}/{}/hotspot?os={os}&architecture={arch}&image_type=jre&vendor=eclipse",
            need.major_version
        );
        let found = self.0.downloads.text(&url, cancel).await?;
        let found: Vec<Release> = files::json(&found, site)?;
        let Some(release) = found.into_iter().next() else {
            return Ok(None);
        };
        let package = release.binary.package;
        let version = release.release_name.replace('+', "_");
        let size = self.0.downloads.size(&package.link, cancel).await;
        self.archive(
            need,
            platform,
            format!("temurin-{version}"),
            &package.name,
            package.link,
            (&package.checksum, size),
        )
        .map(Some)
    }

    fn archive(
        &self,
        need: &JavaVersion,
        platform: &Platform,
        version: String,
        name: &str,
        url: String,
        (checksum, size): (&str, Option<u64>),
    ) -> Result<Coming, Error> {
        let checksum =
            Checksum::parse(checksum).ok_or_else(|| Error::unreadable(&url, "a bad checksum"))?;
        let record = Record {
            major: need.major_version,
            arch: processor(platform).to_owned(),
            version: plain(&version)?,
            // Every maker has it in another place.
            program: if platform.os == Os::Windows {
                "bin/javaw.exe"
            } else {
                "bin/java"
            }
            .to_owned(),
            is_asked_for: false,
        };
        let archive = inside(&self.0.store.runtimes(), name)?;
        Ok(Coming {
            folder: record.folder(&self.0.store),
            record,
            files: vec![Fetch::new(url, &archive, checksum).size(size).listed()],
            links: Vec::new(),
            archive: Some(archive),
        })
    }
}

enum Maker {
    Mojang,
    Zulu,
    Temurin,
}

/// The one of `names` for the system: Windows, macOS, Linux.
fn system(platform: &Platform, names: [&'static str; 3]) -> &'static str {
    match platform.os {
        Os::Windows => names[0],
        Os::Mac => names[1],
        Os::Linux => names[2],
    }
}

fn processor(platform: &Platform) -> &'static str {
    match platform.arch {
        Arch::X64 => "x64",
        Arch::X86 => "x86",
        Arch::Arm64 => "aarch64",
    }
}

/// A word that becomes a part of a file name.
fn plain(word: &str) -> Result<String, Error> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
    if word.is_empty() || !word.chars().all(is_plain) {
        return Err(Error::unreadable(word, "not the name of a version"));
    }
    Ok(word.to_owned())
}

#[derive(Deserialize)]
struct Manifest {
    files: std::collections::BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Entry {
    File {
        downloads: Downloads,
        #[serde(default)]
        executable: bool,
    },
    Link {
        target: String,
    },
    Directory,
}

#[derive(Deserialize)]
struct Downloads {
    raw: File,
    lzma: Option<File>,
}

#[derive(Deserialize)]
struct File {
    url: String,
    sha1: String,
    size: u64,
}

impl Coming {
    /// Its files have come: makes it a Java that can be run.
    pub(crate) async fn finish(self, store: &Store) -> Result<Java, Error> {
        let store = store.clone();
        worker(move || {
            let Self {
                folder,
                mut record,
                links,
                archive,
                ..
            } = self;
            if let Some(archive) = archive {
                record.program = unpack(&archive, &folder, &record.program)?;
            }
            for (path, target) in links {
                link(&path, &target)?;
            }
            files::write_json(&record.path(&store), &record)?;
            Ok(Java::at(&store, &record))
        })
        .await
    }
}

#[cfg(unix)]
fn link(path: &Path, target: &str) -> Result<(), Error> {
    if path.symlink_metadata().is_ok() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    std::os::unix::fs::symlink(target, path).map_err(|error| Error::file(path, error))
}

/// Mojang lists none for Windows.
#[cfg(not(unix))]
fn link(_: &Path, _: &str) -> Result<(), Error> {
    Ok(())
}

/// Lays `archive` out in `folder` and says where in it `program` is.
fn unpack(archive: &Path, folder: &Path, program: &str) -> Result<String, Error> {
    let part = files::part(folder);
    let done = unpack_into(archive, &part).and_then(|()| {
        let found = find(&part, program).ok_or_else(|| {
            Error::unreadable(
                archive.display().to_string(),
                format!("it has no {program}"),
            )
        })?;
        let _ = fs::remove_dir_all(folder);
        files::rename(&part, folder).map_err(|error| Error::file(folder, error))?;
        Ok(found)
    });
    let _ = fs::remove_dir_all(&part);
    if done.is_ok() {
        let _ = fs::remove_file(archive);
    }
    done
}

pub(crate) fn unpack_into(archive: &Path, folder: &Path) -> Result<(), Error> {
    let damaged =
        |error: &dyn std::fmt::Display| Error::unreadable(archive.display().to_string(), error);
    let file = fs::File::open(archive).map_err(|error| Error::file(archive, error))?;
    let file = io::BufReader::new(file);
    if archive
        .extension()
        .is_some_and(|extension| extension == "zip")
    {
        let mut zip = zip::ZipArchive::new(file).map_err(|error| damaged(&error))?;
        for index in 0..zip.len() {
            let mut member = zip.by_index(index).map_err(|error| damaged(&error))?;
            let name = member.name().map_err(|error| damaged(&error))?.into_owned();
            let path = inside(folder, name.trim_end_matches('/'))?;
            if member.is_dir() {
                continue;
            }
            if member.is_symlink() {
                let mut target = String::new();
                member
                    .read_to_string(&mut target)
                    .map_err(|error| damaged(&error))?;
                link(&path, &target)?;
                continue;
            }
            let is_program = member.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
            unpack_file(&mut member, &path, is_program)?;
        }
        return Ok(());
    }
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for member in tar.entries().map_err(|error| damaged(&error))? {
        let mut member = member.map_err(|error| damaged(&error))?;
        let name = member.path().map_err(|error| damaged(&error))?;
        let name = name.to_string_lossy().into_owned();
        let path = inside(folder, name.trim_end_matches('/'))?;
        let kind = member.header().entry_type();
        if kind.is_file() {
            let is_program = member.header().mode().is_ok_and(|mode| mode & 0o111 != 0);
            unpack_file(&mut member, &path, is_program)?;
        } else if kind.is_symlink() {
            let target = member.link_name().map_err(|error| damaged(&error))?;
            if let Some(target) = target {
                link(&path, &target.to_string_lossy())?;
            }
        }
    }
    Ok(())
}

fn unpack_file(from: &mut impl Read, to: &Path, is_program: bool) -> Result<(), Error> {
    let failed = |error| Error::file(to, error);
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|error| Error::file(folder, error))?;
    }
    let mut out = fs::File::create(to).map_err(failed)?;
    io::copy(from, &mut out).map_err(failed)?;
    #[cfg(unix)]
    if is_program {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(failed)?;
    }
    let _ = is_program;
    Ok(())
}

/// Where `program` is below `folder`: the shallowest, as a JDK has a second
/// one in its JRE.
fn find(folder: &Path, program: &str) -> Option<String> {
    let mut level = vec![PathBuf::new()];
    for _ in 0..6 {
        let here = level.iter().map(|above| above.join(program));
        if let Some(found) = here.into_iter().find(|path| {
            folder
                .join(path)
                .symlink_metadata()
                .is_ok_and(|found| found.is_file())
        }) {
            return Some(found.to_string_lossy().replace('\\', "/"));
        }
        level = level
            .iter()
            .flat_map(|above| {
                fs::read_dir(folder.join(above))
                    .into_iter()
                    .flatten()
                    .flatten()
            })
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| Some(entry.path().strip_prefix(folder).ok()?.to_owned()))
            .collect();
        level.sort();
    }
    None
}
