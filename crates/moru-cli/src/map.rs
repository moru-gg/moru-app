//! `moru map`: what a map shows and where, what comes out of its translation,
//! and translations to share without the map.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use moru_core::cause::at;
use moru_core::scanner::Scanner;
use moru_core::world::look::Looks;
use moru_core::world::{self, IfChanged, MapSource, MapUndo, MapWay, Originals, patch, pictures};
use moru_runtime::pictures::FontShelf;
use moru_runtime::{MapPlaces, PackName, SavedMap};
use moru_translate::job::JobDir;
use serde_json::json;

use crate::glossary::data_dir;
use crate::translate::map_way;

#[derive(Subcommand)]
pub enum MapCommand {
    /// The map's texts as a player meets them: what is read together, who
    /// sees it, when and where.
    Scenes {
        /// A world folder, or the zip a map is shared as.
        map: PathBuf,
        /// Source locale (xx_yy).
        #[arg(long, default_value = "en_us")]
        source: String,
        /// The resource pack the map is played with, instead of the one it
        /// has itself: a zip, a folder, or a `.mrpack` with one in it.
        #[arg(long)]
        pack: Option<PathBuf>,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Write the pictures on the map's map items into a folder: each as
    /// `<id>.png`, and where they hang as `pictures.json`.
    Pictures {
        /// A world folder, or the zip a map is shared as.
        map: PathBuf,
        /// The folder for them, made when it is not there.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// How a row looks where it stands in the game: a sign with its lines, a
    /// page of a book, a message.
    Look {
        /// A world folder, or the zip a map is shared as.
        map: PathBuf,
        /// The row's list, as `scenes` names it: `signs/overworld`. Without
        /// one every row of the map.
        file: Option<String>,
        /// The row's key there. Without one every row of the list.
        key: Option<String>,
        /// Its translation.
        #[arg(long, requires = "key")]
        text: Option<String>,
        /// Source locale (xx_yy).
        #[arg(long, default_value = "en_us")]
        source: String,
        /// Target locale, in which the game says its own words around the
        /// translation.
        #[arg(long, default_value = "ko_kr")]
        target: String,
        /// The resource pack the map is played with, instead of the one it
        /// has itself: a zip, a folder, or a `.mrpack` with one in it.
        #[arg(long)]
        pack: Option<PathBuf>,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Write a finished job's map once more, as its review has it now, in the
    /// way it was made or in another.
    Save {
        /// ID reported by `translate`.
        job: String,
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// What comes out, as with `translate` (default: what came out of the
        /// job). A way that needs more lines is one to `--resume` the job in.
        #[arg(long, value_parser = map_way)]
        output: Option<MapWay>,
        /// A folder for it, or the new map, a zip when it ends in `.zip`, or
        /// the new pack. Without it a world folder is changed where it is,
        /// which `undo` takes back.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Take a job's translation out of the world folder it is in, and out of
    /// its resource packs: every file is what it was, byte for byte.
    Undo {
        /// ID reported by `translate`.
        job: String,
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// What becomes of files that somebody changed since, mostly by
        /// playing: `ask` only says which they are, `keep` takes nothing but
        /// the translation out of them, and `lose` brings their originals back.
        #[arg(long, value_parser = if_changed, default_value = "ask")]
        changed: IfChanged,
    },
    /// Write a job's translation without the map, for others who have it.
    Patch {
        /// ID reported by `translate`.
        job: String,
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// The new file, usually `<name>.moru-map`.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Write a copy of a map with the translation of a `.moru-map` file.
    Apply {
        /// A world folder, or the zip a map is shared as. It is only read.
        map: PathBuf,
        patch: PathBuf,
        /// The resource pack the map is played with, instead of the one it
        /// has itself: a zip, a folder, or a `.mrpack` with one in it.
        #[arg(long)]
        pack: Option<PathBuf>,
        /// The copy, a zip when it ends in `.zip`, or a folder for it.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// What tells the map's text from any other's, however long it was
    /// played.
    Fingerprint { map: PathBuf },
}

pub fn run(command: MapCommand) -> Result<ExitCode, String> {
    match command {
        MapCommand::Scenes {
            map,
            source,
            pack,
            json,
        } => {
            let pack = pack.as_deref().map(world::find_pack).transpose()?;
            let map = MapSource {
                pack: pack.as_deref(),
                ..(&map).into()
            };
            scenes(map, &source, json)
        }
        MapCommand::Pictures { map, out } => write_pictures(&map, &out),
        MapCommand::Look {
            map,
            file,
            key,
            text,
            source,
            target,
            pack,
            json,
        } => {
            let pack = pack.as_deref().map(world::find_pack).transpose()?;
            let map = MapSource {
                pack: pack.as_deref(),
                ..(&map).into()
            };
            let mut looks = Looks::open(map, &source, &target)?;
            let row = (file.as_deref(), key.as_deref());
            crate::look::run(&mut looks, row, text.as_deref(), json)
        }
        MapCommand::Save {
            job,
            data_dir: data,
            output,
            out,
        } => {
            let data = data_dir(data.as_deref())?;
            let job = JobDir::open(&data.join("jobs"), &job).map_err(|error| error.to_string())?;
            save(&job, &data, output, out.as_deref())
        }
        MapCommand::Undo {
            job,
            data_dir: data,
            changed,
        } => {
            let jobs = data_dir(data.as_deref())?.join("jobs");
            let job = JobDir::open(&jobs, &job).map_err(|error| error.to_string())?;
            let undone = Originals::of(&job.dir).undo(changed)?;
            crate::print_json(&json!(undone));
            Ok(match undone {
                MapUndo::Undone { .. } => ExitCode::SUCCESS,
                MapUndo::Open | MapUndo::Changed { .. } => ExitCode::FAILURE,
            })
        }
        MapCommand::Patch {
            job,
            data_dir: data,
            out,
        } => {
            let data = data_dir(data.as_deref())?;
            let job = JobDir::open(&data.join("jobs"), &job).map_err(|error| error.to_string())?;
            let written = moru_runtime::map_patch(&job, FontShelf::of(&data), &out)?;
            crate::print_withheld(&written.withheld);
            crate::print_json(&json!(written));
            Ok(ExitCode::SUCCESS)
        }
        MapCommand::Apply {
            map,
            patch,
            pack,
            out,
        } => {
            let pack = pack.as_deref().map(world::find_pack).transpose()?;
            let map = MapSource {
                pack: pack.as_deref(),
                ..(&map).into()
            };
            let applied = moru_runtime::apply_map_patch(map, &patch, &out)?;
            for row in &applied.refused {
                let reasons = row.reasons.join("; ");
                eprintln!("left out: {} / {}: {reasons}", row.source_path, row.key);
            }
            crate::print_json(&json!(applied));
            Ok(ExitCode::SUCCESS)
        }
        MapCommand::Fingerprint { map } => {
            println!("{}", patch::fingerprint(&map)?);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn if_changed(changed: &str) -> Result<IfChanged, String> {
    match changed {
        "ask" => Ok(IfChanged::Ask),
        "keep" => Ok(IfChanged::Keep),
        "lose" => Ok(IfChanged::Lose),
        _ => Err("choose ask, keep or lose".to_owned()),
    }
}

/// Write the job's map to `out` in the way it was made, or in another `way`
/// that needs no more of its lines.
pub(crate) fn save(
    job: &JobDir,
    data: &Path,
    way: Option<MapWay>,
    out: Option<&Path>,
) -> Result<ExitCode, String> {
    let own = job.record.options.map_way();
    let way = way.unwrap_or(own);
    let left = match way == own {
        true => 0,
        false => moru_runtime::map_lines_left(job, way)?,
    };
    if left > 0 {
        return Err(format!(
            "scope-needs-run: {left} lines have no translation yet: \
             moru translate --resume {} --output {}",
            job.record.id,
            json!(way).as_str().unwrap_or_default(),
        ));
    }
    let saved = save_as(job, FontShelf::of(data), way, out)?;
    crate::print_withheld(&saved.withheld);
    crate::print_json(&json!(saved));
    Ok(ExitCode::SUCCESS)
}

/// Write what comes out of the job's map in this `way` into the folder `out`,
/// or to that new path; without one where it is played, and for a map that is
/// a zip into the job's own folder.
pub(crate) fn save_as(
    job: &JobDir,
    fonts: FontShelf<'_>,
    way: MapWay,
    out: Option<&Path>,
) -> Result<SavedMap, String> {
    let name = PackName::folder(job);
    let zip = Path::new(&job.record.modpack).is_file();
    let places = match out {
        Some(out) => MapPlaces::new(job, way, &name, out, zip),
        None => match MapPlaces::in_place(job, way, &name)? {
            Some(places) => places,
            None => {
                let out = job.dir.join("export");
                fs::create_dir_all(&out).map_err(|error| at(out.display(), error).to_string())?;
                MapPlaces::new(job, way, &name, &out, zip)
            }
        },
    };
    moru_runtime::save_map(job, fonts, &places, &|_| ())
}

fn write_pictures(map: &Path, out: &Path) -> Result<ExitCode, String> {
    let found = pictures::pictures(map)?;
    fs::create_dir_all(out).map_err(|error| at(out.display(), error).to_string())?;
    let write = |name: String, bytes: &[u8]| {
        let path = out.join(name);
        fs::write(&path, bytes).map_err(|error| at(path.display(), error).to_string())
    };
    let mut listed = Vec::with_capacity(found.len());
    for (picture, pixels) in &found {
        write(format!("{}.png", picture.id), &pixels.png()?)?;
        listed.push(json!(picture));
    }
    let listed = json!(listed);
    write(
        "pictures.json".to_owned(),
        format!("{listed:#}\n").as_bytes(),
    )?;
    crate::print_json(&listed);
    Ok(ExitCode::SUCCESS)
}

fn scenes(map: MapSource<'_>, source: &str, as_json: bool) -> Result<ExitCode, String> {
    // The target only decides which of the pack's languages count as done.
    let target = if source == "ko_kr" { "en_us" } else { "ko_kr" };
    let scan = Scanner::new(source, target, &[])
        .with_map_pack(map.pack)
        .scan(map.save)
        .map_err(|error| error.to_string())?;
    if scan.map.is_none() {
        return Err(format!("{} is not a map", map.save.display()));
    }
    let text = |file: &str, key: &str| {
        scan.file(file)
            .and_then(|file| file.entries.as_ref()?.get(key))
            .cloned()
            .unwrap_or_default()
    };
    if as_json {
        let scenes: Vec<_> = scan
            .scenes
            .iter()
            .map(|scene| {
                let mut value = json!(scene);
                let texts = scene.rows.iter().map(|row| text(&row.file, &row.key));
                value["texts"] = texts.collect::<Vec<_>>().into();
                value
            })
            .collect();
        crate::print_json(&scenes.into());
        return Ok(ExitCode::SUCCESS);
    }
    for scene in &scan.scenes {
        println!(
            "[{}] {}",
            json!(scene.kind).as_str().unwrap_or(""),
            scene.id
        );
        println!("  {}", scene.about);
        for (index, row) in scene.rows.iter().enumerate() {
            let note = scene.notes.get(index).filter(|note| !note.is_empty());
            let note = note.map_or_else(String::new, |note| format!("({note}) "));
            println!(
                "  {}. {note}{}",
                index + 1,
                json!(text(&row.file, &row.key))
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}
