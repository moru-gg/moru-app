//! Modrinth's app keeps its packs in a database. It is only read, also while
//! the app is open.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, Row};

use super::{Other, Theirs, source};
use crate::error::Error;
use crate::loader::{LoaderKind, LoaderVersion};
use crate::pack::loader_number;
use crate::setup::Version;
use crate::sites::Site;

const DATABASE: &str = "app.db";

/// As the app has it since the middle of 2026.
const NEW: &str = "SELECT i.path, i.name, i.icon_path, i.last_played,
    i.submitted_time_played + i.recent_time_played,
    c.game_version, c.loader, c.loader_version, l.modrinth_project_id, l.modrinth_version_id
    FROM instances i
    JOIN instance_content_sets c ON c.id = i.applied_content_set_id
    LEFT JOIN instance_links l ON l.instance_id = i.id";
const OLD: &str = "SELECT path, name, icon_path, last_played,
    submitted_time_played + recent_time_played,
    game_version, mod_loader, mod_loader_version, linked_project_id, linked_version_id
    FROM profiles";

/// None when there is no app in `root`.
pub(super) fn packs(root: &Path) -> Result<Vec<Theirs>, Error> {
    // Earlier moru versions kept the profiles folder, not the app folder.
    let root = root
        .file_name()
        .filter(|name| name.eq_ignore_ascii_case("profiles"))
        .and_then(|_| root.parent())
        .filter(|parent| parent.join(DATABASE).is_file())
        .unwrap_or(root);
    let path = root.join(DATABASE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    read(root, &path).map_err(|error| Error::unreadable(path.display().to_string(), error))
}

fn read(root: &Path, path: &Path) -> rusqlite::Result<Vec<Theirs>> {
    // With the app closed there is no second file, and SQLite would make one
    // to read this. Told that nobody writes, it does not.
    let is_open = root.join(format!("{DATABASE}-wal")).exists();
    let quiet = if is_open { "" } else { "&immutable=1" };
    let address = format!("file:{}?mode=ro{quiet}", in_address(path));
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let database = Connection::open_with_flags(address, flags)?;
    let moved = "SELECT custom_dir FROM settings";
    let moved = database.query_row(moved, [], |row| row.get::<_, Option<String>>(0));
    let folder = moved.ok().flatten().filter(|folder| !folder.is_empty());
    let folder = folder.map_or_else(|| root.to_owned(), Into::into);
    let profiles = folder.join("profiles");
    let is_new =
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'instance_content_sets'";
    let is_new = database.query_row(is_new, [], |_| Ok(())).is_ok();
    let mut question = database.prepare(if is_new { NEW } else { OLD })?;
    let all = question.query_map([], |row| pack(&profiles, row))?;
    let mut packs = Vec::new();
    for pack in all {
        let pack = pack?;
        if pack.place.game.is_dir() {
            packs.push(pack);
        }
    }
    Ok(packs)
}

fn pack(profiles: &Path, row: &Row<'_>) -> rusqlite::Result<Theirs> {
    let folder = profiles.join(row.get::<_, String>(0)?);
    let game: String = row.get(5)?;
    let kind = LoaderKind::parse(&row.get::<_, String>(6)?);
    let number: Option<String> = row.get(7)?;
    let version = Version {
        loader: kind.zip(number).map(|(kind, number)| LoaderVersion {
            kind,
            version: loader_number(&number, &game),
        }),
        game,
    };
    let mut pack = Theirs::new(
        Other::Modrinth,
        &folder,
        folder.clone(),
        row.get(1)?,
        version,
    );
    pack.icon = row
        .get::<_, Option<String>>(2)?
        .map(Into::into)
        .filter(|path: &std::path::PathBuf| path.is_file());
    let seconds = |number: Option<i64>| number.and_then(|number| u64::try_from(number).ok());
    pack.last_played = seconds(row.get(3)?).map(|at| at * 1000);
    pack.played = seconds(row.get(4)?).unwrap_or(0);
    let linked: (Option<String>, Option<String>) = (row.get(8)?, row.get(9)?);
    if let (Some(project), Some(version)) = linked {
        pack.source = Some(source(Site::Modrinth, project, version, &pack.name, ""));
    }
    Ok(pack)
}

/// A path as an address has it.
fn in_address(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut out = String::with_capacity(path.len() + 8);
    if !path.starts_with('/') {
        // `C:/…` stands behind an empty name of a computer.
        out.push_str("///");
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
