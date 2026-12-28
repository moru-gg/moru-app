//! What a finished translation is saved as, for whoever wants it somewhere else than in the game.

use std::path::Path;

use gpui::{Context, SharedString};
use moru_core::mangchi;
use moru_runtime::{ExportKind, ManualExportOptions};
use moru_workbench::data::{Made, MadeKind, Output, Problem};
use translator::{ExportResult, Job};

use super::{Bench, lines::Lines, say};
use crate::Engine;

/// What was saved of a job, or is being saved.
#[derive(Default)]
pub(super) struct Files {
    /// None as long as nobody has asked.
    made: Option<Vec<Made>>,
    pub is_saving: bool,
    saves: usize,
    pub problem: Option<Problem>,
}

fn kind(kind: ExportKind) -> MadeKind {
    match kind {
        ExportKind::ResourcePack => MadeKind::ResourcePack,
        ExportKind::Overrides => MadeKind::Overrides,
        ExportKind::ResourcePackBilingual => MadeKind::ResourcePackBilingual,
        ExportKind::OverridesBilingual => MadeKind::OverridesBilingual,
        ExportKind::MoruLock => MadeKind::MoruLock,
        ExportKind::ModPack => MadeKind::ModPack,
    }
}

fn made(result: &ExportResult) -> Vec<Made> {
    // What moru's own mod reads lies beside them, unless it was too large for that.
    let all = Path::new(&result.directory).join(mangchi::FILE_NAME);
    let all = all.metadata().ok().map(|all| Made {
        kind: MadeKind::Mangchi,
        name: mangchi::FILE_NAME.into(),
        bytes: Some(all.len()),
    });
    let made = result.files.iter().filter_map(|path| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        Some(Made {
            kind: kind(*result.kinds.get(path)?),
            name: SharedString::from(name),
            bytes: result.sizes.get(path).copied(),
        })
    });
    all.into_iter().chain(made).collect()
}

impl Engine {
    pub(super) fn output_of(&self, job: &Job) -> Output {
        let nothing = Files::default();
        let notes = self.translating.notes.get(&job.id);
        let files = notes.map_or(&nothing, |notes| &notes.files);
        let is_held = notes.is_some_and(|notes| {
            notes.finished.is_retrying() || notes.lines.as_ref().is_some_and(Lines::is_busy)
        });
        Output {
            languages: (job.source.clone().into(), job.target.clone().into()),
            files: files.made.clone(),
            saving: files.is_saving,
            saves: files.saves,
            held: is_held,
            problem: files.problem.clone(),
        }
    }

    /// Shows the folder it was saved in.
    pub(super) fn open_made(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.translating.job(id).is_some_and(|job| job.is_map) {
            return self.show_map(id, cx);
        }
        let open = async |bench: Bench, id: String| bench.open_export_folder(id).await;
        self.tell(id, open, cx, |_, _, (), _| {});
    }

    /// Looks what the translation of a pack is made of.
    pub(super) fn list_files(&mut self, id: &str, cx: &mut Context<Self>) {
        let list = async |bench: Bench, id: String| {
            let found = bench.export_manifest(id).await?;
            Ok(found.as_ref().map(made).unwrap_or_default())
        };
        self.tell(id, list, cx, |engine, id, made, _| {
            engine.translating.notes(id).files.made = Some(made);
        });
    }

    pub(super) fn save_files(
        &mut self,
        id: &str,
        bilingual: bool,
        per_mod: bool,
        cx: &mut Context<Self>,
    ) {
        let options = ManualExportOptions { bilingual, per_mod };
        let save = async move |bench: Bench, id: String| bench.export_job(id, Some(options)).await;
        self.save(id, save, cx, |engine, id, result, cx| {
            let folder = Path::new(&result.directory).file_name();
            let folder = folder.map_or_else(
                || result.directory.clone(),
                |name| name.to_string_lossy().into_owned(),
            );
            engine.translating.notes(id).files.saves += 1;
            engine.say(say::exported(&folder).say(cx), cx);
        });
    }

    /// It answers with nothing when nobody chose a folder.
    pub(super) fn save<Done: Send + 'static>(
        &mut self,
        id: &str,
        call: impl AsyncFnOnce(Bench, String) -> Result<Option<Done>, String> + Send + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &str, Done, &mut Context<Self>) + 'static,
    ) {
        let Some(bench) = self.bench() else { return };
        let notes = self.translating.notes(id);
        if std::mem::replace(&mut notes.files.is_saving, true) {
            return;
        }
        notes.forget_problem();
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || call(bench, asked).await,
            cx,
            move |engine, done, cx| {
                let files = &mut engine.translating.notes(&id).files;
                files.is_saving = false;
                match done {
                    Ok(Some(done)) => then(engine, &id, done, cx),
                    Ok(None) => {}
                    Err(error) => {
                        log::warn!("job {id} wasn't saved: {error}");
                        files.problem = Some(say::problem(&error));
                    }
                }
                engine.show_translating(cx);
            },
        );
    }
}
