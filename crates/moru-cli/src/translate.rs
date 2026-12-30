//! `moru translate`: take a modpack or a map to a finished translation as a
//! durable job (names, translation, review and what the review refused), then
//! export the resource pack and overrides with `moru.lock` beside them, or the
//! map in the way it was asked for.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use moru_core::glossary::store::is_locale;
use moru_core::scanner::minecraft_version;
use moru_core::world::{self, MapWay};
use moru_runtime::pictures::{self, FontShelf};
use moru_translate::job::now_ms;
use moru_translate::prompt::{SpeechLevel, TermStyle};
use moru_translate::scope;
use moru_translate::{
    Elsewhere, JobDir, JobOptions, JobRecord, JobState, PackFacts, Pictures, Quality, ReviewDepth,
    Stop,
};
use serde_json::json;

use crate::whole::{self, Inputs, RunArgs, model_id};

#[derive(Args)]
pub struct TranslateArgs {
    /// The modpack folder, or a map's world folder or zip. Optional with
    /// `--resume` (the job knows it).
    modpack: Option<PathBuf>,
    /// Target Minecraft locale.
    #[arg(long)]
    target: Option<String>,
    /// Source Minecraft locale (default: en_us).
    #[arg(long)]
    source: Option<String>,
    /// `provider/model`, e.g. `anthropic/claude-sonnet-4-5`, or
    /// `claude-code/haiku` for the Claude Code installed here.
    #[arg(long)]
    model: Option<String>,
    /// Who settles the names before the first line, `provider/model`
    /// (default: the reviewing model).
    #[arg(long)]
    terms_model: Option<String>,
    /// Who reads what is drawn into pictures, `provider/model` (default: the
    /// first of the others that sees).
    #[arg(long)]
    pictures_model: Option<String>,
    /// How much of the finished translation is read over before the job is
    /// done: `off`, `flagged` (the lines a check doubts) or `full` (every
    /// sentence). A resumed job keeps its own.
    #[arg(long, value_parser = whole::depth, default_value = "full")]
    review: ReviewDepth,
    /// Continue a job where it stopped, in whatever part; what was paid for
    /// is never asked again.
    #[arg(long)]
    resume: Option<String>,
    /// moru's data directory: jobs, the glossary store and the translation
    /// memory live under it (default `$MORU_DATA_DIR`, else the per-user
    /// data directory).
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Export directory (default: the job's `export/`). What comes out of a
    /// map goes into it; a new path is the map itself, a zip when it ends in
    /// `.zip`, or the pack. Without it a world folder is changed where it is,
    /// which `map undo` takes back.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Neither read nor fill the translation memory.
    #[arg(long)]
    no_tm: bool,
    /// Game release for pack output and vanilla terms; otherwise use the launcher's version.
    #[arg(long)]
    minecraft_version: Option<String>,
    /// What comes out of a map: `overwrite`, the map with everything in it,
    /// `pack`, a resource pack with what that alone can show and the map as it
    /// was, or `both` (default: `pack` for a map that says nothing else). On
    /// `--resume` it changes the job's.
    #[arg(long, value_parser = map_way)]
    output: Option<MapWay>,
    /// The resource pack a map is played with, instead of the one it has
    /// itself: a zip, a folder, or a `.mrpack` with one in it. On `--resume`
    /// it takes the place of the job's.
    #[arg(long)]
    pack: Option<PathBuf>,
    /// Speech level for Korean: auto, polite, banmal, hage.
    #[arg(long, default_value = "auto")]
    speech_level: String,
    /// Terms without an established name: auto, translate, transliterate.
    #[arg(long, default_value = "auto")]
    term_style: String,
    /// Provider calls at once.
    #[arg(long, default_value_t = 15)]
    max_concurrent: usize,
    #[command(flatten)]
    run: RunArgs,
}

pub(crate) fn map_way(way: &str) -> Result<MapWay, String> {
    match way {
        "overwrite" => Ok(MapWay::Overwrite),
        "pack" => Ok(MapWay::Pack),
        "both" => Ok(MapWay::Both),
        _ => Err("choose overwrite, pack or both".to_owned()),
    }
}

/// The pack at `path` as a job keeps it.
fn map_pack(path: &Path) -> Result<String, String> {
    world::find_pack(path).map(|path| path.to_string_lossy().into_owned())
}

fn new_job(args: &TranslateArgs, root: &Path) -> Result<JobDir, String> {
    let modpack = args
        .modpack
        .as_ref()
        .ok_or("a modpack folder or a map is required")?;
    let source = args
        .source
        .as_deref()
        .unwrap_or("en_us")
        .to_ascii_lowercase();
    let target = args
        .target
        .as_deref()
        .ok_or("--target is required")?
        .to_ascii_lowercase();
    if !is_locale(&source) || !is_locale(&target) || source == target {
        return Err(format!(
            "choose two different Minecraft locales: {source} → {target}"
        ));
    }
    let model = args.model.as_deref().ok_or("--model is required")?;
    let model = model_id(model, "--model")?;
    let other = |id: &Option<String>, option| {
        let id = id.as_deref().map(|id| model_id(id, option)).transpose()?;
        Ok::<_, String>(id.filter(|id| *id != model))
    };
    let review_model = other(&args.run.review_model, "--review-model")?;
    let terms_model = match args.terms_model {
        Some(_) => other(&args.terms_model, "--terms-model")?,
        // A wrong name is wrong in every line that has it.
        None => review_model.clone(),
    };
    let modpack =
        std::fs::canonicalize(modpack).map_err(|e| format!("{}: {e}", modpack.display()))?;
    let map = world::is_map(&modpack)?;
    if !map && (args.pack.is_some() || args.output.is_some()) {
        return Err("--pack and --output are for a map".to_owned());
    }
    let options = JobOptions {
        speech_level: SpeechLevel::parse(&args.speech_level)
            .ok_or_else(|| format!("unknown speech level `{}`", args.speech_level))?,
        term_style: TermStyle::parse(&args.term_style)
            .ok_or_else(|| format!("unknown term style `{}`", args.term_style))?,
        max_concurrent: args.max_concurrent.max(1),
        minecraft_version: args
            .minecraft_version
            .clone()
            .or_else(|| minecraft_version::detect(&modpack)),
        no_tm: args.no_tm,
        map,
        map_pack: args.pack.as_deref().map(map_pack).transpose()?,
        curate_terms: true,
        term_questions: true,
        terms_model,
        pictures_model: args
            .pictures_model
            .as_deref()
            .map(|id| model_id(id, "--pictures-model"))
            .transpose()?,
        review: args.review,
        review_model,
        ..JobOptions::default()
    };
    let now = now_ms();
    let record = JobRecord {
        id: String::new(),
        modpack: modpack.to_string_lossy().into_owned(),
        source,
        target,
        model,
        options,
        state: JobState::Running,
        pause: None,
        usage: Default::default(),
        created_ms: now,
        updated_ms: now,
    };
    JobDir::create(root, record).map_err(|e| e.to_string())
}

fn resumed_job(args: &TranslateArgs, root: &Path, id: &str) -> Result<JobDir, String> {
    let job = JobDir::open(root, id).map_err(|e| e.to_string())?;
    let record = &job.record;
    if args
        .source
        .as_ref()
        .is_some_and(|source| !source.eq_ignore_ascii_case(&record.source))
    {
        return Err(format!("job {id} translates from {}", record.source));
    }
    if let Some(version) = &args.minecraft_version
        && record.options.minecraft_version.as_ref() != Some(version)
    {
        return Err(format!(
            "--minecraft-version cannot change on resume of job {id}"
        ));
    }
    if let Some(model) = args.model.as_deref().map(moru_llm::registry::full_name)
        && model != record.model
    {
        return Err(format!(
            "job {id} translates with {}, not {model}",
            record.model
        ));
    }
    if let Some(model) = &args.terms_model
        && model != record.options.terms_model.as_ref().unwrap_or(&record.model)
    {
        return Err(format!("--terms-model cannot change on resume of job {id}"));
    }
    if let Some(target) = &args.target
        && target.to_lowercase() != record.target
    {
        return Err(format!(
            "job {id} translates into {}, not {target}",
            record.target
        ));
    }
    Ok(job)
}

pub fn run(args: TranslateArgs) -> Result<ExitCode, String> {
    let data = crate::glossary::data_dir(args.data_dir.as_deref())?;
    let root = data.join("jobs");
    let mut job = match &args.resume {
        Some(id) => resumed_job(&args, &root, id)?,
        None => new_job(&args, &root)?,
    };
    if args.no_tm {
        job.record.options.no_tm = true;
    }
    if args.resume.is_some()
        && let Some(model) = &args.run.review_model
    {
        let model = model_id(model, "--review-model")?;
        job.record.options.review_model = Some(model).filter(|id| *id != job.record.model);
    }
    if args.resume.is_some()
        && let Some(pack) = &args.pack
    {
        job.record.options.map_pack = Some(map_pack(pack)?);
    }
    let scanner = job.scanner();
    let record = &mut job.record;
    let scan = scanner
        .with_pictures(true)
        .scan(Path::new(&record.modpack))
        .map_err(|e| e.to_string())?;
    let (files, unsupported) = moru_translate::lane_files(
        &scan,
        record.options.minecraft_version.as_deref(),
        record.options.loader.as_deref(),
    );
    let mut drawn = pictures::drawn(&scan, None)?;
    if let Some(map) = &scan.map {
        let pictures = drawn.iter().map(|drawn| drawn.file.as_str());
        let ways = scope::ways(map, &files, pictures, &record.target);
        let new = args.resume.is_none();
        let way = args.output.or(new.then(|| scope::usual_way(&ways)));
        if let Some(way) = way {
            record.options.scope.get_or_insert_default().way = way;
        }
        scope::check_way(&ways, record.options.map_way())?;
    }
    if scan.map.is_none() {
        let elsewhere = Elsewhere::find(&scan, &files, |_| None);
        record.options.elsewhere = Some(elsewhere);
    }
    // A resumed job may leave parts of the pack out.
    let parted = scope::part(
        &scan.mods,
        &record.target,
        &mut record.options,
        files,
        unsupported,
    );
    let (files, unsupported) = (parted.files, parted.unsupported);
    drawn.retain(|drawn| !record.options.leaves_out(&drawn.file));
    let inputs = Inputs {
        data: &data,
        files: &files,
        scenes: &scan.scenes,
        pictures: Pictures {
            drawn: &drawn,
            store: Some(&pictures::readings_dir(&data, job.record.pictures_reader())),
        },
        pack: Some(&PackFacts::of(&scan)),
        again: false,
    };
    let expected = whole::expect(&job, &inputs)?;
    if !args.run.json {
        eprintln!("job {}: about {}", job.record.id, whole::summed(&expected));
    }
    let outcome = whole::run(&mut job, &inputs, &args.run)?;

    let map = job.record.options.map;
    let fonts = FontShelf {
        data: &data,
        offline: args.run.fetches_nothing(),
    };
    let out = args.out.clone().unwrap_or_else(|| job.dir.join("export"));
    // Half a map is none to play, and it would take the finished one's place.
    let whole = map && outcome.stop == Stop::Completed;
    let way = job.record.options.map_way();
    let saved = whole
        .then(|| crate::map::save_as(&job, fonts, way, args.out.as_deref()))
        .transpose()?;
    let generated = (!map && outcome.has_result())
        .then(|| moru_runtime::export_folders(&job, fonts, &out, &files, &scan.passed_over))
        .transpose()?;

    let summary = json!({
        "job": job.record.id,
        "state": job.record.state,
        "pause": match &outcome.stop { Stop::Paused(pause) => json!(pause), _ => json!(null) },
        "stats": outcome.stats,
        "quality": Quality::load(&job).map_err(|e| e.to_string())?,
        "usage": job.record.usage,
        "expected": expected,
        "unsupported_files": unsupported,
        "export": generated.as_ref().map(|generated| json!({
            "resourcepack_files": generated.resourcepack_files,
            "override_files": generated.override_files,
            "lock": generated.lock_path,
            "left_out": generated.left_out,
            "refused": generated.refused,
        })),
        "saved": saved,
        "pictures_unread": pictures::left_alone(&job),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&summary).expect("a summary serializes")
    );
    let short = outcome.stats.failed_entries > 0
        || saved.is_some_and(|saved| !saved.withheld.is_empty())
        || generated.is_some_and(|made| !made.left_out.is_empty() || !made.refused.is_empty());
    Ok(if short {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
