//! Giving a pack away: what there is in it, and writing it into a file.

use std::{
    collections::HashMap,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Context, Entity, SharedString};
use moru_export::data::{Act, Folder, Format, Loose, Pack, Source, Trouble, Work};
use moru_frame::Desk;
use moru_launcher::{CancellationToken, Error, Outline, Wish, downloads_folder};

use crate::{Ask, Changed, Engine, Job, JobId, Progress, Shows, connect, words};

/// By the pack.
#[derive(Default)]
pub(crate) struct Exports(HashMap<String, Export>);

#[derive(Default)]
struct Export {
    /// None while it is being looked up.
    outline: Option<Outline>,
    /// What writes a file, or couldn't.
    job: Option<JobId>,
}

pub fn export(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Packs, Changed::Export, Changed::Work];
    connect::<dyn Source, _>(engine, cx, of, show, |shows, ask| {
        Box::new(Exporting { shows, ask })
    })
}

struct Exporting {
    /// Those somebody has looked at.
    shows: Shows<HashMap<String, Arc<Pack>>>,
    ask: Ask,
}

impl Source for Exporting {
    fn pack(&self, id: &str) -> Arc<Pack> {
        let known = self.shows.now().get(id).cloned();
        known.unwrap_or_default()
    }

    fn folder(&self) -> PathBuf {
        downloads_folder().unwrap_or_else(std::env::temp_dir)
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask.of(move |engine, cx| match act {
            Act::Look(id) => engine.outline(id.into(), cx),
            Act::Export {
                pack,
                format,
                translation,
                folders,
                loose,
                to,
            } => {
                let parts = folders.into_iter().chain(loose).map(Into::into).collect();
                engine.write_out(&pack, format, translation, parts, to, cx);
            }
            Act::Cancel(id) => engine.leave_export(&id, cx),
        });
        None
    }
}

impl Engine {
    /// Looks up what there is in a pack. What was known of it before is shown until then.
    fn outline(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(record) = self.pack(&id).map(|pack| pack.record.clone()) else {
            return;
        };
        self.exports.0.entry(id.clone()).or_default();
        cx.emit(Changed::Export);
        let launcher = self.launcher.clone();
        let look = async move || launcher.outline(&record, &CancellationToken::new()).await;
        self.work(look, cx, move |engine, outline, cx| {
            let outline = outline.unwrap_or_else(|error| {
                log::warn!("what is in {id} can't be told: {error}");
                Outline::default()
            });
            engine.exports.0.entry(id).or_default().outline = Some(outline);
            cx.emit(Changed::Export);
        });
    }

    fn write_out(
        &mut self,
        id: &str,
        format: Format,
        translations: bool,
        parts: Vec<String>,
        to: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(pack) = self.pack(id) else { return };
        let record = pack.record.clone();
        let wish = Wish {
            format: match format {
                Format::Modrinth => moru_launcher::Format::Modrinth,
                Format::Prism => moru_launcher::Format::Prism,
            },
            name: record.name.clone(),
            version: version(pack).into(),
            about: String::new(),
            translations,
            parts,
        };
        self.leave_export(id, cx);
        let folder = to.parent().and_then(Path::file_name).unwrap_or_default();
        let folder = folder.to_string_lossy().into_owned();
        let job = Job::new(id.to_owned(), record.name.clone(), async move |worker| {
            let (tell, cancel) = (worker.tell(), &worker.cancel);
            let export = worker.launcher.export(&record, &wish, &to, tell, cancel);
            export.await
        });
        let job = job.then(move |engine, id, cx| {
            engine.leave_export(id, cx);
            engine.say(words::exported_to(&folder, cx), cx);
        });
        let job = self.begin(job, cx);
        self.exports.0.entry(id.to_owned()).or_default().job = Some(job);
        cx.emit(Changed::Export);
    }

    /// Whatever was being written of a pack isn't any more: it is there, couldn't be written, or nobody wants it.
    fn leave_export(&mut self, id: &str, cx: &mut Context<Self>) {
        let export = self.exports.0.get_mut(id);
        let Some(job) = export.and_then(|export| export.job.take()) else {
            return;
        };
        match self.job(job).is_some_and(Job::is_done) {
            true => self.forget(job, cx),
            false => self.give_up(job, cx),
        }
        cx.emit(Changed::Export);
    }
}

fn version(pack: &crate::Pack) -> SharedString {
    let source = pack.record.source.as_ref();
    source.map_or("1.0".into(), |source| source.version_name.clone().into())
}

fn show(engine: &Engine, cx: &App) -> HashMap<String, Arc<Pack>> {
    let (_, into) = engine.usual_languages(cx);
    let all = engine.exports.0.iter();
    all.filter_map(|(id, export)| {
        let pack = engine.pack(id)?;
        Some((id.clone(), Arc::new(one(engine, pack, export, &into))))
    })
    .collect()
}

/// `into` is the language packs are translated into, as the game writes it.
fn one(engine: &Engine, pack: &crate::Pack, export: &Export, into: &str) -> Pack {
    let outline = export.outline.as_ref();
    let parts = outline.into_iter().flat_map(|outline| &outline.parts);
    let folders = parts.map(|part| Folder {
        id: part.path.clone().into(),
        proposed: part.is_advised,
    });
    let loose = outline.map(|outline| {
        let homeless = outline.homeless.iter().map(|part| Loose {
            path: part.path.clone().into(),
            kilobytes: part.bytes.div_ceil(1000),
        });
        homeless.collect()
    });
    let has_translation = !pack.record.translations.is_empty();
    Pack {
        id: pack.record.id.clone().into(),
        name: pack.record.name.clone().into(),
        version: version(pack),
        translation: has_translation.then(|| into.to_owned().into()),
        folders: folders.collect(),
        loose,
        work: work(engine, export),
    }
}

fn work(engine: &Engine, export: &Export) -> Work {
    let Some(job) = export.job.and_then(|job| engine.job(job)) else {
        return Work::None;
    };
    match &job.progress {
        Progress::Done => Work::None,
        Progress::Failed(error) => Work::Failed {
            why: match &**error {
                Error::DiskFull { .. } => Trouble::NoRoom,
                Error::File { error, .. } if error.kind() == ErrorKind::PermissionDenied => {
                    Trouble::Forbidden
                }
                _ => Trouble::Broken,
            },
            details: error.to_string().into(),
        },
        _ => Work::Exporting {
            percent: job.far.percent,
        },
    }
}
